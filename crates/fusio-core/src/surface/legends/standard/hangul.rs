//! Hangul: the jamo of the Korean two-set layout.

use kurbo::Vec2;

use super::add_sub;
use super::numbers::{
    LETTER, LETTER_BASELINE, PUNCTUATION, PUNCTUATION_DROP, WIDE, WIDE_INSET, WORD_INSET,
};
use super::typeset::Type;
use super::words::{BIG_ENTER_PLACE, ISO_PLACE, words_at};
use crate::surface::fonts::{BundledFont, Condense, FontError};
use crate::surface::legends::Script;
use crate::surface::legends::model::{
    CondensedGlyph, Content, DEFAULT_INSET, Form, Item, Legend, LegendSet, MODIFIER_CAP, SpecialCap,
};
use crate::surface::{Anchor, InkChannel};

/// Each letter key's jamo, and the one it types with Shift.
pub const KEYS: [(&str, char, Option<char>); 26] = [
    ("Q", 'ㅂ', Some('ㅃ')),
    ("W", 'ㅈ', Some('ㅉ')),
    ("E", 'ㄷ', Some('ㄸ')),
    ("R", 'ㄱ', Some('ㄲ')),
    ("T", 'ㅅ', Some('ㅆ')),
    ("Y", 'ㅛ', None),
    ("U", 'ㅕ', None),
    ("I", 'ㅑ', None),
    ("O", 'ㅐ', Some('ㅒ')),
    ("P", 'ㅔ', Some('ㅖ')),
    ("A", 'ㅁ', None),
    ("S", 'ㄴ', None),
    ("D", 'ㅇ', None),
    ("F", 'ㄹ', None),
    ("G", 'ㅎ', None),
    ("H", 'ㅗ', None),
    ("J", 'ㅓ', None),
    ("K", 'ㅏ', None),
    ("L", 'ㅣ', None),
    ("Z", 'ㅋ', None),
    ("X", 'ㅌ', None),
    ("C", 'ㅊ', None),
    ("V", 'ㅍ', None),
    ("B", 'ㅠ', None),
    ("N", 'ㅜ', None),
    ("M", 'ㅡ', None),
];

/// The keys that Korean layouts have beside the space bar: their name, the word they share the cap
/// with (and the one of wide caps), and their own under it.
pub const LANGUAGE_KEYS: [(&str, [&str; 2], &str); 2] = [
    ("Han/Yeong", ["Alt", "Alt"], "한/영"),
    ("Hanja", ["Ctrl", "Control"], "한자"),
];

/// Jamo that fill the box that consonants are drawn in.
pub const CONSONANTS: &str = "ㄴㄷㅁㅂ";
/// How tall that box is beside a letter.
const HEIGHT: f64 = 2.86;
/// How far from the right edge the jamo beside a letter are centred.
const COLUMN: f64 = 3.26;
/// How far the bottom of the lower jamo's box is from the back edge. The upper one is level with
/// the letter's middle.
const BOTTOM: f64 = 11.58;
/// The least room between a letter and the jamo at its right.
const GAP: f64 = 0.30;

/// Jamo without a letter: how far the ink is from the left edge, and the bottom of the box from the
/// back edge.
const ALONE: (f64, f64) = (1.44, 5.12);
/// The jamo of Shift beside it: how far its middle is from the right edge, the bottom of its box
/// from the back edge, and its size, of the other's.
const SHIFTED_ALONE: (f64, f64, f64) = (2.95, 11.27, 0.85);

/// How far the won sign is from the right edge on narrow caps. On wide ones it is in the middle.
const WON_INSET: f64 = 1.35;

/// The capital line of the language keys' upper word.
const LANGUAGE_TOP: f64 = 5.78;
/// How tall the ink of their own word is, that of 한자 as a whole.
const LANGUAGE_HEIGHT: f64 = 1.5 * MODIFIER_CAP;
/// How far its ink is below the baseline of the word above.
const LANGUAGE_GAP: f64 = 0.21 * MODIFIER_CAP;
/// How far it is from the right edge, on narrow caps and on wide ones.
const LANGUAGE_INSETS: [f64; 2] = [2.18, 1.33];

