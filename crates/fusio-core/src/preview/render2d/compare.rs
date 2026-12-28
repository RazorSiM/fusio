//! Comparing several colourways of the same subject in one picture.

use std::fmt::Write as _;
use std::sync::Arc;

use kurbo::{Affine, BezPath, Rect, Shape as _, Vec2};

use super::elements::{Elements, OWN, rounded, title_element};
use super::scene::{Group, Piece, Place, Scene};
use crate::FusioError;
use crate::colour::HexColour;
use crate::surface::InkChannel;
use crate::surface::fonts::{BundledFont, Face, Glyph};
use crate::surface::legends::context::LegendContext;

/// Outer margin around the grid of panels, in millimetres.
const OUTER: f64 = 10.0;
/// Gap between columns, in millimetres.
const GAP_X: f64 = 10.0;
/// Gap between rows, in millimetres.
const GAP_Y: f64 = 10.0;
/// Height of the header strip above each tile, in millimetres.
const HEADER: f64 = 12.0;
/// Target width-to-height ratio of the finished sheet.
const TARGET_ASPECT: f64 = 1.6;

/// Neutral dark frame behind the tiles.
const FRAME: HexColour = HexColour::new(0x1C, 0x1E, 0x22);
/// Colour of the colourway name above each tile.
const LABEL: HexColour = HexColour::new(0xEC, 0xEA, 0xE4);
/// Subtle hairline around each tile so dark backdrops stay clearly separated.
const BORDER: HexColour = HexColour::new(0x36, 0x3A, 0x42);

/// Capital height of a panel title, in millimetres.
const LABEL_CAP: f64 = 6.2;
/// Minimum capital height when shrinking a long title to fit a narrow tile.
const MIN_LABEL_CAP: f64 = 2.6;
/// Stands for the rest of a title that does not even fit then.
const CUT: char = '…';
/// How far the box for a character that no font has runs, in capital heights.
const BOX_ADVANCE: f64 = 0.8;
/// How thick its lines are, and the space on each side of it.
const BOX_STROKE: f64 = 0.09;
/// Size of a palette swatch square in the header, in millimetres.
const SWATCH: f64 = 5.5;
/// Gap between neighbouring swatches, in millimetres.
const SWATCH_GAP: f64 = 1.5;
/// Corner radius of a swatch, in millimetres.
const SWATCH_RADIUS: f64 = 1.0;
/// Minimum clearance between a title and the swatches on its right, in millimetres.
const SWATCH_CLEAR: f64 = 6.0;

/// Arrange `count` panels of `(panel_w, panel_h)` into `(cols, rows)` so the full sheet stays
/// close to [`TARGET_ASPECT`] without leaving empty columns.
#[must_use]
pub fn choose_grid(count: usize, panel_w: f64, panel_h: f64) -> (usize, usize) {
    if count <= 1 {
        return (count.max(1), 1);
    }
    let cell_w = panel_w.max(1.0);
    let cell_h = HEADER + panel_h.max(1.0);
    let mut best: Option<(f64, usize, usize)> = None;
    for cols in 1..=count {
        let rows = count.div_ceil(cols);
        // Skip grids that leave an entire column empty.
        if (cols - 1) * rows >= count {
            continue;
        }
        let total_w = 2.0 * OUTER + (cols as f64) * cell_w + ((cols - 1) as f64) * GAP_X;
        let total_h = 2.0 * OUTER + (rows as f64) * cell_h + ((rows - 1) as f64) * GAP_Y;
        let aspect = total_w / total_h;
        let waste = (cols * rows - count) as f64 / count as f64;
        let score = (aspect / TARGET_ASPECT).ln().abs() + 0.35 * waste;
        let better = match best {
            None => true,
            Some((best_score, _, best_cols)) => {
                score < best_score - 1e-9
                    || ((score - best_score).abs() <= 1e-9 && cols > best_cols)
            }
        };
        if better {
            best = Some((score, rows, cols));
        }
    }
    best.map_or((count, 1), |(_, rows, cols)| (cols, rows))
}

