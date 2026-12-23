//! A keyboard: its caps in their case or on a plain board, and an outline for each seat that has
//! none.

use std::fmt::Write as _;

use glam::DVec2;
use kurbo::{Rect, RoundedRect, Vec2};

use super::cap::{FOOT_CORNER, grown, shadow};
use super::elements::{Elements, rounded};
use super::light::hex;
use super::scene::{Group, Piece, Place, Scene, page_round};
use crate::FusioError;
use crate::colour::HexColour;
use crate::kit::keyset::Keyset;
use crate::layout::ExampleBoard;
use crate::layout::hhkb::Plan;
use crate::layout::model::Seat;
use crate::layout::place::{Missing, Placed, Worn};
use crate::layout::stand::PITCH;
use crate::surface::InkChannel;
use crate::surface::fonts::BundledFont;
use crate::surface::legends::standard;
use crate::surface::legends::svg::escaped;

/// How far a plain board reaches beyond the seats, in millimetres.
const RIM: f64 = 8.0;
/// The radius of its corners.
const CORNER: f64 = 4.0;
/// How much wider than the seats its well is that they are in, on each side.
const PLAY: f64 = 0.9;
/// The least backdrop round the board.
const ROOM: f64 = 8.0;

/// How the board and the empty seats on it are painted.
struct Paint {
    rim: HexColour,
    well: HexColour,
    /// Of the outline and the legend of an empty seat.
    line: HexColour,
}

impl Paint {
    /// The colours of a case, with the well in its shade.
    fn of(case: HexColour) -> Self {
        let shaded = |share: f64| hex(case.to_linear().map(|own| own * share));
        Self {
            rim: case,
            well: shaded(0.16),
            line: shaded(0.7),
        }
    }

    /// For a board without a case: greys with a little of the backdrop's hue, which stand out from
    /// it.
    fn on(backdrop: HexColour) -> Self {
        let own = backdrop.to_linear();
        let grey = own.iter().sum::<f64>() / 3.0;
        let muted = own.map(|channel| f64::midpoint(channel, grey));
        let light = backdrop.to_lab().l > 50.0;
        let (rim, well, line) = if light {
            ([0.46, 0.0], [0.30, 0.0], [1.0, 0.25])
        } else {
            ([1.5, 0.035], [0.7, 0.008], [1.0, 0.24])
        };
        let mixed = |[share, more]: [f64; 2]| hex(muted.map(|own| own * share + more));
        Self {
            rim: mixed(rim),
            well: mixed(well),
            line: mixed(line),
        }
    }
}

impl<'a> Scene<'a> {
    pub fn of_keyboard(keyset: &Keyset, placed: &'a Placed<'a>) -> Result<Self, FusioError> {
        let seats = placed.layout.bounds().scale_from_origin(PITCH);
        let margin = keyset.margin * PITCH;
        let case = placed.layout.case;
        let plan = case.map(ExampleBoard::plan);
        let area = match &plan {
            // All of the case is there, also where the layout leaves out seats.
            Some(plan) => page_round(from_above(plan.frame.rect()), (margin - RIM).max(ROOM)),
            None => page_round(seats, margin.max(RIM + ROOM)),
        };
        let place = |seat: &Seat| Place {
            at: (seat.rect.center().to_vec2() * PITCH - area.origin().to_vec2()).to_point(),
            rotation_deg: seat.rotation_deg,
        };
        let paint = case.map_or_else(
            || Paint::on(keyset.backdrop.hex),
            |board| Paint::of(board.colour()),
        );
        let corner = area.origin().to_vec2();
        let mut under = plan.map_or_else(
            || plain_board(seats - corner, &paint),
            |plan| case_board(&plan, corner, &paint),
        );
        for missing in &placed.missing {
            let ghost = empty_seat(keyset, placed, missing, &paint)?;
            // Writing to a string never fails.
            let _ = writeln!(
                under,
                r#"<g transform="{}"><title>{} has no cap ({})</title>{ghost}</g>"#,
                place(missing.seat),
                escaped(&missing.seat.id),
                missing.cap,
            );
        }
        let caps = placed.caps.iter().map(|worn| piece(worn, place(worn.seat)));
        let by = placed.placement.map(|placement| &placement.name);
        Ok(Self {
            title: match by {
                Some(name) => format!("{}: {name}, {}", keyset.name, placed.layout.name),
                None => format!("{}: {}", keyset.name, placed.layout.name),
            },
            backdrop: keyset.backdrop.hex,
            area,
            under,
            groups: vec![Group {
                title: "Caps".to_owned(),
                caps: caps.collect(),
            }],
        })
    }
}

fn piece<'a>(worn: &'a Worn<'a>, place: Place) -> Piece<'a> {
    let mut title = format!("{} ({}, {})", worn.name, worn.cap, worn.style.name);
    if worn.has_wrong_row() {
        let _ = write!(title, " on a seat in {}", worn.seat.cap.row());
    }
    Piece {
        title,
        place,
        cap: worn.cap,
        style: worn.style,
        form: &worn.form,
        inks: worn.inks(),
        key: worn.from,
        marked: worn.has_wrong_row(),
    }
}

