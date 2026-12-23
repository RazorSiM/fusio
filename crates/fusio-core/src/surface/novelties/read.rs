//! From a novelty's SVG file to its inks, or to everything that is wrong with it.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use kurbo::Size;
use resvg::usvg;
use roxmltree::{Document, Node};

use super::error::NoveltyError;
use super::{Artwork, Ink};
use crate::colour::HexColour;
use crate::schema::{ColourRef, NameMap, PaletteColour};
use crate::surface::InkChannel;
use crate::surface::legends::shape::Shape;
use crate::surface::legends::svg::{self, NAMESPACE};

/// The top-level group that never prints, whatever is in it.
pub(super) const GUIDE: &str = "guide";

const INKSCAPE: &str = "http://www.inkscape.org/namespaces/inkscape";
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// The attribute that gives an ink's group a palette colour.
const DATA_COLOUR: &str = "data-colour";

/// What the ids start with that elements without one are given while they are read.
const NUMBERED: &str = "fusio-element-";

/// A problem and its place in the file.
#[derive(Debug)]
pub(super) struct Problem {
    pub path: String,
    pub error: NoveltyError,
}

/// The size of the page, and what each ink prints on it.
pub(super) fn read(
    svg: &str,
    palette: &NameMap<PaletteColour>,
) -> Result<(Size, Vec<Ink>), Vec<Problem>> {
    let whole = |error: svg::SvgError| {
        vec![Problem {
            path: String::new(),
            error: error.into(),
        }]
    };
    let numbered = svg::parse(svg).map(|document| number(&document));
    let numbered = numbered.map_err(whole)?;
    let document = svg::parse(&numbered).map_err(whole)?;
    let mut reader = Reader::new(&document, palette);
    let size = reader.size();
    let painted = match svg::areas(&document) {
        Ok((_, painted)) => painted,
        // It has no size at all, which has been noted.
        Err(_) if size.is_none() => Vec::new(),
        Err(error) => return Err(whole(error)),
    };
    let inks = reader.inks(size.unwrap_or_default(), painted);
    if reader.problems.is_empty() {
        Ok((size.unwrap_or_default(), inks))
    } else {
        Err(reader.problems)
    }
}

/// The same document with an id on each of its elements, by which to find the one that painted
/// something.
fn number(document: &Document) -> String {
    let text = document.input_text();
    let mut numbered = String::with_capacity(2 * text.len());
    let mut copied = 0;
    let elements = document.descendants().filter(|node| is_svg(*node));
    for (i, element) in elements.filter(|e| !e.has_attribute("id")).enumerate() {
        let start = element.range().start;
        let name = text[start..].find(|c: char| c.is_whitespace() || c == '/' || c == '>');
        let end = start + name.unwrap_or_default();
        // What an entity stands for is in the text once, but in the document wherever it is used.
        if end > copied {
            numbered.push_str(&text[copied..end]);
            let _ = write!(numbered, r#" id="{NUMBERED}{i}""#);
            copied = end;
        }
    }
    numbered.push_str(&text[copied..]);
    numbered
}

/// Whether it is an element of SVG, not an editor's own.
fn is_svg(node: Node) -> bool {
    node.is_element() && node.tag_name().namespace() == Some(NAMESPACE)
}

/// The id the file gives an element.
fn id<'a>(element: Node<'a, '_>) -> Option<&'a str> {
    let id = element.attribute("id");
    id.filter(|id| !id.starts_with(NUMBERED))
}

/// What people call a top-level element: its layer's name in Inkscape, or its id.
fn name<'a>(element: Node<'a, '_>) -> Option<&'a str> {
    element
        .attribute((INKSCAPE, "label"))
        .or_else(|| id(element))
}

/// Where an element is: `legend/g[1]/path#wave`. The first step is the name of the top-level
/// element, the others are a tag with its id, or with its place among those of its tag.
fn place(element: Node) -> String {
    let steps = element
        .ancestors()
        .filter(|node| is_svg(*node) && !is_root(*node));
    let mut steps: Vec<String> = steps.map(step).collect();
    steps.reverse();
    steps.join("/")
}

fn step(element: Node) -> String {
    let tag = element.tag_name();
    if is_top_level(element)
        && let Some(name) = name(element)
    {
        // However the file spells it.
        name.parse::<InkChannel>()
            .map_or_else(|_| name.to_owned(), |ink| ink.to_string())
    } else if let Some(id) = id(element) {
        format!("{}#{id}", tag.name())
    } else {
        let before = element.prev_siblings().skip(1);
        let alike = before.filter(|e| e.is_element() && e.tag_name() == tag);
        format!("{}[{}]", tag.name(), alike.count() + 1)
    }
}

fn is_root(element: Node) -> bool {
    element.parent_element().is_none()
}

fn is_top_level(element: Node) -> bool {
    element.parent_element().is_some_and(is_root)
}

/// An element's own `fill` and `stroke`, as attributes and in its `style`.
fn paints<'a>(element: Node<'a, '_>) -> impl Iterator<Item = (&'static str, &'a str)> {
    ["fill", "stroke"].into_iter().flat_map(move |property| {
        let own = element.attribute(property).into_iter();
        let styled = declarations(element).filter(move |(name, _)| *name == property);
        own.chain(styled.map(|(_, value)| value))
            .map(move |value| (property, value))
    })
}