/// Compose several scenes of the same subject (one per colourway) into a single comparison scene.
pub fn compose<'a>(
    title: String,
    panels: Vec<(&str, Scene<'a>)>,
    context: &LegendContext,
) -> Result<Scene<'a>, FusioError> {
    let [panel_w, panel_h] = panels
        .iter()
        .map(|(_, scene)| scene.size())
        .fold([0.0_f64, 0.0], |[mw, mh], [w, h]| [mw.max(w), mh.max(h)]);
    let (cols, rows) = choose_grid(panels.len(), panel_w, panel_h);
    let cell_h = HEADER + panel_h;
    let total_w = 2.0 * OUTER + (cols as f64) * panel_w + ((cols.saturating_sub(1)) as f64) * GAP_X;
    let total_h = 2.0 * OUTER + (rows as f64) * cell_h + ((rows.saturating_sub(1)) as f64) * GAP_Y;
    let whole = |mm: f64| ((mm * 10.0 - 1e-6).ceil() / 10.0).max(1.0);
    let area = Rect::new(0.0, 0.0, whole(total_w), whole(total_h));

    let headings = Headings::new(context)?;
    let mut under = String::new();
    let mut groups = Vec::new();
    for (index, (label, panel)) in panels.into_iter().enumerate() {
        let col = index % cols;
        let row = index / cols;
        let cell_x = OUTER + (col as f64) * (panel_w + GAP_X);
        let cell_y = OUTER + (row as f64) * (cell_h + GAP_Y);
        let tile_x = cell_x;
        let tile_y = cell_y + HEADER;
        let [w, h] = panel.size();

        let _ = writeln!(
            under,
            "<g>{}",
            title_element(&format!("Colourway: {label}"))
        );

        // The colourway's name, and swatches of the colours that this panel's caps do use.
        let heading = headings.heading(label, index + 1, panel_w);
        let label_w = headings.width(&heading.text) * heading.cap;
        let baseline = cell_y + f64::midpoint(HEADER, heading.cap) - 0.5;
        let mut elements = Elements::default();
        elements.path(
            &headings.outline(&heading, cell_x, baseline),
            &format!(r#"fill="{LABEL}""#),
        );
        under.push_str(&elements.into_svg());
        let swatches = used_colours(&panel);
        if !swatches.is_empty() {
            let swatches_w =
                (swatches.len() as f64) * SWATCH + ((swatches.len() - 1) as f64) * SWATCH_GAP;
            if label_w + SWATCH_CLEAR + swatches_w <= panel_w {
                let start_x = cell_x + panel_w - swatches_w;
                let swatch_y = cell_y + (HEADER - SWATCH) / 2.0 - 0.5;
                for (n, colour) in swatches.into_iter().enumerate() {
                    let sx = start_x + (n as f64) * (SWATCH + SWATCH_GAP);
                    let _ = writeln!(
                        under,
                        r#"<rect x="{}" y="{}" width="{SWATCH}" height="{SWATCH}" rx="{SWATCH_RADIUS}" fill="{colour}" stroke="{BORDER}" stroke-width="0.25"/>"#,
                        rounded(sx),
                        rounded(swatch_y),
                    );
                }
            }
        }

        // Per-tile backdrop and subtle border.
        let _ = writeln!(
            under,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}" stroke="{BORDER}" stroke-width="0.35"/>"#,
            rounded(tile_x),
            rounded(tile_y),
            rounded(w),
            rounded(h),
            panel.backdrop,
        );

        // Per-tile underlay (keyboard cases, board shadows, empty seats), with isolated gradient IDs.
        if !panel.under.is_empty() {
            let prefix = format!("{OWN}t{index}-");
            let tile_under = panel.under.replace(OWN, &prefix);
            let _ = writeln!(
                under,
                r#"<g transform="translate({} {})">{tile_under}</g>"#,
                rounded(tile_x),
                rounded(tile_y),
            );
        }
        under.push_str("</g>\n");

        // Translate every cap group into its tile.
        let shift = Vec2::new(tile_x, tile_y);
        for group in panel.groups {
            let caps = group
                .caps
                .into_iter()
                .map(|piece| Piece {
                    place: Place {
                        at: piece.place.at + shift,
                        rotation_deg: piece.place.rotation_deg,
                    },
                    ..piece
                })
                .collect();
            groups.push(Group {
                title: format!("{label}: {}", group.title),
                caps,
            });
        }
    }

    Ok(Scene {
        title,
        backdrop: FRAME,
        area,
        under,
        groups,
    })
}

