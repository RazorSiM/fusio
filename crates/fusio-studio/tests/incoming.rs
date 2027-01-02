//! Keyboards and kits from elsewhere, in a project that is there.

use std::fs;
use std::path::Path;

use fusio_core::kit::kle::Kle;
use fusio_core::layout::ExampleBoard;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::LayoutFile;
use fusio_studio::compiled::Compiled;
use fusio_studio::edit::Edit;
use fusio_studio::incoming::{
    NewKit, add_kit, add_layout, free_layout_path, read_kle, same_kit, same_layout, told,
    told_of_kit, unfit_layout_path,
};
use fusio_studio::project::Project;
use fusio_studio::scaffold::{Order, Scaffold, Start};
use tempfile::TempDir;

fn project_of(start: Start, has_schemas: bool) -> (TempDir, Project) {
    let parent = tempfile::tempdir().unwrap();
    let order = Order {
        name: "Harbour".to_owned(),
        parent: parent.path().to_owned(),
        start,
        has_git: false,
        has_schemas,
    };
    let project = Project::open(&order.make().unwrap().folder);
    (parent, project)
}

fn project() -> (TempDir, Project) {
    project_of(Scaffold::Tkl.start(), true)
}

fn compiled(project: &Project) -> Compiled {
    let compiled = project.compile().unwrap();
    assert_eq!(compiled.errors, []);
    compiled
}

/// A kit from KLE's text, for this project.
fn kit(project: &Project, text: &str, name: &str) -> NewKit {
    let import = Kle::read(text, "pasted").unwrap().kit(name).unwrap();
    let keyset = compiled(project).keyset.unwrap();
    add_kit(project.now(), project.folder(), &keyset, &import, name).unwrap()
}

/// A row of keys in two colours, the first of which is the letters' of every new keyset.
const TWO_COLOURS: &str = r##"[{"c":"#E6DFD1","t":"#2C3034"},"Q","W","E",{"c":"#112233","t":"#ffffff","w":1.5},"Tab"],
[{"c":"#E6DFD1","t":"#2C3034"},"A","S","D"]"##;

#[test]
fn a_kit_brings_what_is_new_and_changes_nothing() {
    let (_folder, mut project) = project();
    let before = project.now().clone();
    let new = kit(&project, TWO_COLOURS, "Two colours");
    assert_eq!((&*new.id, &*new.kit.name), ("two-colours", "Two colours"));
    // The letters are in the keyset's own style. The other one has a name that is taken.
    assert_eq!(new.styles, ["mod-2"]);
    assert_eq!(new.colours, ["mod-cap", "mod-legend"]);
    let said = told_of_kit(&new, []);
    assert_eq!(
        said[0].words,
        "It adds the colours mod-cap and mod-legend, and the style mod-2 to the keyset."
    );
    let styles: Vec<&str> = new.kit.keys.iter().map(|key| &*key.style).collect();
    assert_eq!(
        styles,
        [
            "alpha", "alpha", "alpha", "mod-2", "alpha", "alpha", "alpha"
        ]
    );

    project.edit(&new.edit).unwrap();
    assert_eq!(
        project.history().undo_label(),
        Some("Add the kit two-colours")
    );
    let after = compiled(&project).keyset.unwrap();
    let (kits, new) = after.kits.split_at(2);
    let below = |kit: &fusio_core::kit::kit::Kit| kit.bounds().y1 + kit.at.y;
    let lowest = kits.iter().map(below).fold(0.0, f64::max);
    assert_eq!(new[0].bounds().y0 + new[0].at.y, lowest + 0.5);
    let own = before.keyset.as_ref().unwrap();
    let now = project.now().keyset.clone().unwrap();
    for (name, colour) in own.palette.iter() {
        assert_eq!(now.palette.get(name), Some(colour));
    }
    for (name, style) in own.styles.iter() {
        assert_eq!(now.styles.get(name), Some(style));
    }
    assert!(project.undo().is_some());
    assert_eq!(*project.now(), before);
}

