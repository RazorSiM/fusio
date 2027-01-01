//! Drawing caps and keyboards beside the window's own work.
//!
//! There is one job of a kind at a time, and one for each colourway that is compared. What has changed
//! meanwhile is drawn after it, once.

use std::collections::HashMap;
use std::sync::Arc;

use fusio_core::FusioError;
use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::layout::coverage::{Coverage, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::{CapLayers, Subject, draw_rgba, draw_sprites, size_mm};
use fusio_studio::compiled::Looks;
use fusio_studio::edit::KeyRef;
use fusio_studio::image::Image;
use fusio_studio::seats::{SeatAt, Seats};
use iced::Size;
use iced::widget::image::Handle;

/// The caps of the kit sheet, to be put where their keys are.
#[derive(Debug)]
pub struct Sheet {
    pub px_per_mm: f64,
    pub assets: u64,
    pub sprites: Vec<Sprite>,
    /// By what a key looks like, see [`Looks`].
    looks: HashMap<u64, CapLayers>,
    /// By its kit and its place in the kit's file.
    keys: HashMap<KeyRef, CapLayers>,
}

#[derive(Debug)]
pub struct Sprite {
    pub handle: Handle,
    /// From the middle of the cap, in pixels of the screen.
    pub corner_px: [i32; 2],
    pub size_px: [u32; 2],
}

/// Something that is drawn as a whole.
#[derive(Debug)]
pub struct Picture {
    pub px_per_mm: f64,
    /// What it looked like when it was drawn, and which icons and fonts it is for.
    pub look: (u64, u64),
    pub size_mm: [f64; 2],
    /// Where its top left corner is, in millimetres from the origin of the kit sheet or the layout.
    pub origin_mm: [f64; 2],
    /// The picture from the top down, each strip with its height in pixels. The graphics card gets a
    /// large picture a moment later than a small one, which would show as a flicker.
    pub strips: Vec<(Handle, u32)>,
    pub size_px: [u32; 2],
}

/// A keyboard that wears the keyset's caps.
#[derive(Debug)]
pub struct Board {
    pub picture: Picture,
    /// What its placement calls its layout.
    pub layout: String,
    pub totals: Totals,
    /// Interactive seat hit targets in layout units.
    pub seats: Seats,
}

/// Something to draw, for a screen with so many pixels to a millimetre of cap.
#[derive(Debug, Clone)]
pub enum Job {
    /// The last number tells which icons and fonts it is for.
    Sheet(Arc<Keyset>, Arc<Looks>, f64, u64),
    /// The keyset's placement at this place, with an optional temporary fill style index for
    /// previewing missing caps before committing them.
    Board(Arc<Keyset>, usize, f64, (u64, u64), Option<usize>),
    /// A colourway by its name, and the keyset in its colours: the placement at this place, or the
    /// kit sheet without one.
    Attempt(String, Arc<Keyset>, Option<usize>, f64, (u64, u64)),
    /// What the part for legends and art shows.
    Legends(Box<crate::legends::drawing::Job>),
}

#[derive(Debug, Clone)]
pub enum Done {
    Sheet(Result<Arc<Sheet>, String>),
    Board(usize, Result<Arc<Board>, String>),
    Attempt(String, Result<Arc<Picture>, String>),
    Legends(crate::legends::drawing::Done),
}

impl Job {
    pub fn run(self) -> Done {
        match self {
            Self::Sheet(keyset, looks, scale, assets) => {
                let sheet = Sheet::draw(&keyset, &looks, scale, assets).map(Arc::new);
                Done::Sheet(sheet.map_err(|error| error.to_string()))
            }
            Self::Board(keyset, placement, scale, look, preview_fill) => {
                let mut own = keyset.placements[placement].clone();
                if own.fill.is_none()
                    && let Some(fill) = preview_fill
                    && let Some(style) = keyset.styles.get(fill)
                {
                    own.fill = Some(Arc::clone(style));
                }
                let board = Board::draw(&keyset, &own, scale, look);
                Done::Board(
                    placement,
                    board.map(Arc::new).map_err(|error| error.to_string()),
                )
            }
            Self::Attempt(name, keyset, placement, scale, look) => {
                let picture = match placement {
                    Some(placement) => {
                        let board =
                            Board::draw(&keyset, &keyset.placements[placement], scale, look);
                        board.map(|board| board.picture)
                    }
                    None => Picture::draw(&keyset, Subject::Sheet, scale, look),
                };
                let picture = picture.map(Arc::new).map_err(|error| error.to_string());
                Done::Attempt(name, picture)
            }
            Self::Legends(job) => Done::Legends(job.run()),
        }
    }
}

impl Sheet {
    /// What a key is put together from. While others are drawn after a change, that is as it was
    /// before. `None` for a new key.
    pub fn layers(&self, look: u64, key: &KeyRef) -> Option<&CapLayers> {
        self.looks.get(&look).or_else(|| self.keys.get(key))
    }

    /// Whether it has all that is needed for keys that look like this.
    pub fn has(&self, looks: &Looks) -> bool {
        let mut looks = looks.keys.iter().flatten();
        looks.all(|look| self.looks.contains_key(look))
    }

    fn draw(
        keyset: &Keyset,
        looks: &Looks,
        px_per_mm: f64,
        assets: u64,
    ) -> Result<Self, FusioError> {
        let drawn = draw_sprites(keyset, px_per_mm)?;
        let sprites = drawn.sprites.into_iter().map(|sprite| {
            let [width, height] = sprite.size_px;
            Sprite {
                handle: Handle::from_rgba(width, height, sprite.rgba),
                corner_px: sprite.corner_px,
                size_px: sprite.size_px,
            }
        });
        let looks = looks.keys.iter().flatten().copied();
        let looks = looks.zip(drawn.keys.iter().map(|key| key.layers));
        let keys = drawn.keys.iter().map(|drawn| {
            let kit = drawn.kit.clone();
            (
                KeyRef {
                    kit,
                    key: drawn.key,
                },
                drawn.layers,
            )
        });
        Ok(Self {
            px_per_mm,
            assets,
            looks: looks.collect(),
            keys: keys.collect(),
            sprites: sprites.collect(),
        })
    }
}

impl Picture {
    /// Something that was read from a file, a pixel for a pixel of the screen.
    pub fn of(image: &Image) -> Self {
        Self {
            px_per_mm: 1.0,
            look: (0, 0),
            origin_mm: [0.0; 2],
            size_mm: image.size_px.map(f64::from),
            size_px: image.size_px,
            strips: strips(image.size_px, &image.rgba),
        }
    }

    /// The kit sheet of a keyset.
    pub fn draw_sheet(
        keyset: &Keyset,
        px_per_mm: f64,
        look: (u64, u64),
    ) -> Result<Self, FusioError> {
        Self::draw(keyset, Subject::Sheet, px_per_mm, look)
    }

    /// Something as large as it fits in a part of the window. `scale` is that of the screen.
    pub fn fitted(
        keyset: &Keyset,
        subject: Subject,
        part: Size,
        scale: f32,
    ) -> Result<Self, FusioError> {
        // How large it is shows only when it is drawn, which is quick at a small scale.
        let small = draw_rgba(keyset, &[subject], 0.5)?.remove(0);
        let px_per_mm = Self::scale_for(small.size_mm, part, scale);
        Self::draw(keyset, subject, px_per_mm, (0, 0))
    }

    fn draw(
        keyset: &Keyset,
        subject: Subject,
        px_per_mm: f64,
        look: (u64, u64),
    ) -> Result<Self, FusioError> {
        let bitmap = draw_rgba(keyset, &[subject], px_per_mm)?.remove(0);
        Ok(Self {
            px_per_mm,
            look,
            size_mm: bitmap.size_mm,
            origin_mm: bitmap.origin_mm,
            size_px: bitmap.size_px,
            strips: strips(bitmap.size_px, &bitmap.rgba),
        })
    }

    /// How many pixels a millimetre has, so that all of something fits in a part of the window.
    /// `scale` is that of the screen.
    pub fn scale_for(size_mm: [f64; 2], part: Size, scale: f32) -> f64 {
        let part = [part.width, part.height].map(|side| f64::from(side * scale));
        let [across, down] = [0, 1].map(|n| part[n] / size_mm[n]);
        across.min(down).max(0.1)
    }

    pub fn is_at(&self, px_per_mm: f64) -> bool {
        (self.px_per_mm - px_per_mm).abs() < 1e-6
    }
}

impl Board {
    /// The picture alone, as large as it can be in a part of the window.
    pub fn fitting(
        keyset: &Keyset,
        placement: &Placement,
        part: Size,
        scale: f32,
        look: (u64, u64),
    ) -> Result<Picture, FusioError> {
        let layout = Layout::for_placement(placement, keyset.rows())?;
        let placed = place(keyset, &layout, Some(placement));
        let subject = Subject::Keyboard(&placed);
        let scale = Picture::scale_for(size_mm(keyset, subject)?, part, scale);
        Picture::draw(keyset, subject, scale, look)
    }

    fn draw(
        keyset: &Keyset,
        placement: &Placement,
        px_per_mm: f64,
        look: (u64, u64),
    ) -> Result<Self, FusioError> {
        let layout = Layout::for_placement(placement, keyset.rows())?;
        let placed = place(keyset, &layout, Some(placement));
        let cov = Coverage::new(&placed);
        let totals = cov.totals;
        let seats = Seats(
            layout
                .seats
                .iter()
                .zip(cov.seats)
                .map(|(seat, report)| SeatAt {
                    area: seat.rect,
                    rotation_deg: seat.rotation_deg,
                    shown: report.has.clone(),
                    report,
                })
                .collect(),
        );
        Ok(Self {
            picture: Picture::draw(keyset, Subject::Keyboard(&placed), px_per_mm, look)?,
            layout: layout.name.clone(),
            totals,
            seats,
        })
    }
}

fn strips([width, _]: [u32; 2], rgba: &[u8]) -> Vec<(Handle, u32)> {
    /// iced uploads less than 2 MiB at once.
    const BYTES: usize = 1 << 20;
    let row = width as usize * 4;
    let strips = rgba.chunks(row * (BYTES / row).max(1));
    let strips = strips.map(|strip| {
        let height = (strip.len() / row) as u32;
        (Handle::from_rgba(width, height, strip.to_vec()), height)
    });
    strips.collect()
}
