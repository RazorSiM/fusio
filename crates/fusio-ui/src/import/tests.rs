//! Importing KLE / KLE-NG layouts and kits, as somebody does it in the window.

use std::fs;

use serde_json::json;

use super::*;
use crate::app::Tab;
use crate::testing::{click, copy, opened_in, picture, settle};
use crate::theme::DARK;

fn send(studio: &mut Studio, message: Message) {
    studio.change(app::Message::InImport(message));
    settle(studio);
}

fn paste(studio: &mut Studio, text: &str) {
    send(studio, Message::Text(text_editor::Action::SelectAll));
    let text = Arc::new(text.to_owned());
    let paste = text_editor::Action::Edit(text_editor::Edit::Paste(text));
    send(studio, Message::Text(paste));
}

fn started(folder: &Path) -> Studio {
    opened_in(folder, &DARK)
}

fn problems(studio: &Studio) -> &[String] {
    let (seen, _) = studio.import.seen().unwrap();
    seen.found.as_ref().unwrap().as_ref().unwrap_err()
}

const KLE: &str = r##"[{"name": "Harbour Extras"},
    [{"c": "#e3ded2", "t": "#3a3340"}, "Q", "W", "E", {"c": "#224466", "t": "#ffffff", "w": 1.5}, "Tab"],
    [{"c": "#e3ded2", "t": "#3a3340"}, "A", "S", "Macro"]]"##;

#[test]
fn a_kit_of_kle_is_pasted_seen_and_taken_in_by_one_step() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::Open);
    picture(&studio, "import-kle-open.png");
    click(&mut studio, "Its Caps, as a Kit");
    paste(&mut studio, KLE);
    assert_eq!(studio.import.kit_name(), "Harbour Extras");
    let (seen, _) = studio.import.seen().unwrap();
    assert!(seen.picture.is_some() && seen.totals.is_none());
    assert!(seen.notes.iter().any(|told| told.code == "literal-label"));
    picture(&studio, "import-kit.png");
    let before = studio.project.now().clone();
    studio.change(app::Message::Go(Tab::Render));
    click(&mut studio, "Import Kit");
    settle(&mut studio);
    assert_eq!((studio.tab, studio.kit), (Tab::Kits, 6));
    let kit = &studio.keyset.kits[6];
    assert_eq!(
        (&*kit.id, &*kit.name, kit.keys.len()),
        ("harbour-extras", "Harbour Extras", 7)
    );
    assert_eq!(
        &*kit.keys[0].style.name, "alpha",
        "that is the keyset's own"
    );
    assert_eq!(studio.compiled.errors, []);
    assert!(studio.overlapping.is_empty());
    picture(&studio, "import-kit-done.png");
    studio.change(app::Message::Undo);
    assert_eq!(*studio.project.now(), before);
}

#[test]
fn what_is_wrong_with_a_text_is_told_and_nothing_changes() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::Open);
    paste(&mut studio, "{\"seats\": []}");
    assert!(problems(&studio)[0].contains("a layout of Fusio"));
    paste(&mut studio, "{\"layouts\": {\"keymap\": []}}");
    assert!(problems(&studio)[0].contains("VIA/Vial"));
    paste(&mut studio, "{\"layouts\": {}}");
    assert!(problems(&studio)[0].contains("QMK"));
    paste(&mut studio, "[[\"Q\", {\"x\": \"far\"}, \"W\"]]");
    assert_eq!(problems(&studio).len(), 1);
    picture(&studio, "import-kle-wrong.png");
    paste(&mut studio, "[[\"Q\", {\"x\": -0.5}, \"W\"]]");
    assert!(studio.import.found().is_none(), "one key is on the other");
    send(&mut studio, Message::Target(Target::Kit));
    assert!(
        studio.import.found().is_some(),
        "keys of a kit can be moved"
    );
    send(&mut studio, Message::Import);
    assert_eq!(studio.overlapping.len(), 2);
    studio.change(app::Message::Undo);
    assert!(!studio.is_changed());
}

