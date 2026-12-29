//! Loading a project that is being worked on: files that are not saved yet, and whatever is still
//! wrong with it.

use std::fs;
use std::path::Path;

use fusio_core::kit::keyset::{DraftLoad, Keyset, MemoryFiles, PlacementLayout};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::{Subject, draw_rgba, draw_sprites};
use serde_json::{Value, json};

use keyset_project::{broken, key, key_with, keyset, kit, project};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;

fn memory(files: &[(&str, String)]) -> MemoryFiles {
    let files = files.iter();
    MemoryFiles {
        files: files
            .map(|(path, text)| ((*path).to_owned(), text.clone()))
            .collect(),
    }
}

fn codes(draft: &DraftLoad) -> Vec<(&str, String, &str)> {
    let problems = draft.diagnostics.iter();
    problems
        .map(|p| (&*p.file, p.path.clone(), &*p.code))
        .collect()
}

/// Draw everything of a draft, as a window does.
fn draw(draft: &DraftLoad) -> usize {
    let keyset = draft.keyset.as_ref().expect("something to draw");
    let drawn = draw_sprites(keyset, 2.0).unwrap();
    assert_eq!(drawn.keys.len(), keyset.keys().count());
    draw_rgba(keyset, &[Subject::Sheet], 2.0).unwrap();
    for placement in &keyset.placements {
        // The seats of a layout may have problems of their own.
        if let Ok(layout) = Layout::of(&placement.layout, keyset.rows()) {
            let placed = place(keyset, &layout, Some(placement));
            draw_rgba(keyset, &[Subject::Keyboard(&placed)], 2.0).unwrap();
        }
    }
    drawn.keys.len()
}

fn base(keys: &Value) -> [(&'static str, String); 2] {
    [
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("Base", keys)),
    ]
}

#[test]
fn files_in_memory_count_and_those_in_the_folder_stay() {
    let layout = |legend: &str| {
        let seat = json!({"x": 0, "y": 0, "row": "R3", "accepted_legends": [legend]});
        json!({"schema_version": 1, "name": "One", "seats": [seat]}).to_string()
    };
    let placement = json!({"one": {"layout": "./layouts/one.json", "kits": ["base"]}});
    let mut files = base(&json!([key(0.0, "A")])).to_vec();
    files[0].1 = keyset(json!({"placements": placement}));
    files.push(("layouts/one.json", layout("A")));
    let folder = project(&files);
    let read = |file: &str| fs::read_to_string(folder.path().join(file)).unwrap();

    let own = Keyset::load_draft(folder.path(), &MemoryFiles::default());
    assert_eq!(own.diagnostics, []);
    assert_eq!(own.keyset.unwrap().keys().count(), 1);

    let kits = json!([{"kit": "base", "at": [0, 0]}, {"kit": "new", "at": [0, 2]}]);
    let edited = keyset(json!({"name": "Edited", "kits": kits, "placements": placement}));
    let draft = Keyset::load_draft(
        folder.path(),
        &memory(&[
            ("keyset.json", edited),
            (
                "kits/base.json",
                kit("Base", &json!([key(0.0, "A"), key(1.0, "B")])),
            ),
            ("kits/new.json", kit("New", &json!([key(0.0, "C")]))),
            ("layouts/one.json", layout("B")),
        ]),
    );
    assert_eq!(draft.diagnostics, []);
    let edited = draft.keyset.as_ref().unwrap();
    assert_eq!((&*edited.name, edited.keys().count()), ("Edited", 3));
    let PlacementLayout::File { layout, .. } = &edited.placements[0].layout else {
        panic!("a file");
    };
    assert_eq!(layout.seats[0].accepted_legends, ["B"]);
    assert_eq!(draw(&draft), 3);

    for (file, text) in &files {
        assert_eq!(read(file), *text, "{file}");
    }
    assert!(!folder.path().join("kits/new.json").exists());
}

#[test]
fn it_finds_what_loading_finds() {
    let projects = [
        broken(),
        base(&json!([key(0.0, "A"), key(0.5, "B")])).to_vec(),
        vec![("keyset.json", "{".to_owned())],
        Vec::new(),
    ];
    for files in projects {
        let folder = project(&files);
        let problems = Keyset::load(folder.path())
            .expect_err("problems")
            .diagnostics;
        let on_disk = Keyset::load_draft(folder.path(), &MemoryFiles::default());
        assert_eq!(on_disk.diagnostics, problems);
        // The same files, none of them saved.
        let json = files
            .iter()
            .filter(|(path, _)| Path::new(path).extension() == Some("json".as_ref()));
        let json: Vec<_> = json.cloned().collect();
        let in_memory = Keyset::load_draft(folder.path(), &memory(&json));
        assert_eq!(in_memory.diagnostics, problems);
    }
}

#[test]
fn whatever_is_wrong_the_rest_can_be_drawn() {
    let draft = |files: &[(&str, String)]| {
        Keyset::load_draft(project(files).path(), &MemoryFiles::default())
    };
    let overlapping = draft(&base(&json!([key(0.0, "A"), key(0.5, "B")])));
    assert_eq!(
        codes(&overlapping),
        [("kits/base.json", "keys[1]".to_owned(), "overlapping-keys")]
    );
    assert_eq!(draw(&overlapping), 2, "both are there");

    let keys = json!([
        key(0.0, "A"),
        key_with("Nonsense", json!({"x": 1})),
        key_with("text:\u{2603}", json!({"x": 2})),
        key_with("text:Far too long for a cap", json!({"x": 3})),
        key_with("B", json!({"x": 4, "style": "none"})),
        key_with("C", json!({"x": 5, "art": "none"})),
        key_with("D", json!({"x": 6, "row": "R9"})),
        key_with("E", json!({"x": 7, "shape": "iso"})),
        key_with("F", json!({"x": 8, "wide": 2})),
    ]);
    let wrong = draft(&base(&keys));
    assert!(wrong.diagnostics.len() >= 8, "{:?}", codes(&wrong));
    assert!(draw(&wrong) >= 5);

    draw(&draft(&broken()));
}

/// While a file is typed, it often is no JSON for a moment.
#[test]
fn without_a_keyset_that_can_be_read_there_may_still_be_kits() {
    let mut files = base(&json!([key(0.0, "A")]));
    files[0].1 = "{\"name\": ".to_owned();
    let draft = Keyset::load_draft(project(&files).path(), &MemoryFiles::default());
    assert_eq!(codes(&draft)[0], ("keyset.json", String::new(), "not-json"));
    if draft.keyset.is_some() {
        draw(&draft);
    }
    let nothing = Keyset::load_draft(Path::new("no such folder"), &MemoryFiles::default());
    assert!(nothing.keyset.is_none());
    assert_eq!(codes(&nothing)[0].2, "missing-file");
}
