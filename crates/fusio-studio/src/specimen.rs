//! Caps to look at that no kit has: every script beside the others, every form of the modifiers, and
//! one cap alone. They have the keyset's own colours, faces and glyphs, and are drawn as its kits are.

use std::collections::BTreeMap;
use std::sync::Arc;

use fusio_core::kit::keyset::{KEYSET_FILE, Keyset};
use fusio_core::kit::kit::{Key, Kit, Style, usual_homing};
use fusio_core::profile::spec::CapSpec;
use fusio_core::profile::{CapShape, ProfileId, SculptRow};
use fusio_core::schema::{Art, LegendEntry, LegendOptions, LegendUv, NameMap};
use fusio_core::surface::Anchor;
use fusio_core::surface::atlas::{AtlasError, CapLegend, LegendAtlas};
use fusio_core::surface::fonts::FontError;
use fusio_core::surface::legends::error::LegendError;
use fusio_core::surface::legends::model::{Form, IconItem, Item, LegendSet};
use fusio_core::surface::legends::resolve::resolve;
use fusio_core::surface::legends::standard::{find, has_icon, standard};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::surface::novelties::Novelty;
use kurbo::{Point, Rect};

use crate::edit::KeyRef;
use crate::typography::script_name;

/// The backdrop round caps, in units.
const MARGIN: f64 = 0.5;

/// The same round one that is to be seen large.
const NARROW: f64 = 0.32;

/// Caps to look at, as a keyset of their own.
#[derive(Debug, Clone)]
pub struct Specimen {
    pub keyset: Keyset,
    /// What the faces lack for them.
    pub missing: Vec<Missing>,
}

/// Characters that a face has no glyph for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// The script that they are of. `None`: of the Latin legends.
    pub script: Option<Script>,
    pub face: String,
    pub characters: String,
}

/// The keys that show what a form looks like: what they print, their row and their width.
const FORMS: [(&str, Row, f64); 7] = [
    ("Tab", Row::Of(SculptRow::R2), 1.5),
    ("Caps Lock", Row::Of(SculptRow::R3), 1.75),
    ("Shift", Row::Of(SculptRow::R4), 2.25),
    ("Ctrl", Row::Bottom, 1.25),
    ("Alt", Row::Bottom, 1.25),
    ("Backspace", Row::Of(SculptRow::R1), 2.0),
    ("Enter", Row::Of(SculptRow::R3), 2.25),
];

#[derive(Debug, Clone, Copy)]
enum Row {
    Of(SculptRow),
    /// That of the caps in front of the lower letters.
    Bottom,
}

/// How wide the rows of forms are, in units.
const FORMS_WIDTH: f64 = 12.25;

// --------------------------------------------------------------------------------------- the pictures

/// Six letters in every script, as this kit would print them. `own` are the keyset's own legends.
#[must_use]
pub fn scripts(keyset: &Keyset, own: &NameMap<LegendEntry>, kit: usize) -> Specimen {
    const LETTERS: [&str; 6] = ["Q", "W", "E", "R", "T", "Y"];
    const LABEL: f64 = 1.5;
    let options = keyset.kits.get(kit).map(|kit| kit.options.clone());
    let options = options.unwrap_or_default();
    // Sublegends show best in the style that a kit with a script has for them.
    let has_script = |kit: &Kit| kit.options.script.is_some();
    let with_script = keyset.kits.get(kit).is_some_and(has_script).then_some(kit);
    let with_script = with_script.or_else(|| keyset.kits.iter().position(has_script));
    let looks_like = with_script.unwrap_or(kit);
    let [letters, words] = [
        style_of(keyset, looks_like, |key| key.legend.chars().count() == 1),
        style_of(keyset, looks_like, |key| has_icon(&key.legend)),
    ];
    let mut specimen = Specimen::new(keyset);
    let (Some(letters), Some(words)) = (letters, words) else {
        return specimen;
    };
    let mut kits = Vec::new();
    for (n, &script) in Script::ALL.iter().enumerate() {
        let options = LegendOptions {
            small_kana: options.small_kana && crate::typography::has_small(script),
            script: Some(script),
            ..options.clone()
        };
        let at = Point::new((n % 2) as f64 * 8.0, (n / 2) as f64 * 1.25);
        let mut block = Block::new(keyset, own, options, at);
        let row = SculptRow::R2;
        block.key(&format!("text:{}", script_name(script)), row, LABEL, &words);
        for letter in LETTERS {
            block.key(letter, row, 1.0, &letters);
        }
        specimen.note(Some(script), &block.problems);
        kits.push(block.kit(script.as_str()));
    }
    specimen.keyset.kits = kits;
    specimen
}

