//! Reading a keymap's file: what the keys do in each layer, in the order that it lists them.
//!
//! A `keymap.c` is a program in C, and it is somebody else's. It is only looked at as text: nothing
//! compiles it, and no preprocessor runs. So conditions such as `#ifdef` have no effect, and of all
//! macros only those that are another name for a code are followed.

use std::collections::HashMap;

use serde_json::Value;

use super::Keymap;
use crate::qmk::clean::clean;

/// The most keys that a layer can have. No layout has more.
const MOST_KEYS: usize = 400;

/// The most layers that are read. QMK itself has no room for more.
const MOST_LAYERS: usize = 32;

/// The longest text for one key, in bytes. Real ones have less than 40.
pub(super) const LONGEST: usize = 200;

/// How many brackets can be open in the text for one key.
const DEEPEST: usize = 16;

/// How often a name can stand for another name.
const LEVELS: usize = 3;

/// The names that a file defines, and what they stand for.
type Names<'t> = HashMap<&'t str, &'t str>;

/// Read a `keymap.json`, as QMK's configurator writes it, or as strictly as somebody has.
pub(super) fn json(text: &[u8]) -> Option<Keymap> {
    let file = serde_json::from_slice(text).or_else(|_| serde_json::from_slice(&clean(text)));
    let file: Value = file.ok()?;
    let layers = file.get("layers")?.as_array()?.iter().take(MOST_LAYERS);
    let layout = file.get("layout").and_then(Value::as_str);
    let names = Names::new();
    let code = |key: &Value| {
        let code = key.as_str().filter(|code| code.len() <= LONGEST);
        tapped(code.unwrap_or_default().trim(), &names).to_owned()
    };
    let layers = layers.map(|layer| {
        let keys = layer.as_array().filter(|keys| keys.len() <= MOST_KEYS)?;
        Some(keys.iter().map(code).collect())
    });
    keymap(layout, layers)
}

/// Read a `keymap.c`: the arguments of each `LAYOUT...( ... )` in its `keymaps[]`.
pub(super) fn c(text: &str) -> Option<Keymap> {
    let text = plain(text);
    let mut names = Names::new();
    let mut program = String::with_capacity(text.len());
    for line in text.lines() {
        if let Some(directive) = line.trim_start().strip_prefix('#') {
            names.extend(define(directive));
        } else {
            program.push_str(line);
            program.push('\n');
        }
    }
    // One without layers is a declaration of the array before its definition, or uses it.
    let mut statements = program.split(';').filter_map(keymaps);
    let layers = statements.find(|statement| layouts(statement).next().is_some())?;
    let mut calls = layouts(layers).take(MOST_LAYERS).peekable();
    let layout = calls.peek().map(|(name, _)| *name);
    let code = |code| tapped(code, &names).to_owned();
    let layers = calls.map(|(_, keys)| Some(arguments(keys)?.into_iter().map(code).collect()));
    keymap(layout, layers)
}

/// The keymap of these layers, `None` for one that cannot be read. There is none without a first
/// layer. A later one with another number of keys is not for the same layout, and is passed over.
fn keymap(
    layout: Option<&str>,
    mut layers: impl Iterator<Item = Option<Vec<String>>>,
) -> Option<Keymap> {
    let codes = layers.next()?.filter(|codes| !codes.is_empty())?;
    let later = layers.flatten().filter(|layer| layer.len() == codes.len());
    Some(Keymap {
        layout: layout.map(str::to_owned),
        later: later.collect(),
        codes,
    })
}

/// A program's text with a space for each comment, nothing in its quotes, and no line that goes on
/// in the next one.
fn plain(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace("\\\n", "");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find(['/', '"', '\'']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (kept, taken) = if rest.starts_with("//") {
            (" ", rest.find('\n').unwrap_or(rest.len()))
        } else if let Some(comment) = rest.strip_prefix("/*") {
            let end = comment.find("*/");
            // Both signs are two characters.
            (" ", end.map_or(rest.len(), |end| end + 4))
        } else if rest.starts_with('/') {
            ("/", 1)
        } else {
            ("\"\"", quoted(rest))
        };
        out.push_str(kept);
        rest = &rest[taken..];
    }
    out.push_str(rest);
    out
}