/// Unique colours actually appearing on caps or printed inks in `scene`, in order of appearance.
fn used_colours(scene: &Scene) -> Vec<HexColour> {
    let mut colours = Vec::new();
    let mut push = |hex: HexColour| {
        if !colours.contains(&hex) {
            colours.push(hex);
        }
    };
    for piece in scene.caps() {
        push(piece.style.cap.hex);
        for item in &piece.form.items {
            let hex = match item.ink {
                InkChannel::Legend => piece.inks.legend.colour.hex,
                InkChannel::Sub => piece.inks.sub.colour.hex,
                InkChannel::Sub2 => piece.inks.sub2.colour.hex,
            };
            push(hex);
        }
    }
    colours
}

/// Sets the names above the tiles: the first of its faces that has a character draws it.
struct Headings(Vec<Face>);

/// A name as it is above its tile.
#[derive(Debug, PartialEq)]
struct Heading {
    text: String,
    /// How tall its capitals are, in millimetres.
    cap: f64,
}

impl Headings {
    fn new(context: &LegendContext) -> Result<Self, FusioError> {
        let fonts = context.fonts();
        let jost = fonts
            .bundled(BundledFont::Jost)
            .at_weight(500)
            .map_err(|error| FusioError::runtime(error.to_string()))?;
        let others = [
            BundledFont::FusioSans,
            BundledFont::NotoSansJp,
            BundledFont::NotoSansKr,
            BundledFont::RoundedMplus,
        ];
        let others = others.map(|font| fonts.bundled(font).clone());
        Ok(Self(std::iter::once(jost).chain(others).collect()))
    }

    /// A character's glyph, and the size of its type whose capitals are 1 mm tall.
    fn glyph(&self, c: char) -> Option<(Arc<Glyph>, f64)> {
        let face = self.0.iter().find(|face| face.has(c))?;
        Some((face.glyph(c).ok()?, face.type_size(1.0)))
    }

    /// How far a character runs, for capitals that are 1 mm tall.
    fn advance(&self, c: char) -> f64 {
        self.glyph(c)
            .map_or(BOX_ADVANCE, |(glyph, size)| glyph.advance * size)
    }

    fn width(&self, text: &str) -> f64 {
        text.chars().map(|c| self.advance(c)).sum()
    }

    /// What is above a tile of this width. It is the whole name, if the faces have all of it and it
    /// fits. A name that is not all there could be that of another tile, so the tile's number is in
    /// front of it.
    fn heading(&self, name: &str, number: usize, tile_w: f64) -> Heading {
        let most = tile_w / MIN_LABEL_CAP;
        let drawn = name.chars().all(|c| self.glyph(c).is_some());
        let numbered = format!("{number}. {name}");
        let text = if drawn && self.width(name) <= most {
            name.to_owned()
        } else if self.width(&numbered) <= most {
            numbered
        } else {
            let mut left = most - self.width(&format!("{number}. {CUT}"));
            let fits = |c: &char| {
                left -= self.advance(*c);
                left >= 0.0
            };
            let kept: String = name.chars().take_while(fits).collect();
            format!("{number}. {}{CUT}", kept.trim_end())
        };
        let cap = (tile_w / self.width(&text)).clamp(MIN_LABEL_CAP, LABEL_CAP);
        Heading { text, cap }
    }

