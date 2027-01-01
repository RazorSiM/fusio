//! Every edit, what follows from it, and the way back.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use fusio_core::colour::HexColour;
use fusio_core::kit::templates::KitPreset;
use fusio_core::material::Finish;
use fusio_core::profile::{CapShape, ProfileId, SculptRow};
use fusio_core::schema::{
    ColourRef, Colourway, KeyEntry, KeyboardCameras, KeysetFile, KitFile, LayoutRef, NameMap,
    PaletteColour, Placement, Style,
};
use fusio_studio::compiled::{Advisory, compile, compile_after, key_for};
use fusio_studio::disk;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::edit::{Edit, EditError, KeyChange, KeyRef};
use fusio_studio::history::History;

fn demo_folder() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo")
}

fn demo() -> ProjectDraft {
    let disk = disk::read(&demo_folder());
    assert!(disk.broken.is_empty());
    assert_eq!(disk.hashes.len(), 7);
    disk.draft
}

fn done(edit: &Edit) -> ProjectDraft {
    let mut draft = demo();
    edit.apply(&mut draft).unwrap();
    draft
}

fn refused(edit: &Edit) -> String {
    let before = demo();
    let mut history = History::new(before.clone());
    let error = history.edit(edit).unwrap_err();
    assert_eq!(history.now(), &before, "nothing of it is made");
    assert_eq!(history.undo_label(), None);
    error.to_string()
}

fn keyset(draft: &ProjectDraft) -> &KeysetFile {
    draft.keyset.as_ref().unwrap()
}

fn keys(kit: &str, keys: impl IntoIterator<Item = usize>) -> Vec<KeyRef> {
    let keys = keys.into_iter();
    keys.map(|key| KeyRef {
        kit: kit.to_owned(),
        key,
    })
    .collect()
}

fn errors(draft: &ProjectDraft) -> Vec<String> {
    let compiled = compile(&demo_folder(), draft, []).unwrap();
    compiled
        .errors
        .iter()
        .map(|error| error.code.to_string())
        .collect()
}

fn text(name: &str) -> String {
    name.to_owned()
}

