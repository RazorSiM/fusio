//! A kit's keys, resolved, and laying out a kit file from Rust.

use std::sync::Arc;

use kurbo::{Point, Rect};

use super::footprint::Footprint;
use crate::JsonPath;
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, Homing, ProfileId, SculptRow};
use crate::schema::{Inks, KeyEntry, KeyHoming, KitFile, LegendOptions, ResolvedColour};
use crate::surface::legends::model::{Form, LegendSet};
use crate::surface::novelties::Novelty;

/// A kit of a keyset, everything its file names looked up.
#[derive(Debug, Clone)]
pub struct Kit {
    /// Its file's name without `.json`: what cameras and placements call it.
    pub id: String,
    /// Its file, relative to the keyset's folder: where problems with it are.
    pub file: String,
    /// Its name, for people.
    pub name: String,
    /// Where its origin is on the kit sheet, in units (y down). Keys count from there.
    pub at: Point,
    /// The profile of its caps.
    pub profile: ProfileId,
    /// How it prints the standard legends.
    pub options: LegendOptions,
    /// Every legend that a key of it can name: the standard ones as `options` ask for them, with the
    /// keyset's own. [`standard::find`](crate::surface::legends::standard::find) looks one up.
    pub legends: Arc<LegendSet>,
    /// In the file's order.
    pub keys: Vec<Key>,
}

impl Kit {
    /// The box round its keys, in units from its origin.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        let boxes = self.keys.iter().map(|key| key.footprint().bounds());
        boxes.reduce(|a, b| a.union(b)).unwrap_or_default()
    }
}

/// A key of a kit: a cap, where it lies, and what it prints.
#[derive(Debug, Clone)]
pub struct Key {
    /// Its place in the file's `keys`.
    pub index: usize,
    pub cap: CapSpec,
    /// The box round its footprint before it is turned, in units from the kit's origin (y down).
    pub rect: Rect,
    /// How far it is turned about the middle of that box, in degrees clockwise from above.
    pub rotation_deg: f64,
    /// The id of its legend, as the file has it. A key with a novelty goes by it as well.
    pub legend: String,
    pub style: Arc<Style>,
    /// What it prints. Keys that print the same share it.
    pub form: Arc<Form>,
    /// The novelty that this is, if it is one.
    pub art: Option<KeyArt>,
}

/// A novelty on a key. Where it hangs is in the key's form.
#[derive(Debug, Clone)]
pub struct KeyArt {
    pub novelty: Arc<Novelty>,
    /// The key's inks: the novelty's own, and the style's where it has none.
    pub inks: Inks,
}

impl Key {
    /// Its place in the kit's file, `keys[12]`.
    #[must_use]
    pub fn path(&self) -> JsonPath {
        JsonPath::root().key("keys").index(self.index)
    }

    /// The colours it prints in, and how each is made: its style's, or its novelty's.
    #[must_use]
    pub fn inks(&self) -> &Inks {
        let art = self.art.as_ref();
        art.map_or(&self.style.inks, |art| &art.inks)
    }

    /// What it covers of the kit, in units from the kit's origin.
    #[must_use]
    pub fn footprint(&self) -> Footprint {
        let middle = self.rect.center();
        Footprint::new(&self.cap, self.rect.origin(), self.rotation_deg, middle)
    }
}

/// A style with its colours looked up.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub name: String,
    /// The cap's colour and plastic.
    pub cap: ResolvedColour,
    pub inks: Inks,
}

// ---------------------------------------------------------------------- what keys need not say

/// The shape of a key that does not say it, by its legend.
#[must_use]
pub fn usual_shape(legend: &str) -> CapShape {
    if legend == "Space" {
        CapShape::Convex
    } else {
        CapShape::Plain
    }
}

/// The homing of a key that does not say it, by its legend and how its kit prints: that of the
/// profile on F, J and the numpad's 5. With a script, F and J are scooped, as a bar would run through
/// the sublegend.
#[must_use]
pub fn usual_homing(
    profile: ProfileId,
    legend: &str,
    shape: CapShape,
    options: &LegendOptions,
) -> Option<Homing> {
    match legend {
        _ if shape != CapShape::Plain => None,
        "F" | "J" if options.script.is_some() => Some(Homing::Scoop),
        "F" | "J" | "Num 5" => Some(profile.profile().homing),
        _ => None,
    }
}

