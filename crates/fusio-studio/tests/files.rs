//! Working on files that others work on as well.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use fusio_studio::edit::{Edit, EditError, KeyRef};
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
    assert!(project.undo());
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
    assert!(project.undo() && project.history().undo_label().is_none());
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
    assert!(project.undo() && name(&project) == "First Pour");
    assert!(project.undo() && project.now().kits["base"].keys[0].x == 0.0);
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
        assert!(project.undo());
        project.save();

        fs::write(folder.path().join(file), good).unwrap();
        let reloaded = project.reload(paths(&[file]));
        assert_eq!(reloaded.broken, [file]);
        assert_eq!(codes(&project), [""; 0]);
        assert!(project.edit(&edit).is_ok() && project.undo());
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
    assert!(project.undo());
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
    assert!(project.undo());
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
    assert!(project.undo());
    project.save();
    project.edit(&add("other")).unwrap();
    project.save();
    assert_eq!(read(&folder, "kits/mine.json"), "my notes");
    assert_eq!(codes(&project), ["kits/other.json duplicate-name"]);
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
    let change = next();
    let own = Change::Files(paths(&["kits/base.json"]));
    assert_eq!(change, own, "not of the file on its way");
    assert!(project.follow(change).is_empty());
    assert_eq!(project.unsaved(), [""; 0]);
    assert!(
        told.recv_timeout(Duration::from_millis(300)).is_err(),
        "and that was all"
    );

    replace(&folder, "keyset.json", "First Pour", "Theirs");
    fs::create_dir(folder.path().join("novelties")).unwrap();
    let mut files = Vec::new();
    while name(&project) != "Theirs" {
        files.extend(project.follow(next()).files);
    }
    assert_eq!(files, ["keyset.json"]);
}
