//! Finding keyboards among those of QMK, and what their layouts come to. The boards are made up.

use std::sync::Arc;

use fusio_core::profile::ProfileId;
use fusio_core::qmk::archive::Archive;
use fusio_studio::catalogue::{Catalogue, first_choice};
use serde_json::{Value, json};

/// A file with these layouts, each a row of as many keys, so far apart.
fn rows(layouts: &[(&str, usize, f64)]) -> String {
    let layouts = layouts.iter().map(|(name, count, step)| {
        let keys = (0..*count).map(|n| json!({"x": n as f64 * step, "y": 0}));
        (
            (*name).to_owned(),
            json!({"layout": keys.collect::<Vec<_>>()}),
        )
    });
    json!({"layouts": layouts.collect::<Value>()}).to_string()
}

fn catalogue() -> Catalogue {
    let one = |keys| rows(&[("LAYOUT", keys, 1.0)]);
    let several = rows(&[
        ("LAYOUT_all", 40, 0.5),
        ("LAYOUT_harbour_iso", 38, 1.0),
        ("LAYOUT_harbour_wide", 36, 1.0),
    ]);
    let files = [
        ("keyboards/oakmaker/harbour/keyboard.json", several),
        ("keyboards/oakmaker/harbour_mini/keyboard.json", one(30)),
        ("keyboards/pier/65/keyboard.json", one(67)),
        ("keyboards/pier/quay65/rev1/keyboard.json", one(66)),
        (
            "keyboards/broken/one/keyboard.json",
            "{\"layouts\": 3}".to_owned(),
        ),
        ("layouts/default/65_ansi/info.json", one(68)),
        ("layouts/default/65_iso/info.json", one(69)),
    ];
    let files = files.map(|(path, text)| (path.to_owned(), text.into_bytes()));
    let archive = Archive::from_files("0123abc", "2026-12-21", files);
    Catalogue::new(Arc::new(archive))
}

fn found(catalogue: &Catalogue, text: &str) -> Vec<String> {
    let found = catalogue.search(text, 10);
    found
        .boards
        .iter()
        .map(|board| board.name.clone())
        .collect()
}

#[test]
fn all_boards_are_listed_with_their_keys_and_broken_ones_are_counted() {
    let catalogue = catalogue();
    assert_eq!((catalogue.boards().len(), catalogue.unreadable()), (6, 1));
    assert_eq!(catalogue.date(), "2026-12-21");
    let names = found(&catalogue, "");
    assert_eq!(names[..2], ["65_ansi", "65_iso"], "standard layouts first");
    assert_eq!(names.len(), 6);
    let harbour = catalogue.search("harbour", 1);
    assert_eq!((harbour.count, harbour.is_guess), (2, false));
    assert_eq!(harbour.boards[0].keys(), [36, 40]);
    assert_eq!(harbour.boards[0].layouts.len(), 3);
    assert!(!harbour.boards[0].is_standard);
}

#[test]
fn the_best_match_is_first() {
    let catalogue = catalogue();
    let found = |text| found(&catalogue, text);
    assert_eq!(
        found("harbour"),
        ["oakmaker/harbour", "oakmaker/harbour_mini"]
    );
    assert_eq!(found("harbour mini"), ["oakmaker/harbour_mini"]);
    assert_eq!(
        found("65"),
        ["65_iso", "65_ansi", "pier/65", "pier/quay65/rev1"]
    );
    for same in ["65_ansi", "65 ANSI", "65ansi", " 65-ansi "] {
        assert_eq!(found(same), ["65_ansi"], "{same}");
    }
    assert_eq!(found("rev1 pier"), ["pier/quay65/rev1"], "in any order");
    assert_eq!(found("maker harb"), found("harbour"));
}

#[test]
fn a_typing_mistake_finds_what_was_meant() {
    let catalogue = catalogue();
    let guessed = catalogue.search("harbuor", 10);
    assert!(guessed.is_guess);
    assert_eq!(guessed.boards[0].name, "oakmaker/harbour");
    for nothing in ["zzzzzz", "%%%", "qz", &"harbourx ".repeat(30)] {
        let found = catalogue.search(nothing, 10);
        // Only signs are no words, and so they ask for nothing.
        assert!(found.count == 0 || nothing == "%%%", "{nothing}");
        assert!(!found.is_guess);
    }
}

#[test]
fn a_layout_that_cannot_be_used_says_why_and_another_one_is_chosen() {
    let catalogue = catalogue();
    let rows = ProfileId::Cherry.into();
    let variants = catalogue.variants("oakmaker/harbour", 4.0, rows).unwrap();
    let names: Vec<_> = variants.iter().map(|variant| &*variant.name).collect();
    assert_eq!(
        names,
        ["LAYOUT_all", "LAYOUT_harbour_iso", "LAYOUT_harbour_wide"]
    );
    let problems = variants[0].import.as_ref().unwrap_err();
    assert_eq!(problems.diagnostics[0].code, "overlapping-seats");
    let chosen = first_choice(&variants).unwrap();
    assert_eq!((&*chosen.name, chosen.keys), ("LAYOUT_harbour_iso", 38));
    let layout = &chosen.import.as_ref().unwrap().layout;
    assert_eq!((layout.seats.len(), layout.typing_angle_deg), (38, 4.0));

    let error = catalogue.variants("no/such/board", 4.0, rows).unwrap_err();
    assert!(error.to_string().contains("no board"), "{error}");
}
