//! What is there from earlier runs, and what it was made from.
//!
//! `build/` and `renders/` each have a small file about what is in them, so that deleting one of
//! the folders is a way to start over, and leaves the other as it is.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io, iter, mem};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::program::ColourCheck;
use super::{Pictures, Renderer};
use crate::kit::load::names::unknown;
use crate::manifest::{ATLAS_FILE, CAPS_FILE, Export};
use crate::preview::kitsheet::Quality;
use crate::{Diagnostic, FusioError, ValidationError, files, schema};

const RECORD: &str = ".fusio.json";

/// A folder's record. One that is not there, or that makes no sense, is empty: then nothing of
/// what is there counts.
pub fn read<T: Default + DeserializeOwned>(folder: &Path) -> T {
    let text = fs::read(folder.join(RECORD)).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

pub fn write(folder: &Path, record: &impl Serialize) -> Result<(), FusioError> {
    let text = serde_json::to_vec_pretty(record);
    let text = text.map_err(|error| FusioError::runtime(error.to_string()))?;
    files::save(&folder.join(RECORD), &text)
}

/// About `build/`.
#[derive(Default, Serialize, Deserialize)]
pub struct BuildRecord {
    pub export: Option<Exported>,
    /// The one for Cycles.
    blend: Option<Built>,
    /// The one for `OctaneRender`. Neither makes the other out of date.
    octane: Option<Built>,
}

impl BuildRecord {
    /// What was built for a renderer.
    pub fn of(&self, renderer: Renderer) -> Option<&Built> {
        match renderer {
            Renderer::Cycles { .. } => self.blend.as_ref(),
            Renderer::Octane => self.octane.as_ref(),
        }
    }

    pub fn set(&mut self, renderer: Renderer, built: Option<Built>) {
        match renderer {
            Renderer::Cycles { .. } => self.blend = built,
            Renderer::Octane => self.octane = built,
        }
    }
}

/// An export that was written.
#[derive(Serialize, Deserialize)]
pub struct Exported {
    /// The project's.
    pub fingerprint: String,
    /// The [`identity`] of the Fusio that made it: a new one may make another export of the same
    /// project.
    pub fusio: String,
    pub files: Files,
    pub contents: Contents,
}

impl Exported {
    /// Whether an export of the project with this fingerprint would come out the same.
    pub fn is_of(&self, fingerprint: &str) -> bool {
        self.fingerprint == fingerprint && self.fusio == this_fusio()
    }
}

/// A `.blend` file, with what belongs to it and the report on its colours.
#[derive(Serialize, Deserialize)]
pub struct Built {
    pub key: String,
    /// Whether colours were to be checked.
    pub colour_check: bool,
    pub files: Files,
    pub colour: Option<ColourCheck>,
    pub warnings: Vec<Diagnostic>,
}

/// About `renders/`: its pictures, by the names of their files.
#[derive(Default, Serialize, Deserialize)]
pub struct RenderRecord(BTreeMap<String, Picture>);

#[derive(Serialize, Deserialize)]
pub struct Picture {
    key: String,
    stamp: Stamp,
}

impl Picture {
    pub fn now(key: &str, file: &Path) -> Result<Self, FusioError> {
        Ok(Self {
            key: key.to_owned(),
            stamp: Stamp::now(file)?,
        })
    }
}

impl RenderRecord {
    /// Whether a picture is there, made with this key and unchanged since.
    pub fn has(&self, file: &str, key: &str, folder: &Path) -> bool {
        let picture = self.0.get(file).filter(|picture| picture.key == key);
        picture.is_some_and(|picture| picture.stamp.is_of(&folder.join(file)))
    }

    pub fn add(&mut self, file: &str, picture: Picture) {
        self.0.insert(file.to_owned(), picture);
    }

    pub fn forget(&mut self, file: &str) {
        self.0.remove(file);
    }
}

/// A file's size and date, which change when somebody writes to it.
#[derive(PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    bytes: u64,
    modified: SystemTime,
}

impl Stamp {
    fn now(file: &Path) -> Result<Self, FusioError> {
        let look = || {
            let file = fs::metadata(file)?;
            Ok(Self {
                bytes: file.len(),
                modified: file.modified()?,
            })
        };
        look().map_err(|error| FusioError::io(file, error))
    }

    fn is_of(&self, file: &Path) -> bool {
        Self::now(file).is_ok_and(|now| now == *self)
    }
}

/// Some files of a folder as they were, by name.
#[derive(Serialize, Deserialize)]
pub struct Files(BTreeMap<String, Stamp>);

