//! Everything that the caps in some pictures look like, each drawn once.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::Hash;
use std::sync::Arc;

use kurbo::Rect;
use rayon::prelude::*;

use super::cap::{CapDrawing, FOOT_CORNER, Look, shadow};
use super::elements::rounded;
use super::scene::{Piece, Scene};
use crate::ValidationError;
use crate::kit::keyset::KEYSET_FILE;
use crate::layout::body::Corner;
use crate::profile::spec::CapSpec;
use crate::surface::InkChannel;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::error::LegendError;

/// The symbols that caps are put together from.
pub struct Stock {
    /// By their names in the file.
    pub caps: Vec<(String, CapDrawing)>,
    pub shadows: Vec<(String, String)>,
    /// The elements that print a legend, in millimetres from the middle of the cap's foot.
    pub legends: Vec<String>,
    /// For every picture, what each of its caps is made of.
    pub scenes: Vec<Vec<Parts>>,
}

/// The places in the stock of what a cap is made of.
#[derive(Debug, Clone, Copy)]
pub struct Parts {
    pub cap: usize,
    pub shadow: usize,
    /// `None` for a blank cap.
    pub legend: Option<usize>,
}

impl Stock {
    /// Draw all that is needed for some pictures.
    pub fn of(scenes: &[Scene], context: &LegendContext) -> Result<Self, ValidationError> {
        let mut caps = Distinct::default();
        let mut shadows = Distinct::default();
        let mut legends = Distinct::default();
        let parts = scenes.iter().map(|scene| {
            let parts = scene.caps().map(|piece| {
                let look = Look::of(piece);
                Parts {
                    cap: caps.place(look.name(), look),
                    shadow: shadows.place(shadow_name(&piece.cap), piece.cap),
                    legend: (!piece.form.items.is_empty())
                        .then(|| legends.place(print_of(piece), piece)),
                }
            });
            parts.collect()
        });
        let parts = parts.collect();

        let caps = caps.list.into_par_iter();
        let shadows = shadows.list.into_par_iter();
        let legends: Vec<_> = legends
            .list
            .par_iter()
            .map(|(_, piece)| {
                legend(piece, context).map_err(|error| match piece.key {
                    Some((kit, key)) => error.diagnostic(&kit.file, key.path()),
                    None => error.diagnostic(KEYSET_FILE, ""),
                })
            })
            .collect();
        let (mut drawn, mut problems) = (Vec::new(), ValidationError::new());
        for legend in legends {
            match legend {
                Ok(svg) => drawn.push(svg),
                Err(problem) => problems.push(problem),
            }
        }
        problems.into_result(Self {
            caps: caps.map(|(name, look)| (name, look.draw())).collect(),
            shadows: shadows
                .map(|(name, cap)| {
                    let radius = FOOT_CORNER;
                    let foot = cap.footprint().into_iter();
                    let foot: Vec<Corner> = foot.map(|at| Corner { at, radius }).collect();
                    (name, shadow(&foot))
                })
                .collect(),
            legends: drawn,
            scenes: parts,
        })
    }
}

/// Different things in the order they come up, each with what tells it from the others.
struct Distinct<K, T> {
    list: Vec<(K, T)>,
    places: HashMap<K, usize>,
}

impl<K, T> Default for Distinct<K, T> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            places: HashMap::new(),
        }
    }
}

impl<K: Clone + Eq + Hash, T> Distinct<K, T> {
    /// The place in the list of a thing that may be there already.
    fn place(&mut self, key: K, thing: T) -> usize {
        *self.places.entry(key.clone()).or_insert_with(|| {
            self.list.push((key, thing));
            self.list.len() - 1
        })
    }
}

/// Caps of one size cast the same shadow, whatever their row. Only an L has a shape of its own.
fn shadow_name(cap: &CapSpec) -> String {
    let size = cap.size();
    if cap.cells().len() > 1 {
        format!("shadow-{size}-{}", cap.shape())
    } else {
        format!("shadow-{size}")
    }
}

/// What tells one print from another: the form, which equal ones share, the printed top, and the
/// inks' colours.
type Print = (usize, [u64; 4], [[u8; 3]; 3]);

fn print_of(piece: &Piece) -> Print {
    let Rect { x0, y0, x1, y1 } = piece.cap.top_rect();
    let inks = piece.inks;
    let colours = [&inks.legend, &inks.sub, &inks.sub2].map(|ink| ink.colour.hex.to_bytes());
    let form = Arc::as_ptr(piece.form).addr();
    (form, [x0, y0, x1, y1].map(f64::to_bits), colours)
}

/// A cap's legend where it is printed.
fn legend(piece: &Piece, context: &LegendContext) -> Result<String, LegendError> {
    let top = piece.cap.top_rect();
    let art = piece.form.draw(top.size(), context)?;
    let inks = piece.inks;
    // The artwork counts from the back left corner of the printed top, with y to the front.
    let (x, y) = (rounded(top.x0), rounded(-top.y1));
    let mut svg = String::new();
    // Writing to a string never fails.
    let _ = write!(svg, r#"<g transform="translate({x} {y})">"#);
    for &ink in InkChannel::ALL {
        let resolved = match ink {
            InkChannel::Legend => &inks.legend,
            InkChannel::Sub => &inks.sub,
            InkChannel::Sub2 => &inks.sub2,
        };
        svg.push_str(&art.svg(ink, resolved.colour.hex));
    }
    Ok(svg + "</g>")
}
