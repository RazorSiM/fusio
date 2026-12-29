//! Font loading: glyph outlines, metrics, variable weights and charset checks.
//!
//! A [`FontLibrary`] holds the fonts Fusio ships and the ones a project brings, by family name. A
//! [`Face`] is one of them at one weight, and sets lines of text as outlines: each glyph's advance
//! plus the letter spacing, no kerning. Coordinates are SVG's (x right, y down) with the origin on
//! the baseline; a glyph on its own is measured in ems, a line of text in the unit of its size.
//!
//! Only these fonts are ever used. A character a font lacks is an error that names it, never a
//! glyph borrowed from another font.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use kurbo::{Affine, BezPath, ParamCurve, ParamCurveExtrema, PathEl, Point, Rect, Shape, Vec2};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::pen::PathStyle;
use skrifa::outline::{DrawSettings, OutlineGlyphFormat, OutlinePen};
use skrifa::raw::ps::Transform;
use skrifa::raw::ps::cff::CffFontRef;
use skrifa::raw::ps::charstring::NopFilterSink;
use skrifa::raw::types::F48Dot16;
use skrifa::raw::{FontRef, ReadError, TableProvider};
use skrifa::string::StringId;
use skrifa::{GlyphId, MetadataProvider, Tag};

use crate::Diagnostic;
use crate::registry::registry;

const WEIGHT_AXIS: Tag = Tag::new(b"wght");

registry! {
    /// A font Fusio ships, by its family name.
    pub enum BundledFont ("font") {
        /// Latin, Cyrillic and Greek legends.
        FusioSans = "Fusio Sans",
        /// Monolinear rounded legends for spherical keycaps.
        FusioGorton = "Fusio Gorton",
        /// Labels on kit sheets and previews.
        Jost = "Jost",
        /// Hiragana and Japanese words.
        NotoSansJp = "Noto Sans JP",
        /// Hangul.
        NotoSansKr = "Noto Sans KR",
        /// Katakana and kanji beside them, in Bold.
        RoundedMplus = "Rounded Mplus 1c",
        /// Kana beside the letters of spherical keycaps.
        RoundedMplusMedium = "Rounded Mplus 1c Medium",
        /// Kana alone on spherical keycaps.
        RoundedMplusRegular = "Rounded Mplus 1c Regular",
    }
}

macro_rules! bundled_font {
    ($path:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/",
            $path
        ))
    };
}