#[test]
fn a_file_that_is_dropped_is_read() {
    let folder = copy();
    let mut studio = started(folder.path());
    let file = folder.path().join("My Pad.json");
    fs::write(&file, "[[\"Q\",\"W\"],[\"A\",\"S\"]]").unwrap();
    studio.change(app::Message::Dropped(file.clone()));
    settle(&mut studio);
    assert!(studio.import.is_open);
    assert_eq!(studio.import.file(), "layouts/my-pad.json");
    fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
    studio.change(app::Message::Dropped(file));
    settle(&mut studio);
    assert!(studio.import.unread.as_ref().unwrap().contains("no text"));
    studio.change(app::Message::Dropped(folder.path().join("gone.json")));
    settle(&mut studio);
    assert!(studio.import.unread.as_ref().unwrap().contains("gone"));
    picture(&studio, "import-unread.png");
}

#[test]
fn a_keyboard_with_two_hundred_keys_is_no_problem() {
    let folder = copy();
    let mut studio = started(folder.path());
    let row = |n: usize| {
        let keys: Vec<String> = (0..25).map(|key| format!("\"K{n}{key}\"")).collect();
        format!("[{}]", keys.join(","))
    };
    let rows: Vec<String> = (0..8).map(row).collect();
    send(&mut studio, Message::Open);
    paste(&mut studio, &rows.join(",\n"));
    let (seen, _) = studio.import.seen().unwrap();
    assert_eq!(seen.totals.map(|totals| totals.seats), Some(200));
    picture(&studio, "import-large.png");
    send(&mut studio, Message::Import);
    assert_eq!(studio.keyset.placements.len(), 2);
}

#[test]
fn a_name_that_is_taken_or_an_angle_that_is_none_is_told_before() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::Open);
    paste(&mut studio, "[[\"Q\",\"W\"],[\"A\",\"S\"]]");
    send(&mut studio, Message::Placed(false));
    send(&mut studio, Message::Import);
    assert_eq!(studio.keyset.placements.len(), 1, "it is only a file");
    assert!(
        studio
            .project
            .now()
            .layouts
            .contains_key("layouts/imported.json")
    );

    send(&mut studio, Message::Open);
    paste(&mut studio, "[[\"Q\",\"W\"],[\"A\",\"S\"]]");
    assert_eq!(studio.import.file(), "layouts/imported-2.json");
    for bad in ["layouts/imported.json", "keyset.json", "", "../x.json"] {
        send(&mut studio, Message::File(bad.to_owned()));
        assert!(studio.import_unfit().is_some(), "{bad}");
        send(&mut studio, Message::Import);
        assert!(studio.import.is_open);
    }
    send(&mut studio, Message::File("layouts/other.json".to_owned()));
    for bad in ["", "ninety", "90"] {
        send(&mut studio, Message::Angle(bad.to_owned()));
        assert!(studio.import.found().is_none(), "{bad}");
    }
    send(&mut studio, Message::Angle("20".to_owned()));
    assert!(studio.import.found().is_some());
    studio.change(app::Message::Leave);
    assert!(!studio.import.is_open);
}

#[test]
fn a_kit_does_not_lean_whatever_was_typed_for_a_keyboard() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::Open);
    paste(&mut studio, KLE);
    for bad in ["", "90"] {
        send(&mut studio, Message::Target(Target::Layout));
        send(&mut studio, Message::Angle(bad.to_owned()));
        assert!(studio.import.found().is_none());
        send(&mut studio, Message::Target(Target::Kit));
        assert!(
            matches!(studio.import.found(), Some(Found::Kit(_))),
            "{bad}"
        );
    }
    send(&mut studio, Message::Close);
    send(&mut studio, Message::Open);
    let kits = studio.keyset.kits.len();
    click(&mut studio, "Import Kit");
    assert_eq!(studio.keyset.kits.len(), kits + 1);
}

