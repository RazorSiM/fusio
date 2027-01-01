//! Working on files that others work on as well.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use fusio_core::schema::{LayoutRef, Placement};
use fusio_studio::edit::{Edit, EditError, KeyRef};
use fusio_studio::keyboards::is_own;
use fusio_studio::project::{Project, Reloaded};
use fusio_studio::watch::{Change, watch};
use tempfile::TempDir;

/// A copy of the demo.
fn demo() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    fs::create_dir(folder.path().join("kits")).unwrap();
    fs::copy(demo.join("keyset.json"), folder.path().join("keyset.json")).unwrap();
    for kit in fs::read_dir(demo.join("kits")).unwrap() {
        let kit = kit.unwrap();
        fs::copy(kit.path(), folder.path().join("kits").join(kit.file_name())).unwrap();
    }
    folder
}

fn read(folder: &TempDir, file: &str) -> String {
    fs::read_to_string(folder.path().join(file)).unwrap()
}

/// Write a file with something in it replaced.
fn replace(folder: &TempDir, file: &str, old: &str, new: &str) {
    let text = read(folder, file);
    assert!(text.contains(old), "{file} has no {old}");
    fs::write(folder.path().join(file), text.replacen(old, new, 1)).unwrap();
}

fn all(folder: &TempDir) -> BTreeMap<String, String> {
    let kits = fs::read_dir(folder.path().join("kits")).unwrap();
    let kits = kits.map(|kit| format!("kits/{}", kit.unwrap().file_name().to_str().unwrap()));
    let files = kits.chain(["keyset.json".to_owned()]);
    files
        .map(|file| (file.clone(), read(folder, &file)))
        .collect()
}

fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| (*path).to_owned()).collect()
}

fn move_key(kit: &str, by: f64) -> Edit {
    let keys = vec![KeyRef {
        kit: kit.to_owned(),
        key: 0,
    }];
    Edit::MoveKeys {
        keys,
        by: [by, 0.0],
    }
}

fn name(project: &Project) -> &str {
    &project.now().keyset.as_ref().unwrap().name
}

fn codes(project: &Project) -> Vec<String> {
    let compiled = project.compile().unwrap();
    assert!(
        compiled.keyset.is_some(),
        "there is always something to show"
    );
    compiled
        .errors
        .iter()
        .map(|problem| format!("{} {}", problem.file, problem.code))
        .collect()
}

#[test]
fn only_what_was_changed_is_written_and_it_is_no_news() {
    let folder = demo();
    // Somebody writes this one in their own way.
    let own_way = read(&folder, "kits/kana.json").replace('\n', "\n\n");
    fs::write(folder.path().join("kits/kana.json"), &own_way).unwrap();
    let before = all(&folder);
    let mut project = Project::open(folder.path());
    assert_eq!(project.unsaved(), [""; 0]);
    assert_eq!(project.save().written, [""; 0]);

    project.edit(&move_key("base", 0.25)).unwrap();
    assert_eq!(project.unsaved(), ["kits/base.json"]);
    let saved = project.save();
    assert_eq!(saved.written, ["kits/base.json"]);
    assert!(saved.failed.is_empty() && saved.reloaded.is_empty());
    let after = all(&folder);
    let changed: Vec<_> = before
        .keys()
        .filter(|file| before[*file] != after[*file])
        .collect();
    assert_eq!(changed, ["kits/base.json"]);
    assert_eq!(before.len(), after.len(), "nothing is left beside them");

    // The watcher tells of it, as of anything else.
    let everything: Vec<String> = after.into_keys().collect();
    assert_eq!(project.reload(everything), Reloaded::default());
    assert_eq!(project.history().undo_label(), Some("Move a key"));

    // Taking it back is a change as well.
    assert!(project.undo().is_some());
    assert_eq!(project.save().written, ["kits/base.json"]);
    assert_eq!(all(&folder), before);
    assert!(project.redo() && project.save().written.len() == 1);
}

