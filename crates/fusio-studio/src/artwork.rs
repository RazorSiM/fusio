//! A project's SVG files: novelties and icons, whether they are right, and bringing more in.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{fs, io};

use fusio_core::kit::keyset::Keyset;
use fusio_core::schema::{Art, Glyph, LegendContent, NameMap, PaletteColour};
use fusio_core::surface::icons::BuiltinIcon;
use fusio_core::surface::legends::model::IconName;
use fusio_core::surface::legends::svg::Drawing;
use fusio_core::surface::novelties::{BundledNovelty, Ink, Novelty};
use fusio_core::surface::{Edge, InkChannel};
use fusio_core::{Diagnostic, FusioError, files};

use crate::draft::ProjectDraft;
use crate::edit::{KeyRef, free_name};
use crate::typography::items;

/// The folder of a project's novelties.
pub const NOVELTIES: &str = "novelties";

/// The folder of its icons.
pub const ICONS: &str = "icons";

// -------------------------------------------------------------------------------------- what is there

/// A novelty that keys can wear.
#[derive(Debug, Clone, PartialEq)]
pub struct NoveltyCard {
    /// As keys name it: `wave`, or `fusio/pour`.
    pub name: String,
    /// Its page in millimetres, unless it cannot be read.
    pub size: Option<[f64; 2]>,
    pub inks: Vec<InkChannel>,
    /// The keys that wear it, in the keyset's order.
    pub worn: Vec<KeyRef>,
    pub state: State,
}

/// Whether a novelty is right.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Fits,
    /// Some of its ink is off the printed top of a key's cap: the farthest, in millimetres.
    Overflows(f64),
    /// Nothing is drawn in its layers yet.
    Empty,
    Broken(Vec<Diagnostic>),
}

/// An icon of the project's own.
#[derive(Debug, Clone, PartialEq)]
pub struct IconCard {
    pub name: String,
    /// The box round its ink in millimetres, unless it cannot be read.
    pub size: Option<[f64; 2]>,
    /// The keyset's legends that print it.
    pub legends: Vec<String>,
    /// The character or the built-in icon that it is printed for, if it is a glyph and no icon.
    pub glyph: Option<String>,
    pub problem: Option<Diagnostic>,
}

/// The artwork that a project has.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Artwork {
    pub own: Vec<NoveltyCard>,
    pub fusio: Vec<NoveltyCard>,
    pub icons: Vec<IconCard>,
}

impl NoveltyCard {
    /// Its file in the project, if it is not one of Fusio's own and names a safe file.
    #[must_use]
    pub fn file(&self) -> Option<String> {
        if BundledNovelty::named(&self.name).is_some() {
            return None;
        }
        if self.name.is_empty()
            || self.name.contains(['/', '\\'])
            || self.name.contains("..")
            || fusio_core::files::leads_outside(&self.name)
        {
            return None;
        }
        Some(format!("{NOVELTIES}/{}.svg", self.name))
    }
}

impl IconCard {
    #[must_use]
    pub fn file(&self) -> String {
        format!("{ICONS}/{}.svg", self.name)
    }
}

impl Artwork {
    /// Look at all of a project's artwork. This reads its files. `errors` are the project's.
    #[must_use]
    pub fn of(keyset: &Keyset, draft: &ProjectDraft, errors: &[Diagnostic]) -> Self {
        let mut names: BTreeSet<String> = names_in(&keyset.folder.join(NOVELTIES));
        let keys = draft.kits.values().flat_map(|kit| &kit.keys);
        let wanted = keys.filter_map(|key| Some(key.art.as_ref()?.name.clone()));
        // Some that keys name may not be there.
        names.extend(wanted.filter(|name| BundledNovelty::named(name).is_none()));
        let own = names.into_iter().map(|name| card(name, keyset, draft));
        let bundled = BundledNovelty::ALL.iter();
        let bundled = bundled.map(|art| card(art.as_str().to_owned(), keyset, draft));
        Self {
            own: own.collect(),
            fusio: bundled.collect(),
            icons: icons(keyset, draft, errors),
        }
    }

    /// A novelty by the name that keys use.
    #[must_use]
    pub fn novelty(&self, name: &str) -> Option<&NoveltyCard> {
        let mut all = self.own.iter().chain(&self.fusio);
        all.find(|card| card.name == name)
    }

    #[must_use]
    pub fn icon(&self, name: &str) -> Option<&IconCard> {
        self.icons.iter().find(|card| card.name == name)
    }
}

/// The names of the SVG files in a folder.
fn names_in(folder: &Path) -> BTreeSet<String> {
    let files = fs::read_dir(folder).into_iter().flatten();
    let names = files.filter_map(|file| {
        let file = file.ok()?.path();
        let is_svg = file.extension().is_some_and(|extension| extension == "svg");
        is_svg.then(|| file.file_stem()?.to_str().map(str::to_owned))?
    });
    names.collect()
}