/// The same modifiers as words, as icons and as both, and then those of a kit as it prints them.
#[must_use]
pub fn forms(keyset: &Keyset, own: &NameMap<LegendEntry>, kit: usize) -> Specimen {
    let mut specimen = Specimen::new(keyset);
    let words = style_of(keyset, kit, |key| {
        has_icon(&key.legend) && key.legend != "Enter"
    });
    let enter = style_of(keyset, kit, |key| key.legend == "Enter");
    let (Some(words), Some(enter)) = (words, enter) else {
        return specimen;
    };
    let mut kits = Vec::new();
    for (n, &form) in ModifierForm::ALL.iter().enumerate() {
        let options = LegendOptions {
            mods: form,
            ..LegendOptions::default()
        };
        let mut block = Block::new(keyset, own, options, Point::new(0.0, n as f64));
        for (legend, row, width) in FORMS {
            let row = match row {
                Row::Of(row) => row,
                Row::Bottom => keyset.bottom_row,
            };
            let style = if legend == "Enter" { &enter } else { &words };
            block.key(legend, row, width, style);
        }
        specimen.note(None, &block.problems);
        kits.push(block.kit(form.as_str()));
    }
    let below = kits.len() as f64 + 0.25;
    kits.extend(
        keyset
            .kits
            .get(kit)
            .and_then(|kit| modifiers_of(kit, below)),
    );
    specimen.keyset.kits = kits;
    specimen
}

/// The different modifiers of a kit beside each other, in two rows at most.
fn modifiers_of(kit: &Kit, below: f64) -> Option<Kit> {
    let mut keys: Vec<Key> = Vec::new();
    let mut end = Point::ORIGIN;
    for key in &kit.keys {
        let is_modifier = has_icon(&key.legend) && key.art.is_none();
        let is_flat = (key.cap.height() - 1.0).abs() < 1e-6;
        let same = |own: &Key| own.form == key.form && own.cap == key.cap;
        if !is_modifier || !is_flat || keys.iter().any(same) {
            continue;
        }
        let width = key.cap.width();
        if end.x + width > FORMS_WIDTH + 1e-6 {
            end = Point::new(0.0, end.y + 1.0);
        }
        if end.y > 1.0 {
            break;
        }
        keys.push(Key {
            rect: Rect::from_origin_size(end, (width, 1.0)),
            rotation_deg: 0.0,
            ..key.clone()
        });
        end.x += width;
    }
    (!keys.is_empty()).then(|| Kit {
        at: Point::new(0.0, below),
        keys,
        ..kit.clone()
    })
}

/// One cap by itself.
#[must_use]
pub fn alone(keyset: &Keyset, key: &Key) -> Keyset {
    let mut shown = Specimen::new(keyset).keyset;
    let size = (key.cap.width(), key.cap.height());
    let key = Key {
        index: 0,
        rect: Rect::from_origin_size(Point::ORIGIN, size),
        rotation_deg: 0.0,
        ..key.clone()
    };
    let mut block = Block::empty(keyset);
    block.keys.push(key);
    shown.kits = vec![block.kit("cap")];
    shown.margin = NARROW;
    shown
}

/// A cap that prints one of the legends that a kit's keys can name, though no key does. `None` if there
/// is no such legend, or if it has a problem.
#[must_use]
pub fn printing(keyset: &Keyset, kit: usize, legend: &str) -> Option<Key> {
    let of = keyset.kits.get(kit)?;
    let set = Arc::clone(&of.legends);
    let style = style_of(keyset, kit, |key| key.legend.chars().count() == 1)?;
    let mut block = Block::empty(keyset);
    block.legends = set;
    block.key(legend, SculptRow::R3, 1.0, &style);
    let is_whole = block.problems.is_empty();
    block.keys.pop().filter(|_| is_whole)
}