impl BundledFont {
    fn data(self) -> &'static [u8] {
        match self {
            Self::FusioSans => bundled_font!("FusioSans/FusioSans-Bold.otf"),
            Self::FusioGorton => bundled_font!("FusioGorton/FusioGorton[wght].ttf"),
            Self::Jost => bundled_font!("Jost/Jost[wght].ttf"),
            Self::NotoSansJp => bundled_font!("NotoSansJP/NotoSansJP[wght].ttf"),
            Self::NotoSansKr => bundled_font!("NotoSansKR/NotoSansKR[wght].ttf"),
            Self::RoundedMplus => bundled_font!("RoundedMplus1c/MPLUSRounded1c-Bold.ttf"),
            Self::RoundedMplusMedium => {
                bundled_font!("RoundedMplus1c/MPLUSRounded1c-Medium.ttf")
            }
            Self::RoundedMplusRegular => {
                bundled_font!("RoundedMplus1c/MPLUSRounded1c-Regular.ttf")
            }
        }
    }

    /// The weight its legends are drawn at, so sublegends sit well beside the bold Latin letters;
    /// `None` for the font's own default.
    #[must_use]
    pub const fn weight(self) -> Option<u16> {
        match self {
            Self::NotoSansJp => Some(450),
            Self::NotoSansKr => Some(610),
            Self::FusioSans
            | Self::FusioGorton
            | Self::Jost
            | Self::RoundedMplus
            | Self::RoundedMplusMedium
            | Self::RoundedMplusRegular => None,
        }
    }

    /// Whether it is Rounded Mplus 1c, in any of its weights.
    #[must_use]
    pub const fn is_rounded_mplus(self) -> bool {
        matches!(
            self,
            Self::RoundedMplus | Self::RoundedMplusMedium | Self::RoundedMplusRegular
        )
    }

    /// A stem that runs on past the font's own outline of a character. Rounded Mplus 1c closes the
    /// lower right corner of ヨ and ョ; their legends let the stem pass the bottom bar, the way
    /// Noto Sans JP draws them.
    const fn tail(self, character: char) -> Option<Tail> {
        match (self, character) {
            (Self::RoundedMplus, 'ヨ') => Some(Tail {
                left: 723.0,
                right: 867.0,
                top: 60.0,
                bottom: -68.0,
            }),
            (Self::RoundedMplus, 'ョ') => Some(Tail {
                left: 667.0,
                right: 796.0,
                top: 50.0,
                bottom: -72.0,
            }),
            (Self::RoundedMplusMedium, 'ヨ') => Some(Tail {
                left: 748.0,
                right: 860.0,
                top: 50.0,
                bottom: -60.0,
            }),
            (Self::RoundedMplusMedium, 'ョ') => Some(Tail {
                left: 685.0,
                right: 792.0,
                top: 40.0,
                bottom: -66.0,
            }),
            (Self::RoundedMplusRegular, 'ヨ') => Some(Tail {
                left: 772.0,
                right: 853.0,
                top: 50.0,
                bottom: -52.0,
            }),
            (Self::RoundedMplusRegular, 'ョ') => Some(Tail {
                left: 708.0,
                right: 786.0,
                top: 35.0,
                bottom: -59.0,
            }),
            _ => None,
        }
    }
}

/// A stem with a round lower end, in font units (y up). Its top lies inside the glyph.
struct Tail {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Tail {
    /// Draw it clockwise, as `TrueType` outlines run, so that nonzero filling joins it to the glyph.
    fn draw(&self, pen: &mut GlyphPen) {
        /// How far a quarter circle's control points lie from its ends, in radii.
        const ARC: f64 = 0.5523;
        let radius = (self.right - self.left) / 2.0;
        let middle = self.left + radius;
        let turn = self.bottom + radius;
        let reach = ARC * radius;
        let mut contour = BezPath::new();
        contour.move_to((self.left, self.top));
        contour.line_to((self.right, self.top));
        contour.line_to((self.right, turn));
        contour.curve_to(
            (self.right, turn - reach),
            (middle + reach, self.bottom),
            (middle, self.bottom),
        );
        contour.curve_to(
            (middle - reach, self.bottom),
            (self.left, turn - reach),
            (self.left, turn),
        );
        contour.close_path();
        pen.path.extend(pen.to_ems * contour);
    }
}

/// What can be wrong with a font or with the text set in it.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FontError {
    /// The file is not a font Fusio can draw.
    #[error("not a readable .ttf or .otf font: {reason}")]
    Unreadable { reason: String },
    /// A weight was asked of a font that has only one.
    #[error("'{family}' is not a variable font: it has no weight {weight} to choose")]
    FixedWeight { family: String, weight: u16 },
    /// A weight the font does not reach.
    #[error("'{family}' has weights {min} to {max}, not {weight}")]
    WeightOutOfRange {
        family: String,
        weight: u16,
        min: f32,
        max: f32,
    },
    /// No font of that name in the library.
    #[error("unknown font '{family}' (one of: {})", known.join(", "))]
    UnknownFamily { family: String, known: Vec<String> },
    /// The library already has a font of that name.
    #[error("there is already a font named '{family}': give this one another name")]
    DuplicateFamily { family: String },
    /// Characters the font has no glyph for.
    #[error("'{family}' has no glyph for {}", list(missing))]
    MissingGlyphs {
        family: String,
        missing: Vec<MissingGlyph>,
    },
}

/// A character a font has no glyph for, and the texts that use it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingGlyph {
    pub character: char,
    pub texts: Vec<String>,
}

