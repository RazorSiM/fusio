//! Which cap each seat takes, and the coverage report about it.

use std::path::Path;

use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::SeatStatus::{AsDesigned, CouldFit, Filled, Missing, WrongRow};
use fusio_core::layout::coverage::{Coverage, SeatStatus, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{
    Placed, left_over_for, place, place_with_stand_ins, place_with_stand_ins_like, placements_on,
};
use fusio_core::layout::stand_in::{Closeness, LegendFit};
use fusio_core::profile::ProfileId;
use fusio_core::schema::LayoutRef;
use serde_json::{Value, json};
use tempfile::TempDir;

use keyset_project::{keyset, kit, project};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;

/// `Shift R4 2.25 stepped` with the fields in `more`, `x` units from the left.
fn cap(x: f64, text: &str, more: &Value) -> Value {
    let words: Vec<&str> = text.split(' ').collect();
    let mut cap = json!({"x": x, "y": 0, "row": words[1]});
    if let Some(width) = words.get(2) {
        cap["w"] = json!(width.parse::<f64>().unwrap());
    }
    if let Some(shape) = words.get(3) {
        cap["shape"] = json!(shape);
    }
    let cap_fields = cap.as_object_mut().unwrap();
    cap_fields.extend(more.as_object().unwrap().clone());
    cap
}

/// Keys such as `Shift R4 2.25`, side by side.
fn keys(style: &str, keys: &[&str]) -> Value {
    let keys = keys.iter().enumerate().map(|(n, key)| {
        let legend = key.split(' ').next().unwrap().replace('_', " ");
        let x = n as f64 * 10.0;
        cap(x, key, &json!({"legend": legend, "style": style}))
    });
    keys.collect()
}

/// Seats such as `Win/Super R4 1.25`, side by side.
fn seats(seats: &[&str]) -> Layout {
    let seats = seats.iter().enumerate().map(|(n, seat)| {
        let legends = seat.split(' ').next().unwrap().replace('_', " ");
        let legends: Vec<&str> = legends.split('/').collect();
        cap(n as f64 * 10.0, seat, &json!({"accepted_legends": legends}))
    });
    let file = json!({"schema_version": 1, "name": "Test", "seats": seats.collect::<Value>()});
    let file = serde_json::from_value(file).unwrap();
    Layout::new(&file, "test.json", ProfileId::Cherry).unwrap()
}

/// A keyset of these kits, and `more` fields.
fn load(kits: &[(&str, Value)], more: Value) -> Keyset {
    let listed = kits.iter().enumerate();
    let listed = listed.map(|(n, (id, _))| json!({"kit": id, "at": [0, n * 5]}));
    let mut fields = json!({"kits": listed.collect::<Value>()});
    let Value::Object(more) = more else {
        panic!("fields")
    };
    fields.as_object_mut().unwrap().extend(more);
    let mut files = vec![("keyset.json".to_owned(), keyset(fields))];
    files.extend(
        kits.iter()
            .map(|(id, keys)| (format!("kits/{id}.json"), kit(id, keys))),
    );
    let files: Vec<(&str, String)> = files.iter().map(|(f, t)| (f.as_str(), t.clone())).collect();
    Keyset::load(project(&files).path()).unwrap_or_else(|problems| panic!("{problems}"))
}

/// What is on each seat: `base[3] Shift`, `fill Shift`, or `none`; a `!` for a wrong row.
fn worn(placed: &Placed) -> Vec<String> {
    let seats = placed.layout.seats.iter().map(|seat| {
        let worn = placed
            .caps
            .iter()
            .find(|worn| worn.seat.index == seat.index);
        let Some(worn) = worn else {
            return "none".to_owned();
        };
        let from = worn.from.map_or("fill".to_owned(), |(kit, key)| {
            format!("{}[{}]", kit.id, key.index)
        });
        let wrong = if worn.has_wrong_row() { "!" } else { "" };
        format!("{from} {}{wrong}", worn.legend)
    });
    seats.collect()
}

/// What seats take from all kits.
fn from_all(kits: &[(&str, Value)], layout: &Layout) -> Vec<String> {
    worn(&place(&load(kits, json!({})), layout, None))
}

/// What seats take from all kits if other legends can stand in for theirs.
fn with_stand_ins(kits: &[(&str, Value)], layout: &Layout) -> Vec<String> {
    worn(&place_with_stand_ins(&load(kits, json!({})), layout, None))
}

/// What seats take in a placement with these fields.
fn from_placement(kits: &[(&str, Value)], placement: Value, layout: &Layout) -> Vec<String> {
    let keyset = with_placement(kits, placement);
    worn(&place(&keyset, layout, keyset.placements.first()))
}

/// The same if other legends can stand in for theirs.
fn with_stand_ins_from(kits: &[(&str, Value)], placement: Value, layout: &Layout) -> Vec<String> {
    let keyset = with_placement(kits, placement);
    worn(&place_with_stand_ins(
        &keyset,
        layout,
        keyset.placements.first(),
    ))
}

fn with_placement(kits: &[(&str, Value)], mut placement: Value) -> Keyset {
    placement["layout"] = json!("example:hhkb-7u");
    load(kits, json!({"placements": {"desk": placement}}))
}

// --------------------------------------------------------------------------------- one by one

#[test]
fn a_cap_has_the_size_of_its_seat_and_is_there_once() {
    let base = keys(
        "mod",
        &["Shift R4 2.25", "Shift R4 2.75", "Esc R1", "Esc R1"],
    );
    let layout = seats(&[
        "Shift R4 2.75",
        "Shift R4 2.25",
        "Shift R4 2.25",
        "Shift R4 1.75",
        "Esc R1",
    ]);
    assert_eq!(
        from_all(&[("base", base)], &layout),
        [
            "base[1] Shift",
            "base[0] Shift",
            "none",
            "none",
            "base[2] Esc"
        ]
    );
}

#[test]
fn an_l_shaped_foot_is_not_a_rectangle() {
    let tall = |shape: &str| {
        let more = json!({"h": 2, "legend": "Enter", "style": "mod"});
        json!([cap(0.0, &format!("Enter R3 1.5 {shape}"), &more)])
    };
    let file = |shape: &str| {
        let more = json!({"h": 2, "accepted_legends": ["Enter"]});
        let seat = cap(0.0, &format!("Enter R3 1.5 {shape}"), &more);
        let file = json!({"schema_version": 1, "name": "Test", "seats": [seat]});
        Layout::new(
            &serde_json::from_value(file).unwrap(),
            "",
            ProfileId::Cherry,
        )
        .unwrap()
    };
    assert_eq!(from_all(&[("base", tall("plain"))], &file("iso")), ["none"]);
    assert_eq!(from_all(&[("base", tall("iso"))], &file("plain")), ["none"]);
    assert_eq!(
        from_all(&[("base", tall("iso"))], &file("iso")),
        ["base[0] Enter"]
    );
}

#[test]
fn equal_caps_go_to_the_seats_from_left_to_right() {
    let base = keys("mod", &["Alt R4", "Esc R1", "Alt R4", "Alt R4"]);
    let layout = seats(&["Alt R4", "Alt R4"]);
    assert_eq!(
        from_all(&[("base", base)], &layout),
        ["base[0] Alt", "base[2] Alt"]
    );
}

#[test]
fn a_seat_would_rather_have_its_first_legend() {
    let base = keys("mod", &["Alt R4 1.25", "AltGr R4 1.25", "Alt R4 1.25"]);
    let layout = seats(&["AltGr/Alt R4 1.25", "AltGr/Alt R4 1.25"]);
    assert_eq!(
        from_all(&[("base", base)], &layout),
        ["base[1] AltGr", "base[0] Alt"]
    );
    let only = keys("mod", &["Alt R4 1.25"]);
    assert_eq!(
        from_all(&[("base", only)], &seats(&["AltGr R4 1.25"])),
        ["none"]
    );
}

#[test]
fn a_seat_leaves_a_cap_to_one_that_can_have_no_other() {
    // The first seat's first choice is the only one that the second can have.
    let base = keys("mod", &["AltGr R4", "Alt R4"]);
    let layout = seats(&["AltGr/Alt R4", "AltGr R4"]);
    assert_eq!(
        from_all(&[("base", base)], &layout),
        ["base[1] Alt", "base[0] AltGr"]
    );
    // The right row for one is a wrong row for the other.
    let rows = keys("mod", &["Delete R2", "Delete R1"]);
    let layout = seats(&["Delete R1", "Delete R2"]);
    assert_eq!(
        from_all(&[("base", rows)], &layout),
        ["base[1] Delete", "base[0] Delete"]
    );
    // One is missing, and it is the one that no kit has.
    let only = keys("mod", &["Alt R4"]);
    let layout = seats(&["AltGr/Alt R4", "Alt R4"]);
    assert_eq!(
        from_all(&[("base", only)], &layout),
        ["none", "base[0] Alt"]
    );
}

#[test]
fn win_and_super_are_one_key_to_a_seat_that_accepts_both() {
    let layout = seats(&["Win/Super R4 1.25", "Win/Super R4 1.25"]);
    for named in [["Win", "Win"], ["Super", "Super"], ["Super", "Win"]] {
        let base = keys(
            "mod",
            &named
                .map(|legend| format!("{legend} R4 1.25"))
                .each_ref()
                .map(String::as_str),
        );
        let taken = from_all(&[("base", base)], &layout);
        assert!(taken.iter().all(|cap| cap != "none"), "{taken:?}");
    }
}

#[test]
fn legends_that_print_the_same_are_the_same() {
    let base = keys("mod", &["Return R3 2.25", "Control R4 1.25", "text:Esc R1"]);
    let layout = seats(&["Enter R3 2.25", "Ctrl R4 1.25", "Esc R1"]);
    assert_eq!(
        from_all(&[("base", base)], &layout),
        ["base[0] Return", "base[1] Control", "base[2] text:Esc"]
    );
    // But not those that print nothing.
    let blank = keys("mod", &["Blank R4"]);
    assert_eq!(
        from_all(&[("base", blank)], &seats(&["Space R4"])),
        ["none"]
    );
}

#[test]
fn a_wrong_row_covers_a_seat_only_if_no_kit_has_the_right_one() {
    let base = keys("mod", &["Delete R2"]);
    let extra = keys("mod", &["Delete R1"]);
    let layout = seats(&["Delete R1"]);
    let kits = [("base", base), ("extra", extra)];
    assert_eq!(from_all(&kits[..1], &layout), ["base[0] Delete!"]);
    assert_eq!(from_all(&kits, &layout), ["extra[0] Delete"]);
}

#[test]
fn shape_and_homing_only_choose_between_caps() {
    let both = keys("mod", &["Caps_Lock R3 1.75 stepped", "Caps_Lock R3 1.75"]);
    let plain = seats(&["Caps_Lock R3 1.75"]);
    let stepped = seats(&["Caps_Lock R3 1.75 stepped"]);
    let kits = [("base", both)];
    assert_eq!(from_all(&kits, &plain), ["base[1] Caps Lock"]);
    assert_eq!(from_all(&kits, &stepped), ["base[0] Caps Lock"]);
    let only = [("base", keys("mod", &["Caps_Lock R3 1.75 stepped"]))];
    assert_eq!(from_all(&only, &plain), ["base[0] Caps Lock"]);

    let mut homed = keys("mod", &["F R3", "F R3", "F R3"]);
    homed[0]["homing"] = json!("none");
    homed[1]["homing"] = json!("nub");
    let mut nub = seats(&["F R3"]);
    let kits = [("base", homed)];
    assert_eq!(from_all(&kits, &nub), ["base[2] F"], "the usual bar");
    nub.seats[0].cap = "cherry R3 1u nub".parse().unwrap();
    assert_eq!(from_all(&kits, &nub), ["base[1] F"]);
}

#[test]
fn kits_come_in_the_order_of_the_placement() {
    let kits = [
        ("base", keys("mod", &["Esc R1", "Tab R2 1.5"])),
        ("extra", keys("alpha", &["Esc R1"])),
    ];
    let layout = seats(&["Esc R1", "Tab R2 1.5", "Esc R1"]);
    assert_eq!(
        from_all(&kits, &layout),
        ["base[0] Esc", "base[1] Tab", "extra[0] Esc"]
    );
    assert_eq!(
        from_placement(&kits, json!({"kits": ["extra", "base"]}), &layout),
        ["extra[0] Esc", "base[1] Tab", "base[0] Esc"]
    );
    assert_eq!(
        from_placement(&kits, json!({"kits": ["extra"]}), &layout),
        ["extra[0] Esc", "none", "none"]
    );
}

#[test]
fn a_seats_own_legend_goes_before_the_first_kit() {
    let kits = [
        ("base", keys("mod", &["Fn R4", "Lower R3"])),
        ("forty", keys("alpha", &["Lower R4"])),
    ];
    let layout = seats(&["Lower/Fn R4"]);
    assert_eq!(from_all(&kits, &layout), ["forty[0] Lower"]);
    assert_eq!(with_stand_ins(&kits, &layout), ["forty[0] Lower"]);
    // But the right row goes before it.
    assert_eq!(from_all(&kits[..1], &layout), ["base[0] Fn"]);
}

#[test]
fn a_key_can_have_another_name() {
    let layout = seats(&["Alt R4 1.25", "Win R4 1.25"]);
    let base = keys("mod", &["Command R4 1.25", "Option R4 1.25"]);
    assert_eq!(
        from_all(&[("base", base)], &layout),
        ["base[1] Option", "base[0] Command"]
    );
    // The name that the seat has goes first.
    let base = keys("mod", &["Command R4 1.25", "Win R4 1.25"]);
    assert_eq!(
        from_all(&[("base", base)], &layout),
        ["none", "base[1] Win"]
    );
    // As icons, the two Enters do not look the same.
    let icons = json!({"schema_version": 1, "name": "Base", "legends": {"mods": "icon"},
        "keys": keys("mod", &["Num_Enter R3"])});
    let folder = project(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", icons.to_string()),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    let layout = seats(&["Enter R3"]);
    assert_eq!(worn(&place(&keyset, &layout, None)), ["base[0] Num Enter"]);
}

// --------------------------------------------------------------------------------- stand-ins

#[test]
fn a_legend_stands_in_only_if_asked() {
    let kits = [("base", keys("mod", &["Fn R4", "Ctrl R4 1.25", "A R3"]))];
    let layout = seats(&["Space R4", "Win R4 1.25", "Shift R3"]);
    assert_eq!(from_all(&kits, &layout), ["none"; 3]);
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["base[0] Fn", "base[1] Ctrl", "none"]
    );
    let keyset = load(&kits, json!({}));
    let placed = place_with_stand_ins(&keyset, &layout, None);
    let fits = placed.caps.iter().map(|worn| worn.fit);
    assert_eq!(
        fits.collect::<Vec<_>>(),
        [Closeness::Other, Closeness::SameKind].map(LegendFit::CouldFit)
    );
}

#[test]
fn a_stand_in_leaves_a_cap_to_the_seat_that_has_its_legend() {
    let layout = seats(&["Space R4", "Lower R4", "Raise R4"]);
    let kits = [("base", keys("mod", &["Raise R4", "Lower R4", "Menu R4"]))];
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["base[2] Menu", "base[1] Lower", "base[0] Raise"]
    );
    // Also if there are not enough for all.
    let kits = [("base", keys("mod", &["Raise R4", "Lower R4"]))];
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["none", "base[1] Lower", "base[0] Raise"]
    );
}