/// A 1u cap with nothing on it, in the style that a kit's modifiers have.
#[must_use]
pub fn blank(keyset: &Keyset, kit: usize) -> Option<Key> {
    let style = style_of(keyset, kit, |key| has_icon(&key.legend))?;
    let mut block = Block::empty(keyset);
    block.key("Blank", SculptRow::R1, 1.0, &style);
    block.keys.pop()
}

/// The same cap with an icon in the middle of it.
#[must_use]
pub fn with_icon(keyset: &Keyset, kit: usize, icon: &str) -> Option<Key> {
    let icon = IconItem::new(icon, 1.0);
    keyset.context.icon(&icon.icon).ok()?;
    let form = Arc::new(Item::new(icon).at(Anchor::Middle).into());
    let blank = blank(keyset, kit)?;
    Some(Key { form, ..blank })
}

/// The same cap with a novelty that no key wears.
#[must_use]
pub fn wearing(keyset: &Keyset, kit: usize, novelty: Novelty) -> Option<Key> {
    let on_key = Art::from(novelty.name().to_owned());
    let blank = blank(keyset, kit)?;
    Some(keyset.wearing(&blank, Arc::new(novelty), &on_key))
}

/// The style that most keys of a kit have that are like this, or most of the keyset's, or the first.
fn style_of(keyset: &Keyset, kit: usize, is: impl Fn(&Key) -> bool) -> Option<Arc<Style>> {
    let most = |kits: &[Kit]| {
        let mut styles: Vec<(&Arc<Style>, usize)> = Vec::new();
        for key in kits.iter().flat_map(|kit| &kit.keys).filter(|key| is(key)) {
            match styles
                .iter_mut()
                .find(|(style, _)| style.name == key.style.name)
            {
                Some((_, keys)) => *keys += 1,
                None => styles.push((&key.style, 1)),
            }
        }
        // Of two that are as many, the first.
        let most = styles.into_iter().rev().max_by_key(|(_, keys)| *keys);
        most.map(|(style, _)| Arc::clone(style))
    };
    let own = keyset.kits.get(kit..=kit).and_then(most);
    let own = own.or_else(|| most(&keyset.kits));
    own.or_else(|| keyset.styles.first().cloned())
}

impl Specimen {
    /// One without keys, in the colours of a keyset.
    fn new(keyset: &Keyset) -> Self {
        let mut keyset = keyset.clone();
        keyset.kits.clear();
        keyset.placements.clear();
        keyset.cameras.clear();
        keyset.margin = MARGIN;
        Self {
            keyset,
            missing: Vec::new(),
        }
    }

    fn note(&mut self, script: Option<Script>, problems: &[LegendError]) {
        for problem in problems {
            let LegendError::Font(FontError::MissingGlyphs { family, missing }) = problem else {
                continue;
            };
            let of = |own: &&mut Missing| own.script == script && own.face == *family;
            let mut characters: String = missing.iter().map(|glyph| glyph.character).collect();
            if let Some(known) = self.missing.iter_mut().find(of) {
                characters.retain(|character| !known.characters.contains(character));
                known.characters.push_str(&characters);
            } else {
                self.missing.push(Missing {
                    script,
                    face: family.clone(),
                    characters,
                });
            }
        }
    }
}

/// Keys beside each other that print in the same way.
struct Block<'a> {
    keyset: &'a Keyset,
    options: LegendOptions,
    legends: Arc<LegendSet>,
    at: Point,
    keys: Vec<Key>,
    problems: Vec<LegendError>,
}

impl<'a> Block<'a> {
    fn empty(keyset: &'a Keyset) -> Self {
        Self {
            keyset,
            options: LegendOptions::default(),
            legends: Arc::default(),
            at: Point::ORIGIN,
            keys: Vec::new(),
            problems: Vec::new(),
        }
    }

    fn new(
        keyset: &'a Keyset,
        own: &NameMap<LegendEntry>,
        options: LegendOptions,
        at: Point,
    ) -> Self {
        let set = standard(&options, keyset.profile, &keyset.context, KEYSET_FILE);
        let mut set = set.unwrap_or_default();
        let (own, _) = resolve(own, &set, &keyset.context, KEYSET_FILE);
        set.extend(own);
        Self {
            options,
            legends: Arc::new(set),
            at,
            ..Self::empty(keyset)
        }
    }

