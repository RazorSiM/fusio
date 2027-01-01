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
/// Least distance from the back edge of the printed top to ink (matching Cyrillic `Ё` at 0.151 mm).
const LETTER_TOP_MARGIN: f64 = 0.151;
/// The shifted characters that stand over the middle of the one under them, not over its left edge.
const CENTRED: [(char, char); 2] = [('+', '='), ('°', '^')];

/// The letters, each with its own name.
pub const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÜÅÆØÑÇÐÞÓŐÚÉÁŰÍĞŞİ";

/// Letter keys that print an `AltGr` character: their name, the letter, the character.
pub const ALTGR_LETTERS: [(&str, char, char); 13] = [
    ("Q @", 'Q', '@'),
    ("E €", 'E', '€'),
    ("M µ", 'M', 'µ'),
    ("Ç }", 'Ç', '}'),
    ("A Ą", 'A', 'Ą'),
    ("C Ć", 'C', 'Ć'),
    ("E Ę", 'E', 'Ę'),
    ("L Ł", 'L', 'Ł'),
    ("N Ń", 'N', 'Ń'),
    ("O Ó", 'O', 'Ó'),
    ("S Ś", 'S', 'Ś'),
    ("X Ź", 'X', 'Ź'),
    ("Z Ż", 'Z', 'Ż'),
];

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