impl fmt::Display for MissingGlyph {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = u32::from(self.character);
        write!(f, "'{}' U+{code:04X} (in ", self.character.escape_debug())?;
        for (i, text) in self.texts.iter().enumerate() {
            write!(f, "{}{text:?}", if i == 0 { "" } else { ", " })?;
        }
        f.write_char(')')
    }
}

fn list(missing: &[MissingGlyph]) -> String {
    let missing: Vec<_> = missing.iter().map(MissingGlyph::to_string).collect();
    missing.join(", ")
}

impl FontError {
    /// Its stable diagnostic code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Unreadable { .. } => "unreadable-font",
            Self::FixedWeight { .. } => "fixed-font-weight",
            Self::WeightOutOfRange { .. } => "font-weight-out-of-range",
            Self::UnknownFamily { .. } => "unknown-font",
            Self::DuplicateFamily { .. } => "duplicate-font",
            Self::MissingGlyphs { .. } => "missing-glyph",
        }
    }

    /// The problem as a diagnostic at a place in the user's input.
    #[must_use]
    pub fn diagnostic(&self, file: impl Into<String>, path: impl Into<String>) -> Diagnostic {
        Diagnostic::new(file, path, self.code(), self.to_string())
    }
}

impl From<ReadError> for FontError {
    fn from(error: ReadError) -> Self {
        Self::Unreadable {
            reason: error.to_string(),
        }
    }
}

/// The fonts a build draws with: the bundled ones and the project's own.
#[derive(Debug, Clone)]
pub struct FontLibrary {
    /// The bundled faces in [`BundledFont`] order, then the project's.
    faces: Vec<Face>,
}

impl Default for FontLibrary {
    fn default() -> Self {
        Self::new()
    }
}

impl FontLibrary {
    /// The bundled fonts, each at its legends' weight.
    #[must_use]
    pub fn new() -> Self {
        let faces = BundledFont::ALL.iter().map(|&bundled| Face {
            font: Arc::new(Font::new(
                bundled.as_str().to_owned(),
                bundled.data().into(),
                Some(bundled),
            )),
            weight: bundled.weight(),
        });
        Self {
            faces: faces.collect(),
        }
    }

    /// Add a project's own face. Family names are unique, bundled ones included.
    pub fn add(&mut self, face: Face) -> Result<(), FontError> {
        if self.faces.iter().any(|f| f.family() == face.family()) {
            return Err(FontError::DuplicateFamily {
                family: face.family().to_owned(),
            });
        }
        self.faces.push(face);
        Ok(())
    }

    /// A bundled face, at its legends' weight.
    #[must_use]
    pub fn bundled(&self, font: BundledFont) -> &Face {
        &self.faces[font as usize]
    }

    /// The face of a family, bundled or the project's own.
    pub fn face(&self, family: &str) -> Result<&Face, FontError> {
        self.faces
            .iter()
            .find(|face| face.family() == family)
            .ok_or_else(|| FontError::UnknownFamily {
                family: family.to_owned(),
                known: self.faces.iter().map(|f| f.family().to_owned()).collect(),
            })
    }
}

/// A font at one weight. Cloning is cheap: clones, and the same font at other weights, share the
/// font's data and the glyphs read so far.
#[derive(Clone)]
pub struct Face {
    font: Arc<Font>,
    /// `None`: the font's default instance.
    weight: Option<u16>,
}

impl fmt::Debug for Face {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Face")
            .field("family", &self.font.family)
            .field("weight", &self.weight)
            .finish_non_exhaustive()
    }
}

/// A character's glyph, in ems from its origin on the baseline (y down).
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    /// Its outline, to fill nonzero: contours may overlap.
    pub outline: BezPath,
    /// How far the next glyph's origin is.
    pub advance: f64,
    /// The outline's bounds, `None` for a space.
    pub ink: Option<Rect>,
}

