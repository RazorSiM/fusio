//! Importing, as somebody does it in the window. The boards of QMK are made up.

use std::fs;

use fusio_core::qmk::archive::Archive;
use serde_json::json;

use super::*;
use crate::app::Tab;
use crate::qmk::{self, Qmk};
use crate::testing::{click, copy, opened_in, picture, settle};
use crate::theme::{DARK, LIGHT};

/// Boards that nobody has made, with 60% layouts.
fn archive() -> Arc<Archive> {
    let rows = [
        vec![1.0; 13],
        vec![1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        vec![1.75, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        vec![2.25, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        vec![1.25, 1.25, 1.25, 6.25, 1.25],
    ];
    let codes = "KC_ESC, KC_1, KC_2, KC_3, KC_4, KC_5, KC_6, KC_7, KC_8, KC_9, KC_0, KC_MINS, KC_EQL, \
        KC_TAB, KC_Q, KC_W, KC_E, KC_R, KC_T, KC_Y, KC_U, KC_I, KC_O, KC_P, \
        KC_CAPS, KC_A, KC_S, KC_D, KC_F, KC_G, KC_H, KC_J, KC_K, KC_L, \
        KC_LSFT, KC_Z, KC_X, KC_C, KC_V, KC_B, KC_N, KC_M, \
        KC_LCTL, KC_LGUI, KC_LALT, KC_SPC, KC_RALT";
    let mut keys = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0.0;
        for w in row {
            keys.push(json!({"x": x, "y": y, "w": w}));
            x += w;
        }
    }
    let on_each_other: Vec<_> = (0..4)
        .map(|n| json!({"x": 0.5 * f64::from(n), "y": 0}))
        .collect();
    let several = json!({"layouts": {
        "LAYOUT_all": {"layout": on_each_other},
        "LAYOUT_harbour": {"layout": keys},
        "LAYOUT_harbour_row": {"layout": &keys[..13]},
    }});
    let one = json!({"layouts": {"LAYOUT_60_pier": {"layout": keys}}});
    let bad = json!({"layouts": {"LAYOUT": {"layout": on_each_other}}});
    let keymap =
        format!("const uint16_t PROGMEM keymaps[][5][13] = {{ [0] = LAYOUT_60_pier({codes}) }};");
    let files = [
        (
            "keyboards/oakmaker/harbour/keyboard.json",
            several.to_string(),
        ),
        (
            "keyboards/oakmaker/on_each_other/keyboard.json",
            bad.to_string(),
        ),
        ("layouts/default/60_pier/info.json", one.to_string()),
        ("layouts/default/60_pier/default_60_pier/keymap.c", keymap),
    ];
    let files = files.map(|(path, text)| (path.to_owned(), text.into_bytes()));
    Arc::new(Archive::from_files("0123abc", "2026-12-21", files))
}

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

/// A project with these keyboards to import. Nothing is read from this computer.
fn started(folder: &Path) -> Studio {
    let mut studio = opened_in(folder, &DARK);
    studio.qmk = Qmk::Here(archive());
    studio
}

fn problems(studio: &Studio) -> &[String] {
    let (seen, _) = studio.import.seen().unwrap();
    seen.found.as_ref().unwrap().as_ref().unwrap_err()
}

#[test]
fn a_keyboard_of_qmk_is_found_seen_and_taken_in_by_one_step() {
    let folder = copy();
    let mut studio = started(folder.path());
    click(&mut studio, "+ Import");
    settle(&mut studio);
    assert_eq!(studio.import.hits.count, 3);
    assert!(studio.import.seen().is_none(), "nobody has chosen one yet");
    picture(&studio, "import-open.png");
    send(&mut studio, Message::Search("60 pi".to_owned()));
    assert_eq!(studio.import.board.as_deref(), Some("60_pier"));
    assert_eq!(studio.import.file(), "layouts/60-pier.json");
    let (seen, is_current) = studio.import.seen().unwrap();
    assert!(is_current && seen.picture.is_some());
    assert_eq!(seen.totals.map(|totals| totals.seats), Some(47));
    assert_eq!(seen.notes[0].code, "rows-inferred");
    picture(&studio, "import-qmk-dark.png");
    studio.wear(&LIGHT);
    picture(&studio, "import-qmk-light.png");

    let before = studio.project.now().clone();
    send(&mut studio, Message::Angle("7,5".to_owned()));
    click(&mut studio, "Import Keyboard");
    settle(&mut studio);
    assert!(!studio.import.is_open && studio.refused.is_none());
    let board = &studio.keyset.placements[studio.placement];
    assert_eq!((&*board.name, board.kits.len()), ("60-pier", 6));
    assert_eq!(studio.board.as_ref().unwrap().layout, "60_pier");
    assert_eq!(studio.compiled.errors, []);
    assert!(studio.news.as_ref().unwrap().contains("60-pier"));
    assert!(studio.finish());
    let file = folder.path().join("layouts/60-pier.json");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"typing_angle_deg\": 7.5"), "{text}");

    studio.change(app::Message::Undo);
    assert_eq!(*studio.project.now(), before);
    assert!(studio.finish());
    assert!(!file.exists());
}

