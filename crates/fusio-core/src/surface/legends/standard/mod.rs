//! The standard legends: every key of the usual layouts, as a kit's options ask for them.
//!
//! They are laid out by the ink of their type, in the [style](LegendStyle) of the caps' profile. A
//! keyset that brings a face of its own gets the same sizes and places.
//!
//! - `latin`, `numpad`, `words` and `japanese`: the keys of every set.
//! - `kana`, `hangul` and `alphabets`: the scripts that print beside or instead of the Latin
//!   letters.
//! - `numbers` and `typeset`: the measures they share, and how type is placed by its ink. These are
//!   for the corner of tops as wide as those of Cherry profile caps.
//! - `centred`: the same keys in the middle of spherical caps.

mod alphabets;
mod centred;
mod enters;
mod hangul;
mod japanese;
mod kana;
mod latin;
mod names;
mod numbers;
mod numpad;
mod typeset;
mod words;

use std::borrow::Cow;
use std::collections::BTreeSet;

pub use self::latin::{KeySpec, parse_key_spec};
pub use self::names::{LegendName, is_literal, names, own_name};

use self::typeset::Type;
use self::words::{WORDS, Word};
use super::context::LegendContext;
use super::error::LegendError;
use super::model::{Legend, LegendSet, Typeface};
use super::{ModifierForm, Script};
use crate::profile::ProfileId;
use crate::profile::design::LegendStyle;
use crate::schema::LegendOptions;
use crate::surface::fonts::{BundledFont, FontError};
use crate::{JsonPath, ValidationError};

/// Starts a legend that is any text, as in `text:Macro`.
pub const TEXT: &str = "text:";
/// Starts a dynamic letter, stacked, or `AltGr` keycap legend, as in `key:Ă`, `key:é 2 ~`, or `key:C €`.
pub const KEY: &str = "key:";

/// Other names of standard legends.
const ALIASES: [(&str, &str); 9] = [
    ("Control", "Ctrl"),
    ("Return", "Enter"),
    ("Del", "Delete"),
    ("Ins", "Insert"),
    ("PgUp", "Page Up"),
    ("PgDn", "Page Down"),
    ("PrtSc", "Print Screen"),
    ("Break", "Pause"),
    ("App", "Menu"),
];

/// The legends that print nothing.
const BLANK: [&str; 2] = ["Space", "Blank"];

/// The face that legends for a profile's caps have if the keyset does not choose one, for words.
#[must_use]
pub fn usual_face(profile: ProfileId) -> Typeface {
    match profile.profile().legends {
        LegendStyle::Corner => BundledFont::FusioSans.into(),
        LegendStyle::Centred => centred::bundled(centred::WORD_WEIGHT),
    }
}

/// The bundled face of a script beside the Latin legends, if the keyset does not choose one. `None`
/// for an alphabet, which has that of the Latin legends.
#[must_use]
pub fn usual_script_face(profile: ProfileId, script: Script) -> Option<BundledFont> {
    match (script, profile.profile().legends) {
        (Script::Hiragana | Script::Katakana, LegendStyle::Centred) => Some(centred::KANA_BESIDE),
        (Script::Hiragana, LegendStyle::Corner) => Some(kana::bundled(false)),
        (Script::Katakana, LegendStyle::Corner) => Some(kana::bundled(true)),
        (Script::Hangul, _) => Some(BundledFont::NotoSansKr),
        (Script::Cyrillic | Script::Greek | Script::GreekFull, _) => None,
    }
}

/// The primary character that a standard legend prints in `script`, if that script maps it.
#[must_use]
pub fn script_sample(legend: &str, script: Script) -> Option<char> {
    match script {
        Script::Hiragana | Script::Katakana => {
            if script == Script::Katakana && legend == japanese::ZENKAKU {
                return Some('半');
            }
            let (_, ch, _) = kana::KEYS.iter().find(|&&(id, _, _)| id == legend)?;
            if script == Script::Katakana && ('\u{3041}'..='\u{3096}').contains(ch) {
                char::from_u32(*ch as u32 + 0x60)
            } else {
                Some(*ch)
            }
        }
        Script::Hangul => {
            if let Some(&(_, ch, _)) = hangul::KEYS.iter().find(|&&(id, _, _)| id == legend) {
                return Some(ch);
            }
            if legend == "\\" {
                return Some('₩');
            }
            hangul::LANGUAGE_KEYS
                .iter()
                .find(|&&(id, _, _)| id == legend)
                .and_then(|&(_, _, own)| own.chars().next())
        }
        Script::Cyrillic | Script::Greek | Script::GreekFull => {
            let alphabet = alphabets::of(script)?;
            alphabet
                .on_key(legend)
                .or_else(|| alphabet.shifted_on(legend))
        }
    }
}

