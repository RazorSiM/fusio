//! Drawing an overlay's text with Fusio's own fonts.
//!
//! An overlay keeps its text as text, for people to edit. Fusio's SVG renderer draws no text, so
//! that it can never take a font from the system: each `<text>` becomes the outlines of its glyphs
//! first, with the attributes it had. All the type that Fusio writes, and what editors make of it,
//! comes out as it should. Anything else that would change how the text looks is a problem, not
//! left out.

use kurbo::{Point, Vec2};
use resvg::usvg::roxmltree::{Document, NS_XML_URI, Node, ParsingOptions};

use crate::surface::fonts::{BundledFont, Face, FontError, FontLibrary};
use crate::surface::legends::svg::NAMESPACE;
use crate::{Diagnostic, ValidationError};

/// The type size and weight of text that has none.
const USUAL_SIZE: f64 = 16.0;
const USUAL_WEIGHT: u16 = 400;

/// Properties that are only drawn as if they had their usual value.
const NOT_DRAWN: [&str; 14] = [
    "font",
    "font-style",
    "font-variant",
    "font-stretch",
    "text-decoration",
    "text-decoration-line",
    "text-transform",
    "textLength",
    "rotate",
    "word-spacing",
    "writing-mode",
    "baseline-shift",
    "dominant-baseline",
    "alignment-baseline",
];

/// What those can say and still be drawn right.
const USUAL: [&str; 9] = [
    "normal",
    "none",
    "auto",
    "0",
    "0px",
    "baseline",
    "alphabetic",
    "lr-tb",
    "horizontal-tb",
];

/// An SVG with each text in it as outlines. Problems name `file` and the line in it.
pub fn to_outlines(svg: &str, file: &str) -> Result<String, ValidationError> {
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(svg, options).map_err(|error| {
        Diagnostic::new(file, "", "bad-svg", format!("not a readable SVG: {error}"))
    })?;
    let fonts = FontLibrary::new();
    let mut problems = ValidationError::new();
    let mut outlined = String::with_capacity(2 * svg.len());
    let mut copied = 0;
    for node in document.descendants() {
        // What an entity stands for is where the entity is declared, and can be there twice.
        let place = node.range();
        let before = svg.get(copied..place.start);
        let drawn = match node.tag_name().name() {
            "text" if is_svg(node) && before.is_none() => Err(unsupported("text from an entity")),
            "text" if is_svg(node) => outlines(node, &fonts),
            "image" if is_svg(node) => Err(unsupported("a picture")),
            "flowRoot" => Err(unsupported("text that flows in a frame")),
            "style" if sets_type(node) => Err(unsupported("a style sheet that sets the type")),
            _ => continue,
        };
        match drawn {
            Ok(paths) => {
                outlined += before.unwrap_or_default();
                outlined += &paths;
                copied = place.end;
            }
            Err(Problem { code, message }) => {
                let line = document.text_pos_at(place.start).row;
                problems.push(Diagnostic::new(file, format!("line {line}"), code, message));
            }
        }
    }
    outlined += &svg[copied..];
    problems.into_result(outlined)
}

fn is_svg(node: Node) -> bool {
    node.tag_name().namespace() == Some(NAMESPACE)
}

fn sets_type(style: Node) -> bool {
    let rules = style.text().unwrap_or_default();
    ["font", "text-anchor", "letter-spacing"]
        .iter()
        .any(|property| rules.contains(property))
}

/// Why a text cannot be drawn.
struct Problem {
    code: &'static str,
    message: String,
}

impl From<FontError> for Problem {
    fn from(error: FontError) -> Self {
        Self {
            code: error.code(),
            message: format!("{error}; an overlay is drawn with Fusio's own fonts only"),
        }
    }
}

fn unsupported(what: &str) -> Problem {
    Problem {
        code: "unsupported-text",
        message: format!(
            "{what} is not drawn: use plain text with its type in attributes, or turn it into \
             paths"
        ),
    }
}

// -------------------------------------------------------------------------------------- layout

/// Characters of one element in a row.
struct Run<'a, 'input> {
    element: Node<'a, 'input>,
    text: String,
    place: Place,
}

/// Where a run starts, as far as its elements say it: at a point, or away from the end of the run
/// before it.
#[derive(Default, Clone, Copy)]
struct Place {
    x: Option<f64>,
    y: Option<f64>,
    shift: Vec2,
}

