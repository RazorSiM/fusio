//! `keyset.json`: a keycap product.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::de::value::StrDeserializer;
use serde::de::{Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};

use super::common::{
    NameMap, SchemaVersion, at_least_one, is_default, positive, some_positive, string_or_object,
};
use super::layout::LayoutRef;
use super::locale::LocaleRef;
use crate::colour::{HexColour, ParseHexColourError};
use crate::material::{Finish, InkProcess};
use crate::profile::{ProfileId, SculptRow};
use crate::registry::registry;
use crate::surface::legends::Script;
use crate::surface::{Anchor, InkChannel};

/// A keyset: one keycap product, with its colours, styles, legends, kits and keyboards.
///
/// Its folder holds everything it uses: `kits/<name>.json`, `icons/<name>.svg`,
/// `novelties/<name>.svg`, `layouts/<name>.json` and fonts. Paths are relative to that folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Fusio keyset")]
pub struct KeysetFile {
    /// Where this file's JSON Schema is, for editors.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: SchemaVersion,
    /// The keyset's name.
    pub name: String,
    /// The profile of all its caps.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = ProfileId::default()))]
    pub profile: ProfileId,
    /// The sculpt row of the caps in front of the lower letters, one that the profile has (left out: the
    /// usual one, R4 for `cherry` and R3 for `sa`). A layout's seats there want caps of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom_row: Option<SculptRow>,
    /// The colours, by name (which does not start with `#`): what a cap's top measures, and its
    /// plastic.
    pub palette: NameMap<PaletteColour>,
    /// The styles, by name: which colours a key's cap and legends have.
    pub styles: NameMap<Style>,
    /// Other colour schemes for the same kits, by name: new or overridden colours, styles and
    /// backdrop. The keyset's own palette is `default`, which cannot be used as a name here.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub colourways: NameMap<Colourway>,
    /// The faces legends are set in.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fonts: Fonts,
    /// Shapes drawn instead of a font's or an icon's wherever a legend prints them: by a single
    /// character (one the font lacks, too), or by the name of a built-in icon.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub glyphs: NameMap<Glyph>,
    /// More icons for legends, by name, besides the built-in ones and the files in `icons/`.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub icons: NameMap<IconShape>,
    /// Legends by the id keys name them with: new ones, or others for standard ids.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub legends: NameMap<LegendEntry>,
    /// The kits, and where each lies on the kit sheet.
    pub kits: Vec<KitEntry>,
    /// The colour behind the caps on a kit sheet: a palette colour's name, or `#RRGGBB`.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = ColourRef::default()))]
    pub backdrop: ColourRef,
    /// The kit sheet's pictures: a name, and the kits it shows. Left out: one for each kit, under
    /// the kit's name, and `Overview` with all of them if there are several.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub cameras: NameMap<Vec<String>>,
    /// Width and height of each of those pictures, in pixels.
    #[serde(
        default = "default_size",
        skip_serializing_if = "is_default_size",
        deserialize_with = "size_in_pixels"
    )]
    #[schemars(extend("default" = default_size(), "items" = {"type": "integer", "minimum": 1}))]
    pub size: [u32; 2],
    /// The least backdrop round the kits in a picture, in units.
    #[serde(
        default = "default_margin",
        skip_serializing_if = "is_default_margin",
        deserialize_with = "not_negative"
    )]
    #[schemars(extend("default" = default_margin(), "minimum" = 0))]
    pub margin: f64,
    /// Keyboards wearing the caps of these kits, by name.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub placements: NameMap<Placement>,
}

const fn default_size() -> [u32; 2] {
    [4000, 3000]
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_default_size(size: &[u32; 2]) -> bool {
    *size == default_size()
}

fn size_in_pixels<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u32; 2], D::Error> {
    let size = <[u32; 2]>::deserialize(deserializer)?;
    if size.contains(&0) {
        return Err(D::Error::custom("a picture has at least 1 pixel"));
    }
    Ok(size)
}

