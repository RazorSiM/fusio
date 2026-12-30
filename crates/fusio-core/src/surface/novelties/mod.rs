//! Novelties: artwork printed instead of a legend, in inks and colours of its own, 1:1 in mm.
//!
//! A novelty is an SVG file whose page has a size in millimetres and which has up to three
//! top-level groups, or layers: `legend`, `sub` and `sub2`, one for each ink of a cap. Everything
//! in a group prints in one flat colour: the one it is drawn in, or the palette colour that
//! `data-colour="<name>"` on the group names, which follows the keyset's palette. A key says where
//! the page hangs on the printed top ([`Art`]). It is never scaled.
//!
//! - [`Novelty::load`] reads one of a keyset's novelties or of Fusio's own.
//! - [`Novelty::check`] tells whether its ink is all on a cap's printed top.
//! - [`Novelty::form`] is what a key prints, for the atlas and the previews to draw.
//! - [`template`] is a file to draw a new one in.

mod error;
mod read;
mod template;

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use kurbo::{BezPath, Rect, Size, Vec2};

pub use error::NoveltyError;
pub use template::template;

use super::legends::model::{Art as Artwork, Content, Form, Item};
use super::legends::shape::{Shape, bounds};
use super::top::PrintedTop;
use super::{Anchor, Edge, InkChannel};
use crate::profile::spec::CapSpec;
use crate::registry::registry;
use crate::schema::{Art, ColourRef, NameMap, PaletteColour};
use crate::{Diagnostic, ValidationError, files};

/// The folder of a keyset's novelties.
const FOLDER: &str = "novelties";

/// What the names of Fusio's own novelties start with.
const BUNDLED: &str = "fusio/";

registry! {
    /// A novelty that comes with Fusio.
    pub enum BundledNovelty ("novelty") {
        /// A thin stream and its ripples, in two inks, for a 1u cap.
        Pour = "fusio/pour",
    }
}

impl BundledNovelty {
    /// The novelty of this very name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|n| n.as_str() == name)
    }

    /// Its SVG file.
    #[must_use]
    pub const fn svg(self) -> &'static str {
        match self {
            Self::Pour => include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../assets/novelties/pour.svg"
            )),
        }
    }
}

/// Artwork in up to three inks. It draws something in each of the inks that it has.
#[derive(Debug, Clone, PartialEq)]
pub struct Novelty {
    /// Its name, as keys write it.
    name: String,
    /// The size of its page, in millimetres. This is what hangs on a printed top.
    size: Size,
    inks: Vec<Ink>,
}

/// What a novelty prints in one ink.
#[derive(Debug, Clone, PartialEq)]
pub struct Ink {
    channel: InkChannel,
    colour: ColourRef,
    artwork: Arc<Artwork>,
}

impl Novelty {
    /// Read a novelty by the name that keys use: `pour` is `novelties/pour.svg` in `folder`, the
    /// keyset's, and `fusio/pour` one of Fusio's own.
    ///
    /// Problems are in the novelty's own file, at the element (`legend/path[2]`: the second path in
    /// the group named `legend`; `legend/text#note`: the text whose id is `note`) or the attribute
    /// (`@width`, `legend/@data-colour`). Those with the name have neither file nor path.
    pub fn load(
        name: &str,
        folder: &Path,
        palette: &NameMap<PaletteColour>,
    ) -> Result<Self, ValidationError> {
        if name.starts_with(BUNDLED) {
            return match BundledNovelty::named(name) {
                Some(novelty) => Self::parse(name, novelty.svg(), palette),
                None => Err(NoveltyError::Unknown {
                    name: name.to_owned(),
                }
                .at("", "")),
            };
        }
        let file = own_file(name).map_err(|error| error.at("", ""))?;
        match fs::read(folder.join(&file)) {
            Ok(svg) => Self::parse(name, &String::from_utf8_lossy(&svg), palette),
            Err(error) => Err(match error.kind() {
                io::ErrorKind::NotFound => NoveltyError::Missing(name.to_owned()),
                _ => NoveltyError::Unreadable(error.to_string()),
            }
            .at(file, "")),
        }
    }

