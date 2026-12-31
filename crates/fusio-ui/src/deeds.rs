//! What takes more than one edit, or needs to know what is there: adding things, typing, and showing
//! what a problem is about.

use std::collections::BTreeMap;

use fusio_core::Diagnostic;
use fusio_core::colour::HexColour;
use fusio_core::kit::kit::Style as Shown;
use fusio_core::kit::templates::KitPreset;
use fusio_core::schema::{PaletteColour, Style};
use fusio_studio::compiled::{MissingCap, key_for};
use fusio_studio::edit::{Edit, free_name};
use fusio_studio::kitting;
use fusio_studio::spatial::{self, KeyAt, free_place};
use fusio_studio::typography::{own_forms, with_forms};

use crate::app::Studio;
use crate::canvas::camera::Camera;
use crate::hsv::Hsv;
use crate::panel::Panel;
use crate::render::Subject;
use crate::typing::{Field, Typing};

impl Studio {
    // ------------------------------------------------------------------------------- typing

    /// Take in what a field says now, and show it if it can be.
    pub fn type_in(&mut self, field: Field, text: String) {
        self.typed();
        let goes_on = self.typing.take().filter(|typing| typing.field == field);
        let forms = goes_on.map_or_else(|| own_forms(self.project.now()), |typing| typing.forms);
        let edit = self.typed_edit(field, &text);
        let before = self.project.history().before();
        let edit = edit.map(|edit| with_forms(edit, before, &forms));
        let mut is_good = edit.is_some();
        if let Some(edit) = edit.filter(|_| field.is_live()) {
            is_good = self.edited(true, |_| edit);
            self.catch_up();
        }
        if field == Field::ColourHex {
            self.follow_panel();
        }
        self.typing = Some(Typing {
            field,
            text,
            is_good,
            forms,
        });
    }

    /// Go on with what was typed, wherever somebody goes from there. If it was a name that something
    /// has now, the change that gave it.
    pub fn finish_typing(&mut self) -> Option<Edit> {
        let typing = self.typing.take()?;
        if typing.field.is_live() {
            self.keep_going_on();
            return None;
        }
        let edit = self.typed_edit(typing.field, &typing.text)?;
        // The panel goes by the name.
        let new = typing.text.trim().to_owned();
        let before = self.panel.clone();
        if matches!(typing.field, Field::ColourName | Field::StyleName)
            && let Some(Panel::Colour { name, .. } | Panel::Style { name }) = &mut self.panel
        {
            *name = new;
        }
        let renaming = edit.clone();
        if !self.edited(false, |_| edit) {
            self.panel = before;
            return None;
        }
        if let Edit::RenameCamera { new, .. } = &renaming {
            self.render.chosen = Some(Subject::Camera(new.clone()));
        }
        Some(renaming)
    }

    // ------------------------------------------------------------------------------- panels

    /// Keep the panel right after a change: close it if what it is about is gone.
    pub fn follow_panel(&mut self) {
        let mut panel = self.panel.take();
        let Some(seen) = self.seen() else {
            self.panel = panel;
            return;
        };
        let stays = match &mut panel {
            Some(Panel::Colour { name, hsv }) => {
                let own = seen.colour(name);
                own.map(|own| *hsv = hsv.of(own.hex)).is_some()
            }
            Some(Panel::Style { name }) => seen.style(name).is_some(),
            _ => true,
        };
        self.panel = panel;
        if !stays {
            self.panel = None;
        }
    }

    /// Give the colour whose editor is open another one, for now.
    pub fn pick(&mut self, picked: Hsv) {
        let Some(Panel::Colour { name, hsv }) = &mut self.panel else {
            return;
        };
        *hsv = picked;
        let name = name.clone();
        let own = self.seen().and_then(|seen| seen.colour(&name)).cloned();
        if let Some(own) = own {
            let hex = picked.hex();
            let colour = PaletteColour { hex, ..own };
            self.edit(true, |_| Edit::SetColour { name, colour });
        }
    }

