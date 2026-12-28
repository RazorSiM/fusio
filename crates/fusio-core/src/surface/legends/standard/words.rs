//! Modifiers, navigation and the F row: a word, an icon, or both.

use super::numbers::{FUNCTION_RISE, TRACKING, WIDE, WIDE_INSET, WORD_INSET, WORD_RISE};
use super::typeset::Type;
use crate::surface::Anchor;
use crate::surface::icons::BuiltinIcon;
use crate::surface::legends::ModifierForm;
use crate::surface::legends::model::{Form, Item, Legend, LegendSet, MODIFIER_CAP, SpecialCap};

/// From one baseline of a word in two lines to the next.
const LINE_PITCH: f64 = 4.19;
/// Where words are on an ISO Enter and on a Big Enter: how far from the left edge, and the capital line
/// of one from the back edge.
pub const ISO_PLACE: (f64, f64) = (8.30, 15.18);
pub const BIG_ENTER_PLACE: (f64, f64) = (19.91, 16.29);
/// The widths in units from which a longer word, or an icon with a word, may fit.
const STEPS: [f64; 6] = [1.25, 1.5, 1.75, 2.0, 2.25, 2.75];
/// How many keys the F row can have.
const FUNCTION_KEYS: u32 = 24;

/// A key that prints a word.
#[derive(Debug, Clone, Copy)]
pub struct Word {
    pub id: &'static str,
    pub short: &'static str,
    /// What it prints instead where that fits.
    pub long: Option<&'static str>,
    pub icon: Option<KeyIcon>,
    /// How far above the middle it stands.
    rise: f64,
}

/// The icon a key can print. The keys whose icons have places of their own are named; the others'
/// icon is in the middle, or before the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyIcon {
    Tab,
    CapsLock,
    Shift,
    Backspace,
    Enter,
    NumpadEnter,
    Modifier(BuiltinIcon),
}

impl Word {
    const fn new(id: &'static str, short: &'static str) -> Self {
        Self {
            id,
            short,
            long: None,
            icon: None,
            rise: WORD_RISE,
        }
    }

    const fn or(self, long: &'static str) -> Self {
        Self {
            long: Some(long),
            ..self
        }
    }

    const fn icon(self, icon: KeyIcon) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }

    const fn rise(self, rise: f64) -> Self {
        Self { rise, ..self }
    }
}

const CTRL: KeyIcon = KeyIcon::Modifier(BuiltinIcon::Ctrl);
const ALT: KeyIcon = KeyIcon::Modifier(BuiltinIcon::Option);
const SUPER: KeyIcon = KeyIcon::Modifier(BuiltinIcon::Super);
const COMMAND: KeyIcon = KeyIcon::Modifier(BuiltinIcon::Command);

pub const WORDS: &[Word] = &[
    Word::new("Esc", "Esc").rise(0.78),
    Word::new("Tab", "Tab").icon(KeyIcon::Tab),
    Word::new("Caps Lock", "Caps\nLock")
        .or("Caps Lock")
        .icon(KeyIcon::CapsLock),
    Word::new("Shift", "Shift").icon(KeyIcon::Shift),
    Word::new("Ctrl", "Ctrl").or("Control").icon(CTRL),
    Word::new("Alt", "Alt").icon(ALT),
    Word::new("AltGr", "AltGr").or("Alt Gr").icon(ALT),
    Word::new("Win", "Super").icon(SUPER),
    Word::new("Super", "Super").icon(SUPER),
    Word::new("Option", "Option").icon(ALT),
    Word::new("Command", "Cmd").or("Command").icon(COMMAND),
    Word::new("Menu", "Menu"),
    Word::new("Fn", "Fn"),
    Word::new("Enter", "Enter").icon(KeyIcon::Enter).rise(0.0),
    Word::new("Backspace", "Back")
        .or("Backspace")
        .icon(KeyIcon::Backspace),
    Word::new("Insert", "Insert"),
    Word::new("Home", "Home"),
    Word::new("Page Up", "PgUp"),
    Word::new("Delete", "Delete"),
    Word::new("End", "End"),
    Word::new("Page Down", "PgDn"),
    Word::new("Print Screen", "Print"),
    Word::new("Scroll Lock", "Scroll\nLock"),
    Word::new("Pause", "Pause"),
    Word::new("Num Lock", "Num\nLock"),
    Word::new("Num Enter", "Enter")
        .icon(KeyIcon::NumpadEnter)
        .rise(0.0),
    Word::new("System", "Sys").or("System"),
    Word::new("Code", "Code"),
    Word::new("Lower", "Lower"),
    Word::new("Raise", "Raise"),
];

