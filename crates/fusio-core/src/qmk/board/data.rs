//! What one `info.json` or `keyboard.json` of QMK says about a keyboard's keys.

use std::collections::BTreeMap;

use serde::de::Error;
use serde::{Deserialize, Deserializer};

use super::{BoardKey, is_plain};
use crate::Diagnostic;
use crate::qmk::clean::clean;

/// The most keys of a layout. The largest keyboards have about 150.
const MOST_KEYS: usize = 400;
/// The furthest place and the largest size, in units.
const FURTHEST: f64 = 1000.0;
/// The size that QMK gives an ISO Enter: its box without what sticks out on the left.
const ISO_ENTER: (f64, f64) = (1.25, 2.0);
/// How far the upper row of an ISO Enter sticks out on the left.
const ISO_STICKS_OUT: f64 = 0.25;

/// What is in a file. The rest of it, such as pins and lights, is nothing to Fusio.
#[derive(Debug, Deserialize)]
pub struct Data {
    #[serde(default)]
    pub split: Split,
    #[serde(default)]
    pub layouts: BTreeMap<Name, Keys>,
    /// Further names of layouts, each with the name that it stands for.
    #[serde(default)]
    pub layout_aliases: BTreeMap<Name, Name>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Split {
    pub enabled: Option<bool>,
}

/// The name of a layout. It is printed again, so it has nothing in it that would do more.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct Name(pub String);

impl TryFrom<String> for Name {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        if is_plain(&name) {
            Ok(Self(name))
        } else {
            Err(format!("{name:?} is no name of a layout"))
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Keys {
    #[serde(default, deserialize_with = "keys")]
    pub layout: Vec<BoardKey>,
}

/// A key as the file has it.
#[derive(Deserialize)]
struct Key {
    #[serde(deserialize_with = "place")]
    x: f64,
    #[serde(deserialize_with = "place")]
    y: f64,
    #[serde(default = "one", deserialize_with = "size")]
    w: f64,
    #[serde(default = "one", deserialize_with = "size")]
    h: f64,
    #[serde(default, deserialize_with = "place")]
    r: f64,
    #[serde(default, deserialize_with = "pivot")]
    rx: Option<f64>,
    #[serde(default, deserialize_with = "pivot")]
    ry: Option<f64>,
    label: Option<String>,
    matrix: Option<[u32; 2]>,
}

const fn one() -> f64 {
    1.0
}

/// A place or an angle.
fn place<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    within_reach(f64::deserialize(deserializer)?)
}

/// A place that need not be given. `null` says no more than a field that is not there.
fn pivot<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    let place = Option::deserialize(deserializer)?;
    place.map(within_reach).transpose()
}

fn within_reach<E: Error>(place: f64) -> Result<f64, E> {
    if place.abs() <= FURTHEST {
        Ok(place)
    } else {
        Err(E::custom(format!(
            "{place} is not from -{FURTHEST} to {FURTHEST}"
        )))
    }
}

fn size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let size = place(deserializer)?;
    if size > 0.0 {
        Ok(size)
    } else {
        Err(D::Error::custom(format!("a key cannot be {size}u")))
    }
}

fn keys<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<BoardKey>, D::Error> {
    let keys = Vec::<Key>::deserialize(deserializer)?;
    if keys.len() > MOST_KEYS {
        let count = keys.len();
        return Err(D::Error::custom(format!(
            "it has {count} keys, and no keyboard has more than {MOST_KEYS}"
        )));
    }
    Ok(keys.into_iter().map(BoardKey::from).collect())
}

impl From<Key> for BoardKey {
    fn from(key: Key) -> Self {
        let Key { x, y, w, h, r, .. } = key;
        // A turned key without a pivot turns about its middle: only so do those boards fit together.
        let pivot =
            |at: Option<f64>, middle: f64| if r == 0.0 { 0.0 } else { at.unwrap_or(middle) };
        let (rx, ry) = (pivot(key.rx, x + w / 2.0), pivot(key.ry, y + h / 2.0));
        let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let iso_enter = same(w, ISO_ENTER.0) && same(h, ISO_ENTER.1);
        let out = if iso_enter { ISO_STICKS_OUT } else { 0.0 };
        // One line, for whoever prints it.
        let label = key.label.map(|label| label.replace(char::is_control, " "));
        Self {
            x: x - out,
            y,
            w: w + out,
            h,
            r,
            rx,
            ry,
            iso_enter,
            label: label.filter(|label| !label.trim().is_empty()),
            matrix: key.matrix,
        }
    }
}

/// Read a file, or say what is wrong with it.
pub fn read(text: &[u8], file: &str) -> Result<Data, Diagnostic> {
    // Nearly all are strict JSON. The others are cleaned first.
    if let Ok(data) = serde_json::from_slice(text) {
        return Ok(data);
    }
    let text = clean(text);
    let mut deserializer = serde_json::Deserializer::from_slice(&text);
    let read = serde_path_to_error::deserialize(&mut deserializer);
    let problem = match read {
        Ok(data) => match deserializer.end() {
            Ok(()) => return Ok(data),
            Err(error) => (String::new(), error.to_string()),
        },
        Err(error) => (error.path().to_string(), error.inner().to_string()),
    };
    let (path, message) = problem;
    // A name in the path is the file's, before anybody has looked at it.
    let path = path.replace(char::is_control, "\u{fffd}");
    let path = if path == "." { String::new() } else { path };
    let message = format!("this file of QMK cannot be read: {message}");
    Err(Diagnostic::new(file, path, super::UNREADABLE, message))
}
