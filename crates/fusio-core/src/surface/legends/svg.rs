//! Shapes from SVG: path data, and whole documents flattened to filled outlines.
//!
//! An icon or a glyph is one ink, so of its drawing only the areas count, whatever their colours.
//! A novelty has several inks and reads its files with the same parts: `parse`, `check` and
//! `areas`. What cannot be reduced to areas of flat colour is refused, never left out in silence.

use kurbo::{Affine, BezPath, Cap, Join, Point, Rect, Size, Stroke, StrokeOpts, SvgParseError};
use resvg::tiny_skia::{FillRule, Transform};
use resvg::usvg;
use resvg::usvg::tiny_skia_path::PathSegment;
use roxmltree::{Document, Node};

use super::shape::{Shape, bounds};
use crate::colour::HexColour;
use crate::surface::icons::Icon;

pub(crate) const NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// A text as an SVG element holds it.
pub(crate) fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !c.is_control()) {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            c => escaped.push(c),
        }
    }
    escaped
}

const MM_PER_INCH: f64 = 25.4;
/// User units to the inch where no view box says how large they are, as SVG defines it.
const UNITS_PER_INCH: f64 = 96.0;

/// Why an SVG document or path data cannot be printed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SvgError {
    #[error("not a readable SVG file: {0}")]
    Unreadable(String),
    /// Path data that breaks off or makes no sense, with the element's place in a file.
    #[error("{place}the path data is malformed: {reason}")]
    BadPath { place: String, reason: String },
    /// Text would need fonts.
    #[error("it has text: turn text into outlines (in Inkscape: Path > Object to Path)")]
    HasText,
    /// Something that is not an area of flat colour.
    #[error("it has {0}: only shapes filled or stroked with a flat colour can be printed")]
    Unsupported(&'static str),
    #[error("it draws nothing")]
    Empty,
    /// An icon's file without a size in millimetres.
    #[error(
        "the svg element's {attribute} is {found}: give the icon's natural size in mm ({attribute}=\"6mm\")"
    )]
    BadIconSize {
        attribute: &'static str,
        found: String,
    },
    /// A glyph's file without a cell.
    #[error("the svg element has no viewBox: it says where the glyph's baseline and sides are")]
    MissingViewBox,
}

impl SvgError {
    /// Its stable diagnostic code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Unreadable(_) => "bad-svg",
            Self::BadPath { .. } => "bad-path",
            Self::HasText => "icon-has-text",
            Self::Unsupported(_) => "unsupported-svg",
            Self::Empty => "empty-drawing",
            Self::BadIconSize { .. } => "bad-icon-size",
            Self::MissingViewBox => "missing-view-box",
        }
    }
}

/// A drawing in its frame: a view box, or a document's page.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    frame: Rect,
    shapes: Vec<Shape>,
}

impl Drawing {
    /// A filled path in a view box (left, top, width, height).
    pub fn from_path(data: &str, view_box: [f64; 4]) -> Result<Self, SvgError> {
        let path = parse_path(data).map_err(|reason| SvgError::BadPath {
            place: String::new(),
            reason,
        })?;
        let [left, top, width, height] = view_box;
        Ok(Self {
            frame: Rect::from_origin_size((left, top), (width, height)),
            shapes: vec![path.into()],
        })
    }

    /// The file of an icon: a drawing in millimetres.
    pub fn from_icon_file(svg: &str) -> Result<Self, SvgError> {
        let document = open(svg)?;
        for attribute in ["width", "height"] {
            let value = document.root_element().attribute(attribute);
            if value.and_then(millimetres).is_none() {
                return Err(SvgError::BadIconSize {
                    attribute,
                    found: value.map_or_else(|| "missing".to_owned(), |v| format!("'{v}'")),
                });
            }
        }
        flatten(&document)
    }

    /// The file of a glyph: a drawing in the cell its view box gives.
    pub fn from_glyph_file(svg: &str) -> Result<Self, SvgError> {
        let document = open(svg)?;
        if !document.root_element().has_attribute("viewBox") {
            return Err(SvgError::MissingViewBox);
        }
        flatten(&document)
    }

    /// The drawing as an icon, `scale` millimetres to its unit.
    pub fn icon(&self, scale: f64) -> Result<Icon, SvgError> {
        let shapes = self.transformed(Affine::scale(scale));
        Icon::new(&shapes).ok_or(SvgError::Empty)
    }

    /// The drawing as an icon whose frame is this tall, in millimetres.
    pub fn icon_of_height(&self, height: f64) -> Result<Icon, SvgError> {
        self.icon(height / self.frame.height())
    }

