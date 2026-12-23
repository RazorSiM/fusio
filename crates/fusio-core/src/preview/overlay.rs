//! Editable row and size labels over a kit camera's picture.
//!
//! [`svg`] writes the labels of a camera as an SVG of the same size in pixels, so that each is
//! where it belongs on the camera's render: the sculpt row beside every line of a kit, and the size
//! of every cap that is not 1u on the cap itself, clear of its legend. The text stays text, in
//! groups called `rows` and `sizes`, for people to edit. [`rasterise`] draws such an SVG, edited or
//! not, with Fusio's own fonts.

mod ink;
mod labels;
mod text;

use std::fmt::Write as _;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;
use sha2::{Digest, Sha256};

pub use ink::LegendInk;
use labels::{Anchor, Label, Labels};

use crate::schema::{KitCamera, Manifest};
use crate::surface::fonts::BundledFont;
use crate::surface::legends::svg::{NAMESPACE, no_pictures};
use crate::{Diagnostic, FusioError, ValidationError};

/// The labels of a camera's picture as an SVG document.
///
/// A problem is one of the manifest: a cap whose mesh or style is not in it.
pub fn svg(
    manifest: &Manifest,
    camera: &KitCamera,
    ink: &LegendInk,
) -> Result<String, ValidationError> {
    let labels = Labels::new(manifest, camera, ink)?;
    let [width, height] = camera.size_px;
    let frame = Frame {
        px_per_mm: f64::from(width) / (camera.hi_mm[0] - camera.lo_mm[0]),
        left: camera.lo_mm[0],
        top: -camera.hi_mm[1],
    };
    let mut svg = format!(
        r#"<svg xmlns="{NAMESPACE}" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{}">
"#,
        BundledFont::Jost
    );
    for (id, labels) in [("rows", &labels.rows), ("sizes", &labels.sizes)] {
        // Writing to a string never fails.
        let _ = writeln!(svg, r#"  <g id="{id}">"#);
        for label in labels {
            frame.write(label, &mut svg);
        }
        svg += "  </g>\n";
    }
    Ok(seal(&(svg + "</svg>\n")))
}

/// The attribute of an overlay's root that holds the digest of the rest of the file, by which an
/// edited one can be told.
const SEAL: &str = " data-fusio-labels=\"";

fn seal(svg: &str) -> String {
    svg.replacen("<svg", &format!("<svg{SEAL}{}\"", digest(svg)), 1)
}

/// Whether an overlay's SVG is other than [`svg`] wrote it.
#[must_use]
pub fn is_edited(svg: &str) -> bool {
    let parts = svg.split_once(SEAL);
    let parts = parts.and_then(|(start, rest)| Some((start, rest.split_once('"')?)));
    parts.is_none_or(|(start, (seal, end))| seal != digest(&format!("{start}{end}")))
}

fn digest(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(8).fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// What a camera sees of the sheet, in millimetres with y down.
struct Frame {
    px_per_mm: f64,
    left: f64,
    top: f64,
}

impl Frame {
    fn write(&self, label: &Label, svg: &mut String) {
        let x = |mm: f64| (mm - self.left) * self.px_per_mm;
        let y = |mm: f64| (mm - self.top) * self.px_per_mm;
        let turned = label.turned.map(|(angle, about)| {
            let angle = angle.to_degrees();
            format!(
                r#" transform="rotate({angle:.4} {:.2} {:.2})""#,
                x(about.x),
                y(about.y)
            )
        });
        let anchor = match label.anchor {
            Anchor::Start => "start",
            Anchor::End => "end",
        };
        // The text is Fusio's own, without characters that XML gives a meaning.
        let _ = writeln!(
            svg,
            r#"    <text x="{:.2}" y="{:.2}" font-size="{:.2}" font-weight="{}" text-anchor="{anchor}" fill="{}"{}>{}</text>"#,
            x(label.at.x),
            y(label.at.y),
            label.font.size * self.px_per_mm,
            label.font.weight,
            label.colour,
            turned.unwrap_or_default(),
            label.text,
        );
    }
}

/// Draw an overlay's SVG as a transparent picture. Problems name `file`, the SVG.
///
/// Its proportions have to be the picture's, but it can have any size of its own.
pub fn rasterise(svg: &str, file: &str, size_px: [u32; 2]) -> Result<Pixmap, FusioError> {
    let problem = |code, message: String| Diagnostic::new(file, "", code, message);
    let svg = text::to_outlines(svg, file)?;
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(&svg, &options, &no_pictures())
        .map_err(|error| problem("bad-svg", format!("not a readable SVG: {error}")))?;
    let [width, height] = size_px;
    let (own, scale) = (tree.size(), width as f32 / tree.size().width());
    if (own.height() * scale - height as f32).abs() > 0.5 {
        let message = format!(
            "it is {} x {} px, which has not the proportions of a picture of {width} x {height} px",
            own.width(),
            own.height()
        );
        return Err(problem("wrong-proportions", message).into());
    }
    let mut picture = Pixmap::new(width, height)
        .ok_or_else(|| problem("wrong-proportions", "a picture without pixels".to_owned()))?;
    let scale = Transform::from_scale(scale, scale);
    resvg::render(&tree, scale, &mut picture.as_mut());
    Ok(picture)
}

/// An overlay as a PNG file: sRGB, with alpha.
pub fn png(picture: &Pixmap) -> Result<Vec<u8>, FusioError> {
    let pixels: Vec<u8> = picture
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let pixel = pixel.demultiply();
            [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
        })
        .collect();
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, picture.width(), picture.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    encoder.set_compression(png::Compression::Fast);
    let written = encoder.write_header().and_then(|mut writer| {
        writer.write_image_data(&pixels)?;
        writer.finish()
    });
    written.map_err(|error| FusioError::runtime(format!("could not encode a PNG: {error}")))?;
    Ok(file)
}