    /// Put a key at the end.
    fn key(&mut self, legend: &str, row: SculptRow, width: f64, style: &Arc<Style>) {
        let keyset = self.keyset;
        let profile: ProfileId = keyset.profile;
        let shape = CapShape::Plain;
        let homing = usual_homing(profile, legend, shape, &self.options);
        let size = [width, 1.0];
        let cap = CapSpec::new(profile, row, size, shape, homing, false);
        // Every profile has the rows of a usual keyboard.
        let Ok(cap) = cap else { return };
        let form = self.form(legend, &cap);
        let start = self.keys.last().map_or(0.0, |key| key.rect.x1);
        self.keys.push(Key {
            index: self.keys.len(),
            cap,
            rect: Rect::new(start, 0.0, start + width, 1.0),
            rotation_deg: 0.0,
            legend: legend.to_owned(),
            style: Arc::clone(style),
            form: Arc::new(form),
            art: None,
        });
    }

    /// What a legend prints on a cap: nothing if something is wrong with it.
    fn form(&mut self, legend: &str, cap: &CapSpec) -> Form {
        let context = &self.keyset.context;
        let found = find(&self.legends, legend, cap.profile(), context);
        let form = match found {
            Ok(legend) => legend.for_cap(cap).clone(),
            Err(error) => {
                self.problems.push(error);
                return Form::default();
            }
        };
        let items = form.items.iter();
        let wrong: Vec<_> = items
            .filter_map(|item| item.check(&form, context).err())
            .collect();
        if wrong.is_empty() {
            return form;
        }
        self.problems.extend(wrong);
        Form::default()
    }

    fn kit(self, id: &str) -> Kit {
        Kit {
            id: id.to_owned(),
            file: String::new(),
            name: id.to_owned(),
            at: self.at,
            profile: self.keyset.profile,
            options: self.options,
            legends: self.legends,
            keys: self.keys,
        }
    }
}

// ------------------------------------------------------------------------------------------- the atlas

/// The legend atlas of all kits, as an export of them has it.
#[derive(Debug)]
pub struct Atlas {
    /// How many different legends it has.
    pub legends: usize,
    pub size_px: [u32; 2],
    image: LegendAtlas,
    places: BTreeMap<KeyRef, LegendUv>,
}

/// A part of the atlas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cutout {
    pub size_px: [u32; 2],
    pub rgba: Vec<u8>,
}

impl Atlas {
    pub fn of(keyset: &Keyset) -> Result<Self, AtlasError> {
        let caps = keyset.keys().map(|(_, key)| CapLegend {
            name: &key.legend,
            form: &key.form,
            top: key.cap.top_rect().size(),
        });
        let atlas = LegendAtlas::build(&caps.collect::<Vec<_>>(), &keyset.context)?;
        let keys = keyset.keys().map(|(kit, key)| KeyRef {
            kit: kit.id.clone(),
            key: key.index,
        });
        let places = keys.zip(atlas.uvs());
        let places = places.filter_map(|(key, place)| Some((key, place?)));
        Ok(Self {
            legends: atlas.drawings(),
            size_px: atlas.size_px(),
            places: places.collect(),
            image: atlas,
        })
    }

    /// What is round the legend of a key, as wide and tall as this. Where the atlas ends, it is black.
    #[must_use]
    pub fn around(&self, key: &KeyRef, size: [u32; 2]) -> Option<Cutout> {
        let [u0, v0, u1, v1] = self.places.get(key)?.atlas;
        let [width, height] = self.size_px.map(f64::from);
        let middle = [
            f64::midpoint(u0, u1) * width,
            (1.0 - f64::midpoint(v0, v1)) * height,
        ];
        let corner = [0, 1].map(|n| {
            let free = f64::from(self.size_px[n]) - f64::from(size[n]);
            (middle[n] - f64::from(size[n]) / 2.0).clamp(0.0, free.max(0.0)) as usize
        });
        let pixels = self.image.pixels();
        let row = self.size_px[0] as usize;
        let mut rgba = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
        for y in corner[1]..corner[1] + size[1] as usize {
            for x in corner[0]..corner[0] + size[0] as usize {
                let at = (y * row + x) * 3;
                let is_inside = x < row && y < self.size_px[1] as usize;
                let pixel = pixels.get(at..at + 3).filter(|_| is_inside);
                rgba.extend_from_slice(pixel.unwrap_or(&[0; 3]));
                rgba.push(255);
            }
        }
        Some(Cutout {
            size_px: size,
            rgba,
        })
    }
}
