//! Reading a file that may have problems, so that they hide none in the rest of the project.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::names::is_within;
use crate::{JsonPath, ValidationError, schema};

/// A file as far as it can be read.
#[derive(Debug)]
pub struct Partly<T> {
    pub file: T,
    /// What had a problem and is not in it.
    pub lost: Lost,
}

/// The parts of a file that had problems, all of them reported.
#[derive(Debug, Default)]
pub struct Lost {
    /// Whether it is the whole file.
    all: bool,
    fields: BTreeSet<String>,
    /// Entries of a field with names.
    named: BTreeMap<String, Vec<String>>,
    /// Entries of a field with a list.
    listed: BTreeMap<String, Vec<Value>>,
    /// Of such a field, the places in the file of the entries that are left.
    places: BTreeMap<String, Vec<usize>>,
}

/// Read a file, with every problem that its schema has with it.
///
/// `required` holds an empty value for each field that must be there, to stand in for one that is
/// not. `None` if even so there is nothing to go on with.
pub fn read<T: DeserializeOwned>(
    text: &str,
    file: &str,
    required: &Map<String, Value>,
    problems: &mut ValidationError,
) -> Option<Partly<T>> {
    let mut found = ValidationError::new();
    if let Some(file) = schema::read(text, file, &mut found) {
        let lost = Lost::default();
        return Some(Partly { file, lost });
    }
    let other_version = found
        .diagnostics
        .iter()
        .any(|p| p.code == "unsupported-version");
    let mut document = match serde_json::from_str(text) {
        Ok(Value::Object(fields)) if !other_version => fields,
        _ => Map::new(),
    };
    // Of an entry that is there twice, only the text shows it: the document has the last one.
    let mut lost = Lost::default();
    let mut read = serde_json::from_value(Value::Object(document.clone())).ok();
    if read.is_none() {
        lost.all = document.is_empty();
        lost.take_out(&mut document, &found);
        for (field, empty) in required {
            if !document.contains_key(field) {
                lost.fields.insert(field.clone());
                document.insert(field.clone(), empty.clone());
            }
        }
        read = serde_json::from_value(Value::Object(document)).ok();
    }
    problems.extend(found);
    Some(Partly { file: read?, lost })
}

impl Lost {
    /// Whether a whole field is lost: nobody knows what it would have said.
    pub fn field(&self, field: &str) -> bool {
        self.all || self.fields.contains(field)
    }

    /// The lost entries of a field with names.
    pub fn names(&self, field: &str) -> impl Iterator<Item = &str> {
        self.named
            .get(field)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    /// The lost entries of a field with a list.
    pub fn entries(&self, field: &str) -> impl Iterator<Item = &Value> {
        self.listed.get(field).into_iter().flatten()
    }

    /// Whether a field, or some of it, is lost.
    pub fn any_of(&self, field: &str) -> bool {
        self.field(field) || self.named.contains_key(field) || self.listed.contains_key(field)
    }

    /// The place in the file of an entry of a list.
    pub fn place(&self, field: &str, index: usize) -> usize {
        let places = self.places.get(field);
        *places
            .and_then(|places| places.get(index))
            .unwrap_or(&index)
    }

    /// Take the smallest parts out of a document that hold all of its problems.
    fn take_out(&mut self, document: &mut Map<String, Value>, found: &ValidationError) {
        document.retain(|field, value| {
            let at = JsonPath::root().key(field);
            let inside = |place: &JsonPath| {
                let mut problems = found.diagnostics.iter();
                problems.any(|p| is_within(&p.path, place))
            };
            if !inside(&at) {
                return true;
            }
            let kept = match value {
                Value::Object(entries) => {
                    let whole = entries.len();
                    entries.retain(|name, _| {
                        let good = !inside(&at.key(name));
                        if !good {
                            let names = self.named.entry(field.clone()).or_default();
                            names.push(name.clone());
                        }
                        good
                    });
                    entries.len() < whole
                }
                Value::Array(list) if list.iter().any(Value::is_object) => {
                    let whole = list.len();
                    let mut places = Vec::new();
                    let mut left = Vec::new();
                    for (index, entry) in std::mem::take(list).into_iter().enumerate() {
                        if inside(&at.index(index)) {
                            let listed = self.listed.entry(field.clone()).or_default();
                            listed.push(entry);
                        } else {
                            places.push(index);
                            left.push(entry);
                        }
                    }
                    *list = left;
                    self.places.insert(field.clone(), places);
                    list.len() < whole
                }
                _ => false,
            };
            if !kept {
                self.fields.insert(field.clone());
            }
            kept
        });
    }
}
