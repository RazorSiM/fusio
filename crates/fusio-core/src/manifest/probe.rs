//! Where on a kit sheet to measure which colours the caps were rendered in.
//!
//! A probe is on a cap's printed top with nothing but plain plastic round it. A slope gets more or
//! less light than level ground and reads a little lighter or darker, so a probe is where the top
//! is most level: on the middle line of a scooped top, on the crest of a spacebar. A round dish full
//! of legends may have room only where it is steep. Such a cap has no probe if another one shows the
//! same plastic better.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::{DAffine3, DVec2, DVec3, Vec3Swizzles};
use kurbo::{BezPath, ParamCurveNearest, PathEl, PathSeg, Point, Rect, Shape};
use rayon::prelude::*;

use super::tidy;
use crate::kit::kit::{Key, Kit};
use crate::mesh::shape::CapSurface;
use crate::profile::CapShape;
use crate::profile::params::Solid;
use crate::profile::spec::CapSpec;
use crate::schema::{CapInstance, LegendUv, Probe};
use crate::surface::InkChannel;
use crate::surface::atlas::{LegendAtlas, PX_PER_MM};

/// How much plain plastic there is round a probe, in millimetres. A renderer takes the mean of
/// several pixels, and the light that an edge or an ink throws beside it should not count.
const CLEAR: f64 = 1.5;

/// How far apart the spots are that can be probes, in millimetres.
const STEP: f64 = 0.5;

/// Spots whose slopes differ by less than about this much are equally good, in degrees.
const SLOPE_STEP: f64 = 0.25;

/// The steepest that a probe should be, in degrees. That leaves one to SA's R1, whose most level spots
/// have 6.5 degrees. In renders, those are off by up to 1.0 as a CIEDE2000 difference, spots of 7
/// degrees by 1.1 and spots of 13 degrees by 1.6. Over 1, the colour check warns.
const STEEPEST: f64 = 6.75;

/// The points on each side and each corner of a printed top's edge.
const EDGE_STEPS: u32 = 16;

/// A probe on every cap that has room for one where it is level enough. A plastic that none of these
/// has gets its least steep one, so that it is measured at all. `stands` has where each key's cap
/// lies on the sheet, and `caps` what the manifest says of it.
pub fn probes(
    keys: &[(&Kit, &Key)],
    stands: &[DAffine3],
    caps: &[CapInstance],
    atlas: &LegendAtlas,
) -> Vec<Probe> {
    let specs: BTreeSet<CapSpec> = keys.iter().map(|(_, key)| key.cap).collect();
    let tops = specs.into_par_iter().map(|cap| (cap, Top::of(&cap)));
    let tops: BTreeMap<CapSpec, Top> = tops.collect();
    let placed = keys.par_iter().zip(stands).zip(caps);
    let found = placed.filter_map(|(((_, key), stand), cap)| {
        let spot = tops[&key.cap].free_spot(cap.legend_uv.as_ref(), atlas)?;
        let probe = Probe {
            cap: cap.name.clone(),
            point_mm: stand.transform_point3(spot.at).to_array().map(tidy),
            reference: key.style.cap.hex,
        };
        let plastic = (key.style.cap.hex, key.style.cap.finish);
        Some((plastic, spot.too_steep, probe))
    });
    let found: Vec<_> = found.collect();
    // How steep the best one of each plastic is, and which one that is.
    let mut best = HashMap::new();
    for (i, (plastic, too_steep, _)) in found.iter().enumerate() {
        let least = best.entry(*plastic).or_insert((*too_steep, i));
        *least = (*least).min((*too_steep, i));
    }
    let found = found.into_iter().enumerate();
    let kept =
        found.filter(|(i, (plastic, too_steep, _))| *too_steep == 0 || best[plastic].1 == *i);
    kept.map(|(_, (_, _, probe))| probe).collect()
}

/// A place on a printed top that can be a probe.
#[derive(Debug, Clone, Copy)]
struct Spot {
    at: DVec3,
    /// How much steeper it is than a probe should be, in steps of `SLOPE_STEP`.
    too_steep: u32,
}

/// A cap's printed top, in the frame of its mesh.
struct Top {
    /// The box round it.
    print: Rect,
    /// Its edge, where the rounding begins.
    edge: BezPath,
    /// The box round its homing bar or nub.
    mark: Option<Rect>,
    /// Points all over it, the most level first and among those the ones nearest to its middle.
    spots: Vec<Spot>,
}

impl Top {
    fn of(cap: &CapSpec) -> Self {
        let resolved = cap.resolve();
        let (surface, pieces, dish, lift) = match resolved.printed() {
            Solid::Cap(top) => (CapSurface::from(&**top), 8, top.dish, top.lift),
            Solid::Poly(top) => (CapSurface::from(&**top), 12, top.dish, top.lift),
            Solid::Capsule(_) | Solid::Prism(_) | Solid::Tree(_) => {
                unreachable!("legends are printed on a loft")
            }
        };
        let edge = (0..pieces * EDGE_STEPS).map(|i| {
            let rim = surface.rib(f64::from(i) / f64::from(EDGE_STEPS)).rim();
            Point::new(rim.x, rim.y)
        });
        let print = resolved.top_rect;
        // On a relegendable cap there is a clear lid between the top and the camera.
        let spots = if cap.shape() == CapShape::Releg {
            Vec::new()
        } else {
            let middle = DVec2::new(dish.frame.centre.x, print.center().y);
            spots(&surface, print, middle, lift)
        };
        Self {
            print,
            edge: polygon(edge),
            mark: cap.homing_mark(),
            spots,
        }
    }