/// A run ready to be set.
struct Setting<'a, 'input> {
    run: &'a Run<'a, 'input>,
    face: Face,
    size: f64,
    spacing: f64,
    /// How far it runs.
    advance: f64,
}

/// A `<text>` element as a group of paths.
fn outlines(text: Node, fonts: &FontLibrary) -> Result<String, Problem> {
    let mut runs = Runs::default();
    runs.add(text)?;
    let mut svg = format!("<g{}>", attributes(text));
    let mut pen = Point::ZERO;
    // Text is anchored piece by piece. One starts wherever a place is given.
    let starts = |_: &Run, run: &Run| run.place.x.is_none() && run.place.y.is_none();
    for piece in runs.list.chunk_by_mut(starts) {
        if let Some(last) = piece.last_mut()
            && !keeps_spaces(last.element)
        {
            last.text.truncate(last.text.trim_end().len());
        }
        let piece: Vec<_> = piece
            .iter()
            .map(|run| Setting::of(run, fonts))
            .collect::<Result<_, _>>()?;
        let Some(first) = piece.first() else { continue };
        let place = first.run.place;
        pen = Point::new(place.x.unwrap_or(pen.x), place.y.unwrap_or(pen.y));
        let length: f64 = piece
            .iter()
            .map(|set| set.run.place.shift.x + set.advance)
            .sum();
        pen.x -= match inherited(first.run.element, "text-anchor") {
            None | Some("start") => 0.0,
            Some("middle") => length / 2.0,
            Some("end") => length,
            Some(other) => return Err(unsupported(&format!("text-anchor '{other}'"))),
        };
        for set in &piece {
            pen += set.run.place.shift;
            set.draw(pen, text, &mut svg)?;
            pen.x += set.advance;
        }
    }
    Ok(svg + "</g>")
}

/// The runs of a text, in order.
#[derive(Default)]
struct Runs<'a, 'input> {
    list: Vec<Run<'a, 'input>>,
    /// Where the next one starts.
    place: Place,
}

impl<'a, 'input> Runs<'a, 'input> {
    /// Add the runs of an element.
    fn add(&mut self, element: Node<'a, 'input>) -> Result<(), Problem> {
        if let Some(name) = NOT_DRAWN
            .iter()
            .find(|name| inherited(element, name).is_some_and(|value| !USUAL.contains(&value)))
        {
            return Err(unsupported(&format!("the property '{name}'")));
        }
        let size = type_size(element)?;
        let number = |name| match element.attribute(name) {
            Some(value) => length(value, size).map(Some),
            None => Ok(None),
        };
        self.place.x = number("x")?.or(self.place.x);
        self.place.y = number("y")?.or(self.place.y);
        self.place.shift.x = number("dx")?.unwrap_or(self.place.shift.x);
        self.place.shift.y = number("dy")?.unwrap_or(self.place.shift.y);
        for child in element.children() {
            if child.is_text() {
                self.add_text(element, child.text().unwrap_or_default());
            } else if child.is_element() && is_svg(child) {
                match child.tag_name().name() {
                    "tspan" => self.add(child)?,
                    "title" | "desc" => {}
                    other => return Err(unsupported(&format!("<{other}> in a text"))),
                }
            }
        }
        Ok(())
    }

    /// Add characters. Unless the element keeps them, spaces in a row are one, and there are none
    /// at the start.
    fn add_text(&mut self, element: Node<'a, 'input>, characters: &str) {
        let keeps = keeps_spaces(element);
        let mut text = String::new();
        let before = self.list.last().map(|run| run.text.as_str());
        let mut after_space =
            self.place.x.is_some() || before.is_none_or(|text| text.ends_with(' '));
        for character in characters.chars() {
            let space = character.is_ascii_whitespace();
            if !(space && after_space && !keeps) {
                text.push(if space { ' ' } else { character });
            }
            after_space = space;
        }
        if !text.is_empty() {
            let place = std::mem::take(&mut self.place);
            self.list.push(Run {
                element,
                text,
                place,
            });
        }
    }
}

impl<'a, 'input> Setting<'a, 'input> {
    fn of(run: &'a Run<'a, 'input>, fonts: &FontLibrary) -> Result<Self, Problem> {
        let element = run.element;
        let size = type_size(element)?;
        let spacing = match inherited(element, "letter-spacing") {
            None | Some("normal") => 0.0,
            Some(value) => length(value, size)?,
        };
        let face = face(element, fonts)?;
        let advance = face.advance(&run.text, size, spacing)?;
        Ok(Self {
            run,
            face,
            size,
            spacing,
            advance,
        })
    }