/// A font's proportions in ems, measured on its outlines.
///
/// They are those of a variable font's default instance whatever weight it is drawn at, so a type
/// size does not change with the weight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// A capital's height: the top of H. A font without H gives its kana's height, and one without
    /// either the capital height it declares, or failing that its ascent.
    pub cap: f64,
    /// A lowercase letter's height: the top of x (`cap` in a font without x).
    pub x_height: f64,
    /// The median ink height of hiragana (of katakana, in a font without hiragana).
    pub kana: Option<f64>,
    /// The median ink height of katakana.
    pub katakana: Option<f64>,
}

/// How to make a glyph narrower or shorter without thinning its strokes: see [`Face::condensed`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Condense {
    /// The scale across and down, each from 0 to 1.
    pub scale: Vec2,
    /// The strokes to keep, in ems: a vertical stem's width, a horizontal bar's height.
    pub stems: Vec2,
    /// For a glyph of two halves side by side: condense each half on its own and set them this far
    /// apart, in ems.
    pub gap: Option<f64>,
}

impl Face {
    /// A face from the bytes of a .ttf or .otf file, under the name the project gives it.
    pub fn load(
        family: impl Into<String>,
        data: Vec<u8>,
        weight: Option<u16>,
    ) -> Result<Self, FontError> {
        check_readable(&data)?;
        let face = Self {
            font: Arc::new(Font::new(family.into(), data.into(), None)),
            weight: None,
        };
        weight.map_or_else(|| Ok(face.clone()), |weight| face.at_weight(weight))
    }

    /// The same font at another weight (a variable font's, from 1 to 1000).
    pub fn at_weight(&self, weight: u16) -> Result<Self, FontError> {
        let family = || self.family().to_owned();
        let axis = self
            .font
            .parsed()
            .axes()
            .get_by_tag(WEIGHT_AXIS)
            .ok_or_else(|| FontError::FixedWeight {
                family: family(),
                weight,
            })?;
        let (min, max) = (axis.min_value(), axis.max_value());
        if !(min..=max).contains(&f32::from(weight)) {
            return Err(FontError::WeightOutOfRange {
                family: family(),
                weight,
                min,
                max,
            });
        }
        Ok(Self {
            font: Arc::clone(&self.font),
            weight: Some(weight),
        })
    }

    #[must_use]
    pub fn family(&self) -> &str {
        &self.font.family
    }

    /// The weight it is drawn at, `None` for the font's default.
    #[must_use]
    pub const fn weight(&self) -> Option<u16> {
        self.weight
    }

    /// The lightest and the heaviest weight that it can be drawn at, `None` if it has only one.
    #[must_use]
    pub fn weights(&self) -> Option<[u16; 2]> {
        let axis = self.font.parsed().axes().get_by_tag(WEIGHT_AXIS)?;
        let (min, max) = (axis.min_value().ceil(), axis.max_value().floor());
        (min < max).then_some([min as u16, max as u16])
    }

    /// What the font's own file calls it, whatever a project does: with its style, unless that can be
    /// chosen by a weight.
    #[must_use]
    pub fn own_name(&self) -> Option<String> {
        let font = self.font.parsed();
        let full = self.weights().is_none().then_some(StringId::FULL_NAME);
        let family = [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME];
        let names = full.into_iter().chain(family).filter_map(|name| {
            let name = font.localized_strings(name).english_or_first()?;
            Some(name.chars().collect::<String>().trim().to_owned())
        });
        let mut names = names.filter(|name| !name.is_empty());
        names.next()
    }

    #[must_use]
    pub fn metrics(&self) -> &Metrics {
        self.font.metrics.get_or_init(|| self.font.measure())
    }

    /// The type size whose capitals are `cap` tall.
    #[must_use]
    pub fn type_size(&self, cap: f64) -> f64 {
        cap / self.metrics().cap
    }

    /// Whether the font maps the character to a glyph it can draw.
    #[must_use]
    pub fn has(&self, character: char) -> bool {
        self.font.glyph(character, self.weight).is_some()
    }

    /// A character's glyph.
    pub fn glyph(&self, character: char) -> Result<Arc<Glyph>, FontError> {
        self.font
            .glyph(character, self.weight)
            .ok_or_else(|| self.missing_in(&character.to_string()))
    }

