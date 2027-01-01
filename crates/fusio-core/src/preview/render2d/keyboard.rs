//! A keyboard: its caps in their body or on a plain board, and an outline for each seat that has
//! none.

use std::fmt::Write as _;

use glam::DVec2;
use kurbo::{Rect, RoundedRect, Vec2};

use super::cap::{self, FOOT_CORNER, grown, shadow};
use super::elements::{Elements, OWN, rounded, title_element};
use super::light::hex;
use super::scene::{Group, Piece, Place, Scene, page_round};
use crate::FusioError;
use crate::colour::HexColour;
use crate::kit::keyset::Keyset;
use crate::layout::body::{Corner, Plan};
use crate::layout::model::Seat;
use crate::layout::place::{Missing, Placed, Worn};
use crate::layout::stand::PITCH;
use crate::surface::InkChannel;
use crate::surface::fonts::BundledFont;
use crate::surface::legends::standard;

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
        /// How light a line is at least. The well of a dark case is next to black, and what it lacks
        /// has to show there too.
        const LEAST_LINE: f64 = 0.25;
        let shaded = |share: f64| case.to_linear().map(|own| own * share);
        let line = shaded(0.7);
        let more = (LEAST_LINE - line.iter().sum::<f64>() / 3.0).max(0.0);
        Self {
            rim: case,
            well: hex(shaded(0.16)),
            line: hex(line.map(|own| own + more)),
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
        let plans = placed.layout.plan();
        let frames = plans.iter().flatten().map(|plan| bounds(&plan.frame));
        let area = match frames.reduce(|all, frame| all.union(frame)) {
            // All of the body is there, also where the layout leaves out seats.
            Some(frames) => page_round(frames, (margin - RIM).max(ROOM)),
            None => page_round(seats, margin.max(RIM + ROOM)),
        };
        let place = |seat: &Seat| Place {
            at: (seat.rect.center().to_vec2() * PITCH - area.origin().to_vec2()).to_point(),
            rotation_deg: seat.rotation_deg,
        };
        let case_override = placed
            .placement
            .and_then(|placement| placement.case.as_ref())
            .map(|colour| colour.hex);
        let paint = placed.layout.case.map_or_else(
            || Paint::on(keyset.backdrop.hex),
            |case| Paint::of(case_override.unwrap_or(case.colour)),
        );
        let corner = area.origin().to_vec2();
        let mut under = plans.map_or_else(
            || plain_board(seats - corner, &paint),
            |plans| case_board(&plans, corner, &paint),
        );
        for missing in &placed.missing {
            let ghost = empty_seat(keyset, placed, missing, &paint)?;
            // Writing to a string never fails.
            let _ = writeln!(
                under,
                r#"<g transform="{}">{}{ghost}</g>"#,
                place(missing.seat),
                title_element(&format!("{} has no cap ({})", missing.seat.id, missing.cap)),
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

/// The box round a ring in the picture, where y runs down.
fn bounds(ring: &[Corner]) -> Rect {
    let corners = ring.iter().map(|corner| corner.at);
    let least = corners.clone().fold(DVec2::MAX, DVec2::min);
    let most = corners.fold(DVec2::MIN, DVec2::max);
    Rect::new(least.x, -most.y, most.x, -least.y)
}

/// The outer edge of a body in the picture, if it is a box with corners that are all round alike.
fn frame(plan: &Plan) -> Option<RoundedRect> {
    let ring = &plan.frame;
    let area = bounds(ring);
    let of_box = |corner: &Corner| {
        let on = |at: f64, ends: [f64; 2]| ends.contains(&at);
        let is_corner = on(corner.at.x, [area.x0, area.x1]) && on(-corner.at.y, [area.y0, area.y1]);
        is_corner && corner.radius.total_cmp(&ring[0].radius).is_eq()
    };
    let is_box = ring.len() == 4 && ring.iter().all(of_box);
    is_box.then(|| area.to_rounded_rect(ring[0].radius))
}

/// A plain board under the seats, with a well that they are in.
fn plain_board(seats: Rect, paint: &Paint) -> String {
    let round = |by: f64, radius: f64| seats.inflate(by, by).to_rounded_rect(radius);
    let frame = rect(&round(RIM, CORNER), paint.rim);
    let well = rect(&round(PLAY, 1.2), paint.well);
    board(&board_shadow(seats, RIM, CORNER), &frame, &well)
}

/// A keyboard's bodies, whose openings are the wells. The page's corner is at `corner`.
fn case_board(plans: &[Plan], corner: Vec2, paint: &Paint) -> String {
    let to_page = DVec2::new(-corner.x, corner.y);
    let (mut shadows, mut frames) = (String::new(), String::new());
    let mut wells = Elements::default();
    let area = |elements: &mut Elements, ring: &[DVec2], colour: HexColour| {
        let ring: Vec<DVec2> = ring.iter().map(|at| *at + to_page).collect();
        elements.area(&ring, &format!(r#"fill="{colour}""#));
    };
    for (n, plan) in plans.iter().enumerate() {
        let shadow = if let Some(frame) = frame(plan) {
            let frame = frame - corner;
            frames += &rect(&frame, paint.rim);
            board_shadow(frame.rect(), 0.0, frame.radii().top_left)
        } else {
            let on_page = |corner: &Corner| cap::Corner {
                at: corner.at + to_page,
                radius: corner.radius,
            };
            let corners: Vec<_> = plan.frame.iter().map(on_page).collect();
            let mut edge = Elements::default();
            area(&mut edge, &plan.edge(), paint.rim);
            frames += &edge.into_svg();
            shadow_round(Vec2::ZERO, &corners)
        };
        // Each shadow counts its gradients from 0, and on the page they need names of their own.
        shadows += &match n {
            0 => shadow,
            _ => shadow.replace(OWN, &format!("{OWN}{n}-")),
        };
        for well in &plan.wells {
            area(&mut wells, &well.edge, paint.well);
            for island in &well.islands {
                area(&mut wells, island, paint.rim);
            }
        }
    }
    board(&shadows, &frames, &wells.into_svg())
}

fn board(shadow: &str, frame: &str, well: &str) -> String {
    format!("<g><title>Board</title>{shadow}{frame}{well}</g>\n")
}

/// The shadow of a board that reaches beyond an area by some millimetres.
fn board_shadow(area: Rect, by: f64, radius: f64) -> String {
    let half = DVec2::new(area.width(), area.height()) / 2.0 + by;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|corner| cap::Corner {
        at: half * DVec2::from(corner),
        radius,
    });
    shadow_round(area.center().to_vec2(), &corners)
}

/// The shadow of a board with these corners round a place on the page, which falls to the right and
/// to the front.
fn shadow_round(middle: Vec2, corners: &[cap::Corner]) -> String {
    format!(
        r#"<g transform="translate({} {})">{}</g>"#,
        rounded(middle.x + 0.8),
        rounded(middle.y + 1.4),
        shadow(corners),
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
    let id = missing.seat.legend();
    let legend = standard::find(&kit.legends, id, kit.profile, &keyset.context).ok()?;
    let top = missing.cap.top_rect();
    let form = legend.for_cap(&missing.cap);
    let art = form.draw(top.size(), &keyset.context).ok()?;
    let inks = InkChannel::ALL.iter();
    let inks: String = inks.map(|&ink| art.svg(ink, paint.line)).collect();
    let (x, y) = (rounded(top.x0), rounded(-top.y1));
    Some(format!(r#"<g transform="translate({x} {y})">{inks}</g>"#))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use kurbo::{BezPath, PathEl, Point};

    use super::*;
    use crate::layout::body::{Opening, Outline, Ring};

    #[test]
    fn an_empty_seat_shows_in_a_case_of_any_colour() {
        for case in [
            "#CFCAC0", "#FFFFFF", "#7A3B3B", "#1F3FBF", "#30343A", "#000000",
        ] {
            let paint = Paint::of(case.parse().unwrap());
            let [line, well] = [paint.line, paint.well].map(|colour| colour.to_lab().l);
            assert!(line - well > 30.0, "{case}: {line} on {well}");
        }
    }

    /// A box between two corners, counter-clockwise from the front left.
    fn ring([left, front]: [f64; 2], [right, back]: [f64; 2], radius: f64) -> Ring {
        let corners = [(left, front), (right, front), (right, back), (left, back)];
        let corner = |at: (f64, f64)| Corner {
            at: at.into(),
            radius,
        };
        corners.map(corner).into()
    }

    #[test]
    fn a_frame_that_is_no_box_with_equal_corners_is_drawn_as_it_is() {
        let paint = Paint::of(HexColour::new(0xCF, 0xCA, 0xC0));
        let fill = format!(r#"fill="{}"/>"#, paint.rim);
        let drawn = |plan: Plan| {
            let svg = case_board(&[plan], Vec2::ZERO, &paint);
            let frame = svg.split('<').find(|element| element.contains(&fill));
            frame.unwrap().to_owned()
        };
        let plan = |edge: Ring| {
            Plan::of(&Outline {
                edge,
                openings: Vec::new(),
            })
        };
        let usual = ring([0.0, -60.0], [100.0, 0.0], 7.0);
        assert!(drawn(plan(usual.clone())).starts_with("rect "));

        // One corner is rounder than the others.
        let mut rounder = usual.clone();
        rounder[1].radius = 20.0;
        // The front goes down to the right, as beside turned keys.
        let mut slanted = usual;
        slanted[1].at.y = -70.0;
        for edge in [rounder, slanted] {
            let of_shell = plan(edge.clone()).edge();
            let frame = drawn(plan(edge));
            let path = frame.split(r#" d=""#).nth(1).unwrap();
            let path = BezPath::from_svg(path.split('"').next().unwrap()).unwrap();
            let corners: Vec<Point> = path
                .elements()
                .iter()
                .filter_map(PathEl::end_point)
                .collect();
            assert_eq!(corners.len(), of_shell.len());
            for (at, expected) in corners.iter().zip(of_shell) {
                let off = (at.x - expected.x).hypot(at.y + expected.y);
                assert!(off < 1e-3, "{at} and {expected}");
            }
        }
    }

    #[test]
    fn a_board_has_each_body_with_its_wells_and_islands() {
        let mut mouth = ring([10.0, -50.0], [90.0, -10.0], 1.0);
        mouth.reverse();
        let whole = Outline {
            edge: ring([0.0, -60.0], [100.0, 0.0], 7.0),
            openings: vec![Opening {
                edge: mouth,
                islands: vec![ring([40.0, -40.0], [60.0, -20.0], 1.0)],
            }],
        };
        let solid = Outline {
            edge: ring([110.0, -60.0], [150.0, -5.0], 3.0),
            openings: Vec::new(),
        };
        let paint = Paint::of(HexColour::new(0xCF, 0xCA, 0xC0));
        let plans = [whole, solid].map(|outline| Plan::of(&outline));
        let svg = case_board(&plans, Vec2::new(-20.0, -30.0), &paint);
        let (rim, well) = (paint.rim, paint.well);

        let frames = [
            format!(r#"<rect x="20" y="30" width="100" height="60" rx="7" fill="{rim}"/>"#),
            format!(r#"<rect x="130" y="35" width="40" height="55" rx="3" fill="{rim}"/>"#),
        ];
        let (shadows, rest) = svg.split_once(&frames.concat()).unwrap();
        assert_eq!(shadows.matches("translate(").count(), 2);
        // Every gradient has a name of its own, and those that take their stops from another one
        // take them from their own shadow's.
        let names = |before: &str| -> Vec<&str> {
            let found = shadows.split(before).skip(1);
            found.map(|rest| rest.split('"').next().unwrap()).collect()
        };
        let own = names(r#" id=""#);
        assert_eq!(own.iter().collect::<BTreeSet<_>>().len(), own.len());
        assert_eq!(own.len(), 2 * 8);
        let (first, second) = shadows.split_at(shadows.rfind("<g transform").unwrap());
        for (shadow, stops) in [(first, "#@0"), (second, "#@1-0")] {
            assert_eq!(shadow.matches("xlink:href").count(), 7);
            assert_eq!(shadow.matches(&format!(r#"href="{stops}""#)).count(), 7);
        }
        // The island is over the well that it is in.
        let paths: Vec<_> = rest.split("<path ").skip(1).collect();
        let starts = |path: &str, start: &str, colour: HexColour| {
            path.starts_with(start) && path.contains(&format!(r#"fill="{colour}"/>"#))
        };
        assert_eq!(paths.len(), 2);
        assert!(starts(paths[0], r#"d="M30 41"#, well), "{}", paths[0]);
        assert!(starts(paths[1], r#"d="M60 69"#, rim), "{}", paths[1]);
    }
}
