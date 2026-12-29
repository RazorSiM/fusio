//! Loading a project: reading its files, looking up what they name, and finding every problem.
//!
//! No problem stops it. Whatever has one is reported where it is and goes on as something that is
//! there but unknown, so that nothing that refers to it is a problem as well.
//!
//! - [`partly`] reads a file as far as it can be read, [`names`] looks up what one names.
//! - [`styles`], [`sources`] (what legends are drawn from), [`mod@print`] (kits' legends) and
//!   [`novelties`]: what keys refer to.
//! - [`kits`], [`keys`] and [`views`] (cameras and placements): the keyset itself.

mod colourways;
mod keys;
pub(crate) mod kits;
pub(crate) mod names;
mod novelties;
mod partly;
mod print;
pub(crate) mod sources;
pub(crate) mod styles;
mod views;

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use serde_json::{Map, Value, json};

use self::names::Names;
use self::novelties::Novelties;
use self::partly::{Lost, Partly};
use self::print::Printer;
use super::keyset::{DraftLoad, KEYSET_FILE, Keyset, MemoryFiles};
use super::kit::Style;
use crate::colour::HexColour;
use crate::material::Finish;
use crate::profile::bottom_row::Rows;
use crate::schema::{ColourRef, KeysetFile, LegendOptions, ResolvedColour, SCHEMA_VERSION};
use crate::{Diagnostic, JsonPath, ValidationError};

/// The code and the message of something wrong, for whoever knows the place to report it at.
type Problem = (Cow<'static, str>, String);

/// Load the project in a folder, as far as its problems let it. `memory` has files of it that count
/// instead of those in the folder.
pub fn load(folder: &Path, memory: &MemoryFiles) -> DraftLoad {
    let source = Source { folder, memory };
    let text = match source.read_text(KEYSET_FILE) {
        Ok(text) => text,
        Err((code, message)) => {
            let message = format!("{message} in {}", folder.display());
            return DraftLoad {
                keyset: None,
                diagnostics: vec![Diagnostic::new(KEYSET_FILE, "", code, message)],
            };
        }
    };
    let mut problems = ValidationError::new();
    let empty = json!({"name": "", "palette": {}, "styles": {}, "kits": []});
    let read = partly::read::<KeysetFile>(&text, KEYSET_FILE, &required(empty), &mut problems);
    let Some(Partly { mut file, lost }) = read else {
        return DraftLoad {
            keyset: None,
            diagnostics: problems.diagnostics,
        };
    };

    let colours = styles::colours(&file, &lost, &mut problems);
    for name in lost.names("palette") {
        // For the novelties that name it.
        file.palette.insert(name, HexColour::new(0, 0, 0).into());
    }
    let styles = styles::styles(&file, &lost, &colours, &mut problems);
    let sources = sources::read(folder, KEYSET_FILE, file.clone(), &lost, &mut problems);
    let kits_open = lost.field("kits") || lost.entries("kits").any(|kit| id_of(kit).is_none());
    let rows = Rows::new(file.profile, file.bottom_row).unwrap_or_else(|error| {
        let path = at(&["bottom_row"]);
        problems.push(Diagnostic::new(
            KEYSET_FILE,
            path,
            error.code(),
            error.to_string(),
        ));
        file.profile.into()
    });
    let mut loader = Loader {
        source,
        file: &file,
        rows,
        lost: &lost,
        colours,
        styles,
        kits: Names::new("unknown-kit", "kit", kits_open),
        printer: Printer::new(KEYSET_FILE, &sources, lost.field("legends")),
        novelties: Novelties::new(folder, &file.palette, lost.field("palette")),
        problems,
    };
    let kits = loader.load_kits();
    loader.check_the_rest();
    let backdrop = loader.colour(&file.backdrop, &at(&["backdrop"]));
    let colourways = loader.colourways();
    let cameras = loader.cameras(&kits);
    let placements = loader.placements(&kits);
    let Loader {
        styles, problems, ..
    } = loader;
    // Side by side, so without the styles that have a problem of their own.
    let whole = file.styles.iter().filter_map(|(name, style)| {
        let resolved = Arc::clone(styles.get(name)?);
        Some((resolved, style.process.clone()))
    });
    let (styles, processes) = whole.unzip();

    let keyset = Keyset {
        folder: folder.to_owned(),
        name: file.name,
        profile: rows.profile,
        bottom_row: rows.bottom,
        palette: file.palette,
        styles,
        colourways,
        context: sources.context,
        kits,
        backdrop,
        cameras,
        size: file.size,
        margin: file.margin,
        placements,
        processes,
        own: None,
    };
    DraftLoad {
        keyset: Some(keyset),
        diagnostics: in_order(problems).diagnostics,
    }
}

struct Loader<'a> {
    source: Source<'a>,
    file: &'a KeysetFile,
    rows: Rows,
    lost: &'a Lost,
    colours: Names<ResolvedColour>,
    styles: Names<Arc<Style>>,
    /// The kits by their files' names, each with its place among those that could be read.
    kits: Names<usize>,
    printer: Printer<'a>,
    novelties: Novelties<'a>,
    problems: ValidationError,
}