    /// How far a line of text runs: its glyphs' advances, each followed by the letter spacing.
    pub fn advance(&self, text: &str, size: f64, spacing: f64) -> Result<f64, FontError> {
        let glyphs = self.glyphs(text)?;
        Ok(glyphs.iter().map(|g| g.advance * size + spacing).sum())
    }

    /// A line of text as one path to fill nonzero, starting at `origin` on the baseline.
    pub fn outline(
        &self,
        text: &str,
        origin: impl Into<Point>,
        size: f64,
        spacing: f64,
    ) -> Result<BezPath, FontError> {
        let mut pen = origin.into().to_vec2();
        let mut path = BezPath::new();
        for glyph in self.glyphs(text)? {
            let place = Affine::translate(pen) * Affine::scale(size);
            path.extend(glyph.outline.iter().map(|element| place * element));
            pen.x += glyph.advance * size + spacing;
        }
        Ok(path)
    }

    /// The bounds of a line's ink from its origin on the baseline (above it, y is negative), `None`
    /// if it is blank. A `stroke` drawn along the outline adds half its width all round. At size 1
    /// the box is in ems.
    pub fn ink_box(
        &self,
        text: &str,
        size: f64,
        spacing: f64,
        stroke: f64,
    ) -> Result<Option<Rect>, FontError> {
        let mut x = 0.0;
        let mut ink: Option<Rect> = None;
        for glyph in self.glyphs(text)? {
            if let Some(own) = glyph.ink {
                let own = own.scale_from_origin(size) + Vec2::new(x, 0.0);
                ink = Some(ink.map_or(own, |ink| ink.union(own)));
            }
            x += glyph.advance * size + spacing;
        }
        Ok(ink.map(|ink| ink.inflate(stroke / 2.0, stroke / 2.0)))
    }

    /// A character's outline (in ems, as [`Glyph::outline`]) made narrower or shorter with its
    /// strokes as heavy as they were.
    ///
    /// The glyph is scaled about its ink's top left, then its fill is spread along each scaled axis
    /// by what the scale took from a stroke across that axis. Strokes along the axis only grow
    /// longer by as much.
    pub fn condensed(&self, character: char, how: &Condense) -> Result<BezPath, FontError> {
        let glyph = self.glyph(character)?;
        let Some(ink) = glyph.ink else {
            return Ok(BezPath::new());
        };
        let condense = |part: &BezPath| {
            let corner = Vec2::new(part.bounding_box().x0, ink.y0);
            let scaled = Affine::translate(corner)
                * Affine::scale_non_uniform(how.scale.x, how.scale.y)
                * Affine::translate(-corner)
                * part;
            let wider = spread_across(&scaled, how.stems.x * (1.0 - how.scale.x));
            spread_down(&wider, how.stems.y * (1.0 - how.scale.y))
        };
        let Some(gap) = how.gap else {
            return Ok(condense(&glyph.outline));
        };
        let (mut left, mut right) = (BezPath::new(), BezPath::new());
        for contour in glyph.outline.subpaths() {
            let on_the_right = contour.bounding_box().center().x > ink.center().x;
            let half = if on_the_right { &mut right } else { &mut left };
            half.extend(contour.iter().copied());
        }
        let (mut path, right) = (condense(&left), condense(&right));
        let shift = path.bounding_box().x1 + gap - right.bounding_box().x0;
        path.extend(Affine::translate((shift, 0.0)) * right);
        Ok(path)
    }

    fn glyphs(&self, text: &str) -> Result<Vec<Arc<Glyph>>, FontError> {
        text.chars()
            .map(|c| self.font.glyph(c, self.weight))
            .collect::<Option<_>>()
            .ok_or_else(|| self.missing_in(text))
    }

    /// The error for a line of text that has characters the font lacks.
    fn missing_in(&self, text: &str) -> FontError {
        let mut missing = Vec::new();
        note_missing(&mut missing, text, text.chars().filter(|&c| !self.has(c)));
        FontError::MissingGlyphs {
            family: self.family().to_owned(),
            missing,
        }
    }
}

