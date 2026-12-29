//! What the first screen says about a project.

use std::fs;
use std::path::Path;

use fusio_studio::overview::look_at;
use fusio_studio::project::Project;
use tempfile::TempDir;

/// The demo with something in its `keyset.json` replaced.
fn demo(old: &str, new: &str) -> TempDir {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("kits")).unwrap();
    for kit in fs::read_dir(from.join("kits")).unwrap() {
        let kit = kit.unwrap();
        fs::copy(kit.path(), folder.path().join("kits").join(kit.file_name())).unwrap();
    }
    let keyset = fs::read_to_string(from.join("keyset.json")).unwrap();
    assert!(keyset.contains(old));
    let keyset = keyset.replacen(old, new, 1);
    fs::write(folder.path().join("keyset.json"), keyset).unwrap();
    folder
}

const PLACEMENTS: &str = "\"placements\": {";

#[test]
fn a_project_says_the_same_as_when_it_is_open() {
    let bare = r#""placements": {"bare": {"layout": "example:alice", "kits": ["numpad"]},"#;
    let mistake = r#""margins": 2, "placements": {"#;
    let both =
        r#""margins": 2, "placements": {"bare": {"layout": "example:alice", "kits": ["numpad"]},"#;
    for (new, errors, lacks) in [
        (PLACEMENTS, 0, false),
        (bare, 0, true),
        (mistake, 1, false),
        (both, 1, true),
    ] {
        let folder = demo(PLACEMENTS, new);
        let seen = look_at(folder.path(), 200).unwrap();
        assert_eq!((seen.errors, seen.missing > 0), (errors, lacks), "{new}");
        let open = Project::open(folder.path()).compile().unwrap();
        assert_eq!(seen.errors, open.mistakes().count());
        assert_eq!(seen.missing, open.missing());
        assert_eq!((seen.kits, seen.caps), (6, 215));
        assert!(seen.picture.is_some());
    }
    assert!(look_at(Path::new("/no/such/project"), 200).is_none());
}