const fn default_margin() -> f64 {
    0.5
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    clippy::float_cmp,
    reason = "serde passes a reference; the default is exact"
)]
fn is_default_margin(margin: &f64) -> bool {
    *margin == default_margin()
}

fn not_negative<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let value = f64::deserialize(deserializer)?;
    if value >= 0.0 {
        Ok(value)
    } else {
        Err(D::Error::custom(format!("{value} is less than 0")))
    }
}

// ------------------------------------------------------------------------------------ colours

/// A palette colour: `"#RRGGBB"`, or with its plastic, `{"hex": "#RRGGBB", "finish": "metallic"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(from = "PaletteColourForm", into = "PaletteColourForm")]
pub struct PaletteColour {
    pub hex: HexColour,
    pub finish: Finish,
    /// What the colour is called on a physical swatch, such as `RAL 9001`.
    pub swatch: Option<String>,
}

impl From<HexColour> for PaletteColour {
    fn from(hex: HexColour) -> Self {
        Self {
            hex,
            finish: Finish::Solid,
            swatch: None,
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
enum PaletteColourForm {
    Hex(HexColour),
    Full(FullPaletteColour),
}

/// A colour with its plastic.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FullPaletteColour {
    hex: HexColour,
    /// The plastic a cap or a doubleshot ink of this colour is moulded from.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = Finish::default()))]
    finish: Finish,
    /// The physical swatch to compare it with, as its maker calls it: `RAL 9001`, `Pantone 432 C`.
    /// Nothing is calculated from it.
    #[serde(
        rename = "ref",
        default,
        deserialize_with = "swatch_name",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(length(min = 1))]
    swatch: Option<String>,
}

fn swatch_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(deserializer)?;
    if name.trim().is_empty() {
        return Err(D::Error::custom(
            "it is empty: leave it out if there is no swatch",
        ));
    }
    Ok(Some(name))
}

impl From<HexColour> for PaletteColourForm {
    fn from(hex: HexColour) -> Self {
        Self::Hex(hex)
    }
}

impl From<FullPaletteColour> for PaletteColourForm {
    fn from(colour: FullPaletteColour) -> Self {
        Self::Full(colour)
    }
}

impl<'de> Deserialize<'de> for PaletteColourForm {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        string_or_object::<_, HexColour, FullPaletteColour, _>(deserializer)
    }
}

impl From<PaletteColourForm> for PaletteColour {
    fn from(form: PaletteColourForm) -> Self {
        match form {
            PaletteColourForm::Hex(hex) => hex.into(),
            PaletteColourForm::Full(FullPaletteColour {
                hex,
                finish,
                swatch,
            }) => Self {
                hex,
                finish,
                swatch,
            },
        }
    }
}

impl From<PaletteColour> for PaletteColourForm {
    fn from(colour: PaletteColour) -> Self {
        let PaletteColour {
            hex,
            finish,
            swatch,
        } = colour;
        // A file with an empty one could not be read again.
        let swatch = swatch.filter(|name| !name.trim().is_empty());
        if finish == Finish::Solid && swatch.is_none() {
            return Self::Hex(hex);
        }
        Self::Full(FullPaletteColour {
            hex,
            finish,
            swatch,
        })
    }
}

/// A colour by its palette name, or its own `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(inline, extend("pattern" = "^(#[0-9A-Fa-f]{6}|[^#].*)$"))]
pub enum ColourRef {
    Hex(HexColour),
    Name(String),
}

impl Default for ColourRef {
    /// Black.
    fn default() -> Self {
        Self::Hex(HexColour::new(0, 0, 0))
    }
}

impl FromStr for ColourRef {
    type Err = ParseHexColourError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.is_empty() || text.starts_with('#') {
            text.parse().map(Self::Hex)
        } else {
            Ok(Self::Name(text.to_owned()))
        }
    }
}