/// The arrow keys, each with its icon and how far that is from the left and the back edge.
pub const ARROWS: [(&str, BuiltinIcon, (f64, f64)); 4] = [
    ("Up", BuiltinIcon::Up, (0.60, 1.70)),
    ("Down", BuiltinIcon::Down, (0.60, 1.70)),
    ("Left", BuiltinIcon::Left, (0.64, 4.60)),
    ("Right", BuiltinIcon::Right, (0.64, 4.60)),
];

/// The names of the F row's keys, which are also what they print.
pub fn function_keys() -> impl Iterator<Item = String> {
    (1..=FUNCTION_KEYS).map(|number| format!("F{number}"))
}

/// Add the words, the arrows and the F row to a set, each word in the form that `form` says.
pub fn add(set: &mut LegendSet, latin: &Type, form: impl Fn(&Word) -> ModifierForm) {
    for (id, icon, place) in ARROWS {
        set.insert(id.to_owned(), icon_at(icon, place).into());
    }
    for id in function_keys() {
        let legend = words(latin, &id, FUNCTION_RISE);
        set.insert(id, legend);
    }
    for word in WORDS {
        let text = in_text(latin, word);
        let legend = match (form(word), word.icon) {
            (ModifierForm::Icon, Some(icon)) => in_icon(icon),
            (ModifierForm::Both, Some(icon)) => in_both(latin, word, icon, text),
            (ModifierForm::Text, _) | (_, None) => text,
        };
        set.insert(word.id.to_owned(), legend);
    }
}

// -------------------------------------------------------------------------------- as a word

/// Words from the left edge, this far above the middle. On an L they are clear of the corner that it
/// leaves out, where its Enter is.
pub fn words(latin: &Type, text: &str, rise: f64) -> Legend {
    let form = |inset| words_left(latin, text, inset, rise);
    Legend::from(form(WORD_INSET))
        .wide(WIDE, form(WIDE_INSET))
        .on(SpecialCap::Iso, form(ISO_PLACE.0))
        .on(SpecialCap::BigEnter, form(BIG_ENTER_PLACE.0))
}

/// Words, their ink this far from the left edge and their middle this far above the top's.
fn words_left(latin: &Type, text: &str, inset: f64, rise: f64) -> Form {
    let item = item(latin, text).at(Anchor::MiddleLeft).offset(0.0, -rise);
    Form::from(item).inset(inset, 0.0).spacing(TRACKING)
}

/// Words, their ink this far from the left edge and their capital line from the back edge.
pub fn words_at(latin: &Type, text: &str, (left, top): (f64, f64)) -> Form {
    Form::from(item(latin, text))
        .inset(left, top)
        .spacing(TRACKING)
}

fn item(latin: &Type, text: &str) -> Item {
    let text = latin.text(text, latin.size(MODIFIER_CAP));
    Item::new(text.pitch(LINE_PITCH))
}

/// How wide the ink of words is.
fn width(latin: &Type, text: &str) -> f64 {
    let size = latin.size(MODIFIER_CAP);
    let lines = text.split('\n').map(|line| latin.ink(line, size, TRACKING));
    lines.map(|ink| ink.width()).fold(0.0, f64::max)
}

