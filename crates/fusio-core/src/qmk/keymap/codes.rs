//! What QMK's codes for keys print: `KC_GRV` is the legend `` ` ``.
//!
//! A keymap says what a key does, and not what is on its cap. So every name of one code gives the
//! same legend, also `KC_LCMD`, which is another name for `KC_LGUI`. Codes that no standard legend
//! is for, such as those for sound and light, give none.

use super::read::call;

/// Legends, and the names of their codes without the `KC_`, the short one first.
///
/// Letters, digits and function keys are not here: [`numbered`] has them.
const KEYS: &[(&str, &str)] = &[
    ("Esc", "ESC ESCAPE GESC"),
    ("Tab", "TAB"),
    ("Caps Lock", "CAPS CAPS_LOCK CLCK LCAP LOCKING_CAPS_LOCK"),
    (
        "Shift",
        "LSFT LEFT_SHIFT LSHIFT RSFT RIGHT_SHIFT RSHIFT LSPO RSPC",
    ),
    (
        "Ctrl",
        "LCTL LEFT_CTRL LCTRL RCTL RIGHT_CTRL RCTRL LCPO RCPC",
    ),
    ("Alt", "LALT LEFT_ALT LOPT RALT RIGHT_ALT ROPT LAPO RAPC"),
    // The right Alt under the name that it has where its cap says so.
    ("AltGr", "ALGR"),
    ("Win", "LGUI LEFT_GUI LCMD LWIN RGUI RIGHT_GUI RCMD RWIN"),
    ("Menu", "APP APPLICATION MENU"),
    ("Enter", "ENT ENTER RETURN SFTENT"),
    ("Backspace", "BSPC BACKSPACE BSPACE"),
    ("Space", "SPC SPACE"),
    ("Insert", "INS INSERT"),
    ("Delete", "DEL DELETE"),
    ("Home", "HOME"),
    ("End", "END"),
    ("Page Up", "PGUP PAGE_UP"),
    ("Page Down", "PGDN PAGE_DOWN PGDOWN"),
    ("Up", "UP"),
    ("Down", "DOWN"),
    ("Left", "LEFT"),
    ("Right", "RGHT RIGHT"),
    ("Print Screen", "PSCR PRINT_SCREEN PSCREEN"),
    (
        "Scroll Lock",
        "SCRL SCROLL_LOCK SLCK LSCR LOCKING_SCROLL_LOCK",
    ),
    ("Pause", "PAUS PAUSE BRK"),
    // Punctuation, with the codes for what it prints with Shift.
    ("`", "GRV GRAVE TILD TILDE"),
    ("-", "MINS MINUS UNDS UNDERSCORE"),
    ("=", "EQL EQUAL"),
    ("[", "LBRC LEFT_BRACKET LBRACKET LCBR LEFT_CURLY_BRACE"),
    ("]", "RBRC RIGHT_BRACKET RBRACKET RCBR RIGHT_CURLY_BRACE"),
    ("\\", "BSLS BACKSLASH BSLASH PIPE"),
    (";", "SCLN SEMICOLON SCOLON COLN COLON"),
    ("'", "QUOT QUOTE DQUO DOUBLE_QUOTE DQT"),
    (",", "COMM COMMA LABK LEFT_ANGLE_BRACKET LT"),
    (".", "DOT RABK RIGHT_ANGLE_BRACKET GT"),
    ("/", "SLSH SLASH QUES QUESTION"),
    ("ISO #", "NUHS NONUS_HASH"),
    ("ISO \\", "NUBS NONUS_BACKSLASH NONUS_BSLASH"),
    ("1", "EXLM EXCLAIM"),
    ("2", "AT"),
    ("3", "HASH"),
    ("4", "DLR DOLLAR"),
    ("5", "PERC PERCENT"),
    ("6", "CIRC CIRCUMFLEX"),
    ("7", "AMPR AMPERSAND"),
    ("9", "LPRN LEFT_PAREN"),
    ("0", "RPRN RIGHT_PAREN"),
    // The numpad. Only there a key has a star or a plus for itself.
    (
        "Num Lock",
        "NUM NUM_LOCK NLCK NUMLOCK LNUM LOCKING_NUM_LOCK",
    ),
    ("Num /", "PSLS KP_SLASH"),
    ("Num *", "PAST KP_ASTERISK ASTR ASTERISK"),
    ("Num -", "PMNS KP_MINUS"),
    ("Num +", "PPLS KP_PLUS PLUS"),
    ("Num =", "PEQL KP_EQUAL KP_EQUAL_AS400"),
    ("Num .", "PDOT KP_DOT"),
    ("Num ,", "PCMM KP_COMMA"),
    ("Num Enter", "PENT KP_ENTER"),
    ("Num 00", "P00 KP_00 00"),
];