impl KeyEntry {
    /// Its cap's shape: as it says, else the usual one.
    #[must_use]
    pub fn cap_shape(&self) -> CapShape {
        self.shape.unwrap_or_else(|| usual_shape(&self.legend))
    }

    /// The legend options that apply to this key: its own `prints` script settings if present
    /// (with literal `prints.text` or `prints.blank` clearing script sublegends so homing stays
    /// standard), otherwise the kit's `options`.
    #[must_use]
    pub fn effective_options(&self, kit: &LegendOptions) -> LegendOptions {
        match &self.prints {
            Some(prints) if prints.text.is_some() || prints.blank => LegendOptions {
                script: None,
                script_only: false,
                small_kana: false,
                ..kit.clone()
            },
            Some(prints) => LegendOptions {
                script: prints.script,
                script_only: prints.script_only,
                small_kana: prints.small_kana,
                ..kit.clone()
            },
            None => kit.clone(),
        }
    }

    /// Its cap's homing in a kit of this profile with these options: as it says, else the usual one.
    #[must_use]
    pub fn cap_homing(&self, profile: ProfileId, options: &LegendOptions) -> Option<Homing> {
        let options = self.effective_options(options);
        self.homing.map_or_else(
            || usual_homing(profile, &self.legend, self.cap_shape(), &options),
            KeyHoming::into,
        )
    }
}

// ----------------------------------------------------------------------------------- building

/// Lays out a kit file row by row, each key where the one before it ends.
///
/// ```
/// use fusio_core::kit::kit::KitBuilder;
/// use fusio_core::profile::{CapShape, SculptRow};
///
/// let mut kit = KitBuilder::new("Home row");
/// kit.row(0.0, 0.0, SculptRow::R3, "mod")
///     .wide(1.75, "Caps Lock")
///     .style("alpha")
///     .keys(["A", "S", "D"])
///     .gap(0.5)
///     .add("Enter", |key| {
///         (key.w, key.h, key.shape) = (1.5, 2.0, Some(CapShape::Iso));
///     });
/// let kit = kit.build();
/// assert_eq!((kit.keys[1].x, kit.keys[4].x), (1.75, 5.25));
/// println!("{}", fusio_core::schema::write(&kit)?);
/// # Ok::<(), fusio_core::FusioError>(())
/// ```
#[derive(Debug, Clone)]
pub struct KitBuilder(KitFile);

impl KitBuilder {
    /// A kit without keys, which prints the standard legends in the usual way.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self(KitFile {
            name: name.into(),
            ..KitFile::default()
        })
    }

    /// Start a row of keys with its left end at `x` and its back edge at `y`, in units.
    pub fn row(
        &mut self,
        x: f64,
        y: f64,
        row: SculptRow,
        style: impl Into<String>,
    ) -> RowBuilder<'_> {
        RowBuilder {
            keys: &mut self.0.keys,
            x,
            y,
            row,
            style: style.into(),
        }
    }

    /// The kit file. [`schema::write`](crate::schema::write) turns it into text.
    #[must_use]
    pub fn build(self) -> KitFile {
        self.0
    }
}

/// A row that keys are added to from left to right.
#[derive(Debug)]
pub struct RowBuilder<'a> {
    keys: &'a mut Vec<KeyEntry>,
    x: f64,
    y: f64,
    row: SculptRow,
    style: String,
}

impl RowBuilder<'_> {
    /// Give the keys from here on another style.
    pub fn style(&mut self, style: impl Into<String>) -> &mut Self {
        self.style = style.into();
        self
    }

    /// Leave a gap, in units.
    pub fn gap(&mut self, width: f64) -> &mut Self {
        self.x += width;
        self
    }

    /// Add 1u keys with these legends.
    pub fn keys<L: Into<String>>(&mut self, legends: impl IntoIterator<Item = L>) -> &mut Self {
        for legend in legends {
            self.wide(1.0, legend);
        }
        self
    }

    /// Add a key of a width.
    pub fn wide(&mut self, width: f64, legend: impl Into<String>) -> &mut Self {
        self.add(legend, |key| key.w = width)
    }

    /// Add a key and change whatever is special about it. The next key starts where it ends.
    pub fn add(
        &mut self,
        legend: impl Into<String>,
        change: impl FnOnce(&mut KeyEntry),
    ) -> &mut Self {
        let mut key = KeyEntry::new(self.x, self.y, self.row, self.style.as_str(), legend);
        change(&mut key);
        self.x += key.w;
        self.keys.push(key);
        self
    }
}
