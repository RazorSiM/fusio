//! Hiragana and katakana, on the keys that Japanese kana input gives them.
//!
//! ANSI and ISO have fewer keys than Japanese layouts, so ろ and む go on the keys left over.

use super::japanese::ZENKAKU;
use super::latin::Row;
use super::numbers::{
    DIGIT_BASELINE, FUNCTION_RISE, LETTER_BASELINE, NUMPAD_DIGIT, NUMPAD_INSET, PUNCTUATION, WIDE,
    WIDE_INSET, WORD_INSET,
};
use super::typeset::Type;
use super::words::{BIG_ENTER_PLACE, ISO_PLACE, function_keys};
use super::{add_sub, numpad};
use crate::surface::fonts::{BundledFont, FontError};
use crate::surface::icons::{BuiltinIcon, DOTTED_BOX, DOTTED_CELL, ESCAPE_RADIUS};
use crate::surface::legends::Script;
use crate::surface::legends::model::{
    DEFAULT_INSET, Form, IconItem, Item, Legend, LegendSet, SpecialCap,
};
use crate::surface::{Anchor, InkChannel};

/// Each key's kana, and what it prints with Shift.
pub const KEYS: &[(&str, char, Option<char>)] = &[
    ("`", 'ろ', None),
    ("1", 'ぬ', None),
    ("2", 'ふ', None),
    ("3", 'あ', Some('ぁ')),
    ("4", 'う', Some('ぅ')),
    ("5", 'え', Some('ぇ')),
    ("6", 'お', Some('ぉ')),
    ("7", 'や', Some('ゃ')),
    ("8", 'ゆ', Some('ゅ')),
    ("9", 'よ', Some('ょ')),
    ("0", 'わ', Some('を')),
    ("-", 'ほ', Some('ー')),
    ("=", 'へ', None),
    ("Q", 'た', None),
    ("W", 'て', None),
    ("E", 'い', Some('ぃ')),
    ("R", 'す', None),
    ("T", 'か', None),
    ("Y", 'ん', None),
    ("U", 'な', None),
    ("I", 'に', None),
    ("O", 'ら', None),
    ("P", 'せ', None),
    ("[", '゛', Some('「')),
    ("]", '゜', Some('」')),
    ("\\", 'む', None),
    ("A", 'ち', None),
    ("S", 'と', None),
    ("D", 'し', None),
    ("F", 'は', None),
    ("G", 'き', None),
    ("H", 'く', None),
    ("J", 'ま', None),
    ("K", 'の', None),
    ("L", 'り', None),
    (";", 'れ', None),
    ("'", 'け', None),
    ("Z", 'つ', Some('っ')),
    ("X", 'さ', None),
    ("C", 'そ', None),
    ("V", 'ひ', None),
    ("B", 'こ', None),
    ("N", 'み', None),
    ("M", 'も', None),
    (",", 'ね', Some('、')),
    (".", 'る', Some('。')),
    ("/", 'め', Some('・')),
    ("ISO \\", 'ろ', None),
    ("ISO #", 'む', None),
    ("JIS 2", 'ふ', None),
    ("JIS 6", 'お', Some('ぉ')),
    ("JIS 7", 'や', Some('ゃ')),
    ("JIS 8", 'ゆ', Some('ゅ')),
    ("JIS 9", 'よ', Some('ょ')),
    ("JIS 0", 'わ', Some('を')),
    ("JIS -", 'ほ', None),
    ("JIS ^", 'へ', None),
    ("JIS ¥", 'ー', None),
    ("JIS @", '゛', None),
    ("JIS [", '゜', Some('「')),
    ("JIS ;", 'れ', None),
    ("JIS :", 'け', None),
    ("JIS ]", 'む', Some('」')),
    ("JIS \\", 'ろ', None),
];

/// The key that prints ¥ above its kana, unless the small kana are there too.
pub const YEN_KEY: &str = "\\";