#[test]
fn a_board_has_variants_and_those_that_are_no_use_say_so() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Qmk));
    send(&mut studio, Message::Search("harbour".to_owned()));
    let (seen, _) = studio.import.seen().unwrap();
    assert_eq!(seen.variants.len(), 3);
    assert_eq!(seen.variant.as_deref(), Some("LAYOUT_harbour"));
    assert_eq!(
        studio.import.file(),
        "layouts/oakmaker-harbour-harbour.json"
    );
    send(&mut studio, Message::File("layouts/mine.json".to_owned()));
    send(&mut studio, Message::Variant("LAYOUT_all".to_owned()));
    assert!(studio.import.found().is_none());
    assert!(problems(&studio)[2].contains("another layout"));
    picture(&studio, "import-unusable.png");
    send(&mut studio, Message::Import);
    assert!(
        studio.import.is_open && !studio.is_changed(),
        "nothing happens"
    );
    send(&mut studio, Message::Search("each other".to_owned()));
    assert!(problems(&studio)[2].contains("no other layout"));

    // A typing mistake, and nothing at all.
    send(&mut studio, Message::Search("harbuor".to_owned()));
    assert!(studio.import.hits.is_guess);
    assert_eq!(studio.import.board.as_deref(), Some("oakmaker/harbour"));
    send(
        &mut studio,
        Message::Search("nothing has this name".to_owned()),
    );
    assert_eq!((studio.import.hits.count, &studio.import.board), (0, &None));
    assert!(
        studio.import.seen().is_none(),
        "what was there before is gone"
    );
    assert!(studio.import.found().is_none());
    picture(&studio, "import-nothing.png");
}

#[test]
fn a_name_that_is_taken_or_an_angle_that_is_none_is_told_before() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Qmk));
    send(&mut studio, Message::Choose("60_pier".to_owned()));
    send(&mut studio, Message::Placed(false));
    send(&mut studio, Message::Import);
    assert_eq!(studio.keyset.placements.len(), 1, "it is only a file");
    assert!(
        studio
            .project
            .now()
            .layouts
            .contains_key("layouts/60-pier.json")
    );

    send(&mut studio, Message::OpenOn(Source::Qmk));
    assert_eq!(studio.import.board, None, "it begins with nothing");
    send(&mut studio, Message::Choose("60_pier".to_owned()));
    assert_eq!(studio.import.file(), "layouts/60-pier-2.json");
    picture(&studio, "import-twice.png");
    for bad in ["layouts/60-pier.json", "keyset.json", "", "../x.json"] {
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
    picture(&studio, "import-steep.png");
    studio.change(app::Message::Leave);
    assert!(!studio.import.is_open);
}

const KLE: &str = r##"[{"name": "Harbour Extras"},
    [{"c": "#e3ded2", "t": "#3a3340"}, "Q", "W", "E", {"c": "#224466", "t": "#ffffff", "w": 1.5}, "Tab"],
    [{"c": "#e3ded2", "t": "#3a3340"}, "A", "S", "Macro"]]"##;

#[test]
fn a_kit_of_kle_is_pasted_seen_and_taken_in_by_one_step() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Kle));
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
    send(&mut studio, Message::OpenOn(Source::Kle));
    paste(&mut studio, "{\"seats\": []}");
    assert!(problems(&studio)[0].contains("a layout of Fusio"));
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
    assert!(studio.import.is_open && studio.import.source == Source::Kle);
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
    send(&mut studio, Message::OpenOn(Source::Kle));
    paste(&mut studio, &rows.join(",\n"));
    let (seen, _) = studio.import.seen().unwrap();
    assert_eq!(seen.totals.map(|totals| totals.seats), Some(200));
    picture(&studio, "import-large.png");
    send(&mut studio, Message::Import);
    assert_eq!(studio.keyset.placements.len(), 2);
}

