//! Which legends can go on a seat, and which of them is the closest.

use fusio_core::layout::model::{Layout, Seat};
use fusio_core::layout::stand_in::Closeness::{Akin, Blank, Listed, Other, SameKind};
use fusio_core::layout::stand_in::LegendFit::{self, AsDesigned, CouldFit};
use fusio_core::layout::stand_in::legend_fit;
use fusio_core::profile::ProfileId;
use fusio_core::surface::legends::standard::{is_literal, names, own_name};
use serde_json::json;

/// A seat that accepts these legends.
fn seat(legends: &[&str], row: &str, width: f64) -> Seat {
    sized(legends, row, [width, 1.0])
}

fn sized(legends: &[&str], row: &str, [width, height]: [f64; 2]) -> Seat {
    let seat = json!({"x": 0, "y": 0, "row": row, "w": width, "h": height,
        "accepted_legends": legends});
    let file = json!({"schema_version": 1, "name": "Test", "seats": [seat]});
    let file = serde_json::from_value(file).unwrap();
    let mut layout = Layout::new(&file, "test.json", ProfileId::Cherry).unwrap();
    layout.seats.remove(0)
}

/// The standard legends that go with a seat in this way, in their order.
fn that(seat: &Seat, is: impl Fn(LegendFit) -> bool) -> Vec<String> {
    let names = names().into_iter().map(|legend| legend.name);
    names
        .filter(|legend| legend_fit(seat, legend).is_some_and(&is))
        .collect()
}

fn as_designed(seat: &Seat) -> Vec<String> {
    that(seat, |fit| fit == AsDesigned)
}

fn could_fit(seat: &Seat) -> Vec<String> {
    that(seat, |fit| fit != AsDesigned)
}

const MODIFIERS: [&str; 19] = [
    "Ctrl",
    "Alt",
    "AltGr",
    "Win",
    "Super",
    "Option",
    "Command",
    "Menu",
    "Fn",
    "System",
    "Code",
    "Lower",
    "Raise",
    "Henkan",
    "Muhenkan",
    "Kana",
    "Eisu",
    "Kana Mac",
    "Han/Yeong",
];

#[test]
fn any_word_can_stand_in_on_a_small_key() {
    // All standard legends that are not in this list are literal.
    let words = [
        "Esc",
        "Tab",
        "Caps Lock",
        "Shift",
        "Ctrl",
        "Alt",
        "AltGr",
        "Win",
        "Super",
        "Option",
        "Command",
        "Menu",
        "Fn",
        "Enter",
        "Backspace",
        "Insert",
        "Home",
        "Page Up",
        "Delete",
        "End",
        "Page Down",
        "Print Screen",
        "Scroll Lock",
        "Pause",
        "Num Enter",
        "System",
        "Code",
        "Lower",
        "Raise",
        "Henkan",
        "Muhenkan",
        "Kana",
        "Eisu",
        "Kana Mac",
        "JIS Caps",
        "Zenkaku",
        "Han/Yeong",
        "Hanja",
        "Space",
        "Blank",
        "Control",
        "Return",
        "Del",
        "Ins",
        "PgUp",
        "PgDn",
        "PrtSc",
        "Break",
        "App",
    ];
    let small = seat(&["Shift"], "R4", 1.0);
    assert_eq!(as_designed(&small), ["Shift"]);
    let others: Vec<&str> = words.into_iter().filter(|word| *word != "Shift").collect();
    assert_eq!(could_fit(&small), others);
    // A short spacebar is such a key too.
    let others: Vec<&str> = words.into_iter().filter(|word| *word != "Space").collect();
    assert_eq!(could_fit(&seat(&["Space"], "R4", 1.0)), others);
}

#[test]
fn what_is_literal_only_goes_where_the_keyboard_has_it() {
    for literal in [
        "A", "7", ";", "ISO #", "F5", "Up", "Num 7", "Num +", "Num Lock", "Num 00", "Ö", "7 / {",
        "JIS @", "Q @", "3 £", "é 2 ~",
    ] {
        let own = seat(&[literal], "R4", 1.0);
        assert_eq!(as_designed(&own), [literal]);
        assert_eq!(could_fit(&own), [""; 0], "{literal}");
        assert_eq!(legend_fit(&own, "text:M1"), None);
        // It does not go anywhere else either.
        assert_eq!(legend_fit(&seat(&["Fn"], "R4", 1.0), literal), None);
    }
}