const fn single(id: &'static str, character: char) -> Key {
    Key {
        id,
        shifted: None,
        character,
        altgr: None,
    }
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

/// European and international number-row keys, named by what they print: the character, its
/// shifted one, and `AltGr`'s.
pub const INTERNATIONAL_NUMBER_ROW: &[Key] = &[
    // German and Nordic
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
    // UK
    triple("` ¬ ¦", '¬', '`', '¦'),
    pair("2 \"", '"', '2'),
    pair("3 £", '£', '3'),
    triple("4 $ €", '$', '4', '€'),
    // French AZERTY
    single("²", '²'),
    pair("& 1", '1', '&'),
    triple("é 2 ~", '2', 'é', '~'),
    triple("\" 3 #", '3', '"', '#'),
    triple("' 4 {", '4', '\'', '{'),
    triple("( 5 [", '5', '(', '['),
    triple("- 6 |", '6', '-', '|'),
    triple("è 7 `", '7', 'è', '`'),
    triple("_ 8 \\", '8', '_', '\\'),
    triple("ç 9 ^", '9', 'ç', '^'),
    triple("à 0 @", '0', 'à', '@'),
    triple(") ° ]", '°', ')', ']'),
    triple("= + }", '+', '=', '}'),
    // Italian, Spanish, Portuguese
    pair("\\ |", '|', '\\'),
    pair("7 /", '/', '7'),
    pair("8 (", '(', '8'),
    pair("9 )", ')', '9'),
    pair("0 =", '=', '0'),
    pair("' ?", '?', '\''),
    pair("ì ^", '^', 'ì'),
    triple("º ª \\", 'ª', 'º', '\\'),
    triple("1 ! |", '!', '1', '|'),
    triple("3 · #", '·', '3', '#'),
    triple("4 $ ~", '$', '4', '~'),
    triple("6 & ¬", '&', '6', '¬'),
    pair("¡ ¿", '¿', '¡'),
    triple("4 $ §", '$', '4', '§'),
    pair("« »", '»', '«'),
    // Swiss
    pair("§ °", '°', '§'),
    triple("1 + ¦", '+', '1', '¦'),
    triple("3 * #", '*', '3', '#'),
    pair("4 ç", 'ç', '4'),
    triple("7 / |", '/', '7', '|'),
    triple("8 ( ¢", '(', '8', '¢'),
    triple("' ? ´", '?', '\'', '´'),
    triple("^ ` ~", '`', '^', '~'),
    // Belgian AZERTY
    pair("² ³", '³', '²'),
    triple("& 1 |", '1', '&', '|'),
    triple("é 2 @", '2', 'é', '@'),
    pair("' 4", '4', '\''),
    pair("( 5", '5', '('),
    triple("§ 6 ^", '6', '§', '^'),
    pair("è 7", '7', 'è'),
    pair("! 8", '8', '!'),
    triple("ç 9 {", '9', 'ç', '{'),
    triple("à 0 }", '0', 'à', '}'),
    pair(") °", '°', ')'),
    // Dutch
    triple("@ § ¬", '§', '@', '¬'),
    triple("1 ! ¹", '!', '1', '¹'),
    triple("3 # ³", '#', '3', '³'),
    triple("4 $ ¼", '$', '4', '¼'),
    triple("5 % ½", '%', '5', '½'),
    triple("6 & ¾", '&', '6', '¾'),
    triple("7 _ £", '_', '7', '£'),
    triple("8 ( {", '(', '8', '{'),
    triple("9 ) }", ')', '9', '}'),
    pair("0 '", '\'', '0'),
    triple("/ ? \\", '?', '/', '\\'),
    triple("° ~ ¸", '~', '°', '¸'),
    // Czech
    pair("; °", '°', ';'),
    triple("+ 1 ~", '1', '+', '~'),
    triple("ě 2 ˇ", '2', 'ě', 'ˇ'),
    triple("š 3 ^", '3', 'š', '^'),
    triple("č 4 ˘", '4', 'č', '˘'),
    triple("ř 5 °", '5', 'ř', '°'),
    triple("ž 6 ˛", '6', 'ž', '˛'),
    triple("ý 7 `", '7', 'ý', '`'),
    triple("á 8 ˙", '8', 'á', '˙'),
    triple("í 9 ´", '9', 'í', '´'),
    triple("é 0 ˝", '0', 'é', '˝'),
    triple("= % ¨", '%', '=', '¨'),
    triple("´ ˇ ¸", 'ˇ', '´', '¸'),
    // Hungarian
    pair("0 §", '§', '0'),
    pair("1 '", '\'', '1'),
    pair("3 +", '+', '3'),
    pair("4 !", '!', '4'),
    pair("6 /", '/', '6'),
    pair("7 =", '=', '7'),
    // Icelandic
    pair("° ¨", '¨', '°'),
    // Turkish Q (5 % ½ is shared with Dutch above)
    pair("\" é", 'é', '"'),
    triple("2 ' £", '\'', '2', '£'),
    triple("3 ^ #", '^', '3', '#'),
    triple("4 + $", '+', '4', '$'),
    triple("* ? \\", '?', '*', '\\'),
    triple("- _ |", '_', '-', '|'),
];

pub const INTERNATIONAL_PUNCTUATION_KEYS: &[Key] = &[
    // German, Nordic, UK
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
    // French & Belgian AZERTY
    pair("^ ¨", '¨', '^'),
    triple("$ £ ¤", '£', '$', '¤'),
    pair("ù %", '%', 'ù'),
    pair("* µ", 'µ', '*'),
    pair(", ?", '?', ','),
    pair("; .", '.', ';'),
    pair(": /", '/', ':'),
    pair("! §", '§', '!'),
    triple("^ ¨ [", '¨', '^', '['),
    triple("$ * ]", '*', '$', ']'),
    triple("ù % ´", '%', 'ù', '´'),
    triple("µ £ `", '£', 'µ', '`'),
    triple("= + ~", '+', '=', '~'),
    // Italian, Spanish, Portuguese
    triple("è é [", 'é', 'è', '['),
    triple("+ * ]", '*', '+', ']'),
    triple("ò ç @", 'ç', 'ò', '@'),
    triple("à ° #", '°', 'à', '#'),
    pair("ù §", '§', 'ù'),
    triple("` ^ [", '^', '`', '['),
    triple("´ ¨ {", '¨', '´', '{'),
    triple("+ * ¨", '*', '+', '¨'),
    pair("º ª", 'ª', 'º'),
    pair("~ ^", '^', '~'),
    // Swiss
    triple("ü è [", 'è', 'ü', '['),
    triple("¨ ! ]", '!', '¨', ']'),
    pair("ö é", 'é', 'ö'),
    triple("ä à {", 'à', 'ä', '{'),
    triple("$ £ }", '£', '$', '}'),
    // Dutch
    pair("¨ ^", '^', '¨'),
    pair("* |", '|', '*'),
    pair("+ ±", '±', '+'),
    pair("] [", '[', ']'),
    pair("- =", '=', '-'),
    // Czech
    pair("ú /", '/', 'ú'),
    pair(") (", '(', ')'),
    pair("ů \"", '"', 'ů'),
    pair("§ !", '!', '§'),
    pair("¨ '", '\'', '¨'),
    // Icelandic
    pair("´ '", '\'', '´'),
    pair("+ *", '*', '+'),
];

/// A parsed dynamic `key:` legend specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySpec {
    /// A full-size single letter.
    Letter(char),
    /// A full-size letter with an `AltGr` character at the bottom right.
    LetterAltGr { letter: char, altgr: char },
    /// A stacked 1-, 2-, or 3-character keycap legend in number-row or punctuation style.
    Key {
        row: Row,
        shifted: Option<char>,
        character: char,
        altgr: Option<char>,
    },
}

