//! A keyset's own legends: from the entries of its file to legends that can be drawn.

use std::collections::BTreeMap;

use kurbo::Vec2;

use super::context::LegendContext;
use super::error::LegendError;
use super::model::{DEFAULT_INSET, Form, IconItem, Item, Legend, LegendSet, Text, Typeface};
use super::standard::{TEXT, has_icon};
use crate::schema::{LegendContent, LegendEntry, LegendItem, NameMap};
use crate::surface::fonts::FontError;
use crate::{JsonPath, ValidationError};

/// Resolve a keyset's `legends` against the standard ones of a kit.
///
/// An entry can build on another entry or on a standard legend; one that builds on its own id
/// builds on the standard legend it replaces. Returns the entries that can be drawn, by id, and the
/// problems with the others, in `file`. An entry that builds on one with a problem is left out as
/// well, without a problem of its own.
#[must_use]
pub fn resolve(
    entries: &NameMap<LegendEntry>,
    standard: &LegendSet,
    context: &LegendContext,
    file: &str,
) -> (LegendSet, ValidationError) {
    let mut resolver = Resolver {
        entries,
        standard,
        context,
        file,
        done: BTreeMap::new(),
        problems: ValidationError::new(),
    };
    for id in entries.names() {
        resolver.resolve(id);
    }
    let legends = resolver.done.into_iter();
    let legends = legends.filter_map(|(id, legend)| Some((id.to_owned(), legend?)));
    (legends.collect(), resolver.problems)
}

/// Whether a key with this legend can have a `form` of its own: only a standard legend with an icon
/// has more than one, or an entry that is built on such a legend.
#[must_use]
pub fn takes_form(entries: &NameMap<LegendEntry>, id: &str) -> bool {
    let named = id.strip_prefix(TEXT).unwrap_or(id);
    root(entries, named).is_some_and(has_icon)
}

/// A legend, the one it is built on, the one that is built on, and so on.
pub(crate) fn chain<'a>(entries: &'a NameMap<LegendEntry>, id: &'a str) -> Vec<&'a str> {
    let mut chain = vec![id];
    let mut last = id;
    // There are no more steps than entries, unless they go in a circle.
    while let Some(LegendEntry::Extended { base, .. }) = entries.get(last)
        && base != last
        && chain.len() <= entries.len()
    {
        chain.push(base);
        last = base;
    }
    chain
}

/// The standard legend at the end of that, unless the last one is drawn from nothing.
pub(crate) fn root<'a>(entries: &'a NameMap<LegendEntry>, id: &'a str) -> Option<&'a str> {
    let last = *chain(entries, id).last()?;
    let drawn = matches!(entries.get(last), Some(LegendEntry::Items { .. }));
    (!drawn).then_some(last)
}

struct Resolver<'a> {
    entries: &'a NameMap<LegendEntry>,
    standard: &'a LegendSet,
    context: &'a LegendContext,
    file: &'a str,
    /// The entries seen to, `None` for those with a problem.
    done: BTreeMap<&'a str, Option<Legend>>,
    problems: ValidationError,
}