/// How long the text in quotes is that `text` starts with. It ends with its line at the latest: an
/// apostrophe can be alone in an `#error`.
fn quoted(text: &str) -> usize {
    let quote = text.as_bytes()[0];
    let mut is_escaped = false;
    for (at, byte) in text.bytes().enumerate().skip(1) {
        match byte {
            b'\n' => return at,
            _ if is_escaped => is_escaped = false,
            b'\\' => is_escaped = true,
            _ if byte == quote => return at + 1,
            _ => {}
        }
    }
    text.len()
}

/// The name and the value of a `#define`, without the `#`. A macro with arguments has none.
fn define(directive: &str) -> Option<(&str, &str)> {
    let text = directive.trim_start().strip_prefix("define")?;
    let (name, value) = word(text.strip_prefix(char::is_whitespace)?.trim_start());
    let value = value.strip_prefix(char::is_whitespace)?.trim();
    let is_code = !name.is_empty() && (1..=LONGEST).contains(&value.len());
    is_code.then_some((name, value))
}

/// The name that a text starts with, and the rest.
fn word(text: &str) -> (&str, &str) {
    text.split_at(text.find(|c| !is_of_word(c)).unwrap_or(text.len()))
}

fn is_of_word(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// What is after the name, if there is a `keymaps[]` in this statement.
fn keymaps(statement: &str) -> Option<&str> {
    words(statement, "keymaps").find_map(|(name, rest)| {
        (name == "keymaps" && rest.trim_start().starts_with('[')).then_some(rest)
    })
}

/// The name of each `LAYOUT...( ... )` in a text, and what is after its first bracket.
fn layouts(text: &str) -> impl Iterator<Item = (&str, &str)> {
    words(text, "LAYOUT")
        .filter_map(|(name, rest)| Some((name, rest.trim_start().strip_prefix('(')?)))
}

/// The names in a text that start with `start`, each with what is after it.
fn words<'t>(text: &'t str, start: &str) -> impl Iterator<Item = (&'t str, &'t str)> {
    text.match_indices(start)
        .filter(|(at, _)| !text[..*at].ends_with(is_of_word))
        .map(|(at, _)| word(&text[at..]))
}

/// The function that a code calls, and its arguments: `LT` with `1` and `KC_SPC`.
pub(super) fn call(code: &str) -> Option<(&str, Vec<&str>)> {
    let (function, rest) = code.split_once('(')?;
    Some((function.trim_end(), arguments(rest)?))
}

/// What is between the commas up to the bracket that ends a call. `text` starts after the one that
/// opens it.
fn arguments(text: &str) -> Option<Vec<&str>> {
    let (mut open, mut start) = (0, 0);
    let mut arguments = Vec::new();
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'(' if open == DEEPEST => return None,
            b'(' => open += 1,
            b')' if open > 0 => open -= 1,
            b',' | b')' if open == 0 => {
                let argument = text[start..at].trim();
                start = at + 1;
                // There is nothing after a last comma.
                if !argument.is_empty() {
                    if argument.len() > LONGEST || arguments.len() == MOST_KEYS {
                        return None;
                    }
                    arguments.push(argument);
                }
                if byte == b')' {
                    return Some(arguments);
                }
            }
            _ => {}
        }
    }
    None
}

/// What a key does when it is tapped, whatever it does when it is held: `KC_SPC` for
/// `LT(1, KC_SPC)`, also under a name that the file gives to it.
fn tapped<'t>(mut code: &'t str, names: &Names<'t>) -> &'t str {
    let mut levels = 0;
    loop {
        if let Some(tap) = tap_of(code) {
            code = tap;
        } else if levels < LEVELS
            && let Some(value) = names.get(code)
        {
            code = value;
            levels += 1;
        } else {
            return code;
        }
    }
}

/// The code for a tap in one that is for a tap and for holding: `LT(1, k)`, `MT(MOD_LCTL, k)`,
/// `LCTL_T(k)`.
fn tap_of(code: &str) -> Option<&str> {
    let (function, arguments) = call(code)?;
    let is_both = matches!(function, "LT" | "MT") || function.ends_with("_T");
    arguments.last().copied().filter(|_| is_both)
}
