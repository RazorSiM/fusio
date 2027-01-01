//! A whole keyset project, loaded and checked.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::iso::ResolvedLocale;
use super::kit::{Key, KeyArt, Kit, Style};
use super::load::load;
use super::load::names::unknown;
use super::load::styles::novelty_inks;
use crate::layout::ExampleBoard;
use crate::material::InkProcess;
use crate::profile::bottom_row::Rows;
use crate::profile::spec::CapSpec;
use crate::profile::{ProfileId, SculptRow};
use crate::schema::{Art, KeyboardCameras, LayoutFile, NameMap, PaletteColour, ResolvedColour};
use crate::surface::InkChannel;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::model::Form;
use crate::surface::novelties::Novelty;
use crate::{Diagnostic, ValidationError, files};

/// The name of a project's main file.
pub const KEYSET_FILE: &str = "keyset.json";

/// The name under which a keyset's own `palette`, `styles` and `backdrop` are addressed when
/// choosing or comparing colourways.
pub const DEFAULT_COLOURWAY: &str = "default";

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
    /// Named colourways from `keyset.json`, in the file's order (not including `default`).
    pub colourways: Vec<Colourway>,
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
    /// Explicit ink-process overrides per style (matching `styles`), for re-resolving novelties.
    pub(crate) processes: Vec<BTreeMap<InkChannel, InkProcess>>,
    /// The `default` colourway of a keyset that is in another one.
    pub(crate) own: Option<Arc<Colourway>>,
}

/// A named colourway of the keyset: its merged palette, resolved styles and backdrop.
#[derive(Debug, Clone)]
pub struct Colourway {
    pub name: String,
    pub palette: NameMap<PaletteColour>,
    /// In the keyset's style order (matching [`Keyset::styles`]).
    pub styles: Vec<Arc<Style>>,
    /// Explicit ink-process overrides per style (matching `styles`), for re-resolving novelties.
    pub(crate) processes: Vec<BTreeMap<InkChannel, InkProcess>>,
    /// The colour behind the caps on a kit sheet.
    pub backdrop: ResolvedColour,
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
    /// Optional ISO national layout applied to the board's physical ISO seats.
    pub locale: Option<ResolvedLocale>,
    /// The kits that seats take caps from, by their place in the keyset's `kits`, the first choice
    /// first.
    pub kits: Vec<usize>,
    /// The style of caps made up for the seats that no kit covers. `None`: such a seat is a
    /// problem.
    pub fill: Option<Arc<Style>>,
    /// Legend ids, each with the kit that its seats try before the others.
    pub swap: NameMap<usize>,
    /// Where the cameras stand that take its pictures.
    pub camera: KeyboardCameras,
    /// The keyboard's own case colour, overriding the layout's.
    pub case: Option<ResolvedColour>,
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

/// JSON files of a project that count instead of those in its folder, or that are not there yet:
/// `keyset.json`, kits and layouts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryFiles {
    /// Their text by their paths in the project's folder, such as `kits/base.json`.
    pub files: BTreeMap<String, String>,
}

impl MemoryFiles {
    /// The text of a file, if it is one of these. `./layouts/65.json` is `layouts/65.json`.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&str> {
        let path = files::plain(path);
        let as_it_is = self.files.get(&path);
        let found = as_it_is.or_else(|| {
            let mut files = self.files.iter();
            Some(files.find(|(own, _)| files::plain(own) == path)?.1)
        });
        found.map(String::as_str)
    }
}

