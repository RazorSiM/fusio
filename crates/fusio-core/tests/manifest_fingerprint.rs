//! A fingerprint changes if and only if something that an export is made from does.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use fusio_core::FusioError;
use fusio_core::kit::keyset::Keyset;
use fusio_core::manifest::{Target, Underside, fingerprint};
use serde_json::json;
use tempfile::TempDir;

#[expect(dead_code, reason = "shared with tests of broken projects")]
mod keyset_project;

use keyset_project::{key, key_with, keyset, kit, project, svg};

/// The files that the keyset below uses, and those of them that only a layout needs.
const USED: [&str; 8] = [
    "keyset.json",
    "kits/base.json",
    "kits/extra.json",
    "fonts/own.ttf",
    "icons/arrow.svg",
    "icons/logo.svg",
    "novelties/spot.svg",
    "novelties/dot.svg",
];
const LAYOUT: &str = "layouts/desk.json";
/// Files that are in its folder all the same.
const UNUSED: [&str; 7] = [
    "kits/draft.json",
    "icons/spare.svg",
    "novelties/spare.svg",
    "layouts/spare.json",
    "fonts/spare.ttf",
    "notes.txt",
    "build/manifest.json",
];

fn whole_project() -> TempDir {
    let icon = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4mm" height="4mm" viewBox="0 0 4 4"><path d="M0 0H4V4Z"/></svg>"#;
    let art = svg(
        "legend",
        r##"fill="#112233"><circle cx="2" cy="2" r="1"/>"##,
    );
    let desk = json!({"schema_version": 1, "name": "Desk", "typing_angle_deg": 5,
        "seats": [{"x": 0, "y": 0, "row": "R3", "accepted_legends": ["A"]}]});
    let keyset = keyset(json!({
        "fonts": {"faces": {"Own": {"file": "fonts/own.ttf"}}, "default": "Own"},
        "glyphs": {"shift": {"file": "icons/arrow.svg"}, "&": {"path": "M0 0H8V10Z", "view_box": [0, 0, 9, 10]}},
        "icons": {"anchor": {"path": "M0 0H8V8Z", "view_box": [0, 0, 8, 8], "height_mm": 4.5}},
        "legends": {
            "Logo": {"icon": "logo"},
            "Anchor": {"items": [{"icon": "anchor"}, {"icon": "tab"}, {"text": "x", "at": "br"}]},
            "A logo": {"base": "A", "add": [{"icon": "logo", "size": 0.5, "at": "br"}]},
        },
        "kits": [{"kit": "base", "at": [0, 0]}, {"kit": "extra", "at": [0, 2]}],
        "placements": {
            "desk": {"layout": LAYOUT, "kits": ["base"]},
            "example": {"layout": "example:hhkb-7u", "kits": ["base"]},
        },
    }));
    let base = json!([
        key(0.0, "A"),
        key(1.0, "Logo"),
        key(2.0, "Anchor"),
        key_with("Esc", json!({"x": 3, "art": "spot"})),
        key_with("Esc", json!({"x": 4, "art": "fusio/pour"})),
    ]);
    let extra = json!([key_with("Esc", json!({"art": {"name": "dot", "at": "tl"}}))]);
    let folder = project(&[
        ("keyset.json", keyset),
        ("kits/base.json", kit("Base", &base)),
        ("kits/extra.json", kit("Extra", &extra)),
        ("kits/draft.json", kit("Draft", &json!([key(0.0, "B")]))),
        ("icons/arrow.svg", icon.to_owned()),
        ("icons/logo.svg", icon.to_owned()),
        ("icons/spare.svg", icon.to_owned()),
        ("novelties/spot.svg", art.clone()),
        ("novelties/dot.svg", art.clone()),
        ("novelties/spare.svg", art),
        (LAYOUT, desk.to_string()),
        ("layouts/spare.json", "{}".to_owned()),
        ("fonts/spare.ttf", String::new()),
        ("notes.txt", "mine".to_owned()),
        ("build/manifest.json", "{}".to_owned()),
    ]);
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/Jost/Jost[wght].ttf"
    );
    fs::copy(font, folder.path().join("fonts/own.ttf")).unwrap();
    Keyset::load(folder.path()).unwrap_or_else(|problems| panic!("{problems}"));
    folder
}

fn all(project: &Path) -> [String; 3] {
    [Target::Kits, Target::Layout, Target::All]
        .map(|target| fingerprint(project, target, Underside::Closed).unwrap())
}

#[test]
fn it_is_that_of_the_target_and_not_of_the_place() {
    let folder = whole_project();
    let prints = all(folder.path());
    for print in &prints {
        assert_eq!(print.len(), 64);
        let digit = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
        assert!(print.chars().all(digit));
    }
    assert_eq!(prints.iter().collect::<BTreeSet<_>>().len(), 3);
    assert_eq!(all(&folder.path().join("keyset.json")), prints);

    let parent = tempfile::tempdir().unwrap();
    let moved = parent.path().join("moved");
    fs::rename(folder.path(), &moved).unwrap();
    assert_eq!(all(&moved), prints);
}