/// A box in the plate's frame as one in the picture, where y runs down.
fn from_above(area: Rect) -> Rect {
    Rect::new(area.x0, -area.y1, area.x1, -area.y0)
}

/// A plain board under the seats, with a well that they are in.
fn plain_board(seats: Rect, paint: &Paint) -> String {
    let round = |by: f64, radius: f64| seats.inflate(by, by).to_rounded_rect(radius);
    let frame = rect(&round(RIM, CORNER), paint.rim);
    let well = rect(&round(PLAY, 1.2), paint.well);
    board(&board_shadow(seats, RIM, CORNER), &frame, &well)
}

/// A case whose key field is the well. The page's corner is at `corner`.
fn case_board(plan: &Plan, corner: Vec2, paint: &Paint) -> String {
    let frame = from_above(plan.frame.rect()) - corner;
    let radius = plan.frame.radii().top_left;
    let to_page = DVec2::new(-corner.x, corner.y);
    let field: Vec<DVec2> = plan.field.iter().map(|at| *at + to_page).collect();
    let mut well = Elements::default();
    well.area(&field, &format!(r#"fill="{}""#, paint.well));
    board(
        &board_shadow(frame, 0.0, radius),
        &rect(&frame.to_rounded_rect(radius), paint.rim),
        &well.into_svg(),
    )
}

fn board(shadow: &str, frame: &str, well: &str) -> String {
    format!("<g><title>Board</title>{shadow}{frame}{well}</g>\n")
}

/// The shadow of a board that reaches beyond an area by some millimetres.
fn board_shadow(area: Rect, by: f64, radius: f64) -> String {
    let half = DVec2::new(area.width(), area.height()) / 2.0 + by;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|corner| half * DVec2::from(corner));
    let middle = area.center();
    format!(
        r#"<g transform="translate({} {})">{}</g>"#,
        rounded(middle.x + 0.8),
        rounded(middle.y + 1.4),
        shadow(&corners, radius),
    )
}

/// A rectangle with corners that are all round alike.
fn rect(area: &RoundedRect, colour: HexColour) -> String {
    let (at, radius) = (area.rect(), area.radii().top_left);
    format!(
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{radius}" fill="{colour}"/>"#,
        rounded(at.x0),
        rounded(at.y0),
        rounded(at.width()),
        rounded(at.height()),
    )
}

/// The elements of a seat without a cap: the outline of the cap that it needs, where its legend
/// would be, and its row and size.
fn empty_seat(
    keyset: &Keyset,
    placed: &Placed,
    missing: &Missing,
    paint: &Paint,
) -> Result<String, FusioError> {
    /// How tall the capitals of the row and the size are.
    const CAPITALS: f64 = 1.9;
    /// Where they stand, from the front of the foot.
    const RISE: f64 = 1.7;

    let cap = missing.cap;
    let foot = cap.footprint();
    let mut elements = Elements::default();
    let line = format!(
        r#"fill="none" stroke="{}" stroke-width="0.3" stroke-dasharray="1.2 0.9""#,
        paint.line
    );
    elements.path(&grown(&foot, FOOT_CORNER, -0.5), &line);

    let fill = format!(r#"fill="{}""#, paint.line);
    let face = keyset.context.fonts().bundled(BundledFont::Jost);
    let size = face.type_size(CAPITALS);
    let text = format!("{} {}", cap.row(), cap.size());
    let front = foot.iter().map(|corner| corner.y).fold(0.0, f64::min);
    let label = face.advance(&text, size, 0.0).and_then(|width| {
        let right = foot.iter().filter(|corner| corner.y <= front);
        let ends = right.fold([f64::MAX, f64::MIN], |[from, to], corner| {
            [from.min(corner.x), to.max(corner.x)]
        });
        let start = f64::midpoint(ends[0], ends[1]) - width / 2.0;
        face.outline(&text, (start, -front - RISE), size, 0.0)
    });
    // It is Fusio's own text in a font that it ships.
    let label = label.map_err(|error| FusioError::runtime(error.to_string()))?;
    elements.path(&label, &fill);
    Ok(elements.into_svg() + &legend(keyset, placed, missing, paint).unwrap_or_default())
}

/// What the missing cap would print, all in the colour of its outline. `None` if its first legend
/// is one that the first kit does not know or cannot print there.
fn legend(keyset: &Keyset, placed: &Placed, missing: &Missing, paint: &Paint) -> Option<String> {
    let kit = placed.kits.first()?.kit;
    let legend = standard::find(&kit.legends, missing.seat.legend(), &keyset.context).ok()?;
    let top = missing.cap.top_rect();
    let form = legend.for_cap(&missing.cap);
    let art = form.draw(top.size(), &keyset.context).ok()?;
    let inks = InkChannel::ALL.iter();
    let inks: String = inks.map(|&ink| art.svg(ink, paint.line)).collect();
    let (x, y) = (rounded(top.x0), rounded(-top.y1));
    Some(format!(r#"<g transform="translate({x} {y})">{inks}</g>"#))
}