impl Loader<'_> {
    fn report(
        &mut self,
        file: &str,
        path: JsonPath,
        code: impl Into<Cow<'static, str>>,
        message: impl Into<String>,
    ) {
        self.problems
            .push(Diagnostic::new(file, path, code, message));
    }

    fn colour(&mut self, colour: &ColourRef, path: &JsonPath) -> ResolvedColour {
        match colour {
            ColourRef::Hex(hex) => ResolvedColour::new(None, *hex, Finish::Solid),
            ColourRef::Name(name) => {
                let path = path.clone();
                let found = self
                    .colours
                    .find(name, KEYSET_FILE, path, &mut self.problems);
                found.cloned().unwrap_or_else(styles::unknown_colour)
            }
        }
    }

    fn style(&mut self, name: &str, file: &str, path: JsonPath) -> Arc<Style> {
        let found = self.styles.find(name, file, path, &mut self.problems);
        found.cloned().unwrap_or_else(styles::unknown_style)
    }

    /// Check what is in the project's folder but on no key.
    fn check_the_rest(&mut self) {
        // The keyset's own legends are checked with those of a kit. This does it if there is none.
        self.printer.legends(
            &LegendOptions::default(),
            self.file.profile,
            KEYSET_FILE,
            &mut self.problems,
        );
        self.novelties.check_unused(&mut self.problems);
    }
}

/// The empty values of the fields that a file must have.
fn required(mut fields: Value) -> Map<String, Value> {
    fields["schema_version"] = SCHEMA_VERSION.into();
    let Value::Object(fields) = fields else {
        return Map::new();
    };
    fields
}

/// The kit that an entry of a keyset's `kits` names, whatever else is wrong with it.
fn id_of(entry: &Value) -> Option<&str> {
    entry.get("kit")?.as_str()
}

/// The path of a field in a field.
fn at(keys: &[&str]) -> JsonPath {
    let root = JsonPath::root();
    keys.iter().fold(root, |path, key| path.key(key))
}

/// The problems file by file, the keyset's own first, each once.
fn in_order(problems: ValidationError) -> ValidationError {
    let mut seen = HashSet::new();
    let mut files: Vec<String> = vec![KEYSET_FILE.to_owned()];
    let mut placed = Vec::new();
    for problem in problems {
        if !seen.insert(problem.clone()) {
            continue;
        }
        let place = files.iter().position(|file| *file == problem.file);
        let place = place.unwrap_or_else(|| {
            files.push(problem.file.clone());
            files.len() - 1
        });
        placed.push((place, problem));
    }
    placed.sort_by_key(|(place, _)| *place);
    ValidationError {
        diagnostics: placed.into_iter().map(|(_, problem)| problem).collect(),
    }
}

/// Where the project's JSON files come from.
#[derive(Clone, Copy)]
struct Source<'a> {
    folder: &'a Path,
    memory: &'a MemoryFiles,
}

impl Source<'_> {
    /// A file as text, or the code and the message of why there is none.
    fn read_text(&self, file: &str) -> Result<String, (&'static str, String)> {
        if let Some(text) = self.memory.get(file) {
            return Ok(text.to_owned());
        }
        fs::read_to_string(self.folder.join(file)).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => {
                ("missing-file", format!("there is no file '{file}'"))
            }
            _ => ("unreadable-file", format!("cannot read '{file}': {error}")),
        })
    }

    /// The ids of the kits that have a file, sorted.
    fn kits(&self) -> BTreeSet<String> {
        let there = files_in(&self.folder.join("kits"), "json").into_iter();
        let there = there.filter_map(|file| Some(file.file_stem()?.to_string_lossy().into_owned()));
        let own = self.memory.files.keys();
        let own = own.filter_map(|file| file.strip_prefix("kits/")?.strip_suffix(".json"));
        // As on disk, what is in a folder of its own there is none.
        let own = own.filter(|id| !id.contains('/'));
        there.chain(own.map(str::to_owned)).collect()
    }
}

/// The files in a folder with an extension, by name. None if there is no such folder.
fn files_in(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == extension))
        .collect();
    files.sort();
    files
}
