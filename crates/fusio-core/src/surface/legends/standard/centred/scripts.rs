//! Scripts on spherical caps: at the front right, with the Latin legend at the back left, or alone in
//! the middle.
//!
//! With a script beside them all letters move, and all keys of the number row or of the punctuation
//! if the script has something on enough of them. So the keys of a row look alike.

use super::{
    Faces, Key, LETTER, PAIR_BESIDE, PAIR_RISE, TRACKING, WORD, at_left, at_right, in_middle,
    letter_beside, letter_of, pair_beside, sign, up,
};
use crate::schema::LegendOptions;
use crate::surface::fonts::{BundledFont, FontError};
use crate::surface::icons::{BuiltinIcon, DOTTED_BOX, DOTTED_CELL};
use crate::surface::legends::model::{Form, IconItem, Item, LegendSet, Typeface};
use crate::surface::legends::standard::alphabets::{self, Alphabet};
use crate::surface::legends::standard::enters::everywhere;
use crate::surface::legends::standard::latin::{NUMBER_ROW, PUNCTUATION_KEYS, Row};
use crate::surface::legends::standard::numpad::DIGITS;
use crate::surface::legends::standard::typeset::Type;
use crate::surface::legends::standard::words::function_keys;
use crate::surface::legends::standard::{hangul, japanese, kana};
use crate::surface::legends::{ModifierForm, Script};
use crate::surface::{Anchor, InkChannel};

/// How tall a script's letter is beside a Latin one, and how far in front of the middle.
const SUB: (f64, f64) = (3.9, 2.6);
/// The same of what the key types with Shift, behind the middle.
const SHIFTED: (f64, f64) = (3.5, 2.6);

/// How tall a kana is that shares the cap only with that of Shift.
const KANA_WITH_SHIFT: f64 = 4.4;
/// How tall the dotted square of a voicing mark is that is alone. It fills its box, as kana do not.
const MARK_ALONE: f64 = 4.9;

/// The faces of kana, so that their strokes are about as thick as those of the letters: beside one,
/// alone, and for small kanji.
pub const KANA_BESIDE: BundledFont = BundledFont::RoundedMplusMedium;
const KANA_ALONE: BundledFont = BundledFont::RoundedMplusRegular;
const KANJI: BundledFont = BundledFont::RoundedMplus;
/// The same as weights of hangul: beside a letter, alone, and for words.
const HANGUL_BESIDE: u16 = 450;
const HANGUL_ALONE: u16 = 350;
const HANGUL_WORDS: u16 = 690;
/// How tall the box of a consonant is: beside a letter, and alone.
const JAMO: f64 = 3.2;
const JAMO_ALONE: f64 = 5.4;
/// The same of what Shift types beside a letter, and how much further right it is: double consonants
/// are wide.
const SHIFTED_JAMO: (f64, f64) = (2.7, 0.4);
/// How tall the signs are that an alphabet types with Shift.
const SHIFTED_SIGN: f64 = 3.0;
/// Two consonants without a letter, the key's own and that of Shift: how tall each is, and how far
/// its middle is right of that of the cap and behind it.
const TWO_JAMO: [(f64, f64, f64); 2] = [(4.9, -0.9, -0.9), (2.7, 3.2, 3.4)];
/// The word of a Korean language key, under the Latin one: how tall it is, and how far the middles of
/// both are from that of the cap.
const LANGUAGE: (f64, f64) = (3.3, 2.1);

/// How tall the kanji of numbers are on the F row, and on the numpad.
const NUMERAL: f64 = 3.0;
const NUMPAD_NUMERAL: f64 = 5.4;

/// What a kit's script prints.
pub struct Scripts<'a> {
    faces: &'a Faces<'a>,
    kind: Option<Kind<'a>>,
    /// Whether it is there instead of the Latin legends.
    only: bool,
}

enum Kind<'a> {
    Kana {
        beside: Kana<'a>,
        alone: Kana<'a>,
        kanji: Kana<'a>,
        small: bool,
    },
    Hangul {
        beside: Jamo<'a>,
        alone: Jamo<'a>,
        words: Jamo<'a>,
    },
    Alphabet {
        letters: &'static Alphabet,
        /// The face that the keyset gives it. `None`: that of the Latin legends.
        face: Option<Type<'a>>,
    },
}

