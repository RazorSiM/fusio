//! The optional Blender backend: a keyset's pictures, rendered by Cycles or by `OctaneRender`.
//!
//! [`Backend::build`] exports a project to its `build/` folder and has Blender make a `.blend` file
//! of it, with the colours calibrated. [`Backend::render`] has Blender take pictures of that, into
//! `renders/`. What runs inside Blender is a Python script for each [`Renderer`] and one that both
//! share, which this library carries.
//!
//! Blender takes seconds to start and minutes to render, so both look first at what is there, and
//! leave alone what would come out the same:
//!
//! | What | Is made again if one of these has changed |
//! | --- | --- |
//! | the `.blend` file | the export, the script, the Blender executable |
//! | a kit sheet's picture | the same, but for the keyboards in the export |
//! | a keyboard's picture | the same, but for the other keyboards |
//!
//! It is the content of the export that counts. While neither a file of the project nor Fusio
//! itself has changed since the last one, the export is known to be the same without making it,
//! which takes milliseconds. What is there also has to be what Blender left: a file that somebody
//! deleted or changed is made again.
//!
//! Pictures from the graphics card and from the processor differ in their noise only, so it does not
//! count which of them made what is there. It does count which renderer did: each has a `.blend` file
//! of its own, but their pictures have the same names, so those of the one replace the other's.
//!
//! One run at a time is at work on a project, and the others wait. So does whoever else writes to its
//! `build/` folder and asks [`keep_out`] first. A `.blend` file whose export was changed while
//! Blender was reading it does not count.
//!
//! A run can be stopped at any time, by [`Cancel`] or with the whole process, and Blender ends with it. The pictures that were done by then
//! count, and the others have never been in `renders/`.

mod program;
mod record;
mod renderer;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::path::{self, Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde::Serialize;

use crate::kit::keyset::{Keyset, folder_of};
use crate::manifest::{self, Export, Target, Underside};
use crate::preview::kitsheet::Quality;
use crate::{Diagnostic, FusioError};

use program::{Line, Program, failure};
use record::{BuildRecord, Built, Contents, Exported, Files, Picture, RenderRecord, Shot};

pub use program::{CANCELLED, Cancel, ColourCheck, ProbeResult};
pub use renderer::Renderer;

/// Where pictures are until they are done, in the folder where they go then.
const UNFINISHED: &str = ".unfinished";
/// Locked by the run that is at work on a project, in its `build/` folder.
const LOCK: &str = ".fusio.lock";

/// Keep runs out of a project's `build/` folder, for as long as the file that this returns is open.
/// One that is at work there ends first, and `waiting` is called before the wait for it.
///
/// That is for writing an [`Export`] to the folder. There is no file if it is not such a folder,
/// or if no run has been there yet.
pub fn keep_out(build: &Path, waiting: impl FnOnce()) -> Result<Option<File>, FusioError> {
    let path = build.join(LOCK);
    // If something else is wrong with the folder, writing to it will say so.
    let Ok(file) = OpenOptions::new().write(true).open(&path) else {
        return Ok(None);
    };
    lock(file, &path, waiting).map(Some)
}

fn lock(file: File, path: &Path, waiting: impl FnOnce()) -> Result<File, FusioError> {
    if file.try_lock().is_err() {
        waiting();
        file.lock().map_err(|error| FusioError::io(path, error))?;
    }
    Ok(file)
}

/// Blender, for a project.
#[derive(Debug, Clone, Copy)]
pub struct Backend<'a> {
    /// The project's folder, or the `keyset.json` in it.
    pub project: &'a Path,
    pub renderer: Renderer,
    /// A script to run instead of the renderer's one in this library.
    pub script: Option<&'a Path>,
    /// Make everything again, also what is up to date.
    pub force: bool,
    /// What the caps are like from below.
    pub underside: Underside,
    /// The Blender to use, instead of the one on the `PATH`.
    pub blender: Option<&'a Path>,
    /// What can stop the run from another thread.
    pub cancel: Option<&'a Cancel>,
}

/// Which pictures to take: those of some cameras of the kit sheet and of some placements, by their
/// names, or all if there are no names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pictures {
    pub cameras: Vec<String>,
    pub placements: Vec<String>,
}

