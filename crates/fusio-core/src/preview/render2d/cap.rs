//! A cap from straight above, without its legend: what is under it, and the clear parts over it.

use std::f64::consts::{FRAC_PI_2, PI};
use std::fmt::Write as _;

use glam::{DVec2, DVec3, FloatExt, Vec3Swizzles};
use kurbo::{BezPath, Vec2};

use super::elements::{Elements, OWN, Ramp, on_page, polygon, rounded};
use super::light::Shading;
use super::relief::Relief;
use super::scene::Piece;
use crate::material::Finish;
use crate::profile::params::{CapParams, Capsule, Part, ResolvedCap, Solid};
use crate::profile::spec::CapSpec;
use crate::schema::ResolvedColour;

/// How far a cap's shadow falls to the right and to the front, in millimetres.
pub const SHADOW: Vec2 = Vec2::new(0.55, 0.85);

/// How much light is left on a surface in the shadow of the part beside it.
const SHADED: f64 = 0.55;

/// What tells a drawn cap from another.
#[derive(Debug, Clone, Copy)]
pub struct Look<'a> {
    pub cap: CapSpec,
    pub colour: &'a ResolvedColour,
    /// How far it is turned: the lamp stays where it is. In degrees clockwise.
    pub rotation_deg: f64,
}

/// A cap's drawing, as SVG elements in millimetres from the middle of its foot.
#[derive(Debug, Clone, PartialEq)]
pub struct CapDrawing {
    pub cap: CapSpec,
    /// Everything that its legend is printed on.
    pub body: String,
    /// The clear parts over the legend: an indicator window or a lid. Empty without any.
    pub clear: String,
    /// The colours of its flat tops, which are large and change slowly.
    pub tops: Vec<Ramp>,
}

impl<'a> Look<'a> {
    pub fn of(piece: &Piece<'a>) -> Self {
        Self {
            cap: piece.cap,
            colour: &piece.style.cap,
            rotation_deg: piece.place.rotation_deg,
        }
    }

    /// Its name in the file, which says all of it: `cherry-R3-1.75u-stepped-3E6870`.
    pub fn name(&self) -> String {
        let hex = self.colour.hex.to_string();
        let mut words = vec![self.cap.to_string(), hex.replace('#', "")];
        if self.colour.finish != Finish::Solid {
            words.push(self.colour.finish.to_string());
        }
        if self.rotation_deg != 0.0 {
            words.push(format!("turned{}", self.rotation_deg));
        }
        words.join("-").replace(' ', "-")
    }

    pub fn draw(&self) -> CapDrawing {
        let resolved = self.cap.resolve();
        let shading = Shading::new(self.colour, self.rotation_deg);
        let (mut body, mut clear) = (Elements::default(), Elements::default());
        let tops = paint_body(&resolved, &mut body, &shading);
        match lofts(&resolved.clear)[..] {
            [] => {}
            // An insert is flush with the cap, so only its slot shows.
            _ if self.cap.window() => {
                let window = &self.cap.profile().profile().window;
                if let [host, ..] = lofts(&resolved.body)[..] {
                    let middle = host.dish.frame.centre.x;
                    let slot = [
                        DVec2::new(middle - window.half, host.foot.sides.front),
                        DVec2::new(middle + window.half, window.back),
                    ];
                    paint_insert(slot, window.back_radius, &mut clear);
                }
            }
            [lid, ..] => paint_lid(&lid.into(), &shading, &mut clear),
        }
        CapDrawing {
            cap: self.cap,
            tops,
            body: body.into_svg(),
            clear: clear.into_svg(),
        }
    }
}

/// The rectangular lofts among parts, each part's first solid.
fn lofts(parts: &[Part]) -> Vec<&CapParams> {
    fn first(solid: &Solid) -> Option<&CapParams> {
        match solid {
            Solid::Cap(cap) => Some(cap),
            Solid::Tree(parts) => first(&parts.first()?.solid),
            Solid::Poly(_) | Solid::Capsule(_) | Solid::Prism(_) => None,
        }
    }
    parts.iter().filter_map(|part| first(&part.solid)).collect()
}

