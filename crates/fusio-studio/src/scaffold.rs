//! New projects.

use std::path::{Path, PathBuf};

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::profile::ProfileId;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::schema::{self, KeysetFile, KitEntry, LayoutRef, Placement};
use fusio_core::{Diagnostic, FusioError, ValidationError, files};

/// A kit of a new project.
struct Part {
    id: &'static str,
    preset: KitPreset,
    /// Where it lies on the sheet. `None`: below those before it.
    at: Option<[f64; 2]>,
}

impl Part {
    const fn new(id: &'static str, preset: KitPreset) -> Self {
        Self {
            id,
            preset,
            at: None,
        }
    }

    const fn beside(id: &'static str, preset: KitPreset, at: [f64; 2]) -> Self {
        Self {
            id,
            preset,
            at: Some(at),
        }
    }
}

/// What a new project starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaffold {
    /// A tenkeyless base kit and a numpad.
    Tkl,
    /// The same in SA profile.
    Sa,
    /// A tenkeyless base, and what an Alice and a tsangan board need besides.
    Alice,
    /// A 40% board, and what a split one needs besides.
    Forty,
}

impl Scaffold {
    pub const ALL: [Self; 4] = [Self::Tkl, Self::Sa, Self::Alice, Self::Forty];

    #[must_use]
    pub const fn profile(self) -> ProfileId {
        match self {
            Self::Sa => ProfileId::Sa,
            Self::Tkl | Self::Alice | Self::Forty => ProfileId::Cherry,
        }
    }

    /// The kits, and the keyboard that shows them.
    fn parts(self) -> (&'static [Part], ExampleBoard) {
        const BASE: Part = Part::new("base", KitPreset::TklBase);
        match self {
            Self::Tkl | Self::Sa => {
                // In line with the base's own rows.
                const NUMPAD: Part = Part::beside("numpad", KitPreset::Numpad, [18.75, 1.25]);
                (&[BASE, NUMPAD], ExampleBoard::TklAnsi)
            }
            Self::Alice => {
                const ALICE: Part = Part::new("alice", KitPreset::Alice);
                const TSANGAN: Part = Part::new("tsangan", KitPreset::Tsangan);
                (&[BASE, ALICE, TSANGAN], ExampleBoard::Alice)
            }
            Self::Forty => {
                const FORTY: Part = Part::new("forty", KitPreset::Forty);
                const SPLIT: Part = Part::new("split", KitPreset::Split);
                (&[FORTY, SPLIT], ExampleBoard::Ortho4x12)
            }
        }
    }

    /// How many caps it has.
    #[must_use]
    pub fn caps(self) -> usize {
        let (kits, _) = self.parts();
        let kits = kits.iter().map(|part| part.preset.kit_of(self.profile()));
        kits.map(|kit| kit.keys.len()).sum()
    }

    /// The files of a project with this name, by their paths in its folder, in the order to write them.
    pub fn files(self, name: &str) -> Result<Vec<(String, String)>, FusioError> {
        let rows = Rows::from(self.profile());
        let (kits, keyboard) = self.parts();
        // Its colours and styles are those of every new project.
        let template = ProjectTemplate::Minimal.files(name, rows)?;
        let mut problems = ValidationError::new();
        let keyset = template.iter().find(|(file, _)| file == KEYSET_FILE);
        let keyset = keyset.and_then(|(file, text)| schema::read(text, file, &mut problems));
        let mut keyset: KeysetFile = keyset.ok_or(problems)?;
        let mut files = Vec::new();
        let mut bottom = 0.0;
        keyset.kits.clear();
        for part in kits {
            let kit = part.preset.kit_of(rows);
            let at = part.at.unwrap_or([0.0, bottom]);
            let ends = kit.keys.iter().map(|key| at[1] + key.y + key.h);
            // Half a unit between two kits.
            bottom = ends.fold(bottom, |bottom, end| f64::max(bottom, end + 0.5));
            keyset.kits.push(KitEntry {
                kit: part.id.to_owned(),
                at,
            });
            files.push((format!("kits/{}.json", part.id), schema::write(&kit)?));
        }
        let placement = Placement {
            layout: LayoutRef::Example(keyboard),
            kits: kits.iter().map(|part| part.id.to_owned()).collect(),
            fill: None,
            swap: schema::NameMap::default(),
            camera: schema::KeyboardCameras::default(),
        };
        keyset.placements.insert("desk", placement);
        // The keyset comes last: until then, there is no project that lacks its kits.
        files.push((KEYSET_FILE.to_owned(), schema::write(&keyset)?));
        Ok(files)
    }

    /// Write a new project into a folder of its own, called after it, and say where that is.
    pub fn create(self, name: &str, parent: &Path) -> Result<PathBuf, FusioError> {
        let name = name.trim();
        let folder = parent.join(folder_name(name)?);
        if folder.exists() {
            let message = format!("{} is there already: choose another name", folder.display());
            return Err(Diagnostic::new("", "", "file-exists", message).into());
        }
        for (file, text) in self.files(name)? {
            files::create(&folder.join(file), text.as_bytes())?;
        }
        Ok(folder)
    }
}

/// The name of a project's folder: `First Pour` is in `first-pour`.
fn folder_name(name: &str) -> Result<String, FusioError> {
    let parts = name.split(|c: char| !(c.is_alphanumeric() || "-_.".contains(c)));
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    let folder = parts.join("-").to_lowercase();
    match files::unfit(&folder) {
        None => Ok(folder),
        Some(why) => {
            let message = format!("a keyset called '{name}' has no name for its folder: {why}");
            Err(Diagnostic::new("", "", "bad-name", message).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use fusio_core::kit::keyset::Keyset;
    use fusio_core::manifest::check_keyboards;

    use super::*;

    #[test]
    fn every_new_project_is_right_from_the_start() {
        let parent = tempfile::tempdir().unwrap();
        for scaffold in Scaffold::ALL {
            let name = format!("My {scaffold:?}, 2nd try");
            let folder = scaffold.create(&name, parent.path()).unwrap();
            let keyset = Keyset::load(&folder).unwrap();
            check_keyboards(&keyset).unwrap();
            assert_eq!(
                (keyset.name.clone(), keyset.profile),
                (name.clone(), scaffold.profile())
            );
            assert_eq!(keyset.keys().count(), scaffold.caps());
            let error = scaffold.create(&name, parent.path()).unwrap_err();
            assert!(error.to_string().contains("already"), "{error}");
        }
        assert!(parent.path().join("my-tkl-2nd-try").is_dir());
    }

    #[test]
    fn folders_have_names_that_every_system_takes() {
        assert_eq!(folder_name("First Pour").unwrap(), "first-pour");
        assert_eq!(folder_name(" ../a\\b:c ").unwrap(), "..-a-b-c");
        assert_eq!(folder_name("\u{65e5}\u{672c}").unwrap(), "\u{65e5}\u{672c}");
        for bad in ["", "...", "NUL", "?!"] {
            assert!(folder_name(bad).is_err(), "{bad}");
        }
    }
}
