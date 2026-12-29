//! From pictures to pixels, and to PNGs.
//!
//! A picture is hundreds of caps that are made of far fewer symbols. So each symbol is drawn once,
//! from the very elements that the SVG has, and then put wherever a cap has it.

use std::collections::HashMap;
use std::hash::Hash;

use glam::DVec2;
use kurbo::{Affine, Point, Vec2};
use rayon::prelude::*;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use super::cap::{SHADOW, mark};
use super::elements::{OWN, Ramp};
use super::scene::Scene;
use super::stock::{Parts, Stock};
use super::{CapLayers, CapSprite};
use crate::FusioError;
use crate::surface::legends::svg::NAMESPACE;

/// How many pixels cover a millimetre of cap: 192 to a unit. A quarter of a unit, which caps lie
/// apart by, is a whole number of pixels, so that caps of a size look the same everywhere. A capital
/// letter is about 30 pixels high.
pub const PX_PER_MM: f64 = 192.0 / 19.05;

/// The widest and tallest a picture gets, in pixels. Larger ones have fewer pixels to the
/// millimetre.
const MAX_SIDE: f64 = 8192.0;

/// Each pixel is the mean of this many across and as many down: the rasteriser alone knows only a
/// few shades of an edge, which shows on small letters.
const FINER: usize = 2;

/// Symbols are put to this share of a pixel.
const PHASES: f64 = 8.0;

/// Rows of pixels that are put together at a time.
const BAND: usize = 32;

/// Red, green and blue.
const CHANNELS: usize = 3;

/// A picture's size in pixels, and its file or its pixels.
pub type Picture = ([u32; 2], Vec<u8>);

/// Draw all the pictures that the stock was made for, as PNGs.
pub fn pngs(scenes: &[Scene], stock: &Stock) -> Result<Vec<Picture>, FusioError> {
    pictures(scenes, stock, PX_PER_MM, |pixels, size| {
        encode(&pixels, size)
            .map_err(|error| FusioError::runtime(format!("a preview makes no PNG: {error}")))
    })
}

/// Draw them as red, green, blue and full cover of each pixel, row by row from the top left.
pub fn bitmaps(
    scenes: &[Scene],
    stock: &Stock,
    px_per_mm: f64,
) -> Result<Vec<Picture>, FusioError> {
    pictures(scenes, stock, px_per_mm, |pixels, _| {
        let (pixels, _) = pixels.as_chunks::<CHANNELS>();
        Ok(pixels
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect())
    })
}

/// Draw all the pictures that the stock was made for. `finish` turns the pixels of one, red, green
/// and blue, into what is wanted of it.
fn pictures(
    scenes: &[Scene],
    stock: &Stock,
    px_per_mm: f64,
    finish: impl Fn(Vec<u8>, [u32; 2]) -> Result<Vec<u8>, FusioError> + Sync,
) -> Result<Vec<Picture>, FusioError> {
    let mut sprites = Wanted::default();
    let pages: Vec<_> = scenes
        .iter()
        .zip(&stock.scenes)
        .map(|(scene, parts)| Page::of(scene, parts, stock, px_per_mm, &mut sprites))
        .collect();
    let sprites = sprites.draw(stock)?;
    pages
        .into_par_iter()
        .map(|page| Ok((page.size, finish(page.put_together(&sprites)?, page.size)?)))
        .collect()
}

