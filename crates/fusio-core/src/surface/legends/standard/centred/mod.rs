//! The standard legends of profiles with spherical tops: everything in the middle of the cap, and
//! words in capitals.
//!
//! The sizes are measured from photographs of SA caps. Three weights of the bundled face make up for
//! them, so that all strokes are about as thick, as those of real caps are. A face of the keyset's own
//! prints as it is.
//!
//! - `words`: modifiers, navigation, the F row and any text.
//! - `scripts`: with a script, the Latin legends move to the left and make room for it.

mod scripts;
mod words;

use kurbo::Vec2;

pub use self::scripts::KANA_BESIDE;
pub use self::words::literal_with_face;

use self::scripts::Scripts;
use super::enters::everywhere;
use super::latin::{
    ALTGR_LETTERS, INTERNATIONAL_NUMBER_ROW, INTERNATIONAL_PUNCTUATION_KEYS, JIS_NUMBER_ROW,
    JIS_PUNCTUATION_KEYS, Key, KeySpec, LETTERS, NUMBER_ROW, PUNCTUATION_KEYS, Row,
};
use super::numpad::{self, DIGITS, DOUBLE_ZERO_SPACING, SIGNS};
use super::typeset::Type;
use super::{Forms, japanese};
use crate::profile::ProfileId;
use crate::schema::LegendOptions;
use crate::surface::Anchor;
use crate::surface::fonts::{BundledFont, FontError};
use crate::surface::legends::ModifierForm;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::model::{Content, Form, Item, Legend, LegendSet, Typeface};

/// How tall letters are, and the numpad's digits.
const LETTER: f64 = 5.9;
/// How tall each character of a key with two is.
const PAIR: f64 = 3.9;
/// How far the middles of the two are from that of the cap.
const PAIR_RISE: f64 = 2.7;
/// How tall words are.
const WORD: f64 = 2.62;
/// Less space between the letters of words: the bundled face is wider than the one on real caps.
pub const TRACKING: f64 = -0.15;

/// The weights of the bundled face for these sizes. Letters that share the cap are smaller, and have
/// that of the pairs.
const LETTER_WEIGHT: u16 = 400;
const PAIR_WEIGHT: u16 = 550;
pub const WORD_WEIGHT: u16 = 700;

/// Where a legend is that shares the cap with another: how far its middle is from that of the cap,
/// to the left or the right.
const COLUMN: f64 = 2.6;
/// How tall a letter is at the back left, and how far its middle is behind that of the cap.
const LETTER_BESIDE: (f64, f64) = (4.4, 2.3);
/// How tall each of two characters at the left is.
const PAIR_BESIDE: f64 = 3.5;

/// The bundled face at a weight.
pub fn bundled(weight: u16) -> Typeface {
    Typeface {
        weight: Some(weight),
        ..BundledFont::FusioGorton.into()
    }
}

/// The Latin face at the sizes it is used in.
struct Faces<'a> {
    letters: Type<'a>,
    pairs: Type<'a>,
    words: Type<'a>,
}

impl<'a> Faces<'a> {
    fn new(context: &'a LegendContext, profile: ProfileId) -> Result<Self, FontError> {
        let face = |weight| Type::latin(context, profile, bundled(weight));
        Ok(Self {
            letters: face(LETTER_WEIGHT)?,
            pairs: face(PAIR_WEIGHT)?,
            words: face(WORD_WEIGHT)?,
        })
    }

    /// The same at the size of a character's height.
    const fn for_cap(&self, cap: f64) -> &Type<'a> {
        if cap > PAIR {
            &self.letters
        } else {
            &self.pairs
        }
    }
}

/// Typeset a dynamic [`KeySpec`] in centred spherical style.
pub fn typeset_key(
    spec: KeySpec,
    context: &LegendContext,
    profile: ProfileId,
) -> Result<Legend, FontError> {
    let faces = Faces::new(context, profile)?;
    let form = match spec {
        KeySpec::Letter(ch) => letter(&faces.letters, ch).into(),
        KeySpec::LetterAltGr { letter, altgr } => Form::new([
            letter_beside(&faces.pairs, letter),
            at_right(sign(&faces.pairs, altgr, PAIR_BESIDE), -PAIR_RISE),
        ]),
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
            Form::new(pair(&faces.pairs, &key, row == Row::Number))
        }
    };
    Ok(everywhere(form))
}