    /// The drawing as a glyph: its frame is the glyph's cell.
    pub fn cell(&self) -> Result<Cell, SvgError> {
        let baseline = Point::new(self.frame.x0, self.frame.y1);
        let shapes = self.transformed(
            Affine::scale(1.0 / self.frame.height()) * Affine::translate(-baseline.to_vec2()),
        );
        Ok(Cell {
            ink: bounds(&shapes).ok_or(SvgError::Empty)?,
            advance: self.frame.width() / self.frame.height(),
            shapes,
        })
    }

    fn transformed(&self, by: Affine) -> Vec<Shape> {
        self.shapes.iter().map(|s| s.transformed(by)).collect()
    }
}

/// A character's own shape. Its unit is the height of a capital letter, its origin the left end of
/// the character's baseline (y down).
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub shapes: Vec<Shape>,
    /// The box round the shapes.
    pub ink: Rect,
    /// How far the next character's origin is.
    pub advance: f64,
}

/// A length that is written in millimetres and more than none.
pub(in crate::surface) fn millimetres(length: &str) -> Option<f64> {
    let number = length.trim().strip_suffix("mm")?.trim_end().parse().ok()?;
    (f64::is_finite(number) && number > 0.0).then_some(number)
}

/// Read path data, all of it.
fn parse_path(data: &str) -> Result<BezPath, String> {
    // kurbo ends the path, without an error, at the first thing that starts neither a command nor
    // a number. A command that does not exist, put at the end, shows whether it got there.
    const END: char = 'X';
    if let Some(stray) = data
        .chars()
        .find(|c| !c.is_ascii_whitespace() && !"0123456789.,+-eEMmLlHhVvCcSsQqTtAaZz".contains(*c))
    {
        return Err(format!("'{}' has no meaning in it", stray.escape_debug()));
    }
    // It also takes a leading plus for such a thing, though numbers can have one.
    let data = data.replace("e+", "e").replace("E+", "E").replace('+', " ");
    match BezPath::from_svg(&format!("{data} {END}")) {
        Err(SvgParseError::UnknownCommand(END)) => {}
        Err(SvgParseError::UninitializedPath) => return Err("it does not start with M".to_owned()),
        Err(SvgParseError::UnexpectedEof | SvgParseError::Wrong) => {
            return Err("a command lacks a number".to_owned());
        }
        Err(error) => return Err(error.to_string()),
        Ok(_) => return Err("it has a number or comma that belongs to no command".to_owned()),
    }
    let path = BezPath::from_svg(&data).map_err(|error| error.to_string())?;
    if path.is_finite() {
        Ok(path)
    } else {
        Err("a number is too large".to_owned())
    }
}

/// Parse a document and refuse what would be lost on the way to shapes.
fn open(svg: &str) -> Result<Document<'_>, SvgError> {
    let document = parse(svg)?;
    for element in document.descendants() {
        check(element).map_err(|error| match error {
            SvgError::BadPath { reason, .. } => {
                let line = document.text_pos_at(element.range().start).row;
                let place = format!("line {line}: ");
                SvgError::BadPath { place, reason }
            }
            error => error,
        })?;
    }
    Ok(document)
}

/// Parse an SVG document.
pub(in crate::surface) fn parse(svg: &str) -> Result<Document<'_>, SvgError> {
    // Many programs still write a document type.
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document = Document::parse_with_options(svg, options)
        .map_err(|e| SvgError::Unreadable(e.to_string()))?;
    if !document.root_element().has_tag_name((NAMESPACE, "svg")) {
        let reason = "its root is not an svg element in SVG's namespace";
        return Err(SvgError::Unreadable(reason.to_owned()));
    }
    Ok(document)
}

/// Refuse an element that [`areas`] would leave out, or draw only in part, without a word.
pub(in crate::surface) fn check(element: Node) -> Result<(), SvgError> {
    let tag = element.tag_name();
    if tag.namespace() != Some(NAMESPACE) {
        return Ok(()); // the editor's own
    }
    match tag.name() {
        "text" | "flowRoot" => Err(SvgError::HasText),
        "image" => Err(SvgError::Unsupported("a picture")),
        "foreignObject" => Err(SvgError::Unsupported("a foreign object")),
        "path" => {
            let data = element.attribute("d").unwrap_or_default();
            if data.trim().is_empty() {
                return Ok(());
            }
            let place = String::new();
            parse_path(data)
                .map(drop)
                .map_err(|reason| SvgError::BadPath { place, reason })
        }
        _ => Ok(()),
    }
}

