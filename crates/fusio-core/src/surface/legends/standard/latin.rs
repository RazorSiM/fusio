//! Letters, digits and punctuation, with the keys that ISO, Japanese, German and Nordic layouts
//! add.

use super::numbers::{
    DIGIT, DIGIT_DROP, DIGIT_INSET, LETTER, LETTER_BASELINE, PUNCTUATION, PUNCTUATION_DROP, WIDE,
    WIDE_INSET,
};
use super::typeset::Type;
use crate::surface::Anchor;
use crate::surface::legends::model::{DEFAULT_INSET, Form, Item, Legend, LegendSet};

/// A letter key's `AltGr` character.
const ALTGR_LETTER: f64 = 4.30;
/// How far its ink is from the right edge.
const ALTGR_LETTER_INSET: f64 = 0.75;
/// Its capital line below the letter's.
const ALTGR_LETTER_DROP: f64 = 6.74;
/// How far a punctuation key's `AltGr` character is from the right edge.
const ALTGR_PUNCTUATION_INSET: f64 = 1.60;
/// How far right of the middle the number row's `AltGr` characters are centred.
const ALTGR_DIGIT_SHIFT: f64 = 2.85;
/// How much lower the quotation marks of the quote key hang than other shifted characters.
const QUOTE_DROP: f64 = 2.90;
/// The shifted characters that stand over the middle of the one under them, not over its left edge.
const CENTRED: [(char, char); 2] = [('+', '='), ('°', '^')];

/// The letters, each with its own name.
pub const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÜÅÆØÑÇ";

/// Letter keys that print an `AltGr` character: their name, the letter, the character.
pub const ALTGR_LETTERS: [(&str, char, char); 3] =
    [("Q @", 'Q', '@'), ("E €", 'E', '€'), ("M µ", 'M', 'µ')];

/// Which row a key's characters are set for: the number row's are smaller and stand lower.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Number,
    Punctuation,
    Letter,
}

impl Row {
    /// The row of a key that ANSI, ISO or Japanese layouts have.
    pub fn of(id: &str) -> Self {
        let has = |keys: &[Key]| keys.iter().any(|key| key.id == id);
        if has(NUMBER_ROW) || has(JIS_NUMBER_ROW) {
            Self::Number
        } else if has(PUNCTUATION_KEYS) || has(JIS_PUNCTUATION_KEYS) {
            Self::Punctuation
        } else {
            Self::Letter
        }
    }

    /// The baseline of the character at a key's top.
    pub const fn upper_baseline(self) -> f64 {
        match self {
            Self::Number => DIGIT_INSET.1 + DIGIT,
            Self::Punctuation => DEFAULT_INSET.y + PUNCTUATION,
            Self::Letter => LETTER_BASELINE,
        }
    }
}

/// A key that prints a character over another, and maybe one for `AltGr` beside the lower one.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub id: &'static str,
    pub shifted: Option<char>,
    pub character: char,
    pub altgr: Option<char>,
}

const fn pair(id: &'static str, shifted: char, character: char) -> Key {
    Key {
        id,
        shifted: Some(shifted),
        character,
        altgr: None,
    }
}

const fn triple(id: &'static str, shifted: char, character: char, altgr: char) -> Key {
    Key {
        altgr: Some(altgr),
        ..pair(id, shifted, character)
    }
}

pub const NUMBER_ROW: &[Key] = &[
    pair("`", '~', '`'),
    pair("1", '!', '1'),
    pair("2", '@', '2'),
    pair("3", '#', '3'),
    pair("4", '$', '4'),
    pair("5", '%', '5'),
    pair("6", '^', '6'),
    pair("7", '&', '7'),
    pair("8", '*', '8'),
    pair("9", '(', '9'),
    pair("0", ')', '0'),
    pair("-", '_', '-'),
    pair("=", '+', '='),
];

/// ANSI's, and ISO's keys beside the left Shift and beside Enter.
pub const PUNCTUATION_KEYS: &[Key] = &[
    pair("[", '{', '['),
    pair("]", '}', ']'),
    pair("\\", '|', '\\'),
    pair(";", ':', ';'),
    pair("'", '"', '\''),
    pair(",", '<', ','),
    pair(".", '>', '.'),
    pair("/", '?', '/'),
    pair("ISO \\", '|', '\\'),
    pair("ISO #", '~', '#'),
];

/// The keys that print otherwise on Japanese layouts.
pub const JIS_NUMBER_ROW: &[Key] = &[
    pair("JIS 2", '"', '2'),
    pair("JIS 6", '&', '6'),
    pair("JIS 7", '\'', '7'),
    pair("JIS 8", '(', '8'),
    pair("JIS 9", ')', '9'),
    Key {
        id: "JIS 0",
        shifted: None,
        character: '0',
        altgr: None,
    },
    pair("JIS -", '=', '-'),
    pair("JIS ^", '~', '^'),
    pair("JIS ¥", '|', '¥'),
];

pub const JIS_PUNCTUATION_KEYS: &[Key] = &[
    pair("JIS @", '`', '@'),
    pair("JIS [", '{', '['),
    pair("JIS ;", '+', ';'),
    pair("JIS :", '*', ':'),
    pair("JIS ]", '}', ']'),
    pair("JIS \\", '_', '\\'),
];