impl TryFrom<String> for ColourRef {
    type Error = ParseHexColourError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<ColourRef> for String {
    fn from(colour: ColourRef) -> Self {
        match colour {
            ColourRef::Hex(hex) => hex.into(),
            ColourRef::Name(name) => name,
        }
    }
}

impl fmt::Display for ColourRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Hex(hex) => hex.fmt(f),
            Self::Name(name) => name.fmt(f),
        }
    }
}

/// A style: the palette colours of a cap and its inks, and how each ink is made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Style {
    /// The cap's colour.
    pub cap: String,
    /// The legend's colour.
    pub legend: String,
    /// The first sublegend's colour (left out: the legend's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// The second sublegend's colour (left out: the legend's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub2: Option<String>,
    /// How inks are made, where it is not the usual way: a legend is doubleshot, and so is a
    /// sublegend in its colour; a sublegend in a colour of its own is uv-print.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(extend("propertyNames" = {"enum": InkChannel::ALL}))]
    pub process: BTreeMap<InkChannel, InkProcess>,
}

impl Style {
    /// The palette name of an ink's colour.
    #[must_use]
    pub fn ink(&self, ink: InkChannel) -> &str {
        let own = match ink {
            InkChannel::Legend => None,
            InkChannel::Sub => self.sub.as_deref(),
            InkChannel::Sub2 => self.sub2.as_deref(),
        };
        own.unwrap_or(&self.legend)
    }

    /// How an ink is made: as the style says, else moulded, unless it is a further colour, which
    /// is printed.
    #[must_use]
    pub fn process(&self, ink: InkChannel) -> InkProcess {
        let usual = if self.ink(ink) == self.legend {
            InkProcess::Doubleshot
        } else {
            InkProcess::UvPrint
        };
        self.process.get(&ink).copied().unwrap_or(usual)
    }
}

/// A colourway: new or overridden palette colours, styles and backdrop on top of the keyset's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Colourway {
    /// Palette colours to add (for this colourway's styles or backdrop) or override by name.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub palette: NameMap<PaletteColour>,
    /// Styles to replace, by style name. Left-out styles keep the keyset's own definition,
    /// resolved against this colourway's palette.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub styles: NameMap<Style>,
    /// The colour behind the caps on a kit sheet (left out: the keyset's `backdrop`, resolved
    /// against this colourway's palette).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<ColourRef>,
}

// ------------------------------------------------------------------------------------ legends

/// The faces legends are set in: the bundled ones, or font files of the keyset's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fonts {
    /// The keyset's own faces, by the name to use them under.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub faces: NameMap<FontFace>,
    /// The face of every legend that has no other (left out: Fusio Sans).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// The faces of scripts' sublegends, where not the bundled one for the script.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(extend("propertyNames" = {"enum": Script::ALL}))]
    pub scripts: BTreeMap<Script, String>,
}

/// A font file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FontFace {
    /// The `.ttf` or `.otf` file.
    pub file: String,
    /// The weight to set a variable font at (left out: the font's own default).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "font_weight"
    )]
    #[schemars(range(min = 1, max = 1000))]
    pub weight: Option<u16>,
}

fn font_weight<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u16>, D::Error> {
    let weight = u16::deserialize(deserializer)?;
    if (1..=1000).contains(&weight) {
        Ok(Some(weight))
    } else {
        Err(D::Error::custom(format!(
            "weight {weight} is not from 1 to 1000"
        )))
    }
}

/// A character's or an icon's shape: a path written here, or an SVG file.
///
/// A character's view box is its cell in a line of text. It is scaled so that its height is that
/// of a capital letter; its bottom edge is the baseline and its width the space the character
/// takes. The shape may reach outside it, as a comma's tail does. An icon's view box is scaled to
/// the icon's own height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "GlyphFields", into = "GlyphFields")]
pub enum Glyph {
    Path { path: String, view_box: [f64; 4] },
    File(String),
}

