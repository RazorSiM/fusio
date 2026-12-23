//! Reading a Fusio file with every problem at its exact path, and writing one compactly.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_path_to_error::Segment;

use super::SCHEMA_VERSION;
use crate::error::{Diagnostic, FusioError, JsonPath, ValidationError};

/// Read `text` as a `T`, or add what is wrong with it to `problems`, all of it at once.
///
/// `file` names the text in those problems. Their codes are `not-json`, `unsupported-version`
/// (then nothing else is checked), `missing-field`, `unknown-field` and `invalid-value`.
pub fn read<T: DeserializeOwned>(
    text: &str,
    file: &str,
    problems: &mut ValidationError,
) -> Option<T> {
    let mut report = |path: String, code: &'static str, message: String| {
        problems.push(Diagnostic::new(file, path, code, message));
    };
    let document: Value = match serde_json::from_str(text) {
        Ok(document) => document,
        Err(error) => {
            report(String::new(), "not-json", format!("not JSON: {error}"));
            return None;
        }
    };
    if let Some(version) = document.get("schema_version")
        && *version != SCHEMA_VERSION
    {
        let message = format!("version {version}: this Fusio reads version {SCHEMA_VERSION}");
        report("schema_version".into(), "unsupported-version", message);
        return None;
    }

    let mut deserializer = serde_json::Deserializer::from_str(text);
    let first = match serde_path_to_error::deserialize(&mut deserializer) {
        Ok(value) => return Some(value),
        Err(error) => error,
    };
    let mut found = shape_problems::<T>(document);
    if found.is_empty() {
        // Only the text shows it: a name that is there twice.
        found.push((json_path(first.path()), first.inner().to_string()));
    }
    for (path, message) in found {
        report(path.into(), code_of(&message), message);
    }
    None
}

/// Every place where a document is not a `T`, and why.
///
/// Reading stops at the first problem, so take the part that has it out of the document and read
/// the rest again.
fn shape_problems<T: DeserializeOwned>(mut document: Value) -> Vec<(JsonPath, String)> {
    let mut found = Vec::new();
    let mut taken = TakenOut::default();
    while let Err(error) = serde_path_to_error::deserialize::<_, T>(&document) {
        let segments: Vec<Segment> = error.path().iter().cloned().collect();
        let path = taken.path_in_file(&segments);
        let message = error.inner().to_string();
        if !taken.is_missing_here(&path, &message) {
            found.push((path, message));
        }
        if !taken.take(&mut document, &segments) {
            break;
        }
    }
    found
}

/// What [`shape_problems`] has taken out of a document.
#[derive(Default)]
struct TakenOut {
    /// The path of an object, and the name taken out of it.
    names: BTreeSet<(String, String)>,
    /// For a field with a list, the places in the file of the entries that are left.
    places: BTreeMap<String, Vec<usize>>,
}

impl TakenOut {
    /// Take out the smallest part a document can do without that holds what `segments` lead to:
    /// an entry of a field with a list of objects or with named entries, else the field. Whether
    /// there was one.
    fn take(&mut self, document: &mut Value, segments: &[Segment]) -> bool {
        let (Some(fields), Some(Segment::Map { key: field })) =
            (document.as_object_mut(), segments.first())
        else {
            return false;
        };
        match (fields.get_mut(field), segments.get(1)) {
            (Some(Value::Array(list)), Some(Segment::Seq { index }))
                if *index < list.len() && list.iter().any(Value::is_object) =>
            {
                let all = (0..list.len()).collect();
                let places = self.places.entry(field.clone()).or_insert(all);
                places.remove(*index);
                list.remove(*index);
                true
            }
            (Some(Value::Object(entries)), Some(Segment::Map { key })) => {
                let parent = JsonPath::root().key(field);
                self.names.insert((parent.into(), key.clone()));
                entries.remove(key).is_some()
            }
            _ => {
                self.names.insert((String::new(), field.clone()));
                fields.remove(field).is_some()
            }
        }
    }

    /// Whether the message is only that a field is missing which was taken out.
    fn is_missing_here(&self, path: &JsonPath, message: &str) -> bool {
        message.strip_prefix(MISSING).is_some_and(|name| {
            let name = name.trim_matches('`').to_owned();
            self.names.contains(&(path.to_string(), name))
        })
    }