impl<'a> Scripts<'a> {
    pub fn new(options: &LegendOptions, faces: &'a Faces<'a>) -> Result<Self, FontError> {
        let latin = &faces.letters;
        let kind = match options.script {
            Some(script @ (Script::Hiragana | Script::Katakana)) => Some(Kind::Kana {
                beside: Kana::new(latin, script, KANA_BESIDE)?,
                alone: Kana::new(latin, script, KANA_ALONE)?,
                kanji: Kana::new(latin, script, KANJI)?,
                small: options.small_kana,
            }),
            Some(Script::Hangul) => Some(Kind::Hangul {
                beside: Jamo::new(latin, HANGUL_BESIDE)?,
                alone: Jamo::new(latin, HANGUL_ALONE)?,
                words: Jamo::new(latin, HANGUL_WORDS)?,
            }),
            Some(script) => {
                let face = latin.own_script(script)?;
                alphabets::of(script).map(|letters| Kind::Alphabet { letters, face })
            }
            None => None,
        };
        Ok(Self {
            faces,
            kind,
            only: options.script_only,
        })
    }

    /// What a letter's key prints. `None`: as without a script.
    pub fn on_letter(&self, id: &str, character: char) -> Option<Form> {
        let kind = self.kind.as_ref()?;
        // A letter that only other layouts have is alone on its cap.
        if !character.is_ascii() {
            return None;
        }
        if self.only
            && let Some(form) = kind.alone(self.faces, id)
        {
            return Some(form);
        }
        let subs = kind.beside(self.faces, id);
        if self.only && subs.is_empty() {
            return None;
        }
        let latin = letter_beside(&self.faces.pairs, character);
        Some(together(vec![latin], subs))
    }

    /// What a key with one or two characters prints. `None`: as without a script.
    pub fn on_pair(&self, key: &Key) -> Option<Form> {
        let kind = self.kind.as_ref()?;
        if self.only
            && let Some(form) = kind.alone(self.faces, key.id)
        {
            return Some(form);
        }
        let subs = kind.beside(self.faces, key.id);
        let moves = !subs.is_empty() || (!self.only && kind.is_on_row_of(self.faces, key));
        moves.then(|| together(pair_beside(&self.faces.pairs, key), subs))
    }

    /// Add the keys that only a script has, and those that it prints otherwise.
    pub fn add_keys(&self, set: &mut LegendSet, options: &LegendOptions) {
        match &self.kind {
            Some(Kind::Hangul { words, .. }) => {
                let (height, apart) = LANGUAGE;
                for (key, [word, _], own) in hangul::LANGUAGE_KEYS {
                    let word = in_middle(&self.faces.words, word.to_uppercase(), WORD);
                    let own = words.words(own, height).ink(InkChannel::Sub);
                    let form = Form::new([up(word, apart), up(own, -apart)]);
                    set.insert(key.to_owned(), everywhere(form.spacing(TRACKING)));
                }
            }
            Some(Kind::Kana { beside, kanji, .. }) if kanji.is_katakana => {
                let zenkaku = kanji.words("半/全", NUMERAL);
                set.insert(japanese::ZENKAKU.to_owned(), everywhere(zenkaku));
                if self.only {
                    kanji.add_function_numerals(set);
                    beside.add_numpad_numerals(set);
                }
                if self.only && options.mods == ModifierForm::Icon {
                    set.insert("Esc".to_owned(), kana::escape().into());
                }
            }
            _ => {}
        }
    }
}

/// Latin legends with a script's.
fn together(mut items: Vec<Item>, subs: Vec<Item>) -> Form {
    items.extend(subs);
    Form::new(items)
}

/// A script's letter, at the front right.
fn lower(item: Item) -> Item {
    at_right(item, -SUB.1).ink(InkChannel::Sub)
}

/// What the key types with Shift, over that.
fn upper(item: Item) -> Item {
    at_right(item, SHIFTED.1).ink(InkChannel::Sub)
}

