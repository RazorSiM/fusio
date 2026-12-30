//! A project's files as they are on disk.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::schema::{self, KeysetFile};
use fusio_core::{Diagnostic, ValidationError, files};
use sha2::{Digest, Sha256};

use crate::draft::ProjectDraft;

/// A folder's path without links on the way, so that each folder has one. If it is not there, as it is.
#[must_use]
pub fn real(folder: &Path) -> PathBuf {
    let real = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned());
    match real.to_str().and_then(plain) {
        Some(plain) => PathBuf::from(plain),
        None => real,
    }
}

/// Windows gives such a path as `\\?\C:\keysets`, a form that no person and few programs know.
/// This is the usual one, if the path can have it.
fn plain(path: &str) -> Option<&str> {
    /// Longer ones need the other form.
    const LONGEST: usize = 259;
    let plain = path.strip_prefix(r"\\?\")?;
    let has_drive = plain.as_bytes().get(1) == Some(&b':');
    (has_drive && plain.len() <= LONGEST).then_some(plain)
}

/// What tells one content of a file from another.
pub type Hash = [u8; 32];

#[must_use]
pub fn hash(bytes: &[u8]) -> Hash {
    Sha256::digest(bytes).into()
}

#[must_use]
pub fn hex(hash: &Hash) -> String {
    hash.iter().fold(String::new(), |mut text, byte| {
        // Writing into a text cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// What a project's files say.
#[derive(Debug, Clone, PartialEq)]
pub struct OnDisk {
    /// Those that can be read in full.
    pub draft: ProjectDraft,
    /// What is wrong with the others, by their paths. Saving one of these would lose the part that
    /// cannot be read, so nothing may write them.
    pub broken: BTreeMap<String, Vec<Diagnostic>>,
    /// Every file that is there, as it was read.
    pub hashes: BTreeMap<String, Hash>,
}

/// A file as it was read.
#[derive(Debug, Clone, PartialEq)]
pub enum Content<T> {
    /// There is none.
    Missing,
    Broken(Vec<Diagnostic>),
    Good(Arc<T>),
}

/// Read a file of a project, with its hash if it is there.
pub fn read_file<T: serde::de::DeserializeOwned>(
    folder: &Path,
    path: &str,
) -> (Content<T>, Option<Hash>) {
    let problem = |code: &'static str, message: String| {
        Content::Broken(vec![Diagnostic::new(path, "", code, message)])
    };
    // Loading the project tells that this is wrong.
    if files::leads_outside(path) {
        return (Content::Missing, None);
    }
    let bytes = match fs::read(folder.join(path)) {
        Ok(bytes) => bytes,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return (Content::Missing, None);
        }
        Err(error) => {
            let message = format!("cannot read '{path}': {error}");
            return (problem("unreadable-file", message), None);
        }
    };
    let hash = Some(hash(&bytes));
    let Ok(text) = String::from_utf8(bytes) else {
        let message = "it is not UTF-8 text".to_owned();
        return (problem("not-json", message), hash);
    };
    let mut problems = ValidationError::new();
    let content = schema::read(&text, path, &mut problems).map(Arc::new);
    let content = content.map_or(Content::Broken(problems.diagnostics), Content::Good);
    (content, hash)
}

/// Read all of a project.
#[must_use]
pub fn read(folder: &Path) -> OnDisk {
    let mut disk = OnDisk {
        draft: ProjectDraft::empty(),
        broken: BTreeMap::new(),
        hashes: BTreeMap::new(),
    };
    let (keyset, hash) = read_file::<KeysetFile>(folder, KEYSET_FILE);
    disk.hashes
        .extend(hash.map(|hash| (KEYSET_FILE.to_owned(), hash)));
    let keyset = match keyset {
        Content::Good(keyset) => keyset,
        Content::Broken(problems) => {
            disk.broken.insert(KEYSET_FILE.to_owned(), problems);
            return disk;
        }
        Content::Missing => return disk,
    };
    for path in ProjectDraft::named(&keyset) {
        disk.take_in(folder, &path);
    }
    disk.draft.keyset = Some(keyset);
    disk
}

impl OnDisk {
    /// Read a kit or a layout again and take it in as it is now.
    pub fn take_in(&mut self, folder: &Path, path: &str) {
        self.broken.remove(path);
        self.hashes.remove(path);
        let hash = if let Some(id) = kit_id(path) {
            let (content, hash) = read_file(folder, path);
            self.draft.kits.remove(id);
            match content {
                Content::Good(kit) => drop(self.draft.kits.insert(id.to_owned(), kit)),
                Content::Broken(problems) => drop(self.broken.insert(path.to_owned(), problems)),
                Content::Missing => {}
            }
            hash
        } else {
            let (content, hash) = read_file(folder, path);
            self.draft.layouts.remove(path);
            match content {
                Content::Good(layout) => {
                    self.draft.layouts.insert(path.to_owned(), layout);
                }
                Content::Broken(problems) => drop(self.broken.insert(path.to_owned(), problems)),
                Content::Missing => {}
            }
            hash
        };
        self.hashes.extend(hash.map(|hash| (path.to_owned(), hash)));
    }
}

/// The id of a kit, by the path of its file.
#[must_use]
pub fn kit_id(path: &str) -> Option<&str> {
    path.strip_prefix("kits/")?.strip_suffix(".json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_of_windows_have_their_usual_names() {
        assert_eq!(plain(r"\\?\C:\keysets\pour"), Some(r"C:\keysets\pour"));
        // A folder of another computer, one that is too deep, and those of other systems.
        assert_eq!(plain(r"\\?\UNC\there\keysets"), None);
        let deep = format!(r"\\?\C:\{}", "deep\\".repeat(60));
        assert_eq!(plain(&deep), None);
        assert_eq!(plain(r"C:\keysets"), None);
        assert_eq!(plain("/home/keysets"), None);
    }
}