#[test]
fn others_may_change_the_project_meanwhile() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Qmk));
    send(&mut studio, Message::Choose("60_pier".to_owned()));
    fs::create_dir(folder.path().join("layouts")).unwrap();
    fs::write(folder.path().join("layouts/60-pier.json"), "{}").unwrap();
    // Somebody else was faster, and the window knows it at the last moment.
    assert!(studio.import_unfit().is_some());
    let keyset = folder.path().join("keyset.json");
    let text = fs::read_to_string(&keyset).unwrap();
    fs::write(&keyset, text.replace("\"#E3DED2\"", "\"#E3DED3\"")).unwrap();
    let change =
        fusio_studio::watch::Change::Files(vec!["keyset.json".to_owned()].into_iter().collect());
    studio.change(app::Message::Follow(change));
    settle(&mut studio);
    assert_eq!(studio.import.file(), "layouts/60-pier-2.json");
    send(&mut studio, Message::Import);
    let keyset = studio.project.now().keyset.clone().unwrap();
    assert_eq!(
        keyset.palette.get("Plaster").unwrap().hex.to_string(),
        "#E3DED3"
    );
    assert_eq!(keyset.placements.names().count(), 2);
}

#[test]
fn newer_keyboards_are_listed_whenever_they_come() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Qmk));
    let date = |studio: &Studio| {
        let catalogue = studio.catalogue.as_ref();
        catalogue.map(|catalogue| catalogue.date().to_owned())
    };
    assert_eq!(date(&studio).as_deref(), Some("2026-12-21"));
    for (is_open, day) in [(true, "2027-01-01"), (false, "2027-02-01")] {
        if !is_open {
            send(&mut studio, Message::Close);
        }
        let file = ("layouts/default/60_x/info.json".to_owned(), b"{}".to_vec());
        let newer = Archive::from_files("0123abc", day, [file]);
        let came = qmk::Message::Came(Qmk::Here(Arc::new(newer)));
        studio.change(app::Message::InQmk(came));
        settle(&mut studio);
        send(&mut studio, Message::Open);
        assert_eq!(date(&studio).as_deref(), Some(day));
    }
    // If they cannot be fetched, those that are there can still be searched.
    let failed = Qmk::Failed("curl could not fetch it: no network".to_owned());
    studio.change(app::Message::InQmk(qmk::Message::Came(failed)));
    assert!(studio.catalogue.is_some());
    picture(&studio, "import-not-again.png");
}

/// The list is read once for both parts that search it.
#[test]
fn a_keyboard_imported_beside_the_others_is_the_one_that_shows() {
    let folder = copy();
    let mut studio = started(folder.path());
    studio.change(app::Message::Go(app::Tab::Boards));
    settle(&mut studio);
    let listed = studio.catalogue.clone().unwrap();
    click(&mut studio, "+ QMK / KLE");
    settle(&mut studio);
    assert!(studio.import.is_open);
    assert!(Arc::ptr_eq(&listed, studio.catalogue.as_ref().unwrap()));
    assert_eq!(studio.import.hits.count, 3);
    send(&mut studio, Message::Choose("60_pier".to_owned()));
    picture(&studio, "import-over-boards.png");
    send(&mut studio, Message::Import);
    assert_eq!(studio.own_board().map(|(name, _)| name), Some("60-pier"));
    let board = &studio.keyset.placements[studio.placement];
    assert_eq!(board.name, "60-pier");
}

#[test]
fn a_keyboard_shows_also_to_who_sees_only_the_sheet() {
    let folder = copy();
    let mut studio = started(folder.path());
    studio.change(app::Message::Show(Shown::Sheet));
    studio.change(app::Message::TryAnother);
    studio.change(app::Message::Show(Shown::Sheet));
    send(&mut studio, Message::OpenOn(Source::Qmk));
    send(&mut studio, Message::Choose("60_pier".to_owned()));
    send(&mut studio, Message::Import);
    assert_eq!(studio.shown, Shown::Split);
    let label = studio.project.history().undo_label();
    assert_eq!(
        label,
        Some("Change the keyboard 60-pier"),
        "whatever colourway shows"
    );
}

#[test]
fn without_qmks_keyboards_there_is_an_offer() {
    let folder = copy();
    let mut studio = opened_in(folder.path(), &DARK);
    studio.qmk = Qmk::Absent;
    for (state, name) in [
        (Qmk::Absent, "absent"),
        (
            Qmk::Coming(Some("15 MB from https://example.com".to_owned())),
            "coming",
        ),
        (
            Qmk::Failed("curl could not fetch it: no network".to_owned()),
            "failed",
        ),
    ] {
        studio.change(app::Message::InImport(Message::OpenOn(Source::Qmk)));
        // What is on this computer has nothing to do with it.
        drop(studio.take_work());
        studio.qmk = state;
        picture(&studio, &format!("import-{name}.png"));
    }
    assert!(!studio.is_changed());
}

