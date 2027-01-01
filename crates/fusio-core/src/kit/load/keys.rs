//! The keys: their caps, and what they print.

use std::sync::Arc;

use kurbo::{Rect, Vec2};

use super::kits::KitContext;
use super::styles::novelty_inks;
use super::{Loader, Problem, at};
use crate::JsonPath;
use crate::kit::kit::{Key, KeyArt};
use crate::profile::spec::{CapSpec, SpecError};
use crate::schema::{Art, KeyEntry, KeyPrints};
use crate::surface::InkChannel;
use crate::surface::fonts::FontError;
use crate::surface::legends::Script;
use crate::surface::legends::error::LegendError;
use crate::surface::legends::model::{Form, Typeface};
use crate::surface::legends::shape::Shape;
use crate::surface::legends::standard;
use crate::surface::novelties::Novelty;
use crate::surface::top::{self, PrintedTop};

/// The code of ink that is not on the printed top.
const OVERFLOW: &str = "ink-overflow";

impl Loader<'_> {
    /// A key, `None` if there is no such cap.
    pub fn key(&mut self, kit: &KitContext, index: usize, key: &KeyEntry) -> Option<Key> {
        let path = at(&["keys"]).index(index);
        let style = self.style(&key.style, &kit.file, path.key("style"));
        let cap = CapSpec::new(
            kit.profile,
            key.row,
            [key.w, key.h],
            key.cap_shape(),
            key.cap_homing(kit.profile, &kit.legends.options),
            key.window,
        );
        let cap = match cap {
            Ok(cap) => Some(cap),
            Err(error) => {
                let path = match error {
                    SpecError::WrongRow { .. } | SpecError::NoSuchRow { .. } => path.key("row"),
                    SpecError::NoHoming { .. } => path.key("homing"),
                    SpecError::NoWindow { .. } => path.key("window"),
                    _ => path.clone(),
                };
                self.report(&kit.file, path, error.code(), error.to_string());
                None
            }
        };
        let printed = self.legend(kit, &path, key, cap.as_ref());
        let art = key.art.as_ref();
        let art = art.and_then(|art| Some((art, self.novelty(kit, &path, art, cap.as_ref())?)));
        let form = art
            .as_ref()
            .map_or(printed, |(art, novelty)| novelty.form(art));
        let processes = self.file.styles.get(&key.style).map(|style| &style.process);
        Some(Key {
            index,
            cap: cap?,
            rect: Rect::new(key.x, key.y, key.x + key.w, key.y + key.h),
            rotation_deg: key.rotation_deg,
            legend: key.legend.clone(),
            form: self.printer.share(&form),
            art: art.map(|(_, novelty)| KeyArt {
                inks: novelty_inks(&novelty, &self.file.palette, &style, processes),
                novelty,
            }),
            style,
        })
    }

    /// What a key's legend prints on its cap. Nothing if a novelty prints instead, or if the legend
    /// has a problem.
    fn legend(
        &mut self,
        kit: &KitContext,
        path: &JsonPath,
        key: &KeyEntry,
        cap: Option<&CapSpec>,
    ) -> Form {
        if let Some(prints) = &key.prints {
            return self.printed_override(kit, path, key, prints, cap);
        }
        let legend_path = path.key("legend");
        self.legend_in_set(
            &kit.file,
            &kit.legends,
            kit.options_known,
            path,
            &legend_path,
            key,
            cap,
        )
    }

    #[expect(clippy::too_many_arguments, reason = "internal loader helper")]
    fn legend_in_set(
        &mut self,
        file: &str,
        legends: &super::print::KitLegends,
        options_known: bool,
        path: &JsonPath,
        problem_path: &JsonPath,
        key: &KeyEntry,
        cap: Option<&CapSpec>,
    ) -> Form {
        let mut legend = match self.printer.legend(&key.legend, legends, options_known) {
            Ok(Some(legend)) => legend,
            Ok(None) => return Form::default(),
            Err((code, message)) => {
                self.report(file, path.key("legend"), code, message);
                return Form::default();
            }
        };
        let in_form;
        match key.form {
            Some(_) if key.art.is_some() => {
                let message = "a novelty prints instead of the legend: leave out `form` or `art`";
                self.report(file, path.key("form"), "form-with-art", message);
            }
            Some(form) => match self.printer.in_form(&key.legend, form, legends) {
                Ok(legends) => {
                    in_form = legends;
                    let found = self.printer.legend(&key.legend, &in_form, options_known);
                    if let Ok(Some(found)) = found {
                        legend = found;
                    }
                }
                Err(error) => {
                    self.report(file, path.key("form"), error.code(), error.to_string());
                }
            },
            None => {}
        }
        let (Some(cap), None) = (cap, &key.art) else {
            return Form::default();
        };
        let form = legend.for_cap(cap).clone();
        let (can_be_drawn, problems) = self.problems_on(&form, cap, &key.legend);
        for (code, message) in problems {
            self.report(file, problem_path.clone(), code, message);
        }
        if can_be_drawn { form } else { Form::default() }
    }

    /// Resolve a key with a `prints` override, keeping `legend` validated as the key's identity.
    fn printed_override(
        &mut self,
        kit: &KitContext,
        path: &JsonPath,
        key: &KeyEntry,
        prints: &KeyPrints,
        cap: Option<&CapSpec>,
    ) -> Form {
        let prints_path = path.key("prints");
        if key.art.is_some() {
            let message = "a novelty prints instead of the legend: leave out `prints` or `art`";
            self.report(&kit.file, prints_path.clone(), "prints-with-art", message);
        }
        let has_script = prints.script.is_some() || prints.script_only || prints.small_kana;
        let has_conflict = (prints.text.is_some() && has_script)
            || (prints.blank && (has_script || prints.text.is_some() || prints.family.is_some()));
        if has_conflict {
            let message = "choose one of a script, `text`, or `blank`, not several";
            self.report(&kit.file, prints_path.clone(), "prints-conflict", message);
        }
        if prints.text.is_none() && prints.family.is_some() {
            let message = "`family` only applies to `prints.text`";
            self.report(
                &kit.file,
                prints_path.key("family"),
                "family-without-text",
                message,
            );
        }
        if has_conflict {
            if prints.text.is_some() || prints.blank {
                self.check_legend_identity(kit, path, key);
                self.check_form_with_prints(kit, path, key);
            }
            if let Some(text) = &prints.text {
                if text.trim().is_empty() {
                    let message = "`prints.text` cannot be empty";
                    self.report(&kit.file, prints_path.key("text"), "empty-text", message);
                }
                self.check_prints_family(kit, &prints_path, prints.family.as_ref());
            }
            self.check_script_flags(kit, &prints_path, prints);
            return Form::default();
        }
        if prints.blank {
            self.check_legend_identity(kit, path, key);
            self.check_form_with_prints(kit, path, key);
            return Form::default();
        }
        if let Some(text) = &prints.text {
            return self.printed_text(
                kit,
                path,
                &prints_path,
                key,
                text,
                prints.family.as_ref(),
                cap,
            );
        }
        self.printed_script(kit, path, &prints_path, key, prints, cap)
    }

    fn check_legend_identity(&mut self, kit: &KitContext, path: &JsonPath, key: &KeyEntry) {
        if let Err((code, message)) =
            self.printer
                .legend(&key.legend, &kit.legends, kit.options_known)
        {
            self.report(&kit.file, path.key("legend"), code, message);
        }
    }

    fn check_form_with_prints(&mut self, kit: &KitContext, path: &JsonPath, key: &KeyEntry) {
        if key.form.is_none() {
            return;
        }
        if key.art.is_some() {
            let message = "a novelty prints instead of the legend: leave out `form` or `art`";
            self.report(&kit.file, path.key("form"), "form-with-art", message);
        } else {
            let message = "custom `prints` prints instead of the modifier legend: leave out `form` or `prints`";
            self.report(&kit.file, path.key("form"), "form-with-prints", message);
        }
    }

    /// Returns `true` when `family` is unreadable or unknown (already reported if unknown).
    fn check_prints_family(
        &mut self,
        kit: &KitContext,
        prints_path: &JsonPath,
        family: Option<&String>,
    ) -> bool {
        let Some(fam) = family else {
            return false;
        };
        if self.printer.is_face_unread(fam) {
            return true;
        }
        if let Err(error) = self.printer.context().fonts().face(fam) {
            if self.printer.is_of_note(error.code()) {
                self.report(
                    &kit.file,
                    prints_path.key("family"),
                    error.code(),
                    error.to_string(),
                );
            }
            return true;
        }
        false
    }

    /// Validate `script_only` and `small_kana` flags on `prints`. Returns `true` if invalid.
    fn check_script_flags(
        &mut self,
        kit: &KitContext,
        prints_path: &JsonPath,
        prints: &KeyPrints,
    ) -> bool {
        let mut bad = false;
        if prints.script_only && prints.script.is_none() {
            let error = LegendError::ScriptOnlyWithoutScript;
            self.report(
                &kit.file,
                prints_path.key("script_only"),
                error.code(),
                error.to_string(),
            );
            bad = true;
        }
        let kana = matches!(prints.script, Some(Script::Hiragana | Script::Katakana));
        if prints.small_kana && !kana {
            let error = LegendError::SmallKanaWithoutKana;
            self.report(
                &kit.file,
                prints_path.key("small_kana"),
                error.code(),
                error.to_string(),
            );
            bad = true;
        }
        bad
    }

    #[expect(clippy::too_many_arguments, reason = "internal loader helper")]
    fn printed_text(
        &mut self,
        kit: &KitContext,
        path: &JsonPath,
        prints_path: &JsonPath,
        key: &KeyEntry,
        text: &str,
        family: Option<&String>,
        cap: Option<&CapSpec>,
    ) -> Form {
        // `legend` still identifies the key for coverage and swap, so validate it too.
        self.check_legend_identity(kit, path, key);
        self.check_form_with_prints(kit, path, key);
        let text_empty = text.trim().is_empty();
        if text_empty {
            let message = "`prints.text` cannot be empty";
            self.report(&kit.file, prints_path.key("text"), "empty-text", message);
        }
        let family_bad = self.check_prints_family(kit, prints_path, family);
        if text_empty || family_bad || key.art.is_some() {
            return Form::default();
        }
        let face = family.cloned().map(Typeface::from);
        let legend =
            match standard::literal_with_face(text, kit.profile, self.printer.context(), face) {
                Ok(legend) => legend,
                Err(error) => {
                    let where_at = match error {
                        FontError::UnknownFamily { .. } => prints_path.key("family"),
                        _ => prints_path.key("text"),
                    };
                    if self.printer.is_of_note(error.code()) {
                        self.report(&kit.file, where_at, error.code(), error.to_string());
                    }
                    return Form::default();
                }
            };
        let Some(cap) = cap else {
            return Form::default();
        };
        let form = legend.for_cap(cap).clone();
        let (can_be_drawn, problems) = self.problems_on(&form, cap, text);
        for (code, message) in problems {
            self.report(&kit.file, prints_path.key("text"), code, message);
        }
        if can_be_drawn { form } else { Form::default() }
    }

    fn printed_script(
        &mut self,
        kit: &KitContext,
        path: &JsonPath,
        prints_path: &JsonPath,
        key: &KeyEntry,
        prints: &KeyPrints,
        cap: Option<&CapSpec>,
    ) -> Form {
        let bad = self.check_script_flags(kit, prints_path, prints);
        let mut effective = key.effective_options(&kit.legends.options);
        if bad {
            if effective.script.is_none() {
                effective.script_only = false;
            }
            if !matches!(effective.script, Some(Script::Hiragana | Script::Katakana)) {
                effective.small_kana = false;
            }
        }
        let key_legends = self.printer.for_key(
            &effective,
            kit.profile,
            &kit.file,
            prints_path,
            &mut self.problems,
        );
        let form = self.legend_in_set(
            &kit.file,
            &key_legends,
            kit.options_known,
            path,
            prints_path,
            key,
            cap,
        );
        if bad { Form::default() } else { form }
    }

    /// What keeps a form from being printed on a cap: glyphs that are missing, or too little room.
    /// And whether it can be drawn all the same.
    fn problems_on(&self, form: &Form, cap: &CapSpec, legend: &str) -> (bool, Vec<Problem>) {
        let context = self.printer.context();
        let top = PrintedTop::of(cap);
        let Ok(art) = form.draw(top.size, context) else {
            let wrong = form
                .items
                .iter()
                .filter_map(|item| item.check(form, context).err());
            let wrong = wrong
                .filter(|error| self.printer.is_of_note(error.code()))
                .map(|error| (error.code().into(), error.to_string()));
            return (false, wrong.collect());
        };
        let inks = InkChannel::ALL.iter();
        let shapes: Vec<Shape> = inks.flat_map(|&ink| art.ink(ink).to_vec()).collect();
        let past = top.overflow(&shapes, Vec2::ZERO);
        if past.is_empty() || !self.printer.is_of_note(OVERFLOW) {
            return (true, Vec::new());
        }
        let message = format!(
            "'{legend}' reaches off the printed top of {cap} ({:.2} x {:.2} mm): {}",
            top.size.width,
            top.size.height,
            top::describe(&past)
        );
        (true, vec![(OVERFLOW.into(), message)])
    }

    fn novelty(
        &mut self,
        kit: &KitContext,
        path: &JsonPath,
        art: &Art,
        cap: Option<&CapSpec>,
    ) -> Option<Arc<Novelty>> {
        match self.novelties.get(&art.name, &mut self.problems) {
            Ok(novelty) => {
                if let Some(cap) = cap {
                    let key = (kit.file.as_str(), path);
                    self.novelties
                        .check(&novelty, cap, art, key, &mut self.problems);
                }
                Some(novelty)
            }
            Err(problems) => {
                for (code, message) in problems {
                    self.report(&kit.file, path.key("art"), code, message);
                }
                None
            }
        }
    }
}
