//! The legend atlas: every different legend of a build, drawn once into one image that says how
//! much of each ink covers a point.
//!
//! [`LegendAtlas::build`] takes what every cap prints and draws the caps that print the same once.
//! [`LegendAtlas::uvs`] then says where each cap finds its legend, [`LegendAtlas::describe`] is the
//! atlas's entry in the manifest, and [`LegendAtlas::png`] is its file.
//!
//! The image is RGB, 8 bits a channel: red is the legend's ink, green the first sublegend's, blue
//! the second's ([`InkChannel`]). A value is the covered share of the pixel's area, 255 for all of
//! it, as a plain number: it is not a colour, and has no gamma.
//!
//! # Keeping legends apart
//!
//! A legend's rectangle holds its ink with [`GUARD`] empty pixels all round, and the next one is
//! [`GUTTER`] pixels away, also across the image's edges if it repeats. A renderer needs both:
//!
//! - It reads a little past the rectangle, to soften and wobble the ink's edge
//!   ([`InkEdge`](crate::material::InkEdge): 50 µm, 2 pixels).
//! - Bilinear filtering reads the pixels round a point, and those of a mipmap are larger: up to
//!   one and a half of them away, 6 pixels in the mipmap at a quarter of the resolution.
//!
//! Together that is the 8 pixels between a rectangle and its neighbour's ink. The guard alone is
//! enough for an ink's own blur to end inside its rectangle. The image's sides are multiples of 4,
//! so that a pixel of that mipmap is exactly 16 of the image's. Smaller mipmaps show less than 10
//! pixels to the millimetre and may mix neighbours.
//!
//! Nothing is drawn beyond the printed top, whatever a legend's shapes do: a cap's rounded edge has
//! UVs a little outside of 0 to 1, and finds no ink there.
//!
//! # Undersides
//!
//! [`LegendAtlas::build_hollow`] also draws which plastics show inside hollow caps, each in the
//! channel of its ink, and [`LegendAtlas::undersides`] says where each cap finds that.

mod files;
mod lining;
mod pack;
mod raster;

use std::collections::HashMap;

use kurbo::{Rect, Size};
use rayon::prelude::*;

use super::InkChannel;
use super::legends::context::LegendContext;
use super::legends::error::LegendError;
use super::legends::model::Form;
use super::legends::shape::LegendArt;
use crate::Diagnostic;
use crate::schema::{self, LegendUv};

pub use lining::{Moulding, Plastic};

/// How many pixels cover a millimetre of cap: about twice what a picture of a whole kit has. A
/// pixel is 25 µm, a third of the soft edge that inks have, so more of them would hardly show.
pub const PX_PER_MM: f64 = 40.0;

/// The widest and tallest an atlas gets, in pixels: what every graphics card can hold.
pub const MAX_SIDE: u32 = 8192;

/// The empty pixels round the ink in a legend's rectangle.
pub const GUARD: u32 = 6;

/// The least there is between two rectangles, in pixels.
pub const GUTTER: u32 = 2;

/// What one cap prints.
#[derive(Debug, Clone, Copy)]
pub struct CapLegend<'a> {
    /// What people know it by when it cannot be drawn, such as `Esc on cherry R1 1u`.
    pub name: &'a str,
    pub form: &'a Form,
    /// The size of the cap's printed top, in millimetres.
    pub top: Size,
}

/// Why there is no atlas.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AtlasError {
    /// A legend that cannot be drawn. `cap` is its place in what was to be built.
    #[error("{name}: {error}")]
    Legend {
        cap: usize,
        name: String,
        error: LegendError,
    },
    #[error(
        "the {legends} different legends do not fit in one image of {MAX_SIDE} x {MAX_SIDE} px \
         ({:.0} mm square): export fewer kits or layouts at once, or make large novelties smaller",
        f64::from(MAX_SIDE) / PX_PER_MM
    )]
    TooLarge { legends: usize },
}

impl AtlasError {
    /// Its stable diagnostic code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Legend { error, .. } => error.code(),
            Self::TooLarge { .. } => "atlas-too-large",
        }
    }

    /// The problem as a diagnostic at a place in the user's input.
    #[must_use]
    pub fn diagnostic(&self, file: impl Into<String>, path: impl Into<String>) -> Diagnostic {
        Diagnostic::new(file, path, self.code(), self.to_string())
    }
}

/// Every legend of a build in one image.
#[derive(Debug, Clone)]
pub struct LegendAtlas {
    /// The image's width and height, in pixels.
    size: [u32; 2],
    /// Red, green and blue of each pixel, row by row from the top left.
    pixels: Vec<u8>,
    drawings: Vec<Drawing>,
    /// The caps it was built for, in their order.
    caps: Vec<Cap>,
}

/// A legend in the image.
#[derive(Debug, Clone)]
struct Drawing {
    art: LegendArt,
    /// The box round what the printed top shows of it, in millimetres from the top's back left
    /// corner.
    ink: Rect,
    /// Its rectangle in the image: the pixels of that box, and the guard.
    rect: Rect,
}

#[derive(Debug, Clone)]
struct Cap {
    top: Size,
    /// Its legend, `None` for a blank cap.
    drawing: Option<usize>,
    /// What shows inside it, `None` if that is one plastic, or if it is not hollow.
    lining: Option<usize>,
}

impl LegendAtlas {
    /// Draw what every cap prints. Caps whose legends come out the same share one drawing.
    ///
    /// The image is as wide as the first power of two at which it is not taller than wide, and only
    /// as tall as it needs to be. The same caps always give the same bytes.
    pub fn build(caps: &[CapLegend], context: &LegendContext) -> Result<Self, AtlasError> {
        let caps: Vec<_> = caps.iter().map(|cap| (*cap, None)).collect();
        Self::build_hollow(&caps, context)
    }