#[test]
fn what_others_change_in_one_go_is_one_step() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    // A new kit, and the keyset names it: what `fusio kit scaffold` and an edit do.
    let kit = read(&folder, "kits/numpad.json").replace("Numpad", "Second numpad");
    fs::write(folder.path().join("kits/second.json"), kit).unwrap();
    replace(
        &folder,
        "keyset.json",
        r#"{"kit": "numpad""#,
        r#"{"kit": "second", "at": [30, 0]}, {"kit": "numpad""#,
    );
    replace(
        &folder,
        "kits/base.json",
        r#""legend": "Esc""#,
        r#""legend": "text:Out""#,
    );

    let reloaded = project.reload(paths(&[
        "keyset.json",
        "kits/base.json",
        "kits/second.json",
    ]));
    assert_eq!(
        reloaded.files,
        ["keyset.json", "kits/base.json", "kits/second.json"]
    );
    assert_eq!(project.now().kits.len(), 7);
    assert_eq!(project.now().kits["base"].keys[0].legend, "text:Out");
    assert_eq!(codes(&project), [""; 0]);
    assert_eq!(
        project.history().undo_label(),
        Some("Changed on disk: 3 files")
    );
    assert_eq!(project.unsaved(), [""; 0]);

    // Back, and the files with it. That of the new kit stays, and nothing names it.
    assert!(project.undo().is_some() && project.history().undo_label().is_none());
    assert_eq!(project.now().kits.len(), 6);
    assert_eq!(project.save().written, ["keyset.json", "kits/base.json"]);
    assert!(read(&folder, "kits/base.json").contains(r#""legend": "Esc""#));
    assert!(folder.path().join("kits/second.json").exists());
    assert_eq!(codes(&project), [""; 0]);
    // And forth.
    assert!(project.redo());
    project.save();
    assert!(read(&folder, "keyset.json").contains("second"));
    assert!(read(&folder, "kits/base.json").contains("text:Out"));
}

#[test]
fn a_kit_that_is_named_again_is_read_again() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let with = read(&folder, "keyset.json");
    replace(
        &folder,
        "keyset.json",
        r#"    {"kit": "numpad", "at": [18.75, 1.25]},"#,
        "",
    );
    replace(
        &folder,
        "keyset.json",
        r#"["base", "numpad", "kana""#,
        r#"["base", "kana""#,
    );
    replace(
        &folder,
        "keyset.json",
        r#"["base", "numpad"]"#,
        r#"["base"]"#,
    );
    project.reload(paths(&["keyset.json"]));
    assert!(!project.now().kits.contains_key("numpad"));
    // Nobody is told of a change of a kit that is not named.
    replace(&folder, "kits/numpad.json", "Numpad", "Changed");
    assert!(project.reload(paths(&["kits/numpad.json"])).is_empty());
    fs::write(folder.path().join("keyset.json"), with).unwrap();
    project.reload(paths(&["keyset.json"]));
    assert_eq!(project.now().kits["numpad"].name, "Changed");
}

#[test]
fn while_something_is_dragged_neither_side_touches_the_other() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let before = all(&folder);
    project.edit_live(&move_key("base", 1.0)).unwrap();
    assert_eq!(project.save().written, [""; 0]);
    assert_eq!(all(&folder), before);

    replace(&folder, "keyset.json", "First Pour", "Second Pour");
    assert!(project.reload(paths(&["keyset.json"])).is_empty());
    assert_eq!(name(&project), "First Pour");
    project.edit_live(&move_key("base", 2.0)).unwrap();
    let reloaded = project.keep("Move a key");
    assert_eq!(reloaded.files, ["keyset.json"]);
    assert_eq!(reloaded.over, [""; 0], "the drag was in another file");
    assert_eq!(name(&project), "Second Pour");
    assert_eq!(project.now().kits["base"].keys[0].x, 2.0, "the drag stays");
    assert_eq!(project.save().written, ["kits/base.json"]);
    assert!(project.undo().is_some() && name(&project) == "First Pour");
    assert!(project.undo().is_some() && project.now().kits["base"].keys[0].x == 0.0);
}

/// While somebody types, a file is no JSON for a while.
#[test]
fn a_broken_file_leaves_its_last_good_version_and_is_not_written() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    for (file, old, new, code) in [
        ("kits/base.json", "\"keys\": [", "\"keys\": [[", "not-json"),
        (
            "kits/base.json",
            r#""row": "R1""#,
            r#""row": "R1", "colour": "red""#,
            "unknown-field",
        ),
        ("keyset.json", "\"palette\": {", "\"palette\": ", "not-json"),
    ] {
        let good = read(&folder, file);
        let keys = project.now().kits["base"].keys.len();
        replace(&folder, file, old, new);
        let broken = read(&folder, file);
        let reloaded = project.reload(paths(&[file]));
        assert_eq!(
            (reloaded.files.len(), &reloaded.broken[..]),
            (0, &paths(&[file])[..])
        );
        assert_eq!(codes(&project), [format!("{file} {code}")]);
        assert_eq!(project.now().kits["base"].keys.len(), keys);
        assert_eq!(project.history().undo_label(), None, "it is no step");

        // Nothing changes it, and what is changed elsewhere is saved.
        let edit = match file {
            "keyset.json" => Edit::SetName("Mine".to_owned()),
            _ => move_key("base", 1.0),
        };
        assert_eq!(project.edit(&edit), Err(EditError::Locked(file.to_owned())));
        assert!(project.edit_live(&edit).is_err());
        project.edit(&move_key("kana", 0.5)).unwrap();
        assert_eq!(project.save().written, ["kits/kana.json"]);
        assert_eq!(read(&folder, file), broken);
        assert!(project.undo().is_some());
        project.save();

        fs::write(folder.path().join(file), good).unwrap();
        let reloaded = project.reload(paths(&[file]));
        assert_eq!(reloaded.broken, [file]);
        assert_eq!(codes(&project), [""; 0]);
        assert!(project.edit(&edit).is_ok() && project.undo().is_some());
        project = Project::open(folder.path());
    }
}

