//! The plastics inside hollow caps, drawn like legends.
//!
//! A moulded legend is the outside of a piece of plastic that lines the cap. From below it covers
//! the walls, and the cap's own plastic shows through it in stripes on the roof. Moulded inks of
//! several colours share the inside between them, from the back to the front as they lie on the top.
//!
//! A drawing of that is small and serves caps of every size, as the UVs inside a cap are shares of
//! its roof and not millimetres, see [`ROOF_U`].

use kurbo::{Rect, Shape as _, Size};

use crate::colour::HexColour;
use crate::material::Finish;
use crate::mesh::quad::{ROOF_U, WALLS_U};
use crate::surface::InkChannel;
use crate::surface::legends::shape::{LegendArt, Shape};

/// How a hollow cap was moulded, which decides how its inside looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moulding {
    /// The plastic of each ink, in the order of [`InkChannel::ALL`]. `None` for one that is printed
    /// on the cap and not moulded. Inks of the same plastic are one piece.
    pub plastics: [Option<Plastic>; InkChannel::ALL.len()],
    /// Whether the stripes of the roof run from side to side, as in wide caps, and not from front
    /// to back.
    pub sideways: bool,
}

/// A plastic: its colour and what is in it.
pub type Plastic = (HexColour, Finish);

/// The bands across the roof. Every other one is the cap's plastic, and the outermost are not.
const BANDS: u32 = 11;

/// How far a drawing goes on beyond a roof and the highest wall, in their UVs, as edges are blurred.
const MARGIN: f64 = 0.05;

/// The part of the UVs inside a cap that a drawing covers: the roof with the walls beside it. What
/// is round the ink stays empty.
const FRAME: Rect = Rect::new(
    ROOF_U - 2.0 * MARGIN,
    -2.0 * MARGIN,
    WALLS_U + 1.3,
    1.0 + 2.0 * MARGIN,
);

/// How large the roof is drawn, in millimetres. Its edges are straight, so little will do.
const ROOF_MM: f64 = 4.0;

/// The size of a drawing in millimetres.
pub fn size() -> Size {
    FRAME.size() * ROOF_MM
}

/// Shares of a drawing, `[u0, v0, u1, v1]` with v up, as UVs inside a cap.
pub fn uvs([left, low, right, high]: [f64; 4]) -> [f64; 4] {
    let u = |share: f64| FRAME.x0 + share * FRAME.width();
    let v = |share: f64| FRAME.y0 + share * FRAME.height();
    [u(left), v(low), u(right), v(high)]
}

/// The inks whose plastics line a cap with this legend, from the back to the front: one of each
/// plastic. None if nothing of the legend is moulded.
pub fn inks(moulding: &Moulding, art: &LegendArt, top: Size) -> Vec<InkChannel> {
    let mut pieces: Vec<(InkChannel, Plastic, Rect)> = Vec::new();
    for (&ink, plastic) in InkChannel::ALL.iter().zip(moulding.plastics) {
        let shown = art.bounds(ink).map(|ink| ink.intersect(top.to_rect()));
        let shown = shown.filter(|ink| !ink.is_zero_area());
        let (Some(plastic), Some(shown)) = (plastic, shown) else {
            continue;
        };
        match pieces.iter_mut().find(|(_, other, _)| *other == plastic) {
            Some((_, _, area)) => *area = area.union(shown),
            None => pieces.push((ink, plastic, shown)),
        }
    }
    pieces.sort_by(|(_, _, a), (_, _, b)| a.center().y.total_cmp(&b.center().y));
    pieces.into_iter().map(|(ink, _, _)| ink).collect()
}

/// The drawing of the inside with these plastics.
pub fn draw(inks: &[InkChannel], sideways: bool) -> LegendArt {
    let mut art = LegendArt::default();
    let count = inks.len() as f64;
    for (i, &ink) in inks.iter().enumerate() {
        // From the back, so from the top of the drawing. The outermost go on into the margin.
        let from = if i == 0 { -MARGIN } else { i as f64 / count };
        let to = if i + 1 == inks.len() {
            1.0 + MARGIN
        } else {
            (i + 1) as f64 / count
        };
        let share = Rect::new(ROOF_U - MARGIN, from, WALLS_U + 1.25, to);
        let mut fill = |area: Rect| {
            let area = area.intersect(share);
            if !area.is_zero_area() {
                let place = (area - FRAME.origin().to_vec2()).scale_from_origin(ROOF_MM);
                art.print(ink, Shape::from(place.to_path(1e-3)));
            }
        };
        fill(Rect::new(WALLS_U, -MARGIN, share.x1, 1.0 + MARGIN));
        for band in (0..BANDS).step_by(2) {
            let edge = |line: u32| match line {
                0 => -MARGIN,
                BANDS => 1.0 + MARGIN,
                line => f64::from(line) / f64::from(BANDS),
            };
            let (from, to) = (edge(band), edge(band + 1));
            fill(if sideways {
                Rect::new(ROOF_U - MARGIN, from, ROOF_U + 1.0 + MARGIN, to)
            } else {
                Rect::new(ROOF_U + from, -MARGIN, ROOF_U + to, 1.0 + MARGIN)
            });
        }
    }
    art
}