#[test]
fn the_same_kit_twice_is_noticed_and_brings_nothing_new() {
    let (_folder, mut project) = project();
    let first = kit(&project, TWO_COLOURS, "Extra");
    let import = read_kle(TWO_COLOURS).unwrap().kit("Extra").unwrap();
    assert_eq!(same_kit(project.now(), &import), None);
    project.edit(&first.edit).unwrap();
    let second = kit(&project, TWO_COLOURS, "Extra");
    assert_eq!(same_kit(project.now(), &import), Some("extra"));
    assert_eq!((&*second.id, &*second.kit.name), ("extra-2", "Extra 2"));
    assert_eq!((second.styles.len(), second.colours.len()), (0, 0));
    project.edit(&second.edit).unwrap();
    assert_eq!(compiled(&project).keyset.unwrap().kits.len(), 4);
}

#[test]
fn a_kit_becomes_caps_of_the_keysets_profile() {
    let sa = Start {
        bottom_row: Some(SculptRow::R4),
        ..Scaffold::Sa.start()
    };
    let (_folder, project) = project_of(sa, false);
    let text =
        r#"[{"p":"CHERRY R0"},"Esc"],[{"p":"CHERRY R4"},"Z","X"],[{"p":"CHERRY R5","w":2},""]"#;
    let new = kit(&project, text, "From Cherry");
    let rows: Vec<SculptRow> = new.kit.keys.iter().map(|key| key.row).collect();
    assert_eq!(
        rows,
        [SculptRow::R1, SculptRow::R4, SculptRow::R4, SculptRow::R4]
    );
    assert_eq!(new.adapted.len(), 2, "{:?}", new.adapted);
    assert!(new.adapted[0].contains("Cherry") && new.adapted[0].contains("SA"));

    // The usual row in front of the lower letters is another one there.
    let (_folder, mut project) = project_of(Scaffold::Sa.start(), false);
    let new = kit(
        &project,
        "[\"Q\"],[\"A\"],[\"Z\"],[{\"w\":2},\"Ctrl\"]",
        "Without rows",
    );
    let rows: Vec<SculptRow> = new.kit.keys.iter().map(|key| key.row).collect();
    assert_eq!(
        rows,
        [SculptRow::R2, SculptRow::R3, SculptRow::R4, SculptRow::R3]
    );
    assert_eq!((new.adapted.len(), new.kit.profile), (0, None));

    // Wherever an L-shaped Enter lies, it has the one row that there is of it.
    let text = r#"["Q"],["A",{"x":0.25,"w":1.5,"h":2,"w2":2.25,"h2":1,"x2":-0.75,"y2":1},"Enter"],["Z"],[{"w":2},"Ctrl"]"#;
    let big = kit(&project, text, "With a large Enter");
    let enter = big
        .kit
        .keys
        .iter()
        .find(|key| key.legend == "Enter")
        .unwrap();
    let shape = ProfileId::Sa
        .profile()
        .l_shape(enter.shape.unwrap())
        .unwrap();
    assert_eq!(enter.row, shape.row);
    project.edit(&new.edit).unwrap();
    assert_eq!(compiled(&project).keyset.unwrap().profile, ProfileId::Sa);
}

#[test]
fn a_kit_for_one_colourway_is_for_all() {
    let (_folder, mut project) = project();
    let like = Edit::AddColourway {
        name: "night".to_owned(),
        like: "default".to_owned(),
    };
    project.edit(&like).unwrap();
    let new = kit(&project, TWO_COLOURS, "Extra");
    // Whoever looks at a colourway changes that one.
    project
        .edit(&new.edit.clone().in_colourway("night"))
        .unwrap();
    let keyset = compiled(&project).keyset.unwrap();
    for name in keyset.colourway_names() {
        let shown = keyset.with_colourway(name).unwrap();
        assert!(
            shown.styles.iter().any(|style| style.name == "mod-2"),
            "{name}"
        );
    }
    assert!(
        project
            .now()
            .keyset
            .as_ref()
            .unwrap()
            .styles
            .contains("mod-2")
    );
}