/// How far from the right edge the kana are centred, on every cap.
const COLUMN: f64 = 3.04;
/// The same for the marks printed beside hiragana.
const MARK_COLUMN: f64 = 2.45;
/// The kana's baseline on all keys but the number row's.
const BASELINE: f64 = 11.58;
/// The small kana's type size, of the others'.
const SMALL: f64 = 0.95;
/// How tall the dotted squares of ゛ and ゜ are where a kana would go.
const MARK_BOX: f64 = 5.13;
/// How tall the dotted squares of 、 。 and ・ are.
const MARK_CELL: f64 = 4.71;
/// How tall 「 and 」 are: as the braces on the same keys.
const BRACKET: f64 = 4.165;

/// How tall the ink of kanji words is, that of these two as a whole.
const KANJI: f64 = 3.0;
pub const KANJI_SAMPLE: &str = "半全";
/// The kanji of the digits.
const NUMERALS: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];

/// How a kit prints a kana script.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub katakana: bool,
    /// With the kana that Shift types, small ones for the most part.
    pub small: bool,
    /// Instead of the Latin legends.
    pub only: bool,
}

/// Print kana on a set, beside the Latin legends or instead of them.
pub fn add(set: &mut LegendSet, latin: &Type, style: Style) -> Result<(), FontError> {
    let kana = KanaType::new(latin, style.katakana)?;
    for &(key, sign, shifted) in KEYS {
        let row = Row::of(key);
        if style.only {
            set.insert(key.to_owned(), kana.alone(sign).into());
        } else {
            let mut items = vec![kana.beside(row, sign, style.small)];
            if key == YEN_KEY && !style.small {
                items.push(yen(latin));
            }
            add_sub(set, key, Form::new(items));
        }
        if let Some(shifted) = shifted.filter(|_| style.small) {
            let ink = if style.only {
                InkChannel::Legend
            } else {
                InkChannel::Sub
            };
            add_sub(set, key, kana.shifted(row, shifted).ink(ink));
        }
    }
    if style.katakana {
        set.insert(ZENKAKU.to_owned(), kana.words("半/全"));
        if style.only {
            add_numerals(set, latin, &kana);
        }
    }
    Ok(())
}

/// The yen sign that Japanese layouts have beside the backslash.
fn yen(latin: &Type) -> Item {
    latin
        .item('¥', PUNCTUATION)
        .at(Anchor::TopRight)
        .centred()
        .inset(COLUMN, DEFAULT_INSET.y)
        .ink(InkChannel::Sub)
}

/// Escape's icon, its ring in the middle of the cap.
pub fn escape() -> Item {
    let size = BuiltinIcon::Escape.icon().size;
    let ring = |length: f64| ESCAPE_RADIUS - length / 2.0;
    Item::new(BuiltinIcon::Escape)
        .at(Anchor::Middle)
        .offset(ring(size.width), ring(size.height))
}

/// The face of kana that the keyset gives none.
pub const fn bundled(katakana: bool) -> BundledFont {
    if katakana {
        BundledFont::RoundedMplus
    } else {
        BundledFont::NotoSansJp
    }
}

/// A face that kana are set in, with their sizes.
struct KanaType<'a> {
    face: Type<'a>,
    katakana: bool,
    /// How tall the ink of a kana is beside a Latin legend.
    height: f64,
    /// How tall it is alone.
    alone: f64,
    /// How tall it is at type size 1.
    natural: f64,
    /// How far under the baseline the face draws a kana at type size 1. Katakana are lifted by
    /// this much, so that they stand on it.
    sink: f64,
}

impl<'a> KanaType<'a> {
    fn new(latin: &Type<'a>, katakana: bool) -> Result<Self, FontError> {
        let script = if katakana {
            Script::Katakana
        } else {
            Script::Hiragana
        };
        let face = latin.script(script, bundled(katakana))?;
        let metrics = *face.face.metrics();
        let (height, alone, natural, sink) = if katakana {
            (4.82, 4.62, metrics.katakana, sink(&face))
        } else {
            (4.12, 4.75, metrics.kana, 0.0)
        };
        Ok(Self {
            face,
            katakana,
            height,
            alone,
            natural: natural.unwrap_or(metrics.cap),
            sink,
        })
    }