fn in_text(latin: &Type, word: &Word) -> Legend {
    let legend = words(latin, word.short, word.rise);
    let legend = match word.long {
        Some(long) => {
            let room = width(latin, long) + 2.0 * WIDE_INSET;
            let fits = STEPS
                .into_iter()
                .find(|&step| room <= latin.top_width(step));
            fits.map_or(legend.clone(), |step| {
                legend.wide(step, words_left(latin, long, WIDE_INSET, word.rise))
            })
        }
        None => legend,
    };
    let at = |place| words_at(latin, word.short, place);
    match word.icon {
        Some(KeyIcon::CapsLock) => {
            let text = latin.text(word.short, latin.size(MODIFIER_CAP)).pitch(3.88);
            let stepped = Form::from(Item::new(text)).inset(0.46, 3.50).spacing(0.41);
            legend.on(SpecialCap::Stepped, stepped)
        }
        Some(CTRL) => {
            let long = word.long.unwrap_or(word.short);
            let stepped = words_left(latin, long, 1.98, word.rise);
            legend.on(SpecialCap::Stepped, stepped)
        }
        // Enter stands further in than other words.
        Some(KeyIcon::Enter | KeyIcon::NumpadEnter) => {
            let left = |inset| words_left(latin, word.short, inset, word.rise);
            Legend::from(left(1.55))
                .wide(WIDE, left(2.20))
                .on(SpecialCap::Iso, at(ISO_PLACE))
                .on(SpecialCap::BigEnter, at(BIG_ENTER_PLACE))
                .on(SpecialCap::Tall, at((1.28, 15.26)))
        }
        _ => legend,
    }
}

// ------------------------------------------------------------------------------- as an icon

fn icon_at(icon: BuiltinIcon, (left, top): (f64, f64)) -> Item {
    Item::new(icon).inset(left, top)
}

fn in_icon(key: KeyIcon) -> Legend {
    let at = |icon, left, top| icon_at(icon, (left, top));
    match key {
        KeyIcon::Tab => at(BuiltinIcon::TabBoth, 1.50, 2.52).into(),
        KeyIcon::CapsLock => Legend::from(at(BuiltinIcon::Caps, 1.63, 1.58))
            .on(SpecialCap::Stepped, at(BuiltinIcon::Caps, 1.28, 1.56)),
        KeyIcon::Shift => Legend::from(at(BuiltinIcon::Shift, 1.38, 1.52))
            .wide(1.25, at(BuiltinIcon::Shift, 1.34, 1.63))
            .wide(2.0, at(BuiltinIcon::Shift, 1.71, 1.55))
            .wide(2.5, at(BuiltinIcon::Shift, 1.96, 1.55)),
        KeyIcon::Backspace => Legend::from(at(BuiltinIcon::Backspace, 1.13, 4.98))
            .wide(1.5, at(BuiltinIcon::Backspace, 1.41, 4.57)),
        KeyIcon::Enter => Legend::from(at(BuiltinIcon::EnterShort, 0.27, 4.66))
            .wide(2.0, at(BuiltinIcon::Enter, 1.41, 4.12))
            .on(SpecialCap::Iso, at(BuiltinIcon::EnterTall, 8.94, 9.80))
            .on(
                SpecialCap::BigEnter,
                at(BuiltinIcon::EnterTall, 21.18, 9.57),
            ),
        KeyIcon::NumpadEnter => Legend::from(at(BuiltinIcon::EnterShort, 0.20, 4.51))
            .on(SpecialCap::Tall, at(BuiltinIcon::EnterNum, 1.40, 12.65)),
        KeyIcon::Modifier(icon) => Legend::from(Item::new(icon).at(Anchor::Middle)).wide(
            WIDE,
            Item::new(icon).at(Anchor::MiddleLeft).inset(2.37, 0.0),
        ),
    }
}

// --------------------------------------------------------------------- as an icon and a word