#[test]
fn the_closest_stand_in_is_taken() {
    let all = ["Blank R4", "End R4", "Ctrl R4", "AltGr R4"];
    let layout = seats(&["Alt R4"]);
    for (count, expected) in [
        (4, "base[3] AltGr"),
        (3, "base[2] Ctrl"),
        (2, "base[1] End"),
        (1, "base[0] Blank"),
    ] {
        let kits = [("base", keys("mod", &all[..count]))];
        assert_eq!(with_stand_ins(&kits, &layout), [expected]);
    }
}

#[test]
fn the_closest_stand_in_goes_before_the_first_kit() {
    let kits = [
        ("blanks", keys("mod", &["Blank R4", "Blank R4 1.25"])),
        ("base", keys("mod", &["Raise R4", "Alt R4 1.25"])),
    ];
    let layout = seats(&["Lower R4", "AltGr/Alt R4 1.25"]);
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["base[0] Raise", "base[1] Alt"]
    );
    // Among equally close ones the first kit is taken.
    let kits = [
        ("one", keys("mod", &["Ctrl R4"])),
        ("two", keys("mod", &["Win R4"])),
    ];
    assert_eq!(with_stand_ins(&kits, &seats(&["Alt R4"])), ["one[0] Ctrl"]);
}

#[test]
fn how_many_legends_a_seat_accepts_makes_no_difference_to_stand_ins() {
    let one = [("base", keys("mod", &["Raise R4"]))];
    let two = [
        ("one", keys("mod", &["Ctrl R4"])),
        ("two", keys("mod", &["Fn R4"])),
    ];
    for lower in ["Lower R4", "Lower/Fn/Alt/Win/Menu/Ctrl R4"] {
        let layout = seats(&["Shift R4", lower]);
        assert_eq!(with_stand_ins(&one, &layout), ["none", "base[0] Raise"]);
        assert_eq!(with_stand_ins(&two, &seats(&[lower])), ["two[0] Fn"]);
    }
}