    /// What a key prints below its Latin legend, on the right. ゛ and ゜ are dotted squares at the
    /// top, or if small kana go there, where the other keys have their kana.
    fn beside(&self, row: Row, kana: char, small: bool) -> Item {
        let Some((boxed, plain)) = voicing(kana) else {
            let baseline = if row == Row::Number {
                DIGIT_BASELINE
            } else {
                BASELINE
            };
            return self.in_column(kana, self.height, baseline);
        };
        if !small {
            let scale = self.height / DOTTED_BOX;
            mark(boxed, scale, COLUMN, DEFAULT_INSET.y)
        } else if self.katakana {
            let scale = MARK_BOX / DOTTED_BOX;
            let top = BASELINE - boxed.icon().size.height * scale;
            mark(boxed, scale, COLUMN, top)
        } else {
            mark(plain, 1.0, MARK_COLUMN, BASELINE - self.height)
        }
    }

    /// What a key prints with Shift, at the top right.
    fn shifted(&self, row: Row, kana: char) -> Item {
        let bracket = |light: BuiltinIcon, bold| {
            let (icon, column) = if self.katakana {
                (bold, COLUMN)
            } else {
                (light, MARK_COLUMN)
            };
            let scale = BRACKET / icon.icon().size.height;
            mark(icon, scale, column, DEFAULT_INSET.y)
        };
        let punctuation = |plain: BuiltinIcon, cell| {
            if self.katakana {
                mark(cell, MARK_CELL / DOTTED_CELL, COLUMN, DEFAULT_INSET.y)
            } else {
                let top = row.upper_baseline() - plain.icon().size.height;
                mark(plain, 1.0, MARK_COLUMN, top)
            }
        };
        match kana {
            '「' => bracket(BuiltinIcon::KanaOpen, BuiltinIcon::KanaOpenBold),
            '」' => bracket(BuiltinIcon::KanaClose, BuiltinIcon::KanaCloseBold),
            '、' => punctuation(BuiltinIcon::KanaComma, BuiltinIcon::CommaCell),
            '。' => punctuation(BuiltinIcon::Handakuten, BuiltinIcon::PeriodCell),
            '・' => punctuation(BuiltinIcon::KanaMiddot, BuiltinIcon::MiddotCell),
            _ => self.in_column(kana, self.height * SMALL, row.upper_baseline()),
        }
    }

    /// A key's kana where a letter would be.
    fn alone(&self, kana: char) -> Item {
        if let Some((boxed, _)) = voicing(kana) {
            return Item::new(IconItem::new(boxed, self.alone / DOTTED_BOX));
        }
        let (at, inset) = (Anchor::TopLeft, DEFAULT_INSET.x);
        self.on_baseline(kana, self.alone, at, inset, LETTER_BASELINE)
    }

    /// A kana below or beside a Latin legend.
    fn in_column(&self, kana: char, height: f64, baseline: f64) -> Item {
        self.on_baseline(kana, height, Anchor::TopRight, COLUMN, baseline)
            .centred()
            .ink(InkChannel::Sub)
    }

    /// A kana on a baseline, `inset` from the edge it hangs from. The height is that of most kana.
    fn on_baseline(&self, kana: char, height: f64, at: Anchor, inset: f64, baseline: f64) -> Item {
        let size = height / self.natural;
        let text = self
            .face
            .text(written(kana, self.katakana, &self.face), size);
        let baseline = baseline - self.sink * size;
        self.face.on_baseline(text, size, at, inset, baseline)
    }

    /// Kanji where the F row's words are: from the left edge, a little above the middle.
    fn words(&self, kanji: &str) -> Legend {
        let size = KANJI / self.face.ink(KANJI_SAMPLE, 1.0, 0.0).height();
        let words = Item::new(self.face.text(kanji, size));
        let words = words.at(Anchor::MiddleLeft).offset(0.0, -FUNCTION_RISE);
        let form = |inset| Form::from(words.clone()).inset(inset, 0.0);
        Legend::from(form(WORD_INSET))
            .on(SpecialCap::Iso, form(ISO_PLACE.0))
            .on(SpecialCap::BigEnter, form(BIG_ENTER_PLACE.0))
    }
}