/// What [`Keyset::load_draft`] makes of a project.
#[derive(Debug, Clone)]
pub struct DraftLoad {
    /// The keyset without what has problems. `None` if there is nothing to go on with.
    pub keyset: Option<Keyset>,
    /// Every problem, as [`Keyset::load`] orders them.
    pub diagnostics: Vec<Diagnostic>,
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
        let DraftLoad {
            keyset,
            diagnostics,
        } = Self::load_draft(project, &MemoryFiles::default());
        match keyset {
            Some(keyset) if diagnostics.is_empty() => Ok(keyset),
            _ => Err(ValidationError { diagnostics }),
        }
    }

    /// Load a project that is being worked on: with files that are not saved yet, and with whatever
    /// is still wrong with it. It finds the same problems as [`Keyset::load`].
    ///
    /// What has a problem is left out or replaced by something harmless, so that the rest can be
    /// drawn meanwhile. Nothing is written.
    #[must_use]
    pub fn load_draft(project: &Path, memory: &MemoryFiles) -> DraftLoad {
        load(folder_of(project), memory)
    }

    /// A kit by its file's name.
    #[must_use]
    pub fn kit(&self, id: &str) -> Option<&Kit> {
        self.kits.iter().find(|kit| kit.id == id)
    }

    /// A key as it would be with a novelty on it instead of its legend.
    #[must_use]
    pub fn wearing(&self, key: &Key, novelty: Arc<Novelty>, on_key: &Art) -> Key {
        let mut styles = self.styles.iter().zip(&self.processes);
        let processes = styles.find(|(style, _)| style.name == key.style.name);
        let processes = processes.map(|(_, processes)| processes);
        Key {
            form: Arc::new(novelty.form(on_key)),
            art: Some(KeyArt {
                inks: novelty_inks(&novelty, &self.palette, &key.style, processes),
                novelty,
            }),
            ..key.clone()
        }
    }

    /// A named colourway from `keyset.json`.
    #[must_use]
    pub fn colourway(&self, name: &str) -> Option<&Colourway> {
        self.colourways.iter().find(|cw| cw.name == name)
    }

    /// Every colourway name that [`Keyset::with_colourway`] accepts: `default` first, then the
    /// named colourways in the file's order.
    #[must_use]
    pub fn colourway_names(&self) -> Vec<&str> {
        std::iter::once(DEFAULT_COLOURWAY)
            .chain(self.colourways.iter().map(|cw| cw.name.as_str()))
            .collect()
    }

    /// This keyset resolved in one of its colourways, whichever it is in: `default` borrows a
    /// keyset that is in it already; any other replaces its palette, styles, style processes,
    /// backdrop, novelty inks, placement fills, and named placement case colours.
    pub fn with_colourway(&self, name: &str) -> Result<Cow<'_, Self>, Diagnostic> {
        if name == DEFAULT_COLOURWAY {
            return Ok(match &self.own {
                Some(own) => Cow::Owned(self.in_colours_of(own, None)),
                None => Cow::Borrowed(self),
            });
        }
        let cw = self.colourway(name).ok_or_else(|| {
            let known = self.colourway_names();
            Diagnostic::new(
                "",
                "",
                "unknown-colourway",
                unknown("colourway", name, known.into_iter()),
            )
        })?;
        let own = self.own.clone().unwrap_or_else(|| {
            Arc::new(Colourway {
                name: DEFAULT_COLOURWAY.to_owned(),
                palette: self.palette.clone(),
                styles: self.styles.clone(),
                processes: self.processes.clone(),
                backdrop: self.backdrop.clone(),
            })
        });
        Ok(Cow::Owned(self.in_colours_of(cw, Some(own))))
    }

    /// This keyset with the colours of `cw`. `own` is its `default` colourway, if that is another.
    fn in_colours_of(&self, cw: &Colourway, own: Option<Arc<Colourway>>) -> Self {
        let by_name: HashMap<&str, (&Arc<Style>, &BTreeMap<InkChannel, InkProcess>)> = cw
            .styles
            .iter()
            .zip(&cw.processes)
            .map(|(style, processes)| (style.name.as_str(), (style, processes)))
            .collect();
        // A draft has caps of a style that is unknown. They stay as they are.
        let of = |style: &Arc<Style>| by_name.get(style.name.as_str()).copied();
        let kits = self
            .kits
            .iter()
            .map(|kit| {
                let keys = kit
                    .keys
                    .iter()
                    .map(|key| {
                        let (style, processes) = of(&key.style).unzip();
                        let style = style.unwrap_or(&key.style);
                        let art = key.art.as_ref().map(|art| KeyArt {
                            inks: novelty_inks(&art.novelty, &cw.palette, style, processes),
                            novelty: Arc::clone(&art.novelty),
                        });
                        Key {
                            index: key.index,
                            cap: key.cap,
                            rect: key.rect,
                            rotation_deg: key.rotation_deg,
                            legend: key.legend.clone(),
                            style: Arc::clone(style),
                            form: Arc::clone(&key.form),
                            art,
                        }
                    })
                    .collect();
                Kit {
                    id: kit.id.clone(),
                    file: kit.file.clone(),
                    name: kit.name.clone(),
                    at: kit.at,
                    profile: kit.profile,
                    options: kit.options.clone(),
                    legends: Arc::clone(&kit.legends),
                    keys,
                }
            })
            .collect();
        let placements = self
            .placements
            .iter()
            .map(|placement| {
                let case = placement.case.as_ref().map(|case| {
                    case.name
                        .as_deref()
                        .and_then(|name| cw.palette.get(name))
                        .map_or_else(
                            || case.clone(),
                            |colour| {
                                ResolvedColour::new(case.name.clone(), colour.hex, colour.finish)
                            },
                        )
                });
                Placement {
                    name: placement.name.clone(),
                    layout: placement.layout.clone(),
                    locale: placement.locale.clone(),
                    kits: placement.kits.clone(),
                    fill: placement
                        .fill
                        .as_ref()
                        .map(|fill| Arc::clone(of(fill).map_or(fill, |(style, _)| style))),
                    swap: placement.swap.clone(),
                    camera: placement.camera.clone(),
                    case,
                }
            })
            .collect();
        Self {
            folder: self.folder.clone(),
            name: self.name.clone(),
            profile: self.profile,
            bottom_row: self.bottom_row,
            palette: cw.palette.clone(),
            styles: cw.styles.clone(),
            colourways: self.colourways.clone(),
            context: self.context.clone(),
            kits,
            backdrop: cw.backdrop.clone(),
            cameras: self.cameras.clone(),
            size: self.size,
            margin: self.margin,
            placements,
            processes: cw.processes.clone(),
            own,
        }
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