#[test]
fn a_file_that_is_broken_from_the_start_shows_and_is_locked() {
    let folder = demo();
    replace(
        &folder,
        "kits/base.json",
        r#""row": "R1""#,
        r#""row": "R9""#,
    );
    let mut project = Project::open(folder.path());
    let compiled = project.compile().unwrap();
    assert_eq!(compiled.errors.len(), 1);
    let keyset = compiled.keyset.unwrap();
    assert_eq!(
        keyset.kit("base").unwrap().keys.len(),
        86,
        "all but the one key"
    );
    assert_eq!(project.locked().collect::<Vec<_>>(), ["kits/base.json"]);
    // It has no version here that could be changed.
    assert!(project.edit(&move_key("base", 1.0)).is_err());
    let before = all(&folder);
    project.edit(&Edit::SetName("Mine".to_owned())).unwrap();
    assert_eq!(project.save().written, ["keyset.json"]);
    assert_eq!(read(&folder, "kits/base.json"), before["kits/base.json"]);
}

#[test]
fn of_a_change_on_both_sides_that_on_disk_counts() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    project.edit(&move_key("base", 0.5)).unwrap();
    project.edit(&move_key("kana", 0.5)).unwrap();
    // Before this is saved, and before anybody tells of it.
    replace(
        &folder,
        "kits/base.json",
        "\"name\": \"Base\"",
        "\"name\": \"Theirs\"",
    );
    let theirs = read(&folder, "kits/base.json");
    let saved = project.save();
    assert_eq!(saved.written, ["kits/kana.json"]);
    assert_eq!(saved.reloaded.files, ["kits/base.json"]);
    assert_eq!(saved.reloaded.over, ["kits/base.json"]);
    assert_eq!(read(&folder, "kits/base.json"), theirs);
    let base = &project.now().kits["base"];
    assert_eq!((&*base.name, base.keys[0].x), ("Theirs", 0.0));
    assert_eq!(project.unsaved(), [""; 0]);

    // Whoever wants their own again takes a step back.
    assert!(project.undo().is_some());
    assert_eq!(project.now().kits["base"].keys[0].x, 0.5);
    assert_eq!(project.save().written, ["kits/base.json"]);
    assert!(!read(&folder, "kits/base.json").contains("Theirs"));
}

#[test]
fn a_file_that_is_deleted_comes_back_with_a_step_back() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let before = read(&folder, "kits/kana.json");
    fs::remove_file(folder.path().join("kits/kana.json")).unwrap();
    assert_eq!(
        project.reload(paths(&["kits/kana.json"])).files,
        ["kits/kana.json"]
    );
    assert_eq!(codes(&project), ["keyset.json missing-file"]);
    assert!(
        project.save().written.is_empty(),
        "it is not simply written again"
    );
    assert!(project.undo().is_some());
    assert_eq!(project.save().written, ["kits/kana.json"]);
    assert_eq!(read(&folder, "kits/kana.json"), before);
}

#[test]
fn a_new_kit_does_not_write_over_a_file_that_is_there() {
    let folder = demo();
    fs::write(folder.path().join("kits/mine.json"), "my notes").unwrap();
    let mut project = Project::open(folder.path());
    let kit = (*project.now().kits["numpad"]).clone();
    let add = |id: &str| Edit::AddKit {
        id: id.to_owned(),
        kit: kit.clone(),
        at: [40.0, 0.0],
    };
    let error = project.edit(&add("mine")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "there is a file 'kits/mine.json' already"
    );
    project.edit(&add("other")).unwrap();
    assert_eq!(project.save().written, ["keyset.json", "kits/other.json"]);
    // Back and forth, its file stays, and it is Studio's own.
    assert!(project.undo().is_some());
    project.save();
    project.edit(&add("other")).unwrap();
    project.save();
    assert_eq!(read(&folder, "kits/mine.json"), "my notes");
    assert_eq!(codes(&project), ["kits/other.json duplicate-name"]);
}

