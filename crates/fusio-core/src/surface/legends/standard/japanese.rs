//! The keys only Japanese layouts have: input modes in kanji and kana.

use super::centred;
use super::enters::{everywhere, on_enters};
use super::numbers::{TRACKING, WIDE, WIDE_INSET, WORD_INSET, WORD_RISE};
use super::typeset::Type;
use super::words::{BIG_ENTER_PLACE, ISO_PLACE};
use crate::surface::Anchor;
use crate::surface::fonts::{BundledFont, FontError};
use crate::surface::icons::BuiltinIcon;
use crate::surface::legends::model::{
    Form, Item, Legend, LegendSet, MODIFIER_CAP, SpecialCap, Typeface,
};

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

/// As heavy as the Latin words of Cherry profile caps.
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
    let bold = Typeface {
        weight: Some(WEIGHT),
        ..BundledFont::NotoSansJp.into()
    };
    let kanji = Kanji::new(latin, bold)?;
    for (id, word, _) in WORDS {
        set.insert(id.to_owned(), everywhere(kanji.words(word)));
    }
    set.insert(CAPS_LOCK.to_owned(), kanji.caps_lock(latin));
    let zenkaku = on_enters(kanji.zenkaku().into(), &kanji.zenkaku_centred().into());
    set.insert(ZENKAKU.to_owned(), zenkaku);
    Ok(())
}

/// Add the Japanese keys to a set of spherical caps, where everything is in the middle, in the round
/// face of the kana there. `caps` is the word that has 英数 under it.
pub fn add_centred(set: &mut LegendSet, latin: &Type, caps: Item) -> Result<(), FontError> {
    let kanji = Kanji {
        rise: 0.0,
        ..Kanji::new(latin, BundledFont::RoundedMplus)?
    };
    for (id, word, _) in WORDS {
        set.insert(id.to_owned(), everywhere(kanji.words(word)));
    }
    // The middles of the two are as far from each other as those of any two lines.
    let ink = kanji.face.ink("英数", kanji.size, 0.0);
    let under = kanji.in_middle("英数", kanji.size, LINE_PITCH / 2.0 - ink.center().y);
    let two = Form::new([caps.offset(0.0, -LINE_PITCH / 2.0), under]).spacing(centred::TRACKING);
    set.insert(CAPS_LOCK.to_owned(), everywhere(two));
    set.insert(ZENKAKU.to_owned(), everywhere(kanji.zenkaku_centred()));
    Ok(())
}

struct Kanji<'a> {
    face: Type<'a>,
    size: f64,
    /// How far words stand above the middle.
    rise: f64,
}

impl<'a> Kanji<'a> {
    fn new(latin: &Type<'a>, face: impl Into<Typeface>) -> Result<Self, FontError> {
        let face = latin.named(face)?;
        let size = KANJI / face.ink(ALL_KANJI, 1.0, 0.0).height();
        Ok(Self {
            face,
            size,
            rise: WORD_RISE,
        })
    }

    /// Words in the middle of the cap. If they are too wide for the narrowest, they are smaller
    /// there.
    fn words(&self, words: &str) -> Legend {
        let ink = |line| self.face.ink(line, self.size, 0.0).width();
        let width = words.split('\n').map(ink).fold(0.0, f64::max);
        let room = self.face.top_width(1.0) - 2.0 * WORD_INSET;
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
            self.in_middle(text, size, down - self.rise - ink.center().y)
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
        Legend::from(form(WORD_INSET))
            .wide(WIDE, form(WIDE_INSET))
            .on(SpecialCap::Iso, form(ISO_PLACE.0))
            .on(SpecialCap::BigEnter, form(BIG_ENTER_PLACE.0))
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

    /// The same round the middle of the cap.
    fn zenkaku_centred(&self) -> Form {
        /// How far the middles of the two are from it, to the sides and to the back and front.
        const APART: (f64, f64) = (2.1, 2.4);
        let kanji = |text, side: f64| {
            let ink = self.face.ink(text, self.size, 0.0);
            let item = self.in_middle(text, self.size, side * APART.1 - ink.center().y);
            let down = item.offset.y;
            item.offset(side * APART.0, down)
        };
        Form::new([
            kanji("半", -1.0),
            kanji("全", 1.0),
            Item::new(BuiltinIcon::ZenkakuSlash).at(Anchor::Middle),
        ])
    }
}