impl Kind<'_> {
    /// What the script has on a key beside its Latin legend.
    fn beside(&self, faces: &Faces, id: &str) -> Vec<Item> {
        match self {
            Self::Kana { beside, small, .. } => {
                let Some((_, own, shifted)) = kana::KEYS.iter().find(|(key, ..)| *key == id) else {
                    return Vec::new();
                };
                let mut items = vec![lower(beside.item(*own, SUB.0))];
                if let Some(shifted) = shifted.filter(|_| *small) {
                    items.push(upper(beside.item(shifted, SHIFTED.0)));
                } else if id == kana::YEN_KEY && !small {
                    items.push(upper(sign(&faces.pairs, '¥', PAIR_BESIDE)));
                }
                items
            }
            Self::Hangul { beside, .. } => {
                if id == "\\" {
                    return vec![lower(sign(&faces.pairs, '₩', PAIR_BESIDE))];
                }
                let Some((_, own, shifted)) = hangul::KEYS.iter().find(|(key, ..)| *key == id)
                else {
                    return Vec::new();
                };
                let (height, right) = SHIFTED_JAMO;
                let shifted = shifted.map(|shifted| {
                    let mut item = upper(beside.item(shifted, height));
                    item.offset.x += right;
                    item
                });
                let own = lower(beside.item(*own, JAMO));
                [own].into_iter().chain(shifted).collect()
            }
            Self::Alphabet { letters, face } => {
                let face = face.as_ref().unwrap_or(&faces.pairs);
                let own = letters.on_key(id).map(|character| {
                    let item = if character.is_alphabetic() {
                        letter_in(face, character, SUB.0)
                    } else {
                        sign(face, character, PAIR_BESIDE)
                    };
                    lower(item)
                });
                let shifted = letters.shifted_on(id).map(|character| {
                    let sign = sign(face, character, SHIFTED_SIGN);
                    at_right(sign, PAIR_RISE).ink(InkChannel::Sub)
                });
                own.into_iter().chain(shifted).collect()
            }
        }
    }

    /// What it has there instead of the Latin legend, if that is a letter.
    fn alone(&self, faces: &Faces, id: &str) -> Option<Form> {
        match self {
            Self::Kana {
                beside,
                alone,
                small,
                ..
            } => {
                let (_, own, shifted) = kana::KEYS.iter().find(|(key, ..)| *key == id)?;
                Some(match shifted.filter(|_| *small) {
                    Some(shifted) => Form::new([
                        at_left(beside.item(*own, KANA_WITH_SHIFT), -SUB.1),
                        at_right(beside.item(shifted, SHIFTED.0), SHIFTED.1),
                    ]),
                    None if matches!(own, '゛' | '゜') => alone.item(*own, MARK_ALONE).into(),
                    None => alone.item(*own, LETTER).into(),
                })
            }
            Self::Hangul { beside, alone, .. } => {
                let (_, own, shifted) = hangul::KEYS.iter().find(|(key, ..)| *key == id)?;
                Some(match shifted {
                    Some(shifted) => {
                        let two = [(alone, *own), (beside, *shifted)];
                        let two = two.into_iter().zip(TWO_JAMO);
                        let items = two.map(|((face, character), (height, right, behind))| {
                            let mut item = face.item(character, height);
                            item.offset.x += right;
                            up(item, behind)
                        });
                        Form::new(items.collect::<Vec<_>>())
                    }
                    None => alone.item(*own, JAMO_ALONE).into(),
                })
            }
            Self::Alphabet { letters, face } => {
                let character = letters.on_key(id).filter(|c| c.is_alphabetic())?;
                let face = face.as_ref().unwrap_or(&faces.letters);
                Some(letter_in(face, character, LETTER).into())
            }
        }
    }

    /// Whether the script has something on a third of the keys in the row of this one.
    fn is_on_row_of(&self, faces: &Faces, key: &Key) -> bool {
        let row = match Row::of(key.id) {
            Row::Number => NUMBER_ROW,
            Row::Punctuation => PUNCTUATION_KEYS,
            Row::Letter => return false,
        };
        let has = |key: &&Key| !self.beside(faces, key.id).is_empty();
        3 * row.iter().filter(has).count() >= row.len()
    }
}

/// A letter of an alphabet. A lowercase one is as tall as the others.
fn letter_in(face: &Type, character: char, cap: f64) -> Item {
    let metrics = face.face.metrics();
    if character.is_lowercase() && metrics.x_height < metrics.cap {
        return in_middle(face, character, cap * metrics.cap / metrics.x_height);
    }
    letter_of(face, character, cap)
}

/// Text in the middle at a type size.
fn at_size(face: &Type, text: impl Into<String>, size: f64) -> Item {
    Item::new(face.text(text, size)).at(Anchor::Middle)
}

/// A face that kana are set in.
struct Kana<'a> {
    face: Type<'a>,
    is_katakana: bool,
    /// How tall they are at type size 1.
    natural: f64,
}