/// What there is of a project's pictures, see [`Backend::look`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overview {
    /// The cameras of the kit sheet, and then the placements.
    pub shots: Vec<ShotState>,
    /// The `.blend` file, if there is one. It may be out of date.
    pub blend: Option<PathBuf>,
    /// How true its colours were, if that was checked.
    pub colour: Option<ColourCheck>,
    /// What its build had to say.
    pub warnings: Vec<Diagnostic>,
    /// Why there is no Blender to render with.
    pub trouble: Option<Diagnostic>,
}

/// The pictures of a camera or a placement, which are taken together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShotState {
    pub name: String,
    /// Whether that is a placement, and not a camera of the kit sheet.
    pub is_placement: bool,
    /// The render and its shadow for a camera, and a picture from each of its cameras for a
    /// placement. They may not be there.
    pub files: Vec<PathBuf>,
    pub is: Taken,
}

/// Whether pictures have to be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// They show what there is now.
    Current,
    /// They are there, but would come out differently now.
    Outdated,
    /// One of them at least is not there.
    Missing,
}

/// What a run did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Done {
    /// The files that Blender made.
    pub written: Vec<PathBuf>,
    /// The files asked for that were up to date.
    pub skipped: Vec<PathBuf>,
    /// How true the colours of the `.blend` file are, if that was checked.
    pub colour: Option<ColourCheck>,
    /// What to look into. That includes what an earlier build had to say.
    pub warnings: Vec<Diagnostic>,
}

/// What goes on in a run.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Another run is at work on the project, and this one waits for it to end.
    Waiting,
    /// Blender starts, to make the `.blend` file.
    Building,
    Colour(ColourCheck),
    Built {
        file: PathBuf,
        seconds: f64,
    },
    /// Blender starts, to take so many pictures.
    Rendering {
        pictures: usize,
    },
    /// Of the samples that a picture takes. The task says which picture it is, for people.
    Progress {
        task: String,
        done: u32,
        of: u32,
    },
    Rendered {
        file: PathBuf,
        seconds: f64,
    },
    /// The run goes on, but somebody should look into it.
    Warning(Diagnostic),
}

impl Backend<'_> {
    /// Export the project and make its `.blend` file. The colour check calibrates the lights:
    /// without it, colours are only about right.
    ///
    /// The listener hears what goes on in the meantime.
    pub fn build(
        &self,
        colour_check: bool,
        listener: &mut dyn FnMut(&Event),
    ) -> Result<Done, FusioError> {
        let mut run = Run::new(self, listener)?;
        // Taken before the project is loaded, but what is wrong with that is for the loader to say.
        let fingerprint = manifest::fingerprint(&run.project, Target::All, self.underside);
        if let Some(contents) = run.unchanged(&fingerprint)
            && run.has_blend(&contents, colour_check)
        {
            run.keep_blend();
            return Ok(run.done);
        }
        let export = run.export(fingerprint)?;
        let contents = Contents::of(&export)?;
        let _lock = run.begin(&export, &contents)?;
        if run.has_blend(&contents, colour_check) {
            run.keep_blend();
        } else {
            run.make_blend(&contents, colour_check)?;
        }
        Ok(run.done)
    }

    /// Look which pictures there are and which would be taken, without Blender and without writing
    /// anything. That takes milliseconds, or as long as an export if the project has changed.
    ///
    /// Without a Blender nothing can be known to be up to date.
    pub fn look(&self, quality: Quality) -> Result<Overview, FusioError> {
        let project = folder_of(self.project);
        let (build, renders) = (project.join("build"), project.join("renders"));
        let last: BuildRecord = record::read(&build);
        let taken: RenderRecord = record::read(&renders);
        let fingerprint = manifest::fingerprint(project, Target::All, self.underside);
        let made;
        let contents = if let Some(known) = known(&last, &build, &fingerprint) {
            known
        } else {
            let keyset = Keyset::load(project)?;
            made = Contents::of(&Export::new(
                &keyset,
                Target::All,
                self.underside,
                fingerprint?,
            )?)?;
            &made
        };
        let (program, trouble) = match Program::find(self.renderer, self.script, self.blender) {
            Ok(program) => (Some(program), None),
            Err(FusioError::External(problem)) => (None, Some(problem)),
            Err(error) => return Err(error),
        };
        let shots = contents.shots(&Pictures::default(), quality)?;
        let shots = shots.into_iter().map(|shot| {
            let key = program.as_ref().map(|program| program.key(&shot.shows));
            let all = |has: &dyn Fn(&String) -> bool| shot.files.iter().all(has);
            let is_current = key.is_some_and(|key| all(&|file| taken.has(file, &key, &renders)));
            let is = if is_current {
                Taken::Current
            } else if all(&|file| renders.join(file).is_file()) {
                Taken::Outdated
            } else {
                Taken::Missing
            };
            let files = shot.files.iter().map(|file| renders.join(file));
            ShotState {
                files: files.collect(),
                name: shot.name,
                is_placement: shot.is_placement,
                is,
            }
        });
        let blend = build.join(self.renderer.blend(&contents.slug));
        let last = last.of(self.renderer);
        Ok(Overview {
            shots: shots.collect(),
            blend: blend.is_file().then_some(blend),
            colour: last.and_then(|last| last.colour.clone()),
            warnings: last.map(|last| last.warnings.clone()).unwrap_or_default(),
            trouble,
        })
    }

    /// Take pictures. The project is exported and built first if that is out of date.
    ///
    /// The listener hears what goes on in the meantime.
    pub fn render(
        &self,
        pictures: &Pictures,
        quality: Quality,
        listener: &mut dyn FnMut(&Event),
    ) -> Result<Done, FusioError> {
        let mut run = Run::new(self, listener)?;
        let fingerprint = manifest::fingerprint(&run.project, Target::All, self.underside);
        if let Some(contents) = run.unchanged(&fingerprint) {
            let shots = contents.shots(pictures, quality)?;
            if run.missing(shots).is_empty() {
                run.recall_blend();
                return Ok(run.done);
            }
        }
        let export = run.export(fingerprint)?;
        let contents = Contents::of(&export)?;
        let shots = contents.shots(pictures, quality)?;
        let _lock = run.begin(&export, &contents)?;
        let missing = run.missing(shots);
        if self.force {
            run.forget(&missing)?;
        }
        if missing.is_empty() || run.has_blend(&contents, true) {
            run.recall_blend();
        } else {
            run.make_blend(&contents, true)?;
        }
        if !missing.is_empty() {
            run.shoot(&contents, &missing, quality)?;
        }
        Ok(run.done)
    }
}

