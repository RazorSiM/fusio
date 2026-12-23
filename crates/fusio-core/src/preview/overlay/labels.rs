//! What the labels say and where they go.
//!
//! Everything here is in millimetres with y down, as in a picture: towards the typist. The sheet's
//! origin is the manifest's, and a cap's own frame has the middle of its footprint as its origin.

use std::cmp::Reverse;

use kurbo::{Affine, Point, Rect, Vec2};

use super::ink::LegendInk;
use crate::colour::HexColour;
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, Homing, SculptRow};
use crate::schema::{CapInstance, KitCamera, LegendUv, Manifest};
use crate::surface::fonts::{BundledFont, Face, FontError, FontLibrary};
use crate::{Diagnostic, JsonPath, ValidationError};

/// A unit of the sheet's grid, in millimetres. All type and its places are in units, so labels keep
/// their size beside the caps in every picture.
const UNIT: f64 = 19.05;

/// From a row label to its kit.
const ROW_GAP: f64 = 0.4 * UNIT;
const ROW_TYPE: Type = Type {
    size: 0.62 * UNIT,
    weight: 500,
};
/// Lines of a kit that are closer than this share a label, as two would not fit.
const LEAST_LINE: f64 = 0.5 * UNIT;

const SIZE_TYPE: Type = Type {
    size: 0.16 * UNIT,
    weight: 400,
};
/// From one line of a size label to the next.
const LEADING: f64 = 1.2 * SIZE_TYPE.size;
/// From the edges of a cap's printed top to a size label on it.
const INSET: Vec2 = Vec2::new(0.06 * UNIT, 0.06 * UNIT);
/// From a cap's front edge up to the baseline of a label on its front.
const FRONT_RISE: f64 = 0.06 * UNIT;
/// The least there is between a label on a cap's front and the cap's sides.
const FRONT_SIDE: f64 = 0.06 * UNIT;
/// From a cap's front edge down to a label below it.
const DROP: f64 = 0.08 * UNIT;
/// The least there is between a label and ink, across and down: more beside it, or a size after a
/// word reads like a part of it.
const CLEAR: Vec2 = Vec2::new(0.1 * UNIT, 0.03 * UNIT);
/// The least there is between a row label and a cap.
const ROW_CLEAR: f64 = 0.1 * UNIT;

const WHITE: HexColour = HexColour::new(0xFF, 0xFF, 0xFF);
const NEAR_BLACK: HexColour = HexColour::new(0x14, 0x14, 0x14);

/// A type size and weight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Type {
    pub size: f64,
    pub weight: u16,
}

/// Which end of a line of text its place is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    End,
}

/// A line of text on the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub text: String,
    pub font: Type,
    pub anchor: Anchor,
    /// The end of its baseline, before it is turned.
    pub at: Point,
    /// How far it is turned with its cap, in radians, and about which point.
    pub turned: Option<(f64, Point)>,
    pub colour: HexColour,
}

/// The labels of one picture of the kits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Labels {
    /// The sculpt rows, left of the kits.
    pub rows: Vec<Label>,
    /// The sizes of the caps, and what else about them does not show from above.
    pub sizes: Vec<Label>,
}

impl Labels {
    pub fn new(
        manifest: &Manifest,
        camera: &KitCamera,
        ink: &LegendInk,
    ) -> Result<Self, ValidationError> {
        let caps = caps(manifest, camera)?;
        let sheet = Sheet {
            caps: &caps,
            ink,
            fonts: Fonts::new(),
            picture: Rect::new(
                camera.lo_mm[0],
                -camera.hi_mm[1],
                camera.hi_mm[0],
                -camera.lo_mm[1],
            ),
            backdrop: colour_on(manifest.backdrop.hex),
        };
        let labels = sheet.labels(&camera.kits);
        // Every text is made here, of characters that the font has.
        labels.map_err(|error| error.diagnostic("", "").into())
    }
}

/// White, or near black where white has less than three times the light of what it is on.
fn colour_on(background: HexColour) -> HexColour {
    let [red, green, blue] = background.to_linear();
    let luminance = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    if 1.05 / (luminance + 0.05) >= 3.0 {
        WHITE
    } else {
        NEAR_BLACK
    }
}