/// Legends, and the whole names of codes that do not start with `KC_`.
const OTHERS: &[(&str, &str)] = &[
    ("Esc", "QK_GESC QK_GRAVE_ESCAPE GRAVE_ESC"),
    // These print a bracket when they are tapped, and are modifiers as long as they are held.
    ("Shift", "SC_LSPO SC_RSPC"),
    ("Ctrl", "SC_LCPO SC_RCPC"),
    ("Alt", "SC_LAPO SC_RAPC"),
    // The right Shift as long as it is held.
    ("Enter", "SC_SENT"),
    (LOWER, "TL_LOWR QK_TRI_LAYER_LOWER"),
    (RAISE, "TL_UPPR QK_TRI_LAYER_UPPER"),
    (FN, "FN_MO13 FN_MO23 QK_LLCK QK_LAYER_LOCK"),
];

/// What a key for another layer prints, if the keymap does not call it one of the two below.
const FN: &str = "Fn";

/// What the keys for the two layers of small boards print.
const LOWER: &str = "Lower";
const RAISE: &str = "Raise";

/// Functions that make a key for another layer.
const LAYERS: &[&str] = &["MO", "TG", "TT", "TO", "OSL", "DF", "PDF", "LM"];

/// What keymaps call their own codes for another layer: `LOWER`, `_FN2`, `RAISE_1`.
const LAYER_NAMES: &[&str] = &[
    "FN", "LFN", "RFN", "FUNC", "FUNCTION", "LOWER", "LOWR", "LWR", "RAISE", "RSE", "ADJUST",
    "NAV", "SYM", "LAYER",
];

/// The id of the legend for a code, if there is one.
pub(super) fn legend(code: &str) -> Option<String> {
    let name = code.strip_prefix("KC_");
    if let Some(legend) = name.and_then(key) {
        return Some(legend);
    }
    if let Some((function, arguments)) = call(code) {
        return match (function, arguments.as_slice()) {
            (function, arguments) if LAYERS.contains(&function) => {
                let layer = arguments.first().copied().unwrap_or_default();
                Some(for_layer(layer).to_owned())
            }
            // A modifier that is good for the next key.
            ("OSM", [modifier]) => key(modifier.strip_prefix("MOD_")?),
            _ => None,
        };
    }
    if let Some(legend) = find(OTHERS, code) {
        return Some(legend.to_owned());
    }
    let name = name.unwrap_or(code);
    let first = words(name).next().unwrap_or_default();
    LAYER_NAMES
        .contains(&first)
        .then(|| for_layer(name).to_owned())
}

/// The legend of the key for a layer with this name, or with this name for its own code: Lower for
/// `_LOWER` and `LAYER_LOWER`, and Fn for `_NAV` and `1`.
fn for_layer(name: &str) -> &'static str {
    let legend = |word| match word {
        "LOWER" | "LOWR" | "LWR" | "LW" => Some(LOWER),
        "RAISE" | "RSE" | "RS" => Some(RAISE),
        _ => None,
    };
    words(name).find_map(legend).unwrap_or(FN)
}

/// The words of a name without their numbers: `FN` for `_FN2`.
fn words(name: &str) -> impl Iterator<Item = &str> {
    let words = name.trim_start_matches('_').split('_');
    words.map(|word| word.trim_end_matches(|c: char| c.is_ascii_digit()))
}

/// The id of the legend for one of the codes `KC_F1` to `KC_F12`, those of an F row.
pub(super) fn function_key(code: &str) -> Option<String> {
    let name = code.strip_prefix("KC_")?;
    let mut known = (1..=12).map(|number| format!("F{number}"));
    known.find(|known| known == name)
}

/// The id of the legend for a code of the kind `KC_`, by its name without that.
pub(super) fn key(name: &str) -> Option<String> {
    numbered(name).or_else(|| Some(find(KEYS, name)?.to_owned()))
}

/// The legends of letters, digits, function keys and the numpad's digits, which the names of their
/// codes say.
fn numbered(name: &str) -> Option<String> {
    if let [b'A'..=b'Z' | b'0'..=b'9'] = name.as_bytes() {
        return Some(name.to_owned());
    }
    if let Some(number) = name.strip_prefix('F') {
        let known = (1..=24).any(|key: u8| key.to_string() == number);
        return known.then(|| name.to_owned());
    }
    let digit = name
        .strip_prefix("KP_")
        .or_else(|| name.strip_prefix('P'))?;
    matches!(digit.as_bytes(), [b'0'..=b'9']).then(|| format!("Num {digit}"))
}