impl<'a> Kana<'a> {
    fn new(latin: &Type<'a>, script: Script, bundled: BundledFont) -> Result<Self, FontError> {
        let face = latin.script(script, bundled)?;
        let is_katakana = script == Script::Katakana;
        let metrics = face.face.metrics();
        let natural = if is_katakana {
            metrics.katakana
        } else {
            metrics.kana
        };
        Ok(Self {
            natural: natural.unwrap_or(metrics.cap),
            is_katakana,
            face,
        })
    }

    /// A kana, given as hiragana, or a mark that goes with them, this tall and in the middle.
    fn item(&self, sign: char, height: f64) -> Item {
        let cell = |icon| (icon, height / DOTTED_CELL);
        let bracket = |icon: BuiltinIcon| (icon, height / icon.icon().size.height);
        let (icon, scale) = match sign {
            '゛' => (BuiltinIcon::DakutenBox, height / DOTTED_BOX),
            '゜' => (BuiltinIcon::HandakutenBox, height / DOTTED_BOX),
            '「' => bracket(BuiltinIcon::KanaOpen),
            '」' => bracket(BuiltinIcon::KanaClose),
            '、' => cell(BuiltinIcon::CommaCell),
            '。' => cell(BuiltinIcon::PeriodCell),
            '・' => cell(BuiltinIcon::MiddotCell),
            _ => {
                let written = kana::written(sign, self.is_katakana, &self.face);
                return at_size(&self.face, written, height / self.natural);
            }
        };
        Item::new(IconItem::new(icon, scale)).at(Anchor::Middle)
    }

    /// Kanji this tall, in the middle.
    fn words(&self, kanji: &str, height: f64) -> Item {
        let sample = self.face.ink(kana::KANJI_SAMPLE, 1.0, 0.0).height();
        at_size(&self.face, kanji, height / sample)
    }

    /// Print the F row in kanji.
    fn add_function_numerals(&self, set: &mut LegendSet) {
        for (id, number) in function_keys().zip(1..) {
            let legend = everywhere(self.words(&kana::numeral(number), NUMERAL));
            set.insert(id, legend);
        }
    }

    /// Print the numpad's digits in kanji.
    fn add_numpad_numerals(&self, set: &mut LegendSet) {
        for digits in DIGITS {
            let kanji: String = digits.chars().filter_map(kana::kanji_digit).collect();
            // Kanji are square: two have the room of one and a half.
            let height = if digits.len() > 1 {
                0.75 * NUMPAD_NUMERAL
            } else {
                NUMPAD_NUMERAL
            };
            let legend = everywhere(self.words(&kanji, height));
            set.insert(format!("Num {digits}"), legend);
        }
    }
}

/// A face that jamo are set in.
struct Jamo<'a> {
    face: Type<'a>,
    /// How tall the box of consonants is at type size 1, and how far its middle is over that of the
    /// capitals.
    height: f64,
    rise: f64,
}

impl<'a> Jamo<'a> {
    fn new(latin: &Type<'a>, weight: u16) -> Result<Self, FontError> {
        let bundled = Typeface {
            weight: Some(weight),
            ..BundledFont::NotoSansKr.into()
        };
        let face = latin.script(Script::Hangul, bundled)?;
        let consonants = face.ink(hangul::CONSONANTS, 1.0, 0.0);
        Ok(Self {
            height: consonants.height(),
            rise: -consonants.center().y - face.face.metrics().cap / 2.0,
            face,
        })
    }

    /// A jamo in the middle, a consonant as tall as this. Vowels with a stem are taller, but not by as
    /// much as in the face: two of them have to go over each other.
    fn item(&self, jamo: char, height: f64) -> Item {
        const STEM: f64 = 1.25;
        let ink = self.face.ink(&jamo.to_string(), 1.0, 0.0);
        if ink.height() > STEM * self.height {
            let size = STEM * height / ink.height();
            let middle = -ink.center().y - self.face.face.metrics().cap / 2.0;
            return up(at_size(&self.face, jamo, size), -middle * size);
        }
        let size = height / self.height;
        up(at_size(&self.face, jamo, size), -self.rise * size)
    }

    /// Words this tall, in the middle.
    fn words(&self, words: &str, height: f64) -> Item {
        let sample = self.face.ink("한자", 1.0, 0.0).height();
        at_size(&self.face, words, height / sample)
    }
}
