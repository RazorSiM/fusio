//! A whole keyset project, loaded and checked.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::kit::{Key, Kit, Style};
use super::load::load;
use super::load::names::unknown;
use crate::layout::ExampleBoard;
use crate::profile::bottom_row::Rows;
use crate::profile::spec::CapSpec;
use crate::profile::{ProfileId, SculptRow};
use crate::schema::{KeyboardCamera, LayoutFile, NameMap, PaletteColour, ResolvedColour};
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::model::Form;
use crate::{Diagnostic, ValidationError};

/// The name of a project's main file.
pub const KEYSET_FILE: &str = "keyset.json";

/// A keyset with all of its files, everything that they name looked up. There is only one that has
/// no problems.
#[derive(Debug, Clone)]
pub struct Keyset {
    /// The folder of its files.
    pub folder: PathBuf,
    pub name: String,
    /// The profile of all its caps.
    pub profile: ProfileId,
    /// The row of the caps in front of the lower letters.
    pub bottom_row: SculptRow,
    pub palette: NameMap<PaletteColour>,
    /// In the file's order.
    pub styles: Vec<Arc<Style>>,
    /// What the keys' forms are drawn from.
    pub context: LegendContext,
    /// In the file's order.
    pub kits: Vec<Kit>,
    /// The colour behind the caps on a kit sheet.
    pub backdrop: ResolvedColour,
    /// The kit sheet's pictures: the file's, or the usual ones.
    pub cameras: Vec<Camera>,
    /// Width and height of each picture, in pixels.
    pub size: [u32; 2],
    /// The least backdrop round the kits in a picture, in units.
    pub margin: f64,
    pub placements: Vec<Placement>,
}

/// A picture of the kit sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Camera {
    pub name: String,
    /// The kits it shows, by their place in the keyset's `kits`.
    pub kits: Vec<usize>,
}

/// A keyboard wearing the kits' caps.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub name: String,
    pub layout: PlacementLayout,
    /// The kits that seats take caps from, by their place in the keyset's `kits`, the first choice
    /// first.
    pub kits: Vec<usize>,
    /// The style of caps made up for the seats that no kit covers. `None`: such a seat is a
    /// problem.
    pub fill: Option<Arc<Style>>,
    /// Legend ids, each with the kit that its seats try before the others.
    pub swap: NameMap<usize>,
    /// Where the camera stands that takes its picture.
    pub camera: KeyboardCamera,
}

/// A placement's keyboard. Of a file, only what its schema says has been checked: the seats are the
/// layout's own business.
#[derive(Debug, Clone, PartialEq)]
pub enum PlacementLayout {
    Example(ExampleBoard),
    File {
        /// Its path in the keyset's folder: where problems with it are.
        file: String,
        layout: LayoutFile,
    },
}

impl Keyset {
    /// What the rows of its caps are, for the layouts that they go on.
    #[must_use]
    pub fn rows(&self) -> Rows {
        Rows {
            profile: self.profile,
            bottom: self.bottom_row,
        }
    }

    /// Load a project, given its folder or the `keyset.json` in it.
    ///
    /// Everything about all of its files is checked in one go. The problems come file by file,
    /// `keyset.json` first, and the same project always gives the same ones in the same order.
    pub fn load(project: &Path) -> Result<Self, ValidationError> {
        load(folder_of(project))
    }

    /// A kit by its file's name.
    #[must_use]
    pub fn kit(&self, id: &str) -> Option<&Kit> {
        self.kits.iter().find(|kit| kit.id == id)
    }

    /// The kit that a command names. If there is none, the problem says which may be meant.
    pub fn kit_named(&self, id: &str) -> Result<&Kit, Diagnostic> {
        self.kit(id).ok_or_else(|| {
            let known = self.kits.iter().map(|kit| kit.id.as_str());
            Diagnostic::new("", "", "unknown-kit", unknown("kit", id, known))
        })
    }

    /// Every key, with its kit.
    pub fn keys(&self) -> impl Iterator<Item = (&Kit, &Key)> {
        let kits = self.kits.iter();
        kits.flat_map(|kit| kit.keys.iter().map(move |key| (kit, key)))
    }

    /// Every different cap.
    #[must_use]
    pub fn caps(&self) -> BTreeSet<CapSpec> {
        self.keys().map(|(_, key)| key.cap).collect()
    }

    /// Everything that some key prints, once, in the order of the keys. Blank keys print nothing.
    #[must_use]
    pub fn forms(&self) -> Vec<&Arc<Form>> {
        // Equal forms are shared, so where one is tells it from the others.
        let mut seen = HashSet::new();
        let forms = self.keys().map(|(_, key)| &key.form);
        forms
            .filter(|form| !form.items.is_empty() && seen.insert(Arc::as_ptr(form)))
            .collect()
    }
}

/// The project's folder, whether it or its main file is named.
pub(crate) fn folder_of(project: &Path) -> &Path {
    if project.is_dir() || !project.ends_with(KEYSET_FILE) {
        return project;
    }
    match project.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}