/// The declarations of an element's `style`.
fn declarations<'a>(element: Node<'a, '_>) -> impl Iterator<Item = (&'a str, &'a str)> {
    let style = element.attribute("style").unwrap_or_default();
    style.split(';').filter_map(|declaration| {
        let (name, value) = declaration.split_once(':')?;
        let value = value.trim();
        let value = value.strip_suffix("!important").unwrap_or(value);
        Some((name.trim(), value.trim_end()))
    })
}

fn is_hidden(element: Node) -> bool {
    let own = element.attribute("display").map(str::trim);
    own == Some("none") || declarations(element).any(|d| d == ("display", "none"))
}

/// Whether a `fill` or `stroke` means anything. One that does not is black, or no stroke at all,
/// and usvg does not tell.
fn is_paint(value: &str) -> bool {
    let value = value.trim();
    let word = ["none", "inherit", "context-fill", "context-stroke"].contains(&value);
    if word || value.starts_with("url(") {
        return true;
    }
    // usvg reads colours for us: a stroke is there only if it has one.
    let safe = !value.contains(['<', '>', '&', '"']);
    let line = format!(
        r#"<svg xmlns="{NAMESPACE}" width="1" height="1"><path d="M0 0h1" stroke="{value}"/></svg>"#
    );
    let (options, resolvers) = <(usvg::Options, usvg::Resolvers)>::default();
    safe && usvg::Tree::from_str(&line, &options, &resolvers).is_ok_and(|tree| {
        let first = tree.root().children().first();
        matches!(first, Some(usvg::Node::Path(path)) if path.stroke().is_some())
    })
}

/// What a top-level element is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Ink(InkChannel),
    Guide,
    Unknown,
}

fn purpose(element: Node) -> Purpose {
    match name(element) {
        Some(GUIDE) => Purpose::Guide,
        name => name
            .and_then(|name| name.parse().ok())
            .map_or(Purpose::Unknown, Purpose::Ink),
    }
}

/// Reads a document, noting every problem.
struct Reader<'a, 'input> {
    root: Node<'a, 'input>,
    ids: HashMap<&'a str, Node<'a, 'input>>,
    palette: &'a NameMap<PaletteColour>,
    problems: Vec<Problem>,
}

impl<'a, 'input> Reader<'a, 'input> {
    fn new(document: &'a Document<'input>, palette: &'a NameMap<PaletteColour>) -> Self {
        let mut ids = HashMap::new();
        for element in document.descendants() {
            if let Some(id) = element.attribute("id") {
                ids.entry(id).or_insert(element);
            }
        }
        Self {
            root: document.root_element(),
            ids,
            palette,
            problems: Vec::new(),
        }
    }

    fn report(&mut self, path: impl Into<String>, error: impl Into<NoveltyError>) {
        let problem = Problem {
            path: path.into(),
            error: error.into(),
        };
        self.problems.push(problem);
    }

    /// The size of the page.
    fn size(&mut self) -> Option<Size> {
        let [width, height] = ["width", "height"].map(|attribute| {
            let value = self.root.attribute(attribute);
            let size = value.and_then(svg::millimetres);
            if size.is_none() {
                let found = value.map_or_else(|| "missing".to_owned(), |v| format!("'{v}'"));
                let error = NoveltyError::BadSize { attribute, found };
                self.report(format!("@{attribute}"), error);
            }
            size
        });
        Some(Size::new(width?, height?))
    }