/// The keys that wear a novelty, and how.
fn worn<'a>(name: &str, draft: &'a ProjectDraft) -> Vec<(KeyRef, &'a Art)> {
    let kits = draft.keyset.iter().flat_map(|keyset| &keyset.kits);
    let kits = kits.filter_map(|entry| Some((&entry.kit, draft.kits.get(&entry.kit)?)));
    let keys = kits.flat_map(|(kit, file)| {
        let keys = file.keys.iter().enumerate();
        keys.filter_map(|(key, entry)| {
            let art = entry.art.as_ref().filter(|art| art.name == name)?;
            let kit = kit.clone();
            Some((KeyRef { kit, key }, art))
        })
    });
    keys.collect()
}

fn card(name: String, keyset: &Keyset, draft: &ProjectDraft) -> NoveltyCard {
    let worn = worn(&name, draft);
    let read = Novelty::load(&name, &keyset.folder, &keyset.palette);
    let (size, inks, state) = match &read {
        Ok(novelty) => {
            let inks = novelty.inks().iter().map(Ink::channel);
            let past = worn.iter().filter_map(|(at, art)| {
                let kit = keyset.kit(&at.kit)?;
                let key = kit.keys.iter().find(|key| key.index == at.key)?;
                farthest(&novelty.overflow(&key.cap, art))
            });
            let past = past.reduce(f64::max);
            let size = [novelty.size().width, novelty.size().height];
            let state = past.map_or(State::Fits, State::Overflows);
            (Some(size), inks.collect(), state)
        }
        Err(problems) => {
            let problems = &problems.diagnostics;
            let is_empty = problems
                .iter()
                .all(|problem| problem.code == "empty-drawing");
            let state = if is_empty {
                State::Empty
            } else {
                State::Broken(problems.clone())
            };
            (None, Vec::new(), state)
        }
    };
    NoveltyCard {
        size,
        inks,
        state,
        worn: worn.into_iter().map(|(at, _)| at).collect(),
        name,
    }
}

/// How far ink is off a printed top at most.
#[must_use]
pub fn farthest(past: &[(InkChannel, Vec<(Edge, f64)>)]) -> Option<f64> {
    let past = past.iter().flat_map(|(_, edges)| edges);
    past.map(|(_, by)| *by).reduce(f64::max)
}

fn icons(keyset: &Keyset, draft: &ProjectDraft, errors: &[Diagnostic]) -> Vec<IconCard> {
    let file = draft.keyset.as_deref();
    let icons = names_in(&keyset.folder.join(ICONS)).into_iter();
    let icons = icons.map(|name| {
        let path = format!("{ICONS}/{name}.svg");
        let glyphs = file.into_iter().flat_map(|file| file.glyphs.iter());
        let mut glyphs =
            glyphs.filter(|(_, glyph)| matches!(glyph, Glyph::File(own) if *own == path));
        let legends = file.into_iter().flat_map(|file| file.legends.iter());
        let prints =
            |content: &LegendContent| matches!(content, LegendContent::Icon(own) if *own == name);
        let legends =
            legends.filter(|(_, legend)| items(legend).iter().any(|item| prints(&item.content)));
        let icon = keyset.context.icon(&IconName::Custom(name.clone())).ok();
        IconCard {
            size: icon.map(|icon| [icon.size.width, icon.size.height]),
            legends: legends.map(|(id, _)| id.to_owned()).collect(),
            glyph: glyphs.next().map(|(name, _)| name.to_owned()),
            problem: errors.iter().find(|error| error.file == path).cloned(),
            name,
        }
    });
    icons.collect()
}

// ------------------------------------------------------------------------------------- bringing more in

/// Why a file is not taken into a project.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    #[error("{file} cannot be read: {error}")]
    Unreadable { file: String, error: io::Error },
    #[error("{file} cannot be used: {why}")]
    NotUsable { file: String, why: String },
    #[error(transparent)]
    Unwritten(#[from] FusioError),
}

/// Something that was taken into a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added<T> {
    pub what: T,
    /// The file that was made for it. `None` if it was there already. Whoever has no use for it after
    /// all takes it away again.
    pub made: Option<String>,
}

impl<T> Added<T> {
    pub(crate) fn map<U>(self, change: impl FnOnce(T) -> U) -> Added<U> {
        Added {
            what: change(self.what),
            made: self.made,
        }
    }
}

/// What an SVG file is in a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It has layers for the inks.
    Novelty,
    /// It has none, and prints in one ink.
    Icon,
}

/// What an SVG file can be. One that no program can read is nothing.
pub fn kind_of(file: &Path, palette: &NameMap<PaletteColour>) -> Result<Kind, CopyError> {
    let svg = read(file)?;
    let Err(problems) = Novelty::parse("", &String::from_utf8_lossy(&svg), palette) else {
        return Ok(Kind::Novelty);
    };
    let mut problems = problems.diagnostics.into_iter();
    if let Some(bad) = problems.clone().find(|problem| problem.code == "bad-svg") {
        return Err(CopyError::NotUsable {
            file: file_name(file),
            why: bad.message,
        });
    }
    let has_no_layer = problems.any(|problem| problem.code == "missing-ink-group");
    Ok(if has_no_layer {
        Kind::Icon
    } else {
        Kind::Novelty
    })
}