#[test]
fn as_many_keys_as_possible_are_as_designed() {
    // Two seats would rather have the second Alt, and only one of them was designed with it.
    let kits = [("base", keys("mod", &["Alt R4", "Alt R4", "AltGr R4"]))];
    let layout = seats(&[
        "Alt R4",
        "Alt/AltGr/Win/Fn/Menu/Ctrl R4",
        "Fn/Alt/Win/Menu/Ctrl R4",
    ]);
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["base[0] Alt", "base[1] Alt", "base[2] AltGr"]
    );
}

#[test]
fn an_empty_seat_takes_no_cap_away_from_the_key_that_has_its_legend() {
    let kits = [("base", keys("mod", &["Delete R1", "Delete R2"]))];
    for other in ["Blank R1", "Home R1"] {
        let layout = seats(&["Delete R1", other]);
        let expected = ["base[0] Delete", "none"];
        assert_eq!(with_stand_ins(&kits, &layout), expected, "{other}");
    }
    let kits = [("base", keys("mod", &["Delete R1", "Delete R2", "Fn R1"]))];
    let layout = seats(&["Delete R1", "Delete R2", "Blank R2"]);
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["base[0] Delete", "base[1] Delete", "none"]
    );
    // Not even a cap of a wrong row, if a key with its legend has no other.
    let kits = [("base", keys("mod", &["Esc R2"]))];
    let layout = seats(&["Blank R2", "Esc R1"]);
    assert_eq!(with_stand_ins(&kits, &layout), ["none", "base[0] Esc!"]);
}