/// The sprites of the caps in a scene, whose stock was made for it alone, and which ones each cap
/// is put together from.
pub fn sprites(
    scene: &Scene,
    stock: &Stock,
    px_per_mm: f64,
) -> Result<(Vec<CapSprite>, Vec<CapLayers>), FusioError> {
    let falls = steps(SHADOW * px_per_mm);
    let mut wanted = Wanted::default();
    let caps = scene.caps().zip(&stock.scenes[0]).map(|(piece, parts)| {
        let mut place = |symbol, at: DVec2| {
            wanted.place(Look {
                symbol,
                turned: piece.place.rotation_deg,
                scale: px_per_mm,
                phase: at - at.floor(),
            })
        };
        let clear = !stock.caps[parts.cap].1.clear.is_empty();
        CapLayers {
            shadow: place(Symbol::Shadow(parts.shadow), falls),
            cap: place(Symbol::Cap(parts.cap), DVec2::ZERO),
            legend: parts
                .legend
                .map(|legend| place(Symbol::Legend(legend), DVec2::ZERO)),
            clear: clear.then(|| place(Symbol::Clear(parts.cap), DVec2::ZERO)),
        }
    });
    let caps = caps.collect();
    let drawn = wanted.draw(stock)?;
    let sprites = wanted.list.iter().zip(drawn).map(|(look, sprite)| {
        let moved = match look.symbol {
            Symbol::Shadow(_) => falls.floor(),
            _ => DVec2::ZERO,
        };
        let corner = moved + DVec2::from(sprite.corner.map(f64::from));
        CapSprite {
            corner_px: corner.as_ivec2().to_array(),
            size_px: [sprite.width, sprite.pixels.len() / sprite.width].map(|side| side as u32),
            rgba: sprite.pixels.into_iter().flat_map(uncovered).collect(),
        }
    });
    Ok((sprites.collect(), caps))
}

/// A colour that was multiplied by its cover, as it was before.
fn uncovered([r, g, b, cover]: [u8; 4]) -> [u8; 4] {
    let all = u16::from(cover);
    let own = |channel: u8| match all {
        0 => 0,
        _ => ((u16::from(channel) * 255 + all / 2) / all).min(255) as u8,
    };
    [own(r), own(g), own(b), cover]
}

/// A place in pixels, to the share of one that symbols are put to.
fn steps(at: Vec2) -> DVec2 {
    (DVec2::new(at.x, at.y) * PHASES).round() / PHASES
}

/// A part of the stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Symbol {
    Shadow(usize),
    Cap(usize),
    Legend(usize),
    Clear(usize),
    /// The mark on this cap.
    Mark(usize),
}

/// A symbol as some caps need it.
#[derive(Debug, Clone, Copy)]
struct Look {
    symbol: Symbol,
    /// In degrees clockwise.
    turned: f64,
    /// Pixels to the millimetre.
    scale: f64,
    /// How far right of and below a pixel's corner its origin is.
    phase: DVec2,
}

/// The looks that some pictures need, each once.
#[derive(Default)]
struct Wanted {
    list: Vec<Look>,
    places: HashMap<(Symbol, [u64; 4]), usize>,
}

impl Wanted {
    fn place(&mut self, look: Look) -> usize {
        let numbers = [look.turned, look.scale, look.phase.x, look.phase.y];
        let key = (look.symbol, numbers.map(f64::to_bits));
        *self.places.entry(key).or_insert_with(|| {
            self.list.push(look);
            self.list.len() - 1
        })
    }

    fn draw(&self, stock: &Stock) -> Result<Vec<Sprite>, FusioError> {
        let looks = self.list.par_iter();
        looks.map(|look| look.draw(stock)).collect()
    }
}

/// Pixels to put into pictures, each with how much of it covers what is there.
struct Sprite {
    /// Where its first pixel is, from that with its origin.
    corner: [i32; 2],
    width: usize,
    /// Red, green, blue and cover, row by row. The colours are already multiplied by the cover.
    pixels: Vec<[u8; 4]>,
}

/// What is under the caps of a picture.
enum Ground {
    Flat([u8; 3]),
    Drawn(Box<usvg::Tree>),
}

/// A picture to put together: its sprites and their places, from the bottom up.
struct Page {
    size: [u32; 2],
    scale: f64,
    ground: Result<Ground, FusioError>,
    layers: Vec<(usize, [i32; 2])>,
}

