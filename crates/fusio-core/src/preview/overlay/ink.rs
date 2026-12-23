//! Where the legend atlas has ink.

use std::path::Path;

use kurbo::{Affine, Rect};

use crate::FusioError;
use crate::preview::kitsheet::Picture;
use crate::schema::LegendUv;

/// Which pixels of the legend atlas have ink of any channel.
#[derive(Debug, Clone)]
pub struct LegendInk {
    size: [usize; 2],
    /// Row by row from the top left.
    inked: Vec<bool>,
}

impl LegendInk {
    /// Read the atlas's image.
    pub fn read(image: &Path) -> Result<Self, FusioError> {
        let mut picture = Picture::open(image)?;
        let size = picture.size_px().map(|side| side as usize);
        let mut row = vec![[0; 3]; size[0]];
        let mut inked = Vec::with_capacity(size[0] * size[1]);
        for _ in 0..size[1] {
            picture.read_row(&mut row)?;
            inked.extend(row.iter().map(|coverage| *coverage != [0; 3]));
        }
        Ok(Self { size, inked })
    }

    /// Whether an area of a cap has any ink of its legend. The area and the cap's printed top are
    /// in one frame, with y to the front.
    #[must_use]
    pub fn is_in(&self, area: Rect, legend: &LegendUv, top: Rect) -> bool {
        let [width, height] = self.size.map(|side| side as f64);
        let printed = on(legend.cap, top);
        let image = on(legend.atlas, Rect::new(0.0, 0.0, width, height));
        let area = area.intersect(printed);
        if area.is_zero_area() {
            return false;
        }
        let to_image = Affine::map_unit_square(image) * Affine::map_unit_square(printed).inverse();
        let pixels = to_image.transform_rect_bbox(area).expand().intersect(image);
        let columns = pixels.x0 as usize..pixels.x1 as usize;
        let rows = pixels.y0 as usize..pixels.y1 as usize;
        rows.into_iter()
            .filter_map(|row| self.inked.get(row * self.size[0]..)?.get(columns.clone()))
            .any(|row| row.contains(&true))
    }
}

/// The part of a frame with y down that a UV rectangle, with v up, is.
fn on([u0, v0, u1, v1]: [f64; 4], frame: Rect) -> Rect {
    Affine::map_unit_square(frame).transform_rect_bbox(Rect::new(u0, 1.0 - v1, u1, 1.0 - v0))
}