#[test]
fn it_changes_with_every_file_that_is_used_and_with_no_other() {
    let folder = whole_project();
    let before = all(folder.path());
    // Files that no reader minds a space after.
    let touch = |file: &str| {
        let path = folder.path().join(file);
        let mut bytes = fs::read(&path).unwrap();
        bytes.push(b' ');
        let old = fs::read(&path).unwrap();
        fs::write(&path, bytes).unwrap();
        let after = all(folder.path());
        fs::write(&path, old).unwrap();
        after
    };
    for file in USED {
        let after = touch(file);
        assert!(before.iter().zip(&after).all(|(a, b)| a != b), "{file}");
    }
    let after = touch(LAYOUT);
    let same = [0, 1, 2].map(|target| before[target] == after[target]);
    assert_eq!(same, [true, false, false]);
    for file in UNUSED {
        assert_eq!(touch(file), before, "{file}");
    }
    assert_eq!(all(folder.path()), before);

    // The same bytes under each other's names are not the same project.
    let [spot, dot] = ["spot", "dot"].map(|name| format!("novelties/{name}.svg"));
    let swapped = svg(
        "legend",
        r##"fill="#445566"><circle cx="2" cy="2" r="1"/>"##,
    );
    fs::write(folder.path().join(&spot), &swapped).unwrap();
    let first = all(folder.path());
    fs::copy(folder.path().join(&dot), folder.path().join(&spot)).unwrap();
    fs::write(folder.path().join(&dot), &swapped).unwrap();
    assert!(first.iter().zip(all(folder.path())).all(|(a, b)| *a != b));
}

#[test]
fn without_placements_all_is_the_kits() {
    let folder = project(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("Base", &json!([key(0.0, "A")]))),
    ]);
    let [kits, _, all] = all(folder.path());
    assert_eq!(kits, all);
}

#[test]
fn a_file_that_is_not_there_is_an_error() {
    let folder = whole_project();
    let icon = folder.path().join("icons/logo.svg");
    fs::remove_file(&icon).unwrap();
    let error = fingerprint(folder.path(), Target::Kits, Underside::Closed).unwrap_err();
    assert!(error.to_string().contains("logo.svg"), "{error}");
    assert!(
        fingerprint(
            &folder.path().join("nowhere"),
            Target::Kits,
            Underside::Closed
        )
        .is_err()
    );
}

/// What the loader says of a project is said by then too, but this reads its files before that.
#[test]
fn no_file_outside_the_project_is_read() {
    let parent = tempfile::tempdir().unwrap();
    let secret = parent.path().join("secret");
    for ending in ["ttf", "svg", "json"] {
        // Each could be read, and is what its reader takes.
        let kit = kit("Base", &json!([key(0.0, "A")]));
        fs::write(secret.with_extension(ending), kit).unwrap();
    }
    let absolute = secret.display().to_string();
    let outside = "path-outside-project";
    let face = |file: String| json!({"fonts": {"faces": {"Own": {"file": file}}}});
    let glyph = |file: String| json!({"glyphs": {"Q": {"file": file}}});
    let icon = |name: &str| json!({"legends": {"Logo": {"icon": name}}});
    let kits = |name: &str| json!({"kits": [{"kit": name, "at": [0, 0]}]});
    let layout = |file: String| json!({"placements": {"desk": {"layout": file, "kits": ["base"]}}});
    let plain = || json!([key(0.0, "A")]);
    let art = |name: &str| json!([key_with("Esc", json!({"art": name}))]);
    let cases = [
        (face("../secret.ttf".into()), plain(), outside),
        (face("fonts/../../secret.ttf".into()), plain(), outside),
        (face(format!("{absolute}.ttf")), plain(), outside),
        (glyph("../secret.svg".into()), plain(), outside),
        (glyph(format!("{absolute}.svg")), plain(), outside),
        (layout("../secret.json".into()), plain(), outside),
        (layout(format!("{absolute}.json")), plain(), outside),
        (icon("../../secret"), plain(), "bad-icon-name"),
        (icon(&absolute), plain(), "bad-icon-name"),
        (kits("../../secret"), plain(), "bad-kit-name"),
        (kits(&absolute), plain(), "bad-kit-name"),
        (kits(".."), plain(), "bad-kit-name"),
        (kits("NUL"), plain(), "bad-kit-name"),
        (json!({}), art("../../secret"), "bad-novelty-name"),
        (json!({}), art(&absolute), "bad-novelty-name"),
        (json!({}), art("fusio/../../secret"), "bad-novelty-name"),
    ];
    for (more, keys, code) in cases {
        let folder = parent.path().join("project");
        fs::create_dir_all(folder.join("kits")).unwrap();
        // So that the way out of each of them is there.
        for name in ["fonts", "icons", "novelties", "novelties/fusio"] {
            fs::create_dir_all(folder.join(name)).unwrap();
        }
        fs::write(folder.join("keyset.json"), keyset(more.clone())).unwrap();
        fs::write(folder.join("kits/base.json"), kit("Base", &keys)).unwrap();
        let error = fingerprint(&folder, Target::All, Underside::Closed).unwrap_err();
        let FusioError::Validation(problems) = error else {
            panic!("{more} {keys}: it was read: {error}");
        };
        assert_eq!(problems.diagnostics[0].code, code, "{more} {keys}");
        assert!(Keyset::load(&folder).is_err(), "{more} {keys}");
    }
}

#[test]
fn hollow_caps_are_another_export() {
    let folder = whole_project();
    let of = |underside| fingerprint(folder.path(), Target::Kits, underside).unwrap();
    assert_ne!(of(Underside::Closed), of(Underside::Hollow));
}
