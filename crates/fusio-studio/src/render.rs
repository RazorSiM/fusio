//! Pictures with Blender: what is asked for, how far a run is, and what is made of its pictures.
//!
//! [`fusio_core::blender`] does the work. A run takes minutes, so it belongs on a thread of its own,
//! with a [`Cancel`] in the hands of whoever may stop it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use fusio_core::blender::{Backend, Cancel, Done, Event, Overview, Pictures, ShotState, Taken};
use fusio_core::manifest::Underside;
use fusio_core::preview::kitsheet::{KitSheets, Quality};
use fusio_core::preview::web::WebFormat;
use fusio_core::schema::KitCamera;
use fusio_core::{Diagnostic, FusioError};

use crate::config::Renderer;
use crate::image::Image;

/// How pictures are taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// The project's folder.
    pub project: PathBuf,
    /// `None`: the one on the `PATH`.
    pub blender: Option<PathBuf>,
    pub renderer: Renderer,
    pub quality: Quality,
    /// Hollow caps, to turn them over in Blender.
    pub is_hollow: bool,
}

/// The renderer of the library that somebody has chosen.
fn core(renderer: Renderer) -> fusio_core::blender::Renderer {
    use fusio_core::blender::Renderer as Core;
    match renderer {
        Renderer::Cycles => Core::Cycles { cpu: false },
        Renderer::CyclesCpu => Core::Cycles { cpu: true },
        Renderer::Octane => Core::Octane,
    }
}

/// The report on the colours that a renderer's script writes into `build/`.
#[must_use]
pub fn colour_report(renderer: Renderer) -> &'static str {
    core(renderer).colour_report()
}

impl Order {
    fn backend<'a>(&'a self, force: bool, cancel: Option<&'a Cancel>) -> Backend<'a> {
        Backend {
            project: &self.project,
            renderer: core(self.renderer),
            script: None,
            force,
            underside: if self.is_hollow {
                Underside::Hollow
            } else {
                Underside::Closed
            },
            blender: self.blender.as_deref(),
            cancel,
        }
    }

    /// Which pictures there are, without Blender.
    pub fn look(&self) -> Result<Overview, FusioError> {
        self.backend(false, None).look(self.quality)
    }

    /// Take pictures, and put the labels on those of kit sheets. `again`: also what is up to date.
    pub fn take(
        &self,
        pictures: &Pictures,
        again: bool,
        cancel: &Cancel,
        listener: &mut dyn FnMut(&Event),
    ) -> Result<Done, FusioError> {
        let backend = self.backend(again, Some(cancel));
        let done = backend.render(pictures, self.quality, listener)?;
        let sheets = KitSheets::open(&self.project)?;
        let cameras = sheets.cameras(&[]).unwrap_or_default();
        let asked = |camera: &&&KitCamera| {
            *pictures == Pictures::default() || pictures.cameras.contains(&camera.name)
        };
        for camera in cameras.iter().filter(asked) {
            label(&sheets, camera, self.quality)?;
        }
        Ok(done)
    }
}

/// When somebody wrote to a file last.
#[must_use]
pub fn changed(file: &Path) -> Option<SystemTime> {
    fs::metadata(file).ok()?.modified().ok()
}

/// Put the labels on a camera's render, if that has not been done since it or its labels changed.
/// `None` if there is no render.
fn label(
    sheets: &KitSheets,
    camera: &KitCamera,
    quality: Quality,
) -> Result<Option<PathBuf>, FusioError> {
    let Some(rendered) = changed(&sheets.render(camera, quality)) else {
        return Ok(None);
    };
    let sheet = sheets.sheet(camera, quality);
    let edited = changed(&sheets.overlay(camera));
    let is_current =
        |made: SystemTime| made >= rendered && edited.is_some_and(|edited| made >= edited);
    if !changed(&sheet).is_some_and(is_current) {
        sheets.make(&[camera])?;
    }
    Ok(Some(sheet))
}