    /// The best spot with neither ink nor anything else near it, `None` if there is none.
    fn free_spot(&self, legend: Option<&LegendUv>, atlas: &LegendAtlas) -> Option<Spot> {
        let spots = self.spots.iter().copied();
        let mut free = spots.filter(|spot| {
            let at = spot.at.xy();
            self.is_plain(at) && !legend.is_some_and(|legend| self.has_ink(at, legend, atlas))
        });
        free.next()
    }

    /// Whether the top goes on all round a point without an edge or a homing mark.
    fn is_plain(&self, at: DVec2) -> bool {
        let at = Point::new(at.x, at.y);
        let marked = self
            .mark
            .is_some_and(|mark| mark.inflate(CLEAR, CLEAR).contains(at));
        let far = |side: PathSeg| side.nearest(at, 1e-3).distance_sq >= CLEAR * CLEAR;
        !marked && self.edge.contains(at) && self.edge.segments().all(far)
    }

    /// Whether the atlas has any ink of the cap's legend round a point.
    fn has_ink(&self, at: DVec2, legend: &LegendUv, atlas: &LegendAtlas) -> bool {
        const CHANNELS: usize = InkChannel::ALL.len();
        let [width, height] = atlas.size_px().map(f64::from);
        let whole = |pixels: f64| pixels.round() as usize;
        // The legend's rectangle in the image, from the top left.
        let [u0, v0, u1, v1] = legend.atlas;
        let (left, top) = (whole(u0 * width), whole((1.0 - v1) * height));
        let (columns, rows) = (whole((u1 - u0) * width), whole((v1 - v0) * height));
        // The point in the same pixels, from the corner of that rectangle.
        let corner = DVec2::new(
            self.print.x0 + legend.cap[0] * self.print.width(),
            self.print.y0 + legend.cap[3] * self.print.height(),
        );
        let (x, y) = ((at.x - corner.x) * PX_PER_MM, (corner.y - at.y) * PX_PER_MM);
        let reach = CLEAR * PX_PER_MM;
        // Up to the end of the rectangle. Before its start a number becomes 0.
        let span = |middle: f64, reach: f64, end: usize| {
            let to = ((middle + reach).ceil() as usize).min(end);
            ((middle - reach) as usize).min(to)..to
        };
        span(y, reach, rows).any(|row| {
            let across = row as f64 + 0.5 - y;
            let half = (reach * reach - across * across).max(0.0).sqrt();
            let columns = span(x, half, columns);
            let start = (top + row) * atlas.size_px()[0] as usize + left;
            let pixels = (start + columns.start) * CHANNELS..(start + columns.end) * CHANNELS;
            atlas.pixels()[pixels].iter().any(|coverage| *coverage > 0)
        })
    }
}

/// The points of a grid on a printed top that go through its `middle`, the best first.
fn spots(surface: &CapSurface, print: Rect, middle: DVec2, lift: f64) -> Vec<Spot> {
    let in_steps = |slope: f64| (slope / SLOPE_STEP).round() as u32;
    let steps = |from: f64, to: f64| (from / STEP).ceil() as i32..=(to / STEP).floor() as i32;
    let columns = steps(print.x0 - middle.x, print.x1 - middle.x);
    let rows = || steps(print.y0 - middle.y, print.y1 - middle.y);
    let points = columns.flat_map(|x| rows().map(move |y| DVec2::new(x.into(), y.into()) * STEP));
    let mut ranked: Vec<_> = points
        .map(|off| {
            let found = surface.dish(middle + off);
            let slope = found.normal.z.acos().to_degrees();
            let rank = (in_steps(slope), off.length());
            (rank, found.at + DVec3::Z * lift)
        })
        .collect();
    ranked.sort_by(|((a, near), _), ((b, far), _)| a.cmp(b).then(near.total_cmp(far)));
    let limit = in_steps(STEEPEST);
    // Cherry's R4 leans by 11 degrees as a whole. It has nothing better, and is not off by more than
    // level tops.
    let leans = ranked.first().is_some_and(|((least, _), _)| *least > limit);
    let limit = if leans { u32::MAX } else { limit };
    let spots = ranked.into_iter().map(|((slope, _), at)| Spot {
        at,
        too_steep: slope.saturating_sub(limit),
    });
    spots.collect()
}

fn polygon(points: impl IntoIterator<Item = Point>) -> BezPath {
    let sides = points.into_iter().enumerate().map(|(i, point)| match i {
        0 => PathEl::MoveTo(point),
        _ => PathEl::LineTo(point),
    });
    sides.chain([PathEl::ClosePath]).collect()
}