// ---------------------------------------------------------------------------------------- caps

/// A cap on the sheet.
struct Cap<'a> {
    kit: Option<&'a str>,
    spec: CapSpec,
    row: SculptRow,
    colour: HexColour,
    legend: Option<&'a LegendUv>,
    has_art: bool,
    /// From its own frame to the sheet.
    place: Affine,
    /// How far it is turned, in radians clockwise from above.
    turned: f64,
    /// Its printed top.
    top: Rect,
    /// What it takes up of the grid: one rectangle, or an L's back and front row.
    cells: Vec<Rect>,
    /// What stands out of its top or is cut into it.
    marks: Vec<Rect>,
}

/// The caps in a picture.
fn caps<'a>(manifest: &'a Manifest, camera: &KitCamera) -> Result<Vec<Cap<'a>>, ValidationError> {
    let mut problems = ValidationError::new();
    let mut caps = Vec::new();
    let all = manifest.kit_sheet.iter().flat_map(|sheet| &sheet.caps);
    for (index, cap) in all.enumerate() {
        let kit = cap.kit.as_deref();
        if !camera.kits.iter().any(|name| Some(name.as_str()) == kit) {
            continue;
        }
        match Cap::new(manifest, cap) {
            Ok(cap) => caps.push(cap),
            Err((field, code, message)) => {
                let path = JsonPath::root().key("kit_sheet").key("caps").index(index);
                let path = path.key(field);
                problems.push(Diagnostic::new("manifest.json", path, code, message));
            }
        }
    }
    problems.into_result(caps)
}

impl<'a> Cap<'a> {
    /// A cap of the manifest, or the field that is wrong, a code and a message.
    fn new(
        manifest: &Manifest,
        cap: &'a CapInstance,
    ) -> Result<Self, (&'static str, &'static str, String)> {
        let mesh = manifest.meshes.get(&cap.mesh);
        let mesh = mesh.ok_or_else(|| {
            let message = format!("unknown mesh '{}'", cap.mesh);
            ("mesh", "unknown-mesh", message)
        })?;
        let style = manifest.styles.get(&cap.style);
        let style = style.ok_or_else(|| {
            let message = format!("unknown style '{}'", cap.style);
            ("style", "unknown-style", message)
        })?;
        let spec: CapSpec = mesh
            .spec
            .parse()
            .map_err(|error| ("mesh", "bad-cap", format!("{error}")))?;

        let [x_axis, y_axis, ..] = &cap.matrix;
        let turned = -y_axis[0].atan2(x_axis[0]);
        let middle = Vec2::new(spec.width(), spec.height()) / 2.0;
        let cells = spec.cells().into_iter().map(|cell| {
            let cell = cell - middle;
            cell.scale_from_origin(UNIT)
        });
        let [left, front, right, back] = mesh.top_rect_mm;
        Ok(Self {
            kit: cap.kit.as_deref(),
            row: cap.row,
            colour: style.cap.hex,
            legend: cap.legend_uv.as_ref(),
            has_art: cap.art.is_some(),
            place: Affine::translate((x_axis[3], -y_axis[3])) * Affine::rotate(turned),
            turned,
            top: Rect::new(left, -back, right, -front),
            cells: cells.collect(),
            marks: marks(&spec),
            spec,
        })
    }

    fn is_turned(&self) -> bool {
        self.turned.abs() > 1e-6
    }

    /// The box round it in its own frame.
    fn cell_bounds(&self) -> Rect {
        let cells = self.cells.iter().copied();
        cells.reduce(|a, b| a.union(b)).unwrap_or_default()
    }

    /// The box round it on the sheet.
    fn bounds(&self) -> Rect {
        self.place.transform_rect_bbox(self.cell_bounds())
    }

    /// Whether it is under an area of the sheet.
    fn is_under(&self, area: Rect) -> bool {
        let area = self.place.inverse().transform_rect_bbox(area);
        self.cells.iter().any(|cell| cell.overlaps(area))
    }

