//! SVG elements of one symbol, drawn in a cap's own coordinates.

use std::fmt::Write as _;

use glam::DVec2;
use kurbo::{BezPath, PathEl};

use super::light::encoded;
use crate::colour::HexColour;
use crate::surface::legends::svg::escaped;

/// Stands for the name of the symbol in the names of its gradients, until a page gives it one. It
/// is not used for anything else in elements.
pub const OWN: char = '@';

/// The title of an element among those of a symbol: it may have an [`OWN`] in it, as any text.
pub fn title_element(text: &str) -> String {
    let text = escaped(text).replace(OWN, "&#64;");
    format!("<title>{text}</title>")
}

/// A length as it is written: to a micrometre, which is finer than any picture shows and keeps the
/// file short.
pub fn rounded(mm: f64) -> f64 {
    // Adding 0 takes the sign off a zero.
    (mm * 1e3).round() / 1e3 + 0.0
}

/// A place on a cap as one in the picture, where y runs down.
pub fn on_page(at: DVec2) -> (f64, f64) {
    (rounded(at.x), rounded(-at.y))
}

/// Colours along a line, and beyond its ends the colour that it has there.
#[derive(Debug, Clone, PartialEq)]
pub struct Ramp {
    line: [DVec2; 2],
    /// The colours at some places on the line, from 0 to 1. Between them, they change evenly.
    stops: Vec<(f64, HexColour)>,
}

impl Ramp {
    /// Through linear colours at places along the line from `from`, in its unit `direction`, in
    /// their order. It has as few stops as a viewer can tell from all of them.
    pub fn through(from: DVec2, direction: DVec2, colours: &[(f64, [f64; 3])]) -> Self {
        /// How far a colour may be off, in steps of a channel's 255.
        const OFF: f64 = 0.7;
        let colours: Vec<_> = colours
            .iter()
            .map(|(at, colour)| (*at, encoded(*colour).map(|channel| channel * 255.0)))
            .collect();
        let mut kept = Vec::new();
        keep_corners(&colours, OFF, &mut kept);
        let stops = kept.into_iter().map(|(at, [r, g, b])| {
            let colour = HexColour::from_srgb([r, g, b].map(|channel| channel / 255.0));
            (at, colour)
        });
        let mut stops: Vec<_> = stops.collect();
        // Beyond its ends it stays as it is, so what does not change there says nothing.
        let ending = stops.iter().rev().zip(stops.iter().rev().skip(1));
        let idle = ending.take_while(|(a, b)| a.1 == b.1).count();
        stops.truncate(stops.len() - idle);
        let starting = stops.windows(2).take_while(|pair| pair[0].1 == pair[1].1);
        let idle = starting.count();
        stops.drain(..idle);

        let [start, end] = [stops[0].0, stops[stops.len() - 1].0];
        for (at, _) in &mut stops {
            *at = if end > start {
                (*at - start) / (end - start)
            } else {
                0.0
            };
        }
        Self {
            line: [start, end].map(|at| from + direction * at),
            stops,
        }
    }

    /// The colour at a place, each channel from 0 to 255 and not rounded.
    pub fn at(&self, place: DVec2) -> [f64; 3] {
        let [from, to] = self.line;
        let along = to - from;
        let at = (place - from).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
        let channels = |colour: HexColour| colour.to_bytes().map(f64::from);
        let after = self.stops.iter().position(|(stop, _)| *stop > at);
        match after {
            Some(0) => channels(self.stops[0].1),
            None => channels(self.stops[self.stops.len() - 1].1),
            Some(after) => {
                let ((start, a), (end, b)) = (self.stops[after - 1], self.stops[after]);
                let share = (at - start) / (end - start);
                let (a, b) = (channels(a), channels(b));
                [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share)
            }
        }
    }
}

/// Keep the points of a line of colours that are needed to be nowhere further than `off` from it.
fn keep_corners(line: &[(f64, [f64; 3])], off: f64, kept: &mut Vec<(f64, [f64; 3])>) {
    let (Some(&first), Some(&last)) = (line.first(), line.last()) else {
        return;
    };
    let distance = |(at, colour): &(f64, [f64; 3])| {
        let share = (at - first.0) / (last.0 - first.0).max(f64::MIN_POSITIVE);
        let channels = (0..3).map(|i| {
            let even = first.1[i] + (last.1[i] - first.1[i]) * share;
            (colour[i] - even).abs()
        });
        channels.fold(0.0, f64::max)
    };
    let furthest = line
        .iter()
        .enumerate()
        .map(|(i, point)| (i, distance(point)))
        .fold(
            (0, off),
            |most, point| if point.1 > most.1 { point } else { most },
        );
    if furthest.0 > 0 {
        keep_corners(&line[..=furthest.0], off, kept);
        kept.pop();
        keep_corners(&line[furthest.0..], off, kept);
    } else {
        kept.push(first);
        if line.len() > 1 {
            kept.push(last);
        }
    }
}

/// The elements of a symbol. Its gradients are among them, see [`OWN`].
#[derive(Debug, Default)]
pub struct Elements {
    svg: String,
    gradients: usize,
}

impl Elements {
    pub fn into_svg(self) -> String {
        self.svg
    }