/// Parse the text after `key:` into a [`KeySpec`].
///
/// Supports optional `num:` or `punct:` row hints, followed by 1 to 3 single-character tokens
/// separated by spaces:
/// - `<base>` (full-size letter when `<base>` is alphabetic and no row hint is given, otherwise a
///   single unshifted character)
/// - `<base> <shifted>` (stacked pair; or letter + `AltGr` when `<base>` is uppercase and no row
///   hint is given)
/// - `<base> <shifted> <altgr>` (stacked pair with `AltGr` at the bottom right)
#[must_use]
pub fn parse_key_spec(spec: &str) -> Option<KeySpec> {
    let (forced_row, rest) = if let Some(rest) = spec.strip_prefix("num:") {
        (Some(Row::Number), rest)
    } else if let Some(rest) = spec.strip_prefix("punct:") {
        (Some(Row::Punctuation), rest)
    } else {
        (None, spec)
    };
    let tokens: Vec<&str> = rest.split(' ').collect();
    if tokens.is_empty() || tokens.len() > 3 {
        return None;
    }
    let mut chars = Vec::with_capacity(tokens.len());
    for token in tokens {
        let mut iter = token.chars();
        let ch = iter.next()?;
        if iter.next().is_some() || ch.is_control() || ch.is_whitespace() {
            return None;
        }
        chars.push(ch);
    }
    let auto_row = |base: char, shifted: Option<char>| {
        if base.is_ascii_digit() || shifted.is_some_and(|c| c.is_ascii_digit()) {
            Row::Number
        } else {
            Row::Punctuation
        }
    };
    match chars.as_slice() {
        [ch] => {
            if forced_row.is_none() && ch.is_alphabetic() {
                Some(KeySpec::Letter(*ch))
            } else {
                Some(KeySpec::Key {
                    row: forced_row.unwrap_or_else(|| auto_row(*ch, None)),
                    shifted: None,
                    character: *ch,
                    altgr: None,
                })
            }
        }
        [base, second] => {
            if forced_row.is_none() && base.is_uppercase() {
                Some(KeySpec::LetterAltGr {
                    letter: *base,
                    altgr: *second,
                })
            } else {
                Some(KeySpec::Key {
                    row: forced_row.unwrap_or_else(|| auto_row(*base, Some(*second))),
                    shifted: Some(*second),
                    character: *base,
                    altgr: None,
                })
            }
        }
        [base, shifted, altgr] => Some(KeySpec::Key {
            row: forced_row.unwrap_or_else(|| auto_row(*base, Some(*shifted))),
            shifted: Some(*shifted),
            character: *base,
            altgr: Some(*altgr),
        }),
        _ => None,
    }
}

/// Typeset a dynamic [`KeySpec`] in Cherry corner-aligned style.
#[must_use]
pub fn typeset_key(latin: &Type, spec: KeySpec) -> Legend {
    match spec {
        KeySpec::Letter(ch) => letter(latin, ch).into(),
        KeySpec::LetterAltGr { letter, altgr } => altgr_letter(latin, letter, altgr).into(),
        KeySpec::Key {
            row,
            shifted,
            character,
            altgr,
        } => {
            let key = Key {
                id: "",
                shifted,
                character,
                altgr,
            };
            let form = match row {
                Row::Number => digit(latin, &key),
                Row::Punctuation | Row::Letter => punctuation(latin, &key),
            };
            wider(form)
        }
    }
}

