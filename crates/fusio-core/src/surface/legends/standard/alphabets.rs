//! Cyrillic and Greek, in the face of the Latin letters unless the keyset gives them another.

use super::add_sub;
use super::latin::{Row, letter};
use super::numbers::{DIGIT, DIGIT_BASELINE, LETTER, LETTER_BASELINE, PUNCTUATION, WIDE};
use super::typeset::Type;
use crate::surface::legends::Script;
use crate::surface::legends::model::{DEFAULT_INSET, Item, Legend, LegendSet};
use crate::surface::{Anchor, InkChannel};

/// A script with capitals like the Latin ones.
pub struct Alphabet {
    /// What each key prints below its Latin legend: a letter, or a sign that a Latin layout has
    /// elsewhere.
    keys: &'static [(&'static str, char)],
    /// The signs keys type with Shift where a Latin layout has others.
    shifted: &'static [(&'static str, char)],
    /// Keys left as they are, their letter being the same shape as the Latin one.
    alike: &'static str,
    /// Whether the letters stand under the Latin ones, not at their right.
    under: bool,
    /// How tall a lowercase letter is, of a capital.
    lowercase: f64,
}

/// The Russian layout.
const CYRILLIC: Alphabet = Alphabet {
    keys: &[
        ("`", 'Ё'),
        ("Q", 'Й'),
        ("W", 'Ц'),
        ("E", 'У'),
        ("R", 'К'),
        ("T", 'Е'),
        ("Y", 'Н'),
        ("U", 'Г'),
        ("I", 'Ш'),
        ("O", 'Щ'),
        ("P", 'З'),
        ("[", 'Х'),
        ("]", 'Ъ'),
        ("A", 'Ф'),
        ("S", 'Ы'),
        ("D", 'В'),
        ("F", 'А'),
        ("G", 'П'),
        ("H", 'Р'),
        ("J", 'О'),
        ("K", 'Л'),
        ("L", 'Д'),
        (";", 'Ж'),
        ("'", 'Э'),
        ("Z", 'Я'),
        ("X", 'Ч'),
        ("C", 'С'),
        ("V", 'М'),
        ("B", 'И'),
        ("N", 'Т'),
        ("M", 'Ь'),
        (",", 'Б'),
        (".", 'Ю'),
        ("/", '.'),
    ],
    shifted: &[
        ("2", '"'),
        ("3", '№'),
        ("4", ';'),
        ("6", ':'),
        ("7", '?'),
        ("/", ','),
        ("\\", '/'),
        ("ISO \\", '/'),
        ("ISO #", '/'),
    ],
    alike: "",
    under: false,
    lowercase: 1.0,
};

/// The Greek layout, under every letter.
const GREEK_FULL: Alphabet = Alphabet {
    keys: &[
        ("Q", ';'),
        ("W", 'ς'),
        ("E", 'Ε'),
        ("R", 'Ρ'),
        ("T", 'Τ'),
        ("Y", 'Υ'),
        ("U", 'Θ'),
        ("I", 'Ι'),
        ("O", 'Ο'),
        ("P", 'Π'),
        ("A", 'Α'),
        ("S", 'Σ'),
        ("D", 'Δ'),
        ("F", 'Φ'),
        ("G", 'Γ'),
        ("H", 'Η'),
        ("J", 'Ξ'),
        ("K", 'Κ'),
        ("L", 'Λ'),
        (";", '΄'),
        ("Z", 'Ζ'),
        ("X", 'Χ'),
        ("C", 'Ψ'),
        ("V", 'Ω'),
        ("B", 'Β'),
        ("N", 'Ν'),
        ("M", 'Μ'),
    ],
    shifted: &[("Q", ':'), (";", '¨')],
    alike: "",
    under: true,
    lowercase: 1.0,
};

/// The Greek layout, at the right of the letters that differ from the key's.
const GREEK: Alphabet = Alphabet {
    alike: "ETYIOAHKZXBNM",
    under: false,
    lowercase: 0.91,
    ..GREEK_FULL
};