/// A glyph as its file has it: `path` and `view_box`, or `file`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [{"required": ["path", "view_box"]}, {"required": ["file"]}]))]
struct GlyphFields {
    /// The filled outline as SVG path data, `M ... Z`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    /// The path's view box, as an SVG's: left, top, width and height, y down.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "some_view_box"
    )]
    #[schemars(extend("prefixItems" = view_box_items()))]
    view_box: Option<[f64; 4]>,
    /// An SVG file such as `icons/arrow.svg`, with a view box of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
}

impl TryFrom<GlyphFields> for Glyph {
    type Error = &'static str;

    fn try_from(fields: GlyphFields) -> Result<Self, Self::Error> {
        match fields {
            GlyphFields {
                path: Some(path),
                view_box: Some(view_box),
                file: None,
            } => Ok(Self::Path { path, view_box }),
            GlyphFields {
                path: None,
                view_box: None,
                file: Some(file),
            } => Ok(Self::File(file)),
            _ => Err("a glyph is a path with its view_box, or a file"),
        }
    }
}

impl From<Glyph> for GlyphFields {
    fn from(glyph: Glyph) -> Self {
        let (path, view_box, file) = match glyph {
            Glyph::Path { path, view_box } => (Some(path), Some(view_box), None),
            Glyph::File(file) => (None, None, Some(file)),
        };
        Self {
            path,
            view_box,
            file,
        }
    }
}

fn view_box<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[f64; 4], D::Error> {
    let view_box = <[f64; 4]>::deserialize(deserializer)?;
    let [_, _, width, height] = view_box;
    if width > 0.0 && height > 0.0 {
        Ok(view_box)
    } else {
        Err(D::Error::custom(
            "a view box is [left, top, width, height], width and height more than 0",
        ))
    }
}

fn some_view_box<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<[f64; 4]>, D::Error> {
    view_box(deserializer).map(Some)
}

fn view_box_items() -> Value {
    let place = json!({"type": "number"});
    let size = json!({"type": "number", "exclusiveMinimum": 0});
    json!([place, place, size, size])
}

/// An icon in one colour, the ink's, drawn as a path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IconShape {
    /// The filled outline as SVG path data, `M ... Z`.
    pub path: String,
    /// The path's view box, as an SVG's: left, top, width and height, y down.
    #[serde(deserialize_with = "view_box")]
    #[schemars(extend("prefixItems" = view_box_items()))]
    pub view_box: [f64; 4],
    /// The height the view box prints at, in millimetres, where a legend gives the icon size 1.
    #[serde(deserialize_with = "positive")]
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub height_mm: f64,
}

/// A legend: one text or icon with where it goes, a list of such `items`, or a `base` legend with
/// items to `add` to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "LegendFields", into = "LegendFields")]
pub enum LegendEntry {
    /// Drawn from nothing. A single text or icon is a list of one.
    Items {
        items: Vec<LegendItem>,
        inset: Option<[f64; 2]>,
        spacing: f64,
        family: Option<String>,
    },
    /// Another legend with items on top, in every form it takes.
    Extended { base: String, add: Vec<LegendItem> },
}