    pub fn add_colour(&mut self) {
        let hex = HexColour::new(0x8c, 0x8c, 0x92);
        let name = free_name("New colour", " ", self.keyset.palette.names());
        let colour = PaletteColour::from(hex);
        let hsv = hex.into();
        let is_added = self.edited(false, |_| Edit::SetColour {
            name: name.clone(),
            colour,
        });
        if is_added {
            self.panel = Some(Panel::Colour { name, hsv });
        }
    }

    pub fn add_style(&mut self) {
        let Some(keyset) = self.project.now().keyset.as_deref() else {
            return;
        };
        let name = free_name("new-style", "-", keyset.styles.names());
        let mut colours: Vec<_> = keyset.palette.names().take(2).map(str::to_owned).collect();
        let legend = (colours.len() > 1).then(|| colours.remove(1));
        let cap = colours.pop();
        let Some(cap) = cap else {
            self.refused = Some("a style needs a colour, and there is none yet".to_owned());
            return;
        };
        let style = Style {
            legend: legend.unwrap_or_else(|| cap.clone()),
            cap,
            sub: None,
            sub2: None,
            process: BTreeMap::new(),
        };
        let is_added = self.edited(false, |_| Edit::SetStyle {
            name: name.clone(),
            style,
        });
        if is_added {
            self.panel = Some(Panel::Style { name });
        }
    }

    // --------------------------------------------------------------------------------- kits

    /// Add a ready-made kit below the others. When `only_missing` is true, strips caps already
    /// covered by existing kits and auto-packs only the unique delta caps.
    pub fn add_preset(&mut self, preset: KitPreset, only_missing: bool) {
        let mut kit = preset.kit_of(self.keyset.rows());
        if only_missing && !self.keyset.kits.is_empty() {
            let delta = kitting::dedupe_preset_keys(&self.keyset, &kit);
            if delta.unique.is_empty() {
                self.refused = Some(format!(
                    "all {} caps in {} are already in your set — switch to Full standalone kit to add duplicates",
                    delta.total, kit.name
                ));
                return;
            }
            let mut unique = delta.unique;
            kitting::pack_entries(&mut unique, 0.0);
            kit.keys = unique;
        }
        let kits = || self.keyset.kits.iter();
        let id = free_name(preset.as_str(), "-", kits().map(|kit| &*kit.id));
        kit.name = free_name(&kit.name, " ", kits().map(|kit| &*kit.name));
        // It has the usual styles, and the keyset may have none of these names.
        let known = |name: &str| self.keyset.styles.iter().any(|style| style.name == name);
        let first = self.keyset.styles.first().map(|style| style.name.clone());
        for key in &mut kit.keys {
            if let Some(first) = first.as_ref().filter(|_| !known(&key.style)) {
                key.style.clone_from(first);
            }
        }
        let at = kitting::next_kit_at(&self.keyset);
        let new = id.clone();
        if self.edited(false, |_| Edit::AddKit { id, kit, at }) {
            self.panel = None;
            if let Some(kit) = self.keyset.kits.iter().position(|kit| kit.id == new) {
                self.show_kit(kit);
            }
        }
    }

    /// The kit that a cap for a keyboard would go to: the one that is worked on, if the keyboard
    /// takes caps from it.
    pub fn kit_for(&self, board: &str) -> Option<String> {
        let placements = self.keyset.placements.iter();
        let placement = placements
            .clone()
            .find(|placement| placement.name == board)?;
        let kit = Some(self.kit).filter(|kit| placement.kits.contains(kit));
        let kit = kit.or_else(|| placement.kits.first().copied())?;
        Some(self.keyset.kits.get(kit)?.id.clone())
    }

    /// Add a cap that a keyboard needs, as often as it needs it, and show it.
    pub fn add_missing(&mut self, kit: &str, missing: &MissingCap) {
        self.add_caps(kit, std::slice::from_ref(missing));
    }