/// Print Hangul on a set, beside the Latin letters or instead of them.
pub fn add(set: &mut LegendSet, latin: &Type, only: bool) -> Result<(), FontError> {
    let face = latin.script(Script::Hangul, BundledFont::NotoSansKr)?;
    let jamo = Jamo::new(face);
    for (key, plain, shifted) in KEYS {
        if only {
            set.insert(key.to_owned(), jamo.alone(plain, shifted).into());
        } else {
            add_sub(set, key, jamo.beside(latin, key, plain, shifted));
        }
    }
    add_sub(set, "\\", won(latin));
    for (key, words, own) in LANGUAGE_KEYS {
        set.insert(key.to_owned(), jamo.language_key(latin, words, own));
    }
    Ok(())
}

/// The won sign, on the line of the backslash.
fn won(latin: &Type) -> Legend {
    let sign = latin.item('₩', PUNCTUATION).ink(InkChannel::Sub);
    let top = DEFAULT_INSET.y + PUNCTUATION_DROP;
    let narrow = sign.clone().at(Anchor::TopRight).inset(WON_INSET, top);
    let wide = sign.at(Anchor::TopCentre).inset(0.0, top);
    Legend::from(narrow).wide(WIDE, wide)
}

/// A face that jamo are set in.
struct Jamo<'a> {
    face: Type<'a>,
    /// The type size beside a letter.
    size: f64,
    /// How far the box of consonants reaches under the baseline, in ems.
    depth: f64,
    /// How wide a stem and how high a bar is, in ems.
    stems: Vec2,
}

impl<'a> Jamo<'a> {
    fn new(face: Type<'a>) -> Self {
        let consonants = face.ink(CONSONANTS, 1.0, 0.0);
        let stem = face.ink("ㅣ", 1.0, 0.0).width();
        let bar = face.ink("ㅡ", 1.0, 0.0).height();
        Self {
            size: HEIGHT / consonants.height(),
            depth: consonants.y1,
            stems: Vec2::new(stem, bar),
            face,
        }
    }

    /// A letter key's jamo on the right of the letter: the lower one, and above it that of Shift.
    fn beside(&self, latin: &Type, letter: &str, plain: char, shifted: Option<char>) -> Form {
        let item = |content, bottom| {
            self.in_box(content, self.size, Anchor::TopRight, COLUMN, bottom)
                .centred()
                .ink(InkChannel::Sub)
        };
        let (right, down) = self.nudge(plain);
        let mut items = vec![item(self.fitted(plain), BOTTOM).offset(right, down)];
        items.extend(shifted.map(|shifted| {
            let content = self.fitted(shifted);
            // The widest letters and jamo would touch in the middle of the cap.
            let letter = latin.ink(letter, latin.size(LETTER), 0.0).width();
            let clear = DEFAULT_INSET.x + letter + GAP;
            let left = latin.top_width(1.0) - COLUMN - self.width(&content) / 2.0;
            let bottom = LETTER_BASELINE - (LETTER - HEIGHT) / 2.0;
            item(content, bottom).offset((clear - left).max(0.0), 0.0)
        }));
        Form::new(items)
    }

    /// A letter key's jamo without the letter, as the face draws them.
    fn alone(&self, plain: char, shifted: Option<char>) -> Form {
        let item = |jamo: char, scale, at, (inset, bottom)| {
            let size = self.size * scale;
            self.in_box(self.face.text(jamo, size), size, at, inset, bottom)
        };
        let mut items = vec![item(plain, 1.0, Anchor::TopLeft, ALONE)];
        items.extend(shifted.map(|shifted| {
            let (column, bottom, scale) = SHIFTED_ALONE;
            item(shifted, scale, Anchor::TopRight, (column, bottom)).centred()
        }));
        Form::new(items)
    }

    /// Jamo with the bottom of the consonants' box this far from the back edge.
    fn in_box(
        &self,
        content: impl Into<Content>,
        size: f64,
        at: Anchor,
        inset: f64,
        bottom: f64,
    ) -> Item {
        let baseline = bottom - self.depth * size;
        self.face.on_baseline(content, size, at, inset, baseline)
    }

