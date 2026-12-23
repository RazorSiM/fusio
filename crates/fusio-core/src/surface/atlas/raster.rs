//! From shapes to pixels: how much of each one an ink covers.
//!
//! Every pixel is sampled at [`SAMPLES`] x [`SAMPLES`] points. Shapes of one ink add up at each
//! point, and only then are the points averaged. Averaging each shape first would go wrong where
//! shapes share an edge: two halves of a pixel would make three quarters of it.

use kurbo::{Affine, BezPath, PathEl, Point, Vec2};
use rayon::prelude::*;
use resvg::tiny_skia::{FillRule, Mask, Path, PathBuilder, Transform};

use super::{Drawing, GUARD, PX_PER_MM, pixels};
use crate::surface::InkChannel;
use crate::surface::legends::shape::{Shape, bounds};

/// The points across a pixel, and down it, that it is sampled at.
const SAMPLES: usize = 8;

/// Rows of pixels that are sampled at a time, so that large artwork does not need all of its
/// samples in memory.
const BAND: usize = 64;

/// Red, green and blue.
const CHANNELS: usize = 3;

/// The image of a size in pixels with the drawings in their rectangles.
pub fn paint(drawings: &[Drawing], [width, height]: [u32; 2]) -> Vec<u8> {
    let tiles: Vec<Tile> = drawings.par_iter().map(Tile::draw).collect();
    let stride = width as usize * CHANNELS;
    let mut image = vec![0; stride * height as usize];
    for (tile, drawing) in tiles.iter().zip(drawings) {
        let corner = drawing.rect.origin() + Vec2::splat(f64::from(GUARD));
        let left = corner.x as usize * CHANNELS;
        let rows = image.chunks_exact_mut(stride).skip(corner.y as usize);
        for (row, line) in rows.zip(tile.pixels.chunks_exact(tile.stride)) {
            row[left..left + line.len()].copy_from_slice(line);
        }
    }
    image
}

/// The pixels of a drawing's ink, without the guard round them.
struct Tile {
    /// Bytes to a row.
    stride: usize,
    pixels: Vec<u8>,
}

impl Tile {
    fn draw(drawing: &Drawing) -> Self {
        let area = pixels(drawing.ink);
        let stride = area.width() as usize * CHANNELS;
        let mut tile = Self {
            stride,
            pixels: vec![0; stride * area.height() as usize],
        };
        for &ink in InkChannel::ALL {
            // Most inks are in a corner of the whole, so each is sampled in a box of its own.
            let shapes = drawing.art.ink(ink);
            let own = bounds(shapes).unwrap_or_default().intersect(drawing.ink);
            if own.is_zero_area() {
                continue;
            }
            let first = pixels(own).origin();
            let to_samples = Affine::scale(SAMPLES as f64)
                * Affine::translate(-first.to_vec2())
                * Affine::scale(PX_PER_MM);
            let areas: Vec<Area> = shapes
                .iter()
                .filter_map(|shape| Area::of(shape, to_samples))
                .collect();
            // The box ends where the ink or the printed top does, which can be inside a pixel. A
            // sample is in the middle of its square, so rounding tells whether the last one is
            // still in the box.
            let end = (to_samples * Point::new(own.x1, own.y1)).round();
            let (width, height) = (end.x as usize, end.y as usize);
            for top in (0..height).step_by(BAND * SAMPLES) {
                let rows = (height - top).min(BAND * SAMPLES);
                if let Some(samples) = sample(&areas, width, top, rows) {
                    let corner = first - area.origin() + Vec2::new(0.0, (top / SAMPLES) as f64);
                    tile.fill(corner, ink as usize, &samples);
                }
            }
        }
        tile
    }

    /// Set a channel to the averages of the samples, the first of which are those of the pixel at
    /// `corner`. Samples that there are none of, in the last pixels, are bare.
    fn fill(&mut self, corner: Vec2, channel: usize, samples: &Mask) {
        const POINTS: usize = SAMPLES * SAMPLES;
        let across = samples.width() as usize;
        let left = corner.x as usize * CHANNELS + channel;
        let rows = self.pixels.chunks_exact_mut(self.stride);
        let rows = rows.skip(corner.y as usize);
        let mut sums = vec![0; across.div_ceil(SAMPLES)];
        for (row, lines) in rows.zip(samples.data().chunks(across * SAMPLES)) {
            sums.fill(0);
            for line in lines.chunks_exact(across) {
                for (sum, points) in sums.iter_mut().zip(line.chunks(SAMPLES)) {
                    *sum += points.iter().map(|&p| usize::from(p)).sum::<usize>();
                }
            }
            for (value, sum) in row[left..].iter_mut().step_by(CHANNELS).zip(&sums) {
                *value = ((sum + POINTS / 2) / POINTS) as u8;
            }
        }
    }
}

/// A shape in samples.
struct Area {
    path: Path,
    rule: FillRule,
    opacity: f64,
}

impl Area {
    /// `None` if there is nothing to it.
    fn of(shape: &Shape, to_samples: Affine) -> Option<Self> {
        Some(Self {
            path: outline(&shape.path, to_samples)?,
            rule: shape.rule,
            opacity: shape.opacity,
        })
    }

    /// Set the samples that are inside, in rows from `top` on.
    fn fill(&self, samples: &mut Mask, top: usize) {
        let up = Transform::from_translate(0.0, -(top as f32));
        samples.fill_path(&self.path, self.rule, false, up);
    }
}

/// How much ink there is at each sample in some rows, from none at 0 to all at 255. `None` if there
/// are no samples.
fn sample(areas: &[Area], width: usize, top: usize, rows: usize) -> Option<Mask> {
    let bare = || Mask::new(width as u32, rows as u32);
    let (solid, thin): (Vec<_>, Vec<_>) = areas.iter().partition(|area| area.opacity >= 1.0);
    let mut samples = bare()?;
    for area in solid {
        area.fill(&mut samples, top);
    }
    for area in thin {
        let mut inside = bare()?;
        area.fill(&mut inside, top);
        let both = samples.data_mut().iter_mut().zip(inside.data());
        for (ink, _) in both.filter(|(_, inside)| **inside > 0) {
            // It covers its share of what the others leave bare.
            *ink += (f64::from(255 - *ink) * area.opacity).round() as u8;
        }
    }
    Some(samples)
}

/// A path as the rasteriser wants it, `None` if it goes nowhere.
fn outline(path: &BezPath, to_samples: Affine) -> Option<Path> {
    let xy = |p: Point| (p.x as f32, p.y as f32);
    let mut pen = PathBuilder::new();
    for element in path {
        match to_samples * element {
            PathEl::MoveTo(to) => pen.move_to(to.x as f32, to.y as f32),
            PathEl::LineTo(to) => pen.line_to(to.x as f32, to.y as f32),
            PathEl::QuadTo(by, to) => {
                let (by, to) = (xy(by), xy(to));
                pen.quad_to(by.0, by.1, to.0, to.1);
            }
            PathEl::CurveTo(by, and, to) => {
                let (by, and, to) = (xy(by), xy(and), xy(to));
                pen.cubic_to(by.0, by.1, and.0, and.1, to.0, to.1);
            }
            PathEl::ClosePath => pen.close(),
        }
    }
    pen.finish()
}