/// What was exported last, if neither the project, nor Fusio, nor a file of it has changed since.
fn known<'a>(
    last: &'a BuildRecord,
    build: &Path,
    fingerprint: &Result<String, FusioError>,
) -> Option<&'a Contents> {
    let export = last.export.as_ref()?;
    let same = export.is_of(fingerprint.as_ref().ok()?) && export.files.are_in(build);
    same.then_some(&export.contents)
}

/// One call, with what is there and what it did.
struct Run<'a> {
    project: PathBuf,
    build: PathBuf,
    renders: PathBuf,
    force: bool,
    renderer: Renderer,
    underside: Underside,
    program: Program,
    cancel: Option<&'a Cancel>,
    built: BuildRecord,
    taken: RenderRecord,
    done: Done,
    listener: &'a mut dyn FnMut(&Event),
}

impl<'a> Run<'a> {
    fn new(backend: &Backend<'a>, listener: &'a mut dyn FnMut(&Event)) -> Result<Self, FusioError> {
        backend.cancel.map_or(Ok(()), Cancel::check)?;
        let project = folder_of(backend.project);
        let (build, renders) = (project.join("build"), project.join("renders"));
        Ok(Self {
            project: project.to_owned(),
            force: backend.force,
            renderer: backend.renderer,
            underside: backend.underside,
            program: Program::find(backend.renderer, backend.script, backend.blender)?,
            cancel: backend.cancel,
            built: record::read(&build),
            taken: record::read(&renders),
            done: Done::default(),
            build,
            renders,
            listener,
        })
    }

    /// What there is to render, if that is known without an export: neither the project, nor
    /// Fusio, nor a file of the last export has changed.
    fn unchanged(&self, fingerprint: &Result<String, FusioError>) -> Option<Contents> {
        let known = known(&self.built, &self.build, fingerprint);
        known.filter(|_| !self.force).cloned()
    }

    fn export(&self, fingerprint: Result<String, FusioError>) -> Result<Export, FusioError> {
        let keyset = Keyset::load(&self.project)?;
        let export = Export::new(&keyset, Target::All, self.underside, fingerprint?)?;
        // That can take seconds.
        self.cancel.map_or(Ok(()), Cancel::check)?;
        Ok(export)
    }