#[test]
fn kle_both_evaluates_coverage_with_incoming_kit_and_keeps_kit_notes() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::Open);
    send(&mut studio, Message::Target(Target::Both));
    paste(&mut studio, KLE);
    let (seen, _) = studio.import.seen().unwrap();
    assert!(seen.picture.is_some());
    assert_eq!(
        seen.empty, 0,
        "incoming Macro cap from the same KLE file covers its own seat"
    );
    assert!(
        seen.notes.iter().any(|told| told.code == "literal-label"),
        "kit notes are preserved alongside layout notes"
    );
    let before = studio.project.now().clone();
    send(&mut studio, Message::Import);
    assert!(!studio.import.is_open, "{:?}", studio.refused);
    assert_eq!(studio.keyset.kits.len(), 7);
    assert_eq!(studio.keyset.placements.len(), 2);
    assert_eq!(studio.compiled.errors, []);
    studio.change(app::Message::Undo);
    assert_eq!(*studio.project.now(), before);
}

#[test]
fn a_keyboard_imported_over_boards_is_the_one_that_shows() {
    let folder = copy();
    let mut studio = started(folder.path());
    studio.change(app::Message::Go(app::Tab::Boards));
    settle(&mut studio);
    click(&mut studio, "+ Import KLE");
    settle(&mut studio);
    assert!(studio.import.is_open);
    paste(&mut studio, "[[\"Q\",\"W\"],[\"A\",\"S\"]]");
    send(&mut studio, Message::Import);
    assert_eq!(studio.own_board().map(|(name, _)| name), Some("imported"));
    assert_eq!(studio.keyset.placements[studio.placement].name, "imported");
}

#[test]
fn a_keyboard_shows_also_to_who_sees_only_the_sheet() {
    let folder = copy();
    let mut studio = started(folder.path());
    studio.change(app::Message::Show(Shown::Sheet));
    studio.change(app::Message::TryAnother);
    studio.change(app::Message::Show(Shown::Sheet));
    send(&mut studio, Message::Open);
    paste(&mut studio, "[[\"Q\",\"W\"],[\"A\",\"S\"]]");
    send(&mut studio, Message::Import);
    assert_eq!(studio.shown, Shown::Split);
    let label = studio.project.history().undo_label();
    assert_eq!(
        label,
        Some("Change the keyboard imported"),
        "whatever colourway shows"
    );
}

#[test]
fn what_was_found_before_a_change_is_looked_up_again() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::Open);
    paste(&mut studio, "[[\"Q\",\"W\"],[\"A\",\"S\"]]");
    let covered = |studio: &Studio| {
        let (seen, is_current) = studio.import.seen().unwrap();
        (seen.totals.unwrap().missing, is_current)
    };
    assert_eq!(covered(&studio), (0, true));

    studio.change(app::Message::InImport(Message::Sized(Size::new(
        300.0, 200.0,
    ))));
    let late: Vec<_> = studio
        .take_work()
        .into_iter()
        .flat_map(|work| {
            let mut news = Vec::new();
            work(&mut |msg| news.push(msg));
            news
        })
        .collect();
    assert_eq!(late.len(), 1);
    let text = fs::read_to_string(folder.path().join("keyset.json")).unwrap();
    let mut keyset: serde_json::Value = serde_json::from_str(&text).unwrap();
    keyset["kits"]
        .as_array_mut()
        .unwrap()
        .retain(|kit| kit["kit"] == "numpad");
    keyset["placements"] = json!({});
    keyset["cameras"] = json!({});
    fs::write(folder.path().join("keyset.json"), keyset.to_string()).unwrap();
    let change = fusio_studio::watch::Change::Files(vec!["keyset.json".to_owned()]);
    studio.change(app::Message::Follow(change));
    for message in late {
        studio.change(message);
    }
    assert!(studio.import.found().is_none(), "it is of another keyset");
    settle(&mut studio);
    let now = covered(&studio);
    assert!(now.0 > 0 && now.1, "{now:?}");
}