fn find(table: &[(&'static str, &str)], name: &str) -> Option<&'static str> {
    let mut rows = table.iter();
    let row = rows.find(|(_, names)| names.split(' ').any(|known| known == name))?;
    Some(row.0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::surface::legends::standard::names;

    #[test]
    fn every_legend_is_a_standard_one() {
        let known: HashSet<String> = names().into_iter().map(|name| name.name).collect();
        for (legend, _) in KEYS.iter().chain(OTHERS) {
            assert!(known.contains(*legend), "{legend}");
        }
        let letters = ('A'..='Z').chain('0'..='9').map(|c| c.to_string());
        let function_keys = (1..=24).map(|number| format!("F{number}"));
        let numpad = (0..=9).flat_map(|digit| [format!("P{digit}"), format!("KP_{digit}")]);
        for name in letters.chain(function_keys).chain(numpad) {
            let legend = key(&name).unwrap_or_else(|| panic!("{name} has no legend"));
            assert!(known.contains(&legend), "{legend}");
        }
    }

    #[test]
    fn every_name_is_there_once_and_is_found() {
        let mut seen = HashSet::new();
        for (legend, names) in KEYS {
            for name in names.split(' ') {
                assert!(seen.insert(name), "{name}");
                assert_eq!(key(name).as_deref(), Some(*legend), "{name}");
            }
        }
        for (_, names) in OTHERS {
            for name in names.split(' ') {
                assert!(seen.insert(name), "{name}");
            }
        }
    }

    #[test]
    fn codes_have_the_legend_of_their_key() {
        for (code, id) in [
            ("KC_Q", "Q"),
            ("KC_7", "7"),
            ("KC_F13", "F13"),
            ("KC_GRV", "`"),
            ("KC_GRAVE", "`"),
            ("KC_LCBR", "["),
            ("KC_NUHS", "ISO #"),
            ("KC_NONUS_BACKSLASH", "ISO \\"),
            ("KC_PEQL", "Num ="),
            ("KC_P7", "Num 7"),
            ("KC_KP_7", "Num 7"),
            ("KC_PENT", "Num Enter"),
            ("KC_RGUI", "Win"),
            ("KC_LCMD", "Win"),
            ("QK_GESC", "Esc"),
            ("SC_LSPO", "Shift"),
            ("SC_RSPC", "Shift"),
            ("SC_SENT", "Enter"),
            ("OSM(MOD_RSFT)", "Shift"),
        ] {
            assert_eq!(legend(code).as_deref(), Some(id), "{code}");
        }
    }

    #[test]
    fn a_key_for_another_layer_is_fn() {
        for code in [
            "MO(1)",
            "TG(_NAV)",
            "TT(2)",
            "TO(0)",
            "OSL(3)",
            "DF(1)",
            "PDF(1)",
            "LM(1, MOD_LALT)",
            "FN",
            "FN1",
            "_FN",
            "FN_2",
            "KC_FN1",
            "ADJUST",
            "FN_MO13",
            "MO()",
            // Only a whole word says it.
            "MO(_FLOWER)",
            "TG(_UPPER)",
        ] {
            assert_eq!(legend(code).as_deref(), Some(FN), "{code}");
        }
    }

    #[test]
    fn a_key_for_a_layer_that_is_called_lower_or_raise_says_so() {
        for (id, codes) in [
            (
                LOWER,
                [
                    "LOWER",
                    "KC_LOWER",
                    "_LOWER",
                    "LOWR",
                    "LWR_1",
                    "LAYER_LOWER",
                    "MO(_LOWER)",
                    "OSL(LOWER2)",
                    "TT(LAYER_LOWER)",
                    "MO(_LW)",
                    "LM(_LOWER, MOD_LALT)",
                    "TL_LOWR",
                    "QK_TRI_LAYER_LOWER",
                ],
            ),
            (
                RAISE,
                [
                    "RAISE",
                    "KC_RAISE",
                    "_RAISE",
                    "RSE",
                    "RAISE_1",
                    "LAYER_RAISE",
                    "MO(_RAISE)",
                    "TG(RAISE)",
                    "TT(_RSE)",
                    "MO(_RS)",
                    "LM(_RAISE, MOD_LALT)",
                    "TL_UPPR",
                    "QK_TRI_LAYER_UPPER",
                ],
            ),
        ] {
            for code in codes {
                assert_eq!(legend(code).as_deref(), Some(id), "{code}");
            }
        }
        // Alone, the short names can be anything.
        for code in ["LW", "RS", "RS_ON"] {
            assert_eq!(legend(code), None, "{code}");
        }
    }

    #[test]
    fn what_no_cap_has_a_legend_for_has_none() {
        for code in [
            "",
            "_______",
            "XXXXXXX",
            "KC_NO",
            "KC_TRNS",
            "KC_MUTE",
            "KC_MPLY",
            "KC_INT1",
            "KC_HENK",
            "KC_LNG1",
            "JP_YEN",
            "UG_TOGG",
            "RM_NEXT",
            "MS_BTN1",
            "MY_OWN",
            "NUM",
            // A shortcut is not the key that is in it.
            "LCTL(KC_C)",
            "C(KC_V)",
            "TD(0)",
            "OSM(MOD_LCTL | MOD_LSFT)",
            "OSM()",
            "MO",
            "KC_F0",
            "KC_F25",
            "KC_F01",
            "KC_",
            "KC_KP_",
            "KC_É",
            "q",
            "ESC",
            "(",
            ")",
            "((",
        ] {
            assert_eq!(legend(code), None, "{code}");
        }
    }
}