    /// What its label says about its size and shape, part by part: nothing for a plain 1u cap.
    fn size(&self) -> Vec<String> {
        let (width, height) = (self.spec.width(), self.spec.height());
        let is_one = |units: f64| (units - 1.0).abs() < 1e-9;
        match self.spec.shape() {
            CapShape::Iso => vec!["ISO".to_owned()],
            CapShape::BigEnter => vec!["big enter".to_owned()],
            CapShape::Stepped => vec![units(width), "stepped".to_owned()],
            _ if is_one(width) && is_one(height) => vec![],
            _ if is_one(height) => vec![units(width)],
            _ if is_one(width) => vec![units(height)],
            _ => vec![format!("{} x {}", units(width), units(height))],
        }
    }
}

/// A homing bar or nub, and an indicator window.
fn marks(spec: &CapSpec) -> Vec<Rect> {
    let bump = spec
        .homing_mark()
        .map(|mark| Rect::new(mark.x0, -mark.y1, mark.x1, -mark.y0));
    let window = spec.window().then(|| {
        let window = &spec.profile().profile().window;
        let front = spec.height() / 2.0 * UNIT;
        Rect::new(-window.half, -window.back, window.half, front)
    });
    bump.into_iter().chain(window).collect()
}

/// A number of units with two decimals, or all of them if it has more.
fn units(units: f64) -> String {
    let short = format!("{units:.2}");
    let exact = units.to_string();
    if exact.len() > short.len() {
        exact
    } else {
        short
    }
}

// -------------------------------------------------------------------------------------- labels

/// The faces that labels are set in.
struct Fonts {
    jost: Face,
}

impl Fonts {
    fn new() -> Self {
        Self {
            jost: FontLibrary::new().bundled(BundledFont::Jost).clone(),
        }
    }

    /// The box round the ink of a line of text.
    fn ink(&self, text: &str, font: Type, anchor: Anchor, at: Point) -> Result<Rect, FontError> {
        let face = self.jost.at_weight(font.weight)?;
        let left = match anchor {
            Anchor::Start => 0.0,
            Anchor::End => face.advance(text, font.size, 0.0)?,
        };
        let ink = face.ink_box(text, font.size, 0.0, 0.0)?;
        Ok(ink.unwrap_or_default() + at.to_vec2() - Vec2::new(left, 0.0))
    }

    fn width(&self, text: &str, font: Type) -> Result<f64, FontError> {
        self.jost
            .at_weight(font.weight)?
            .advance(text, font.size, 0.0)
    }

    fn capital(&self, font: Type) -> f64 {
        self.jost.metrics().cap * font.size
    }
}

/// A line of a kit: its caps with their back edges in a row.
struct Line<'a> {
    kit: &'a str,
    /// Its back edge.
    back: f64,
    /// The left edge of its kit.
    left: f64,
    /// The sculpt row of most of its caps.
    row: SculptRow,
}

/// Where a size label can go, in the cap's frame.
struct Spot {
    texts: Vec<String>,
    anchor: Anchor,
    x: f64,
    /// The baseline of the first line.
    y: f64,
    on: Ground,
}

/// What a label is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ground {
    Cap,
    Backdrop,
}

struct Sheet<'a> {
    caps: &'a [Cap<'a>],
    ink: &'a LegendInk,
    fonts: Fonts,
    /// What the camera sees.
    picture: Rect,
    /// The colour of labels on the backdrop.
    backdrop: HexColour,
}

