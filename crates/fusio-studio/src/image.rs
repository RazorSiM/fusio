//! Large pictures to look at: a render has millions of pixels, and the window a part of that.

use std::path::Path;

use fusio_core::FusioError;
use fusio_core::preview::kitsheet::Picture;
use rayon::prelude::*;

/// A picture in memory, opaque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub size_px: [u32; 2],
    /// Red, green, blue and full cover of each pixel, row by row from the top left.
    pub rgba: Vec<u8>,
}

impl Image {
    /// Read a PNG file with 8 or 16 bits.
    pub fn read(file: &Path) -> Result<Self, FusioError> {
        let mut picture = Picture::open(file)?;
        let [width, height] = picture.size_px();
        let mut row = vec![[0u16; 3]; width as usize];
        let mut rgba = Vec::with_capacity(row.len() * height as usize * 4);
        for _ in 0..height {
            picture.read_row(&mut row)?;
            for pixel in &row {
                let [red, green, blue] = pixel.map(|value| (value >> 8) as u8);
                rgba.extend([red, green, blue, u8::MAX]);
            }
        }
        Ok(Self {
            size_px: [width, height],
            rgba,
        })
    }

    /// Whether it has no pixel at all. There is no part of that, and nothing to make smaller.
    fn is_empty(&self) -> bool {
        self.size_px.contains(&0)
    }

    /// How large it is in a frame of so many pixels, as a whole. It never gets larger than it is.
    #[must_use]
    pub fn fitted(&self, frame: [u32; 2]) -> [u32; 2] {
        let scale = |n: usize| f64::from(frame[n]) / f64::from(self.size_px[n]);
        let scale = scale(0).min(scale(1)).min(1.0);
        let side = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
        self.size_px.map(side)
    }

    /// The same smaller: each pixel is the mean of all that it stands for.
    #[must_use]
    pub fn smaller(&self, size_px: [u32; 2]) -> Self {
        if size_px == self.size_px || self.is_empty() {
            return self.clone();
        }
        let size_px = size_px.map(|side| side.max(1));
        let [width, height] = size_px.map(|side| side as usize);
        let from = self.size_px.map(|side| side as usize);
        // Where the pixels begin and end that a new one is made of. There is always one.
        let span = |at: usize, new: usize, old: usize| {
            let first = at * old / new;
            first..((at + 1) * old).div_ceil(new).max(first + 1).min(old)
        };
        let mut rgba = vec![u8::MAX; width * height * 4];
        let rows = rgba.par_chunks_mut(width * 4).enumerate();
        rows.for_each(|(y, row)| {
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (mut sum, mut count) = ([0u64; 3], 0);
                for y in span(y, height, from[1]) {
                    let across = span(x, width, from[0]);
                    let part = (y * from[0] + across.start) * 4..(y * from[0] + across.end) * 4;
                    for pixel in self.rgba[part].as_chunks::<4>().0 {
                        for (sum, value) in sum.iter_mut().zip(pixel) {
                            *sum += u64::from(*value);
                        }
                        count += 1;
                    }
                }
                for (value, sum) in pixel.iter_mut().zip(sum) {
                    *value = ((sum + count / 2) / count) as u8;
                }
            }
        });
        Self { size_px, rgba }
    }

    /// The size and the first pixel of a part with `middle` in its middle, as far as it can be there.
    fn part_at(&self, size_px: [u32; 2], middle: [f64; 2]) -> ([u32; 2], [usize; 2]) {
        let size = [0, 1].map(|n| size_px[n].min(self.size_px[n]).max(1));
        let first = [0, 1].map(|n| {
            let (whole, part) = (f64::from(self.size_px[n]), f64::from(size[n]));
            (middle[n] * whole - part / 2.0)
                .round()
                .clamp(0.0, whole - part) as usize
        });
        (size, first)
    }

    /// Where the middle of a part of so many pixels is that comes nearest to `middle`. Both are parts
    /// of the whole, from 0 to 1.
    #[must_use]
    pub fn nearest(&self, size_px: [u32; 2], middle: [f64; 2]) -> [f64; 2] {
        if self.is_empty() {
            return [0.5; 2];
        }
        let (size, first) = self.part_at(size_px, middle);
        [0, 1].map(|n| (first[n] as f64 + f64::from(size[n]) / 2.0) / f64::from(self.size_px[n]))
    }

    /// A part of it in its own size, with `middle` in the middle as far as that is possible, see
    /// [`Image::nearest`].
    #[must_use]
    pub fn part(&self, size_px: [u32; 2], middle: [f64; 2]) -> Self {
        if self.is_empty() {
            return self.clone();
        }
        let (size, first) = self.part_at(size_px, middle);
        let [width, height] = size.map(|side| side as usize);
        let whole = self.size_px[0] as usize;
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in first[1]..first[1] + height {
            let row = (y * whole + first[0]) * 4;
            rgba.extend_from_slice(&self.rgba[row..row + width * 4]);
        }
        Self {
            size_px: size,
            rgba,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32) -> Image {
        let pixels = (0..width * height).flat_map(|n| [n as u8, (n * 2) as u8, 7, 255]);
        Image {
            size_px: [width, height],
            rgba: pixels.collect(),
        }
    }

    #[test]
    fn a_pixel_is_the_mean_of_those_it_stands_for() {
        let small = image(4, 2).smaller([2, 1]);
        // 0, 1, 4, 5 and 2, 3, 6, 7.
        assert_eq!(small.rgba, [3, 5, 7, 255, 5, 9, 7, 255]);
        let odd = image(5, 3).smaller([2, 2]);
        assert_eq!((odd.size_px, odd.rgba.len()), ([2, 2], 16));
        assert_eq!(image(3, 3).smaller([3, 3]), image(3, 3));
        assert_eq!(image(3, 3).smaller([0, 2]).size_px, [1, 2]);
        // All of a large render in one pixel.
        let white = Image {
            size_px: [4200, 4100],
            rgba: vec![255; 4200 * 4100 * 4],
        };
        assert_eq!(white.smaller([1, 1]).rgba, [255; 4]);
    }

    #[test]
    fn all_of_it_fits_and_it_never_grows() {
        let whole = image(40, 20);
        assert_eq!(whole.fitted([20, 20]), [20, 10]);
        assert_eq!(whole.fitted([400, 5]), [10, 5]);
        assert_eq!(whole.fitted([400, 400]), [40, 20]);
        assert_eq!(whole.fitted([0, 0]), [1, 1]);
    }

    #[test]
    fn of_no_pixels_there_is_no_part() {
        for whole in [image(0, 0), image(0, 3), image(3, 0)] {
            assert_eq!(whole.smaller([2, 2]), whole);
            assert_eq!(whole.part([2, 2], [0.5, 0.5]), whole);
            assert_eq!(whole.nearest([2, 2], [0.9, 0.1]), [0.5, 0.5]);
            assert!(whole.fitted([2, 2]).iter().all(|side| *side > 0));
        }
    }

    #[test]
    fn a_part_stays_inside() {
        let whole = image(4, 4);
        for (size, middle, at, first, part) in [
            ([2, 2], [0.5, 0.5], [0.5, 0.5], 5, [2, 2]),
            ([2, 2], [9.0, -9.0], [0.75, 0.25], 2, [2, 2]),
            ([99, 2], [0.0, 1.0], [0.5, 0.75], 8, [4, 2]),
        ] {
            assert_eq!(whole.nearest(size, middle), at);
            let own = whole.part(size, middle);
            assert_eq!((own.rgba[0], own.size_px), (first, part));
        }
    }
}