#[test]
fn a_text_is_literal_if_it_is_what_a_key_types() {
    let delete = seat(&["Delete"], "R1", 1.0);
    for text in [
        "text:A",
        "text:F5",
        "text:/\n7",
        "text:£\n3",
        "text:! \n 1",
        "text:Ж",
        "text:§",
        "text:€",
        "key:ă Ă",
        "key:C €",
    ] {
        assert_eq!(legend_fit(&delete, text), None, "{text:?}");
        let own = seat(&[text], "R4", 1.0);
        assert_eq!(legend_fit(&own, text), Some(AsDesigned), "{text:?}");
        assert_eq!(could_fit(&own), [""; 0], "{text:?}");
        assert_eq!(could_fit(&seat(&[text], "R1", 1.0)), [""; 0], "{text:?}");
    }
    for text in ["text:M1", "text:⌘", "text:♥", "text:Caps\nLock", "text:F25"] {
        assert_eq!(legend_fit(&delete, text), Some(CouldFit(Other)), "{text:?}");
    }
}

#[test]
fn a_key_of_unknown_legend_takes_any_word() {
    for size in [[1.0, 1.0], [2.25, 1.0], [6.25, 1.0], [1.0, 2.0]] {
        let unknown = sized(&["Blank"], "R4", size);
        assert_eq!(as_designed(&unknown), ["Blank"]);
        let small = seat(&["Shift"], "R4", 1.0);
        let words = could_fit(&small).into_iter().chain(as_designed(&small));
        let mut words: Vec<String> = words.filter(|word| word != "Blank").collect();
        words.sort_unstable();
        let mut found = could_fit(&unknown);
        found.sort_unstable();
        assert_eq!(found, words, "{size:?}");
        assert_eq!(legend_fit(&unknown, "A"), None);
    }
}

#[test]
fn a_tall_key_only_takes_its_own() {
    for legend in ["Enter", "Num +", "Shift", "Caps Lock"] {
        let seat = sized(&[legend], "R3", [1.0, 2.0]);
        assert_eq!(could_fit(&seat), [""; 0], "{legend}");
    }
}

#[test]
fn some_keys_have_several_names() {
    let of = |legend: &str| as_designed(&seat(&[legend], "R4", 1.0));
    for name in ["Win", "Super", "Command"] {
        assert_eq!(of(name), ["Win", "Super", "Command"]);
    }
    for name in ["Alt", "Option"] {
        assert_eq!(of(name), ["Alt", "Option"]);
    }
    for name in ["Enter", "Num Enter", "Return", "text:Enter"] {
        assert_eq!(of(name), ["Enter", "Num Enter", "Return"]);
    }
    for name in ["\\", "ISO \\"] {
        assert_eq!(of(name), ["\\", "ISO \\"]);
    }
    assert_eq!(of("PgUp"), ["Page Up", "PgUp"]);
    assert_eq!(of("AltGr"), ["AltGr"], "it prints another word than Alt");
}

#[test]
fn modifiers_stand_in_for_each_other_at_any_size() {
    for width in [1.25, 1.5, 2.25] {
        let ctrl = seat(&["Ctrl"], "R4", width);
        let mut found = could_fit(&ctrl);
        let own = ["Hanja", "Blank", "App"];
        assert_eq!(found.split_off(found.len() - own.len()), own, "{width}");
        let mut others: Vec<&str> = MODIFIERS.into_iter().filter(|m| *m != "Ctrl").collect();
        others.sort_unstable();
        found.sort_unstable();
        assert_eq!(found, others, "{width}");
    }
}