/// The standard legends as a kit prints them.
pub fn print(
    options: &LegendOptions,
    forms: &Forms,
    context: &LegendContext,
    profile: ProfileId,
) -> Result<LegendSet, FontError> {
    let faces = Faces::new(context, profile)?;
    let scripts = Scripts::new(options, &faces)?;
    let mut set = LegendSet::new();
    let mut insert = |id: &str, form: Form| set.insert(id.to_owned(), everywhere(form));
    for character in LETTERS.chars() {
        let id = character.to_string();
        let form = scripts
            .on_letter(&id, character)
            .unwrap_or_else(|| letter(&faces.letters, character).into());
        insert(&id, form);
    }
    for (id, character, altgr) in ALTGR_LETTERS {
        let items = [
            letter_beside(&faces.pairs, character),
            at_right(sign(&faces.pairs, altgr, PAIR_BESIDE), -PAIR_RISE),
        ];
        insert(id, Form::new(items));
    }
    for (is_r1, keys) in [
        (true, NUMBER_ROW),
        (true, JIS_NUMBER_ROW),
        (true, INTERNATIONAL_NUMBER_ROW),
        (false, PUNCTUATION_KEYS),
        (false, JIS_PUNCTUATION_KEYS),
        (false, INTERNATIONAL_PUNCTUATION_KEYS),
    ] {
        for key in keys {
            let form = scripts
                .on_pair(key)
                .unwrap_or_else(|| Form::new(pair(&faces.pairs, key, is_r1)));
            insert(key.id, form);
        }
    }
    add_numpad(&mut insert, &faces);
    words::add(&mut set, &faces.words, |word| forms.of(word.id));
    let caps = in_middle(&faces.words, "CAPS", WORD);
    japanese::add_centred(&mut set, &faces.words, caps)?;
    if forms.of("Caps Lock") != ModifierForm::Text {
        set.insert(japanese::CAPS_LOCK.to_owned(), set["Caps Lock"].clone());
    }
    scripts.add_keys(&mut set, options);
    Ok(set)
}

fn add_numpad(insert: &mut impl FnMut(&str, Form) -> Option<Legend>, faces: &Faces) {
    for digits in DIGITS {
        let spacing = if digits == "00" {
            DOUBLE_ZERO_SPACING
        } else {
            0.0
        };
        let item = in_middle(&faces.letters, digits, LETTER);
        insert(&format!("Num {digits}"), Form::from(item).spacing(spacing));
    }
    for id in SIGNS {
        // A slash, as real SA caps have it.
        let printed = if id == '/' { '/' } else { numpad::printed(id) };
        let (cap, by_ink) = match id {
            '/' => (PAIR, false),
            '.' | ',' => (LETTER, true),
            _ => (LETTER, false),
        };
        let mut item = sign(faces.for_cap(cap), printed, cap);
        if by_ink {
            item.offset.y = ink_drop(faces.for_cap(cap), printed, cap);
        }
        insert(&format!("Num {id}"), item.into());
    }
}

// ---------------------------------------------------------------------------- what is printed

/// Text in the middle of the cap, whose capitals are this tall.
fn in_middle(face: &Type, text: impl Into<String>, cap: f64) -> Item {
    face.item(text, cap).at(Anchor::Middle)
}

/// How far down a character has to go for its ink to be where the capitals' middle is.
fn ink_drop(face: &Type, character: char, cap: f64) -> f64 {
    let ink = face.ink(&character.to_string(), face.size(cap), 0.0);
    -cap / 2.0 - ink.center().y
}

/// A letter in the middle. One with an accent is centred as a whole.
fn letter(face: &Type, character: char) -> Item {
    letter_of(face, character, LETTER)
}