/// A legend as its file has it.
#[derive(Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [
    {"required": ["text"]},
    {"required": ["icon"]},
    {"required": ["items"], "properties": {
        "size": false, "at": false, "dx": false, "dy": false, "ink": false, "centred": false,
    }},
    {"required": ["base", "add"], "properties": {
        "size": false, "at": false, "dx": false, "dy": false, "ink": false, "centred": false,
        "inset": false, "spacing": false, "family": false,
    }},
]))]
struct LegendFields {
    /// What to print; `\n` starts a new line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    text: Option<String>,
    /// The icon to print: a built-in one, one of `icons`, or a file `icons/<name>.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    icon: Option<String>,
    /// A text's type size in millimetres (left out: the modifiers'), or how many times its
    /// natural size an icon is (left out: 1).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "some_positive"
    )]
    #[schemars(extend("exclusiveMinimum" = 0))]
    size: Option<f64>,
    /// Where on the printed top it hangs (left out: `tl`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<Anchor>,
    /// Then moved to the right, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dx: Option<f64>,
    /// Then moved to the front, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dy: Option<f64>,
    /// The ink it prints in (left out: `legend`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ink: Option<InkChannel>,
    /// Whether a text hangs by its middle instead of its edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    centred: Option<bool>,
    /// Several texts and icons, each with a place of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    items: Option<Vec<LegendItem>>,
    /// The id of the legend to build on, as the key's kit prints it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<String>,
    /// What to print besides the base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    add: Option<Vec<LegendItem>>,
    /// How far the ink stays from the printed top's sides and from its back and front, in
    /// millimetres (left out: as the standard letters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inset: Option<[f64; 2]>,
    /// More space between letters, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spacing: Option<f64>,
    /// The face of its texts (left out: the keyset's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    family: Option<String>,
}

/// Why fields do not add up to a legend.
const LEGEND_FORMS: &str = "a legend is one text or icon with its place, or items, or a base \
                            with items to add (and nothing else)";

impl TryFrom<LegendFields> for LegendEntry {
    type Error = &'static str;

    fn try_from(fields: LegendFields) -> Result<Self, Self::Error> {
        let LegendFields {
            text,
            icon,
            size,
            at,
            dx,
            dy,
            ink,
            centred,
            items,
            base,
            add,
            inset,
            spacing,
            family,
        } = fields;
        let one = text.is_some() || icon.is_some();
        let placed = size.is_some()
            || at.is_some()
            || dx.is_some()
            || dy.is_some()
            || ink.is_some()
            || centred.is_some();
        let set = inset.is_some() || spacing.is_some() || family.is_some();
        let items = match (one, items, base, add) {
            (true, None, None, None) => vec![LegendItem {
                content: LegendContent::from_fields(text, icon)?,
                size,
                at: at.unwrap_or_default(),
                dx: dx.unwrap_or_default(),
                dy: dy.unwrap_or_default(),
                ink: ink.unwrap_or_default(),
                family: None,
                centred: centred.unwrap_or_default(),
            }],
            (false, Some(items), None, None) if !placed => items,
            (false, None, Some(base), Some(add)) if !placed && !set && !add.is_empty() => {
                return Ok(Self::Extended { base, add });
            }
            _ => return Err(LEGEND_FORMS),
        };
        Ok(Self::Items {
            items,
            inset,
            spacing: spacing.unwrap_or_default(),
            family,
        })
    }
}

impl From<LegendEntry> for LegendFields {
    fn from(legend: LegendEntry) -> Self {
        fn unusual<T: Default + PartialEq>(value: T) -> Option<T> {
            (value != T::default()).then_some(value)
        }

        match legend {
            LegendEntry::Extended { base, add } => Self {
                base: Some(base),
                add: Some(add),
                ..Self::default()
            },
            LegendEntry::Items {
                mut items,
                inset,
                spacing,
                family,
            } => {
                let set = Self {
                    inset,
                    spacing: unusual(spacing),
                    family,
                    ..Self::default()
                };
                if items.len() != 1 || items[0].family.is_some() {
                    return Self {
                        items: Some(items),
                        ..set
                    };
                }
                let item = items.remove(0);
                let (text, icon) = item.content.into_fields();
                Self {
                    text,
                    icon,
                    size: item.size,
                    at: unusual(item.at),
                    dx: unusual(item.dx),
                    dy: unusual(item.dy),
                    ink: unusual(item.ink),
                    centred: unusual(item.centred),
                    ..set
                }
            }
        }
    }
}

