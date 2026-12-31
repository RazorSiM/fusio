//! Words in the middle of the cap: modifiers, navigation, the F row and any text.

use kurbo::Vec2;

use super::{Faces, TRACKING, WORD, letter};
use crate::profile::ProfileId;
use crate::surface::Anchor;
use crate::surface::fonts::FontError;
use crate::surface::icons::BuiltinIcon;
use crate::surface::legends::ModifierForm;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::model::{Form, Item, Legend, LegendSet, SpecialCap};
use crate::surface::legends::standard::enters::{
    BIG_ENTER_ROW, BIG_ENTER_SHIFT, ISO_ROW, ISO_SHIFT, everywhere, moved,
};
use crate::surface::legends::standard::typeset::Type;
use crate::surface::legends::standard::words::{ARROWS, KeyIcon, WORDS, Word, function_keys};

/// From one baseline of a word in two lines to the next.
const LINE_PITCH: f64 = 3.4;
/// The least room at both sides of a word. One that has less is smaller.
const MARGIN: f64 = 0.6;
/// The same for a longer word that is there to choose.
const LONG_MARGIN: f64 = 0.8;
/// The smallest that words get, of their usual size.
const SMALLEST: f64 = 0.8;
/// The widths in units from which more may fit.
const STEPS: [f64; 6] = [1.25, 1.5, 1.75, 2.0, 2.25, 2.75];
/// The width of the raised part of a stepped Caps Lock.
const RAISED: f64 = 1.25;
/// Between an icon and its word.
const GAP: f64 = 1.0;

/// What keys print: their legend, the word, and a longer one where that fits.
const CAPITALS: [(&str, &str, Option<&str>); 30] = [
    ("Esc", "ESC", None),
    ("Tab", "TAB", None),
    ("Caps Lock", "CAPS\nLOCK", Some("CAPS LOCK")),
    ("Shift", "SHIFT", None),
    ("Ctrl", "CTRL", Some("CONTROL")),
    ("Alt", "ALT", None),
    ("AltGr", "ALT\nGR", Some("ALT GR")),
    ("Win", "SUPER", None),
    ("Super", "SUPER", None),
    ("Option", "OPT", Some("OPTION")),
    ("Command", "CMD", Some("COMMAND")),
    ("Menu", "MENU", None),
    ("Fn", "FN", None),
    ("Enter", "ENTER", None),
    ("Backspace", "BACK\nSPACE", Some("BACKSPACE")),
    ("Insert", "INS", None),
    ("Home", "HOME", None),
    ("Page Up", "PGUP", None),
    ("Delete", "DEL", None),
    ("End", "END", None),
    ("Page Down", "PGDN", None),
    ("Print Screen", "PRINT", None),
    ("Scroll Lock", "SCR\nLOCK", None),
    ("Pause", "PAUSE", None),
    ("Num Lock", "NUM\nLOCK", None),
    ("Num Enter", "ENTER", None),
    ("System", "SYS", Some("SYSTEM")),
    ("Code", "CODE", None),
    ("Lower", "LOWER", None),
    ("Raise", "RAISE", None),
];

/// The words of a key.
fn capitals(id: &str) -> (&'static str, Option<&'static str>) {
    let words = CAPITALS.iter().find(|(name, ..)| *name == id);
    let (_, short, long) = words.expect("every word has its capitals");
    (short, *long)
}

/// Any text: a single character as a letter, else words in as many lines as it has.
/// In a chosen face if `face` is `Some`.
pub fn literal_with_face(
    text: &str,
    context: &LegendContext,
    profile: ProfileId,
    face: Option<crate::surface::legends::model::Typeface>,
) -> Result<Legend, FontError> {
    let mut characters = text.chars();
    let single = matches!((characters.next(), characters.next()), (Some(_), None));
    if let Some(face) = face {
        let own = Type::with_face(context, profile, face)?;
        return Ok(if single {
            everywhere(letter(&own, text.chars().next().unwrap()))
        } else {
            words(&own, text)
        });
    }
    let faces = Faces::new(context, profile)?;
    Ok(if single {
        everywhere(letter(&faces.letters, text.chars().next().unwrap()))
    } else {
        words(&faces.words, text)
    })
}

/// Add the words, the arrows and the F row to a set, each word in the form that `form` says.
pub fn add(set: &mut LegendSet, face: &Type, form: impl Fn(&Word) -> ModifierForm) {
    for (id, icon, _) in ARROWS {
        set.insert(id.to_owned(), everywhere(icon_at(icon, 0.0)));
    }
    for id in function_keys() {
        let legend = words(face, &id);
        set.insert(id, legend);
    }
    for word in WORDS {
        let text = in_text(face, word);
        let legend = match (form(word), word.icon) {
            (ModifierForm::Icon, Some(icon)) => in_icon(icon),
            (ModifierForm::Both, Some(icon)) => in_both(face, word, icon, text),
            (ModifierForm::Text, _) | (_, None) => text,
        };
        set.insert(word.id.to_owned(), legend);
    }
}

// -------------------------------------------------------------------------------- as a word

/// How wide the ink of words is.
fn width(face: &Type, text: &str) -> f64 {
    let size = face.size(WORD);
    let lines = text.split('\n').map(|line| face.ink(line, size, TRACKING));
    lines.map(|ink| ink.width()).fold(0.0, f64::max)
}