/// A file that nobody changed is written as it was, so an edit changes no more than it says.
#[test]
fn files_are_written_as_they_were() {
    let draft = demo();
    for (path, file) in draft.files() {
        let before = std::fs::read_to_string(demo_folder().join(&path)).unwrap();
        assert_eq!(file.text().unwrap(), before, "{path}");
    }
    assert_eq!(draft.differs_from(&demo()), [""; 0]);
    let moved = done(&Edit::MoveKeys {
        keys: keys("base", [3]),
        by: [0.25, 0.0],
    });
    assert_eq!(moved.differs_from(&draft), ["kits/base.json"]);
    let (before, after) = (draft.memory().unwrap(), moved.memory().unwrap());
    let lines = |files: &fusio_core::kit::keyset::MemoryFiles| -> Vec<String> {
        files
            .get("kits/base.json")
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let (before, after) = (lines(&before), lines(&after));
    let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert_eq!(
        (before.len(), changed),
        (after.len(), 1),
        "one key is one line"
    );
}

#[test]
fn a_colour_is_renamed_wherever_it_is_named() {
    let mut draft = demo();
    let night = Colourway {
        palette: [("Plaster", "#101018".parse().unwrap())]
            .into_iter()
            .map(|(name, hex): (_, fusio_core::colour::HexColour)| (name, PaletteColour::from(hex)))
            .collect(),
        styles: [(
            "mod",
            Style {
                cap: text("Ink"),
                legend: text("Plaster"),
                sub: None,
                sub2: None,
                process: BTreeMap::new(),
            },
        )]
        .into_iter()
        .collect(),
        backdrop: Some(ColourRef::Name(text("Plaster"))),
    };
    let edits = [
        Edit::SetColourway {
            name: text("night"),
            colourway: night,
        },
        Edit::SetBackdrop(ColourRef::Name(text("Plaster"))),
        Edit::RenameColour {
            name: text("Plaster"),
            new: text("Chalk"),
        },
    ];
    Edit::Several(edits.to_vec()).apply(&mut draft).unwrap();
    let written = draft.memory().unwrap();
    let written = written.get("keyset.json").unwrap();
    assert!(!written.contains("Plaster"), "{written}");
    assert_eq!(written.matches("Chalk").count(), 11, "{written}");
    assert_eq!(
        keyset(&draft).palette.names().next(),
        Some("Chalk"),
        "it stays where it was"
    );
    assert_eq!(errors(&draft), [""; 0]);

    let taken = refused(&Edit::RenameColour {
        name: text("Ink"),
        new: text("Ember"),
    });
    assert_eq!(taken, "there is a colour 'Ember' already");
    assert!(
        refused(&Edit::RenameColour {
            name: text("Ink"),
            new: text("#ink")
        })
        .contains('#')
    );
    assert!(
        refused(&Edit::RenameColour {
            name: text("Ikn"),
            new: text("Black")
        })
        .contains("no colour")
    );
}

#[test]
fn what_is_in_use_stays() {
    let in_use = refused(&Edit::DeleteColour(text("Damson")));
    assert_eq!(in_use, "the colour 'Damson' is in use by the style 'mod'");
    assert_eq!(
        refused(&Edit::DeleteColour(text("Putty"))),
        "the colour 'Putty' is in use by the backdrop"
    );
    assert_eq!(
        refused(&Edit::DeleteStyle(text("mod"))),
        "the style 'mod' is in use by keys of the kit 'base'"
    );
    assert_eq!(
        refused(&Edit::DeleteStyle(text("mode"))),
        "there is no style 'mode'"
    );

    let new = PaletteColour {
        hex: "#123456".parse().unwrap(),
        finish: Finish::Metallic,
        swatch: None,
    };
    let mut draft = done(&Edit::SetColour {
        name: text("Sea"),
        colour: new,
    });
    assert_eq!(keyset(&draft).palette.len(), 7);
    Edit::DeleteColour(text("Sea")).apply(&mut draft).unwrap();
    assert_eq!(draft, demo());
}

#[test]
fn a_style_is_renamed_on_every_key() {
    let mut draft = demo();
    let mut placement = keyset(&draft).placements.get("hhkb").unwrap().clone();
    placement.fill = Some(text("mod"));
    let edits = [
        Edit::SetPlacement {
            name: text("hhkb"),
            placement,
        },
        Edit::RenameStyle {
            name: text("mod"),
            new: text("plum"),
        },
    ];
    Edit::Several(edits.to_vec()).apply(&mut draft).unwrap();
    let written = draft.memory().unwrap();
    assert!(written.files.values().all(|text| !text.contains("\"mod\"")));
    assert_eq!(errors(&draft), [""; 0]);
    let kana = &draft.kits["kana"];
    let unchanged = demo().kits["numpad"]
        .keys
        .iter()
        .all(|key| key.style != "mod");
    assert!(kana.keys.iter().all(|key| key.style != "mod") && !unchanged);
}

#[test]
fn kits_come_and_go() {
    let kit = KitPreset::Iso.kit_of(ProfileId::Cherry);
    let mut draft = demo();
    let add = Edit::AddKit {
        id: text("iso"),
        kit,
        at: [0.0, 20.0],
    };
    add.apply(&mut draft).unwrap();
    assert_eq!(draft.kits["iso"].keys.len(), 88);
    assert_eq!(keyset(&draft).kits.last().unwrap().at, [0.0, 20.0]);
    assert!(matches!(
        add.apply(&mut draft),
        Err(EditError::Taken { .. })
    ));
    assert!(
        refused(&Edit::AddKit {
            id: text("../iso"),
            kit: KitFile::default(),
            at: [0.0; 2]
        })
        .contains("'/'")
    );
    // The preset has styles that the demo has too.
    assert_eq!(errors(&draft), [""; 0]);

    // `extras` is in two cameras and on a keyboard.
    Edit::DeleteKit(text("extras")).apply(&mut draft).unwrap();
    assert!(
        !draft
            .memory()
            .unwrap()
            .get("keyset.json")
            .unwrap()
            .contains("extras")
    );
    assert_eq!(
        keyset(&draft).placements.get("hhkb").unwrap().kits,
        ["base", "hhkb"]
    );
    assert_eq!(errors(&draft), [""; 0]);

    // The keyboard could wear nothing without these, and a camera shows nothing without `kana`.
    for id in ["hhkb", "base"] {
        let result = Edit::DeleteKit(text(id)).apply(&mut draft);
        assert_eq!(result.is_ok(), id == "hhkb", "{id}: {result:?}");
    }
    Edit::DeleteKit(text("kana")).apply(&mut draft).unwrap();
    assert!(!keyset(&draft).cameras.contains("Kana"));

    let moved = done(&Edit::MoveKit {
        id: text("kana"),
        at: [0.1 + 0.2, 7.0],
    });
    assert_eq!(
        keyset(&moved).kits[2].at,
        [0.3, 7.0],
        "without what adding up leaves"
    );
}

#[test]
fn keys_change_move_and_go() {
    let base = |draft: &ProjectDraft| Arc::clone(&draft.kits["base"]);
    let before = base(&demo());
    let change = KeyChange {
        w: Some(1.5),
        h: Some(2.0),
        shape: Some(Some(CapShape::Iso)),
        style: Some(text("accent")),
        ..KeyChange::default()
    };
    let changed = done(&Edit::ChangeKeys {
        keys: keys("base", [4, 5]),
        change,
    });
    let after = base(&changed);
    for (n, (old, new)) in before.keys.iter().zip(&after.keys).enumerate() {
        if [4, 5].contains(&n) {
            let expected = KeyEntry {
                w: 1.5,
                h: 2.0,
                shape: Some(CapShape::Iso),
                style: text("accent"),
                ..old.clone()
            };
            assert_eq!(*new, expected);
        } else {
            assert_eq!(old, new);
        }
    }

    // From more than one kit, and in any order.
    let gone = [keys("base", [7, 2, 7]), keys("numpad", [0])].concat();
    let gone = done(&Edit::DeleteKeys(gone));
    assert_eq!(gone.kits["base"].keys.len(), before.keys.len() - 2);
    assert_eq!(gone.kits["base"].keys[2], before.keys[3]);
    assert_eq!(gone.kits["base"].keys[6], before.keys[8]);
    assert_eq!(gone.kits["numpad"].keys.len(), 16);
    assert_eq!(
        refused(&Edit::DeleteKeys(keys("base", [1, 87]))),
        "there is no key 87 in kits/base.json"
    );

    // The gaps of the function row close.
    let closed = done(&Edit::CloseRow {
        kit: text("base"),
        y: 0.0,
    });
    let row = closed.kits["base"].keys.iter().filter(|key| key.y == 0.0);
    let row: Vec<f64> = row.map(|key| key.x).collect();
    assert_eq!(row, (0..16).map(f64::from).collect::<Vec<_>>());
}

#[test]
fn another_profile_wants_other_rows_and_says_so() {
    let draft = done(&Edit::SetProfile {
        profile: ProfileId::Sa,
        bottom_row: Some(SculptRow::R3),
    });
    let compiled = compile(&demo_folder(), &draft, []).unwrap();
    assert!(compiled.keyset.is_some(), "it still shows");
    assert_eq!(compiled.keyset.unwrap().profile, ProfileId::Sa);
}

#[test]
fn what_is_missing_can_be_added_and_a_wrong_row_is_no_error() {
    let mut draft = demo();
    let keyboard = Placement {
        layout: "example:75-ansi".parse::<LayoutRef>().unwrap(),
        locale: None,
        kits: vec![text("forty")],
        fill: None,
        swap: NameMap::default(),
        camera: KeyboardCameras::default(),
        case: None,
    };
    Edit::SetPlacement {
        name: text("other"),
        placement: keyboard,
    }
    .apply(&mut draft)
    .unwrap();
    let compiled = compile(&demo_folder(), &draft, []).unwrap();
    assert!(
        compiled
            .errors
            .iter()
            .all(|error| error.code == "missing-cap")
    );
    let board = &compiled.boards[1];
    assert!(board.totals.missing > 0 && board.totals.as_designed > 0);
    let missing: usize = board.missing.iter().map(|cap| cap.count).sum();
    assert_eq!(missing, board.totals.missing);

    let loaded = compiled.keyset.unwrap();
    let mut loaded = (*loaded).clone();
    for lacking in &board.missing {
        for _ in 0..lacking.count {
            let size = [lacking.cap.width(), lacking.cap.height()];
            let at = fusio_studio::spatial::free_place(&loaded, "forty", size);
            let options = &draft.kits["forty"].legends;
            let key = key_for(&lacking.cap, &lacking.legend, "mod", options, [at.x, at.y]);
            Edit::AddKeys {
                kit: text("forty"),
                keys: vec![key],
            }
            .apply(&mut draft)
            .unwrap();
            let next = compile(&demo_folder(), &draft, []).unwrap();
            loaded = (*next.keyset.unwrap()).clone();
        }
    }
    let compiled = compile(&demo_folder(), &draft, []).unwrap();
    assert_eq!(compiled.boards[1].totals.missing, 0);
    assert_eq!(compiled.errors, [], "and nothing lies on anything");
    // The 40% kit's bottom row is R4 where this keyboard has others.
    let wrong = compiled.boards[1].totals.wrong_row;
    let advisories = compiled
        .advisories
        .iter()
        .filter(|advisory| advisory.board == "other");
    assert_eq!(advisories.count(), wrong);
    assert_eq!(Advisory::CODE, "wrong-row");
}

// ------------------------------------------------------------------------------------ history

#[test]
fn a_drag_is_one_step() {
    let mut history = History::new(demo());
    let to = |by: f64| Edit::MoveKeys {
        keys: keys("base", [0]),
        by: [by, 0.0],
    };
    for by in [0.25, 5.0, 1.0] {
        history.edit_live(&to(by)).unwrap();
        assert!(history.is_live());
        assert_eq!(
            history.now().kits["base"].keys[0].x,
            by,
            "it counts from the beginning"
        );
    }
    assert_eq!(history.undo_label(), None, "nothing is decided yet");
    history.keep("Move a key");
    assert_eq!(history.undo_label(), Some("Move a key"));
    let moved = history.now().clone();
    assert!(history.undo() && !history.undo());
    assert_eq!(history.now(), &demo());
    assert_eq!(history.redo_label(), Some("Move a key"));
    assert!(history.redo() && !history.redo());
    assert_eq!(history.now(), &moved);

    // Back where it began is no step, and neither is one that is given up.
    history.edit_live(&to(2.0)).unwrap();
    history.edit_live(&to(0.0)).unwrap();
    history.keep("Move a key");
    history.edit_live(&to(3.0)).unwrap();
    assert!(history.undo(), "it takes back what goes on");
    assert_eq!(history.now(), &moved);
    assert!(history.undo() && !history.undo());
}

#[test]
fn a_new_step_ends_the_way_forward_and_old_ones_are_forgotten() {
    let mut history = History::new(demo());
    let name = |n: usize| Edit::SetName(format!("Name {n}"));
    history.edit(&name(1)).unwrap();
    history.edit(&name(1)).unwrap();
    assert!(
        history.undo() && !history.undo(),
        "the same again is no step"
    );
    history.edit(&name(2)).unwrap();
    assert_eq!(history.redo_label(), None);
    for n in 0..300 {
        history.edit(&name(n)).unwrap();
    }
    let mut steps = 0;
    while history.undo() {
        steps += 1;
    }
    assert_eq!(steps, 200);
    assert_eq!(keyset(history.now()).name, "Name 99");
}

#[test]
fn every_edit_has_a_label() {
    assert_eq!(Edit::DeleteKeys(keys("base", [1])).label(), "Delete a key");
    assert_eq!(
        Edit::DeleteKeys(keys("base", [1, 2])).label(),
        "Delete 2 keys"
    );
    let several = [Edit::DeleteStyle(text("a")), Edit::DeleteStyle(text("b"))];
    assert_eq!(
        Edit::Several(several.to_vec()).label(),
        "Delete the style a"
    );
}

#[test]
fn only_what_looks_different_is_drawn_again() {
    let looks = |draft: &ProjectDraft| compile(&demo_folder(), draft, []).unwrap().looks;
    let before = looks(&demo());
    let moved = done(&Edit::MoveKeys {
        keys: keys("base", [0, 5]),
        by: [0.25, 0.5],
    });
    assert_eq!(looks(&moved), before);

    let differ = |draft: &ProjectDraft| -> usize {
        let after = looks(draft);
        assert_ne!(after.boards, before.boards);
        let (after, before) = (after.keys.concat(), before.keys.concat());
        after.iter().zip(&before).filter(|(a, b)| a != b).count()
    };
    let turned = KeyChange {
        rotation_deg: Some(5.0),
        ..KeyChange::default()
    };
    assert_eq!(
        differ(&done(&Edit::ChangeKeys {
            keys: keys("base", [0]),
            change: turned
        })),
        1
    );
    let named = KeyChange {
        legend: Some(text("text:Go")),
        ..KeyChange::default()
    };
    assert_eq!(
        differ(&done(&Edit::ChangeKeys {
            keys: keys("base", [0, 1]),
            change: named
        })),
        2
    );

    let copper = PaletteColour {
        hex: "#A9623E".parse().unwrap(),
        finish: Finish::Metallic,
        swatch: None,
    };
    let with_copper = |kit: &KitFile| kit.keys.iter().filter(|key| key.style == "copper").count();
    let expected: usize = demo().kits.values().map(|kit| with_copper(kit)).sum();
    let coloured = done(&Edit::SetColour {
        name: text("Copper"),
        colour: copper,
    });
    assert_eq!(differ(&coloured), expected);
}

#[test]
fn a_colour_of_a_colourway_cannot_have_the_name_of_another() {
    let mut draft = demo();
    let night = Colourway {
        palette: [(
            "Fog",
            PaletteColour::from(fusio_core::colour::HexColour::new(1, 2, 3)),
        )]
        .into_iter()
        .collect(),
        ..Colourway::default()
    };
    let set = Edit::SetColourway {
        name: text("night"),
        colourway: night,
    };
    set.apply(&mut draft).unwrap();
    let rename = |new: &str| Edit::RenameColour {
        name: text("Fog"),
        new: text(new),
    };
    let error = rename("Plaster").apply(&mut draft.clone()).unwrap_err();
    assert_eq!(error.to_string(), "there is a colour 'Plaster' already");
    rename("Mist").apply(&mut draft).unwrap();
    let night = keyset(&draft).colourways.get("night").unwrap();
    assert!(night.palette.contains("Mist") && !night.palette.contains("Fog"));
}

#[test]
fn the_only_kit_of_a_keyboard_stays_even_if_it_is_there_twice() {
    let mut draft = demo();
    let mut placement = keyset(&draft).placements.get("hhkb").unwrap().clone();
    placement.kits = vec![text("kana"), text("kana")];
    let set = Edit::SetPlacement {
        name: text("twice"),
        placement,
    };
    set.apply(&mut draft).unwrap();
    let error = Edit::DeleteKit(text("kana")).apply(&mut draft).unwrap_err();
    assert!(matches!(error, EditError::InUse { .. }), "{error}");
}

#[test]
fn keyboards_have_names_that_every_system_tells_apart() {
    let placement = keyset(&demo()).placements.get("hhkb").unwrap().clone();
    let set = |name: &str| Edit::SetPlacement {
        name: text(name),
        placement: placement.clone(),
    };
    assert_eq!(refused(&set("HHKB")), "there is a keyboard 'hhkb' already");
    done(&set("hhkb"));
}

#[test]
fn what_is_no_number_goes_into_no_file() {
    let change = |change: KeyChange| Edit::ChangeKeys {
        keys: keys("base", [0]),
        change,
    };
    let edits = [
        Edit::MoveKeys {
            keys: keys("base", [0]),
            by: [f64::NAN, 0.0],
        },
        Edit::MoveKit {
            id: text("base"),
            at: [0.0, f64::INFINITY],
        },
        Edit::SetSheet {
            size: [100, 100],
            margin: f64::NAN,
        },
        change(KeyChange {
            w: Some(f64::NEG_INFINITY),
            ..KeyChange::default()
        }),
        change(KeyChange {
            rotation_deg: Some(f64::NAN),
            ..KeyChange::default()
        }),
    ];
    for edit in edits {
        assert!(refused(&edit).contains("this is none"));
        assert!(refused(&Edit::Several(vec![edit])).contains("this is none"));
    }
}

#[test]
fn an_empty_swatch_is_none() {
    let edit = Edit::SetColour {
        name: text("Fog"),
        colour: PaletteColour {
            swatch: Some(text(" ")),
            ..fusio_core::colour::HexColour::new(1, 2, 3).into()
        },
    };
    let draft = done(&edit);
    let written = draft.memory().unwrap();
    assert!(
        written
            .get("keyset.json")
            .unwrap()
            .contains("\"Fog\": \"#010203\"")
    );
    assert_eq!(errors(&draft), [""; 0]);
}

/// What each of these is after another one has given something its name.
fn follow<const N: usize>(renamed: &Edit, cases: [(Edit, Edit); N]) {
    for (mut before, after) in cases {
        before.follow(renamed);
        assert_eq!(before, after);
    }
}

fn set_colour(name: &str) -> Edit {
    let colour = "#123456".parse::<fusio_core::colour::HexColour>().unwrap();
    Edit::SetColour {
        name: name.to_owned(),
        colour: colour.into(),
    }
}

/// Whoever types a name and clicks something else at once means what has the new name by now.
#[test]
fn a_change_that_was_made_up_before_a_new_name_is_to_the_same_colour_or_style() {
    let set_style = |name: &str, cap: &str| Edit::SetStyle {
        name: name.to_owned(),
        style: Style {
            cap: cap.to_owned(),
            legend: "Other".to_owned(),
            sub: None,
            sub2: Some(cap.to_owned()),
            process: BTreeMap::new(),
        },
    };
    let on_keys = |style: &str| Edit::ChangeKeys {
        keys: Vec::new(),
        change: KeyChange {
            style: Some(style.to_owned()),
            ..KeyChange::default()
        },
    };
    let delete = |name: &str| Edit::DeleteColour(name.to_owned());
    let backdrop = |name: &str| {
        let backdrop = Edit::SetBackdrop(ColourRef::Name(name.to_owned()));
        Edit::Several(vec![backdrop])
    };
    let [name, new] = ["Old", "New"].map(str::to_owned);
    follow(
        &Edit::RenameColour { name, new },
        [
            (set_colour("Old"), set_colour("New")),
            (set_colour("Other"), set_colour("Other")),
            (delete("Old"), delete("New")),
            (set_style("Old", "Old"), set_style("Old", "New")),
            (backdrop("Old"), backdrop("New")),
            (
                set_colour("Old").in_colourway("Old"),
                set_colour("New").in_colourway("Old"),
            ),
        ],
    );
    let delete = |name: &str| Edit::DeleteStyle(name.to_owned());
    let [name, new] = ["Old", "New"].map(str::to_owned);
    follow(
        &Edit::RenameStyle { name, new },
        [
            (set_style("Old", "Old"), set_style("New", "Old")),
            (delete("Old"), delete("New")),
            (on_keys("Old"), on_keys("New")),
            (on_keys("Other"), on_keys("Other")),
        ],
    );
}

#[test]
fn the_same_goes_for_colourways_keyboards_and_legends() {
    let names = || ["Old", "New"].map(str::to_owned);
    let choose = |name: &str| Edit::UseColourway(name.to_owned());
    let [name, new] = names();
    follow(
        &Edit::RenameColourway { name, new },
        [
            (choose("Old"), choose("New")),
            (choose("Other"), choose("Other")),
            (
                set_colour("Old").in_colourway("Old"),
                set_colour("Old").in_colourway("New"),
            ),
        ],
    );
    let [name, new] = names();
    let delete = |name: &str| Edit::DeletePlacement(name.to_owned());
    follow(
        &Edit::RenamePlacement { name, new },
        [
            (delete("Old"), delete("New")),
            (choose("Old"), choose("Old")),
        ],
    );
    let [id, new] = names();
    let delete = |id: &str| Edit::DeleteLegend(id.to_owned());
    follow(
        &Edit::RenameLegend { id, new },
        [(delete("Old"), delete("New"))],
    );
}

#[test]
fn a_camera_gets_a_name_that_is_free_and_fit() {
    let cameras = |draft: &ProjectDraft| {
        let names = keyset(draft).cameras.names();
        names.map(str::to_owned).collect::<Vec<_>>()
    };
    let before = cameras(&demo());
    let to = |new: &str| Edit::RenameCamera {
        name: before[0].clone(),
        new: new.to_owned(),
    };
    let now = cameras(&done(&to("Mine")));
    assert_eq!((&*now[0], &now[1..]), ("Mine", &before[1..]));
    assert!(refused(&to(&before[1])).contains("already"));
    assert!(refused(&to("a/b")).contains('/'));
}

/// While something is dragged, the keyboards keep their caps, and nobody sees a difference to loading
/// everything.
#[test]
fn what_is_loaded_after_a_drag_is_what_everything_loaded_comes_to() {
    let red = PaletteColour::from(HexColour::new(200, 30, 30));
    let colour = Edit::SetColour {
        name: text("Ember"),
        colour: red.clone(),
    };
    let to = |x: f64| Edit::MoveKeys {
        keys: keys("base", [0, 5]),
        by: [x, 0.0],
    };
    let legend = Edit::ChangeKeys {
        keys: keys("base", [0, 20, 40]),
        change: KeyChange {
            legend: Some(text("text:Go")),
            ..KeyChange::default()
        },
    };
    let colourway = Edit::AddColourway {
        name: text("night"),
        like: text("default"),
    };
    let in_colourway = Edit::Several(vec![
        colourway.clone(),
        colour.clone().in_colourway("night"),
    ]);
    // Each from how it was before, whether the keyboards wear the same caps in both.
    let steps = [
        (demo(), done(&colour), true),
        (done(&colour), demo(), true),
        (demo(), done(&to(8.0)), true),
        // One lies on another one, and then no more.
        (demo(), done(&to(0.5)), true),
        (done(&to(0.5)), demo(), true),
        (done(&legend), demo(), false),
        (demo(), done(&legend), false),
        (demo(), done(&Edit::DeleteKeys(keys("base", [3]))), false),
        (done(&Edit::DeleteKeys(keys("base", [3]))), demo(), false),
        (done(&Edit::DeleteKit(text("hhkb"))), demo(), false),
        (demo(), done(&colourway), false),
        (done(&colourway), done(&in_colourway), false),
    ];
    for (n, (before, now, is_same)) in steps.iter().enumerate() {
        assert_eq!(now.wears_the_same(before), *is_same, "{n}");
        let before = compile(&demo_folder(), before, []).unwrap();
        let soon = compile_after(&demo_folder(), now, [], &before).unwrap();
        let all = compile(&demo_folder(), now, []).unwrap();
        assert_eq!(soon.errors, all.errors, "{n}");
        assert_eq!(soon.advisories, all.advisories, "{n}");
        assert_eq!(soon.boards, all.boards, "{n}");
        assert_eq!(soon.looks, all.looks, "{n}");
    }
}

#[test]
fn move_keys_to_kit_empty_kits_and_kit_reordering_work_and_undo_in_one_step() {
    let mut project = fusio_studio::project::Project::open(&demo_folder());
    let before = project.now().clone();
    let compiled = project.compile().unwrap();
    let keyset = compiled.keyset.unwrap();

    // Create an empty kit cleanly below existing kits.
    let (new_id, add_empty) = fusio_studio::kitting::empty_kit_edit(&keyset, "Alice Only");
    assert_eq!(new_id, "alice-only");
    project.edit(&add_empty).unwrap();
    assert_eq!(project.now().kits[&new_id].keys.len(), 0);

    // Move two keys from `base` into the new empty kit with `tidy_source: true`.
    let base_before = project.now().kits["base"].keys.len();
    let moved_refs = vec![
        KeyRef {
            kit: text("base"),
            key: 0,
        },
        KeyRef {
            kit: text("base"),
            key: 1,
        },
    ];
    let first_legend = project.now().kits["base"].keys[0].legend.clone();
    let second_legend = project.now().kits["base"].keys[1].legend.clone();
    project
        .edit(&Edit::MoveKeysToKit {
            keys: moved_refs,
            to: new_id.clone(),
            tidy_source: true,
        })
        .unwrap();
    assert_eq!(project.now().kits["base"].keys.len(), base_before - 2);
    assert_eq!(project.now().kits[&new_id].keys.len(), 2);
    let moved_legends: Vec<&str> = project.now().kits[&new_id]
        .keys
        .iter()
        .map(|k| k.legend.as_str())
        .collect();
    assert!(moved_legends.contains(&first_legend.as_str()));
    assert!(moved_legends.contains(&second_legend.as_str()));
    // Undo restores both kits in one step.
    assert!(project.undo().is_some());
    assert_eq!(project.now().kits["base"].keys.len(), base_before);
    assert_eq!(project.now().kits[&new_id].keys.len(), 0);

    // Kit reordering validates permutation and undoes in one step.
    let ids: Vec<String> = project
        .now()
        .keyset
        .as_ref()
        .unwrap()
        .kits
        .iter()
        .map(|k| k.kit.clone())
        .collect();
    let mut reversed = ids.clone();
    reversed.reverse();
    project.edit(&Edit::ReorderKits(reversed.clone())).unwrap();
    let after_order: Vec<String> = project
        .now()
        .keyset
        .as_ref()
        .unwrap()
        .kits
        .iter()
        .map(|k| k.kit.clone())
        .collect();
    assert_eq!(after_order, reversed);
    assert!(
        project
            .edit(&Edit::ReorderKits(vec![text("base")]))
            .is_err()
    );
    assert!(project.undo().is_some());
    assert!(project.undo().is_some());
    assert_eq!(*project.now(), before);
}

#[test]
fn placement_case_and_key_prints_follow_renames_and_protect_used_assets() {
    let mut draft = demo();
    // Add a placement using a palette colour for its case.
    let mut placement = draft
        .keyset
        .as_ref()
        .unwrap()
        .placements
        .get("hhkb")
        .unwrap()
        .clone();
    placement.case = Some(fusio_core::schema::ColourRef::Name(text("Putty")));
    Edit::SetPlacement {
        name: text("hhkb"),
        placement,
    }
    .apply(&mut draft)
    .unwrap();

    // Deleting a colour used only by a placement case is refused.
    let mut other = draft.clone();
    Edit::SetBackdrop("#111111".parse().unwrap())
        .apply(&mut other)
        .unwrap();
    let err = Edit::DeleteColour(text("Putty"))
        .apply(&mut other)
        .unwrap_err();
    assert!(err.to_string().contains("the case of 'hhkb'"), "{err}");

    // Renaming the colour updates placement.case as well.
    Edit::RenameColour {
        name: text("Putty"),
        new: text("Clay"),
    }
    .apply(&mut draft)
    .unwrap();
    assert_eq!(
        draft
            .keyset
            .as_ref()
            .unwrap()
            .placements
            .get("hhkb")
            .unwrap()
            .case,
        Some(fusio_core::schema::ColourRef::Name(text("Clay")))
    );

    // Setting key prints.family protects that font face from deletion.
    Edit::SetFace {
        name: text("CustomFace"),
        face: fusio_core::schema::FontFace {
            file: text("fonts/custom.ttf"),
            weight: None,
        },
    }
    .apply(&mut draft)
    .unwrap();
    Edit::ChangeKeys {
        keys: vec![KeyRef {
            kit: text("base"),
            key: 0,
        }],
        change: KeyChange {
            prints: Some(Some(fusio_core::schema::KeyPrints {
                text: Some(text("★")),
                family: Some(text("CustomFace")),
                ..fusio_core::schema::KeyPrints::default()
            })),
            ..KeyChange::default()
        },
    }
    .apply(&mut draft)
    .unwrap();
    let err = Edit::DeleteFace(text("CustomFace"))
        .apply(&mut draft)
        .unwrap_err();
    assert!(err.to_string().contains("keys of the kit 'base'"), "{err}");

    // `typography::take_out` clears `key.prints.family` and removes the face cleanly.
    let take_out = fusio_studio::typography::take_out(&draft, "CustomFace");
    take_out.apply(&mut draft).unwrap();
    assert!(
        !draft
            .keyset
            .as_ref()
            .unwrap()
            .fonts
            .faces
            .contains("CustomFace")
    );
    assert_eq!(
        draft.kits["base"].keys[0]
            .prints
            .as_ref()
            .and_then(|p| p.family.as_deref()),
        None
    );
}

#[test]
fn setting_prints_text_on_modifier_strips_now_unused_form() {
    let mut draft = demo();
    let shift_idx = draft.kits["base"]
        .keys
        .iter()
        .position(|k| k.legend == "Shift")
        .unwrap();
    Edit::ChangeKeys {
        keys: vec![KeyRef {
            kit: text("base"),
            key: shift_idx,
        }],
        change: KeyChange {
            form: Some(Some(fusio_core::surface::legends::ModifierForm::Icon)),
            ..KeyChange::default()
        },
    }
    .apply(&mut draft)
    .unwrap();
    assert!(draft.kits["base"].keys[shift_idx].form.is_some());
    Edit::ChangeKeys {
        keys: vec![KeyRef {
            kit: text("base"),
            key: shift_idx,
        }],
        change: KeyChange {
            prints: Some(Some(fusio_core::schema::KeyPrints {
                text: Some(text("RUN")),
                ..fusio_core::schema::KeyPrints::default()
            })),
            ..KeyChange::default()
        },
    }
    .apply(&mut draft)
    .unwrap();
    assert_eq!(draft.kits["base"].keys[shift_idx].form, None);
}

#[test]
fn move_keys_to_kit_tidy_source_respects_tall_obstacles() {
    let mut draft = demo();
    // Create a clean source kit with a row interrupted by a 2u-tall key from the row above.
    let mut enter = fusio_core::schema::KeyEntry::new(2.0, 1.0, SculptRow::R2, "modifier", "Enter");
    enter.w = 1.25;
    enter.h = 2.0;
    let src_kit = fusio_core::schema::KitFile {
        name: text("Obstacle Source"),
        keys: vec![
            fusio_core::schema::KeyEntry::new(0.0, 2.0, SculptRow::R3, "alpha", "A"),
            fusio_core::schema::KeyEntry::new(1.0, 2.0, SculptRow::R3, "alpha", "S"),
            enter,
            fusio_core::schema::KeyEntry::new(3.25, 2.0, SculptRow::R3, "modifier", "PgDn"),
            fusio_core::schema::KeyEntry::new(4.25, 2.0, SculptRow::R3, "modifier", "End"),
        ],
        ..fusio_core::schema::KitFile::default()
    };
    let dest_kit = fusio_core::schema::KitFile {
        name: text("Dest"),
        keys: Vec::new(),
        ..fusio_core::schema::KitFile::default()
    };
    Edit::AddKit {
        id: text("obs-src"),
        kit: src_kit,
        at: [0.0, 20.0],
    }
    .apply(&mut draft)
    .unwrap();
    Edit::AddKit {
        id: text("obs-dest"),
        kit: dest_kit,
        at: [0.0, 30.0],
    }
    .apply(&mut draft)
    .unwrap();

    // Move S (before Enter) and PgDn (right after Enter) with tidy_source: true.
    Edit::MoveKeysToKit {
        keys: vec![
            KeyRef {
                kit: text("obs-src"),
                key: 1,
            },
            KeyRef {
                kit: text("obs-src"),
                key: 3,
            },
        ],
        to: text("obs-dest"),
        tidy_source: true,
    }
    .apply(&mut draft)
    .unwrap();

    let remaining = &draft.kits["obs-src"].keys;
    let a = remaining.iter().find(|k| k.legend == "A").unwrap();
    let enter = remaining.iter().find(|k| k.legend == "Enter").unwrap();
    let end = remaining.iter().find(|k| k.legend == "End").unwrap();
    assert!((a.x - 0.0).abs() < 0.001);
    assert!((enter.x - 2.0).abs() < 0.001);
    // `End` slid left to close `PgDn`'s gap, stopping cleanly at `enter.x + enter.w` (3.25)
    // instead of colliding with the 2u-tall `Enter` key.
    assert!((end.x - 3.25).abs() < 0.001, "End x was {}", end.x);
}

#[test]
fn set_locale_and_set_placement_validate_locale_paths_with_locale_kind() {
    use fusio_core::kit::iso::IsoLocale;
    use fusio_core::schema::{LocaleFile, LocaleRef, SchemaVersion};

    let locale = LocaleFile {
        schema: None,
        schema_version: SchemaVersion,
        name: text("Romanian"),
        base: IsoLocale::Iso,
        keys: NameMap::default(),
    };
    let mut placement = keyset(&demo()).placements.get("hhkb").unwrap().clone();

    for bad in [
        "../evil.json",
        "locales/../../evil.json",
        "locales/foo.txt",
        "locales/foo.JSON",
        "keyset.json",
        "kits/base.json",
        "locales/CON.json",
        "",
    ] {
        let mut draft = demo();
        let err = Edit::SetLocale {
            path: text(bad),
            locale: locale.clone(),
        }
        .apply(&mut draft)
        .unwrap_err();
        assert!(
            matches!(err, EditError::BadName { kind: "locale", .. }),
            "expected BadName(locale) for SetLocale({bad:?}), got {err:?}"
        );

        placement.locale = Some(LocaleRef::File(text(bad)));
        let err = Edit::SetPlacement {
            name: text("mine"),
            placement: placement.clone(),
        }
        .apply(&mut demo())
        .unwrap_err();
        assert!(
            matches!(err, EditError::BadName { kind: "locale", .. }),
            "expected BadName(locale) for SetPlacement locale={bad:?}, got {err:?}"
        );
    }

    for good in ["locales/ro.json", "./locales/ro.json", "custom/ro.json"] {
        let mut draft = demo();
        Edit::SetLocale {
            path: text(good),
            locale: locale.clone(),
        }
        .apply(&mut draft)
        .unwrap();
        assert!(draft.locales.contains_key(good));

        placement.locale = Some(LocaleRef::File(text(good)));
        Edit::SetPlacement {
            name: text("mine"),
            placement: placement.clone(),
        }
        .apply(&mut draft)
        .unwrap();
    }

    // Existing placement with an already-invalid locale can still have other fields edited,
    // while changing its locale to another invalid path is rejected.
    let mut draft = demo();
    Arc::make_mut(draft.keyset.as_mut().unwrap())
        .placements
        .get_mut("hhkb")
        .unwrap()
        .locale = Some(LocaleRef::File(text("../existing.json")));
    let mut existing = keyset(&draft).placements.get("hhkb").unwrap().clone();
    existing.fill = Some(text("mod"));
    Edit::SetPlacement {
        name: text("hhkb"),
        placement: existing.clone(),
    }
    .apply(&mut draft)
    .unwrap();
    existing.locale = Some(LocaleRef::File(text("../other.json")));
    let err = Edit::SetPlacement {
        name: text("hhkb"),
        placement: existing,
    }
    .apply(&mut draft)
    .unwrap_err();
    assert!(matches!(err, EditError::BadName { kind: "locale", .. }));
}