#[test]
fn a_key_of_unknown_legend_gets_what_no_other_needs() {
    let only = [("base", keys("mod", &["Fn R4"]))];
    let two = [("base", keys("mod", &["Fn R4", "End R4"]))];
    for (at, seats) in [
        (0, seats(&["Blank R4", "Shift R4"])),
        (1, seats(&["Shift/Alt/Win/Menu/Ctrl R4", "Blank R4"])),
    ] {
        let mut expected = ["none", "none"];
        expected[1 - at] = "base[0] Fn";
        assert_eq!(with_stand_ins(&only, &seats), expected);
        assert!(with_stand_ins(&two, &seats).iter().all(|cap| cap != "none"));
        // On a picture it only has a blank cap.
        assert_eq!(from_all(&two, &seats), ["none"; 2]);
    }
    // Any other key goes before it, even if a blank cap is all that is left.
    let blank = [("base", keys("mod", &["Blank R4"]))];
    let layout = seats(&["Blank R4", "Shift R4"]);
    assert_eq!(with_stand_ins(&blank, &layout), ["none", "base[0] Blank"]);
    let letter = [("base", keys("mod", &["A R4"]))];
    assert_eq!(with_stand_ins(&letter, &layout), ["none", "none"]);
}

#[test]
fn a_swap_is_not_about_stand_ins() {
    let kits = [
        ("base", keys("mod", &["Enter R3", "Esc R1", "Esc R1"])),
        (
            "accents",
            keys("alpha", &["Fn R3", "Esc R1", "text:Star R1"]),
        ),
    ];
    let layout = seats(&["Enter R3", "Esc R1", "Esc R1"]);
    let swap = json!({"Enter": "accents", "Esc": "accents"});
    for listed in [json!(["base"]), json!(["base", "accents"])] {
        assert_eq!(
            with_stand_ins_from(&kits, json!({"kits": listed, "swap": swap}), &layout),
            ["base[0] Enter", "accents[1] Esc", "base[1] Esc"]
        );
    }
    // A kit that only a swap names gives nothing else, whatever could fit.
    let layout = seats(&["Shift R3", "Enter R3", "Enter R3"]);
    let placement = json!({"kits": ["base"], "swap": {"Enter": "accents"}});
    assert_eq!(
        with_stand_ins_from(&kits, placement, &layout),
        ["none", "base[0] Enter", "none"]
    );
}

#[test]
fn only_what_nothing_could_fit_is_made_up() {
    let kits = [("base", keys("mod", &["Fn R4", "Esc R2"]))];
    let layout = seats(&["Lower R4", "Raise R4", "Esc R1"]);
    let placement = json!({"kits": ["base"], "fill": "alpha"});
    assert_eq!(
        with_stand_ins_from(&kits, placement.clone(), &layout),
        ["base[0] Fn", "fill Raise", "base[1] Esc!"]
    );
    assert_eq!(
        from_placement(&kits, placement, &layout),
        ["fill Lower", "fill Raise", "base[1] Esc!"]
    );
}

#[test]
fn a_key_keeps_its_cap_from_the_first_kit() {
    let kits = [
        ("one", keys("mod", &["Enter R4"])),
        ("two", keys("alpha", &["Enter R4"])),
    ];
    for other in ["Blank R4", "Delete R4"] {
        let expected = ["two[0] Enter", "one[0] Enter"];
        assert_eq!(
            with_stand_ins(&kits, &seats(&[other, "Enter R4"])),
            expected
        );
        let expected = ["one[0] Enter", "two[0] Enter"];
        assert_eq!(
            with_stand_ins(&kits, &seats(&["Enter R4", other])),
            expected
        );
    }
}

#[test]
fn a_cap_is_not_as_designed_in_a_wrong_row() {
    let kits = [("base", keys("mod", &["Delete R1", "Insert R1"]))];
    let layout = seats(&["Delete/Insert R2", "Delete/Insert R1"]);
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["base[1] Insert!", "base[0] Delete"]
    );
}

#[test]
fn a_stand_in_goes_before_a_wrong_row() {
    let kits = [("base", keys("mod", &["Delete R2", "Insert R1"]))];
    let layout = seats(&["Delete R1"]);
    assert_eq!(from_all(&kits, &layout), ["base[0] Delete!"]);
    assert_eq!(with_stand_ins(&kits, &layout), ["base[1] Insert"]);
    // One of a wrong row stands in for nothing.
    let layout = seats(&["Delete R1", "Home R1"]);
    assert_eq!(
        with_stand_ins(&kits, &layout),
        ["base[0] Delete!", "base[1] Insert"]
    );
    let only = [("base", keys("mod", &["Insert R2"]))];
    assert_eq!(with_stand_ins(&only, &layout), ["none", "none"]);
}

#[test]
fn with_stand_ins_a_cap_that_fits_counts_for_more_than_two_of_a_wrong_row() {
    let kits = [("base", keys("mod", &["F R1", "G R2"]))];
    let layout = seats(&["F/G R1", "F R2"]);
    // A picture has the fewest holes.
    assert_eq!(from_all(&kits, &layout), ["base[1] G!", "base[0] F!"]);
    assert_eq!(with_stand_ins(&kits, &layout), ["base[0] F", "none"]);
}

#[test]
fn swap_takes_a_legend_from_another_kit_first() {
    let kits = [
        ("base", keys("mod", &["Esc R1", "Enter R3 2.25"])),
        ("accents", keys("alpha", &["Enter R3 2.25", "Esc R2"])),
    ];
    let layout = seats(&["Esc R1", "Enter R3 2.25"]);
    let swap =
        |swap: Value| from_placement(&kits, json!({"kits": ["base"], "swap": swap}), &layout);
    // A kit that only a swap names gives nothing else.
    assert_eq!(swap(json!({})), ["base[0] Esc", "base[1] Enter"]);
    assert_eq!(
        swap(json!({"Enter": "accents"})),
        ["base[0] Esc", "accents[0] Enter"]
    );
    // It is asked for, wrong row or not.
    assert_eq!(
        swap(json!({"Esc": "accents"})),
        ["accents[1] Esc!", "base[1] Enter"]
    );
    // It is tried first, but does not have it.
    assert_eq!(
        swap(json!({"Tab": "accents"})),
        ["base[0] Esc", "base[1] Enter"]
    );
    let two = seats(&["Enter R3 2.25", "Enter R3 2.25"]);
    let placement = json!({"kits": ["base"], "swap": {"Enter": "accents"}});
    assert_eq!(
        from_placement(&kits, placement, &two),
        ["accents[0] Enter", "base[1] Enter"]
    );
}