#[test]
fn a_turned_kit_lies_below_the_others_too() {
    let (_folder, mut project) = project();
    let text = include_str!("../../fusio-core/tests/golden/kle_split_rotated.json");
    let new = kit(&project, text, "Turned");
    project.edit(&new.edit).unwrap();
    let keyset = compiled(&project).keyset.unwrap();
    let [others @ .., kit] = &keyset.kits[..] else {
        panic!("there are kits");
    };
    let lowest = others.iter().map(|kit| kit.bounds().y1 + kit.at.y);
    let gap = kit.bounds().y0 + kit.at.y - lowest.fold(0.0, f64::max);
    assert!((gap - 0.5).abs() < 0.01, "{gap}");
}

// ---------------------------------------------------------------------------------- keyboards

fn layout() -> LayoutFile {
    let mut layout = ExampleBoard::SixtyAnsi.layout();
    "maker/board_60".clone_into(&mut layout.name);
    layout
}

#[test]
fn a_keyboard_is_added_as_one_step() {
    let (_folder, mut project) = project();
    let before = project.now().clone();
    let path = free_layout_path(project.now(), project.folder(), &layout().name);
    assert_eq!(path, "layouts/maker-board-60.json");
    let (edit, name) = add_layout(project.now(), &layout(), &path, true);
    assert_eq!(name.as_deref(), Some("maker-board-60"));
    project.edit(&edit).unwrap();
    let boards = compiled(&project).boards;
    assert_eq!(boards.len(), 2);
    assert_eq!((boards[1].totals.missing, boards[1].totals.seats), (0, 61));
    assert_eq!(project.save().failed.len(), 0);
    let text = fs::read_to_string(project.folder().join(&path)).unwrap();
    assert!(text.contains("\"$schema\": \"../schema/layout.schema.json\""));

    // The same again has another name, and somebody can be told.
    assert_eq!(same_layout(project.now(), &layout()), Some(&*path));
    let next = free_layout_path(project.now(), project.folder(), &layout().name);
    assert_eq!(next, "layouts/maker-board-60-2.json");
    let (edit, name) = add_layout(project.now(), &layout(), &next, true);
    assert_eq!(name.as_deref(), Some("maker-board-60-2"));
    project.edit(&edit).unwrap();
    project.undo();
    project.undo();
    assert_eq!(*project.now(), before);
}

#[test]
fn one_step_back_takes_the_files_back_as_well() {
    let (_folder, mut project) = project();
    let keyset = project.folder().join("keyset.json");
    let before = fs::read_to_string(&keyset).unwrap();
    let path = "layouts/mine.json";
    let file = project.folder().join(path);
    let (edit, _) = add_layout(project.now(), &layout(), path, true);
    project.edit(&edit).unwrap();
    project.save();
    assert!(file.exists());
    project.undo();
    project.save();
    assert!(!file.exists());
    assert_eq!(fs::read_to_string(&keyset).unwrap(), before);

    // It comes back with the step, and a kit is no different.
    project.redo();
    project.save();
    assert!(file.exists());
    let new = kit(&project, TWO_COLOURS, "Extra");
    project.edit(&new.edit).unwrap();
    project.save();
    let kit = project.folder().join("kits/extra.json");
    assert!(kit.exists());

    // What somebody else has changed since is theirs.
    fs::write(&kit, "{\"mine\": true}").unwrap();
    project.undo();
    project.undo();
    project.save();
    assert!(kit.exists() && !file.exists());
    assert_eq!(project.unsaved(), Vec::<String>::new());
}

#[test]
fn a_step_back_never_takes_files_that_were_there_before() {
    let (_folder, mut project) = project();
    let kit = project.folder().join("kits/numpad.json");
    project.edit(&Edit::DeleteKit("numpad".to_owned())).unwrap();
    project.save();
    project.undo();
    project.save();
    project.redo();
    project.save();
    assert!(kit.exists());
    project.undo();
    // Nor one that was made here and is only left out.
    let new = self::kit(&project, TWO_COLOURS, "Extra");
    project.edit(&new.edit).unwrap();
    project.save();
    project.edit(&Edit::DeleteKit("extra".to_owned())).unwrap();
    project.save();
    assert!(project.folder().join("kits/extra.json").exists());
}