/// A kana, given as hiragana, in either script.
pub fn written(kana: char, katakana: bool, face: &Type) -> char {
    /// Unicode has the katakana in the same order as the hiragana.
    const KATAKANA: u32 = 'ア' as u32 - 'あ' as u32;
    match kana {
        _ if !katakana => kana,
        'ー' => kana,
        // The kanji of the same square shape, with feet, as heavy as the kana.
        'ろ' if face.is_rounded_mplus() => '口',
        _ => char::from_u32(u32::from(kana) + KATAKANA).unwrap_or(kana),
    }
}

/// How far under the baseline most katakana of a face reach, at type size 1.
fn sink(face: &Type) -> f64 {
    const SAMPLE: &str = "アイウエオカキクケコサシスセソタチツテト";
    let depth = |kana: char| face.ink(&kana.to_string(), 1.0, 0.0).y1;
    let mut depths: Vec<f64> = SAMPLE.chars().map(depth).collect();
    depths.sort_by(|a, b| b.total_cmp(a));
    depths[depths.len() / 2]
}

/// The icons of ゛ and ゜, in a dotted square and plain.
const fn voicing(kana: char) -> Option<(BuiltinIcon, BuiltinIcon)> {
    match kana {
        '゛' => Some((BuiltinIcon::DakutenBox, BuiltinIcon::Dakuten)),
        '゜' => Some((BuiltinIcon::HandakutenBox, BuiltinIcon::Handakuten)),
        _ => None,
    }
}

/// An icon with its middle `column` from the right edge.
fn mark(icon: BuiltinIcon, scale: f64, column: f64, top: f64) -> Item {
    Item::new(IconItem::new(icon, scale))
        .at(Anchor::TopRight)
        .centred()
        .inset(column, top)
        .ink(InkChannel::Sub)
}

// ---------------------------------------------------------------------------------- numerals

/// Print the F row and the numpad's digits in kanji.
fn add_numerals(set: &mut LegendSet, latin: &Type, kana: &KanaType) {
    for (id, number) in function_keys().zip(1..) {
        set.insert(id, kana.words(&numeral(number)));
    }
    let face = &kana.face;
    let sample = face.ink(KANJI_SAMPLE, 1.0, 0.0);
    for digits in numpad::DIGITS {
        let kanji: String = digits.chars().filter_map(kanji_digit).collect();
        let mut size = NUMPAD_DIGIT / sample.height();
        if digits.len() > 1 {
            // Kanji are wider than digits: two are as wide as the digits they stand for.
            let spacing = numpad::DOUBLE_ZERO_SPACING;
            let digits = latin.ink(digits, latin.size(NUMPAD_DIGIT), spacing);
            size *= digits.width() / face.ink(&kanji, size, 0.0).width();
        }
        let item = |inset| {
            let (text, at) = (face.text(&*kanji, size), Anchor::TopLeft);
            face.on_baseline(text, size, at, inset, NUMPAD_INSET.1 - sample.y0 * size)
        };
        let legend = Legend::from(item(NUMPAD_INSET.0)).wide(WIDE, item(WIDE_INSET));
        set.insert(format!("Num {digits}"), legend);
    }
}

pub fn kanji_digit(digit: char) -> Option<char> {
    NUMERALS.get(digit.to_digit(10)? as usize).copied()
}

/// A number below 100 as it is said: 二十四 is two tens and four.
pub fn numeral(number: usize) -> String {
    let (tens, ones) = (number / 10, number % 10);
    let mut kanji = String::new();
    if tens > 1 {
        kanji.push(NUMERALS[tens]);
    }
    if tens > 0 {
        kanji.push('十');
    }
    if ones > 0 {
        kanji.push(NUMERALS[ones]);
    }
    kanji
}