#[test]
fn fill_makes_up_what_no_kit_has() {
    let kits = [("base", keys("mod", &["Shift R4 2.25", "Esc R1"]))];
    let layout = seats(&[
        "Esc R1",
        "Shift R4 1.75",
        "F R3",
        "Space R4 7",
        "Hyper/Super R4",
        "Nope R4",
    ]);
    let placement = json!({"layout": "example:hhkb-7u", "kits": ["base"], "fill": "alpha"});
    let keyset = load(&kits, json!({"placements": {"desk": placement}}));
    let placed = place(&keyset, &layout, keyset.placements.first());
    assert_eq!(
        worn(&placed),
        [
            "base[1] Esc",
            "fill Shift",
            "fill F",
            "fill Space",
            "fill Super",
            "none"
        ]
    );
    let names: Vec<&str> = placed.caps.iter().map(|worn| worn.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "base.Esc",
            "fill.Shift",
            "fill.F",
            "fill.Space",
            "fill.Super"
        ]
    );

    // They are caps like those of a kit.
    let shift = &placed.caps[1];
    assert_eq!(shift.cap.to_string(), "cherry R4 1.75u");
    assert_eq!(
        (shift.style.name.as_str(), shift.inks()),
        ("alpha", &shift.style.inks)
    );
    assert_ne!(shift.form.items.len(), 0);
    assert_eq!(placed.caps[2].cap.to_string(), "cherry R3 1u bar");
    assert_eq!(placed.caps[3].cap.to_string(), "cherry R4 7u convex");
    assert_eq!(placed.caps[3].form.items.len(), 0);

    let report = Coverage::new(&placed);
    let statuses: Vec<SeatStatus> = report.seats.iter().map(|seat| seat.status).collect();
    assert_eq!(
        statuses,
        [AsDesigned, Filled, Filled, Filled, Filled, Missing]
    );
    assert!(!report.ok);
    assert!(
        report.missing[0]
            .not_filled
            .as_ref()
            .unwrap()
            .contains("Nope")
    );
}

#[test]
fn a_made_up_cap_shares_the_form_of_a_key_that_prints_the_same() {
    let placement = json!({"layout": "example:hhkb-7u", "kits": ["base"], "fill": "alpha"});
    let kits = [("base", keys("mod", &["A R3"]))];
    let keyset = load(&kits, json!({"placements": {"desk": placement}}));
    let layout = seats(&["A R3", "A R3"]);
    let placed = place(&keyset, &layout, keyset.placements.first());
    assert_eq!(worn(&placed), ["base[0] A", "fill A"]);
    assert!(std::sync::Arc::ptr_eq(
        &placed.caps[0].form,
        &placed.caps[1].form
    ));
}

/// What seats have in a picture, and what they have beside it if other legends can stand in.
fn beside_a_picture(caps: &[&str], layout: &Layout) -> [Vec<String>; 2] {
    let keyset = load(&[("base", keys("mod", caps))], json!({}));
    let shown = place(&keyset, layout, None);
    let like = place_with_stand_ins_like(&keyset, &shown);
    [worn(&shown), worn(&like)]
}

#[test]
fn beside_a_picture_caps_only_move_for_seats_that_fare_better() {
    // Fn is closer to Lower, but a Menu is there and could fit as well.
    let layout = seats(&["Lower/Menu R4", "Space R4"]);
    let caps = ["Menu R4", "Fn R4", "A R4"];
    let [shown, like] = beside_a_picture(&caps, &layout);
    assert_eq!(shown, ["base[0] Menu", "none"]);
    assert_eq!(like, ["base[0] Menu", "base[1] Fn"]);
    // A cap of another row leaves its seat for one that it fits.
    let layout = seats(&["Fn R4", "Delete R3"]);
    let [shown, like] = beside_a_picture(&["Fn R3"], &layout);
    assert_eq!(shown, ["base[0] Fn!", "none"]);
    assert_eq!(like, ["none", "base[0] Fn"]);
    // One that is left over goes first, also if another one is closer.
    let layout = seats(&["Home R1", "End R2"]);
    let [shown, like] = beside_a_picture(&["Home R2", "Fn R1", "Tab R2"], &layout);
    assert_eq!(shown, ["base[0] Home!", "none"]);
    assert_eq!(like, ["base[1] Fn", "base[2] Tab"]);
    // And its seat takes another one that fits.
    let layout = seats(&["Home R2"]);
    let [shown, like] = beside_a_picture(&["Home R1", "End R2"], &layout);
    assert_eq!(shown, ["base[0] Home!"]);
    assert_eq!(like, ["base[1] End"]);
}

#[test]
fn beside_a_picture_as_many_seats_fare_as_well() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    let demo = Keyset::load(&demo).unwrap();
    let mut moved = 0;
    for board in ExampleBoard::ALL {
        let layout = Layout::load(&LayoutRef::Example(*board), demo.rows()).unwrap();
        for placement in demo.placements.iter().map(Some).chain([None]) {
            let shown = place(&demo, &layout, placement);
            let like = place_with_stand_ins_like(&demo, &shown);
            let best = place_with_stand_ins(&demo, &layout, placement);
            let totals = |placed| Coverage::new(placed).totals;
            assert_eq!(totals(&like), totals(&best), "{board}");
            let pairs = worn(&shown).into_iter().zip(worn(&like));
            moved += pairs.filter(|(shown, like)| shown != like).count();
        }
    }
    assert!(moved > 0, "some caps of the demo can stand in");
}