impl Sheet<'_> {
    fn labels(&self, kits: &[String]) -> Result<Labels, FontError> {
        let mut labels = Labels::default();
        // The lines that a label tells the row of.
        let mut told: Vec<Line> = Vec::new();
        let mut hemmed_in = Vec::new();
        for kit in kits {
            let lines = self.lines(kit).into_iter();
            let lines = lines.map(|line| {
                let label = self.row_label(&line);
                self.is_free(&label).map(|free| (line, label, free))
            });
            let lines = lines.collect::<Result<Vec<_>, _>>()?;
            if lines.iter().all(|(_, _, free)| *free) {
                for (line, label, _) in lines {
                    labels.rows.push(label);
                    told.push(line);
                }
            } else {
                hemmed_in.extend(lines);
            }
        }
        // Another kit is close on the left. Where a line goes on from there, that kit's label is
        // for both.
        for (line, label, free) in hemmed_in {
            let goes_on = told.iter().any(|other| {
                other.row == line.row
                    && other.left < line.left
                    && (other.back - line.back).abs() < LEAST_LINE
            });
            if free && !goes_on {
                labels.rows.push(label);
            }
            if free || goes_on {
                told.push(line);
            }
        }
        for cap in self.caps {
            let mut parts = cap.size();
            if !told.iter().any(|line| line.tells(cap)) {
                parts.push(cap.row.to_string());
            }
            if cap.spec.homing() == Some(Homing::Scoop) {
                parts.push("sculpted".to_owned());
            }
            if !parts.is_empty() {
                labels.sizes.extend(self.size_labels(cap, &parts)?);
            }
        }
        Ok(labels)
    }

    /// The lines of a kit, from the back. Where two are too close for a label each, the one with
    /// more caps is taken.
    fn lines<'k>(&self, kit: &'k str) -> Vec<Line<'k>> {
        let caps = self.caps.iter();
        let caps: Vec<_> = caps
            .filter(|cap| cap.kit == Some(kit) && !cap.is_turned())
            .map(|cap| (cap.bounds(), cap.row))
            .collect();
        let left = caps
            .iter()
            .map(|(bounds, _)| bounds.x0)
            .fold(f64::INFINITY, f64::min);
        let mut groups: Vec<(f64, Vec<SculptRow>)> = Vec::new();
        for (bounds, row) in caps {
            let same = |(back, _): &&mut (f64, _)| (*back - bounds.y0).abs() < 0.01;
            match groups.iter_mut().find(same) {
                Some((_, rows)) => rows.push(row),
                None => groups.push((bounds.y0, vec![row])),
            }
        }
        groups.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        groups.sort_by_key(|(_, rows)| Reverse(rows.len()));
        let mut lines: Vec<Line> = Vec::new();
        for (back, rows) in groups {
            if lines.iter().all(|l| (l.back - back).abs() >= LEAST_LINE) {
                let row = most_common(&rows);
                lines.extend(row.map(|row| Line {
                    kit,
                    back,
                    left,
                    row,
                }));
            }
        }
        lines.sort_by(|a, b| a.back.total_cmp(&b.back));
        lines
    }

    fn row_label(&self, line: &Line) -> Label {
        let baseline = line.back + UNIT.midpoint(self.fonts.capital(ROW_TYPE));
        Label {
            text: line.row.to_string(),
            font: ROW_TYPE,
            anchor: Anchor::End,
            at: Point::new(line.left - ROW_GAP, baseline),
            turned: None,
            colour: self.backdrop,
        }
    }

    /// Whether a row label is on nothing but backdrop, all of it in the picture.
    fn is_free(&self, label: &Label) -> Result<bool, FontError> {
        let ink = self
            .fonts
            .ink(&label.text, label.font, label.anchor, label.at)?;
        let round = ink.inflate(ROW_CLEAR, ROW_CLEAR);
        Ok(self.picture.contains_rect(ink) && !self.caps.iter().any(|cap| cap.is_under(round)))
    }

    /// A cap's label, line by line, in the first spot that is clear.
    fn size_labels(&self, cap: &Cap, parts: &[String]) -> Result<Vec<Label>, FontError> {
        let mut spots = self.spots(cap, parts)?;
        let mut chosen = spots.len() - 1;
        for (index, spot) in spots.iter().enumerate() {
            if self.is_clear(cap, spot)? {
                chosen = index;
                break;
            }
        }
        let spot = spots.swap_remove(chosen);
        let turned = cap.is_turned().then(|| {
            let middle = cap.place * Point::ZERO;
            (cap.turned, middle)
        });
        let place = Affine::translate((cap.place * Point::ZERO).to_vec2());
        let lines = spot.lines().map(|(text, at)| Label {
            text: text.to_owned(),
            font: SIZE_TYPE,
            anchor: spot.anchor,
            at: place * at,
            turned,
            colour: match spot.on {
                Ground::Cap => colour_on(cap.colour),
                Ground::Backdrop => self.backdrop,
            },
        });
        Ok(lines.collect())
    }

    /// Where a cap's label can go, the best first: in a corner of its top, on its front, or below
    /// it. A novelty has its top to itself.
    ///
    /// The last one is always there: a cap's front has no ink, and neither do those next to it.
    fn spots(&self, cap: &Cap, parts: &[String]) -> Result<Vec<Spot>, FontError> {
        let capital = self.fonts.capital(SIZE_TYPE);
        let line = [parts.join(" \u{b7} ")];
        let width = self.fonts.width(&line[0], SIZE_TYPE)?;
        let bounds = cap.cell_bounds();
        let side = cap.top.x0 - bounds.x0;
        let right = cap.top.x1 - INSET.x;
        let mut spots = Vec::new();

        let rows = cap.cells.last().zip(cap.cells.first());
        if let Some((front, back)) = rows.filter(|_| !cap.has_art) {
            for (cell, is_front) in [(front, true), (back, false)] {
                let left = cell.x0 + side + INSET.x;
                for (x, anchor) in [(right, Anchor::End), (left, Anchor::Start)] {
                    for texts in [&line, parts] {
                        let mut widest = 0.0_f64;
                        for text in texts {
                            widest = widest.max(self.fonts.width(text, SIZE_TYPE)?);
                        }
                        if widest > right - left {
                            continue;
                        }
                        let more = (texts.len() - 1) as f64 * LEADING;
                        spots.push(Spot {
                            texts: texts.to_vec(),
                            anchor,
                            x,
                            y: if is_front {
                                cap.top.y1 - INSET.y - more
                            } else {
                                cap.top.y0 + INSET.y + capital
                            },
                            on: Ground::Cap,
                        });
                    }
                }
            }
        }

        let front = cap.cells.last().copied().unwrap_or(bounds);
        let on_front = || Spot {
            texts: line.to_vec(),
            anchor: Anchor::End,
            x: right.max(front.x0 + FRONT_SIDE + width),
            y: front.y1 - FRONT_RISE,
            on: Ground::Cap,
        };
        if width <= front.width() - 2.0 * FRONT_SIDE {
            spots.push(on_front());
        }
        spots.push(Spot {
            y: front.y1 + DROP + capital,
            on: Ground::Backdrop,
            ..on_front()
        });
        spots.push(on_front());
        Ok(spots)
    }

    /// Whether a label in a spot is clear of ink and marks, and on what it is meant to be on.
    fn is_clear(&self, cap: &Cap, spot: &Spot) -> Result<bool, FontError> {
        for (text, at) in spot.lines() {
            let ink = self.fonts.ink(text, SIZE_TYPE, spot.anchor, at)?;
            let area = ink.inflate(CLEAR.x, CLEAR.y);
            if cap.marks.iter().any(|mark| mark.overlaps(area)) {
                return Ok(false);
            }
            for other in self.caps {
                let to_other = other.place.inverse() * cap.place;
                let area = to_other.transform_rect_bbox(area);
                let is_under = other.cells.iter().any(|cell| cell.overlaps(area));
                let is_inked = || {
                    let legend = other.legend;
                    legend.is_some_and(|legend| self.ink.is_in(area, legend, other.top))
                };
                if is_under && (spot.on == Ground::Backdrop || is_inked()) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

impl Spot {
    /// Its lines of text, and the end of each one's baseline.
    fn lines(&self) -> impl Iterator<Item = (&str, Point)> {
        let texts = self.texts.iter().enumerate();
        texts.map(|(index, text)| {
            let y = self.y + index as f64 * LEADING;
            (text.as_str(), Point::new(self.x, y))
        })
    }
}

impl Line<'_> {
    /// Whether its label, beside a cap, tells the cap's sculpt row.
    fn tells(&self, cap: &Cap) -> bool {
        let bounds = cap.bounds();
        let half = UNIT / 2.0;
        cap.kit == Some(self.kit)
            && cap.row == self.row
            && (bounds.y0 - half..bounds.y1 - half).contains(&self.back)
    }
}

/// The row there is most of. If two are, the one that comes first.
fn most_common(rows: &[SculptRow]) -> Option<SculptRow> {
    let count = |row: &SculptRow| rows.iter().filter(|other| *other == row).count();
    // The last of the greatest is taken, so go through them from the end.
    rows.iter().rev().copied().max_by_key(count)
}