/// Nobody tells of a change of a file that the keyset does not name.
#[test]
fn a_kit_that_changed_while_it_was_not_wanted_is_looked_at_when_it_is_back() {
    let kana = "kits/kana.json";
    let delete = Edit::DeleteKit("kana".to_owned());
    let folder = demo();
    let mut project = Project::open(folder.path());
    let before = all(&folder);
    let away = |project: &mut Project| {
        project.edit(&delete).unwrap();
        assert_eq!(project.save().written, ["keyset.json"]);
    };

    // It is gone.
    away(&mut project);
    fs::remove_file(folder.path().join(kana)).unwrap();
    assert!(project.reload(paths(&[kana])).is_empty());
    assert!(project.undo().is_some());
    assert_eq!(project.unsaved(), ["keyset.json", kana]);
    assert_eq!(project.save().written, ["keyset.json", kana]);
    assert_eq!(all(&folder), before);
    assert_eq!(codes(&project), [""; 0]);

    // It says something else. That counts, and what was here is a step back.
    away(&mut project);
    replace(&folder, kana, "\"name\": \"Kana\"", "\"name\": \"Theirs\"");
    assert!(project.undo().is_some());
    let saved = project.save();
    assert_eq!(
        (&saved.reloaded.over[..], &saved.written[..]),
        (&paths(&[kana])[..], &paths(&["keyset.json"])[..])
    );
    assert_eq!(project.now().kits["kana"].name, "Theirs");
    assert!(read(&folder, kana).contains("Theirs"));
    assert!(project.undo().is_some());
    assert_eq!(project.save().written, [kana]);
    assert_eq!(all(&folder), before);

    // Another one of that name goes where the first one was.
    away(&mut project);
    fs::remove_file(folder.path().join(kana)).unwrap();
    let kit = (*project.now().kits["numpad"]).clone();
    let add = Edit::AddKit {
        id: "kana".to_owned(),
        kit,
        at: [40.0, 0.0],
    };
    project.edit(&add).unwrap();
    let saved = project.save();
    assert_eq!(saved.written, ["keyset.json", kana]);
    assert!(saved.reloaded.is_empty());
}

#[test]
fn a_broken_file_that_nothing_names_is_nobodys_concern() {
    let folder = demo();
    let kana = "kits/kana.json";
    let good = read(&folder, kana);
    let mut project = Project::open(folder.path());
    fs::write(folder.path().join(kana), "{").unwrap();
    project.reload(paths(&[kana]));
    assert_eq!(project.locked().collect::<Vec<_>>(), [kana]);
    let kit = (*project.now().kits["numpad"]).clone();
    project.edit(&Edit::DeleteKit("kana".to_owned())).unwrap();
    project.save();
    assert_eq!(project.locked().count(), 0);
    // Its file is still somebody's work.
    let add = Edit::AddKit {
        id: "kana".to_owned(),
        kit,
        at: [40.0, 0.0],
    };
    let error = project.edit(&add).unwrap_err();
    assert!(matches!(error, EditError::Taken { .. }), "{error}");
    assert_eq!(read(&folder, kana), "{");
    // With the kit, the mistake is back.
    assert!(project.undo().is_some());
    assert_eq!(project.save().written, ["keyset.json"]);
    assert_eq!(project.locked().collect::<Vec<_>>(), [kana]);
    assert_eq!(codes(&project), [format!("{kana} not-json")]);
    fs::write(folder.path().join(kana), good).unwrap();
    project.reload(paths(&[kana]));
    assert_eq!(codes(&project), [""; 0]);

    // Once it is gone, there is room for another one.
    fs::write(folder.path().join(kana), "{").unwrap();
    project.reload(paths(&[kana]));
    project.edit(&Edit::DeleteKit("kana".to_owned())).unwrap();
    project.save();
    fs::remove_file(folder.path().join(kana)).unwrap();
    project.edit(&add).unwrap();
    assert_eq!(project.save().written, ["keyset.json", kana]);
}

#[test]
fn whoever_takes_a_drag_back_sees_what_others_did_meanwhile() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    project.edit_live(&move_key("base", 1.0)).unwrap();
    replace(&folder, "keyset.json", "First Pour", "Second Pour");
    assert!(project.reload(paths(&["keyset.json"])).is_empty());
    let reloaded = project.undo().unwrap();
    assert_eq!(reloaded.files, ["keyset.json"]);
    assert_eq!(name(&project), "Second Pour");
    assert_eq!(project.now().kits["base"].keys[0].x, 0.0);

    // The same if nobody knows what has changed.
    project.edit_live(&move_key("base", 1.0)).unwrap();
    replace(&folder, "keyset.json", "Second Pour", "Third Pour");
    assert!(project.follow(Change::Anything).is_empty());
    assert!(project.reload(paths(&["novelties/a.svg"])).is_empty());
    let reloaded = project.keep("Move a key");
    assert_eq!(
        (&reloaded.files[..], reloaded.assets),
        (&paths(&["keyset.json"])[..], true)
    );
    assert_eq!(project.stop(), Reloaded::default(), "only once");
}

/// What is dragged may come to another file on its way.
#[test]
fn a_drag_does_not_come_to_a_file_that_is_broken() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    fs::write(folder.path().join("kits/kana.json"), "{").unwrap();
    project.reload(paths(&["kits/kana.json"]));
    project.edit_live(&move_key("base", 1.0)).unwrap();
    let error = project.edit_live(&move_key("kana", 1.0)).unwrap_err();
    assert_eq!(error, EditError::Locked("kits/kana.json".to_owned()));
    assert_eq!(project.now().kits["base"].keys[0].x, 1.0, "it stays there");
}