/// The field for the angle is not there for a kit, and nobody could correct what is in it.
#[test]
fn a_kit_does_not_lean_whatever_was_typed_for_a_keyboard() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Kle));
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
    // Also when it is closed meanwhile.
    send(&mut studio, Message::Close);
    send(&mut studio, Message::Open);
    let kits = studio.keyset.kits.len();
    click(&mut studio, "Import Kit");
    assert_eq!(studio.keyset.kits.len(), kits + 1);
}

/// Do what is begun, and keep what it finds.
fn answers(studio: &mut Studio) -> Vec<app::Message> {
    let mut news = Vec::new();
    for work in studio.take_work() {
        work(&mut |message| news.push(message));
    }
    news
}

#[test]
fn what_was_found_before_a_change_is_looked_up_again() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Qmk));
    let ask = |studio: &mut Studio| {
        studio.change(app::Message::InImport(Message::Search("harb".to_owned())));
        studio.change(app::Message::InImport(Message::Search("60 pi".to_owned())));
    };
    let covered = |studio: &Studio| {
        let (seen, is_current) = studio.import.seen().unwrap();
        (seen.totals.unwrap().missing, is_current)
    };
    ask(&mut studio);
    settle(&mut studio);
    let before = covered(&studio);
    assert_eq!(before.0, 0);

    // Somebody looks, and an agent takes the kits away before there is an answer.
    studio.change(app::Message::InImport(Message::Sized(Size::new(
        300.0, 200.0,
    ))));
    let late = answers(&mut studio);
    assert_eq!(late.len(), 1);
    let text = fs::read_to_string(folder.path().join("keyset.json")).unwrap();
    let mut keyset: serde_json::Value = serde_json::from_str(&text).unwrap();
    let kits = keyset["kits"].as_array_mut().unwrap();
    kits.retain(|kit| kit["kit"] == "numpad");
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

    // The same with newer keyboards of QMK.
    studio.change(app::Message::InImport(Message::Sized(Size::new(
        310.0, 200.0,
    ))));
    let late = answers(&mut studio);
    studio.import_listed(false);
    for message in late {
        studio.change(message);
    }
    assert!(studio.import.found().is_none());
    settle(&mut studio);
    assert!(studio.import.found().is_some());
}

/// An import is done, and what was looked up for it comes afterwards.
#[test]
fn an_answer_to_an_import_that_is_over_is_for_nobody() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Qmk));
    send(&mut studio, Message::Choose("60_pier".to_owned()));
    // It is looked up once more for another size, and taken in meanwhile.
    studio.change(app::Message::InImport(Message::Sized(Size::new(
        300.0, 200.0,
    ))));
    let late = answers(&mut studio);
    assert_eq!(late.len(), 1);
    studio.change(app::Message::InImport(Message::Import));
    assert!(!studio.import.is_open, "{:?}", studio.refused);
    send(&mut studio, Message::Open);
    send(&mut studio, Message::Choose("oakmaker/harbour".to_owned()));
    let file = studio.import.file().to_owned();
    for message in late {
        studio.change(message);
    }
    assert_eq!(studio.import.file(), file);
    assert!(studio.import.found().is_some());
}

#[test]
fn a_keyboard_has_no_layouts_of_another_one() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Qmk));
    send(&mut studio, Message::Choose("oakmaker/harbour".to_owned()));
    assert_eq!(studio.import.variants().0.len(), 3);
    let change = |studio: &mut Studio, message| studio.change(app::Message::InImport(message));
    let row = "LAYOUT_harbour_row";
    change(&mut studio, Message::Variant(row.to_owned()));
    let (all, chosen) = studio.import.variants();
    assert_eq!((all.len(), chosen.map(|own| &**own)), (3, Some(row)));
    change(&mut studio, Message::Choose("60_pier".to_owned()));
    assert_eq!(studio.import.variants(), (&[][..], None));
    settle(&mut studio);
    assert_eq!(studio.import.variants().0.len(), 1);
}

#[test]
fn kle_both_evaluates_coverage_with_incoming_kit_and_keeps_kit_notes() {
    let folder = copy();
    let mut studio = started(folder.path());
    send(&mut studio, Message::OpenOn(Source::Kle));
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