// ------------------------------------------------------------------------------- looking at them

/// What of a picture there is to see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// A kit sheet with its rows and sizes.
    Labelled,
    /// A file of the shot, by its place there.
    File(usize),
}

/// A picture that was read, and from where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub file: PathBuf,
    pub changed: Option<SystemTime>,
    pub image: Image,
}

/// Where a pass is. `None` if it was not taken.
pub fn find(
    project: &Path,
    shot: &ShotState,
    pass: Pass,
    quality: Quality,
) -> Result<Option<PathBuf>, FusioError> {
    let file = match pass {
        Pass::File(n) => shot.files.get(n).cloned(),
        // Without a render there is nothing to label, and maybe no build either.
        Pass::Labelled if shot.files.first().is_none_or(|file| !file.is_file()) => None,
        Pass::Labelled => {
            let sheets = KitSheets::open(project)?;
            let cameras = sheets.cameras(std::slice::from_ref(&shot.name))?;
            match cameras.first() {
                Some(camera) => label(&sheets, camera, quality)?,
                None => None,
            }
        }
    };
    Ok(file.filter(|file| file.is_file()))
}

/// Read a pass.
pub fn open(
    project: &Path,
    shot: &ShotState,
    pass: Pass,
    quality: Quality,
) -> Result<Option<Opened>, FusioError> {
    let Some(file) = find(project, shot, pass, quality)? else {
        return Ok(None);
    };
    let changed = changed(&file);
    let image = Image::read(&file)?;
    Ok(Some(Opened {
        file,
        changed,
        image,
    }))
}

// ------------------------------------------------------------------------------------- the web

/// A file for the web, and how many bytes it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebFile {
    pub file: PathBuf,
    pub format: WebFormat,
    pub bytes: u64,
}

/// Whether some pictures of a shot are there, but not all.
#[must_use]
pub fn is_begun(shot: &ShotState) -> bool {
    shot.is == Taken::Missing && shot.files.iter().any(|file| file.is_file())
}

/// The final kit sheets that there are for the web and are not older than what they show.
#[must_use]
pub fn web_files(project: &Path) -> Vec<WebFile> {
    let Ok(sheets) = KitSheets::open(project) else {
        return Vec::new();
    };
    let cameras = sheets.cameras(&[]).unwrap_or_default();
    let files = cameras.iter().flat_map(|camera| {
        let sheet = changed(&sheets.sheet(camera, Quality::Final));
        let sheets = &sheets;
        WebFormat::ALL.iter().filter_map(move |&format| {
            let file = sheets.web(camera, format);
            let is_current = changed(&file)? >= sheet?;
            let bytes = fs::metadata(&file).ok()?.len();
            is_current.then_some(WebFile {
                file,
                format,
                bytes,
            })
        })
    });
    files.collect()
}

/// Whether at least one camera has a final 16-bit render on disk ready for WebP/AVIF packing.
#[must_use]
pub fn has_final_sheets(project: &Path) -> bool {
    let Ok(sheets) = KitSheets::open(project) else {
        return false;
    };
    let Ok(cameras) = sheets.cameras(&[]) else {
        return false;
    };
    cameras
        .iter()
        .any(|camera| sheets.render(camera, Quality::Final).is_file())
}

/// Write the final kit sheets for the web. Those that have no final render are left out, and it is an
/// error if that is all of them.
pub fn pack_for_web(project: &Path) -> Result<Vec<WebFile>, FusioError> {
    let none = || {
        let message =
            "there is no final render of the kit sheet yet: render one with the quality Final";
        FusioError::from(Diagnostic::new("", "", "missing-render", message))
    };
    let sheets = KitSheets::open(project).map_err(|_| none())?;
    let mut ready = Vec::new();
    for camera in sheets.cameras(&[])? {
        if label(&sheets, camera, Quality::Final)?.is_some() {
            ready.push(camera);
        }
    }
    if ready.is_empty() {
        return Err(none());
    }
    sheets.export_for_web(&ready)?;
    Ok(web_files(project))
}