/// German and Nordic keys, named by what they print: the character, its shifted one, `AltGr`'s.
pub const INTERNATIONAL_NUMBER_ROW: &[Key] = &[
    pair("^ °", '°', '^'),
    pair("§ ½", '½', '§'),
    pair("½ §", '§', '½'),
    pair("| §", '§', '|'),
    triple("2 \" ²", '"', '2', '²'),
    triple("2 \" @", '"', '2', '@'),
    triple("3 § ³", '§', '3', '³'),
    triple("3 # £", '#', '3', '£'),
    pair("4 $", '$', '4'),
    triple("4 ¤ $", '¤', '4', '$'),
    pair("5 %", '%', '5'),
    triple("5 % €", '%', '5', '€'),
    pair("6 &", '&', '6'),
    triple("7 / {", '/', '7', '{'),
    triple("8 ( [", '(', '8', '['),
    triple("9 ) ]", ')', '9', ']'),
    triple("0 = }", '=', '0', '}'),
    triple("ß ? \\", '?', 'ß', '\\'),
    triple("+ ? \\", '?', '+', '\\'),
    pair("+ ?", '?', '+'),
    pair("´ `", '`', '´'),
    triple("´ ` |", '`', '´', '|'),
    triple("\\ ` ´", '`', '\\', '´'),
];

pub const INTERNATIONAL_PUNCTUATION_KEYS: &[Key] = &[
    triple("+ * ~", '*', '+', '~'),
    triple("¨ ^ ~", '^', '¨', '~'),
    pair("# '", '\'', '#'),
    pair("' *", '*', '\''),
    pair("' @", '@', '\''),
    pair("< >", '>', '<'),
    triple("< > |", '>', '<', '|'),
    triple("< > \\", '>', '<', '\\'),
    pair(", ;", ';', ','),
    pair(". :", ':', '.'),
    pair("- _", '_', '-'),
];

/// Add every letter, digit and punctuation key to a set.
pub fn add(set: &mut LegendSet, latin: &Type) {
    for character in LETTERS.chars() {
        set.insert(character.to_string(), letter(latin, character).into());
    }
    for (id, character, altgr) in ALTGR_LETTERS {
        let mut form = letter(latin, character);
        form.items.push(
            latin
                .item(altgr, ALTGR_LETTER)
                .at(Anchor::TopRight)
                .inset(ALTGR_LETTER_INSET, DEFAULT_INSET.y + ALTGR_LETTER_DROP),
        );
        set.insert(id.to_owned(), form.into());
    }
    for key in [NUMBER_ROW, JIS_NUMBER_ROW, INTERNATIONAL_NUMBER_ROW].concat() {
        set.insert(key.id.to_owned(), wider(digit(latin, &key)));
    }
    let punctuation = [
        PUNCTUATION_KEYS,
        JIS_PUNCTUATION_KEYS,
        INTERNATIONAL_PUNCTUATION_KEYS,
    ];
    for key in punctuation.concat() {
        set.insert(key.id.to_owned(), wider(self::punctuation(latin, &key)));
    }
}

/// A character printed as a letter.
pub fn letter(latin: &Type, character: impl Into<String>) -> Form {
    latin.item(character, LETTER).into()
}

/// A form that stands further from the left edge on wide caps.
pub fn wider(form: Form) -> Legend {
    let wide = form.clone().inset(WIDE_INSET, form.inset.y);
    Legend::from(form).wide(WIDE, wide)
}

/// A key of the number row.
fn digit(latin: &Type, key: &Key) -> Form {
    // A question mark is as large as a letter: it would be the smallest character of the row.
    let shifted = if key.shifted == Some('?') {
        LETTER
    } else {
        DIGIT
    };
    let mut items = stack(latin, key, (shifted, 0.0), (DIGIT, DIGIT_DROP));
    items.extend(key.altgr.map(|altgr| {
        let altgr = latin.item(altgr, DIGIT).at(Anchor::TopCentre);
        altgr.offset(ALTGR_DIGIT_SHIFT, DIGIT_DROP)
    }));
    Form::new(items).inset(DIGIT_INSET.0, DIGIT_INSET.1)
}

/// A punctuation key.
fn punctuation(latin: &Type, key: &Key) -> Form {
    let top = if key.shifted == Some('"') {
        QUOTE_DROP
    } else {
        0.0
    };
    let (upper, lower) = ((PUNCTUATION, top), (PUNCTUATION, top + PUNCTUATION_DROP));
    let mut items = stack(latin, key, upper, lower);
    items.extend(key.altgr.map(|altgr| {
        let altgr = latin.item(altgr, PUNCTUATION).at(Anchor::TopRight);
        altgr.offset(DEFAULT_INSET.x - ALTGR_PUNCTUATION_INSET, PUNCTUATION_DROP)
    }));
    Form::new(items)
}

/// A key's character under its shifted one, each with its capital height and how far down it is.
/// Their ink starts at one line, or for a [`CENTRED`] pair has one middle.
fn stack(latin: &Type, key: &Key, upper: (f64, f64), lower: (f64, f64)) -> Vec<Item> {
    let item = |character, (cap, down)| latin.item(character, cap).offset(0.0, down);
    let low = item(key.character, lower);
    let Some(shifted) = key.shifted else {
        return vec![low];
    };
    let mut items = vec![item(shifted, upper), low];
    if CENTRED.contains(&(shifted, key.character)) {
        let width = |character: char, (cap, _)| {
            let ink = latin.ink(&character.to_string(), latin.size(cap), 0.0);
            ink.width()
        };
        let widths = [width(shifted, upper), width(key.character, lower)];
        let widest = widths[0].max(widths[1]);
        for (item, width) in items.iter_mut().zip(widths) {
            item.offset.x += (widest - width) / 2.0;
        }
    }
    items
}