#[test]
fn a_layout_can_be_only_a_file() {
    let (_folder, mut project) = project_of(Scaffold::Tkl.start(), false);
    let (edit, name) = add_layout(project.now(), &layout(), "layouts/a.json", false);
    assert_eq!(name, None);
    project.edit(&edit).unwrap();
    project.save();
    let file = project.folder().join("layouts/a.json");
    let read: LayoutFile = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!((read.seats.len(), read.schema), (61, None));
    assert_eq!(project.now().keyset.as_ref().unwrap().placements.len(), 1);
}

#[test]
fn a_path_for_a_layout_is_inside_the_project_and_free() {
    let (_folder, project) = project();
    let unfit = |path: &str| unfit_layout_path(project.now(), project.folder(), path);
    assert_eq!(unfit("layouts/65.json"), None);
    assert_eq!(unfit("layouts/mine/65.json"), None);
    for bad in [
        "",
        "65.json",
        "layouts/65",
        "layouts/.json",
        "layouts/../keyset.json",
        "/tmp/65.json",
        "layouts/a:b.json",
        "layouts//65.json",
    ] {
        assert!(unfit(bad).is_some(), "{bad}");
    }
    let there = project.folder().join("layouts");
    fs::create_dir(&there).unwrap();
    fs::write(there.join("65.json"), "{}").unwrap();
    assert!(unfit("layouts/65.json").unwrap().contains("already"));
    let free = |name| free_layout_path(project.now(), project.folder(), name);
    assert_eq!(free("65"), "layouts/65-2.json");
    assert_eq!(free("???"), "layouts/imported.json");
    assert_eq!(
        free("maker/board LAYOUT_iso_7u"),
        "layouts/maker-board-iso-7u.json"
    );
    assert_eq!(free("maker/board LAYOUT"), "layouts/maker-board.json");
    assert_eq!(free("standard/65_ANSI"), "layouts/standard-65-ansi.json");
    assert!(free(&"long".repeat(100)).len() < 100);
}

#[test]
fn a_file_of_something_else_is_told_apart() {
    let why = |text: &str| read_kle(text).unwrap_err();
    let layout = serde_json::to_string(&layout()).unwrap();
    assert!(why(&layout)[0].contains("a layout of Fusio"));
    assert!(why(r#"{"schema_version": 1, "keys": []}"#)[0].contains("a kit of Fusio"));
    assert!(why(r#"{"layouts": {}}"#)[0].contains("QMK keyboard definition"));
    assert!(
        why("{}")[0].contains("Not a keyboard-layout-editor file"),
        "{:?}",
        why("{}")
    );
    assert!(
        why("[\"Q\", ")[0].starts_with("Neither JSON"),
        "{:?}",
        why("[")
    );
    assert_eq!(why("").len(), 1);
    let two = why(r#"[["Q",{"x":"far"},"W"],["A",{"r":15},"S"]]"#);
    assert_eq!(two.len(), 2, "{two:?}");
    assert!(two[1].contains(", at [1]"), "{two:?}");
    assert_eq!(read_kle("[\"Q\"]").unwrap().name(), None);
}

#[test]
fn notes_of_a_kind_are_told_once() {
    let text = r#"[{"d":true},"a title",{"d":true},"another",{"d":true},"third"],["Macro One","Q",{"c":"red"},"Knob"]"#;
    let kle = Kle::read(text, "pasted").unwrap();
    let notes = kle.kit("X").unwrap().notes;
    let said = told(&notes);
    let find = |code: &str| said.iter().find(|told| told.code == code).unwrap();
    assert_eq!(said.iter().filter(|told| told.code == "decal").count(), 1);
    assert!(
        find("decal").words.ends_with(". 2 more are like that."),
        "{said:?}"
    );
    assert!(!find("decal").is_warning && find("literal-label").is_warning);
    assert!(
        find("literal-label")
            .words
            .ends_with(". One more is like that.")
    );
    assert!(
        find("unknown-colour").words.ends_with(" is there."),
        "{said:?}"
    );
    assert_eq!(told(&[]), []);
    assert!(Path::new("layouts").is_relative());
}