    /// Have the project to itself, as long as the lock is held, and write the export.
    fn begin(&mut self, export: &Export, contents: &Contents) -> Result<File, FusioError> {
        let lock = self.lock()?;
        // Another run may have got something done since.
        self.built = record::read(&self.build);
        self.taken = record::read(&self.renders);
        export.write(&self.build)?;
        let names = export.files.iter().map(|file| file.name.clone());
        self.built.export = Some(Exported {
            fingerprint: export.manifest.fingerprint.clone(),
            fusio: record::this_fusio(),
            files: Files::now(&self.build, names)?,
            contents: contents.clone(),
        });
        record::write(&self.build, &self.built)?;
        Ok(lock)
    }

    fn lock(&mut self) -> Result<File, FusioError> {
        let path = self.build.join(LOCK);
        let open = || {
            fs::create_dir_all(&self.build)?;
            File::create(&path)
        };
        let file = open().map_err(|error| FusioError::io(&path, error))?;
        let Some(cancel) = self.cancel else {
            return lock(file, &path, || (self.listener)(&Event::Waiting));
        };
        // Waiting for a lock cannot be stopped, so look again and again.
        let mut is_told = false;
        while let Err(error) = file.try_lock() {
            if let TryLockError::Error(error) = error {
                return Err(FusioError::io(&path, error));
            }
            if !std::mem::replace(&mut is_told, true) {
                (self.listener)(&Event::Waiting);
            }
            cancel.check()?;
            thread::sleep(Duration::from_millis(50));
        }
        Ok(file)
    }

    /// Whether the `.blend` file is up to date, and as true as it has to be.
    fn has_blend(&self, contents: &Contents, colour_check: bool) -> bool {
        let is_current = |blend: &Built| {
            blend.key == self.program.key(&contents.everything)
                && (blend.colour_check || !colour_check)
                && blend.files.are_in(&self.build)
        };
        !self.force && self.built.of(self.renderer).is_some_and(is_current)
    }

    /// Be done with the `.blend` file that is there.
    fn keep_blend(&mut self) {
        let blend = self.built.of(self.renderer).into_iter();
        let files = blend.flat_map(|blend| blend.files.names());
        self.done.skipped = files.map(|name| self.build.join(name)).collect();
        self.recall_blend();
    }

    /// Say again what the last build had to say.
    fn recall_blend(&mut self) {
        if let Some(blend) = self.built.of(self.renderer) {
            for warning in &blend.warnings {
                (self.listener)(&Event::Warning(warning.clone()));
            }
            self.done.colour.clone_from(&blend.colour);
            self.done.warnings.clone_from(&blend.warnings);
        }
    }

    /// Have Blender make the `.blend` file of the export.
    fn make_blend(&mut self, contents: &Contents, colour_check: bool) -> Result<(), FusioError> {
        // Whatever happens from here on, the last one does not count any more.
        self.built.set(self.renderer, None);
        record::write(&self.build, &self.built)?;

        let mut arguments = vec![OsString::from("build"), absolute(&self.build)?.into()];
        if !colour_check {
            arguments.push("--no-colour-check".into());
        }
        arguments.extend(self.renderer.options().iter().map(OsString::from));
        let file = self.renderer.blend(&contents.slug);
        let path = self.build.join(&file);
        let (done, listener) = (&mut self.done, &mut *self.listener);
        let mut is_built = false;
        listener(&Event::Building);
        let last_lines = self.program.run(&arguments, self.cancel, |line| {
            let event = match line {
                Line::Built { seconds } => {
                    is_built = true;
                    let file = path.clone();
                    Some(Event::Built { file, seconds })
                }
                Line::Colour(colour) => {
                    done.colour = Some(colour.clone());
                    Some(Event::Colour(colour))
                }
                line => other_event(line, done),
            };
            event.iter().for_each(&mut *listener);
            Ok(())
        })?;
        if !is_built {
            let message = format!("Blender ended without making {file}");
            return Err(failure("unfinished", &message, &last_lines));
        }
        let export = self.built.export.as_ref();
        if !export.is_some_and(|export| export.files.are_in(&self.build)) {
            let message = format!(
                "the export in {} was changed while Blender was reading it, so {file} may be \
                 wrong: run this again",
                self.build.display()
            );
            return Err(failure("export-changed", &message, ""));
        }
        let report = done
            .colour
            .is_some()
            .then(|| self.renderer.colour_report().to_owned());
        let beside = self.renderer.beside_blend(&contents.slug);
        let files = [Some(file), beside, report].into_iter().flatten();
        let files = Files::now(&self.build, files)?;
        done.written = files.names().map(|name| self.build.join(name)).collect();
        let built = Built {
            key: self.program.key(&contents.everything),
            colour_check,
            files,
            colour: done.colour.clone(),
            warnings: done.warnings.clone(),
        };
        self.built.set(self.renderer, Some(built));
        record::write(&self.build, &self.built)
    }

