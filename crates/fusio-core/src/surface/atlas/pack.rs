//! Putting rectangles into an image, on shelves.

use std::cmp::Reverse;

use kurbo::{Point, Size};

use super::{GUTTER, MAX_SIDE};

/// The narrowest image to try, in pixels.
const MIN_SIDE: u32 = 256;

/// The image's height is a multiple of this, as its width is anyway: the mipmap at a quarter of
/// the resolution, which the gaps are made for, then has whole pixels.
const ROWS: u32 = 4;

/// The size of the image that rectangles of these sizes go in, all in pixels, and the top left
/// corner of each. `None` if they do not fit in the largest one.
pub fn pack(sizes: &[Size]) -> Option<([u32; 2], Vec<Point>)> {
    // With its gutter on its right and below it, a rectangle also has one across the image's edges.
    let cells: Vec<[u32; 2]> = sizes
        .iter()
        .map(|size| [size.width as u32 + GUTTER, size.height as u32 + GUTTER])
        .collect();
    // Tall ones first, so that a shelf holds ones of about its height. Those of one size stay in
    // their order.
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by_key(|&i| Reverse((cells[i][1], cells[i][0])));

    let mut width = MIN_SIDE;
    while width <= MAX_SIDE {
        if let Some((height, corners)) = shelve(&cells, &order, width) {
            return Some(([width, height], corners));
        }
        width *= 2;
    }
    None
}

/// Fill shelves from left to right, each below the one before and as tall as its first cell. `None`
/// if a cell is too wide, or if the image gets taller than wide.
fn shelve(cells: &[[u32; 2]], order: &[usize], side: u32) -> Option<(u32, Vec<Point>)> {
    let mut corners = vec![Point::ZERO; cells.len()];
    let (mut x, mut y, mut shelf) = (0, 0, 0);
    for &i in order {
        let [width, height] = cells[i];
        if width > side {
            return None;
        }
        if x + width > side {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        shelf = shelf.max(height);
        if y + shelf > side {
            return None;
        }
        corners[i] = Point::new(f64::from(x), f64::from(y));
        x += width;
    }
    Some(((y + shelf).max(1).next_multiple_of(ROWS), corners))
}