    /// Add its outlines, in the elements that it is in within the text.
    fn draw(&self, at: Point, text: Node, svg: &mut String) -> Result<(), Problem> {
        let outline = self
            .face
            .outline(&self.run.text, at, self.size, self.spacing)?;
        let parents = self.run.element.ancestors();
        let within: Vec<_> = parents.take_while(|element| *element != text).collect();
        for element in within.iter().rev() {
            *svg += &["<g", &attributes(*element), ">"].concat();
        }
        *svg += &[r#"<path d=""#, &outline.to_svg(), r#""/>"#].concat();
        *svg += &"</g>".repeat(within.len());
        Ok(())
    }
}

/// An element's own attributes as the file has them, for an element that takes its place.
fn attributes(element: Node) -> String {
    let source = element.document().input_text();
    let plain = element.attributes();
    plain
        .filter(|attribute| attribute.namespace().is_none())
        .flat_map(|attribute| [" ", &source[attribute.range()]])
        .collect()
}

// ---------------------------------------------------------------------------------- properties

/// What an element itself says about a property, in its `style` or as an attribute.
fn own<'a>(element: Node<'a, '_>, property: &str) -> Option<&'a str> {
    let style = element.attribute("style").unwrap_or_default();
    let declared = style.split(';').filter_map(|entry| entry.split_once(':'));
    declared
        .filter(|(name, _)| name.trim() == property)
        .map(|(_, value)| value)
        .next_back()
        .or_else(|| element.attribute(property))
        .map(str::trim)
}

/// The same, or what the closest element round it says.
fn inherited<'a>(element: Node<'a, '_>, property: &str) -> Option<&'a str> {
    let mut said = element.ancestors().filter_map(|node| own(node, property));
    said.find(|value| *value != "inherit")
}

fn keeps_spaces(element: Node) -> bool {
    let mut said = element
        .ancestors()
        .filter_map(|node| node.attribute((NS_XML_URI, "space")));
    said.next() == Some("preserve")
        || inherited(element, "white-space").is_some_and(|value| value.starts_with("pre"))
}

fn type_size(element: Node) -> Result<f64, Problem> {
    let mut elements = element.ancestors();
    let Some((element, size)) = elements.find_map(|e| Some((e, own(e, "font-size")?))) else {
        return Ok(USUAL_SIZE);
    };
    let around = element.parent().map_or(Ok(USUAL_SIZE), type_size)?;
    length(size, around)
}

/// A length in pixels, given the type size it can be a multiple of.
fn length(text: &str, em: f64) -> Result<f64, Problem> {
    let text = text.trim();
    let units = [
        ("px", 1.0),
        ("pt", 4.0 / 3.0),
        ("mm", 96.0 / 25.4),
        ("em", em),
    ];
    let (number, unit) = units
        .iter()
        .find_map(|(name, unit)| Some((text.strip_suffix(name)?, *unit)))
        .unwrap_or((text, 1.0));
    let number: Option<f64> = number.trim().parse().ok();
    number
        .filter(|number| number.is_finite())
        .map(|number| number * unit)
        .ok_or_else(|| unsupported(&format!("'{text}' as a length")))
}

/// The first font of the element's that is Fusio's, at the element's weight.
fn face(element: Node, fonts: &FontLibrary) -> Result<Face, Problem> {
    let families = inherited(element, "font-family").unwrap_or(BundledFont::Jost.as_str());
    let mut found = families
        .split(',')
        .map(|family| fonts.face(family.trim().trim_matches(['\'', '"'])));
    let first = found.next().unwrap_or_else(|| fonts.face(families));
    let face = first.or_else(|error| found.find_map(Result::ok).ok_or(error))?;
    let weight = match inherited(element, "font-weight") {
        None | Some("normal") => USUAL_WEIGHT,
        Some("bold") => 700,
        Some(weight) => weight
            .parse()
            .map_err(|_| unsupported(&format!("the weight '{weight}'")))?,
    };
    match face.at_weight(weight) {
        // A font of a single weight has no other to offer.
        Err(FontError::FixedWeight { .. }) => Ok(face.clone()),
        other => Ok(other?),
    }
}