impl Files {
    pub fn now(folder: &Path, names: impl IntoIterator<Item = String>) -> Result<Self, FusioError> {
        let files = names.into_iter().map(|name| {
            let stamp = Stamp::now(&folder.join(&name))?;
            Ok((name, stamp))
        });
        files.collect::<Result<_, _>>().map(Self)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// Whether all of them are still there and unchanged.
    pub fn are_in(&self, folder: &Path) -> bool {
        let mut files = self.0.iter();
        files.all(|(name, stamp)| stamp.is_of(&folder.join(name)))
    }
}

/// What there is to render in an export, as digests: what has the same one looks the same.
#[derive(Clone, Serialize, Deserialize)]
pub struct Contents {
    pub slug: String,
    /// The names of the kit sheet's cameras.
    cameras: Vec<String>,
    /// What each of their pictures depends on. That is the whole kit sheet, as the lights are
    /// calibrated on all of it.
    kit_sheet: String,
    placements: Vec<PlacementContents>,
    /// What the `.blend` file holds.
    pub everything: String,
}

/// A keyboard that can be rendered.
#[derive(Clone, Serialize, Deserialize)]
struct PlacementContents {
    /// The placement's name.
    name: String,
    /// What its pictures are called.
    pictures: Vec<String>,
    /// What they depend on.
    shows: String,
}

/// Pictures that are taken together.
pub struct Shot {
    /// The camera or the placement.
    pub name: String,
    pub is_placement: bool,
    /// How the script is asked for them.
    pub option: String,
    /// Their files in `renders/`.
    pub files: Vec<String>,
    /// What they show: another one if they would come out differently from the same Blender.
    pub shows: String,
}

impl Contents {
    pub fn of(export: &Export) -> Result<Self, FusioError> {
        let bytes = |name: &str| {
            let file = export.files.iter().find(|file| file.name == name);
            file.map_or(&[][..], |file| &file.bytes)
        };
        // All but the placements is on the kit sheet or shared, and so are the lights.
        let mut shared = export.manifest.clone();
        let placements = mem::take(&mut shared.placements);
        // These two only say where it is from.
        shared.fingerprint.clear();
        shared.tool.version.clear();
        let shared = schema::write(&shared)?;
        let shared = digest([shared.as_bytes(), bytes(ATLAS_FILE), bytes(CAPS_FILE)]);
        let placements = placements.into_iter().map(|placement| {
            let case = placement.case.as_ref().map_or("", |case| &case.file);
            let text = schema::write(&placement)?;
            let shows = digest([shared.as_bytes(), text.as_bytes(), bytes(case)]);
            let name = placement.name;
            let pictures = match &placement.cameras[..] {
                [] => vec![name.clone()],
                several => several
                    .iter()
                    .map(|one| format!("{name}_{}", one.name))
                    .collect(),
            };
            Ok(PlacementContents {
                name,
                pictures,
                shows,
            })
        });
        let placements: Vec<_> = placements.collect::<Result<_, FusioError>>()?;
        let shown = placements
            .iter()
            .map(|placement| placement.shows.as_bytes());
        let everything = digest(iter::once(shared.as_bytes()).chain(shown));
        let sheet = export.manifest.kit_sheet.iter();
        let cameras = sheet.flat_map(|sheet| &sheet.cameras);
        Ok(Self {
            slug: export.manifest.slug.clone(),
            cameras: cameras.map(|camera| camera.name.clone()).collect(),
            kit_sheet: shared,
            placements,
            everything,
        })
    }

    /// What there is to do for some pictures. Names that are not there are a problem of the input.
    pub fn shots(
        &self,
        pictures: &Pictures,
        quality: Quality,
    ) -> Result<Vec<Shot>, ValidationError> {
        let cameras: Vec<&str> = self.cameras.iter().map(String::as_str).collect();
        let placements = self.placements.iter().map(|of| of.name.as_str());
        let placements: Vec<&str> = placements.collect();
        let mut problems = strangers("camera", &pictures.cameras, &cameras);
        problems.extend(strangers("placement", &pictures.placements, &placements));
        problems.into_result(())?;

        let all = *pictures == Pictures::default();
        let cameras = self.cameras.iter();
        let cameras = cameras.filter(|name| all || pictures.cameras.contains(name));
        let cameras = cameras.map(|name| Shot {
            name: name.clone(),
            is_placement: false,
            option: format!("--camera={name}"),
            files: vec![
                format!("{}_{name}_{quality}.png", self.slug),
                format!("{}_{name}_shadow_{quality}.png", self.slug),
            ],
            shows: self.kit_sheet.clone(),
        });
        let placements = self.placements.iter();
        let placements = placements.filter(|of| all || pictures.placements.contains(&of.name));
        let placements = placements.map(|of| {
            let files = of.pictures.iter();
            let files =
                files.map(|picture| format!("{}_layout_{picture}_{quality}.png", self.slug));
            Shot {
                name: of.name.clone(),
                is_placement: true,
                option: format!("--placement={}", of.name),
                files: files.collect(),
                shows: of.shows.clone(),
            }
        });
        Ok(cameras.chain(placements).collect())
    }
}

/// The problem of each name that is not among the known ones.
fn strangers(kind: &str, names: &[String], known: &[&str]) -> ValidationError {
    let names = names.iter().filter(|name| !known.contains(&name.as_str()));
    let mut problems = ValidationError::new();
    problems.extend(names.map(|name| {
        let message = unknown(kind, name, known.iter().copied());
        Diagnostic::new("", "", format!("unknown-{kind}"), message)
    }));
    problems
}

/// The SHA-256 of some parts, in hexadecimal.
pub fn digest<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        // Each after its length, so that no two lists of parts run into the same bytes.
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    let mut digits = String::new();
    for byte in hash.finalize() {
        // Writing to a string never fails.
        let _ = write!(digits, "{byte:02x}");
    }
    digits
}

/// What tells a program from the one that an update puts in its place, without running or even
/// reading it: where it really is, its size and its date. The place matters on systems that give
/// all files the same date, and every version a folder of its own.
pub fn identity(program: &Path) -> Result<String, FusioError> {
    let look = || -> io::Result<String> {
        let path = program.canonicalize()?;
        let file = path.metadata()?;
        let date = file.modified()?.duration_since(UNIX_EPOCH);
        let date = date.unwrap_or_default().as_nanos();
        Ok(format!("{} {} {date}", path.display(), file.len()))
    };
    look().map_err(|error| FusioError::io(program, error))
}

/// The [`identity`] of the running program, which has Fusio in it.
pub fn this_fusio() -> String {
    let program = env::current_exe().ok();
    let identity = program.and_then(|program| identity(&program).ok());
    identity.unwrap_or_default()
}