/// Copy an SVG file into a project's folder for its kind, and say what keys or legends name it by.
pub fn add_svg(
    project: &Path,
    file: &Path,
    kind: Kind,
    icons: &[&str],
) -> Result<String, CopyError> {
    let copied = match kind {
        Kind::Novelty => copy_in(project, NOVELTIES, file, &[])?,
        Kind::Icon => {
            let built_in = BuiltinIcon::ALL.iter().map(|icon| icon.as_str());
            let taken: Vec<&str> = icons.iter().copied().chain(built_in).collect();
            copy_in(project, ICONS, file, &taken)?
        }
    };
    let name = Path::new(&copied.what).file_stem().unwrap_or_default();
    Ok(name.to_string_lossy().into_owned())
}

/// Copy an SVG file that is to be a glyph, once it can be one.
pub fn add_glyph(project: &Path, file: &Path) -> Result<Added<Glyph>, CopyError> {
    let svg = read(file)?;
    let drawing = Drawing::from_glyph_file(&String::from_utf8_lossy(&svg));
    if let Err(error) = drawing.and_then(|drawing| drawing.cell()) {
        return Err(CopyError::NotUsable {
            file: file_name(file),
            why: error.to_string(),
        });
    }
    Ok(copy_in(project, ICONS, file, &[])?.map(Glyph::File))
}

/// Copy a file into a folder of a project, and return its path there. It never writes over another
/// one: if the name is taken, it gets a number. A file that is there already is not copied again.
pub fn copy_in(
    project: &Path,
    folder: &str,
    file: &Path,
    taken: &[&str],
) -> Result<Added<String>, CopyError> {
    let there_as = |file: &Path| Added {
        what: format!("{folder}/{}", file_name(file)),
        made: None,
    };
    let into = project.join(folder);
    let is_there = |file: &Path| {
        let parent = file
            .parent()
            .and_then(|parent| fs::canonicalize(parent).ok());
        parent.is_some() && parent == fs::canonicalize(&into).ok()
    };
    let bytes = read(file)?;
    let extension = file.extension().unwrap_or_default().to_string_lossy();
    let extension = extension.to_lowercase();
    let own = file.file_stem().unwrap_or_default().to_string_lossy();
    let stem = tidy(&own, folder == ICONS);
    let own_extension = file.extension().unwrap_or_default();
    // One whose name says something else, or nothing, needs another one as well.
    let is_free = |name: &str| !taken.contains(&name);
    if is_there(file) && *own_extension == *extension && own == stem && is_free(&stem) {
        return Ok(there_as(file));
    }
    let there = fs::read_dir(&into).into_iter().flatten();
    let there = there.filter_map(|file| Some(file.ok()?.path()));
    let there = there.filter(|file| {
        let own = file.extension().unwrap_or_default().to_string_lossy();
        own.eq_ignore_ascii_case(&extension)
    });
    let there: Vec<(PathBuf, String)> = there
        .filter_map(|file| {
            let name = file.file_stem()?.to_str()?.to_owned();
            Some((file, name))
        })
        .collect();
    // The same file twice is one.
    let same = there.iter().find(|(file, name)| {
        let is_alike = name.to_lowercase().starts_with(&stem.to_lowercase());
        let is_fit = is_free(name) && tidy(name, folder == ICONS) == *name;
        is_alike && is_fit && fs::read(file).is_ok_and(|own| own == bytes)
    });
    if let Some((file, _)) = same {
        return Ok(there_as(file));
    }
    let names = there.iter().map(|(_, name)| name.as_str());
    let name = free_name(&stem, "-", names.chain(taken.iter().copied()));
    let path = if extension.is_empty() {
        format!("{folder}/{name}")
    } else {
        format!("{folder}/{name}.{extension}")
    };
    files::create(&project.join(&path), &bytes)?;
    Ok(Added {
        what: path.clone(),
        made: Some(path),
    })
}

/// A name that a file can have on every system, and an icon in a legend.
fn tidy(stem: &str, is_icon: bool) -> String {
    let is_fit = |c: char| {
        if is_icon {
            c.is_ascii_alphanumeric() || c == '-' || c == '_'
        } else {
            files::unfit(&format!("a{c}a")).is_none()
        }
    };
    let name: String = stem
        .chars()
        .map(|c| if is_fit(c) { c } else { '-' })
        .collect();
    let name = name.trim_matches(|c: char| " .-".contains(c) || (is_icon && c == '_'));
    if name.is_empty() || files::unfit(name).is_some() {
        "drawing".to_owned()
    } else {
        name.to_owned()
    }
}

/// Read a file from anywhere.
pub(crate) fn read(file: &Path) -> Result<Vec<u8>, CopyError> {
    fs::read(file).map_err(|error| CopyError::Unreadable {
        file: file_name(file),
        error,
    })
}

fn file_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}
