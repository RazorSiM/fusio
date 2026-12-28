//! Instant 2D previews of kits and keyboards: every cap from straight above, 1:1 in mm, as SVG and
//! PNG.
//!
//! [`draw`] makes pictures of a keyset. A cap is drawn from the numbers that its mesh is made from
//! (its walls, rounded edge and dish), under one soft lamp at the back left, and its legend is the
//! same artwork, at the same place on the printed top, as the legend atlas has.
//!
//! The SVG is the picture, and the PNG is made from it. It has a symbol for every different cap,
//! legend and shadow, and a group for every cap that puts them in their place, whose title says
//! what it is.
//!
//! ```no_run
//! use std::path::Path;
//!
//! use fusio_core::kit::keyset::Keyset;
//! use fusio_core::layout::model::Layout;
//! use fusio_core::layout::place::place;
//! use fusio_core::preview::render2d::{Subject, draw};
//!
//! let keyset = Keyset::load(Path::new("my-keyset"))?;
//! let layout = Layout::load(&"example:hhkb-7u".parse()?, keyset.profile)?;
//! let placed = place(&keyset, &layout, None);
//! for preview in draw(&keyset, &[Subject::Sheet, Subject::Keyboard(&placed)])? {
//!     std::fs::write(format!("{}.png", preview.name), preview.png)?;
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod cap;
mod compare;
mod elements;
mod keyboard;
mod light;
mod page;
mod raster;
mod relief;
mod scene;
mod stock;

use rayon::prelude::*;

use self::scene::Scene;
use self::stock::Stock;
use crate::FusioError;
use crate::kit::keyset::Keyset;
use crate::kit::kit::Kit;
use crate::layout::names::Names;
use crate::layout::place::Placed;
use crate::surface::legends::context::LegendContext;

/// What to draw.
#[derive(Debug, Clone, Copy)]
pub enum Subject<'a> {
    /// A kit of the keyset.
    Kit(&'a Kit),
    /// All its kits, as they lie on the kit sheet.
    Sheet,
    /// A keyboard that wears its caps, in its case or, if it has none, on a plain board. A seat
    /// without a cap is an outline with the legend and the size of the cap that it needs, and a cap
    /// that is sculpted for another row has a small dot at its front right corner.
    Keyboard(&'a Placed<'a>),
}

/// One named colourway of a subject to place in a comparison picture.
#[derive(Debug, Clone, Copy)]
pub struct Panel<'a> {
    pub label: &'a str,
    pub keyset: &'a Keyset,
    pub subject: Subject<'a>,
}

/// A picture to draw in a batch with [`draw_many`].
#[derive(Debug, Clone)]
pub enum Request<'a> {
    /// One subject in one colourway. `name` is the file stem (may include a subfolder prefix such
    /// as `night/kit_base`).
    Single {
        name: String,
        keyset: &'a Keyset,
        subject: Subject<'a>,
    },
    /// Several colourways of one subject arranged in a grid.
    Compare {
        name: String,
        title: String,
        panels: Vec<Panel<'a>>,
    },
}

/// A picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// What to call its files, without an extension. No other picture that was drawn with it has
    /// this name. [`draw`] names it after its subject, see [`Subject::name`], and [`draw_many`] as
    /// its [`Request`] says: that may put it into a folder, such as `night/kit_base`, which has to
    /// be there before its files are written. [`files::save`](crate::files::save) makes it.
    pub name: String,
    /// The size of its page, in millimetres: the caps on it are as large as real ones.
    pub size_mm: [f64; 2],
    pub svg: String,
    pub size_px: [u32; 2],
    pub png: Vec<u8>,
}

/// Draw pictures of a keyset, in the order of their subjects. The same input always gives the same
/// bytes.
pub fn draw(keyset: &Keyset, subjects: &[Subject]) -> Result<Vec<Preview>, FusioError> {
    let requests: Vec<_> = subjects
        .iter()
        .map(|&subject| Request::Single {
            name: subject.name(),
            keyset,
            subject,
        })
        .collect();
    draw_many(&keyset.context, &requests)
}

/// Draw a batch of single and comparison pictures, sharing cap, shadow and legend drawing across
/// all of them. The same input always gives the same bytes.
pub fn draw_many(
    context: &LegendContext,
    requests: &[Request<'_>],
) -> Result<Vec<Preview>, FusioError> {
    let mut scenes = Vec::with_capacity(requests.len());
    let mut names = Names::default();
    let mut unique_names = Vec::with_capacity(requests.len());
    for request in requests {
        match request {
            Request::Single {
                name,
                keyset,
                subject,
            } => {
                scenes.push(scene_of(keyset, *subject)?);
                unique_names.push(names.unique(name));
            }
            Request::Compare {
                name,
                title,
                panels,
            } => {
                let mut built = Vec::with_capacity(panels.len());
                for panel in panels {
                    built.push((panel.label, scene_of(panel.keyset, panel.subject)?));
                }
                scenes.push(compare::compose(title.clone(), built, context)?);
                unique_names.push(names.unique(name));
            }
        }
    }
    let stock = Stock::of(&scenes, context)?;
    let (svgs, pngs) = rayon::join(
        || {
            let pages = scenes.par_iter().zip(&stock.scenes);
            pages
                .map(|(scene, parts)| page::svg(scene, &stock, parts))
                .collect::<Vec<_>>()
        },
        || raster::pngs(&scenes, &stock),
    );
    let previews = unique_names.into_iter().zip(&scenes).zip(svgs).zip(pngs?);
    let previews = previews.map(|(((name, scene), svg), (size_px, png))| Preview {
        name,
        size_mm: scene.size(),
        svg,
        size_px,
        png,
    });
    Ok(previews.collect())
}

fn scene_of<'a>(keyset: &'a Keyset, subject: Subject<'a>) -> Result<Scene<'a>, FusioError> {
    match subject {
        Subject::Kit(kit) => Ok(Scene::of_kits(keyset, &[kit])),
        Subject::Sheet => Ok(Scene::of_kits(
            keyset,
            &keyset.kits.iter().collect::<Vec<_>>(),
        )),
        Subject::Keyboard(placed) => Scene::of_keyboard(keyset, placed),
    }
}

impl Subject<'_> {
    /// What to call a picture of it: `kit_<file>`, `kits` for the sheet, and `layout_<placement>`,
    /// or `layout_<layout>` if it is not one of the keyset's placements. The keyset's own names can
    /// all name a file, but that of a layout is any text: `HHKB 7u` becomes `hhkb-7u`.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Kit(kit) => format!("kit_{}", kit.id),
            Self::Sheet => "kits".to_owned(),
            Self::Keyboard(placed) => match placed.placement {
                Some(placement) => format!("layout_{}", placement.name),
                None => format!("layout_{}", in_file_name(&placed.layout.name)),
            },
        }
    }
}

/// Any text as part of a name that a file can have on every system.
fn in_file_name(name: &str) -> String {
    let words = name.split(|c: char| !(c.is_alphanumeric() || "-_".contains(c)));
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join("-").to_lowercase()
}
