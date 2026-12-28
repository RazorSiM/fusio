//! Drawing caps and keyboards beside the window's own work.
//!
//! There is one job of a kind at a time. What has changed meanwhile is drawn after it, once.

use std::sync::Arc;

use fusio_core::FusioError;
use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::layout::coverage::{Coverage, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::{Bitmap, CapLayers, Subject, draw_rgba, draw_sprites};
use iced::widget::image::Handle;

/// The caps of the kit sheet, to be put where their keys are.
#[derive(Debug)]
pub struct Sheet {
    pub px_per_mm: f64,
    pub sprites: Vec<Sprite>,
    /// Of every key, kit by kit.
    pub keys: Vec<Vec<CapLayers>>,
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
    Sheet(Arc<Keyset>, f64),
    /// The keyset's placement at this place.
    Board(Arc<Keyset>, usize, f64),
}

#[derive(Debug, Clone)]
pub enum Done {
    Sheet(Result<Arc<Sheet>, String>),
    Board(Result<Arc<Board>, String>),
}

impl Job {
    pub fn run(self) -> Done {
        match self {
            Self::Sheet(keyset, scale) => {
                let sheet = Sheet::draw(&keyset, scale).map(Arc::new);
                Done::Sheet(sheet.map_err(|error| error.to_string()))
            }
            Self::Board(keyset, placement, scale) => {
                let board = Board::draw(&keyset, &keyset.placements[placement], scale);
                Done::Board(board.map(Arc::new).map_err(|error| error.to_string()))
            }
        }
    }
}

impl Sheet {
    fn draw(keyset: &Keyset, px_per_mm: f64) -> Result<Self, FusioError> {
        let drawn = draw_sprites(keyset, px_per_mm)?;
        let sprites = drawn.sprites.into_iter().map(|sprite| {
            let [width, height] = sprite.size_px;
            Sprite {
                handle: Handle::from_rgba(width, height, sprite.rgba),
                corner_px: sprite.corner_px,
                size_px: sprite.size_px,
            }
        });
        let mut layers = drawn.keys.into_iter().map(|key| key.layers);
        let kits = keyset.kits.iter();
        let keys = kits.map(|kit| layers.by_ref().take(kit.keys.len()).collect());
        Ok(Self {
            px_per_mm,
            keys: keys.collect(),
            sprites: sprites.collect(),
        })
    }
}

impl Board {
    fn draw(keyset: &Keyset, placement: &Placement, px_per_mm: f64) -> Result<Self, FusioError> {
        let layout = Layout::of(&placement.layout, keyset.rows())?;
        let placed = place(keyset, &layout, Some(placement));
        let bitmap = draw_rgba(keyset, &[Subject::Keyboard(&placed)], px_per_mm)?.remove(0);
        Ok(Self {
            px_per_mm,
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