    /// A language key: its Latin word, and its own under it on the right.
    fn language_key(&self, latin: &Type, words: [&str; 2], own: &str) -> Legend {
        let kanji = self.face.ink("한자", 1.0, 0.0);
        let size = LANGUAGE_HEIGHT / kanji.height();
        let form = |word, (left, top), right| {
            let own = self.face.text(own, size);
            let under = top + MODIFIER_CAP + LANGUAGE_GAP;
            let (at, baseline) = (Anchor::TopRight, under - kanji.y0 * size);
            let own = self.face.on_baseline(own, size, at, right, baseline);
            let mut form = words_at(latin, word, (left, top));
            form.items.push(own.ink(InkChannel::Sub));
            form
        };
        let [narrow, wide] = LANGUAGE_INSETS;
        Legend::from(form(words[0], (WORD_INSET, LANGUAGE_TOP), narrow))
            .wide(WIDE, form(words[1], (WIDE_INSET, LANGUAGE_TOP), wide))
            .on(SpecialCap::Iso, form(words[1], ISO_PLACE, wide))
            .on(SpecialCap::BigEnter, form(words[1], BIG_ENTER_PLACE, wide))
    }

    // -------------------------------------------------------------- the bundled face's jamo
    //
    // Beside a letter there is little room for the bundled face's widest and tallest jamo, and
    // those with a bar at the bottom look high. A keyset's own face prints as it is.

    fn is_bundled(&self) -> bool {
        self.face.is(BundledFont::NotoSansKr)
    }

    /// How far a lower jamo is moved right and down.
    fn nudge(&self, jamo: char) -> (f64, f64) {
        match jamo {
            _ if !self.is_bundled() => (0.0, 0.0),
            'ㅗ' => (-0.45, 0.26),
            'ㅛ' => (-0.45, 0.47),
            'ㅜ' => (-0.45, 0.42),
            'ㅠ' => (-0.45, 0.37),
            'ㅡ' => (-0.45, 0.95),
            'ㅊ' => (0.0, -0.25),
            'ㅎ' => (0.0, -0.20),
            _ => (0.0, 0.0),
        }
    }

    /// A jamo beside a letter: a double consonant is narrower than the face has it, a vowel with a
    /// stem shorter.
    fn fitted(&self, jamo: char) -> Content {
        /// The scale of a vowel's height.
        const VOWEL: f64 = 0.94;
        // How wide its ink is, and the room between its halves if they do not join.
        let (width, gap) = match jamo {
            _ if !self.is_bundled() => return self.face.text(jamo, self.size).into(),
            'ㅃ' => (3.33, Some(0.27)),
            'ㅉ' => (3.65, None),
            'ㄸ' => (3.15, Some(0.27)),
            'ㄲ' => (3.43, Some(0.27)),
            'ㅆ' => (3.90, None),
            'ㅏ' | 'ㅑ' | 'ㅓ' | 'ㅕ' | 'ㅐ' | 'ㅒ' | 'ㅔ' | 'ㅖ' | 'ㅣ' => {
                return self.condensed(jamo, Vec2::new(1.0, VOWEL), None).into();
            }
            _ => return self.face.text(jamo, self.size).into(),
        };
        let gap = gap.map(|gap: f64| gap / self.size);
        let at_scale = |scale| self.condensed(jamo, Vec2::new(scale, 1.0), gap);
        // The width grows evenly with the scale. A shape of the keyset's own is not condensed.
        let whole = self.width(&at_scale(1.0).into());
        let growth = (whole - self.width(&at_scale(0.5).into())) / 0.5;
        let scale = if growth > 0.0 {
            1.0 - (whole - width) / growth
        } else {
            1.0
        };
        at_scale(scale).into()
    }

    fn condensed(&self, jamo: char, scale: Vec2, gap: Option<f64>) -> CondensedGlyph {
        CondensedGlyph {
            character: jamo,
            size: self.size,
            face: self.face.name.clone(),
            how: Condense {
                scale,
                stems: self.stems,
                gap,
            },
        }
    }

    /// How wide a jamo's ink is.
    fn width(&self, jamo: &Content) -> f64 {
        let (context, face) = (self.face.context, &self.face.face);
        let line = match jamo {
            Content::Text(text) => context.line(face, &text.text, text.size, 0.0),
            Content::CondensedGlyph(glyph) => context.condensed(face, glyph),
            Content::Icon(_) | Content::Art(_) => return 0.0,
        };
        let ink = line.ok().and_then(|line| line.ink);
        ink.unwrap_or_default().width()
    }
}