// -------------------------------------------------------------------------------- how far it is

/// What a run is at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Exporting,
    /// Another run is at work on the project.
    Waiting,
    /// Blender makes the scene and measures its colours.
    Building,
    Rendering,
}

/// How far a run is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub stage: Stage,
    /// The pictures that are still to be taken, in their order.
    left: Vec<PathBuf>,
    done: Vec<PathBuf>,
    /// How many Blender says there are. It knows best, as the project may have changed on disk.
    told: usize,
    /// How much of the first of them is done, from 0 to 1.
    part: f32,
}

/// Where the pictures of a camera or a placement are in a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// It is their turn later.
    Queued,
    /// So much of them is done, from 0 to 1.
    Now(f32),
    Done,
}

impl Progress {
    /// A run that takes some pictures of a project.
    #[must_use]
    pub fn new(overview: &Overview, pictures: &Pictures, again: bool) -> Self {
        let all = *pictures == Pictures::default();
        let asked = overview.shots.iter().filter(|shot| {
            let names = if shot.is_placement {
                &pictures.placements
            } else {
                &pictures.cameras
            };
            (all || names.contains(&shot.name)) && (again || shot.is != Taken::Current)
        });
        Self {
            left: asked.flat_map(|shot| shot.files.clone()).collect(),
            ..Self::default()
        }
    }

    /// How many pictures are done, and how many there are.
    #[must_use]
    pub fn count(&self) -> (usize, usize) {
        let known = self.done.len() + self.left.len();
        (self.done.len(), known.max(self.told))
    }

    pub fn hear(&mut self, event: &Event) {
        match event {
            Event::Waiting => self.stage = Stage::Waiting,
            Event::Building => (self.stage, self.part) = (Stage::Building, 0.0),
            Event::Rendering { pictures } => {
                (self.stage, self.part) = (Stage::Rendering, 0.0);
                self.told = self.done.len() + pictures;
            }
            Event::Progress { done, of, .. } if self.stage == Stage::Rendering => {
                self.part = (*done as f32 / (*of).max(1) as f32).clamp(0.0, 1.0);
            }
            Event::Rendered { file, .. } => {
                let name = file.file_name();
                self.left.retain(|left| left.file_name() != name);
                self.done.push(file.clone());
                self.part = 0.0;
            }
            _ => {}
        }
    }

    /// How far the whole run is, from 0 to 1.
    #[must_use]
    pub fn fraction(&self) -> f32 {
        let (done, all) = self.count();
        (done as f32 + self.part) / all.max(1) as f32
    }

    /// Where the pictures of a shot are. `None` if they are not taken in this run.
    #[must_use]
    pub fn of(&self, shot: &ShotState) -> Option<Place> {
        let is_in = |files: &[PathBuf]| {
            let files = files.iter().filter(|file| {
                let mut own = shot.files.iter();
                own.any(|own| own.file_name() == file.file_name())
            });
            files.count()
        };
        let (done, left) = (is_in(&self.done), is_in(&self.left));
        let is_first = self.left.first().is_some_and(|first| {
            let mut own = shot.files.iter();
            own.any(|own| own.file_name() == first.file_name())
        });
        match (done, left) {
            (0, 0) => None,
            // More of them follow, though nobody knew of any before.
            (_, 0) if done < shot.files.len() => {
                Some(Place::Now(done as f32 / shot.files.len() as f32))
            }
            (_, 0) => Some(Place::Done),
            _ if is_first && self.stage == Stage::Rendering => {
                Some(Place::Now((done as f32 + self.part) / (done + left) as f32))
            }
            // Its shadow is taken after the pictures of the others.
            (1.., _) => Some(Place::Now(done as f32 / (done + left) as f32)),
            _ => Some(Place::Queued),
        }
    }
}