#[test]
fn a_wide_key_only_takes_its_own() {
    for (legend, row, width) in [
        ("Shift", "R4", 2.25),
        ("Shift", "R4", 1.25),
        ("Enter", "R3", 2.25),
        ("Enter", "R3", 1.5),
        ("Backspace", "R1", 2.0),
        ("Tab", "R2", 1.5),
        ("Caps Lock", "R3", 2.0),
        ("Caps Lock", "R4", 1.75),
        ("Delete", "R1", 1.5),
        ("Space", "R4", 2.0),
        ("Space", "R4", 6.25),
        ("Hyper", "R4", 1.5),
    ] {
        let seat = seat(&[legend], row, width);
        assert_eq!(could_fit(&seat), [""; 0], "{legend} {row} {width}");
    }
}

#[test]
fn left_of_a_there_are_a_few_choices() {
    for width in [1.25, 1.75] {
        let own = seat(&["Caps Lock"], "R3", width);
        assert_eq!(
            could_fit(&own),
            [
                "Esc",
                "Tab",
                "Ctrl",
                "Fn",
                "Backspace",
                "JIS Caps",
                "Blank",
                "Control"
            ]
        );
    }
    // A Ctrl there is a modifier too.
    let ctrl = seat(&["Ctrl"], "R3", 1.75);
    for legend in ["Caps Lock", "Tab", "Win"] {
        assert_eq!(legend_fit(&ctrl, legend), Some(CouldFit(SameKind)));
    }
}

#[test]
fn a_short_spacebar_takes_what_thumbs_use() {
    for width in [1.25, 1.75] {
        let mut found = could_fit(&seat(&["Space"], "R4", width));
        let more = ["Shift", "Enter", "Num Enter", "Backspace", "Return"];
        let ends = ["Hanja", "Blank", "Control", "App"];
        let mut expected: Vec<&str> = MODIFIERS.into_iter().chain(more).chain(ends).collect();
        expected.sort_unstable();
        found.sort_unstable();
        assert_eq!(found, expected, "{width}");
    }
}

#[test]
fn the_closest_legend_comes_first() {
    let seat = seat(&["Lower", "Menu"], "R4", 1.0);
    let expected = [
        ("Lower", AsDesigned),
        ("Fn", CouldFit(Akin)),
        ("Raise", CouldFit(Akin)),
        // That the layout names it makes it no closer.
        ("Menu", CouldFit(SameKind)),
        ("Alt", CouldFit(SameKind)),
        ("End", CouldFit(Other)),
        ("text:M1", CouldFit(Other)),
        ("Hyper", CouldFit(Other)),
        ("Space", CouldFit(Blank)),
        ("Blank", CouldFit(Blank)),
    ];
    let found = expected.map(|(legend, _)| (legend, legend_fit(&seat, legend).unwrap()));
    assert_eq!(found, expected);
    assert!(found.is_sorted_by_key(|(_, fit)| *fit));
}

#[test]
fn a_seat_accepts_what_its_layout_says() {
    // Even if nothing else could be there.
    let letter = seat(&["Q", "W", "Win"], "R2", 1.0);
    assert_eq!(legend_fit(&letter, "W"), Some(CouldFit(Listed)));
    assert_eq!(legend_fit(&letter, "Command"), Some(CouldFit(Listed)));
    assert_eq!(legend_fit(&letter, "Fn"), None);
}

#[test]
fn own_name_strips_key_row_hints_and_matches_standard_legends() {
    assert_eq!(own_name("key:num:7 / {"), "7 / {");
    assert_eq!(own_name("key:punct:´ `"), "´ `");
    assert!(is_literal("num:7 / {"));
    assert!(is_literal("punct:´ `"));
    assert!(is_literal("7 / {"));
    assert!(is_literal("´ `"));

    let seven = seat(&["7 / {"], "R1", 1.0);
    assert_eq!(legend_fit(&seven, "key:num:7 / {"), Some(AsDesigned));
    let hinted = seat(&["key:num:7 / {"], "R1", 1.0);
    assert_eq!(legend_fit(&hinted, "7 / {"), Some(AsDesigned));
    assert_eq!(
        legend_fit(&seat(&["Delete"], "R1", 1.0), "key:num:7 / {"),
        None
    );
}