/// Distinct font-rendered characters used by `script` (excluding SVG-icon marks such as kana
/// voicing squares `゛` and `゜`).
#[must_use]
pub fn script_font_chars(script: Script) -> BTreeSet<char> {
    let mut chars = BTreeSet::new();
    match script {
        Script::Hiragana | Script::Katakana => {
            for &(_, ch, _) in kana::KEYS {
                if matches!(ch, '゛' | '゜') {
                    continue;
                }
                let mapped =
                    if script == Script::Katakana && ('\u{3041}'..='\u{3096}').contains(&ch) {
                        char::from_u32(ch as u32 + 0x60).unwrap_or(ch)
                    } else {
                        ch
                    };
                chars.insert(mapped);
            }
            if script == Script::Katakana {
                chars.extend(['半', '/', '全']);
            }
        }
        Script::Hangul => {
            for &(_, plain, shifted) in &hangul::KEYS {
                chars.insert(plain);
                if let Some(ch) = shifted {
                    chars.insert(ch);
                }
            }
            for (_, _, own) in hangul::LANGUAGE_KEYS {
                chars.extend(own.chars());
            }
        }
        Script::Cyrillic | Script::Greek | Script::GreekFull => {
            if let Some(alphabet) = alphabets::of(script) {
                alphabet.font_chars(&mut chars);
            }
        }
    }
    chars
}

/// The standard legends as a kit prints them on caps of a profile, or what is wrong with its options,
/// in `file`.
///
/// A legend with a character that its face lacks is there all the same:
/// [`Legend::problems`] says so, and only matters if a key prints it.
pub fn standard(
    options: &LegendOptions,
    profile: ProfileId,
    context: &LegendContext,
    file: &str,
) -> Result<LegendSet, ValidationError> {
    let forms = Forms::new(options, file)?;
    let set = match profile.profile().legends {
        LegendStyle::Corner => print(options, &forms, context, profile),
        LegendStyle::Centred => centred::print(options, &forms, context, profile),
    };
    set.map(with_aliases).map_err(|error| {
        error
            .diagnostic(file, JsonPath::root().key("legends"))
            .into()
    })
}

fn print(
    options: &LegendOptions,
    forms: &Forms,
    context: &LegendContext,
    profile: ProfileId,
) -> Result<LegendSet, FontError> {
    let mut set = LegendSet::new();
    let latin = Type::latin(context, profile, usual_face(profile))?;
    latin::add(&mut set, &latin);
    numpad::add(&mut set, &latin);
    words::add(&mut set, &latin, |word| forms.of(word.id));
    japanese::add(&mut set, &latin)?;
    if forms.of("Caps Lock") != ModifierForm::Text {
        set.insert(japanese::CAPS_LOCK.to_owned(), set["Caps Lock"].clone());
    }
    let only = options.script_only;
    match options.script {
        Some(script @ (Script::Hiragana | Script::Katakana)) => {
            let style = kana::Style {
                katakana: script == Script::Katakana,
                small: options.small_kana,
                only,
            };
            kana::add(&mut set, &latin, style)?;
            if style.katakana && only && options.mods == ModifierForm::Icon {
                set.insert("Esc".to_owned(), kana::escape().into());
            }
        }
        Some(Script::Hangul) => hangul::add(&mut set, &latin, only)?,
        Some(script) => {
            let own = latin.own_script(script)?;
            if let Some(alphabet) = alphabets::of(script) {
                alphabets::add(&mut set, own.as_ref().unwrap_or(&latin), alphabet, only);
            }
        }
        None => {}
    }
    Ok(set)
}

/// A set with the legends that print nothing, and the other names.
fn with_aliases(mut set: LegendSet) -> LegendSet {
    for id in BLANK {
        set.insert(id.to_owned(), Legend::default());
    }
    for (alias, id) in ALIASES {
        set.insert(alias.to_owned(), set[id].clone());
    }
    set
}

/// Print items over every form of a legend of the set.
fn add_sub(set: &mut LegendSet, id: &str, sub: impl Into<Legend>) {
    if let Some(legend) = set.get_mut(id) {
        *legend = legend.with_sub(&sub.into());
    }
}

// ------------------------------------------------------------------------------ keys' legends

/// The legend a key names on a cap of a profile: one of the set, after `key:` a standard keycap
/// legend (or dynamically typeset stacked/`AltGr` key), or after `text:` one of the set or else
/// the text itself.
pub fn find<'a>(
    set: &'a LegendSet,
    id: &str,
    profile: ProfileId,
    context: &LegendContext,
) -> Result<Cow<'a, Legend>, LegendError> {
    if let Some(legend) = set.get(id) {
        return Ok(Cow::Borrowed(legend));
    }
    if let Some(spec) = id.strip_prefix(KEY) {
        if let Some(legend) = set.get(spec) {
            return Ok(Cow::Borrowed(legend));
        }
        if let Some(parsed) = parse_key_spec(spec) {
            return Ok(Cow::Owned(key_legend(parsed, profile, context)?));
        }
        return Err(LegendError::UnknownLegend {
            name: id.to_owned(),
        });
    }
    if let Some(text) = id.strip_prefix(TEXT) {
        if let Some(legend) = set.get(text) {
            return Ok(Cow::Borrowed(legend));
        }
        if !text.trim().is_empty() {
            return Ok(Cow::Owned(literal(text, profile, context)?));
        }
    }
    Err(LegendError::UnknownLegend {
        name: id.to_owned(),
    })
}