/// Check every text against the face it is set in: one [`FontError::MissingGlyphs`] per family that
/// lacks characters, with all of them. Line breaks need no glyph.
///
/// Text that passes can be drawn: [`Face::outline`] and the rest look its glyphs up the same way.
#[must_use]
pub fn missing_glyphs<'a>(runs: impl IntoIterator<Item = (&'a Face, &'a str)>) -> Vec<FontError> {
    let mut families: Vec<(&str, Vec<MissingGlyph>)> = Vec::new();
    for (face, text) in runs {
        let lacking = |c: &char| *c != '\n' && !face.has(*c);
        if !text.chars().any(|c| lacking(&c)) {
            continue;
        }
        let known = families.iter().position(|(name, _)| *name == face.family());
        let index = known.unwrap_or_else(|| {
            families.push((face.family(), Vec::new()));
            families.len() - 1
        });
        note_missing(&mut families[index].1, text, text.chars().filter(lacking));
    }
    families
        .into_iter()
        .map(|(family, missing)| FontError::MissingGlyphs {
            family: family.to_owned(),
            missing,
        })
        .collect()
}

/// Add a text's lacking characters to the list, each character and each of its texts once.
fn note_missing(missing: &mut Vec<MissingGlyph>, text: &str, lacking: impl Iterator<Item = char>) {
    for character in lacking {
        let known = missing.iter().position(|m| m.character == character);
        let index = known.unwrap_or_else(|| {
            missing.push(MissingGlyph {
                character,
                texts: Vec::new(),
            });
            missing.len() - 1
        });
        let texts = &mut missing[index].texts;
        if !texts.iter().any(|t| t == text) {
            texts.push(text.to_owned());
        }
    }
}

/// Refuse data Fusio cannot draw from: not a font, cut short, or without the tables it reads.
fn check_readable(data: &[u8]) -> Result<(), FontError> {
    let unreadable = |reason: &str| FontError::Unreadable {
        reason: reason.to_owned(),
    };
    let font = FontRef::new(data)?;
    let whole = font.table_directory().table_records().iter().all(|table| {
        let end = u64::from(table.offset()) + u64::from(table.length());
        end <= data.len() as u64
    });
    if !whole {
        return Err(unreadable("the file is cut short"));
    }
    if font.head()?.units_per_em() == 0 {
        return Err(unreadable("its em has no size"));
    }
    if !font.charmap().has_map() {
        return Err(unreadable("it maps no Unicode characters"));
    }
    if font.outline_glyphs().format().is_none() {
        return Err(unreadable("it has no outlines"));
    }
    Ok(())
}

/// A font file and what has been read from it.
struct Font {
    family: String,
    data: Cow<'static, [u8]>,
    bundled: Option<BundledFont>,
    metrics: OnceLock<Metrics>,
    /// The glyphs read so far: laying out a set measures and draws the same few hundred again and
    /// again.
    glyphs: RwLock<GlyphCache>,
}

/// Glyphs by character and weight, `None` where the font has no usable one.
type GlyphCache = HashMap<(char, Option<u16>), Option<Arc<Glyph>>>;

impl Font {
    fn new(family: String, data: Cow<'static, [u8]>, bundled: Option<BundledFont>) -> Self {
        Self {
            family,
            data,
            bundled,
            metrics: OnceLock::new(),
            glyphs: RwLock::default(),
        }
    }