    /// Add several such caps side by side, as one step, and show the last.
    pub fn add_caps(&mut self, kit: &str, missing: &[MissingCap]) {
        let Some(own) = self.project.now().kits.get(kit) else {
            self.refused = Some(format!(
                "kits/{kit}.json cannot be read, so nothing can be added"
            ));
            return;
        };
        // The style that most caps with such a legend have here.
        let is_letter = |legend: &str| legend.chars().count() == 1;
        let style = |missing: &MissingCap| {
            let mut styles: Vec<(&str, usize)> = Vec::new();
            for key in own
                .keys
                .iter()
                .filter(|key| is_letter(&key.legend) == is_letter(&missing.legend))
            {
                match styles.iter_mut().find(|(style, _)| *style == key.style) {
                    Some((_, keys)) => *keys += 1,
                    None => styles.push((&key.style, 1)),
                }
            }
            let most = styles.iter().max_by_key(|(_, keys)| *keys);
            let any = || self.keyset.styles.first().map(|style| &*style.name);
            most.map(|(style, _)| *style).or_else(any)
        };
        let single = missing
            .iter()
            .flat_map(|cap| std::iter::repeat_n(cap, cap.count));
        let width = single.clone().map(|missing| missing.cap.width()).sum();
        let height = single.clone().map(|missing| missing.cap.height());
        let at = free_place(&self.keyset, kit, [width, height.fold(1.0, f64::max)]);
        let mut x = at.x;
        let keys = single.filter_map(|missing| {
            let place = [x, at.y];
            x += missing.cap.width();
            let (cap, legend) = (&missing.cap, &missing.legend);
            Some(key_for(cap, legend, style(missing)?, &own.legends, place))
        });
        let keys: Vec<_> = keys.collect();
        if keys.is_empty() {
            return;
        }
        let first = own.keys.len();
        let is_added = self.edited(false, |_| Edit::AddKeys {
            kit: kit.to_owned(),
            keys,
        });
        if is_added && let Some(kit) = self.keyset.kits.iter().position(|own| own.id == kit) {
            // One with a problem does not show, so it cannot be selected.
            let keys = self.keyset.kits[kit].keys.iter().enumerate();
            let new = keys.filter(|(_, key)| key.index >= first);
            let new: Vec<_> = new.map(|(key, _)| KeyAt { kit, key }).collect();
            if let Some(&last) = new.last() {
                self.show_key(last);
                self.selected = new;
            }
        }
    }

    // ------------------------------------------------------------------------------- finding

    /// The keys whose style is like this.
    pub fn keys_like(&self, is: impl Fn(&Shown) -> bool) -> Vec<KeyAt> {
        let keys = spatial::keys(&self.keyset).filter(|(_, _, key)| is(&key.style));
        keys.map(|(at, _, _)| at).collect()
    }

    /// The key that a problem is about, if it is about one that shows.
    pub fn key_of(&self, problem: &Diagnostic) -> Option<KeyAt> {
        let kit = self
            .keyset
            .kits
            .iter()
            .position(|kit| kit.file == problem.file)?;
        let place = problem.path.as_str().strip_prefix("keys[")?;
        let place: usize = place.split(']').next()?.parse().ok()?;
        let mut keys = self.keyset.kits[kit].keys.iter();
        let key = keys.position(|key| key.index == place)?;
        Some(KeyAt { kit, key })
    }

    /// Bring a key into the middle and select it.
    pub fn show_key(&mut self, at: KeyAt) {
        if !spatial::has(&self.keyset, at) {
            return;
        }
        let (kit, key) = self.key(at);
        let middle = spatial::rect(kit, key).center();
        if let Some(camera) = self.camera {
            // Near enough to read it.
            let zoom = camera.zoom.max(40.0);
            self.look_at(Camera { middle, zoom });
        }
        self.reveal(at.kit);
        self.kit = at.kit;
        self.selected = vec![at];
    }

    /// The names of the project's novelties.
    pub fn find_novelties(&mut self) {
        let files = std::fs::read_dir(self.project.folder().join("novelties"));
        let names = files.into_iter().flatten().filter_map(|file| {
            let file = file.ok()?.path();
            let is_svg = file.extension().is_some_and(|extension| extension == "svg");
            is_svg.then(|| file.file_stem()?.to_str().map(str::to_owned))?
        });
        self.novelties = names.collect();
        self.novelties.sort();
    }
}