fn altgr_letter(latin: &Type, character: char, altgr: char) -> Form {
    let mut form = letter(latin, character);
    form.items.push(
        latin
            .item(altgr, ALTGR_LETTER)
            .at(Anchor::TopRight)
            .inset(ALTGR_LETTER_INSET, DEFAULT_INSET.y + ALTGR_LETTER_DROP),
    );
    form
}

/// Add every letter, digit and punctuation key to a set.
pub fn add(set: &mut LegendSet, latin: &Type) {
    for character in LETTERS.chars() {
        set.insert(character.to_string(), letter(latin, character).into());
    }
    for (id, character, altgr) in ALTGR_LETTERS {
        set.insert(id.to_owned(), altgr_letter(latin, character, altgr).into());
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

/// A character printed as a letter. Tall accents are nudged down so ink stays clear of the back edge.
pub fn letter(latin: &Type, character: impl Into<String>) -> Form {
    let text = character.into();
    let mut item = latin.item(text.clone(), LETTER);
    let top = LETTER_BASELINE + latin.ink(&text, latin.size(LETTER), 0.0).y0;
    if top < LETTER_TOP_MARGIN {
        item.offset.y += LETTER_TOP_MARGIN - top;
    }
    item.into()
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
    let mut items = stack(
        latin,
        key,
        DIGIT_INSET.1,
        (shifted, 0.0),
        (DIGIT, DIGIT_DROP),
    );
    items.extend(key.altgr.map(|altgr| {
        let altgr = latin.item(altgr, DIGIT).at(Anchor::TopCentre);
        altgr.offset(ALTGR_DIGIT_SHIFT, DIGIT_DROP)
    }));
    Form::new(items).inset(DIGIT_INSET.0, DIGIT_INSET.1)
}

/// A punctuation key.
fn punctuation(latin: &Type, key: &Key) -> Form {
    let top = if key.shifted == Some('"') && key.character == '\'' {
        QUOTE_DROP
    } else {
        0.0
    };
    let (upper, lower) = ((PUNCTUATION, top), (PUNCTUATION, top + PUNCTUATION_DROP));
    let mut items = stack(latin, key, DEFAULT_INSET.y, upper, lower);
    items.extend(key.altgr.map(|altgr| {
        let altgr = latin.item(altgr, PUNCTUATION).at(Anchor::TopRight);
        altgr.offset(DEFAULT_INSET.x - ALTGR_PUNCTUATION_INSET, PUNCTUATION_DROP)
    }));
    Form::new(items)
}

/// A key's character under its shifted one, each with its capital height and how far down it is.
/// Their ink starts at one line, or for a [`CENTRED`] pair has one middle.
fn stack(latin: &Type, key: &Key, inset_y: f64, upper: (f64, f64), lower: (f64, f64)) -> Vec<Item> {
    let item = |character, (cap, down)| latin.item(character, cap).offset(0.0, down);
    let low = item(key.character, lower);
    let Some(shifted) = key.shifted else {
        return vec![low];
    };
    let mut items = vec![item(shifted, upper), low];
    // For dynamic `key:` legends, keep tall accented shifted glyphs clear of the back edge
    // without overlapping the lower character or pushing it past the front edge.
    if key.id.is_empty() {
        let shifted_ink = latin.ink(&shifted.to_string(), latin.size(upper.0), 0.0);
        let top = inset_y + items[0].offset.y + upper.0 + shifted_ink.y0;
        if top < LETTER_TOP_MARGIN {
            const MIN_GAP: f64 = 0.25;
            const STACK_MAX_BOTTOM: f64 = 13.30;
            items[0].offset.y += LETTER_TOP_MARGIN - top;
            let shifted_bottom = inset_y + items[0].offset.y + upper.0 + shifted_ink.y1;
            let lower_ink = latin.ink(&key.character.to_string(), latin.size(lower.0), 0.0);
            let lower_top = inset_y + items[1].offset.y + lower.0 + lower_ink.y0;
            if shifted_bottom + MIN_GAP > lower_top {
                let push = shifted_bottom + MIN_GAP - lower_top;
                let lower_bottom = inset_y + items[1].offset.y + lower.0 + lower_ink.y1;
                let max_push = (STACK_MAX_BOTTOM - lower_bottom).max(0.0);
                items[1].offset.y += push.min(max_push);
            }
        }
    }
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