    /// The font's tables. Cheap: only the table directory is read here.
    fn parsed(&self) -> FontRef<'_> {
        FontRef::new(&self.data).expect("the data was checked when the font was loaded")
    }

    fn glyph(&self, character: char, weight: Option<u16>) -> Option<Arc<Glyph>> {
        let key = (character, weight);
        let known = self.glyphs.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(glyph) = known.get(&key) {
            return glyph.clone();
        }
        drop(known);
        let glyph = self.read_glyph(character, weight).map(Arc::new);
        self.glyphs
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, glyph.clone());
        glyph
    }

    /// Read a glyph from the font file. `None` if the font does not map the character (or maps it to
    /// its "missing glyph" box), or if the glyph's outline is damaged.
    fn read_glyph(&self, character: char, weight: Option<u16>) -> Option<Glyph> {
        let font = self.parsed();
        let id = font.charmap().map(character)?;
        if id == GlyphId::NOTDEF {
            return None;
        }
        let location = font
            .axes()
            .location(weight.map(|w| (WEIGHT_AXIS, f32::from(w))));
        let to_ems = 1.0 / f64::from(font.head().ok()?.units_per_em());
        let mut pen = GlyphPen {
            path: BezPath::new(),
            to_ems: Affine::scale_non_uniform(to_ems, -to_ems),
        };
        draw(&font, id, (&location).into(), &mut pen)?;
        if let Some(tail) = self.bundled.and_then(|font| font.tail(character)) {
            tail.draw(&mut pen);
        }
        let outline = pen.path;
        let ink = (!outline.is_empty()).then(|| outline.bounding_box());
        Some(Glyph {
            ink,
            outline,
            advance: advance(&font, id, (&location).into())? * to_ems,
        })
    }

    /// Measure the font's proportions on its default instance.
    fn measure(&self) -> Metrics {
        const HIRAGANA: &str = "あいうえおかきくけこさしすせそたちつてと";
        const KATAKANA: &str = "アイウエオカキクケコサシスセソタチツテト";
        let ink = |c| self.glyph(c, None).and_then(|glyph| glyph.ink);
        let top = |c| ink(c).map(|ink| -ink.y0);
        let median_height = |sample: &str| {
            let mut heights: Vec<f64> =
                sample.chars().filter_map(ink).map(|i| i.height()).collect();
            heights.sort_by(f64::total_cmp);
            heights.get(heights.len() / 2).copied()
        };
        let katakana = median_height(KATAKANA);
        let kana = median_height(HIRAGANA).or(katakana);
        let declared = self
            .parsed()
            .metrics(Size::unscaled(), LocationRef::default());
        let to_ems = |height: f32| f64::from(height) / f64::from(declared.units_per_em);
        let candidates = [
            top('H'),
            kana,
            declared.cap_height.map(to_ems),
            Some(to_ems(declared.ascent)),
        ];
        let cap = candidates
            .into_iter()
            .flatten()
            .find(|&cap| cap > 0.0)
            .unwrap_or(1.0);
        Metrics {
            cap,
            x_height: top('x').unwrap_or(cap),
            kana,
            katakana,
        }
    }
}

/// Draw a glyph's outline in font units, without the rounding to whole units that font rasterisers
/// apply by default: at a legend's size a unit is several micrometres.
fn draw(font: &FontRef, id: GlyphId, location: LocationRef, pen: &mut GlyphPen) -> Option<()> {
    let glyph = font.outline_glyphs().get(id)?;
    let postscript = match glyph.format() {
        OutlineGlyphFormat::Cff => font.data_for_tag(Tag::new(b"CFF ")),
        OutlineGlyphFormat::Cff2 => font.data_for_tag(Tag::new(b"CFF2")),
        OutlineGlyphFormat::Glyf | OutlineGlyphFormat::Varc => None,
    };
    if let Some(table) = postscript {
        let em = font.head().ok()?.units_per_em();
        let cff = CffFontRef::new(table.as_bytes(), 0, Some(em.into())).ok()?;
        let part = cff
            .subfont(cff.subfont_index(id)?, location.coords())
            .ok()?;
        // A font with a matrix of its own (hardly any has) is left to the general drawing below.
        if cff.transform(&part, None) == Transform::IDENTITY {
            let mut contours = NopFilterSink::new(pen);
            let drawn = cff.evaluate_charstring(&part, id, location.coords(), &mut contours);
            return drawn.is_ok().then_some(());
        }
    }
    let settings =
        DrawSettings::unhinted(Size::unscaled(), location).with_path_style(PathStyle::HarfBuzz);
    glyph.draw(settings, pen).is_ok().then_some(())
}