    /// Read a novelty from the text of its SVG file. `name` says which file problems are in.
    pub fn parse(
        name: &str,
        svg: &str,
        palette: &NameMap<PaletteColour>,
    ) -> Result<Self, ValidationError> {
        let (size, inks) = read::read(svg, palette).map_err(|problems| ValidationError {
            diagnostics: problems
                .into_iter()
                .map(|problem| problem.error.diagnostic(file_of(name), problem.path))
                .collect(),
        })?;
        Ok(Self {
            name: name.to_owned(),
            size,
            inks,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The size of its page, in millimetres. This is what hangs on a printed top.
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// The inks it has, in the order of the channels.
    #[must_use]
    pub fn inks(&self) -> &[Ink] {
        &self.inks
    }

    /// What a key prints: an item for each ink, where the key says. No inset applies to it.
    #[must_use]
    pub fn form(&self, on_key: &Art) -> Form {
        let [right, front] = on_key.offset;
        let item = |ink: &Ink| {
            Item::new(Content::Art(Arc::clone(&ink.artwork)))
                .at(on_key.at)
                .offset(right, front)
                .ink(ink.channel)
        };
        Form::new(self.inks.iter().map(item).collect::<Vec<_>>())
    }

    /// Whether all of its ink is on a cap's printed top where a key puts it. If not, there is a
    /// problem for each ink that is not, at its group in the novelty's file.
    pub fn check(&self, cap: &CapSpec, on_key: &Art) -> Result<(), ValidationError> {
        let mut problems = ValidationError::new();
        for (ink, past) in self.overflow(cap, on_key) {
            let error = NoveltyError::Overflow {
                cap: Box::new(*cap),
                top: cap.top_rect().size(),
                past,
            };
            problems.push(error.diagnostic(file_of(&self.name), ink.as_str()));
        }
        problems.into_result(())
    }

    /// The inks that reach off a cap's printed top where a key puts the novelty, and how far past
    /// which of its edges, in millimetres.
    #[must_use]
    pub fn overflow(&self, cap: &CapSpec, on_key: &Art) -> Vec<(InkChannel, Vec<(Edge, f64)>)> {
        let top = PrintedTop::of(cap);
        let origin = origin(self.size, top.size, on_key);
        let inks = self.inks.iter();
        let past = inks.map(|ink| (ink.channel, top.overflow(ink.shapes(), origin)));
        past.filter(|(_, past)| !past.is_empty()).collect()
    }
}

/// The edge of a cap's printed top in plan, in millimetres from the back left corner of the box round
/// it, which is [`CapSpec::top_rect`] (y to the front).
#[must_use]
pub fn printed_edge(cap: &CapSpec) -> BezPath {
    let edge = BezPath::from_svg(&PrintedTop::of(cap).edge());
    edge.expect("it is path data that Fusio has written")
}

/// Where a page's top left corner is on a printed top, from the top's back left corner (y to the
/// front). It is where [`Novelty::form`] draws it.
fn origin(page: Size, top: Size, on_key: &Art) -> Vec2 {
    let (across, down) = match on_key.at {
        Anchor::TopLeft => (0.0, 0.0),
        Anchor::TopCentre => (0.5, 0.0),
        Anchor::TopRight => (1.0, 0.0),
        Anchor::MiddleLeft => (0.0, 0.5),
        Anchor::Middle => (0.5, 0.5),
        Anchor::MiddleRight => (1.0, 0.5),
        Anchor::BottomLeft => (0.0, 1.0),
        Anchor::BottomCentre => (0.5, 1.0),
        Anchor::BottomRight => (1.0, 1.0),
    };
    let free = top - page;
    let [right, front] = on_key.offset;
    Vec2::new(across * free.width + right, down * free.height + front)
}

impl Ink {
    #[must_use]
    pub const fn channel(&self) -> InkChannel {
        self.channel
    }

    /// Its colour as the file says it: its own, or the name of one of the palette's.
    #[must_use]
    pub const fn colour(&self) -> &ColourRef {
        &self.colour
    }

    /// Its colour in a palette, `None` if the palette lacks it. The one that the novelty was read
    /// with has it. A colour of its own is solid.
    #[must_use]
    pub fn colour_in(&self, palette: &NameMap<PaletteColour>) -> Option<PaletteColour> {
        match &self.colour {
            ColourRef::Hex(hex) => Some((*hex).into()),
            ColourRef::Name(name) => palette.get(name).cloned(),
        }
    }

    /// What it covers, in millimetres from the page's top left corner (y down).
    #[must_use]
    pub fn shapes(&self) -> &[Shape] {
        &self.artwork.shapes
    }

    /// The box round what it covers, lines' widths included.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        bounds(self.shapes()).unwrap_or_default()
    }
}

/// The file of a novelty of the keyset's own, relative to its folder.
pub(crate) fn own_file(name: &str) -> Result<String, NoveltyError> {
    match files::unfit(name) {
        None => Ok(file_of(name)),
        Some(why) => Err(NoveltyError::BadName {
            name: name.to_owned(),
            why,
        }),
    }
}

/// How problems name a novelty's file: relative to the keyset's folder, or Fusio's own by its name.
fn file_of(name: &str) -> String {
    if name.starts_with(BUNDLED) {
        name.to_owned()
    } else {
        format!("{FOLDER}/{name}.svg")
    }
}

impl NoveltyError {
    /// The problem alone, at a place in the user's input.
    fn at(&self, file: impl Into<String>, path: impl Into<String>) -> ValidationError {
        Diagnostic::into(self.diagnostic(file, path))
    }
}
