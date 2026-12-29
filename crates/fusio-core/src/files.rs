//! Writing files, with the folders they are in, and which names and paths are safe to use.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process;

use crate::{Diagnostic, FusioError};

/// Writes a file, over the one of that name if there is one. The file is there whole or not at
/// all: its bytes go to a file beside it first, which then takes its name.
pub fn save(path: &Path, bytes: &[u8]) -> Result<(), FusioError> {
    make_folder_of(path)?;
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", process::id()));
    let beside = path.with_file_name(name);
    let written = fs::write(&beside, bytes).and_then(|()| fs::rename(&beside, path));
    written.map_err(|error| {
        // It may not even exist, and the first error is the one to tell.
        let _ = fs::remove_file(&beside);
        FusioError::io(path, error)
    })
}

/// Writes a file that people go on to edit. One that is there already is left as it is, which is
/// a problem of the input (`file-exists`).
pub fn create(path: &Path, bytes: &[u8]) -> Result<(), FusioError> {
    make_folder_of(path)?;
    let mut file = File::create_new(path).map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => FusioError::from(Diagnostic::new(
            path.display().to_string(),
            "",
            "file-exists",
            "it is there already and may hold your work: choose another name, or delete it first",
        )),
        _ => FusioError::io(path, error),
    })?;
    file.write_all(bytes).map_err(|error| {
        // It is our own, and only half of it is there.
        let _ = fs::remove_file(path);
        FusioError::io(path, error)
    })
}

/// Give a file that people have worked on another name, so that a new one can have its own:
/// `labels.svg` becomes `labels.edited.svg`, or `labels.edited-2.svg` if that is there already.
pub fn set_aside(path: &Path) -> Result<PathBuf, FusioError> {
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, extension) = (part(path.file_stem()), part(path.extension()));
    let mut aside = path.with_file_name(format!("{stem}.edited.{extension}"));
    for number in 2.. {
        if !aside.exists() {
            break;
        }
        aside = path.with_file_name(format!("{stem}.edited-{number}.{extension}"));
    }
    fs::rename(path, &aside).map_err(|error| FusioError::io(path, error))?;
    Ok(aside)
}

/// What keeps a name from being part of a file's, if anything does. A project goes from one system
/// to another, so what one of them forbids is out on all.
#[must_use]
pub fn unfit(name: &str) -> Option<String> {
    const FORBIDDEN: &str = r#"/\:*?"<>|"#;
    if name.trim() != name || name.is_empty() {
        return Some("it is empty, or has spaces around it".to_owned());
    }
    let bad = name
        .chars()
        .find(|c| FORBIDDEN.contains(*c) || c.is_control());
    if let Some(bad) = bad {
        return Some(format!("it has a {bad:?} in it"));
    }
    if name.ends_with('.') {
        return Some("it ends with a dot".to_owned());
    }
    is_device(name).then(|| "Windows keeps it for a device".to_owned())
}

/// Whether Windows takes a name for a device's, such as `NUL`. Case and extensions do not matter.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let port = ["COM", "LPT"]
        .iter()
        .find_map(|kind| stem.strip_prefix(kind));
    // It reads superscript digits as digits.
    let is_port = port.is_some_and(|port| {
        let mut digits = port.chars();
        matches!(
            digits.next(),
            Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}')
        ) && digits.next().is_none()
    });
    is_port || ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
}

/// Whether a path leaves the folder that it starts from. It is read as every system would: `/` and
/// `\` both part it, and a drive such as `C:` is another place.
#[must_use]
pub fn leads_outside(path: &str) -> bool {
    let has_drive = matches!(path.as_bytes(), [drive, b':', ..] if drive.is_ascii_alphabetic());
    let mut parts = path.split(['/', '\\']);
    has_drive || path.starts_with(['/', '\\']) || parts.any(|part| part == "..")
}

/// A path in a project without what says nothing: `./layouts//65.json` is `layouts/65.json`.
#[must_use]
pub fn plain(path: &str) -> String {
    let parts = path.split('/').filter(|part| !matches!(*part, "" | "."));
    parts.collect::<Vec<_>>().join("/")
}

/// The error of writing a file that would lead outside its folder. The names in a project that is
/// right never do, and one that is not may still be worked on.
pub fn check_inside(file: &str) -> Result<(), Diagnostic> {
    if leads_outside(file) {
        let message = format!("'{file}' would be outside the folder that it belongs in");
        return Err(Diagnostic::new(file, "", "path-outside-project", message));
    }
    Ok(())
}

fn make_folder_of(path: &Path) -> Result<(), FusioError> {
    path.parent().map_or(Ok(()), |folder| {
        fs::create_dir_all(folder).map_err(|error| FusioError::io(folder, error))
    })
}