/// How far ink at the right is from the right edge.
const INSET: f64 = 1.12;
/// The baseline of a letter at the right.
const BASELINE: f64 = 12.16;
/// The baseline of a letter under another: there is half a letter between them.
const BASELINE_UNDER: f64 = LETTER_BASELINE + 1.5 * LETTER;
/// How far from the back edge ink may reach. A longer tail lifts its letter.
const FLOOR: f64 = 13.47;
/// The key whose signs stay as close on wide caps as on narrow ones.
const TOGETHER: &str = "\\";

/// The alphabet that a script is, if it is one.
pub const fn of(script: Script) -> Option<&'static Alphabet> {
    match script {
        Script::Cyrillic => Some(&CYRILLIC),
        Script::Greek => Some(&GREEK),
        Script::GreekFull => Some(&GREEK_FULL),
        Script::Hiragana | Script::Katakana | Script::Hangul => None,
    }
}

fn find(keys: &[(&str, char)], id: &str) -> Option<char> {
    let key = keys.iter().find(|(key, _)| *key == id);
    key.map(|(_, character)| *character)
}

/// Print an alphabet on a set, beside the Latin letters or instead of them. The signs that are not
/// on their Latin keys are sublegends either way.
pub fn add(set: &mut LegendSet, latin: &Type, alphabet: &Alphabet, only: bool) {
    for &(key, character) in alphabet.keys {
        if alphabet.alike.contains(key) {
            continue;
        }
        if only && character.is_alphabetic() {
            set.insert(key.to_owned(), letter(latin, character).into());
        } else {
            add_sub(set, key, alphabet.lower(latin, Row::of(key), character));
        }
    }
    for &(key, character) in alphabet.shifted {
        let row = Row::of(key);
        let cap = if row == Row::Number {
            DIGIT
        } else {
            PUNCTUATION
        };
        let size = latin.size(cap);
        let text = latin.text(character, size);
        let baseline = row.upper_baseline();
        let item = |at, inset| {
            let text = text.clone();
            let item = latin.on_baseline(text, size, at, inset, baseline);
            item.ink(InkChannel::Sub)
        };
        let mut sub = Legend::from(item(Anchor::TopRight, INSET));
        if key == TOGETHER {
            let width = latin.ink(&text.text, size, 0.0).width();
            let left = latin.top_width(1.0) - INSET - width;
            sub = sub.wide(WIDE, item(Anchor::TopLeft, left));
        }
        add_sub(set, key, sub);
    }
}

impl Alphabet {
    /// The letter or sign that it has on a key, unless that is alike.
    pub fn on_key(&self, id: &str) -> Option<char> {
        let is_other = !self.alike.contains(id);
        find(self.keys, id).filter(|_| is_other)
    }

    /// The sign that it types with Shift on a key.
    pub fn shifted_on(&self, id: &str) -> Option<char> {
        find(self.shifted, id)
    }

    /// Every character rendered by this alphabet (excluding alike Latin keys).
    pub fn font_chars(&self, out: &mut std::collections::BTreeSet<char>) {
        for &(key, ch) in self.keys {
            if !self.alike.contains(key) {
                out.insert(ch);
            }
        }
        for &(_, ch) in self.shifted {
            out.insert(ch);
        }
    }

    /// The letter or sign below a key's Latin legend.
    fn lower(&self, latin: &Type, row: Row, character: char) -> Item {
        let is_letter = character.is_alphabetic();
        let mut size = latin.size(if is_letter { LETTER } else { PUNCTUATION });
        if character.is_lowercase() {
            let metrics = latin.face.metrics();
            size *= self.lowercase * metrics.cap / metrics.x_height;
        }
        let baseline = match row {
            Row::Number => DIGIT_BASELINE,
            _ if self.under => BASELINE_UNDER,
            _ => BASELINE,
        };
        let tail = latin.ink(&character.to_string(), size, 0.0).y1;
        let baseline = baseline.min(FLOOR - tail.max(0.0));
        let (at, inset) = if self.under && is_letter {
            (Anchor::TopLeft, DEFAULT_INSET.x)
        } else {
            (Anchor::TopRight, INSET)
        };
        latin
            .on_baseline(latin.text(character, size), size, at, inset, baseline)
            .ink(InkChannel::Sub)
    }
}