impl Page {
    fn of(
        scene: &Scene,
        parts: &[Parts],
        stock: &Stock,
        px_per_mm: f64,
        sprites: &mut Wanted,
    ) -> Self {
        let [width, height] = scene.size();
        let scale = px_per_mm.min(MAX_SIDE / width.max(height));
        let size = [width, height].map(|mm| (mm * scale).round().max(1.0) as u32);
        let mut layers = Vec::new();
        let mut put = |symbol: Symbol, at: Point, turned: f64| {
            let at = steps(at.to_vec2() * scale);
            let look = Look {
                symbol,
                turned,
                scale,
                phase: at - at.floor(),
            };
            layers.push((sprites.place(look), at.floor().as_ivec2().to_array()));
        };
        let caps = || scene.caps().zip(parts);
        for (piece, parts) in caps() {
            let place = piece.place;
            put(
                Symbol::Shadow(parts.shadow),
                place.at + SHADOW,
                place.rotation_deg,
            );
        }
        for (piece, parts) in caps() {
            let mut put = |symbol| put(symbol, piece.place.at, piece.place.rotation_deg);
            put(Symbol::Cap(parts.cap));
            if let Some(legend) = parts.legend {
                put(Symbol::Legend(legend));
            }
            if !stock.caps[parts.cap].1.clear.is_empty() {
                put(Symbol::Clear(parts.cap));
            }
            if piece.marked {
                put(Symbol::Mark(parts.cap));
            }
        }
        let backdrop = scene.backdrop;
        let ground = if scene.under.is_empty() {
            Ok(Ground::Flat(backdrop.to_bytes()))
        } else {
            // The page may end within its last pixels, and all of them are backdrop.
            let [width, height] = size.map(|side| f64::from(side + 1) / scale);
            let rect = format!(r#"<rect width="{width}" height="{height}" fill="{backdrop}"/>"#);
            tree(&(rect + &scene.under)).map(|tree| Ground::Drawn(Box::new(tree)))
        };
        Self {
            size,
            scale,
            ground,
            layers,
        }
    }

    /// Red, green and blue of each pixel, row by row from the top left.
    fn put_together(&self, sprites: &[Sprite]) -> Result<Vec<u8>, FusioError> {
        let [width, height] = self.size.map(|side| side as usize);
        let stride = width * CHANNELS;
        let mut image = vec![0; stride * height];
        let ground = self.ground.as_ref().map_err(ToString::to_string);
        let ground = ground.map_err(FusioError::runtime)?;
        let areas = match ground {
            Ground::Flat(_) => Vec::new(),
            Ground::Drawn(tree) => areas(tree),
        };
        let bands = image.par_chunks_mut(stride * BAND).enumerate();
        bands
            .map(|(band, pixels)| {
                let top = ((band * BAND) as u32).cast_signed();
                let (pixels, _) = pixels.as_chunks_mut::<CHANNELS>();
                if let Ground::Flat(colour) = ground {
                    pixels.fill(*colour);
                } else {
                    let rows = pixels.len() / width;
                    let from = [0, top];
                    let drawn = draw(&areas, self.scale, DVec2::ZERO, from, [width, rows])?;
                    for (pixel, [r, g, b, _]) in pixels.iter_mut().zip(drawn) {
                        *pixel = [r, g, b];
                    }
                }
                for (sprite, at) in &self.layers {
                    sprites[*sprite].put(*at, pixels, width, top);
                }
                Ok(())
            })
            .collect::<Result<(), FusioError>>()?;
        Ok(image)
    }
}

impl Look {
    fn draw(&self, stock: &Stock) -> Result<Sprite, FusioError> {
        let none: &[Ramp] = &[];
        let (elements, smooth) = match self.symbol {
            Symbol::Shadow(i) => (stock.shadows[i].1.clone(), none),
            Symbol::Cap(i) => (stock.caps[i].1.body.clone(), &stock.caps[i].1.tops[..]),
            Symbol::Legend(i) => (stock.legends[i].clone(), none),
            Symbol::Clear(i) => (stock.caps[i].1.clear.clone(), none),
            Symbol::Mark(i) => (mark(&stock.caps[i].1.cap), none),
        };
        let elements = elements.replace(OWN, "s");
        let tree = tree(&format!(
            r#"<g transform="rotate({})">{elements}</g>"#,
            self.turned
        ))?;
        let areas = areas(&tree);
        let ends = areas.iter().map(|area| area.box_mm);
        let [x0, y0, x1, y1] = ends
            .reduce(|a, b| {
                let [x0, y0, x1, y1] = a;
                [x0.min(b[0]), y0.min(b[1]), x1.max(b[2]), y1.max(b[3])]
            })
            .unwrap_or_default();
        let corner = (DVec2::new(x0, y0) * self.scale + self.phase).floor() - 1.0;
        let end = (DVec2::new(x1, y1) * self.scale + self.phase).ceil() + 1.0;
        let size = (end - corner)
            .as_uvec2()
            .to_array()
            .map(|side| side as usize);
        let corner = corner.as_ivec2().to_array();
        let mut sprite = Sprite {
            corner,
            width: size[0],
            pixels: draw(&areas, self.scale, self.phase, corner, size)?,
        };
        if !smooth.is_empty() {
            self.smooth(&mut sprite, smooth);
        }
        Ok(sprite)
    }