fn letter_of(face: &Type, character: char, cap: f64) -> Item {
    /// How much taller than a capital a letter with an accent is, at the least.
    const ACCENTED: f64 = 1.1;
    let height = face
        .ink(&character.to_string(), face.size(cap), 0.0)
        .height();
    let mut item = in_middle(face, character, cap);
    if height > ACCENTED * cap {
        item.offset.y = ink_drop(face, character, cap);
    }
    item
}

/// A digit or a sign in the middle. One that is taller than a capital, such as a bracket, is made as
/// tall as that. An underscore is half way up.
fn sign(face: &Type, character: char, cap: f64) -> Item {
    /// Round characters reach a little over the others.
    const ROUND: f64 = 1.05;
    let height = face
        .ink(&character.to_string(), face.size(cap), 0.0)
        .height();
    let is_tall = height > ROUND * cap;
    let cap = if is_tall { cap * cap / height } else { cap };
    let mut item = in_middle(face, character, cap);
    if is_tall || character == '_' {
        item.offset.y = ink_drop(face, character, cap);
    }
    item
}

/// Something this far behind the middle of the cap.
fn up(item: Item, by: f64) -> Item {
    let offset = item.offset - Vec2::new(0.0, by);
    Item { offset, ..item }
}

/// Something in the left column, this far behind the middle.
fn at_left(item: Item, by: f64) -> Item {
    let offset = item.offset - Vec2::new(COLUMN, 0.0);
    up(Item { offset, ..item }, by)
}

/// Something in the right column, this far behind the middle.
fn at_right(item: Item, by: f64) -> Item {
    let offset = item.offset + Vec2::new(COLUMN, 0.0);
    up(Item { offset, ..item }, by)
}

/// A letter at the back left.
fn letter_beside(face: &Type, character: char) -> Item {
    let (cap, rise) = LETTER_BESIDE;
    at_left(letter_of(face, character, cap), rise)
}

/// Keep a lower character's descender inside SA R1's shorter dish without shifting R3/R4
/// punctuation keys or overestimating shrunk tall glyphs.
fn clamp_r1_bottom(face: &Type, item: &mut Item) {
    const MAX_BOTTOM: f64 = 5.50;
    let Content::Text(text) = &item.content else {
        return;
    };
    let cap = face.cap(text.size);
    let ink = face.ink(&text.text, text.size, 0.0);
    let bottom = cap / 2.0 + item.offset.y + ink.y1;
    if bottom > MAX_BOTTOM {
        item.offset.y -= bottom - MAX_BOTTOM;
    }
}

/// A key's character under its shifted one, in the middle, or at the left of the one for `AltGr`.
fn pair(face: &Type, key: &Key, is_r1: bool) -> Vec<Item> {
    if key.altgr.is_some() {
        return pair_beside_in(face, key, is_r1);
    }
    let Some(shifted) = key.shifted else {
        return vec![sign(face, key.character, PAIR)];
    };
    let mut lower = up(sign(face, key.character, PAIR), -PAIR_RISE);
    if is_r1 {
        clamp_r1_bottom(face, &mut lower);
    }
    vec![up(sign(face, shifted, PAIR), PAIR_RISE), lower]
}

/// The same in the left column, and the one for `AltGr` at the front right.
fn pair_beside(face: &Type, key: &Key) -> Vec<Item> {
    pair_beside_in(face, key, Row::of(key.id) == Row::Number)
}

fn pair_beside_in(face: &Type, key: &Key, is_r1: bool) -> Vec<Item> {
    let shifted = key
        .shifted
        .map(|shifted| at_left(sign(face, shifted, PAIR_BESIDE), PAIR_RISE));
    let mut character = at_left(sign(face, key.character, PAIR_BESIDE), -PAIR_RISE);
    let mut altgr = key
        .altgr
        .map(|altgr| at_right(sign(face, altgr, PAIR_BESIDE), -PAIR_RISE));
    if is_r1 {
        clamp_r1_bottom(face, &mut character);
        if let Some(altgr) = &mut altgr {
            clamp_r1_bottom(face, altgr);
        }
    }
    shifted
        .into_iter()
        .chain([character])
        .chain(altgr)
        .collect()
}