/// Small keyboards and kits, all made up: also with keys that nobody knows, `swap` and `fill`.
#[test]
fn beside_any_picture_as_many_seats_fare_as_well() {
    const LEGENDS: [&str; 9] = [
        "Fn", "Lower", "Menu", "Home", "End", "Esc", "Blank", "Space", "A",
    ];
    let mut state = 11_u64;
    let mut below = |count: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % count
    };
    for _ in 0..1500 {
        let mut thing = |legends: usize| {
            let own: Vec<&str> = (0..=below(legends)).map(|_| LEGENDS[below(9)]).collect();
            format!("{} R{}", own.join("/"), 1 + below(2))
        };
        let kits = ["one", "two"].map(|kit| (kit, [thing(1), thing(1), thing(1)]));
        let layout = [thing(3), thing(3), thing(3), thing(3)];
        let layout = seats(&layout.each_ref().map(String::as_str));
        let mut placement = json!({"kits": ["one", "two"]});
        if below(3) == 0 {
            placement["swap"] = json!({LEGENDS[below(9)]: "two"});
        }
        if below(3) == 0 {
            placement["fill"] = json!("mod");
        }
        let caps = kits.each_ref().map(|(kit, caps)| {
            let caps = caps.each_ref().map(String::as_str);
            (*kit, keys("mod", &caps))
        });
        let keyset = with_placement(&caps, placement.clone());
        let placement_of = keyset.placements.first();
        let shown = place(&keyset, &layout, placement_of);
        let like = place_with_stand_ins_like(&keyset, &shown);
        let best = place_with_stand_ins(&keyset, &layout, placement_of);
        let totals = |placed| Coverage::new(placed).totals;
        let (like_totals, best_totals) = (totals(&like), totals(&best));
        assert_eq!(
            like_totals,
            best_totals,
            "{kits:?} {placement}\npicture {:?}\nlike {:?}\nbest {:?}",
            worn(&shown),
            worn(&like),
            worn(&best)
        );
    }
}

#[test]
fn a_blank_cap_goes_on_a_key_that_nobody_knows_before_the_first_kit() {
    let kits = [
        ("one", keys("mod", &["Esc R1"])),
        ("two", keys("mod", &["Blank R1"])),
    ];
    assert_eq!(
        with_stand_ins(&kits, &seats(&["Blank R1"])),
        ["two[0] Blank"]
    );
    // But as many of these keys as possible have a cap.
    let both = with_stand_ins(&kits, &seats(&["Blank R1", "Blank R1"]));
    assert_eq!(both, ["two[0] Blank", "one[0] Esc"]);
}

// ----------------------------------------------------------------------------------- reports

/// A project that `fusio init` makes, with some of a kit's keys taken out.
fn template(template: ProjectTemplate, without: &[&str]) -> (TempDir, Keyset) {
    let mut files = template.files("Test", ProfileId::default()).unwrap();
    for (_, text) in &mut files {
        let mut file: Value = serde_json::from_str(text).unwrap();
        if let Some(keys) = file.get_mut("keys").and_then(Value::as_array_mut) {
            keys.retain(|key| !without.contains(&key["legend"].as_str().unwrap()));
        }
        *text = file.to_string();
    }
    let files: Vec<(&str, String)> = files.iter().map(|(f, t)| (f.as_str(), t.clone())).collect();
    let folder = project(&files);
    let keyset = Keyset::load(folder.path()).unwrap_or_else(|problems| panic!("{problems}"));
    (folder, keyset)
}

fn example() -> Layout {
    Layout::load(&"example:hhkb-7u".parse().unwrap(), ProfileId::Cherry).unwrap()
}

/// The missing caps as `2 Alt cherry R4 1u`.
fn missing(report: &Coverage) -> Vec<String> {
    let missing = report.missing.iter();
    missing
        .map(|cap| format!("{} {} {}", cap.count, cap.legend, cap.cap))
        .collect()
}

#[test]
fn the_minimal_project_covers_the_example() {
    let (_folder, keyset) = template(ProjectTemplate::Minimal, &[]);
    let layout = example();
    let report = Coverage::new(&place(&keyset, &layout, None));
    let totals = Totals {
        seats: 60,
        as_designed: 60,
        ..Totals::default()
    };
    assert_eq!((report.ok, report.totals), (true, totals));
    assert_eq!(report.kits[0].unused, 0);
    // Every key is on the seat it was made for.
    let places: Vec<usize> = report
        .seats
        .iter()
        .map(|seat| seat.has.as_ref().unwrap().from.as_ref().unwrap().key)
        .collect();
    assert_eq!(places, (0..60).collect::<Vec<_>>());
}

#[test]
fn a_tenkeyless_kit_lacks_exactly_the_examples_own_sizes() {
    let (_folder, keyset) = template(ProjectTemplate::Tkl, &[]);
    let layout = example();
    let report = Coverage::new(&place(&keyset, &layout, None));
    assert_eq!(
        missing(&report),
        [
            "1 \\ cherry R1 1u",
            "1 Backspace cherry R2 1.5u",
            "1 Ctrl cherry R3 1.75u",
            "1 Shift cherry R4 1.75u",
            "1 Fn cherry R4 1u",
            "2 Alt cherry R4 1u",
            "2 Win cherry R4 1.5u",
            "1 Space cherry R4 7u convex",
        ]
    );
    let totals = Totals {
        seats: 60,
        as_designed: 50,
        missing: 10,
        ..Totals::default()
    };
    assert_eq!((report.ok, report.totals), (false, totals));
    let kits: Vec<_> = report
        .kits
        .iter()
        .map(|kit| (kit.kit.as_str(), kit.keys, kit.used, kit.unused))
        .collect();
    assert_eq!(kits, [("base", 87, 50, 37), ("numpad", 17, 0, 17)]);
    let mut left: Vec<&str> = report.kits[0]
        .unused_keys
        .iter()
        .map(|key| key.legend.as_str())
        .collect();
    left.sort_unstable();
    let mut expected: Vec<String> = (1..=12).map(|n| format!("F{n}")).collect();
    let others = "Print Screen,Scroll Lock,Pause,Backspace,Insert,Home,Page Up,\\,Delete,End,\
                  Page Down,Caps Lock,Shift,Up,Ctrl,Win,Alt,Space,Alt,Win,Menu,Ctrl,Left,Down,Right";
    expected.extend(others.split(',').map(str::to_owned));
    expected.sort_unstable();
    assert_eq!(left, expected);
}

#[test]
fn a_kit_with_holes_lacks_what_was_taken_out() {
    let (_folder, keyset) = template(ProjectTemplate::Minimal, &["F", "Win", "Esc"]);
    let layout = example();
    let report = Coverage::new(&place(&keyset, &layout, None));
    assert_eq!(
        missing(&report),
        [
            "1 Esc cherry R1 1u",
            "1 F cherry R3 1u bar",
            "2 Win cherry R4 1.5u"
        ]
    );
    assert_eq!(report.missing[2].or, ["Super"]);
    assert_eq!(report.missing[2].seats, ["Win", "Win.2"]);
    assert_eq!(report.totals.as_designed, 56);
}

