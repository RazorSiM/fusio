//! Files are written whole, nobody's work is written over, and names stay in their folder.

use std::fs;
use std::path::Path;

use fusio_core::FusioError;
use fusio_core::files::{create, leads_outside, save, unfit};

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_is_saved_whole_or_not_at_all() {
    let folder = tempfile::tempdir().unwrap();
    let deep = folder.path().join("new/folder");
    let file = deep.join("cap.stl");
    save(&file, b"first").unwrap();
    save(&file, b"then").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"then");
    assert_eq!(names_in(&deep), ["cap.stl"]);

    // A folder cannot be replaced by a file.
    let taken = deep.join("taken.stl");
    fs::create_dir(&taken).unwrap();
    let error = save(&taken, b"mesh").unwrap_err();
    assert!(matches!(&error, FusioError::Io { path, .. } if *path == taken));
    assert_eq!(names_in(&deep), ["cap.stl", "taken.stl"]);

    // Nor can a file hold one.
    let error = save(&file.join("in/cap.stl"), b"mesh").unwrap_err();
    assert!(matches!(&error, FusioError::Io { path, .. } if *path == file.join("in")));
}

#[test]
fn a_new_file_never_takes_the_place_of_another() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("new/art.svg");
    create(&file, b"mine").unwrap();
    let error = create(&file, b"yours").unwrap_err();
    let FusioError::Validation(problems) = error else {
        panic!("it is the input that is wrong: {error}");
    };
    assert_eq!(problems.diagnostics[0].code, "file-exists");
    assert_eq!(problems.diagnostics[0].file, file.display().to_string());
    assert_eq!(fs::read(&file).unwrap(), b"mine");
}

#[test]
fn a_name_is_fit_for_a_file_on_every_system() {
    let fit = [
        "base",
        "Base (v2)",
        "Night Shift",
        "v1.2",
        ".hidden",
        "Übermut",
        "黒",
        "console",
        "CON1",
        "COM",
        "COM0",
        "COM10",
        "LPTX",
        "nul-1",
        "my.nul",
    ];
    for name in fit {
        assert_eq!(unfit(name), None, "{name}");
    }
    let unfit_names = [
        "",
        " ",
        " base",
        "base ",
        ".",
        "..",
        "...",
        "base.",
        "../base",
        "a/b",
        "a\\b",
        "C:",
        "a*",
        "a?",
        "a<b",
        "a>b",
        "a|b",
        "a\"b",
        "a\nb",
        "a\0b",
        "CON",
        "con",
        "Prn",
        "AUX",
        "nul",
        "COM1",
        "com9",
        "LPT1",
        "lpt9",
        "COM\u{b9}",
        "nul.txt",
        "Con.tar.gz",
        "aux .txt",
    ];
    for name in unfit_names {
        assert!(unfit(name).is_some(), "{name:?}");
    }
    assert_eq!(unfit("NUL").unwrap(), "Windows keeps it for a device");
    assert_eq!(unfit("..").unwrap(), "it ends with a dot");
}

#[test]
fn a_path_stays_in_its_folder_on_every_system() {
    for path in [
        "own.ttf",
        "fonts/own.ttf",
        "./own.ttf",
        "a..b/c..d",
        "fonts\\own.ttf",
        "...",
        "é:x",
    ] {
        assert!(!leads_outside(path), "{path}");
    }
    let outside = [
        "..",
        "../own.ttf",
        "fonts/../../own.ttf",
        "fonts/..",
        "/etc/passwd",
        "\\own.ttf",
        "..\\own.ttf",
        "fonts\\..\\..\\own.ttf",
        "\\\\server\\share\\own.ttf",
        "C:\\own.ttf",
        "c:own.ttf",
    ];
    for path in outside {
        assert!(leads_outside(path), "{path}");
    }
}
