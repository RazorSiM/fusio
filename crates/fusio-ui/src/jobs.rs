//! Drawing caps and keyboards beside the window's own work.
//!
//! There is one job of a kind at a time. What has changed meanwhile is drawn after it, once.

use std::collections::HashMap;
use std::sync::Arc;

use fusio_core::FusioError;
use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::layout::coverage::{Coverage, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::{Bitmap, CapLayers, Subject, draw_rgba, draw_sprites};
use fusio_studio::compiled::Looks;
use fusio_studio::edit::KeyRef;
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

/// A keyboard that wears the keyset's caps.
#[derive(Debug)]
pub struct Board {
    pub px_per_mm: f64,
    /// What it looked like when it was drawn, see [`Looks`], and which icons and fonts it is for.
    pub look: (u64, u64),
    /// What its placement calls its layout.
    pub layout: String,
    pub totals: Totals,
    pub size_mm: [f64; 2],
    /// The picture from the top down, each strip with its height in pixels. The graphics card gets a
    /// large picture a moment later than a small one, which would show as a flicker.
    pub strips: Vec<(Handle, u32)>,
    pub size_px: [u32; 2],
}

/// Something to draw, for a screen with so many pixels to a millimetre of cap.
#[derive(Debug, Clone)]
pub enum Job {
    /// The last number tells which icons and fonts it is for.
    Sheet(Arc<Keyset>, Arc<Looks>, f64, u64),
    /// The keyset's placement at this place.
    Board(Arc<Keyset>, usize, f64, (u64, u64)),
}

#[derive(Debug, Clone)]
pub enum Done {
    Sheet(Result<Arc<Sheet>, String>),
    Board(Result<Arc<Board>, String>),
}

impl Job {
    pub fn run(self) -> Done {
        match self {
            Self::Sheet(keyset, looks, scale, assets) => {
                let sheet = Sheet::draw(&keyset, &looks, scale, assets).map(Arc::new);
                Done::Sheet(sheet.map_err(|error| error.to_string()))
            }
            Self::Board(keyset, placement, scale, look) => {
                let board = Board::draw(&keyset, &keyset.placements[placement], scale, look);
                Done::Board(board.map(Arc::new).map_err(|error| error.to_string()))
            }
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

impl Board {
    fn draw(
        keyset: &Keyset,
        placement: &Placement,
        px_per_mm: f64,
        look: (u64, u64),
    ) -> Result<Self, FusioError> {
        let layout = Layout::of(&placement.layout, keyset.rows())?;
        let placed = place(keyset, &layout, Some(placement));
        let bitmap = draw_rgba(keyset, &[Subject::Keyboard(&placed)], px_per_mm)?.remove(0);
        Ok(Self {
            px_per_mm,
            look,
            layout: layout.name.clone(),
            totals: Coverage::new(&placed).totals,
            size_mm: bitmap.size_mm,
            size_px: bitmap.size_px,
            strips: strips(&bitmap),
        })
    }
}

fn strips(bitmap: &Bitmap) -> Vec<(Handle, u32)> {
    /// iced uploads less than 2 MiB at once.
    const BYTES: usize = 1 << 20;
    let width = bitmap.size_px[0];
    let row = width as usize * 4;
    let strips = bitmap.rgba.chunks(row * (BYTES / row).max(1));
    let strips = strips.map(|strip| {
        let height = (strip.len() / row) as u32;
        (Handle::from_rgba(width, height, strip.to_vec()), height)
    });
    strips.collect()
}