#[test]
fn a_layout_goes_nowhere_but_to_a_layout() {
    let folder = tempfile::tempdir().unwrap();
    let inside = folder.path().join("project");
    fs::create_dir(&inside).unwrap();
    for (file, text) in all(&demo()) {
        fs::create_dir_all(inside.join(&file).parent().unwrap()).unwrap();
        fs::write(inside.join(file), text).unwrap();
    }
    let mut project = Project::open(&inside);
    let layout = fusio_core::layout::ExampleBoard::Hhkb7u.layout();
    let mut placement = project
        .now()
        .keyset
        .as_ref()
        .unwrap()
        .placements
        .get("hhkb")
        .unwrap()
        .clone();
    let elsewhere = folder.path().join("evil.json");
    for path in [
        "../evil.json",
        "layouts/../../evil.json",
        "layouts\\..\\..\\evil.json",
        elsewhere.to_str().unwrap(),
        "C:evil.json",
        "keyset.json",
        "./keyset.json",
        "Keyset.JSON",
        "kits/base.json",
        "KITS//base.json",
        "layouts/evil.svg",
        "",
    ] {
        let edit = Edit::SetLayout {
            path: path.to_owned(),
            layout: layout.clone(),
        };
        assert!(
            matches!(project.edit(&edit), Err(EditError::BadName { .. })),
            "{path}"
        );
        assert!(project.edit_live(&edit).is_err(), "{path}");
        placement.layout = LayoutRef::File(path.to_owned());
        let edit = Edit::SetPlacement {
            name: "mine".to_owned(),
            placement: placement.clone(),
        };
        assert!(project.edit(&edit).is_err(), "{path}");
        assert!(!is_own(path) || path == "layouts/evil.svg", "{path}");
    }
    assert_eq!(project.unsaved(), [""; 0]);
    for path in [
        "layouts/mine.json",
        "boards/mine.json",
        "./layouts/other.json",
    ] {
        let layout = layout.clone();
        let path = path.to_owned();
        project.edit(&Edit::SetLayout { path, layout }).unwrap();
    }
    assert!(!elsewhere.exists());
}

/// Somebody has to be able to mend a keyboard bit by bit.
#[test]
fn a_keyboard_whose_layout_is_elsewhere_can_be_changed_otherwise() {
    let folder = demo();
    replace(&folder, "keyset.json", "example:hhkb-7u", "../hhkb.json");
    let mut project = Project::open(folder.path());
    let keyset = project.now().keyset.clone().unwrap();
    let mut placement = keyset.placements.get("hhkb").unwrap().clone();
    placement.fill = Some("mod".to_owned());
    let set = |placement: &Placement| Edit::SetPlacement {
        name: "hhkb".to_owned(),
        placement: placement.clone(),
    };
    project.edit(&set(&placement)).unwrap();
    placement.layout = LayoutRef::File("../other.json".to_owned());
    assert!(project.edit(&set(&placement)).is_err());
}

/// Both ways to write a path lead to the same file.
#[test]
fn a_layout_may_be_named_by_a_longer_way() {
    let folder = demo();
    let layout = fusio_core::layout::ExampleBoard::Hhkb7u.layout();
    let text = fusio_core::schema::write(&layout).unwrap();
    fs::create_dir(folder.path().join("layouts")).unwrap();
    fs::write(folder.path().join("layouts/mine.json"), text).unwrap();
    replace(
        &folder,
        "keyset.json",
        "example:hhkb-7u",
        "./layouts/mine.json",
    );
    let mut project = Project::open(folder.path());
    let name = |project: &Project| project.compile().unwrap().boards[0].layout.clone();
    let named = |name: &str| fusio_core::schema::LayoutFile {
        name: name.to_owned(),
        ..layout.clone()
    };
    let edit = Edit::SetLayout {
        path: "./layouts/mine.json".to_owned(),
        layout: named("Mine"),
    };
    project.edit(&edit).unwrap();
    assert_eq!(
        name(&project).as_deref(),
        Some("Mine"),
        "before it is saved"
    );
    project.save();
    let theirs = fusio_core::schema::write(&named("Theirs")).unwrap();
    fs::write(folder.path().join("layouts/mine.json"), theirs).unwrap();
    // The watcher knows nothing of the longer way.
    let reloaded = project.reload(paths(&["layouts/mine.json"]));
    assert_eq!(reloaded.files, ["./layouts/mine.json"]);
    assert_eq!(name(&project).as_deref(), Some("Theirs"));
}