/// One of everything: a wrong row, another shape, a cap that is missing and one that is left over.
fn mixed() -> (Keyset, Layout) {
    let base = keys(
        "mod",
        &[
            "Delete R2",
            "Home R2",
            "Caps_Lock R3 1.75 stepped",
            "Win R4 1.25",
            "F5 R1",
        ],
    );
    let more = json!({"placements": {
        "plain": {"layout": "example:hhkb-7u", "kits": ["base"]},
        "filled": {"layout": "example:hhkb-7u", "kits": ["base"], "fill": "alpha"},
    }});
    let layout = seats(&[
        "Delete R1",
        "Home R1",
        "Caps_Lock R3 1.75",
        "Win/Super R4 1.25",
        "Win/Super R4 1.25",
        "Entr R3 2.25",
        "Alt R4 1.25",
        "Alt R4 1.25",
    ]);
    (load(&[("base", base)], more), layout)
}

fn filled(keyset: &Keyset) -> Option<&Placement> {
    let mut placements = keyset.placements.iter();
    placements.find(|placement| placement.name == "filled")
}

#[test]
fn the_text_starts_with_what_is_missing() {
    let (keyset, layout) = mixed();
    let text = |placement| Coverage::new(&place(&keyset, &layout, placement)).to_string();
    assert_eq!(
        text(None),
        "\
Test: 2 of 8 seats as designed, 2 in a wrong row, 4 missing.

Missing:
  1 x Win or Super  cherry R4 1.25u
  1 x Entr          cherry R3 2.25u
  2 x Alt           cherry R4 1.25u

Wrong row, so not covered:
  1 x Delete  cherry R1 1u, has cherry R2 1u
  1 x Home    cherry R1 1u, has cherry R2 1u

Caps that fit, but with the shape of another seat:
  stepped on plain, from base: Caps Lock

Caps left over: 1 of 5 in base."
    );
    assert_eq!(
        text(filled(&keyset)),
        "\
Test as placed by 'filled': 2 of 8 seats as designed, 2 in a wrong row, 3 made up, 1 missing.

Missing:
  1 x Entr  cherry R3 2.25u, which cannot be made up: there is no legend 'Entr' (see `fusio list legends`; any text prints as 'text:Entr')

Wrong row, so not covered:
  1 x Delete  cherry R1 1u, has cherry R2 1u
  1 x Home    cherry R1 1u, has cherry R2 1u

Caps that fit, but with the shape of another seat:
  stepped on plain, from base: Caps Lock

In no kit, and made up by the placement:
  1 x Win or Super  cherry R4 1.25u
  2 x Alt           cherry R4 1.25u

Caps left over: 1 of 5 in base."
    );
}

#[test]
fn the_json_has_every_seat() {
    let (keyset, layout) = mixed();
    let placed = place(&keyset, &layout, filled(&keyset));
    let json = serde_json::to_value(Coverage::new(&placed)).unwrap();
    assert_eq!(
        json["totals"],
        json!({"seats": 8, "as_designed": 2, "could_fit": 0, "wrong_row": 2, "filled": 3, "missing": 1})
    );
    assert_eq!(
        (&json["ok"], &json["placement"]),
        (&json!(false), &json!("filled"))
    );
    assert_eq!(json["missing"][0]["cap"], "cherry R3 2.25u");
    let filled =
        json!({"legend": "Alt", "cap": "cherry R4 1.25u", "count": 2, "seats": ["Alt", "Alt.2"]});
    assert_eq!(json["filled"][1], filled);
    let wrong = json!({"legend": "Delete", "cap": "cherry R1 1u", "count": 1, "seats": ["Delete"],
        "has": {"legend": "Delete", "cap": "cherry R2 1u"}});
    assert_eq!(json["wrong_row"][0], wrong);
    assert_eq!(json["could_fit"], json!([]));
    let left = json!([{"key": 4, "legend": "F5", "cap": "cherry R1 1u"}]);
    assert_eq!(json["kits"][0]["unused_keys"], left);
    let seats = json["seats"].as_array().unwrap();
    assert_eq!(
        seats[0],
        json!({"seat": "Delete", "status": "wrong-row", "needs": "cherry R1 1u", "accepts": ["Delete"],
            "has": {"cap": "cherry R2 1u", "legend": "Delete", "style": "mod", "kit": "base", "key": 0}})
    );
    assert_eq!(
        seats[5],
        json!({"seat": "Entr", "status": "missing", "needs": "cherry R3 2.25u", "accepts": ["Entr"]})
    );
    assert_eq!(
        seats[6]["has"],
        json!({"cap": "cherry R4 1.25u", "legend": "Alt", "style": "alpha"})
    );
}