    /// Sort what the document paints into inks.
    fn inks(&mut self, size: Size, painted: Vec<svg::Painted>) -> Vec<Ink> {
        let layers: Vec<Node> = self.root.children().filter(|e| is_svg(*e)).collect();
        let inks: Vec<(InkChannel, Vec<Node>)> = InkChannel::ALL
            .iter()
            .map(|&ink| {
                let own = layers.iter().filter(|e| purpose(**e) == Purpose::Ink(ink));
                (ink, own.copied().collect())
            })
            .collect();
        if inks.iter().all(|(_, groups)| groups.is_empty()) {
            self.report("", NoveltyError::NoInkGroup);
            return Vec::new();
        }

        // What each top-level element paints, and what it has that cannot be painted.
        let mut found: HashMap<Node, Found> = HashMap::new();
        for svg::Painted { by, area } in painted {
            // Only the page's own background is by no element.
            let Some(&element) = self.ids.get(by.as_str()) else {
                continue;
            };
            let Some(layer) = element.ancestors().find(|e| is_top_level(*e)) else {
                continue;
            };
            let found = found.entry(layer).or_default();
            match area {
                Ok(area) => found.areas.push(area),
                Err(error) => found.refused.push((element, error.into())),
            }
        }
        for &layer in &layers {
            let refused = &mut found.entry(layer).or_default().refused;
            refused.extend(self.refused(layer));
            // In the file's order. A shape can have the same gradient in its fill and its stroke.
            refused.sort_by_key(|(element, _)| *element);
            refused.dedup();
        }

        for &layer in &layers {
            let found = &found[&layer];
            let empty = found.areas.is_empty() && found.refused.is_empty();
            if purpose(layer) == Purpose::Unknown && !empty {
                self.report(place(layer), NoveltyError::NoInk);
            }
        }
        let mut drawn = Vec::new();
        for (ink, groups) in inks {
            if groups.len() > 1 {
                self.report(ink.as_str(), NoveltyError::RepeatedInkGroup(ink));
            }
            for group in groups {
                let found = found.remove(&group).unwrap_or_default();
                drawn.extend(self.ink(ink, size, group, found));
            }
        }
        if drawn.is_empty() && self.problems.is_empty() {
            self.report("", NoveltyError::Empty);
        }
        drawn
    }

    /// An ink from its group, if the group paints anything.
    fn ink(&mut self, ink: InkChannel, size: Size, group: Node, found: Found) -> Option<Ink> {
        let bound = group.attribute(DATA_COLOUR).map(str::to_owned);
        if let Some(name) = bound.as_ref().filter(|name| !self.palette.contains(name)) {
            let error = NoveltyError::UnknownColour {
                name: name.clone(),
                known: self.palette.names().map(str::to_owned).collect(),
            };
            self.report(format!("{}/@{DATA_COLOUR}", place(group)), error);
        }
        for (element, error) in found.refused {
            self.report(place(element), error);
        }
        let mut colours: Vec<HexColour> = Vec::new();
        for area in &found.areas {
            if !colours.contains(&area.colour) {
                colours.push(area.colour);
            }
        }
        let colour = *colours.first()?;
        if colours.len() > 1 {
            self.report(place(group), NoveltyError::SeveralColours(colours));
        }
        let shapes: Vec<Shape> = found.areas.into_iter().map(|area| area.shape).collect();
        Some(Ink {
            channel: ink,
            colour: bound.map_or(ColourRef::Hex(colour), ColourRef::Name),
            artwork: Arc::new(Artwork { size, shapes }),
        })
    }

    /// What usvg would leave out or misread in a top-level element without a word.
    fn refused(&self, layer: Node<'a, 'input>) -> Vec<(Node<'a, 'input>, NoveltyError)> {
        let mut refused = Vec::new();
        let mut linked = HashSet::new();
        let mut waiting = vec![layer];
        while let Some(element) = waiting.pop() {
            const NOT_DRAWN: [&str; 13] = [
                "defs",
                "symbol",
                "clipPath",
                "mask",
                "marker",
                "pattern",
                "linearGradient",
                "radialGradient",
                "filter",
                "style",
                "metadata",
                "title",
                "desc",
            ];
            let tag = element.tag_name().name();
            // These draw only what a `use` links to, and that is seen to there.
            let drawn = !NOT_DRAWN.contains(&tag) || linked.contains(&element);
            if !is_svg(element) || is_hidden(element) || !drawn {
                continue;
            }
            refused.extend(svg::check(element).err().map(|e| (element, e.into())));
            for (property, value) in paints(element).filter(|(_, value)| !is_paint(value)) {
                let value = value.to_owned();
                refused.push((element, NoveltyError::BadColour { property, value }));
            }
            if element != layer && element.has_attribute(DATA_COLOUR) {
                refused.push((element, NoveltyError::MisplacedColour));
            }
            if tag == "use" {
                let link = element.attribute("href");
                let link = link.or_else(|| element.attribute((XLINK, "href")));
                let target = link.and_then(|link| self.ids.get(link.trim().strip_prefix('#')?));
                waiting.extend(target.filter(|target| linked.insert(**target)));
            }
            let children: Vec<_> = element.children().collect();
            waiting.extend(children.into_iter().rev());
        }
        refused
    }
}

/// What a top-level element paints.
#[derive(Default)]
struct Found<'a, 'input> {
    areas: Vec<svg::Area>,
    refused: Vec<(Node<'a, 'input>, NoveltyError)>,
}