/// Draw the parts that are not clear, from the lowest up. Returns the colours of their tops.
fn paint_body(cap: &ResolvedCap, elements: &mut Elements, shading: &Shading) -> Vec<Ramp> {
    match (&lofts(&cap.body)[..], cap.legend) {
        // A relegendable cap: the legend is on the block that stands on the base.
        ([base, block], 1) => {
            let (base_relief, block) = (Relief::from(*base), Relief::from(*block));
            let tops = vec![base_relief.dish(shading), block.dish(shading)];
            base_relief.paint_sides(elements, shading, |_| None);
            base_relief.paint_top(elements, &tops[0]);
            block.paint_sides(elements, shading, |_| Some(&base.dish));
            block.paint_top(elements, &tops[1]);
            tops
        }
        // A stepped one: the ledge ends in the raised part, whose shadow falls on it. In front and
        // at the back their walls are one.
        ([raised, ledge], _) => {
            let (raised, step) = (Relief::from(*raised), Relief::from(*ledge));
            let tops = vec![shaded_ledge(raised.top[1].x, shading), raised.dish(shading)];
            step.paint_sides(elements, shading, |_| None);
            step.paint_top(elements, &tops[0]);
            let ground = |normal: DVec3| (normal.x > 0.05).then_some(&ledge.dish);
            raised.paint_sides(elements, shading, ground);
            raised.paint_top(elements, &tops[1]);
            tops
        }
        _ => {
            let Some(relief) = Relief::of(&cap.body[0].solid) else {
                return Vec::new();
            };
            let top = relief.dish(shading);
            relief.paint_sides(elements, shading, |_| None);
            relief.paint_top(elements, &top);
            for part in &cap.body {
                if let Solid::Capsule(bump) = &part.solid {
                    paint_bump(bump, &relief, elements, shading);
                }
            }
            vec![top]
        }
    }
}

/// The colours of a ledge's flat top, in shadow next to the part on its left that ends at `from`.
fn shaded_ledge(from: f64, shading: &Shading) -> Ramp {
    /// How far the shadow reaches from the end of the other part's top, the wall below included.
    const REACH: f64 = 4.4;
    let steps = (0..=24).map(|step| f64::from(step) / 24.0);
    let colours: Vec<_> = steps
        .map(|t| {
            let light = SHADED.lerp(1.0, t * t * (3.0 - 2.0 * t));
            (t * REACH, shading.dimmed(light))
        })
        .collect();
    Ramp::through(DVec2::new(from, 0.0), DVec2::X, &colours)
}

/// Draw a homing bar or nub: what of it stands out of the dish, and its shadow.
fn paint_bump(bump: &Capsule, host: &Relief, elements: &mut Elements, shading: &Shading) {
    let centre = bump.centre.xy();
    let sunk = (host.over(centre).at.z - bump.centre.z).max(0.0);
    let radius = (bump.radius.powi(2) - sunk.powi(2)).max(0.0).sqrt();
    let outline = |middle: DVec2, radius: f64| -> Vec<DVec2> {
        let steps = (0..=16).map(|i| f64::from(i) / 16.0 * PI - FRAC_PI_2);
        let end = |side: f64| {
            steps.clone().map(move |angle| {
                middle + (DVec2::X * bump.half + DVec2::from_angle(angle) * radius) * side
            })
        };
        end(1.0).chain(end(-1.0)).collect()
    };
    let away = DVec2::new(0.08, -0.16);
    elements.flat(
        &polygon(&outline(centre + away, radius)),
        shading.dimmed(SHADED),
    );

    let colours: Vec<_> = (0..=24)
        .map(|step| {
            let across = radius * f64::from(step) / 12.0;
            let y = radius - across;
            let up = (bump.radius.powi(2) - y * y).max(0.0).sqrt();
            (across, shading.bump(DVec3::new(0.0, y, up) / bump.radius))
        })
        .collect();
    let ramp = Ramp::through(centre + DVec2::Y * radius, -DVec2::Y, &colours);
    elements.graded(&polygon(&outline(centre, radius)), &ramp);
}