    /// The path in the file, where a list still has the entries that were taken out.
    fn path_in_file(&self, segments: &[Segment]) -> JsonPath {
        let mut segments = segments.to_vec();
        if let [Segment::Map { key }, Segment::Seq { index }, ..] = segments.as_mut_slice()
            && let Some(place) = self.places.get(key).and_then(|places| places.get(*index))
        {
            *index = *place;
        }
        json_path(&segments)
    }
}

fn json_path<'a>(segments: impl IntoIterator<Item = &'a Segment>) -> JsonPath {
    let step = |path: JsonPath, segment: &Segment| match segment {
        Segment::Seq { index } => path.index(*index),
        Segment::Map { key } => path.key(key),
        Segment::Enum { variant } => path.key(variant),
        Segment::Unknown => path,
    };
    segments.into_iter().fold(JsonPath::root(), step)
}

/// How serde's messages about a field that is not there, or should not be, start.
const MISSING: &str = "missing field ";
const UNKNOWN: &str = "unknown field ";

fn code_of(message: &str) -> &'static str {
    if message.starts_with(MISSING) {
        "missing-field"
    } else if message.starts_with(UNKNOWN) {
        "unknown-field"
    } else {
        "invalid-value"
    }
}

/// The width a line of a written file keeps to where it can.
const LINE_WIDTH: usize = 100;

/// A value as Fusio writes its files: whatever fits on a line is on one line, and so is every
/// object in a list (a key, a seat, a cap) however long, so that a change to a key is a change to a
/// line. Whole numbers have no decimals.
pub fn write(value: &impl Serialize) -> Result<String, FusioError> {
    let compact = serde_json::to_string(value).map_err(|e| FusioError::runtime(e.to_string()))?;
    let mut out = String::with_capacity(2 * compact.len());
    write_value(&mut out, &compact, 0, 0, false);
    out.push('\n');
    Ok(out)
}

/// Write one compact JSON value where the line already holds `column` characters.
fn write_value(out: &mut String, compact: &str, indent: usize, column: usize, in_a_list: bool) {
    let line = on_one_line(compact);
    let is_object = compact.starts_with('{');
    let is_list = compact.starts_with('[');
    // There is nothing to break in an empty one, `{}` or `[]`.
    let fits = compact.len() == 2 || column + line.chars().count() <= LINE_WIDTH;
    if fits || (is_object && in_a_list) || !(is_object || is_list) {
        out.push_str(&line);
        return;
    }
    let inner = indent + 2;
    let (open, close) = compact.split_at(compact.len() - 1);
    out.push_str(&open[..1]);
    for (n, entry) in entries(&open[1..]).into_iter().enumerate() {
        out.push_str(if n == 0 { "\n" } else { ",\n" });
        out.extend(std::iter::repeat_n(' ', inner));
        // Where the value starts, with one more for the comma after it.
        let mut column = inner + 1;
        let mut value = entry;
        if is_object {
            let name;
            (name, value) = entry.split_at(end_of_string(entry));
            value = &value[1..];
            out.push_str(name);
            out.push_str(": ");
            column += name.chars().count() + 2;
        }
        write_value(out, value, inner, column, is_list);
    }
    out.push('\n');
    out.extend(std::iter::repeat_n(' ', indent));
    out.push_str(close);
}

/// The byte after the string that `json` starts with.
fn end_of_string(json: &str) -> usize {
    let mut escaped = false;
    for (at, byte) in json.bytes().enumerate().skip(1) {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'"' => return at + 1,
            _ => {}
        }
    }
    json.len()
}

/// The entries between a compact container's brackets.
fn entries(inside: &str) -> Vec<&str> {
    let bytes = inside.as_bytes();
    let (mut found, mut start, mut depth, mut at) = (Vec::new(), 0, 0_usize, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at += end_of_string(&inside[at..]);
                continue;
            }
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                found.push(&inside[start..at]);
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    found.push(&inside[start..]);
    found
}

/// Compact JSON with a space after every comma and colon, and `1.0` as `1`.
fn on_one_line(compact: &str) -> String {
    let mut out = String::with_capacity(compact.len() * 5 / 4);
    let mut rest = compact;
    while let Some(first) = rest.chars().next() {
        let taken = match first {
            '"' => end_of_string(rest),
            '.' if rest[1..].starts_with('0')
                && !rest[2..].starts_with(|c: char| c.is_ascii_alphanumeric()) =>
            {
                rest = &rest[2..];
                continue;
            }
            _ => first.len_utf8(),
        };
        out.push_str(&rest[..taken]);
        if matches!(first, ',' | ':') {
            out.push(' ');
        }
        rest = &rest[taken..];
    }
    out
}
