//! The novelties that a project's keys name, each read and reported once.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use super::Problem;
use super::files_in;
use super::names::did_you_mean;
use crate::profile::spec::CapSpec;
use crate::schema::{Art, NameMap, PaletteColour};
use crate::surface::novelties::{BundledNovelty, Novelty};
use crate::{Diagnostic, JsonPath, ValidationError};

pub struct Novelties<'a> {
    folder: &'a Path,
    palette: &'a NameMap<PaletteColour>,
    /// Whether the palette may have more colours than those that could be read.
    open: bool,
    /// Those read so far, or what is wrong with a name.
    known: BTreeMap<String, Result<Arc<Novelty>, Vec<Problem>>>,
    /// The problems of novelties on caps that have been reported.
    told: HashSet<Diagnostic>,
}

impl<'a> Novelties<'a> {
    pub fn new(folder: &'a Path, palette: &'a NameMap<PaletteColour>, open: bool) -> Self {
        Self {
            folder,
            palette,
            open,
            known: BTreeMap::new(),
            told: HashSet::new(),
        }
    }

    /// The novelty that a key names, or what is wrong with the name. What is wrong with its file
    /// goes to `problems`, once.
    pub fn get(
        &mut self,
        name: &str,
        problems: &mut ValidationError,
    ) -> Result<Arc<Novelty>, Vec<Problem>> {
        if let Some(known) = self.known.get(name) {
            return known.clone();
        }
        let read = Novelty::load(name, self.folder, self.palette)
            .map(Arc::new)
            .map_err(|found| self.sort_out(name, found, problems));
        self.known.insert(name.to_owned(), read.clone());
        read
    }

    /// Tell what is wrong with a name from what is wrong with the file.
    fn sort_out(
        &self,
        name: &str,
        found: ValidationError,
        problems: &mut ValidationError,
    ) -> Vec<Problem> {
        let of_name = |p: &Diagnostic| p.file.is_empty() || p.code == "missing-file";
        let (of_name, of_file): (Vec<_>, Vec<_>) = found.into_iter().partition(of_name);
        problems.extend(
            of_file
                .into_iter()
                .filter(|p| !(self.open && p.code == "unknown-colour")),
        );
        let with_hint = |p: Diagnostic| {
            let files = files_in(&self.folder.join("novelties"), "svg");
            let own = files.iter().filter_map(|file| file.file_stem()?.to_str());
            let bundled = BundledNovelty::ALL.iter().map(|novelty| novelty.as_str());
            let near = did_you_mean(name, own.chain(bundled)).unwrap_or_default();
            (p.code, p.message + &near)
        };
        of_name.into_iter().map(with_hint).collect()
    }

    /// Check that a novelty is all on the printed top of a key's cap. One that is not is reported
    /// for the first key of all those on which it is the same.
    pub fn check(
        &mut self,
        novelty: &Novelty,
        cap: &CapSpec,
        on_key: &Art,
        (kit, key): (&str, &JsonPath),
        problems: &mut ValidationError,
    ) {
        let found = novelty.check(cap, on_key).err().unwrap_or_default();
        for mut problem in found {
            if self.told.insert(problem.clone()) {
                problem.message = format!("{} (on {kit}: {key})", problem.message);
                problems.push(problem);
            }
        }
    }

    /// Read the keyset's novelties that no key has asked for, for their problems.
    pub fn check_unused(&mut self, problems: &mut ValidationError) {
        for file in files_in(&self.folder.join("novelties"), "svg") {
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            for (code, message) in self.get(&name, problems).err().unwrap_or_default() {
                let file = format!("novelties/{name}.svg");
                problems.push(Diagnostic::new(file, "", code, message));
            }
        }
    }
}