    /// A line of text that starts at `(x, baseline)`. A character that no face has is a box.
    fn outline(&self, heading: &Heading, x: f64, baseline: f64) -> BezPath {
        let mut path = BezPath::new();
        let mut x = x;
        for c in heading.text.chars() {
            let place = Affine::translate((x, baseline)) * Affine::scale(heading.cap);
            match self.glyph(c) {
                Some((glyph, size)) => path.extend(place * Affine::scale(size) * &glyph.outline),
                None => path.extend(place * missing_box()),
            }
            x += self.advance(c) * heading.cap;
        }
        path
    }
}

/// The frame that stands for a character that no face has, where capitals are 1 mm tall.
fn missing_box() -> BezPath {
    let outer = Rect::new(0.0, -1.0, BOX_ADVANCE, 0.0).inset((-BOX_STROKE, 0.0));
    let mut path = outer.to_path(0.1);
    path.extend(outer.inset(-BOX_STROKE).to_path(0.1).reverse_subpaths());
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_stacks_wide_panels_and_puts_narrow_panels_side_by_side() {
        // Two wide keyboards stack vertically.
        assert_eq!(choose_grid(2, 310.0, 120.0), (1, 2));
        // Two narrow numpads sit side by side.
        assert_eq!(choose_grid(2, 95.0, 115.0), (2, 1));
        // Three or four wide keyboards form a 2x2 grid.
        assert_eq!(choose_grid(3, 310.0, 120.0), (2, 2));
        assert_eq!(choose_grid(4, 310.0, 120.0), (2, 2));
        // Four full kit sheets form a 2x2 grid.
        assert_eq!(choose_grid(4, 480.0, 300.0), (2, 2));
    }

    #[test]
    fn a_heading_fits_its_tile_and_tells_it_from_the_others() {
        /// A single 1u key with the usual margin.
        const NARROW: f64 = 38.1;
        let context = LegendContext::default();
        let headings = Headings::new(&context).unwrap();
        let heading = |name: &str, number: usize, tile_w: f64| {
            let heading = headings.heading(name, number, tile_w);
            let width = headings.width(&heading.text) * heading.cap;
            assert!(width <= tile_w + 1e-9, "{heading:?} is {width} wide");
            assert!((MIN_LABEL_CAP..=LABEL_CAP).contains(&heading.cap));
            heading
        };
        let whole = |name: &str, cap: f64| Heading {
            text: name.to_owned(),
            cap,
        };
        // As large as can be, then smaller, then cut.
        assert_eq!(heading("night", 2, NARROW), whole("night", LABEL_CAP));
        let smaller = heading("night-harbour", 2, NARROW);
        assert_eq!(smaller.text, "night-harbour");
        assert!(smaller.cap < LABEL_CAP);
        let [one, other] = [(2, "one"), (3, "other")].map(|(number, end)| {
            let name = format!("a-long-name-that-is-the-same-up-to-its-end-{end}");
            assert_eq!(heading(&name, number, 400.0), whole(&name, LABEL_CAP));
            heading(&name, number, NARROW).text
        });
        assert!(
            one.starts_with("2. a-long-name") && one.ends_with(CUT),
            "{one}"
        );
        assert!(
            other.starts_with("3. a-long-name") && other.ends_with(CUT),
            "{other}"
        );

        // Names of other scripts are whole. What no face has is a box, and the number tells which.
        assert_eq!(heading("さくら", 2, 100.0).text, "さくら");
        for (name, number) in [("🌙", 2), ("ไทย", 3)] {
            let heading = heading(name, number, NARROW);
            assert_eq!(heading.text, format!("{number}. {name}"));
            let number = headings.heading(&format!("{number}. "), 1, NARROW);
            let ink = |heading: &Heading| headings.outline(heading, 0.0, 0.0).bounding_box();
            assert!(ink(&heading).width() > ink(&number).width() + 1.0);
        }
    }
}