/// A key as its icon and its word on the caps with room for both, as `text` on the others.
fn in_both(latin: &Type, word: &Word, key: KeyIcon, text: Legend) -> Legend {
    let icon_width = |icon: BuiltinIcon| icon.icon().size.width;
    let form =
        |items: &[Item], left, top| Form::new(items.to_vec()).inset(left, top).spacing(TRACKING);
    match key {
        KeyIcon::Tab => {
            let items = [
                Item::new(BuiltinIcon::TabLeftSmall),
                item(latin, word.short).offset(-0.08, 4.42),
                Item::new(BuiltinIcon::TabSmall).offset(0.0, 8.24),
            ];
            text.wide(1.25, form(&items, 1.36, 1.24))
                .wide(1.5, form(&items, 2.00, 1.01))
        }
        KeyIcon::Shift => {
            let steps = [
                (1.25, (0.58, 2.89), 0.68),
                (1.75, (0.58, 2.55), 0.96),
                (2.0, (2.10, 3.49), 1.10),
                (2.5, (1.96, 3.49), 1.10),
            ];
            steps.into_iter().fold(text, |legend, (from, place, gap)| {
                let right = icon_width(BuiltinIcon::Shift) + gap;
                let items = [
                    Item::new(BuiltinIcon::Shift),
                    item(latin, word.short).offset(right, 1.98),
                ];
                legend.wide(from, form(&items, place.0, place.1))
            })
        }
        KeyIcon::Enter | KeyIcon::NumpadEnter => {
            // The word over the icon where a cap is narrow or tall, else beside it.
            let over = [
                item(latin, word.short),
                Item::new(BuiltinIcon::EnterSmall).offset(-0.04, 4.34),
            ];
            let right = icon_width(BuiltinIcon::EnterSmall) + 1.14;
            let beside = [
                Item::new(BuiltinIcon::EnterSmall),
                item(latin, word.short).offset(right, 0.08),
            ];
            Legend::from(form(&over, 1.64, 2.75))
                .wide(1.25, form(&over, 3.60, 2.79))
                .wide(1.5, form(&beside, 1.48, 5.43))
                .wide(1.75, form(&beside, 1.20, 5.42))
                .wide(2.0, form(&beside, 1.72, 5.50))
                .wide(2.25, form(&beside, 1.40, 5.46))
                .on(SpecialCap::Iso, form(&over, 8.70, 11.86))
                .on(SpecialCap::BigEnter, form(&over, 19.82, 12.53))
                .on(SpecialCap::Tall, form(&over, 1.00, 14.60))
        }
        KeyIcon::Backspace => {
            let icon = BuiltinIcon::BackspaceSmall;
            let form = |word| before(latin, icon, 0.62, word, 1.90);
            let narrow = text.for_width(1.0).clone();
            Legend::from(narrow)
                .wide(1.25, form(word.short))
                .wide(2.0, form(word.long.unwrap_or(word.short)))
        }
        KeyIcon::CapsLock => beside(latin, word, BuiltinIcon::Caps, &text),
        KeyIcon::Modifier(icon) => beside(latin, word, icon, &text),
    }
}

/// An icon, then the longest of a key's words that leaves as much room on the right as there is on
/// the left. On caps with no such word, the word alone.
fn beside(latin: &Type, word: &Word, icon: BuiltinIcon, text: &Legend) -> Legend {
    /// Between the icon and the word.
    const GAP: f64 = 1.0;
    STEPS.into_iter().fold(text.clone(), |legend, step| {
        let inset = text.for_width(step).inset.x;
        let room = latin.top_width(step) - 2.0 * inset - icon.icon().size.width - GAP;
        let mut words = word.long.into_iter().chain([word.short]);
        match words.find(|word| width(latin, word) <= room) {
            Some(word) => legend.wide(step, before(latin, icon, GAP, word, inset)),
            None => legend,
        }
    })
}

/// An icon this far from the left edge, and a word this far behind it.
fn before(latin: &Type, icon: BuiltinIcon, gap: f64, word: &str, inset: f64) -> Form {
    let item = |item: Item, right| item.at(Anchor::MiddleLeft).offset(right, -WORD_RISE);
    let items = [
        item(Item::new(icon), 0.0),
        item(self::item(latin, word), icon.icon().size.width + gap),
    ];
    Form::new(items).inset(inset, 0.0).spacing(TRACKING)
}