impl<'a> Resolver<'a> {
    /// See to an entry, and to those it builds on.
    fn resolve(&mut self, id: &'a str) {
        let mut chain: Vec<(&str, Option<Vec<Item>>)> = Vec::new();
        let mut id = id;
        let mut legend = loop {
            if let Some(done) = self.done.get(id) {
                break done.clone();
            }
            let path = JsonPath::root().key("legends").key(id);
            match self.entries.get(id) {
                Some(LegendEntry::Items {
                    items,
                    inset,
                    spacing,
                    family,
                }) => {
                    let mut form = Form {
                        inset: inset.map_or(DEFAULT_INSET, |[x, y]| Vec2::new(x, y)),
                        spacing: *spacing,
                        face: self.face(family.as_ref(), &path),
                        ..Form::default()
                    };
                    let place = match items.as_slice() {
                        [item] if item.family.is_none() => Place::Entry(path),
                        _ => Place::List(path.key("items")),
                    };
                    let faceless = family.is_some() && form.face.is_none();
                    let items = self.items(items, &form, &place).filter(|_| !faceless);
                    let legend = items.map(|items| {
                        form.items = items;
                        Legend::from(form)
                    });
                    self.done.insert(id, legend.clone());
                    break legend;
                }
                Some(LegendEntry::Extended { base, add }) => {
                    let place = Place::List(path.key("add"));
                    chain.push((id, self.items(add, &Form::default(), &place)));
                    if base == id || !self.entries.contains(base) {
                        let standard = self.standard.get(base).cloned();
                        if standard.is_none() {
                            let base = base.clone();
                            self.report(&LegendError::UnknownBase { base }, path.key("base"));
                        }
                        break standard;
                    }
                    if let Some(start) = chain.iter().position(|(id, _)| id == base) {
                        let circle = chain[start..].iter().map(|(id, _)| *id);
                        let circle = circle.chain([base.as_str()]).map(str::to_owned);
                        let chain = circle.collect();
                        self.report(&LegendError::Cycle { chain }, path.key("base"));
                        break None;
                    }
                    id = base;
                }
                None => break None,
            }
        };
        for (id, items) in chain.into_iter().rev() {
            legend = legend.zip(items).map(|(base, items)| base.plus(&items));
            self.done.insert(id, legend.clone());
        }
    }

    /// An entry's items, `None` if one has a problem.
    fn items(&mut self, items: &[LegendItem], form: &Form, place: &Place) -> Option<Vec<Item>> {
        let mut resolved = Vec::new();
        for (index, item) in items.iter().enumerate() {
            match self.item(item, form) {
                Ok(item) => resolved.push(item),
                Err(error) => {
                    let field = match error {
                        LegendError::Font(FontError::MissingGlyphs { .. }) => "text",
                        LegendError::Font(_) => "family",
                        _ => "icon",
                    };
                    self.report(&error, place.of(index, field));
                }
            }
        }
        (resolved.len() == items.len()).then_some(resolved)
    }

    fn item(&self, item: &LegendItem, form: &Form) -> Result<Item, LegendError> {
        let content = match &item.content {
            LegendContent::Text(text) => {
                let face = item.family.clone().map(Typeface::from);
                let set_in = face.as_ref().or(form.face.as_ref());
                let size = match item.size {
                    Some(size) => size,
                    None => self.context.modifier_size(set_in)?,
                };
                Text {
                    face,
                    ..Text::new(text, size)
                }
                .into()
            }
            LegendContent::Icon(name) => {
                IconItem::new(name.as_str(), item.size.unwrap_or(1.0)).into()
            }
        };
        let item = Item {
            content,
            at: item.at,
            offset: Vec2::new(item.dx, item.dy),
            inset: None,
            centred: item.centred,
            ink: item.ink,
        };
        item.check(form, self.context)?;
        Ok(item)
    }

    /// The face an entry sets its texts in, if it names one that is there.
    fn face(&mut self, family: Option<&String>, path: &JsonPath) -> Option<Typeface> {
        let face = Typeface::from(family?.clone());
        if let Err(error) = self.context.face(Some(&face)) {
            self.report(&error.into(), path.key("family"));
            return None;
        }
        Some(face)
    }

    fn report(&mut self, error: &LegendError, path: JsonPath) {
        self.problems.push(error.diagnostic(self.file, path));
    }
}

/// Where an entry's items are in the file.
enum Place {
    /// In a list at this path.
    List(JsonPath),
    /// The entry at this path is its only item, or a list of one: once read, it does not say.
    Entry(JsonPath),
}

impl Place {
    fn of(&self, index: usize, field: &str) -> JsonPath {
        match self {
            Self::List(path) => path.index(index).key(field),
            Self::Entry(path) => path.clone(),
        }
    }
}