/// A document's shapes on its page, in millimetres.
fn flatten(document: &Document) -> Result<Drawing, SvgError> {
    let (page, painted) = areas(document)?;
    let shapes = painted.into_iter().map(|p| Ok(p.area?.shape));
    Ok(Drawing {
        frame: page.to_rect(),
        shapes: shapes.collect::<Result<_, _>>()?,
    })
}

/// Something a document paints.
#[derive(Debug)]
pub(in crate::surface) struct Painted {
    /// The id of the element that paints it, or of the closest one round it that has an id.
    pub by: String,
    /// What it paints, unless that is not an area of flat colour.
    pub area: Result<Area, SvgError>,
}

/// An area of flat colour.
#[derive(Debug)]
pub(in crate::surface) struct Area {
    pub shape: Shape,
    pub colour: HexColour,
}

/// Fusio draws no picture that an SVG has in it or names, so it opens none: what somebody else's
/// SVG names could be any file here.
pub(crate) fn no_pictures() -> usvg::Resolvers<'static> {
    usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    }
}

/// The size of a document's page and everything visible that it paints, back to front, in
/// millimetres.
pub(in crate::surface) fn areas(document: &Document) -> Result<(Size, Vec<Painted>), SvgError> {
    let options = usvg::Options {
        dpi: UNITS_PER_INCH as f32,
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_xmltree(document, &options, &no_pictures())
        .map_err(|e| SvgError::Unreadable(e.to_string()))?;
    let scale = MM_PER_INCH / UNITS_PER_INCH;
    let mut painted = Vec::new();
    collect(tree.root(), "", Affine::scale(scale), 1.0, &mut painted);
    let page = Size::new(tree.size().width().into(), tree.size().height().into());
    Ok((page * scale, painted))
}

/// Add what a group paints. `by` is the closest id round it. Shapes take on the opacity of the
/// groups they are in.
fn collect(group: &usvg::Group, by: &str, to_mm: Affine, opacity: f64, painted: &mut Vec<Painted>) {
    let or = |id: &str, by: &str| if id.is_empty() { by } else { id }.to_owned();
    let by = or(group.id(), by);
    let effects = [
        (group.clip_path().is_some(), "a clip path"),
        (group.mask().is_some(), "a mask"),
        (!group.filters().is_empty(), "a filter"),
    ];
    if let Some((_, effect)) = effects.into_iter().find(|(used, _)| *used) {
        // A shape with an effect is in a group without an id, made for that.
        let shape = match group.children() {
            [usvg::Node::Path(path), ..] if group.id().is_empty() => path.id(),
            _ => "",
        };
        painted.push(Painted {
            by: or(shape, &by),
            area: Err(SvgError::Unsupported(effect)),
        });
        return;
    }
    let opacity = opacity * f64::from(group.opacity().get());
    for node in group.children() {
        let mut refuse = |error| {
            painted.push(Painted {
                by: or(node.id(), &by),
                area: Err(error),
            });
        };
        match node {
            usvg::Node::Group(group) => collect(group, &by, to_mm, opacity, painted),
            usvg::Node::Path(path) if path.is_visible() => {
                let areas = paint(path, to_mm, opacity).into_iter();
                painted.extend(areas.map(|area| Painted {
                    by: or(path.id(), &by),
                    area,
                }));
            }
            usvg::Node::Path(_) => {}
            usvg::Node::Image(_) => refuse(SvgError::Unsupported("a picture")),
            usvg::Node::Text(_) => refuse(SvgError::HasText),
        }
    }
}

/// What a path's fill and stroke cover.
fn paint(path: &usvg::Path, to_mm: Affine, opacity: f64) -> Vec<Result<Area, SvgError>> {
    let to_page = to_mm * affine(path.abs_transform());
    let outline = outline(path.data());
    let area = |path: &BezPath, rule, paint: &usvg::Paint, own: usvg::Opacity| {
        let usvg::Paint::Color(colour) = paint else {
            return Some(Err(SvgError::Unsupported("a gradient or a pattern")));
        };
        let shape = Shape {
            path: to_page * path,
            rule,
            opacity: opacity * f64::from(own.get()),
        };
        // An SVG path is filled unless it says otherwise, so lines come with a fill of no area.
        (shape.opacity > 0.0 && shape.covers()).then(|| {
            Ok(Area {
                shape,
                colour: HexColour::new(colour.red, colour.green, colour.blue),
            })
        })
    };
    let fill = path.fill().and_then(|fill| {
        let rule = match fill.rule() {
            usvg::FillRule::NonZero => FillRule::Winding,
            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
        };
        area(&outline, rule, fill.paint(), fill.opacity())
    });
    let stroke = path.stroke().and_then(|stroke| {
        // A micrometre on the page, in the path's own unit.
        let tolerance = 1e-3 / to_page.determinant().abs().sqrt().max(1e-9);
        let options = StrokeOpts::default();
        let stroked = kurbo::stroke(&outline, &pen(stroke), &options, tolerance);
        area(
            &stroked,
            FillRule::Winding,
            stroke.paint(),
            stroke.opacity(),
        )
    });
    fill.into_iter().chain(stroke).collect()
}

fn affine(transform: Transform) -> Affine {
    let Transform {
        sx,
        ky,
        kx,
        sy,
        tx,
        ty,
    } = transform;
    Affine::new([sx, ky, kx, sy, tx, ty].map(f64::from))
}

fn outline(path: &resvg::tiny_skia::Path) -> BezPath {
    let at = |p: resvg::tiny_skia::Point| Point::new(p.x.into(), p.y.into());
    let mut outline = BezPath::new();
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => outline.move_to(at(p)),
            PathSegment::LineTo(p) => outline.line_to(at(p)),
            PathSegment::QuadTo(p, q) => outline.quad_to(at(p), at(q)),
            PathSegment::CubicTo(p, q, r) => outline.curve_to(at(p), at(q), at(r)),
            PathSegment::Close => outline.close_path(),
        }
    }
    outline
}