    /// Fill a path that is on the page already. `paint` holds the attributes that say how.
    pub fn path(&mut self, path: &BezPath, paint: &str) {
        self.svg.push_str(r#"<path d=""#);
        write_path(&mut self.svg, path);
        // Writing to a string never fails.
        let _ = write!(self.svg, r#"" {paint}/>"#);
    }

    /// Fill a closed outline.
    pub fn area(&mut self, outline: &[DVec2], paint: &str) {
        self.path(&polygon(outline), paint);
    }

    /// Fill a path with a linear colour.
    pub fn flat(&mut self, path: &BezPath, colour: [f64; 3]) {
        let hex = HexColour::from_srgb(encoded(colour));
        self.path(path, &format!(r#"fill="{hex}""#));
    }

    /// Fill a path with colours along a line.
    pub fn graded(&mut self, path: &BezPath, ramp: &Ramp) {
        if let [(_, colour)] = &ramp.stops[..] {
            return self.path(path, &format!(r#"fill="{colour}""#));
        }
        let [from, to] = ramp.line.map(on_page);
        let mut stops = String::new();
        for (at, colour) in &ramp.stops {
            // Writing to a string never fails.
            let _ = write!(
                stops,
                r#"<stop offset="{}" stop-color="{colour}"/>"#,
                (at * 1e4).round() / 1e4
            );
        }
        let paint = self.gradient(
            &format!(
                r#"linearGradient x1="{}" y1="{}" x2="{}" y2="{}""#,
                from.0, from.1, to.0, to.1
            ),
            &stops,
        );
        self.path(path, &format!(r#"fill="{paint}""#));
    }

    /// Define a gradient in millimetres by its element, attributes and stops. Returns the paint
    /// that it is.
    pub fn gradient(&mut self, element: &str, stops: &str) -> String {
        let (kind, attributes) = element.split_once(' ').unwrap_or((element, ""));
        let n = self.gradients;
        self.gradients += 1;
        let end = if stops.is_empty() {
            "/>".to_owned()
        } else {
            format!(">{stops}</{kind}>")
        };
        // Writing to a string never fails.
        let _ = write!(
            self.svg,
            r#"<{kind} id="{OWN}{n}" gradientUnits="userSpaceOnUse" {attributes}{end}"#
        );
        format!("url(#{OWN}{n})")
    }
}

/// A closed outline as a path on the page.
pub fn polygon(outline: &[DVec2]) -> BezPath {
    let mut path = BezPath::new();
    for (i, point) in without_idle_points(outline).into_iter().enumerate() {
        if i == 0 {
            path.move_to(on_page(point));
        } else {
            path.line_to(on_page(point));
        }
    }
    path.close_path();
    path
}

/// Write path data in few letters: SVG needs no space before a minus, no zero before a point and no
/// command that is the same as the one before.
fn write_path(data: &mut String, path: &BezPath) {
    let mut last = ' ';
    for element in path {
        let (command, points) = match element {
            PathEl::MoveTo(p) => ('M', vec![p]),
            PathEl::LineTo(p) => ('L', vec![p]),
            PathEl::QuadTo(p, q) => ('Q', vec![p, q]),
            PathEl::CurveTo(p, q, r) => ('C', vec![p, q, r]),
            PathEl::ClosePath => ('Z', vec![]),
        };
        // More pairs after the first of an `M` are lines.
        let goes_on = command == last || (last, command) == ('M', 'L');
        if !goes_on {
            data.push(command);
        }
        for (i, value) in points.into_iter().flat_map(|p| [p.x, p.y]).enumerate() {
            let number = rounded(value).to_string();
            let (sign, size) = match number.strip_prefix('-') {
                Some(size) => ("-", size),
                None => ("", number.as_str()),
            };
            if sign.is_empty() && (i > 0 || goes_on) {
                data.push(' ');
            }
            data.push_str(sign);
            let short = size.strip_prefix('0').filter(|short| !short.is_empty());
            data.push_str(short.unwrap_or(size));
        }
        last = command;
    }
}

/// An outline less the points that lie between their neighbours, or on them.
fn without_idle_points(outline: &[DVec2]) -> Vec<DVec2> {
    /// Two micrometres.
    const NEAR: f64 = 2e-3;
    let mut kept: Vec<DVec2> = Vec::with_capacity(outline.len());
    for (i, &point) in outline.iter().enumerate() {
        let next = outline[(i + 1) % outline.len()];
        let before = kept.last().copied();
        let before = before.unwrap_or(outline[outline.len() - 1]);
        let (arriving, across) = (point - before, next - before);
        let off = arriving.perp_dot(across.normalize_or_zero()).abs();
        let between = arriving.dot(across) >= 0.0 && arriving.length() <= across.length();
        if arriving.length() > NEAR && !(off < NEAR && between) {
            kept.push(point);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ramp_is_true_to_its_colours_with_few_stops() {
        let colours: Vec<_> = (0..=40)
            .map(|step| {
                let t = f64::from(step) / 40.0;
                (t * 5.0, [0.2 + 0.3 * t * t, 0.4, 0.5 - 0.1 * t])
            })
            .collect();
        let (from, direction) = (DVec2::new(1.0, 2.0), DVec2::Y);
        let ramp = Ramp::through(from, direction, &colours);
        assert!(ramp.stops.len() < 12, "{} stops", ramp.stops.len());
        for (at, colour) in &colours {
            let expected = encoded(*colour).map(|channel| channel * 255.0);
            // What may be left out, and the rounding of the stops.
            let seen = ramp.at(from + direction * *at);
            let off = seen.iter().zip(expected).map(|(a, b)| (a - b).abs());
            let off = off.fold(0.0, f64::max);
            assert!(off <= 0.7 + 0.5 + 1e-9, "{at}: {off}");
        }
        let [before, after] = [-3.0, 9.0].map(|at| ramp.at(from + direction * at));
        assert_eq!(before, ramp.at(from));
        assert_eq!(after, ramp.at(from + direction * 5.0));
    }
}
