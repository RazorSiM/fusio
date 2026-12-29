//! What a keyset gives to others.

use std::fs;
use std::path::{Path, PathBuf};

use fusio_core::kit::keyset::{Keyset, MemoryFiles};
use fusio_studio::export::{Counts, for_renderer, previews};
use tempfile::TempDir;

fn demo() -> (TempDir, Keyset) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("kits")).unwrap();
    fs::copy(from.join("keyset.json"), folder.path().join("keyset.json")).unwrap();
    for kit in fs::read_dir(from.join("kits")).unwrap() {
        let kit = kit.unwrap();
        fs::copy(kit.path(), folder.path().join("kits").join(kit.file_name())).unwrap();
    }
    let keyset = Keyset::load(folder.path()).unwrap();
    (folder, keyset)
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for file in fs::read_dir(folder).unwrap() {
        let file = file.unwrap().path();
        if file.is_dir() {
            files.extend(files_in(&file));
        } else {
            files.push(file);
        }
    }
    files.sort();
    files
}

#[test]
fn a_renderer_gets_all_it_needs() {
    let (folder, keyset) = demo();
    let exported = for_renderer(folder.path(), &keyset, false).unwrap();
    let files = files_in(&exported.folder);
    let names: Vec<_> = files.iter().map(|file| file.file_name().unwrap()).collect();
    assert_eq!(
        names,
        [
            "caps.glb",
            "case_hhkb.glb",
            "layout_hhkb.glb",
            "legends.png",
            "manifest.json"
        ]
    );
    let bytes: u64 = files
        .iter()
        .map(|file| file.metadata().unwrap().len())
        .sum();
    assert_eq!((exported.files, exported.bytes), (5, bytes));
    let hollow = for_renderer(folder.path(), &keyset, true).unwrap();
    assert!(hollow.bytes > exported.bytes, "stems and ribs");
}

#[test]
fn every_kit_and_keyboard_is_drawn_in_every_colourway() {
    let (folder, keyset) = demo();
    let exported = previews(folder.path(), &keyset).unwrap();
    // Six kits, the sheet and the keyboard, as SVG and PNG.
    assert_eq!(exported.files, 16);
    assert_eq!(files_in(&exported.folder).len(), 16);

    let file = folder.path().join("keyset.json");
    let text = fs::read_to_string(&file).unwrap();
    let night =
        "\"colourways\": {\"night\": {\"palette\": {\"Plaster\": \"#202428\"}}},\n  \"kits\"";
    fs::write(&file, text.replacen("\"kits\"", night, 1)).unwrap();
    let keyset = Keyset::load(folder.path()).unwrap();
    let exported = previews(folder.path(), &keyset).unwrap();
    assert_eq!(exported.files, 48);
    for name in [
        "night/kits.png",
        "default/layout_hhkb.svg",
        "compare_kit_base.png",
    ] {
        assert!(exported.folder.join(name).is_file(), "{name}");
    }
}

/// A keyset that is worked on may have names that no file can have.
#[test]
fn nothing_is_written_outside_the_folder() {
    let outer = tempfile::tempdir().unwrap();
    let (folder, _) = demo();
    let inside = outer.path().join("project");
    fs::rename(folder.path(), &inside).unwrap();
    let good = fs::read_to_string(inside.join("keyset.json")).unwrap();
    let night = "\"colourways\": {\"../../out\": {}}, \"kits\"";
    for (text, what) in [
        (
            good.replace("\"hhkb\":", "\"../../../out/hhkb\":"),
            "a keyboard",
        ),
        (good.replacen("\"kits\"", night, 1), "a colourway"),
    ] {
        assert_ne!(text, good);
        fs::write(inside.join("keyset.json"), text).unwrap();
        let draft = Keyset::load_draft(&inside, &MemoryFiles::default());
        assert!(!draft.diagnostics.is_empty(), "{what}");
        let keyset = draft.keyset.unwrap();
        let error = previews(&inside, &keyset).unwrap_err();
        assert!(error.to_string().contains("outside the folder"), "{error}");
        if what == "a keyboard" {
            assert!(for_renderer(&inside, &keyset, false).is_err());
            assert!(!inside.join("export").exists());
        }
        let there = fs::read_dir(outer.path()).unwrap().count();
        assert_eq!(there, 1, "{what}");
    }
}

#[test]
fn caps_are_counted_by_kind_and_kit() {
    let (_folder, keyset) = demo();
    let counts = Counts::of(&keyset);
    assert_eq!(
        (counts.keys, counts.caps.len(), counts.legends),
        (215, 24, 162)
    );
    let all: usize = counts.caps.iter().flat_map(|(_, kits)| kits).sum();
    assert_eq!(all, counts.keys);
    for (n, kit) in keyset.kits.iter().enumerate() {
        let own: usize = counts.caps.iter().map(|(_, kits)| kits[n]).sum();
        assert_eq!((own, &counts.kits[n]), (kit.keys.len(), &kit.name));
    }
    let plastics = counts.plastics.iter();
    let plastics: Vec<_> = plastics.map(|own| (&*own.name, own.is_metallic)).collect();
    assert_eq!(
        plastics,
        [
            ("Plaster", false),
            ("Ink", false),
            ("Damson", false),
            ("Ember", false),
            ("Copper", true)
        ]
    );
}