#[test]
fn placements_are_found_by_their_layout() {
    let layout = json!({"schema_version": 1, "name": "Own", "seats": [
        cap(0.0, "A R3", &json!({"accepted_legends": ["A"]})),
    ]});
    let more = json!({"placements": {
        "one": {"layout": "example:hhkb-7u", "kits": ["base"]},
        "own": {"layout": "boards/own.json", "kits": ["base"]},
        "two": {"layout": "example:hhkb-7u", "kits": ["base"]},
    }});
    let folder = project(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", &keys("mod", &["A R3"]))),
        ("boards/own.json", layout.to_string()),
        ("boards/other.json", layout.to_string()),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    let on = |named: &str| -> Vec<String> {
        let placements = placements_on(&keyset, &named.parse().unwrap()).into_iter();
        placements.map(|placement| placement.name.clone()).collect()
    };
    let file = |name: &str| Path::new(folder.path()).join(name).display().to_string();
    assert_eq!(on("example:hhkb-7u"), ["one", "two"]);
    assert_eq!(on(&file("boards/own.json")), ["own"]);
    assert_eq!(on(&file("kits/../boards/own.json")), ["own"]);
    assert_eq!(on(&file("boards/other.json")).len(), 0);
    assert_eq!(on(&file("boards/gone.json")).len(), 0);

    let own = placements_on(&keyset, &file("boards/own.json").parse().unwrap())[0];
    let own = Layout::of(&own.layout, keyset.profile).unwrap();
    let named = Layout::load(&file("boards/own.json").parse().unwrap(), keyset.profile).unwrap();
    assert_eq!(own, named);
}

#[test]
fn a_keyset_checks_the_seats_of_its_placements() {
    let layout = json!({"schema_version": 1, "name": "Own", "seats": [
        cap(0.0, "A R3 0.5", &json!({"accepted_legends": ["A"]})),
    ]});
    let placement = json!({"layout": "boards/own.json", "kits": ["base"]});
    let folder = project(&[
        (
            "keyset.json",
            keyset(json!({"placements": {"one": placement, "two": placement}})),
        ),
        ("kits/base.json", kit("Base", &keys("mod", &["A R3"]))),
        ("boards/own.json", layout.to_string()),
    ]);
    let problems = Keyset::load(folder.path()).unwrap_err();
    assert_eq!(problems.len(), 1, "once for both: {problems}");
    let problem = &problems.diagnostics[0];
    assert_eq!(
        (&*problem.file, &*problem.path, &*problem.code),
        ("boards/own.json", "seats[0]", "cap-size-not-allowed")
    );
}

#[test]
fn the_report_names_both_legends_of_a_cap_that_could_fit() {
    let base = keys(
        "mod",
        &["Fn R4", "Fn R4", "Lower R3", "Alt R4 1.25", "Esc R2"],
    );
    let keyset = load(&[("base", base)], json!({}));
    let layout = seats(&[
        "Lower R4",
        "Lower R4",
        "Win/Alt R4 1.25",
        "Esc R1",
        "Tab R1",
        "A R3",
    ]);
    let report = Coverage::new(&place_with_stand_ins(&keyset, &layout, None));
    let statuses: Vec<SeatStatus> = report.seats.iter().map(|seat| seat.status).collect();
    assert_eq!(
        statuses,
        [CouldFit, CouldFit, CouldFit, WrongRow, Missing, Missing]
    );
    assert!(!report.ok);
    assert_eq!(
        report.to_string(),
        "\
Test: 0 of 6 seats as designed, 3 could fit, 1 in a wrong row, 2 missing.

Missing:
  1 x Tab  cherry R1 1u
  1 x A    cherry R3 1u

Wrong row, so not covered:
  1 x Esc  cherry R1 1u, has cherry R2 1u

Could fit:
  2 x Fn, the board has Lower  cherry R4 1u
  1 x Alt, the board has Win   cherry R4 1.25u

Caps left over: 1 of 5 in base."
    );
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(
        json["could_fit"][0],
        json!({"legend": "Lower", "cap": "cherry R4 1u", "has": {"legend": "Fn", "cap": "cherry R4 1u"},
            "count": 2, "seats": ["Lower", "Lower.2"]})
    );
    assert_eq!(json["seats"][0]["status"], "could-fit");
}

#[test]
fn the_report_has_the_shape_of_the_cap_that_a_kit_has() {
    let base = keys(
        "mod",
        &[
            "Fn R4",
            "Caps_Lock R3 1.75 stepped",
            "Caps_Lock R4 1.75 stepped",
        ],
    );
    let keyset = load(&[("base", base)], json!({}));
    let layout = seats(&["Space R4", "Ctrl R3 1.75", "Caps_Lock R2 1.75"]);
    let text = Coverage::new(&place_with_stand_ins(&keyset, &layout, None)).to_string();
    for line in [
        "  1 x Caps Lock  cherry R2 1.75u, has cherry R4 1.75u stepped\n",
        "  1 x Fn, the board has Space        cherry R4 1u\n",
        "  1 x Caps Lock, the board has Ctrl  cherry R3 1.75u stepped\n",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

#[test]
fn what_is_left_over_goes_to_the_empty_seats_only() {
    let left_over = |caps: &[&str], layout: &Layout| {
        let keyset = load(&[("base", keys("mod", caps))], json!({}));
        let placed = place(&keyset, layout, None);
        let keys = left_over_for(&keyset, &placed).into_iter();
        let keys = keys.map(|(seat, key)| (placed.missing[seat].seat.index, key.index));
        keys.collect::<Vec<_>>()
    };
    // The picture has the only cap on another seat.
    let layout = seats(&["Raise R4", "Lower/Fn R4"]);
    assert_eq!(left_over(&["Fn R4"], &layout), []);
    let layout = seats(&["Fn R4", "Delete R3"]);
    assert_eq!(left_over(&["Fn R3"], &layout), []);
    // A kit that only a swap names gives nothing else.
    let kits = [
        ("base", keys("mod", &["Tab R1"])),
        ("accents", keys("alpha", &["Fn R4"])),
    ];
    let keyset = with_placement(&kits, json!({"kits": ["base"], "swap": {"Esc": "accents"}}));
    let layout = seats(&["Lower R4"]);
    let placed = place(&keyset, &layout, keyset.placements.first());
    assert!(left_over_for(&keyset, &placed).is_empty());
    // Each goes to one seat, and one of another row to none.
    let layout = seats(&["Win R4 1.25", "Win R4 1.25", "Win R4 1.25"]);
    let caps = ["Alt R4 1.25", "Menu R3 1.25", "Menu R4 1.25", "A R4"];
    assert_eq!(left_over(&caps, &layout), [(0, 0), (1, 2)]);
}

#[test]
fn the_report_says_that_nobody_knows_a_legend() {
    let keyset = load(&[("base", keys("mod", &["Fn R4", "Blank R1"]))], json!({}));
    let layout = seats(&["Blank R4", "Blank R3", "Blank R1"]);
    let report = Coverage::new(&place_with_stand_ins(&keyset, &layout, None));
    assert_eq!(
        report.to_string(),
        "\
Test: 1 of 3 seats as designed, 1 could fit, 1 missing.

Missing:
  1 x Blank, as nobody knows the legend  cherry R3 1u

Could fit:
  1 x Fn, nobody knows what the board has  cherry R4 1u

Caps left over: 0 of 2 in base."
    );
    let json = serde_json::to_value(&report).unwrap();
    let unknown = |list: &str| json[list][0]["unknown"].clone();
    assert_eq!([unknown("missing"), unknown("could_fit")], [true, true]);
    assert_eq!(json["seats"][0]["unknown"], true);
}

#[test]
fn only_a_missing_cap_or_a_wrong_row_is_not_ok() {
    let ok = |caps: &[&str]| {
        let keyset = load(&[("base", keys("mod", caps))], json!({}));
        Coverage::new(&place_with_stand_ins(&keyset, &seats(&["Lower R4"]), None)).ok
    };
    assert!(ok(&["Lower R4"]));
    assert!(ok(&["Fn R4"]));
    assert!(!ok(&["Lower R3"]));
    assert!(!ok(&["A R4"]));
}