/// One text or icon of a legend, with where it goes and its ink.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "ItemFields", into = "ItemFields")]
pub struct LegendItem {
    pub content: LegendContent,
    /// A text's type size in millimetres (none: the modifiers'), or how many times its natural
    /// size an icon is (none: 1).
    pub size: Option<f64>,
    pub at: Anchor,
    /// Millimetres to the right of where it hangs.
    pub dx: f64,
    /// Millimetres to the front of where it hangs.
    pub dy: f64,
    pub ink: InkChannel,
    /// A text's face, if not the legend's.
    pub family: Option<String>,
    /// Whether a text hangs by its middle instead of its edge.
    pub centred: bool,
}

/// What a legend item prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegendContent {
    /// Text; `\n` starts a new line.
    Text(String),
    /// An icon, by name: built in, the keyset's `icons`, or its file `icons/<name>.svg`.
    Icon(String),
}

impl LegendContent {
    fn from_fields(text: Option<String>, icon: Option<String>) -> Result<Self, &'static str> {
        match (text, icon) {
            (Some(text), None) if !text.is_empty() => Ok(Self::Text(text)),
            (None, Some(icon)) if !icon.is_empty() => Ok(Self::Icon(icon)),
            _ => Err("a legend item is a text or an icon: one of them, and not empty"),
        }
    }

    fn into_fields(self) -> (Option<String>, Option<String>) {
        match self {
            Self::Text(text) => (Some(text), None),
            Self::Icon(icon) => (None, Some(icon)),
        }
    }
}

/// A legend item as its file has it.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [{"required": ["text"]}, {"required": ["icon"]}]))]
struct ItemFields {
    /// What to print; `\n` starts a new line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    text: Option<String>,
    /// The icon to print: a built-in one, one of `icons`, or a file `icons/<name>.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    icon: Option<String>,
    /// A text's type size in millimetres (left out: the modifiers'), or how many times its
    /// natural size an icon is (left out: 1).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "some_positive"
    )]
    #[schemars(extend("exclusiveMinimum" = 0))]
    size: Option<f64>,
    /// Where on the printed top it hangs.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = Anchor::default()))]
    at: Anchor,
    /// Then moved to the right, in millimetres.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = 0))]
    dx: f64,
    /// Then moved to the front, in millimetres.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = 0))]
    dy: f64,
    /// The ink it prints in.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = InkChannel::default()))]
    ink: InkChannel,
    /// A text's face (left out: the legend's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    family: Option<String>,
    /// Whether a text hangs by its middle instead of its edge.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    centred: bool,
}

impl TryFrom<ItemFields> for LegendItem {
    type Error = &'static str;

    fn try_from(fields: ItemFields) -> Result<Self, Self::Error> {
        Ok(Self {
            content: LegendContent::from_fields(fields.text, fields.icon)?,
            size: fields.size,
            at: fields.at,
            dx: fields.dx,
            dy: fields.dy,
            ink: fields.ink,
            family: fields.family,
            centred: fields.centred,
        })
    }
}

impl From<LegendItem> for ItemFields {
    fn from(item: LegendItem) -> Self {
        let (text, icon) = item.content.into_fields();
        Self {
            text,
            icon,
            size: item.size,
            at: item.at,
            dx: item.dx,
            dy: item.dy,
            ink: item.ink,
            family: item.family,
            centred: item.centred,
        }
    }
}

// ------------------------------------------------------------------------- kits and placements

/// A kit of the keyset and its place on the kit sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KitEntry {
    /// The kit's file name: `base` for `kits/base.json`.
    pub kit: String,
    /// The place of the kit's top-left corner on the kit sheet, in units (x right, y down).
    pub at: [f64; 2],
}