/// Words on a cap that has the top of one of this width. They are smaller if they have to be.
fn on_width(face: &Type, text: &str, units: f64) -> Form {
    let room = face.top_width(units) - 2.0 * MARGIN;
    let scale = (room / width(face, text)).clamp(SMALLEST, 1.0);
    let text = face.text(text, face.size(WORD * scale));
    let item = Item::new(text.pitch(LINE_PITCH * scale)).at(Anchor::Middle);
    Form::from(item).spacing(TRACKING * scale)
}

/// Any words on every cap.
fn words(face: &Type, text: &str) -> Legend {
    longest(face, text, None)
}

/// Words on every cap, and longer ones from the width on where those fit.
fn longest(face: &Type, short: &str, long: Option<&str>) -> Legend {
    let on = |units: f64| {
        let fits = |long: &&str| {
            units > 1.0 && width(face, long) + 2.0 * LONG_MARGIN <= face.top_width(units)
        };
        on_width(face, long.filter(fits).unwrap_or(short), units)
    };
    let row = |units, shift| moved(on(units), Vec2::new(shift, 0.0));
    let mut form = on(1.0);
    let mut legend = Legend::from(form.clone())
        .on(SpecialCap::Stepped, on(RAISED))
        .on(SpecialCap::Iso, row(ISO_ROW, ISO_SHIFT))
        .on(SpecialCap::BigEnter, row(BIG_ENTER_ROW, BIG_ENTER_SHIFT));
    for step in STEPS {
        let next = on(step);
        if next != form {
            legend = legend.wide(step, next.clone());
            form = next;
        }
    }
    legend
}

fn in_text(face: &Type, word: &Word) -> Legend {
    let (short, long) = capitals(word.id);
    longest(face, short, long)
}

// ------------------------------------------------------------------------------- as an icon

fn icon_at(icon: BuiltinIcon, right: f64) -> Item {
    Item::new(icon).at(Anchor::Middle).offset(right, 0.0)
}

fn in_icon(key: KeyIcon) -> Legend {
    let on = |icon| Form::from(icon_at(icon, 0.0));
    let shifted = |icon, by| moved(on(icon), Vec2::new(by, 0.0));
    match key {
        KeyIcon::Tab => everywhere(on(BuiltinIcon::TabBoth)),
        KeyIcon::CapsLock => everywhere(on(BuiltinIcon::Caps)),
        KeyIcon::Shift => everywhere(on(BuiltinIcon::Shift)),
        KeyIcon::Backspace => everywhere(on(BuiltinIcon::Backspace)),
        KeyIcon::Enter => Legend::from(on(BuiltinIcon::EnterShort))
            .wide(2.0, on(BuiltinIcon::Enter))
            .on(SpecialCap::Iso, shifted(BuiltinIcon::EnterTall, ISO_SHIFT))
            .on(
                SpecialCap::BigEnter,
                shifted(BuiltinIcon::EnterTall, BIG_ENTER_SHIFT),
            ),
        KeyIcon::NumpadEnter => Legend::from(on(BuiltinIcon::EnterShort))
            .on(SpecialCap::Tall, on(BuiltinIcon::EnterNum)),
        KeyIcon::Modifier(icon) => everywhere(on(icon)),
    }
}

/// A key as its icon and the longest of its words that fits beside it, both in the middle. As `text`
/// on caps without room for that.
fn in_both(face: &Type, word: &Word, key: KeyIcon, text: Legend) -> Legend {
    let icon = match key {
        KeyIcon::Tab => BuiltinIcon::TabSmall,
        KeyIcon::CapsLock => BuiltinIcon::Caps,
        KeyIcon::Shift => BuiltinIcon::Shift,
        KeyIcon::Backspace => BuiltinIcon::BackspaceSmall,
        KeyIcon::Enter | KeyIcon::NumpadEnter => BuiltinIcon::EnterSmall,
        KeyIcon::Modifier(icon) => icon,
    };
    let icon_width = icon.icon().size.width;
    let (short, long) = capitals(word.id);
    let beside = |step: f64| {
        let room = face.top_width(step) - 2.0 * LONG_MARGIN - icon_width - GAP;
        let mut words = long.into_iter().chain([short]);
        let word = words.find(|word| width(face, word) <= room)?;
        let word_width = width(face, word);
        let half = (icon_width + GAP + word_width) / 2.0;
        let item = Item::new(face.text(word, face.size(WORD)).pitch(LINE_PITCH));
        let items = [
            icon_at(icon, icon_width / 2.0 - half),
            item.at(Anchor::Middle).offset(half - word_width / 2.0, 0.0),
        ];
        Some(Form::new(items).spacing(TRACKING))
    };
    let legend = STEPS.into_iter().fold(text, |legend, step| {
        beside(step).map_or(legend.clone(), |form| legend.wide(step, form))
    });
    // The narrower row of an ISO Enter, and that of a Big Enter.
    let enters = [
        (SpecialCap::Iso, ISO_ROW, ISO_SHIFT),
        (SpecialCap::BigEnter, BIG_ENTER_ROW, BIG_ENTER_SHIFT),
    ];
    enters.into_iter().fold(legend, |legend, (cap, step, by)| {
        beside(step).map_or(legend.clone(), |form| {
            legend.on(cap, moved(form, Vec2::new(by, 0.0)))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_has_its_capitals() {
        let words: Vec<&str> = WORDS.iter().map(|word| word.id).collect();
        assert_eq!(CAPITALS.map(|(id, ..)| id).as_slice(), words);
    }
}
