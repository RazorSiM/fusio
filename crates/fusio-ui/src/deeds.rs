//! What takes more than one edit, or needs to know what is there: adding things, typing, and showing
//! what a problem is about.

use std::collections::{BTreeMap, BTreeSet};

use fusio_core::Diagnostic;
use fusio_core::colour::HexColour;
use fusio_core::kit::kit::Style as Shown;
use fusio_core::kit::templates::KitPreset;
use fusio_core::schema::{PaletteColour, Style};
use fusio_studio::compiled::{MissingCap, key_for};
use fusio_studio::edit::Edit;
use fusio_studio::spatial::{self, KeyAt, free_place};

use crate::app::Studio;
use crate::canvas::camera::Camera;
use crate::hsv::Hsv;
use crate::panel::Panel;
use crate::typing::{Field, Typing};

/// A name that none of these has: `Colour`, `Colour 2`, `Colour 3`.
fn new_name<'a>(name: &str, between: &str, taken: impl Iterator<Item = &'a str>) -> String {
    let taken: BTreeSet<String> = taken.map(str::to_lowercase).collect();
    let more = (2..).map(|n| format!("{name}{between}{n}"));
    let mut names = std::iter::once(name.to_owned()).chain(more);
    let free = names.find(|name| !taken.contains(&name.to_lowercase()));
    free.unwrap_or_default()
}

impl Studio {
    // ------------------------------------------------------------------------------- typing

    /// Take in what a field says now, and show it if it can be.
    pub fn type_in(&mut self, field: Field, text: String) {
        self.typed();
        let edit = self.typed_edit(field, &text);
        let mut is_good = edit.is_some();
        if let Some(edit) = edit.filter(|_| field.is_live()) {
            self.edit(true, |_| edit);
            is_good = self.refused.is_none();
        }
        if field == Field::ColourHex {
            self.follow_panel();
        }
        self.typing = Some(Typing {
            field,
            text,
            is_good,
        });
    }

    /// Go on with what was typed, wherever somebody goes from there.
    pub fn finish_typing(&mut self) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        if typing.field.is_live() {
            self.keep_going_on();
            return;
        }
        let Some(edit) = self.typed_edit(typing.field, &typing.text) else {
            return;
        };
        // The panel goes by the name.
        let new = typing.text.trim().to_owned();
        let before = self.panel.clone();
        if let Some(Panel::Colour { name, .. } | Panel::Style { name }) = &mut self.panel {
            *name = new;
        }
        self.edit(false, |_| edit);
        if self.refused.is_some() {
            self.panel = before;
        }
    }

    // ------------------------------------------------------------------------------- panels

    /// Keep the panel right after a change: close it if what it is about is gone.
    pub fn follow_panel(&mut self) {
        let Some(keyset) = self.project.now().keyset.as_deref() else {
            return;
        };
        let stays = match &mut self.panel {
            Some(Panel::Colour { name, hsv }) => {
                let own = keyset.palette.get(name);
                own.map(|own| *hsv = hsv.of(own.hex)).is_some()
            }
            Some(Panel::Style { name }) => keyset.styles.contains(name),
            _ => true,
        };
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
        let keyset = self.project.now().keyset.as_deref();
        let own = keyset.and_then(|keyset| keyset.palette.get(&name)).cloned();
        if let Some(own) = own {
            let hex = picked.hex();
            let colour = PaletteColour { hex, ..own };
            self.edit(true, |_| Edit::SetColour { name, colour });
        }
    }

    pub fn add_colour(&mut self) {
        let hex = HexColour::new(0x8c, 0x8c, 0x92);
        let name = new_name("New colour", " ", self.keyset.palette.names());
        let colour = PaletteColour::from(hex);
        let hsv = hex.into();
        self.edit(false, |_| Edit::SetColour {
            name: name.clone(),
            colour,
        });
        if self.refused.is_none() {
            self.panel = Some(Panel::Colour { name, hsv });
        }
    }

    pub fn add_style(&mut self) {
        let Some(keyset) = self.project.now().keyset.as_deref() else {
            return;
        };
        let name = new_name("new-style", "-", keyset.styles.names());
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
        self.edit(false, |_| Edit::SetStyle {
            name: name.clone(),
            style,
        });
        if self.refused.is_none() {
            self.panel = Some(Panel::Style { name });
        }
    }

    // --------------------------------------------------------------------------------- kits

    /// Add a ready-made kit below the others.
    pub fn add_preset(&mut self, preset: KitPreset) {
        let mut kit = preset.kit_of(self.keyset.rows());
        let kits = || self.keyset.kits.iter();
        let id = new_name(preset.as_str(), "-", kits().map(|kit| &*kit.id));
        kit.name = new_name(&kit.name, " ", kits().map(|kit| &*kit.name));
        // It has the usual styles, and the keyset may have none of these names.
        let known = |name: &str| self.keyset.styles.iter().any(|style| style.name == name);
        let first = self.keyset.styles.first().map(|style| style.name.clone());
        for key in &mut kit.keys {
            if let Some(first) = first.as_ref().filter(|_| !known(&key.style)) {
                key.style.clone_from(first);
            }
        }
        let bottoms = kits().map(|kit| kit.bounds().y1 + kit.at.y);
        let bottom = bottoms.fold(f64::NEG_INFINITY, f64::max);
        let at = [
            0.0,
            if bottom.is_finite() {
                bottom + 0.5
            } else {
                0.0
            },
        ];
        self.edit(false, |_| Edit::AddKit { id, kit, at });
        if self.refused.is_none() {
            self.panel = None;
            self.show_kit(self.keyset.kits.len() - 1);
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
        let Some(own) = self.project.now().kits.get(kit) else {
            self.refused = Some(format!(
                "kits/{kit}.json cannot be read, so nothing can be added"
            ));
            return;
        };
        // The style that most caps with such a legend have here.
        let is_letter = |legend: &str| legend.chars().count() == 1;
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
        let most = styles
            .iter()
            .max_by_key(|(_, keys)| *keys)
            .map(|(style, _)| *style);
        let any = || self.keyset.styles.first().map(|style| &*style.name);
        let Some(style) = most.or_else(any) else {
            return;
        };
        let (width, height) = (missing.cap.width(), missing.cap.height());
        let at = free_place(&self.keyset, kit, [width * missing.count as f64, height]);
        let keys = (0..missing.count).map(|n| {
            let x = at.x + n as f64 * width;
            key_for(
                &missing.cap,
                &missing.legend,
                style,
                &own.legends,
                [x, at.y],
            )
        });
        let keys: Vec<_> = keys.collect();
        let count = keys.len();
        self.edit(false, |_| Edit::AddKeys {
            kit: kit.to_owned(),
            keys,
        });
        if self.refused.is_none()
            && let Some(kit) = self.keyset.kits.iter().position(|own| own.id == kit)
        {
            let keys = self.keyset.kits[kit].keys.len();
            self.show_key(KeyAt { kit, key: keys - 1 });
            self.selected = (keys - count..keys).map(|key| KeyAt { kit, key }).collect();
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
        let (kit, key) = self.key(at);
        let middle = spatial::rect(kit, key).center();
        if let Some(camera) = self.camera {
            // Near enough to read it.
            let zoom = camera.zoom.max(40.0);
            self.look_at(Camera { middle, zoom });
        }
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
