//! The names of the standard legends, for people and agents to choose from.

use super::latin::{self, Key};
use super::numpad::{self, DIGITS, SIGNS};
use super::words::{ARROWS, WORDS, function_keys};
use super::{ALIASES, BLANK, KEY, TEXT, hangul, japanese};

/// A standard legend's name, and what it prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendName {
    pub name: String,
    pub description: String,
}

/// Every standard legend a kit's keys can name, group by group.
#[must_use]
pub fn names() -> Vec<LegendName> {
    let mut names = Vec::new();
    let mut add = |name: &str, description: String| {
        names.push(LegendName {
            name: name.to_owned(),
            description,
        });
    };
    for letter in latin::LETTERS.chars() {
        add(&letter.to_string(), format!("The letter {letter}."));
    }
    let mut keys = |group: &str, keys: &[&[Key]]| {
        for key in keys.iter().copied().flatten() {
            add(key.id, format!("{group}: {}", characters(key)));
        }
    };
    keys("Number row", &[latin::NUMBER_ROW]);
    keys("Punctuation", &[latin::PUNCTUATION_KEYS]);
    keys(
        "International ISO layouts",
        &[
            latin::INTERNATIONAL_NUMBER_ROW,
            latin::INTERNATIONAL_PUNCTUATION_KEYS,
        ],
    );
    keys(
        "Japanese layouts",
        &[latin::JIS_NUMBER_ROW, latin::JIS_PUNCTUATION_KEYS],
    );
    for (name, letter, altgr) in latin::ALTGR_LETTERS {
        add(name, format!("The letter {letter}, {altgr} with AltGr."));
    }
    for word in WORDS {
        let printed = word.short.replace('\n', " over ");
        let long = word.long.map(|long| format!(", {long} on wider caps"));
        let icon = word.icon.map(|_| ", or its icon");
        let (long, icon) = (long.unwrap_or_default(), icon.unwrap_or_default());
        add(word.id, format!("The word {printed}{long}{icon}."));
    }
    for name in function_keys() {
        add(&name, format!("Function key {name}."));
    }
    for (name, ..) in ARROWS {
        add(name, format!("An arrow {}.", name.to_lowercase()));
    }
    for digits in DIGITS {
        add(&format!("Num {digits}"), format!("Numpad: {digits}"));
    }
    for sign in SIGNS {
        let printed = numpad::printed(sign);
        let on_sa = if sign == '/' { ", / on SA caps" } else { "" };
        add(&format!("Num {sign}"), format!("Numpad: {printed}{on_sa}"));
    }
    for (name, word, meaning) in japanese::WORDS {
        let word = word.replace('\n', " over ");
        add(name, format!("Japanese layouts: {word} ({meaning})."));
    }
    add(
        japanese::CAPS_LOCK,
        "Japanese layouts: Caps over 英数.".to_owned(),
    );
    add(
        japanese::ZENKAKU,
        "Japanese layouts: 半/全 (half or full width).".to_owned(),
    );
    for (name, words, own) in hangul::LANGUAGE_KEYS {
        let description = format!("With the hangul script only: {} over {own}.", words[0]);
        add(name, description);
    }
    for name in BLANK {
        add(name, "Nothing.".to_owned());
    }
    for (name, id) in ALIASES {
        add(name, format!("The same as {id}."));
    }
    names
}

/// The standard legend that this one is another name of, or else the legend itself: `Enter` for
/// `Return` and for `text:Enter`, `7 / {` for `key:7 / {` and `key:num:7 / {`.
#[must_use]
pub fn own_name(id: &str) -> &str {
    let id = if let Some(rest) = id.strip_prefix(KEY) {
        rest.strip_prefix("num:")
            .or_else(|| rest.strip_prefix("punct:"))
            .unwrap_or(rest)
    } else {
        id.strip_prefix(TEXT).unwrap_or(id)
    };
    let alias = ALIASES.iter().find(|(alias, _)| *alias == id);
    alias.map_or(id, |(_, id)| id)
}

/// Whether a legend, by its [own name](own_name), is a sign that its key types, a function key, an
/// arrow or a key of a numpad. The others are words for what a key does, or a keyset's own. A
/// numpad's Enter is one of the words. A text is a sign too if it has one character on each line, such
/// as `/` over `7`.
#[must_use]
pub fn is_literal(id: &str) -> bool {
    const TABLES: [&[Key]; 6] = [
        latin::NUMBER_ROW,
        latin::PUNCTUATION_KEYS,
        latin::INTERNATIONAL_NUMBER_ROW,
        latin::INTERNATIONAL_PUNCTUATION_KEYS,
        latin::JIS_NUMBER_ROW,
        latin::JIS_PUNCTUATION_KEYS,
    ];
    let is_typed = |sign: char| {
        let is_latin = matches!(sign, '\u{a1}'..='\u{bf}' | '€');
        sign.is_alphanumeric() || sign.is_ascii_punctuation() || is_latin
    };
    let lines = || id.lines().map(str::trim);
    if !id.is_empty() && lines().all(|line| line.chars().count() == 1) {
        return lines().flat_map(str::chars).any(is_typed);
    }
    let is_on_numpad = |key: &str| {
        let mut signs = SIGNS.iter();
        DIGITS.contains(&key) || key == "Lock" || signs.any(|sign| key == sign.to_string())
    };
    TABLES.iter().copied().flatten().any(|key| key.id == id)
        || latin::ALTGR_LETTERS.iter().any(|(name, ..)| *name == id)
        || latin::parse_key_spec(id.strip_prefix(KEY).unwrap_or(id)).is_some()
        || ARROWS.iter().any(|(name, ..)| *name == id)
        || (id.starts_with('F') && function_keys().any(|name| name == id))
        || id.strip_prefix("Num ").is_some_and(is_on_numpad)
}

/// What a key prints: `/ over 7, { with AltGr`.
fn characters(key: &Key) -> String {
    let mut text = key.character.to_string();
    if let Some(shifted) = key.shifted {
        text = format!("{shifted} over {text}");
    }
    if let Some(altgr) = key.altgr {
        text = format!("{text}, {altgr} with AltGr");
    }
    text
}