    /// Where the pixels have the colours of one of these ramps, round them up as often as they are
    /// near the next shade, so that a slow change of colour has no steps.
    ///
    /// Which way a pixel is rounded goes by its column alone. So the rows of a top that changes from
    /// left to right stay the same, which is what makes a PNG small.
    fn smooth(&self, sprite: &mut Sprite, ramps: &[Ramp]) {
        /// Neighbouring columns are rounded as differently as can be.
        const GOLDEN: f64 = 0.618_034;
        let back = Affine::rotate(-self.turned.to_radians()) * Affine::scale(1.0 / self.scale);
        let [left, top] = sprite.corner.map(f64::from);
        for (i, pixel) in sprite.pixels.iter_mut().enumerate() {
            let [r, g, b, 255] = *pixel else { continue };
            let (column, row) = ((i % sprite.width) as f64, (i / sprite.width) as f64);
            let at = Point::new(left + column + 0.5, top + row + 0.5);
            let at = back * (at - Point::new(self.phase.x, self.phase.y)).to_point();
            // The picture has y down.
            let at = DVec2::new(at.x, -at.y);
            let is_same = |ideal: &[f64; 3]| {
                let mut channels = ideal.iter().zip([r, g, b]);
                channels.all(|(ideal, drawn)| (ideal - f64::from(drawn)).abs() < 1.5)
            };
            let Some(ideal) = ramps.iter().map(|ramp| ramp.at(at)).find(is_same) else {
                continue;
            };
            for (n, (channel, ideal)) in pixel.iter_mut().zip(ideal).enumerate() {
                let share = ((left + column) * GOLDEN + n as f64 / 3.0).rem_euclid(1.0);
                *channel = (ideal + share).floor() as u8;
            }
        }
    }
}

impl Sprite {
    /// Put it over some rows of a picture that begin with row `top`. `at` is the pixel for its
    /// origin.
    fn put(&self, at: [i32; 2], pixels: &mut [[u8; CHANNELS]], width: usize, top: i32) {
        let left = at[0] + self.corner[0];
        let skipped = (-left).max(0) as usize;
        let left = left.max(0) as usize;
        if skipped >= self.width || left >= width {
            return;
        }
        let first = at[1] + self.corner[1] - top;
        let rows = self
            .pixels
            .chunks_exact(self.width)
            .skip((-first).max(0) as usize);
        let under = pixels.chunks_exact_mut(width).skip(first.max(0) as usize);
        for (row, under) in rows.zip(under) {
            for (over, under) in row[skipped..].iter().zip(&mut under[left..]) {
                let [r, g, b, cover] = *over;
                *under = match cover {
                    0 => continue,
                    255 => [r, g, b],
                    _ => {
                        let rest = 255 - u32::from(cover);
                        let mixed = |over: u8, under: u8| {
                            // The mean of the sum's rounding is right, and it never exceeds 255.
                            let shows = (u32::from(under) * rest + 127) / 255;
                            (u32::from(over) + shows).min(255) as u8
                        };
                        [mixed(r, under[0]), mixed(g, under[1]), mixed(b, under[2])]
                    }
                };
            }
        }
    }
}

/// Elements as a tree whose unit is a millimetre.
fn tree(elements: &str) -> Result<usvg::Tree, FusioError> {
    let svg = format!(
        r#"<svg xmlns="{NAMESPACE}" xmlns:xlink="http://www.w3.org/1999/xlink" width="1" height="1">{elements}</svg>"#
    );
    let (options, resolvers) = <(usvg::Options, usvg::Resolvers)>::default();
    usvg::Tree::from_str(&svg, &options, &resolvers)
        .map_err(|error| FusioError::runtime(format!("a preview's symbol is no SVG: {error}")))
}

/// A path of a tree, and the box that it is in, in millimetres: left, top, right and bottom.
struct Area<'a> {
    node: &'a usvg::Node,
    corner: [f32; 2],
    box_mm: [f64; 4],
}