/// A keyboard layout whose seats take caps from the kits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub layout: LayoutRef,
    /// Optional ISO national layout to apply to the board's physical ISO seats: a built-in locale
    /// such as `de`, `fr`, `uk`, or a file such as `locales/ro.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<LocaleRef>,
    /// The kits (by file name) that seats take caps from, the first choice first.
    #[serde(deserialize_with = "at_least_one")]
    #[schemars(length(min = 1))]
    pub kits: Vec<String>,
    /// The style of caps made up for the seats that no kit covers (left out: such a seat is a
    /// problem).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Legend id to the kit (by file name) that seats of that legend try before the others.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub swap: NameMap<String>,
    /// Where the camera stands that takes the keyboard's picture, or a list for a picture from each.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = KeyboardCamera::default()))]
    pub camera: KeyboardCameras,
    /// The colour of the keyboard's case: a colour name from `palette` or a `#RRGGBB` hex value
    /// (beats the layout's own case colour; left out: the layout's colour; ignored if the layout
    /// has no case).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<ColourRef>,
}

/// The cameras that take a keyboard's pictures, each once. There is at least one.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[schemars(inline, with = "KeyboardCamerasForm")]
pub struct KeyboardCameras(Vec<KeyboardCamera>);

/// One camera by its name, or several.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[expect(dead_code, reason = "it only describes what a file can say")]
enum KeyboardCamerasForm {
    One(KeyboardCamera),
    Several(#[schemars(length(min = 1), extend("uniqueItems" = true))] Vec<KeyboardCamera>),
}

impl KeyboardCameras {
    /// These cameras. `None` if there is none, or one of them twice.
    #[must_use]
    pub fn new(cameras: Vec<KeyboardCamera>) -> Option<Self> {
        let is_twice = |(n, camera): (usize, &KeyboardCamera)| cameras[..n].contains(camera);
        let any_twice = cameras.iter().enumerate().any(is_twice);
        (!cameras.is_empty() && !any_twice).then_some(Self(cameras))
    }

    /// In the file's order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = KeyboardCamera> {
        self.0.iter().copied()
    }

    #[must_use]
    pub fn has_several(&self) -> bool {
        self.0.len() > 1
    }

    /// What the keyboard's pictures are called: after its placement, and if there are several, after
    /// the camera too. `desk`, or `desk_right` and `desk_front`.
    pub fn pictures_of(&self, placement: &str) -> impl Iterator<Item = String> {
        let several = self.has_several();
        self.iter().map(move |camera| {
            if several {
                format!("{placement}_{camera}")
            } else {
                placement.to_owned()
            }
        })
    }
}

impl Default for KeyboardCameras {
    fn default() -> Self {
        KeyboardCamera::default().into()
    }
}

impl From<KeyboardCamera> for KeyboardCameras {
    fn from(camera: KeyboardCamera) -> Self {
        Self(vec![camera])
    }
}

impl Serialize for KeyboardCameras {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0[..] {
            [one] => one.serialize(serializer),
            several => several.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for KeyboardCameras {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Forms;

        impl<'de> Visitor<'de> for Forms {
            type Value = KeyboardCameras;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("the name of a camera, or a list of them")
            }

            fn visit_str<E: Error>(self, name: &str) -> Result<KeyboardCameras, E> {
                KeyboardCamera::deserialize(StrDeserializer::new(name)).map(Into::into)
            }

            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut list: A,
            ) -> Result<KeyboardCameras, A::Error> {
                let mut cameras = Vec::new();
                while let Some(camera) = list.next_element::<KeyboardCamera>()? {
                    if cameras.contains(&camera) {
                        return Err(A::Error::custom(format!("'{camera}' is there twice")));
                    }
                    cameras.push(camera);
                }
                let cameras = KeyboardCameras::new(cameras);
                cameras.ok_or_else(|| A::Error::custom("the list is empty: it needs at least one"))
            }
        }

        deserializer.deserialize_any(Forms)
    }
}

registry! {
    /// Where the camera stands that takes the picture of a keyboard.
    #[derive(Default)]
    pub enum KeyboardCamera ("camera") {
        /// A little to the typist's right, rather low.
        #[default]
        Right = "right",
        /// To the typist's left, rather low.
        Left = "left",
        /// Higher up and a little to the left: more of the caps' tops, less of their fronts.
        High = "high",
        /// Straight in front of the keyboard, high up.
        Front = "front",
    }
}