#[test]
fn if_nobody_knows_what_has_changed_everything_is_looked_at() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    assert_eq!(
        project.follow(Change::Anything),
        Reloaded {
            assets: true,
            ..Reloaded::default()
        }
    );
    replace(
        &folder,
        "kits/kana.json",
        "\"name\": \"Kana\"",
        "\"name\": \"Theirs\"",
    );
    replace(&folder, "keyset.json", "First Pour", "Theirs");
    let reloaded = project.follow(Change::Anything);
    assert_eq!(reloaded.files, ["keyset.json", "kits/kana.json"]);
}

#[test]
fn pictures_and_fonts_are_told_of_and_are_no_step() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let reloaded = project.reload(paths(&["novelties/wave.svg"]));
    assert_eq!(
        reloaded,
        Reloaded {
            assets: true,
            ..Reloaded::default()
        }
    );
    assert_eq!(project.history().undo_label(), None);
}

#[test]
fn a_file_that_cannot_be_written_stays_unsaved() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let kit = (*project.now().kits["numpad"]).clone();
    // A file is where the folder of layouts would have to be.
    fs::write(folder.path().join("layouts"), "").unwrap();
    let layout = r#"{"schema_version": 1, "name": "One", "seats": [{"x": 0, "y": 0, "row": "R3", "accepted_legends": ["A"]}]}"#;
    let mut problems = fusio_core::ValidationError::new();
    let layout = fusio_core::schema::read(layout, "", &mut problems).unwrap();
    let path = "layouts/one.json".to_owned();
    project
        .edit(&Edit::SetLayout {
            path: path.clone(),
            layout,
        })
        .unwrap();
    project
        .edit(&Edit::AddKit {
            id: "other".to_owned(),
            kit,
            at: [40.0, 0.0],
        })
        .unwrap();
    let saved = project.save();
    assert_eq!(saved.written, ["keyset.json", "kits/other.json"]);
    assert_eq!(saved.failed.len(), 1);
    assert_eq!(project.unsaved(), [path]);
    fs::remove_file(folder.path().join("layouts")).unwrap();
    assert_eq!(project.save().written, ["layouts/one.json"]);
}

#[test]
fn a_file_is_inside_by_whatever_way_somebody_comes_to_it() {
    let folder = demo();
    let project = Project::open(folder.path());
    let inside = |file: &Path| project.inside(file);
    let kit = folder.path().join("kits").join("base.json");
    assert_eq!(inside(&kit).as_deref(), Some("kits/base.json"));
    let new = folder.path().join("kits").join("new.json");
    assert_eq!(inside(&new).as_deref(), Some("kits/new.json"));
    let elsewhere = tempfile::tempdir().unwrap();
    assert_eq!(inside(&elsewhere.path().join("base.json")), None);
    #[cfg(unix)]
    {
        let link = elsewhere.path().join("link");
        std::os::unix::fs::symlink(folder.path(), &link).unwrap();
        let kit = link.join("kits/base.json");
        assert_eq!(inside(&kit).as_deref(), Some("kits/base.json"));
        assert_eq!(Project::open(&link).folder(), project.folder());
    }
}

/// All of it together, with real events.
#[test]
fn the_watcher_tells_of_others_and_saving_goes_round_in_no_circle() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let (sender, told) = mpsc::channel();
    let _watcher = watch(project.folder(), move |change| {
        let _ = sender.send(change);
    })
    .unwrap();
    let next = || {
        told.recv_timeout(Duration::from_secs(5))
            .expect("to be told")
    };

    project.edit(&move_key("base", 0.25)).unwrap();
    assert_eq!(project.save().written, ["kits/base.json"]);
    // It may be told of twice, and Windows tells of its folder too.
    let own = Change::Files(paths(&["kits/base.json"]));
    let is_folder = |change: &Change| cfg!(windows) && *change == Change::Files(paths(&["kits"]));
    let mut told_of = Vec::new();
    let mut change = next();
    loop {
        let is_own = change == own;
        assert!(
            is_own || is_folder(&change),
            "not of the file on its way, but {change:?}"
        );
        told_of.push(change.clone());
        assert!(told_of.len() < 10, "round in a circle: {told_of:?}");
        let reloaded = project.follow(change);
        assert_eq!(reloaded.files, [""; 0]);
        assert!(!is_own || reloaded.is_empty(), "{reloaded:?}");
        assert_eq!(project.unsaved(), [""; 0]);
        match told.recv_timeout(Duration::from_millis(300)) {
            Ok(another) => change = another,
            Err(_) => break,
        }
    }
    assert!(told_of.contains(&own), "{told_of:?}");

    replace(&folder, "keyset.json", "First Pour", "Theirs");
    fs::create_dir(folder.path().join("novelties")).unwrap();
    let mut files = Vec::new();
    while name(&project) != "Theirs" {
        files.extend(project.follow(next()).files);
    }
    assert_eq!(files, ["keyset.json"]);
}

