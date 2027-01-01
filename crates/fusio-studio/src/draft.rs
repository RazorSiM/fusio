//! A project's files as they are being worked on.

use std::collections::BTreeMap;
use std::sync::Arc;

use fusio_core::FusioError;
use fusio_core::colour::HexColour;
use fusio_core::kit::keyset::{KEYSET_FILE, MemoryFiles};
use fusio_core::schema::{
    self, KeysetFile, KitFile, LayoutFile, LayoutRef, LocaleFile, LocaleRef, NameMap, PaletteColour,
};

/// The files of a project that Studio can change. A copy shares all that is the same, so keeping
/// one for every step back costs next to nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectDraft {
    /// `None` while there is none that can be read.
    pub keyset: Option<Arc<KeysetFile>>,
    /// The kits that the keyset names, by their ids: `base` is `kits/base.json`.
    pub kits: BTreeMap<String, Arc<KitFile>>,
    /// The layouts that its placements name, by their paths in the project.
    pub layouts: BTreeMap<String, Arc<LayoutFile>>,
    /// Custom ISO locale files (`locales/<name>.json`), by their paths in the project.
    pub locales: BTreeMap<String, Arc<LocaleFile>>,
}

/// One of a draft's files.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FileRef<'a> {
    Keyset(&'a Arc<KeysetFile>),
    Kit(&'a Arc<KitFile>),
    Layout(&'a Arc<LayoutFile>),
    Locale(&'a Arc<LocaleFile>),
}

impl FileRef<'_> {
    /// Whether it says the same. Files that nobody changed are the same one, which is quick to tell.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Keyset(a), Self::Keyset(b)) => Arc::ptr_eq(a, b) || a == b,
            (Self::Kit(a), Self::Kit(b)) => Arc::ptr_eq(a, b) || a == b,
            (Self::Layout(a), Self::Layout(b)) => Arc::ptr_eq(a, b) || a == b,
            (Self::Locale(a), Self::Locale(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }

    /// Its text, as Fusio writes files.
    pub fn text(&self) -> Result<String, FusioError> {
        match self {
            Self::Keyset(file) => schema::write(file.as_ref()),
            Self::Kit(file) => schema::write(file.as_ref()),
            Self::Layout(file) => schema::write(file.as_ref()),
            Self::Locale(file) => schema::write(file.as_ref()),
        }
    }
}

/// The path of a kit's file in its project.
#[must_use]
pub fn kit_path(id: &str) -> String {
    format!("kits/{id}.json")
}

/// The path of a custom ISO locale file in its project.
#[must_use]
pub fn locale_path(id: &str) -> String {
    format!("locales/{id}.json")
}

impl ProjectDraft {
    /// One with nothing in it.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            keyset: None,
            kits: BTreeMap::new(),
            layouts: BTreeMap::new(),
            locales: BTreeMap::new(),
        }
    }

    /// Its files, by their paths in the project.
    #[must_use]
    pub fn files(&self) -> BTreeMap<String, FileRef<'_>> {
        let keyset = self.keyset.iter();
        let keyset = keyset.map(|file| (KEYSET_FILE.to_owned(), FileRef::Keyset(file)));
        let kits = self.kits.iter();
        let kits = kits.map(|(id, file)| (kit_path(id), FileRef::Kit(file)));
        let layouts = self.layouts.iter();
        let layouts = layouts.map(|(path, file)| (path.clone(), FileRef::Layout(file)));
        let locales = self.locales.iter();
        let locales = locales.map(|(path, file)| (path.clone(), FileRef::Locale(file)));
        keyset.chain(kits).chain(layouts).chain(locales).collect()
    }

    /// The paths of the files that say something else than in another draft, or are not in it.
    #[must_use]
    pub fn differs_from(&self, other: &Self) -> Vec<String> {
        let others = other.files();
        let files = self.files().into_iter();
        let changed = files.filter(|(path, file)| {
            let same = others.get(path).is_some_and(|other| file.is_same(other));
            !same
        });
        changed.map(|(path, _)| path).collect()
    }

    /// Whether the keyboards of another draft wear the same caps, because the two differ in nothing
    /// but the palettes' colours and where keys lie on the kit sheet. That is what changes while
    /// something is dragged.
    #[must_use]
    pub fn wears_the_same(&self, other: &Self) -> bool {
        let keyset = |draft: &Self| {
            let mut keyset = KeysetFile::clone(draft.keyset.as_ref()?);
            uncolour(&mut keyset.palette);
            let mut colourways = NameMap::default();
            for (name, colourway) in keyset.colourways.iter() {
                let mut colourway = colourway.clone();
                uncolour(&mut colourway.palette);
                colourways.insert(name, colourway);
            }
            keyset.colourways = colourways;
            Some(keyset)
        };
        let is_moved = |kit: &Arc<KitFile>, other: &Arc<KitFile>| {
            let mut moved = KitFile::clone(kit);
            for (key, other) in moved.keys.iter_mut().zip(&other.keys) {
                (key.x, key.y) = (other.x, other.y);
            }
            moved == **other
        };
        self.kits.len() == other.kits.len()
            && self.layouts.len() == other.layouts.len()
            && self.locales.len() == other.locales.len()
            && self.differs_from(other).iter().all(|path| {
                let kits = self.kits.iter().zip(&other.kits);
                let mut kits = kits.filter(|((id, _), _)| kit_path(id) == *path);
                path == KEYSET_FILE
                    || kits.any(|((id, kit), (other_id, other))| {
                        id == other_id && is_moved(kit, other)
                    })
            })
            && keyset(self) == keyset(other)
    }

    /// The files' texts, for [`Keyset::load_draft`](fusio_core::kit::keyset::Keyset::load_draft).
    pub fn memory(&self) -> Result<MemoryFiles, FusioError> {
        let files = self.files().into_iter();
        let files = files.map(|(path, file)| Ok((path, file.text()?)));
        Ok(MemoryFiles {
            files: files.collect::<Result<_, FusioError>>()?,
        })
    }

    /// The paths of all files that the keyset names, whether they are there or not.
    #[must_use]
    pub fn named(keyset: &KeysetFile) -> Vec<String> {
        let kits = keyset.kits.iter().map(|kit| kit_path(&kit.kit));
        let layouts = keyset.placements.iter();
        let layouts = layouts.filter_map(|(_, placement)| match &placement.layout {
            LayoutRef::File(file) => Some(file.clone()),
            LayoutRef::Example(_) => None,
        });
        let locales = keyset.placements.iter().filter_map(|(_, placement)| {
            match placement.locale.as_ref()? {
                LocaleRef::File(file) => Some(file.clone()),
                LocaleRef::Builtin(_) => None,
            }
        });
        kits.chain(layouts).chain(locales).collect()
    }
}

/// Leave only the names of colours.
fn uncolour(palette: &mut NameMap<PaletteColour>) {
    let black = |name: &str| (name.to_owned(), HexColour::new(0, 0, 0).into());
    *palette = palette.names().map(black).collect();
}