fn pen(stroke: &usvg::Stroke) -> Stroke {
    let cap = match stroke.linecap() {
        usvg::LineCap::Butt => Cap::Butt,
        usvg::LineCap::Round => Cap::Round,
        usvg::LineCap::Square => Cap::Square,
    };
    let join = match stroke.linejoin() {
        usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => Join::Miter,
        usvg::LineJoin::Round => Join::Round,
        usvg::LineJoin::Bevel => Join::Bevel,
    };
    let dashes = stroke.dasharray().unwrap_or_default();
    Stroke::new(stroke.width().get().into())
        .with_caps(cap)
        .with_join(join)
        .with_miter_limit(stroke.miterlimit().get().into())
        .with_dashes(
            stroke.dashoffset().into(),
            dashes.iter().map(|dash| f64::from(*dash)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_data_is_read_to_its_end_or_refused() {
        let square = parse_path("M1 1h2v2h-2z").unwrap();
        for same in [
            "M 1,1 3,1 3,3 1,3 Z",
            "m+1+1 +2+0 +0+2 -2+0z",
            " M1e0 1L30e-1 1V3H1Z
",
        ] {
            let points = |path: &BezPath| -> Vec<Point> {
                path.iter().filter_map(|e| e.end_point()).collect()
            };
            assert_eq!(
                points(&parse_path(same).unwrap()),
                points(&square),
                "{same}"
            );
        }
        for (broken, reason) in [
            ("", "start with M"),
            ("1 1 L2 2", "belongs to no command"),
            ("L2 2", "start with M"),
            ("M0 0 L1", "lacks a number"),
            ("M0 0 L1 1 ,,2 2", "belongs to no command"),
            ("M0 0 L1 1 #2 2", "'#'"),
            ("M0 0 L1e999 1", "too large"),
        ] {
            let error = parse_path(broken).unwrap_err();
            assert!(error.contains(reason), "{broken}: {error}");
        }
    }

    #[test]
    fn a_document_type_and_an_editor_s_own_elements_do_not_matter() {
        let svg = r#"<?xml version="1.0"?>
            <!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "svg11.dtd">
            <svg xmlns="http://www.w3.org/2000/svg" xmlns:e="urn:editor" width="2mm" height="2mm"
                viewBox="0 0 4 4"><e:text>note</e:text><rect x="1" width="2" height="4"/></svg>"#;
        let icon = Drawing::from_icon_file(svg).unwrap().icon(1.0).unwrap();
        assert!((icon.size - Size::new(1.0, 2.0)).to_vec2().hypot() < 1e-6);
    }

    #[test]
    fn units_are_96_to_the_inch_without_a_view_box() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm"><rect
            width="24" height="12"/></svg>"#;
        let icon = Drawing::from_icon_file(svg).unwrap().icon(1.0).unwrap();
        assert!((icon.size - Size::new(6.35, 3.175)).to_vec2().hypot() < 1e-5);
    }
}