    /// The shots that have to be taken. The others are up to date.
    fn missing(&mut self, shots: Vec<Shot>) -> Vec<Shot> {
        let is_there = |shot: &Shot| {
            let key = self.program.key(&shot.shows);
            let has = |file: &String| self.taken.has(file, &key, &self.renders);
            !self.force && shot.files.iter().all(has)
        };
        let (current, missing): (Vec<_>, Vec<_>) = shots.into_iter().partition(is_there);
        let current = current.iter().flat_map(|shot| &shot.files);
        self.done.skipped = current.map(|file| self.renders.join(file)).collect();
        missing
    }

    /// Let pictures that are there not count any more, so that this run can be stopped and the next
    /// one still takes those that are left.
    fn forget(&mut self, shots: &[Shot]) -> Result<(), FusioError> {
        for file in shots.iter().flat_map(|shot| &shot.files) {
            self.taken.forget(file);
        }
        record::write(&self.renders, &self.taken)
    }

    /// Have Blender take pictures of its `.blend` file.
    fn shoot(
        &mut self,
        contents: &Contents,
        shots: &[Shot],
        quality: Quality,
    ) -> Result<(), FusioError> {
        let files = shots.iter().flat_map(|shot| {
            let key = self.program.key(&shot.shows);
            let files = shot.files.iter();
            files.map(move |file| (file.as_str(), key.clone()))
        });
        let mut left: BTreeMap<&str, String> = files.collect();
        let blend = self.build.join(self.renderer.blend(&contents.slug));
        let unfinished = self.renders.join(UNFINISHED);
        remove(&unfinished)?; // of a run that was stopped
        let mut arguments = vec![OsString::from("render"), absolute(&blend)?.into()];
        arguments.extend(["-o".into(), absolute(&unfinished)?.into()]);
        arguments.extend(["--preset".into(), quality.as_str().into()]);
        arguments.extend(self.renderer.options().iter().map(OsString::from));
        arguments.extend(shots.iter().map(|shot| shot.option.clone().into()));

        let (taken, renders) = (&mut self.taken, &self.renders);
        let (done, listener) = (&mut self.done, &mut *self.listener);
        let pictures = left.len();
        listener(&Event::Rendering { pictures });
        let ended = self.program.run(&arguments, self.cancel, |line| {
            let Line::Rendered { file, seconds } = line else {
                other_event(line, done).iter().for_each(&mut *listener);
                return Ok(());
            };
            let name = file.file_name().and_then(|name| name.to_str());
            // One that is not there after all stays among those that are left.
            let name = name.filter(|name| unfinished.join(name).is_file());
            let Some((name, key)) = name.and_then(|name| left.remove_entry(name)) else {
                return Ok(());
            };
            let file = renders.join(name);
            let moved = fs::rename(unfinished.join(name), &file);
            moved.map_err(|error| FusioError::io(&file, error))?;
            taken.add(name, Picture::now(&key, &file)?);
            record::write(renders, taken)?;
            done.written.push(file.clone());
            listener(&Event::Rendered { file, seconds });
            Ok(())
        });
        remove(&unfinished)?;
        let last_lines = ended?;
        if !left.is_empty() {
            let left: Vec<_> = left.into_keys().collect();
            let message = format!("Blender ended without taking {}", left.join(", "));
            return Err(failure("unfinished", &message, &last_lines));
        }
        Ok(())
    }
}

/// What a line says that can come at any time. A warning is noted, too.
fn other_event(line: Line, done: &mut Done) -> Option<Event> {
    match line {
        Line::Progress { task, done, of } => Some(Event::Progress { task, done, of }),
        Line::Warning { code, message } => {
            let warning = Diagnostic::new("", "", code, message);
            done.warnings.push(warning.clone());
            Some(Event::Warning(warning))
        }
        _ => None,
    }
}

/// A path that means the same wherever it is read, and never looks like an option.
fn absolute(path: &Path) -> Result<PathBuf, FusioError> {
    path::absolute(path).map_err(|error| FusioError::io(path, error))
}

/// Remove a folder with all that is in it, if it is there.
fn remove(folder: &Path) -> Result<(), FusioError> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(FusioError::io(folder, error)),
        _ => Ok(()),
    }
}