    /// The same for caps some of which are hollow: these come with how they were moulded.
    pub fn build_hollow(
        caps: &[(CapLegend, Option<Moulding>)],
        context: &LegendContext,
    ) -> Result<Self, AtlasError> {
        let arts: Vec<_> = caps
            .par_iter()
            .map(|(cap, _)| cap.form.draw(cap.top, context))
            .collect();
        let mut drawings = Drawings::default();
        let mut placed = Vec::with_capacity(caps.len());
        for (index, ((cap, moulding), art)) in caps.iter().zip(arts).enumerate() {
            let art = art.map_err(|error| AtlasError::Legend {
                cap: index,
                name: cap.name.to_owned(),
                error,
            })?;
            let inks = moulding.map(|moulding| lining::inks(&moulding, &art, cap.top));
            placed.push(Cap {
                top: cap.top,
                drawing: drawings.add(art, cap.top),
                lining: inks.zip(*moulding).and_then(|(inks, moulding)| {
                    drawings.add(lining::draw(&inks, moulding.sideways), lining::size())
                }),
            });
        }

        let mut drawings = drawings.list;
        let sizes: Vec<_> = drawings.iter().map(|d| d.rect.size()).collect();
        let (size, corners) = pack::pack(&sizes).ok_or(AtlasError::TooLarge {
            legends: drawings.len(),
        })?;
        for (drawing, corner) in drawings.iter_mut().zip(corners) {
            drawing.rect = drawing.rect.with_origin(corner);
        }
        Ok(Self {
            size,
            pixels: raster::paint(&drawings, size),
            drawings,
            caps: placed,
        })
    }

    /// The image's width and height, in pixels.
    #[must_use]
    pub const fn size_px(&self) -> [u32; 2] {
        self.size
    }

    /// How many different drawings it has, those of undersides included.
    #[must_use]
    pub fn drawings(&self) -> usize {
        self.drawings.len()
    }

    /// The image: red, green and blue of each pixel, row by row from the top left.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Where the legend of each cap is, in the order the caps were given. `None` for a blank cap.
    pub fn uvs(&self) -> impl ExactSizeIterator<Item = Option<LegendUv>> {
        let caps = self.caps.iter();
        caps.map(|cap| Some(self.place(cap.drawing?, cap.top)))
    }

    /// Where the plastics inside each cap are, in the order the caps were given. `None` for one that
    /// is not hollow, or that has one plastic. On the cap it is in the UVs that
    /// [`ROOF_U`](crate::mesh::quad::ROOF_U) describes.
    pub fn undersides(&self) -> impl ExactSizeIterator<Item = Option<LegendUv>> {
        self.caps.iter().map(|cap| {
            let LegendUv { cap, atlas } = self.place(cap.lining?, lining::size());
            Some(LegendUv {
                cap: lining::uvs(cap),
                atlas,
            })
        })
    }

    /// The rectangle of a drawing, as shares of what it is drawn on and of the image.
    fn place(&self, drawing: usize, top: Size) -> LegendUv {
        let [width, height] = self.size.map(f64::from);
        let drawing = &self.drawings[drawing];
        LegendUv {
            cap: flipped(rectangle(drawing.ink), top * PX_PER_MM),
            atlas: flipped(drawing.rect, Size::new(width, height)),
        }
    }

    /// The atlas as the manifest has it, with the path of its image.
    #[must_use]
    pub fn describe(&self, image: impl Into<String>) -> schema::Atlas {
        schema::Atlas {
            image: image.into(),
            size_px: self.size,
            px_per_mm: PX_PER_MM,
        }
    }
}

/// The whole pixels that a box is in, both from the printed top's back left corner. The box is in
/// millimetres.
fn pixels(area: Rect) -> Rect {
    area.scale_from_origin(PX_PER_MM).expand()
}

/// The rectangle for ink in a box: its pixels and the guard, which can lie beyond the top.
fn rectangle(ink: Rect) -> Rect {
    let guard = f64::from(GUARD);
    pixels(ink).inflate(guard, guard)
}

/// A rectangle with y down as shares of a frame with v up: `[u0, v0, u1, v1]`.
fn flipped(rect: Rect, frame: Size) -> [f64; 4] {
    [
        rect.x0 / frame.width,
        1.0 - rect.y1 / frame.height,
        rect.x1 / frame.width,
        1.0 - rect.y0 / frame.height,
    ]
}

/// The different legends of a build, in the order they come up.
#[derive(Default)]
struct Drawings {
    list: Vec<Drawing>,
    /// Those with ink in the same box, by its bits: only they can be equal.
    by_box: HashMap<[u64; 4], Vec<usize>>,
}

impl Drawings {
    /// The place in the list of what a printed top shows of a legend, `None` if that is nothing.
    fn add(&mut self, art: LegendArt, top: Size) -> Option<usize> {
        let inks = InkChannel::ALL.iter().filter_map(|&ink| art.bounds(ink));
        let shown = inks
            .map(|ink| ink.intersect(top.to_rect()))
            .filter(|ink| !ink.is_zero_area());
        let ink = shown.reduce(|a, b| a.union(b))?;
        let edges = [ink.x0, ink.y0, ink.x1, ink.y1].map(f64::to_bits);
        let alike = self.by_box.entry(edges).or_default();
        if let Some(&same) = alike.iter().find(|&&i| self.list[i].art == art) {
            return Some(same);
        }
        let index = self.list.len();
        alike.push(index);
        self.list.push(Drawing {
            art,
            ink,
            rect: rectangle(ink),
        });
        Some(index)
    }
}