/// Draw an indicator window's insert, between two opposite corners of its slot. The two at the back
/// are rounded.
fn paint_insert([low, high]: [DVec2; 2], radius: f64, elements: &mut Elements) {
    let corner = |centre: DVec2, from: f64| {
        (0..=8).map(move |i| {
            centre + DVec2::from_angle(from + f64::from(i) / 8.0 * FRAC_PI_2) * radius
        })
    };
    let mut slot = vec![low, low.with_x(high.x)];
    slot.extend(corner(high - radius, 0.0));
    slot.extend(corner(
        DVec2::new(low.x + radius, high.y - radius),
        FRAC_PI_2,
    ));
    let glass = r##"fill="#D3DEE4" fill-opacity="0.72" stroke="#10181C" stroke-opacity="0.55" stroke-width="0.1""##;
    elements.area(&slot, glass);
    let glint = [
        DVec2::new(low.x + 0.35, low.y + 0.5),
        DVec2::new(low.x + 0.75, low.y + 0.5),
        DVec2::new(low.x + 0.75, high.y - 0.5),
        DVec2::new(low.x + 0.35, high.y - 0.5),
    ];
    elements.area(&glint, r##"fill="#FFFFFF" fill-opacity="0.7""##);
}

/// Draw a clear lid: hardly anything over the legend, and round it the thick edge, which gathers the
/// light. On the lamp's side it shines, and on the other one the light comes out again.
fn paint_lid(lid: &Relief, shading: &Shading, elements: &mut Elements) {
    const WHITE: &str = "#FFFFFF";
    const DARK: &str = "#14181C";
    let [low, high] = lid.top;
    let middle = low.midpoint(high);
    let half = shading.from() * (high - low).length() / 2.0;
    let ends = [middle + half, middle - half].map(on_page);
    // From the lamp's side to the other one.
    let mut across = |colour: &str, opacities: &[f64]| {
        let last = (opacities.len() - 1) as f64;
        let stops = opacities.iter().enumerate().map(|(i, opacity)| {
            let at = rounded(i as f64 / last);
            format!(r#"<stop offset="{at}" stop-color="{colour}" stop-opacity="{opacity}"/>"#)
        });
        let [from, to] = ends;
        elements.gradient(
            &format!(
                r#"linearGradient x1="{}" y1="{}" x2="{}" y2="{}""#,
                from.0, from.1, to.0, to.1
            ),
            &stops.collect::<String>(),
        )
    };
    let outline = across(DARK, &[0.12, 0.2, 0.45]);
    let glass = across(WHITE, &[0.5, 0.25, 0.12, 0.3]);
    let shine = across(WHITE, &[1.0, 0.75, 0.3, 0.45, 0.85]);
    let refraction = across(DARK, &[0.1, 0.18, 0.4]);
    let sheen = across(WHITE, &[0.2, 0.08, 0.02, 0.0, 0.03]);

    let line =
        |paint: &str, width: f64| format!(r#"fill="none" stroke="{paint}" stroke-width="{width}""#);
    let mut edge = lid.between(0.0);
    edge.extend(lid.rim());
    elements.path(&edge, &format!(r#"fill="{glass}" fill-rule="evenodd""#));
    elements.path(&lid.between(0.0), &line(&outline, 0.16));
    elements.path(&lid.between(0.42), &line(&shine, 0.34));
    elements.path(&lid.between(0.85), &line(&refraction, 0.2));
    elements.path(&lid.rim(), &format!(r#"fill="{sheen}""#));
}

/// The mark of a cap that is sculpted for another row than its seat's: a dot on its front right
/// corner, where it is clear of the legend.
pub fn mark(cap: &CapSpec) -> String {
    /// From the corner of the foot.
    const IN: f64 = 1.9;
    let half = cap
        .footprint()
        .into_iter()
        .reduce(DVec2::max)
        .unwrap_or_default();
    let (x, y) = on_page(DVec2::new(half.x - IN, IN - half.y));
    format!(
        r##"<circle cx="{x}" cy="{y}" r="0.75" fill="#F2B134" stroke="#1B1E24" stroke-width="0.2"/>"##
    )
}

/// The radius of a cap's corners where it touches what it lies on, as good as sharp.
pub const FOOT_CORNER: f64 = 0.4;

/// A corner of something that casts a shadow.
#[derive(Debug, Clone, Copy)]
pub struct Corner {
    /// Where it is before it is rounded.
    pub at: DVec2,
    pub radius: f64,
}

/// The shadow that something casts on what it lies on, as SVG elements like a cap's. The foot is
/// given by its corners, counter-clockwise.
///
/// It is made of a strip along each side and a piece round each corner that sticks out, from the way
/// that one side looks to that of the next: a square at a right angle. They fade outwards, and are
/// drawn with sharp edges: they lie side by side, so no pixel is in two of them or in none.
///
/// Each side needs room for what its two ends take, at a right angle 2 mm each or the corner's
/// radius if that is more, which the sides of all caps and cases have.
pub fn shadow(foot: &[Corner]) -> String {
    /// How dark it is under the foot.
    const DARKEST: f64 = 0.36;
    /// Where it begins to fade and where it ends, from the foot outwards.
    const FADE: [f64; 2] = [-0.4, 1.9];
    const STOPS: u32 = 8;
    /// What is this far inside is under it wherever its shadow falls.
    const HIDDEN: f64 = -2.0;

    let mut elements = Elements::default();
    let mut stops = String::new();
    for stop in 0..=STOPS {
        let share = f64::from(stop) / f64::from(STOPS);
        let dark = DARKEST * (1.0 - share * share * (3.0 - 2.0 * share));
        // Writing to a string never fails.
        let _ = write!(
            stops,
            r#"<stop offset="{share}" stop-opacity="{}"/>"#,
            rounded(dark)
        );
    }
    // The first gradient has the stops, and the others refer to it.
    let mut fade = |elements: &mut Elements, element: &str| {
        if stops.is_empty() {
            let element = format!(r##"{element} xlink:href="#{OWN}0""##);
            elements.gradient(&element, "")
        } else {
            elements.gradient(element, &std::mem::take(&mut stops))
        }
    };
    let n = foot.len();
    let along = |i: usize| (foot[(i + 1) % n].at - foot[i % n].at).normalize();
    let sticks_out = |i: usize| along(i + n - 1).perp_dot(along(i)) > 0.0;
    // How far lines a millimetre in from both sides of a corner meet from it, along either side: 1
    // at a right angle, and next to nothing where a corner hardly turns.
    let reach_of = |i: usize| {
        let (arriving, leaving) = (along(i + n - 1), along(i));
        arriving.perp_dot(leaving).abs() / (1.0 + arriving.dot(leaving))
    };
    for i in 0..n {
        let (start, end) = (foot[i], foot[(i + 1) % n]);
        let way = along(i);
        // Outwards is on the right.
        let out = -way.perp();
        let [from, to] = FADE.map(|by| on_page(start.at + out * by));
        let paint = fade(
            &mut elements,
            &format!(
                r#"linearGradient x1="{}" y1="{}" x2="{}" y2="{}""#,
                from.0, from.1, to.0, to.1
            ),
        );
        // Its ends are square beside a corner that sticks out, and everywhere else they meet those
        // of the next strips slantwise.
        let cut = |i: usize, radius: f64, by: f64| {
            let from_side = if sticks_out(i) { radius.max(-by) } else { by };
            from_side * reach_of(i)
        };
        // Each end begins as far inside as its own corner is round. On a short side, the two would
        // cross further in.
        let at_first = [HIDDEN.min(-start.radius), -start.radius, FADE[1]]
            .map(|by| start.at + out * by + way * cut(i, start.radius, by));
        let at_last = [FADE[1], -end.radius, HIDDEN.min(-end.radius)]
            .map(|by| end.at + out * by - way * cut(i + 1, end.radius, by));
        let strip = [at_first, at_last].concat();
        elements.path(&joined(&strip), &format!(r#"fill="{paint}""#));

        if sticks_out(i) {
            let before = -along(i + n - 1).perp();
            // From the corner's middle to where lines a millimetre out from both sides meet.
            let outwards = (before + out) / (1.0 + before.dot(out));
            let middle = start.at - outwards * start.radius;
            let reach = start.radius + FADE[1];
            let (x, y) = on_page(middle);
            let paint = fade(
                &mut elements,
                &format!(
                    r#"radialGradient cx="{x}" cy="{y}" r="{}" fr="{}""#,
                    rounded(reach),
                    rounded((start.radius + FADE[0]).max(0.0))
                ),
            );
            let piece = [
                middle,
                middle + before * reach,
                middle + outwards * reach,
                middle + out * reach,
            ];
            elements.path(&joined(&piece), &format!(r#"fill="{paint}""#));
        }
    }
    format!(
        r#"<g shape-rendering="crispEdges">{}</g>"#,
        elements.into_svg()
    )
}

/// A closed outline with all of its points, on the page.
fn joined(outline: &[DVec2]) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(on_page(outline[0]));
    for point in &outline[1..] {
        path.line_to(on_page(*point));
    }
    path.close_path();
    path
}

/// An outline given by its corners, counter-clockwise, each rounded to a radius, grown to all
/// sides.
pub fn grown(corners: &[DVec2], corner: f64, by: f64) -> BezPath {
    let radius = (corner + by).max(FOOT_CORNER);
    let n = corners.len();
    let mut path = BezPath::new();
    for i in 0..n {
        let arriving = (corners[i] - corners[(i + n - 1) % n]).normalize();
        let leaving = (corners[(i + 1) % n] - corners[i]).normalize();
        // Outwards is on the right.
        let corner = corners[i] - (arriving.perp() + leaving.perp()) * by;
        let start = on_page(corner - arriving * radius);
        if i == 0 {
            path.move_to(start);
        } else {
            path.line_to(start);
        }
        path.quad_to(on_page(corner), on_page(corner + leaving * radius));
    }
    path.close_path();
    path
}

#[cfg(test)]
mod tests {
    use kurbo::{ParamCurveNearest, Point, Shape as _};

    use super::*;

    /// A place is in one piece of the shadow, and in one only.
    #[test]
    fn a_shadow_has_neither_gaps_nor_double_places() {
        const CORNER: f64 = 7.0;
        let straight = [(0.0, 0.0), (90.0, 0.0), (90.0, 40.0), (0.0, 40.0)];
        // A front with a sharp point, and corners that hardly turn.
        let slanted = [
            (0.0, 0.0),
            (40.0, -14.0),
            (47.0, -14.2),
            (90.0, 0.0),
            (90.0, 40.0),
            (45.0, 40.4),
            (0.0, 40.0),
        ];
        let pointed = [(0.0, 0.0), (90.0, 20.0), (0.0, 40.0)];
        // Two sides that have room for one corner of each kind, and not for two of the rounder ones.
        let narrow = [(0.0, 0.0), (11.0, 0.0), (11.0, 40.0), (0.0, 40.0)];
        // All corners alike, and then every other one less round.
        let feet = [
            (&straight[..], &[CORNER, 3.0][..]),
            (&slanted, &[CORNER, 3.0]),
            (&pointed, &[CORNER, 3.0]),
            (&narrow, &[3.0]),
        ];
        for (foot, others) in feet {
            for &other in others {
                let foot: Vec<DVec2> = foot.iter().copied().map(DVec2::from).collect();
                let radii = [CORNER, other].into_iter().cycle();
                let corners = foot.iter().zip(radii);
                let corners: Vec<_> = corners.map(|(&at, radius)| Corner { at, radius }).collect();
                let drawn = shadow(&corners);
                let pieces: Vec<BezPath> = drawn
                    .split(r#"<path d=""#)
                    .skip(1)
                    .map(|rest| BezPath::from_svg(rest.split('"').next().unwrap()).unwrap())
                    .collect();
                assert_eq!(pieces.len(), 2 * foot.len());
                let sides = polygon(&foot);
                let mut seen = 0;
                for x in -20..960 {
                    for y in -440..180 {
                        // Off the places where pieces meet.
                        let at =
                            Point::new(f64::from(x) / 10.0 + 0.031, f64::from(y) / 10.0 + 0.047);
                        let off = sides
                            .segments()
                            .map(|side| side.nearest(at, 1e-6).distance_sq);
                        let off = off.fold(f64::MAX, f64::min).sqrt();
                        let inside = sides.contains(at);
                        // Beside a corner, the shadow goes round it.
                        let corners = foot.iter().map(|c| Point::new(c.x, -c.y).distance(at));
                        let by_corner = corners.fold(f64::MAX, f64::min) < 3.0 * CORNER;
                        let covered = if inside {
                            off < other - 0.01
                        } else {
                            off < 1.89 && !by_corner
                        };
                        let count = pieces.iter().filter(|piece| piece.contains(at)).count();
                        assert!(count <= 1, "{at}: in {count}");
                        if covered {
                            assert_eq!(count, 1, "{at}");
                            seen += 1;
                        }
                    }
                }
                assert!(seen > 10_000, "{seen}");
            }
        }
    }
}