/// A glyph's advance in font units. Unlike [`skrifa::metrics::GlyphMetrics`] this does not round a
/// variable font's to whole units, wherever the font stores how advances vary.
fn advance(font: &FontRef, id: GlyphId, location: LocationRef) -> Option<f64> {
    let at = |location| {
        let metrics = font.glyph_metrics(Size::unscaled(), location);
        metrics.advance_width(id).map(f64::from)
    };
    let Ok(variations) = font.hvar() else {
        return at(location);
    };
    let delta = variations.advance_delta(id, location.coords());
    Some(at(LocationRef::default())? + delta.map_or(0.0, F48Dot16::to_f64))
}

/// Collects a glyph's outline in ems, y down.
struct GlyphPen {
    path: BezPath,
    to_ems: Affine,
}

impl GlyphPen {
    fn at(&self, x: f32, y: f32) -> Point {
        self.to_ems * Point::new(x.into(), y.into())
    }
}

impl OutlinePen for GlyphPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.at(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.at(x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.path.quad_to(self.at(cx0, cy0), self.at(x, y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.path
            .curve_to(self.at(cx0, cy0), self.at(cx1, cy1), self.at(x, y));
    }

    fn close(&mut self) {
        self.path.close_path();
    }
}

/// A filled path with every point of its fill spread into a horizontal line `by` long, centred on
/// it: vertical strokes grow wider by that much and horizontal ones no taller.
///
/// Edges on the right of the ink move right by half and those on its left move left, joined by
/// horizontal lines where the outline turns from one to the other. Where the moved edges cross, the
/// winding number still counts the pieces of ink within reach, so nonzero filling stays exact. An
/// edge's side follows from its direction, given that the outline's outer contours all turn one way.
fn spread_across(path: &BezPath, by: f64) -> BezPath {
    if by <= 0.0 {
        return path.clone();
    }
    let half = by / 2.0 * path.area().signum();
    let mut spread = BezPath::new();
    for contour in path.subpaths() {
        let mut end = None;
        for segment in kurbo::segments(contour.iter().copied()) {
            for range in segment.extrema_ranges() {
                let edge = segment.subsegment(range);
                let rise = edge.end().y - edge.start().y;
                if rise == 0.0 {
                    continue; // horizontal: the joining lines cover it
                }
                let edge = Affine::translate((half * rise.signum(), 0.0)) * edge;
                match end {
                    None => spread.move_to(edge.start()),
                    Some(end) if end != edge.start() => spread.line_to(edge.start()),
                    Some(_) => {}
                }
                spread.push(edge.as_path_el());
                end = Some(edge.end());
            }
        }
        if end.is_some() {
            spread.close_path();
        }
    }
    spread
}

/// [`spread_across`] along the vertical: horizontal strokes grow taller.
fn spread_down(path: &BezPath, by: f64) -> BezPath {
    let transpose = Affine::new([0.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
    transpose * spread_across(&(transpose * path), by)
}

/// A path as SVG path data, with at most four decimals: a tenth of a micrometre, in mm.
#[must_use]
pub fn svg_path(path: &BezPath) -> String {
    let mut data = String::new();
    for element in path {
        let (command, points): (char, &[Point]) = match &element {
            PathEl::MoveTo(p) => ('M', &[*p]),
            PathEl::LineTo(p) => ('L', &[*p]),
            PathEl::QuadTo(p, q) => ('Q', &[*p, *q]),
            PathEl::CurveTo(p, q, r) => ('C', &[*p, *q, *r]),
            PathEl::ClosePath => ('Z', &[]),
        };
        data.push(command);
        for (i, value) in points.iter().flat_map(|p| [p.x, p.y]).enumerate() {
            if i > 0 {
                data.push(' ');
            }
            push_number(&mut data, value);
        }
    }
    data
}

fn push_number(data: &mut String, value: f64) {
    let number = format!("{value:.4}");
    let short = number.trim_end_matches('0').trim_end_matches('.');
    data.push_str(if short == "-0" { "0" } else { short });
}