/// The paths of a tree, back to front. Its groups have no effects, only places.
fn areas(tree: &usvg::Tree) -> Vec<Area<'_>> {
    fn collect<'a>(group: &'a usvg::Group, areas: &mut Vec<Area<'a>>) {
        for node in group.children() {
            if let usvg::Node::Group(group) = node {
                collect(group, areas);
            } else if let (Some(inked), Some(filled)) = (
                node.abs_stroke_bounding_box(),
                node.abs_layer_bounding_box(),
            ) {
                areas.push(Area {
                    node,
                    corner: [filled.x(), filled.y()],
                    box_mm: [inked.left(), inked.top(), inked.right(), inked.bottom()]
                        .map(f64::from),
                });
            }
        }
    }
    let mut areas = Vec::new();
    collect(tree.root(), &mut areas);
    areas
}

/// Draw areas on nothing. `from` is the first pixel's place, and `origin` where the areas have
/// theirs, in pixels. The colours are multiplied by the cover.
fn draw(
    areas: &[Area],
    scale: f64,
    origin: DVec2,
    from: [i32; 2],
    [width, height]: [usize; 2],
) -> Result<Vec<[u8; 4]>, FusioError> {
    let fine = FINER as f64;
    let finer = |pixels: usize| u32::try_from(pixels.saturating_mul(FINER)).ok();
    let both = finer(width).zip(finer(height));
    let pixels = both.and_then(|(across, down)| Some((Pixmap::new(across, down)?, down)));
    let (mut pixels, down) =
        pixels.ok_or_else(|| FusioError::runtime("there is no memory for a preview"))?;
    let origin = (origin - DVec2::new(from[0].into(), from[1].into())) * fine;
    let size = (scale * fine) as f32;
    let place = Transform::from_scale(size, size).post_translate(origin.x as f32, origin.y as f32);
    for area in areas {
        let [_, top, _, bottom] = area.box_mm.map(|mm| mm * scale * fine + origin.y);
        if bottom < -1.0 || top > f64::from(down) + 1.0 {
            continue;
        }
        // A node is rendered with its corner at the origin, so that is taken back first.
        let [x, y] = area.corner;
        let place = place
            .pre_concat(area.node.abs_transform())
            .pre_translate(x, y);
        resvg::render_node(area.node, place, &mut pixels.as_mut());
    }
    Ok(shrink(&pixels, width))
}

/// The mean of the finer pixels in each pixel.
fn shrink(fine: &Pixmap, width: usize) -> Vec<[u8; 4]> {
    const COUNT: u16 = (FINER * FINER) as u16;
    let (fine, _) = fine.data().as_chunks::<4>();
    let mut shrunk = Vec::with_capacity(fine.len() / usize::from(COUNT));
    let mut sums = vec![[0_u16; 4]; width];
    for rows in fine.chunks_exact(width * FINER * FINER) {
        sums.fill([0; 4]);
        for row in rows.chunks_exact(width * FINER) {
            for (sum, group) in sums.iter_mut().zip(row.as_chunks::<FINER>().0) {
                for pixel in group {
                    for (sum, channel) in sum.iter_mut().zip(pixel) {
                        *sum += u16::from(*channel);
                    }
                }
            }
        }
        let means = sums
            .iter()
            .map(|sum| sum.map(|sum| ((sum + COUNT / 2) / COUNT) as u8));
        shrunk.extend(means);
    }
    shrunk
}

fn encode(pixels: &[u8], [width, height]: [u32; 2]) -> Result<Vec<u8>, png::EncodingError> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    // An eighth of the default's time, for a file a third larger.
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(file)
}
