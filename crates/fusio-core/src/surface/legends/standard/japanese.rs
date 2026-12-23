//! The keys only Japanese layouts have: input modes in kanji and kana.

use super::numbers::{TRACKING, WIDE, WIDE_INSET, WORD_INSET, WORD_RISE};
use super::typeset::{Type, top_width};
use crate::surface::Anchor;
use crate::surface::fonts::{BundledFont, FontError};
use crate::surface::icons::BuiltinIcon;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::model::{Form, Item, Legend, LegendSet, MODIFIER_CAP, Typeface};

/// The keys that print Japanese words: their name, the word, what it means.
pub const WORDS: [(&str, &str, &str); 5] = [
    ("Henkan", "変換", "convert to kanji"),
    ("Muhenkan", "無変換", "do not convert"),
    ("Kana", "カタカナ\nひらがな", "katakana or hiragana"),
    ("Eisu", "英数", "letters and digits"),
    ("Kana Mac", "かな", "kana"),
];
/// Caps Lock with 英数 under it.
pub const CAPS_LOCK: &str = "JIS Caps";
/// The half-width/full-width key, 半/全.
pub const ZENKAKU: &str = "Zenkaku";

/// As heavy as the Latin words.
const WEIGHT: u16 = 700;
/// How tall the ink of the kanji is, as a whole.
const KANJI: f64 = 3.0;
const ALL_KANJI: &str = "変換無英数半全";
/// From the middle of one line to that of the next.
const LINE_PITCH: f64 = 4.47;
/// From the capital line of Caps down to the ink of the word under it.
const CAPS_DROP: f64 = 3.93;

/// Add the Japanese keys to a set.
pub fn add(set: &mut LegendSet, latin: &Type) -> Result<(), FontError> {
    let kanji = Kanji::new(latin.context)?;
    for (id, word, _) in WORDS {
        set.insert(id.to_owned(), kanji.words(word));
    }
    set.insert(CAPS_LOCK.to_owned(), kanji.caps_lock(latin));
    set.insert(ZENKAKU.to_owned(), kanji.zenkaku().into());
    Ok(())
}

struct Kanji<'a> {
    face: Type<'a>,
    size: f64,
}

impl<'a> Kanji<'a> {
    fn new(context: &'a LegendContext) -> Result<Self, FontError> {
        let bold = Typeface {
            weight: Some(WEIGHT),
            ..BundledFont::NotoSansJp.into()
        };
        let face = Type::named(context, bold)?;
        let size = KANJI / face.ink(ALL_KANJI, 1.0, 0.0).height();
        Ok(Self { face, size })
    }

    /// Words in the middle of the cap. If they are too wide for the narrowest, they are smaller
    /// there.
    fn words(&self, words: &str) -> Legend {
        let ink = |line| self.face.ink(line, self.size, 0.0).width();
        let width = words.split('\n').map(ink).fold(0.0, f64::max);
        let room = top_width(1.0) - 2.0 * WORD_INSET;
        let whole = self.words_at_scale(words, 1.0);
        if width <= room {
            whole.into()
        } else {
            Legend::from(self.words_at_scale(words, room / width)).wide(WIDE, whole)
        }
    }

    /// Lines in the middle, as a block where other words are.
    fn words_at_scale(&self, words: &str, scale: f64) -> Form {
        let size = self.size * scale;
        let lines = words.split('\n');
        let last = lines.clone().count() - 1;
        let items = lines.enumerate().map(|(line, text)| {
            let down = (line as f64 - last as f64 / 2.0) * LINE_PITCH * scale;
            let ink = self.face.ink(text, size, 0.0);
            self.in_middle(text, size, down - WORD_RISE - ink.center().y)
        });
        Form::new(items.collect::<Vec<_>>())
    }

    /// Text in the middle, its baseline this far below it.
    fn in_middle(&self, text: &str, size: f64, baseline: f64) -> Item {
        // It hangs by the middle of its capitals.
        let down = baseline - self.face.cap(size) / 2.0;
        Item::new(self.face.text(text, size))
            .at(Anchor::Middle)
            .offset(0.0, down)
    }

    /// Caps over 英数, on the left as other words are.
    fn caps_lock(&self, latin: &Type) -> Legend {
        let under = "英数";
        let height = CAPS_DROP + KANJI;
        let top = -WORD_RISE - height / 2.0;
        let caps = latin.item("Caps", MODIFIER_CAP);
        let ink = self.face.ink(under, self.size, 0.0);
        let items = [
            caps.offset(0.0, top + MODIFIER_CAP / 2.0),
            self.in_middle(under, self.size, top + CAPS_DROP - ink.y0),
        ]
        .map(|item| item.at(Anchor::MiddleLeft));
        let form = |inset| Form::new(items.clone()).inset(inset, 0.0).spacing(TRACKING);
        Legend::from(form(WORD_INSET)).wide(WIDE, form(WIDE_INSET))
    }

    /// 半 at the top left and 全 at the bottom right, with a stroke between them.
    fn zenkaku(&self) -> Form {
        let kanji = |text, left, baseline| {
            let text = self.face.text(text, self.size);
            let face = &self.face;
            face.on_baseline(text, self.size, Anchor::TopLeft, left, baseline)
        };
        let ink = |text| self.face.ink(text, self.size, 0.0);
        let (half, full) = (ink("半"), ink("全"));
        Form::new([
            kanji("半", 2.07, 3.01 - half.y0),
            kanji("全", 8.81 - full.width(), 10.81 - full.y1),
            Item::new(BuiltinIcon::ZenkakuSlash).inset(1.85, 3.23),
        ])
    }
}