fn sample_locale(name: &str) -> fusio_core::schema::LocaleFile {
    fusio_core::schema::LocaleFile {
        schema: None,
        schema_version: fusio_core::schema::SchemaVersion,
        name: name.to_owned(),
        base: fusio_core::kit::iso::IsoLocale::Iso,
        keys: fusio_core::schema::NameMap::default(),
    }
}

fn write_locale(folder: &TempDir, rel_path: &str, name: &str) {
    let text = fusio_core::schema::write(&sample_locale(name)).unwrap();
    let full = folder.path().join(rel_path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

#[test]
fn external_edit_to_referenced_locale_reloads_and_save_does_not_overwrite() {
    let folder = demo();
    write_locale(&folder, "locales/ro.json", "Romanian");
    replace(
        &folder,
        "keyset.json",
        r#""layout": "example:hhkb-7u","#,
        r#""layout": "example:hhkb-7u", "locale": "locales/ro.json","#,
    );
    let mut project = Project::open(folder.path());
    assert_eq!(project.now().locales["locales/ro.json"].name, "Romanian");
    let mark_before = project.mark();

    write_locale(&folder, "locales/ro.json", "Romanian External");
    let disk_text = read(&folder, "locales/ro.json");
    let reloaded = project.reload(paths(&["locales/ro.json"]));
    assert_eq!(reloaded.files, ["locales/ro.json"]);
    assert_eq!(reloaded.broken, [""; 0]);
    assert_eq!(
        project.now().locales["locales/ro.json"].name,
        "Romanian External"
    );
    assert_ne!(project.mark(), mark_before);
    assert_eq!(project.unsaved(), [""; 0]);

    let saved = project.save();
    assert_eq!(saved.written, [""; 0]);
    assert_eq!(read(&folder, "locales/ro.json"), disk_text);
}

#[test]
fn unreferenced_locale_files_reload_discover_lock_and_track_mark() {
    let folder = demo();
    write_locale(&folder, "locales/extra.json", "Extra");
    // Uppercase `.JSON` must not be picked up as a valid locale file.
    write_locale(&folder, "locales/ignored.JSON", "Ignored");

    let mut project = Project::open(folder.path());
    assert!(project.now().locales.contains_key("locales/extra.json"));
    assert!(!project.now().locales.contains_key("locales/ignored.JSON"));
    let mark_initial = project.mark();

    // External edit via `reload`.
    write_locale(&folder, "locales/extra.json", "Extra V2");
    let reloaded = project.reload(paths(&["locales/extra.json"]));
    assert_eq!(reloaded.files, ["locales/extra.json"]);
    assert_eq!(project.now().locales["locales/extra.json"].name, "Extra V2");
    let mark_v2 = project.mark();
    assert_ne!(mark_v2, mark_initial);

    // External addition picked up via `reload_all` (`Change::Anything`).
    write_locale(&folder, "locales/added.json", "Added");
    let reloaded = project.follow(Change::Anything);
    assert_eq!(reloaded.files, ["locales/added.json"]);
    assert_eq!(project.now().locales["locales/added.json"].name, "Added");
    assert!(!project.now().locales.contains_key("locales/ignored.JSON"));

    // External corruption locks the unreferenced locale and blocks edits.
    fs::write(folder.path().join("locales/extra.json"), "{").unwrap();
    let reloaded = project.reload(paths(&["locales/extra.json"]));
    assert_eq!(reloaded.broken, ["locales/extra.json"]);
    assert_eq!(
        project.locked().collect::<Vec<_>>(),
        vec!["locales/extra.json"]
    );
    let err = project
        .edit(&Edit::SetLocale {
            path: "locales/extra.json".to_owned(),
            locale: sample_locale("Studio"),
        })
        .unwrap_err();
    assert_eq!(err, EditError::Locked("locales/extra.json".to_owned()));
    assert_eq!(read(&folder, "locales/extra.json"), "{");

    // External deletion removes it cleanly from `now().locales` and clears lock.
    fs::remove_file(folder.path().join("locales/extra.json")).unwrap();
    let reloaded = project.reload(paths(&["locales/extra.json"]));
    assert_eq!(reloaded.files, ["locales/extra.json"]);
    assert_eq!(reloaded.broken, ["locales/extra.json"]);
    assert!(!project.now().locales.contains_key("locales/extra.json"));
    assert_eq!(project.locked().count(), 0);
}

#[test]
fn dirty_locale_and_external_edit_triggers_conflict_instead_of_silent_overwrite() {
    let folder = demo();
    write_locale(&folder, "locales/ro.json", "Romanian");
    replace(
        &folder,
        "keyset.json",
        r#""layout": "example:hhkb-7u","#,
        r#""layout": "example:hhkb-7u", "locale": "locales/ro.json","#,
    );
    let mut project = Project::open(folder.path());

    // Dirty in-memory edit in Studio.
    project
        .edit(&Edit::SetLocale {
            path: "locales/ro.json".to_owned(),
            locale: sample_locale("Studio Edit"),
        })
        .unwrap();
    assert_eq!(project.unsaved(), ["locales/ro.json"]);

    // Concurrent external edit on disk before save.
    write_locale(&folder, "locales/ro.json", "External Edit");
    let external_text = read(&folder, "locales/ro.json");

    // Save must NOT overwrite the external edit; instead it reports conflict via `reloaded.over`.
    let saved = project.save();
    assert_eq!(saved.written, [""; 0]);
    assert_eq!(saved.reloaded.files, ["locales/ro.json"]);
    assert_eq!(saved.reloaded.over, ["locales/ro.json"]);
    assert_eq!(read(&folder, "locales/ro.json"), external_text);
    assert_eq!(
        project.now().locales["locales/ro.json"].name,
        "External Edit"
    );

    // Undo restores Studio's edit as one step back.
    assert!(project.undo().is_some());
    assert_eq!(project.now().locales["locales/ro.json"].name, "Studio Edit");
}

#[test]
fn custom_and_dot_slash_locale_paths_load_reload_and_save_cleanly() {
    for (ref_path, disk_rel, watch_path) in [
        ("./locales/ro.json", "locales/ro.json", "locales/ro.json"),
        ("custom/ro.json", "custom/ro.json", "custom/ro.json"),
    ] {
        let folder = demo();
        write_locale(&folder, disk_rel, "Romanian");
        replace(
            &folder,
            "keyset.json",
            r#""layout": "example:hhkb-7u","#,
            &format!(r#""layout": "example:hhkb-7u", "locale": "{ref_path}","#),
        );

        let mut project = Project::open(folder.path());
        assert_eq!(project.locked().count(), 0, "{ref_path}");
        assert_eq!(codes(&project), [""; 0], "{ref_path}");
        assert_eq!(
            project.now().locales.get(ref_path).map(|l| l.name.as_str()),
            Some("Romanian"),
            "{ref_path}"
        );
        // No duplicate plain alias loaded alongside `./locales/ro.json`.
        assert_eq!(project.now().locales.len(), 1, "{ref_path}");

        // Edit and save through Studio.
        project
            .edit(&Edit::SetLocale {
                path: ref_path.to_owned(),
                locale: sample_locale("Romanian Edited"),
            })
            .unwrap();
        let saved = project.save();
        assert_eq!(saved.written, [ref_path], "{ref_path}");
        assert!(read(&folder, disk_rel).contains("Romanian Edited"));

        // External edit detected through watcher path (plain form without `./`).
        write_locale(&folder, disk_rel, "Romanian External");
        let reloaded = project.reload(paths(&[watch_path]));
        assert_eq!(reloaded.files, [ref_path], "{ref_path}");
        assert_eq!(
            project.now().locales[ref_path].name,
            "Romanian External",
            "{ref_path}"
        );
        assert_eq!(project.unsaved(), [""; 0], "{ref_path}");
    }
}

#[test]
fn adding_and_removing_dot_slash_locale_ref_in_keyset_reconciles_disk_aliases() {
    let folder = demo();
    write_locale(&folder, "locales/ro.json", "Romanian");

    // 1. Open with unreferenced `locales/ro.json` discovered under plain path.
    let mut project = Project::open(folder.path());
    assert_eq!(
        project.now().locales.keys().collect::<Vec<_>>(),
        vec!["locales/ro.json"]
    );

    // 2. External keyset.json edit adds `"./locales/ro.json"` reference -> plain alias forgotten,
    // no duplicate entries in `locales`.
    replace(
        &folder,
        "keyset.json",
        r#""layout": "example:hhkb-7u","#,
        r#""layout": "example:hhkb-7u", "locale": "./locales/ro.json","#,
    );
    project.reload(paths(&["keyset.json"]));
    assert_eq!(
        project.now().locales.keys().collect::<Vec<_>>(),
        vec!["./locales/ro.json"]
    );
    assert_eq!(project.now().locales["./locales/ro.json"].name, "Romanian");
    assert_eq!(project.unsaved(), [""; 0]);

    // 3. External keyset.json edit removes `"./locales/ro.json"` reference -> unreferenced
    // `locales/ro.json` is immediately re-loaded under its canonical plain path.
    replace(
        &folder,
        "keyset.json",
        r#""layout": "example:hhkb-7u", "locale": "./locales/ro.json","#,
        r#""layout": "example:hhkb-7u","#,
    );
    project.reload(paths(&["keyset.json"]));
    assert_eq!(
        project.now().locales.keys().collect::<Vec<_>>(),
        vec!["locales/ro.json"]
    );
    assert_eq!(project.now().locales["locales/ro.json"].name, "Romanian");
    assert_eq!(project.locked().count(), 0);
    assert_eq!(project.unsaved(), [""; 0]);
}