/// Typeset a dynamic [`KeySpec`] (from `key:...`) in the profile's standard keycap style.
pub fn key_legend(
    spec: KeySpec,
    profile: ProfileId,
    context: &LegendContext,
) -> Result<Legend, FontError> {
    if profile.profile().legends == LegendStyle::Centred {
        return centred::typeset_key(spec, context, profile);
    }
    let latin = Type::latin(context, profile, usual_face(profile))?;
    Ok(latin::typeset_key(&latin, spec))
}

/// Any text as the standard legends would print it: a single character as a letter, else as the
/// words of a modifier, a line for each of its lines.
pub fn literal(
    text: &str,
    profile: ProfileId,
    context: &LegendContext,
) -> Result<Legend, FontError> {
    literal_with_face(text, profile, context, None)
}

/// The same in a chosen face, if `face` is `Some`.
pub fn literal_with_face(
    text: &str,
    profile: ProfileId,
    context: &LegendContext,
    face: Option<Typeface>,
) -> Result<Legend, FontError> {
    if profile.profile().legends == LegendStyle::Centred {
        return centred::literal_with_face(text, context, profile, face);
    }
    let latin = match face {
        Some(face) => Type::with_face(context, profile, face)?,
        None => Type::latin(context, profile, usual_face(profile))?,
    };
    let mut characters = text.chars();
    Ok(match (characters.next(), characters.next()) {
        (Some(character), None) => latin::letter(&latin, character).into(),
        _ => words::words(&latin, text, numbers::WORD_RISE),
    })
}

// ----------------------------------------------------------------------------------- options

/// The legends that can print as an icon.
#[must_use]
pub fn icon_names() -> Vec<&'static str> {
    let words = WORDS.iter().filter(|word| word.icon.is_some());
    words.map(|word| word.id).collect()
}

/// Whether a legend, by its name or an alias, can print as an icon.
#[must_use]
pub fn has_icon(id: &str) -> bool {
    icon_word(id).is_some()
}

/// The word that a legend prints and that has an icon.
fn icon_word(id: &str) -> Option<&'static Word> {
    let alias = ALIASES.iter().find(|(alias, _)| *alias == id);
    let id = alias.map_or(id, |(_, id)| id);
    WORDS
        .iter()
        .find(|word| word.id == id && word.icon.is_some())
}

/// How each key that has an icon prints.
struct Forms {
    /// Where an option does not say otherwise.
    default: ModifierForm,
    icons: BTreeSet<&'static str>,
    both: BTreeSet<&'static str>,
}

impl Forms {
    /// Read a kit's options, or say everything that is wrong with them.
    fn new(options: &LegendOptions, file: &str) -> Result<Self, ValidationError> {
        let root = JsonPath::root().key("legends");
        let mut problems = ValidationError::new();
        let mut named = |ids: &[String], list: &str| {
            let mut words = BTreeSet::new();
            for (index, id) in ids.iter().enumerate() {
                if let Some(word) = icon_word(id) {
                    words.insert(word.id);
                } else {
                    let error = LegendError::NoIcon { name: id.clone() };
                    problems.push(error.diagnostic(file, root.key(list).index(index)));
                }
            }
            words
        };
        let forms = Self {
            default: options.mods,
            icons: named(&options.icons, "icons"),
            both: named(&options.both, "both"),
        };
        for name in forms.icons.intersection(&forms.both) {
            let error = LegendError::TwoForms { name };
            problems.push(error.diagnostic(file, root.clone()));
        }
        let kana = matches!(options.script, Some(Script::Hiragana | Script::Katakana));
        if options.small_kana && !kana {
            let error = LegendError::SmallKanaWithoutKana;
            problems.push(error.diagnostic(file, root.key("small_kana")));
        }
        if options.script_only && options.script.is_none() {
            let error = LegendError::ScriptOnlyWithoutScript;
            problems.push(error.diagnostic(file, root.key("script_only")));
        }
        problems.into_result(forms)
    }

    fn of(&self, id: &str) -> ModifierForm {
        if self.icons.contains(id) {
            ModifierForm::Icon
        } else if self.both.contains(id) {
            ModifierForm::Both
        } else {
            self.default
        }
    }
}
