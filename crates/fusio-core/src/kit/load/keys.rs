//! The keys: their caps, and what they print.

use std::sync::Arc;

use kurbo::{Rect, Vec2};

use super::kits::KitContext;
use super::styles::novelty_inks;
use super::{Loader, Problem, at};
use crate::JsonPath;
use crate::kit::kit::{Key, KeyArt};
use crate::profile::spec::{CapSpec, SpecError};
use crate::schema::{Art, KeyEntry};
use crate::surface::InkChannel;
use crate::surface::legends::model::Form;
use crate::surface::legends::shape::Shape;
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
        let KitContext {
            file,
            legends,
            options_known,
            ..
        } = kit;
        let mut legend = match self.printer.legend(&key.legend, legends, *options_known) {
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
                    let found = self.printer.legend(&key.legend, &in_form, *options_known);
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
            self.report(file, path.key("legend"), code, message);
        }
        if can_be_drawn { form } else { Form::default() }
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
