//! The render studio: pictures with Blender, and what is made of them.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use fusio_core::blender::{CANCELLED, Cancel, Event, Overview, Pictures, ShotState, Taken};
use fusio_core::preview::kitsheet::Quality;
use fusio_core::process::quiet;
use fusio_core::{Diagnostic, FusioError};
use fusio_studio::config::Renderer;
use fusio_studio::edit::{Edit, free_name};
use fusio_studio::export::{self, Counts, Exported};
use fusio_studio::render::{self as engine, Opened, Order, Pass, Place, Progress, WebFile};
use iced::Size;
use kurbo::Vec2;

use crate::app::{Message as AppMessage, Studio, Tab};
use crate::jobs::Picture;
use crate::panel::{Panel, Shelf};

#[derive(Debug, Clone)]
pub enum Message {
    /// Something may have changed on disk.
    Look,
    /// What there is, and the files for the web.
    Looked(Result<Arc<Overview>, String>, Vec<WebFile>),
    /// See the pictures of a camera or a placement.
    Choose(Subject),
    See(Pass),
    Quality(Quality),
    Renderer(Renderer),
    Hollow(bool),

    /// Take these pictures, or all that are out of date.
    Take(Option<Subject>),
    Heard(Event),
    /// Another second of the run that began then has gone by.
    Tick(Instant),
    /// The run is over. If something went wrong, this is what.
    Ended(Result<(), Trouble>),
    Stop,

    Opened(Asked, Result<Option<Arc<Opened>>, String>),
    /// The viewer is so large.
    Sized(Size),
    /// The viewer's picture, and whether it has every pixel.
    Drawn(Asked, bool, Arc<Picture>),
    /// See every pixel, or all of the picture.
    Near(bool),
    /// Move the picture by so many pixels of the window.
    Pan(Vec2),

    AddCamera,
    DeleteCamera(String),
    /// Whether a camera shows a kit.
    Shows(String, bool),

    /// Open a file with the program that is for it.
    Show(PathBuf),
    /// Open the scene in Blender.
    ShowScene,
    /// Edit the labels of the kit sheet that shows.
    EditLabels,
    /// Write the kit sheets for the web.
    Pack,
    /// The files that are there now, and why there are not more.
    Packed(Vec<WebFile>, Option<String>),

    OpenExport,
    CloseExport,
    Export(Target),
    Exported(Target, Result<Exported, String>),
}

impl Message {
    /// Whether it only tells what has come of something, and nobody has done anything.
    pub fn is_passive(&self) -> bool {
        matches!(
            self,
            Self::Look
                | Self::Looked(..)
                | Self::Heard(_)
                | Self::Tick(_)
                | Self::Ended(_)
                | Self::Opened(..)
                | Self::Sized(_)
                | Self::Drawn(..)
                | Self::Packed(..)
                | Self::Exported(..)
        )
    }
}

/// Files for other programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Renderer,
    Previews,
    Web,
}

/// The window for that. What it has begun goes on when it is closed.
#[derive(Debug, Default)]
pub struct Export {
    pub is_open: bool,
    pub counts: Counts,
    pub at_work: Option<Target>,
    /// What came of it, until somebody has seen it.
    pub done: Vec<(Target, Result<Exported, String>)>,
}

/// What pictures are of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    Camera(String),
    Placement(String),
}

impl Subject {
    pub fn of(shot: &ShotState) -> Self {
        if shot.is_placement {
            Self::Placement(shot.name.clone())
        } else {
            Self::Camera(shot.name.clone())
        }
    }
}

/// Why a run ended before it was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Somebody stopped it.
    Stopped,
    /// This is wrong, in a line, and maybe more about it.
    Failed(String, String),
}

/// What somebody who wants to leave is told.
pub const GOES_ON: &str = "a render is going on: leave again to stop it";

impl From<FusioError> for Trouble {
    fn from(error: FusioError) -> Self {
        match error {
            FusioError::External(problem) if problem.code == CANCELLED => Self::Stopped,
            error => {
                let text = plain(&error);
                let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
                Self::Failed(first.to_owned(), rest.trim().to_owned())
            }
        }
    }
}

/// Which picture somebody wants to see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub subject: Subject,
    pub pass: Pass,
    pub quality: Quality,
    /// Counts what was asked for, so that an answer that comes late does not count.
    time: u64,
}

/// Whether somebody is at something beside the window, such as looking what there is on disk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Doing {
    #[default]
    Not,
    Once,
    /// Something has changed since: once more after that.
    Again,
}

/// A run that goes on.
#[derive(Debug)]
pub struct Run {
    pub progress: Progress,
    pub began: Instant,
    pub is_stopping: bool,
    /// What its pictures are taken with.
    with: Options,
    /// Whether somebody who wanted to leave knows that it goes on.
    is_told: bool,
    cancel: Cancel,
}

/// What somebody has asked for before it was known what there is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Wish {
    #[default]
    Nothing,
    /// Render all that is out of date.
    AllOutdated,
}

/// What somebody can choose for pictures. Others are other pictures.
type Options = (Renderer, Quality, bool);

/// What this part knows besides the project.
#[derive(Debug)]
pub struct Render {
    pub renderer: Renderer,
    /// `None`: the one on the `PATH`.
    pub blender: Option<PathBuf>,
    pub quality: Quality,
    pub is_hollow: bool,

    /// What there is on disk.
    pub overview: Option<Arc<Overview>>,
    /// Why that cannot be said.
    blind: Option<String>,
    looking: Doing,
    wish: Wish,

    pub run: Option<Run>,
    pub trouble: Option<Trouble>,
    /// What Blender said that somebody should look into.
    pub warnings: Vec<Diagnostic>,

    pub chosen: Option<Subject>,
    pub pass: Pass,
    pub opened: Option<Arc<Opened>>,
    /// Why the picture cannot be seen.
    pub unseen: Option<String>,
    asked: Option<Asked>,
    time: u64,
    /// What the viewer shows of it.
    pub view: Option<Arc<Picture>>,
    pub is_near: bool,
    /// What of the picture is in the middle, from 0 to 1.
    middle: [f64; 2],
    size: Size,
    drawing: Doing,

    pub web: Vec<WebFile>,
    pub is_packing: bool,
    pub unpacked: Option<String>,
    pub export: Export,
}

impl Default for Render {
    fn default() -> Self {
        Self {
            renderer: Renderer::default(),
            blender: None,
            quality: Quality::Preview,
            is_hollow: false,
            overview: None,
            blind: None,
            looking: Doing::default(),
            wish: Wish::default(),
            run: None,
            trouble: None,
            warnings: Vec::new(),
            chosen: None,
            pass: Pass::Labelled,
            opened: None,
            unseen: None,
            asked: None,
            time: 0,
            view: None,
            is_near: false,
            middle: [0.5; 2],
            size: Size::ZERO,
            drawing: Doing::default(),
            web: Vec::new(),
            is_packing: false,
            unpacked: None,
            export: Export::default(),
        }
    }
}

impl Drop for Render {
    /// Whoever closes the project does not want Blender to go on with it.
    fn drop(&mut self) {
        if let Some(run) = &self.run {
            run.cancel.cancel();
        }
    }
}

impl Render {
    /// The pictures that show.
    pub fn shot(&self) -> Option<&ShotState> {
        let mut shots = self.overview.as_ref()?.shots.iter();
        shots.find(|shot| Some(Subject::of(shot)) == self.chosen)
    }

    /// How many shots are not up to date.
    pub fn outdated(&self) -> usize {
        let shots = self.overview.iter().flat_map(|overview| &overview.shots);
        shots.filter(|shot| shot.is != Taken::Current).count()
    }

    /// Whether somebody who wants to leave has to know first that a run goes on. It says so once.
    pub fn asks_before_it_ends(&mut self) -> bool {
        let run = self.run.as_mut();
        run.is_some_and(|run| !run.is_stopping && !std::mem::replace(&mut run.is_told, true))
    }

    fn options(&self) -> Options {
        (self.renderer, self.quality, self.is_hollow)
    }

    /// The run that goes on, if it takes the pictures that show. Somebody may look at others
    /// meanwhile.
    pub fn run_here(&self) -> Option<&Run> {
        self.run.as_ref().filter(|run| run.with == self.options())
    }

    /// Where a shot is in that run.
    pub fn place(&self, shot: &ShotState) -> Option<Place> {
        self.run_here()?.progress.of(shot)
    }

    /// Whether files for others can be written now: one kind at a time, as some go into the same
    /// folder.
    pub fn can_write(&self) -> bool {
        self.export.at_work.is_none() && !self.is_packing
    }
}

/// What is wrong, without what only a command line needs.
pub fn plain(error: &FusioError) -> String {
    match error {
        FusioError::Validation(problems) => {
            let problems = problems.diagnostics.iter().map(|problem| {
                if problem.file.is_empty() {
                    problem.message.clone()
                } else {
                    format!("{}: {}", problem.file, problem.message)
                }
            });
            problems.collect::<Vec<_>>().join("\n")
        }
        FusioError::External(problem) => problem.message.clone(),
        error => error.to_string(),
    }
}

fn tell(message: Message) -> AppMessage {
    AppMessage::InRender(message)
}

impl Studio {
    fn order(&self) -> Order {
        let render = &self.render;
        Order {
            project: self.project.folder().to_owned(),
            blender: render.blender.clone(),
            renderer: render.renderer,
            quality: render.quality,
            is_hollow: render.is_hollow,
        }
    }

    /// Something happened in this part.
    pub fn in_render(&mut self, message: Message) {
        match message {
            Message::Look => self.look_for_pictures(),
            Message::Looked(looked, web) => self.looked(looked, web),
            Message::Choose(subject) => {
                let is_camera = matches!(subject, Subject::Camera(_));
                let was_camera = matches!(self.render.chosen, Some(Subject::Camera(_)));
                self.render.chosen = Some(subject);
                self.render.trouble = None;
                if is_camera != was_camera || !is_camera {
                    self.render.pass = first_pass(is_camera);
                }
                self.open_picture();
            }
            Message::See(pass) => {
                self.render.pass = pass;
                self.open_picture();
            }
            Message::Quality(quality) => {
                self.render.quality = quality;
                self.look_for_pictures();
                self.open_picture();
            }
            Message::Renderer(renderer) => {
                self.render.renderer = renderer;
                self.look_for_pictures();
            }
            Message::Hollow(is_hollow) => {
                self.render.is_hollow = is_hollow;
                self.look_for_pictures();
            }
            Message::Take(subject) => self.take(subject.as_ref()),
            Message::Heard(event) => {
                let is_new = matches!(event, Event::Rendered { .. });
                if let Event::Warning(warning) = &event {
                    self.render.warnings.push(warning.clone());
                }
                if let Some(run) = &mut self.render.run {
                    run.progress.hear(&event);
                }
                if is_new {
                    self.look_for_pictures();
                }
            }
            Message::Ended(ended) => {
                self.render.run = None;
                self.render.trouble = ended.err();
                self.refused = self.refused.take().filter(|why| why != GOES_ON);
                self.look_for_pictures();
            }
            // One of a run that was stopped ends there.
            Message::Tick(began)
                if self
                    .render
                    .run
                    .as_ref()
                    .is_some_and(|run| run.began == began) =>
            {
                self.wait_a_second(began);
            }
            Message::Stop => {
                if let Some(run) = &mut self.render.run {
                    run.is_stopping = true;
                    run.cancel.cancel();
                }
            }
            Message::OpenExport
            | Message::CloseExport
            | Message::Export(_)
            | Message::Exported(..) => self.export(message),
            message => self.look_at_picture(message),
        }
    }

    /// What is about the picture that shows.
    fn look_at_picture(&mut self, message: Message) {
        match message {
            Message::Opened(asked, opened) if self.render.asked.as_ref() == Some(&asked) => {
                let (opened, unseen) = match opened {
                    Ok(opened) => (opened, None),
                    Err(error) => (None, Some(error)),
                };
                (self.render.opened, self.render.unseen) = (opened, unseen);
                self.render.view = None;
                self.draw_view();
            }
            Message::Sized(size) if size != self.render.size => {
                self.render.size = size;
                self.draw_view();
            }
            Message::Drawn(asked, is_near, view) => {
                let render = &mut self.render;
                let is_old = std::mem::take(&mut render.drawing) == Doing::Again;
                // Until there is a newer one, one from a moment ago is better than none.
                if render.asked.as_ref() == Some(&asked) && render.is_near == is_near {
                    render.view = Some(view);
                }
                if is_old {
                    self.draw_view();
                }
            }
            Message::Near(is_near) => {
                self.render.is_near = is_near;
                self.draw_view();
            }
            Message::Pan(by) => {
                if let Some(opened) = self.render.opened.as_ref().filter(|_| self.render.is_near) {
                    let whole = opened.image.size_px;
                    let by = [by.x, by.y].map(|by| by * f64::from(self.scale));
                    for n in 0..2 {
                        self.render.middle[n] -= by[n] / f64::from(whole[n]);
                    }
                    self.draw_view();
                }
            }
            message => self.change_cameras(message),
        }
    }

    /// What changes the kit sheet's cameras, and what goes to other programs.
    fn change_cameras(&mut self, message: Message) {
        let keyset = self.project.now().keyset.as_deref();
        let cameras = keyset.map(|keyset| keyset.cameras.clone());
        let mut cameras = cameras.unwrap_or_default();
        match message {
            Message::AddCamera => {
                if cameras.is_empty() {
                    // The usual ones are there only as long as the file names none.
                    let kits = &self.keyset.kits;
                    for usual in &self.keyset.cameras {
                        let shown = usual.kits.iter().filter_map(|&kit| kits.get(kit));
                        let shown = shown.map(|kit| kit.id.clone());
                        cameras.insert(usual.name.clone(), shown.collect());
                    }
                }
                let name = free_name("Camera", " ", cameras.names());
                let kits = self.keyset.kits.iter().map(|kit| kit.id.clone());
                cameras.insert(name.clone(), kits.collect());
                self.edit(false, |_| Edit::SetCameras(cameras));
                self.render.chosen = Some(Subject::Camera(name));
            }
            Message::DeleteCamera(name) => {
                cameras.remove(&name);
                self.edit(false, |_| Edit::SetCameras(cameras));
            }
            Message::Shows(kit, shows) => {
                let chosen = match &self.render.chosen {
                    Some(Subject::Camera(name)) => cameras.get_mut(name),
                    _ => None,
                };
                let Some(kits) = chosen else { return };
                kits.retain(|own| *own != kit);
                if shows {
                    kits.push(kit);
                }
                if kits.is_empty() {
                    self.refused = Some("a camera has to show a kit".to_owned());
                } else {
                    self.edit(false, |_| Edit::SetCameras(cameras));
                }
            }
            Message::Show(file) => self.show_file(&file, None),
            Message::ShowScene => {
                let scene = self.render.overview.as_ref();
                if let Some(scene) = scene.and_then(|overview| overview.blend.clone()) {
                    let blender = self.render.blender.clone();
                    let blender = blender.unwrap_or_else(|| "blender".into());
                    self.show_file(&scene, Some(&blender));
                }
            }
            Message::EditLabels => {
                if let Some(Subject::Camera(name)) = &self.render.chosen {
                    let labels = format!("renders/overlay_{name}.svg");
                    self.show_file(&self.project.folder().join(labels), None);
                }
            }
            Message::Pack if self.render.can_write() => {
                self.render.is_packing = true;
                let project = self.project.folder().to_owned();
                self.later(move |send| {
                    send(tell(match engine::pack_for_web(&project) {
                        Ok(files) => Message::Packed(files, None),
                        // Those that were written before an error are there all the same.
                        Err(error) => {
                            Message::Packed(engine::web_files(&project), Some(plain(&error)))
                        }
                    }));
                });
            }
            Message::Packed(files, why) => {
                self.render.is_packing = false;
                (self.render.web, self.render.unpacked) = (files, why);
            }
            _ => {}
        }
    }

    /// What happens in the window for files.
    fn export(&mut self, message: Message) {
        match message {
            Message::OpenExport => {
                self.render.export.is_open = true;
                self.count_caps();
            }
            Message::CloseExport => {
                self.render.export.is_open = false;
                self.render.export.done.clear();
            }
            Message::Exported(target, done) => {
                self.render.export.at_work = None;
                self.render.export.done.push((target, done));
                self.look_for_pictures();
            }
            Message::Export(target) if self.render.can_write() => {
                if !self.is_ready() {
                    self.render.export.is_open = false;
                    return;
                }
                let export = &mut self.render.export;
                export.done.retain(|(done, _)| *done != target);
                export.at_work = Some(target);
                let project = self.project.folder().to_owned();
                let keyset = self.compiled.keyset.clone();
                let is_hollow = self.render.is_hollow;
                self.later(move |send| {
                    let keyset = keyset.ok_or_else(|| FusioError::runtime("there is no keyset"));
                    let done = keyset.and_then(|keyset| match target {
                        Target::Renderer => export::for_renderer(&project, &keyset, is_hollow),
                        Target::Previews => export::previews(&project, &keyset),
                        Target::Web => engine::pack_for_web(&project).map(|files| Exported {
                            folder: project.join("renders").join("web"),
                            files: files.len(),
                            bytes: files.iter().map(|file| file.bytes).sum(),
                        }),
                    });
                    let done = done.map_err(|error| plain(&error));
                    send(tell(Message::Exported(target, done)));
                });
            }
            _ => {}
        }
    }

    /// Count what there is to make, while somebody looks at that. It is what goes to others: the
    /// keyset in its own colours, whichever show.
    pub fn count_caps(&mut self) {
        if self.render.export.is_open {
            let keyset = self.compiled.keyset.as_deref();
            self.render.export.counts = keyset.map(Counts::of).unwrap_or_default();
        }
    }

    /// Save everything, and say whether the project has no mistakes.
    fn is_ready(&mut self) -> bool {
        self.keep_going_on();
        if !self.finish() || self.unsaved.is_some() {
            return false;
        }
        if self.compiled.errors.is_empty() {
            return true;
        }
        self.refused = Some("the mistakes in the project have to be corrected first".to_owned());
        self.panel = Some(Panel::Problems(Shelf::Errors));
        false
    }

    fn show_file(&mut self, file: &Path, with: Option<&Path>) {
        if let Err(why) = show(file, with) {
            self.refused = Some(why);
        }
    }

    /// See what there is on disk. What is not saved yet is looked at when it is.
    pub fn look_for_pictures(&mut self) {
        if self.tab != Tab::Render {
            return;
        }
        if self.render.looking != Doing::Not {
            self.render.looking = Doing::Again;
            return;
        }
        self.render.looking = Doing::Once;
        let order = self.order();
        self.later(move |send| {
            let looked = order.look().map(Arc::new);
            let looked = looked.map_err(|error| plain(&error));
            let web = engine::web_files(&order.project);
            send(tell(Message::Looked(looked, web)));
        });
    }

    /// Why it is not known what there is, unless that is solved: then Studio looks as soon as it is
    /// saved.
    pub fn blind(&self) -> Option<&str> {
        let looks = self.render.looking != Doing::Not || self.is_changed();
        let is_solved = looks && self.compiled.errors.is_empty();
        self.render.blind.as_deref().filter(|_| !is_solved)
    }

    fn looked(&mut self, looked: Result<Arc<Overview>, String>, web: Vec<WebFile>) {
        if std::mem::take(&mut self.render.looking) == Doing::Again {
            self.look_for_pictures();
            return;
        }
        match looked {
            Ok(overview) => {
                self.render.overview = Some(overview);
                self.render.blind = None;
            }
            Err(error) => self.render.blind = Some(error),
        }
        if self.render.shot().is_none() {
            let first = self.render.overview.as_ref();
            let first = first.and_then(|overview| overview.shots.first());
            self.render.chosen = first.map(Subject::of);
            let is_camera = matches!(self.render.chosen, Some(Subject::Camera(_)));
            self.render.pass = first_pass(is_camera);
        }
        self.render.web = web;
        self.open_picture();
        let wish = std::mem::take(&mut self.render.wish);
        if wish == Wish::AllOutdated && self.render.overview.is_some() {
            self.take(None);
        }
    }

    /// Read the picture that is chosen, if it is not the one that is there.
    fn open_picture(&mut self) {
        let Some(shot) = self.render.shot().cloned() else {
            (self.render.opened, self.render.view) = (None, None);
            return;
        };
        // A keyboard may have fewer cameras now.
        if matches!(self.render.pass, Pass::File(n) if n >= shot.files.len()) {
            self.render.pass = first_pass(!shot.is_placement);
        }
        self.render.time += 1;
        let asked = Asked {
            subject: Subject::of(&shot),
            pass: self.render.pass,
            quality: self.render.quality,
            time: self.render.time,
        };
        let is_another =
            self.render.asked.as_ref().is_none_or(|before| {
                (&before.subject, before.pass) != (&asked.subject, asked.pass)
            });
        if is_another {
            self.render.middle = [0.5; 2];
        }
        self.render.asked = Some(asked.clone());
        let project = self.project.folder().to_owned();
        let there = self.render.opened.clone();
        self.later(move |send| {
            let found = engine::find(&project, &shot, asked.pass, asked.quality);
            let is_there = |file: &PathBuf| {
                let there = there.as_ref().filter(|there| there.file == *file);
                there.is_some_and(|there| there.changed == engine::changed(file))
            };
            let opened = match found {
                Ok(Some(file)) if is_there(&file) => Ok(there),
                Ok(_) => engine::open(&project, &shot, asked.pass, asked.quality)
                    .map(|opened| opened.map(Arc::new)),
                Err(error) => Err(error),
            };
            let opened = opened.map_err(|error| plain(&error));
            send(tell(Message::Opened(asked, opened)));
        });
    }

    /// Bring what the viewer shows to its size, beside the window: a large picture has some
    /// megabytes, and a pointer that moves it asks for it hundreds of times in a second.
    fn draw_view(&mut self) {
        let (Some(opened), Some(asked)) = (&self.render.opened, &self.render.asked) else {
            self.render.view = None;
            return;
        };
        let size = [self.render.size.width, self.render.size.height];
        let frame = size.map(|side| (side * self.scale).round() as u32);
        if frame.contains(&0) {
            return;
        }
        let is_near = self.render.is_near;
        if is_near {
            self.render.middle = opened.image.nearest(frame, self.render.middle);
        }
        if self.render.drawing != Doing::Not {
            self.render.drawing = Doing::Again;
            return;
        }
        self.render.drawing = Doing::Once;
        let (opened, asked, middle) = (Arc::clone(opened), asked.clone(), self.render.middle);
        self.later(move |send| {
            let view = if is_near {
                opened.image.part(frame, middle)
            } else {
                opened.image.smaller(opened.image.fitted(frame))
            };
            send(tell(Message::Drawn(
                asked,
                is_near,
                Arc::new(Picture::of(&view)),
            )));
        });
    }

    /// Render, wherever this is asked for: first go where that shows.
    pub fn render_outdated(&mut self) {
        if self.tab == Tab::Render {
            if self.render.overview.is_none() && self.blind().is_none() {
                self.render.wish = Wish::AllOutdated;
            } else {
                self.take(None);
            }
        } else {
            self.go(Tab::Render);
        }
    }

    fn take(&mut self, subject: Option<&Subject>) {
        if self.render.run.is_some() {
            return;
        }
        if !self.is_ready() {
            return;
        }
        // Whoever asks for one that is up to date wants it again.
        let is_current = |subject: &Subject| {
            let shots = self
                .render
                .overview
                .iter()
                .flat_map(|overview| &overview.shots);
            let mut shots = shots.filter(|shot| Subject::of(shot) == *subject);
            shots.any(|shot| shot.is == Taken::Current)
        };
        let again = subject.is_some_and(is_current);
        let mut pictures = Pictures::default();
        match subject {
            Some(Subject::Camera(name)) => pictures.cameras.push(name.clone()),
            Some(Subject::Placement(name)) => pictures.placements.push(name.clone()),
            None => {}
        }
        let overview = self.render.overview.clone().unwrap_or_default();
        let (cancel, began) = (Cancel::new(), Instant::now());
        self.render.run = Some(Run {
            progress: Progress::new(&overview, &pictures, again),
            began,
            is_stopping: false,
            with: self.render.options(),
            is_told: false,
            cancel: cancel.clone(),
        });
        (self.render.trouble, self.render.warnings) = (None, Vec::new());
        let order = self.order();
        self.later(move |send| {
            let done = order.take(&pictures, again, &cancel, &mut |event| {
                send(tell(Message::Heard(event.clone())));
            });
            send(tell(Message::Ended(done.map(drop).map_err(Into::into))));
        });
        self.wait_a_second(began);
    }

    /// Blender may say nothing for a while, and the clock goes on.
    fn wait_a_second(&mut self, began: Instant) {
        self.later(move |send| {
            thread::sleep(Duration::from_secs(1));
            send(tell(Message::Tick(began)));
        });
    }
}

fn first_pass(is_camera: bool) -> Pass {
    if is_camera {
        Pass::Labelled
    } else {
        Pass::File(0)
    }
}

/// Open a file with a program, or with the one that the system has for such files.
fn show(file: &Path, with: Option<&Path>) -> Result<(), String> {
    let mut program = match with {
        Some(program) => quiet(program),
        None if cfg!(windows) => Command::new("explorer"),
        None if cfg!(target_os = "macos") => Command::new("open"),
        None => Command::new("xdg-open"),
    };
    let program = program
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let started = program.spawn().map(drop);
    started.map_err(|error| format!("{} cannot be opened: {error}", file.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use fusio_core::schema::NameMap;
    use tempfile::TempDir;

    use super::*;
    use crate::app::Message as App;
    use crate::testing::{click, copy, opened_in, picture, settle, type_into, window};
    use crate::theme::{DARK, LIGHT};
    use crate::typing::Field;

    const FAKE: &str = include_str!("../../fusio-studio/tests/fake-blender.sh");

    /// A copy of the demo, a folder with something that takes the place of Blender, and the studio.
    fn with_blender(tokens: &'static crate::theme::Tokens) -> (TempDir, TempDir, Studio) {
        let (project, tools) = (copy(), tempfile::tempdir().unwrap());
        let file = std::fs::File::create(tools.path().join("picture.png")).unwrap();
        let mut encoder = png::Encoder::new(file, 640, 440);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        let pixels = (0..640 * 440).flat_map(|n| [(n % 640 / 3) as u8, (n / 640 / 2) as u8, 90]);
        writer
            .write_image_data(&pixels.collect::<Vec<_>>())
            .unwrap();
        writer.finish().unwrap();
        std::fs::write(tools.path().join("copy"), FAKE).unwrap();
        // Another process writes it: a program cannot be run while somebody has it open to write.
        let mut install = Command::new("install");
        install.args(["-m", "755"]).arg(tools.path().join("copy"));
        let blender = tools.path().join("blender");
        assert!(install.arg(&blender).status().unwrap().success());
        let mut studio = opened_in(project.path(), tokens);
        studio.render.blender = Some(blender);
        studio.change(App::Go(Tab::Render));
        settle(&mut studio);
        (project, tools, studio)
    }

    fn states(studio: &Studio) -> Vec<Taken> {
        let shots = studio.render.overview.iter().flat_map(|it| &it.shots);
        shots.map(|shot| shot.is).collect()
    }

    /// Do what is begun beside the window, and what comes of that. How much it was.
    fn go_on(studio: &mut Studio) -> usize {
        let mut done = 0;
        loop {
            let work = studio.take_work();
            if work.is_empty() {
                return done;
            }
            done += work.len();
            for work in work {
                work(&mut |message| studio.change(message));
            }
        }
    }

    fn camera(name: &str) -> Subject {
        Subject::Camera(name.to_owned())
    }

    /// Whoever wants to export at once would start Blender otherwise.
    #[test]
    fn nothing_comes_up_under_the_pointer() {
        let project = copy();
        let mut studio = opened_in(project.path(), &DARK);
        studio.change(App::Go(Tab::Render));
        assert!(studio.render.overview.is_none());
        let export = window(&studio).find("Export").unwrap().bounds();
        settle(&mut studio);
        assert!(studio.render.overview.is_some());
        let render = window(&studio)
            .find("Render Outdated (6)")
            .unwrap()
            .bounds();
        assert!(render.x > export.x + export.width, "{render:?} {export:?}");
    }

    #[test]
    fn what_is_out_of_date_is_rendered_and_seen() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        assert_eq!(states(&studio), [Taken::Missing; 6]);
        assert_eq!(studio.render.chosen, Some(camera("Overview")));
        picture(&studio, "render-none.png");
        click(&mut studio, "Render Outdated (6)");
        assert!(studio.render.run.is_some());
        picture(&studio, "render-begins.png");
        settle(&mut studio);
        assert_eq!(
            (&studio.render.trouble, &studio.render.blind),
            (&None, &None)
        );
        assert_eq!(states(&studio), [Taken::Current; 6]);
        assert!(studio.render.run.is_none() && studio.render.view.is_some());
        let file = |studio: &Studio| {
            let opened = studio.render.opened.as_ref().unwrap();
            opened
                .file
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(file(&studio), "first-pour_Overview_kit_preview.png");
        picture(&studio, "render.png");
        for (words, name) in [
            ("Raw Render", "first-pour_Overview_preview.png"),
            ("Shadow", "first-pour_Overview_shadow_preview.png"),
            ("hhkb", "first-pour_layout_hhkb_preview.png"),
            ("Extras", "first-pour_Extras_kit_preview.png"),
        ] {
            click(&mut studio, words);
            settle(&mut studio);
            assert_eq!(file(&studio), name);
        }

        // Another colour, and nothing is current any more. A name changes no picture.
        let hex = "#123456".parse::<fusio_core::colour::HexColour>().unwrap();
        for (edit, is) in [
            (
                Edit::RenameKit {
                    id: "base".to_owned(),
                    name: "Other".to_owned(),
                },
                Taken::Current,
            ),
            (
                Edit::SetColour {
                    name: "Ember".to_owned(),
                    colour: hex.into(),
                },
                Taken::Outdated,
            ),
        ] {
            studio.change(App::Edit(edit));
            studio.save_now();
            settle(&mut studio);
            assert_eq!(states(&studio), [is; 6]);
        }
        assert!(studio.render.view.is_some(), "the old one still shows");
        studio.change(tell(Message::Quality(Quality::Final)));
        settle(&mut studio);
        assert_eq!(states(&studio), [Taken::Missing; 6]);
        assert!(studio.render.opened.is_none());
    }

    #[test]
    fn a_picture_is_seen_pixel_by_pixel() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(tell(Message::Take(Some(Subject::Placement(
            "hhkb".to_owned(),
        )))));
        settle(&mut studio);
        let current = states(&studio)
            .iter()
            .filter(|is| **is == Taken::Current)
            .count();
        assert_eq!(current, 1, "only that one");
        click(&mut studio, "hhkb");
        settle(&mut studio);
        studio.change(tell(Message::Sized(Size::new(100.0, 80.0))));
        // Not through the window, which would tell its own size again.
        let near = |studio: &mut Studio, message| {
            studio.change(tell(message));
            go_on(studio);
            studio.render.view.as_ref().map(|view| view.size_px)
        };
        assert_eq!(near(&mut studio, Message::Near(true)), Some([200, 160]));
        near(&mut studio, Message::Pan(Vec2::new(-9999.0, 9999.0)));
        assert_eq!(studio.render.middle, [1.0 - 100.0 / 640.0, 80.0 / 440.0]);
        near(&mut studio, Message::Pan(Vec2::new(16.0, 0.0)));
        assert_eq!(studio.render.middle[0], 1.0 - 132.0 / 640.0);
        // However often the pointer moves, there is one picture under way, and then the last one.
        for _ in 0..50 {
            studio.change(tell(Message::Pan(Vec2::new(1.0, 0.0))));
        }
        assert_eq!(go_on(&mut studio), 2);
        studio.change(tell(Message::Near(false)));
        settle(&mut studio);
        assert!(!studio.render.is_near && studio.render.view.is_some());
    }

    /// Previews can be looked at while final pictures are taken.
    #[test]
    fn a_run_is_about_the_pictures_that_it_takes() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(tell(Message::Take(None)));
        let place = |studio: &Studio| {
            let shot = studio.render.overview.as_ref().unwrap().shots[0].clone();
            studio.render.place(&shot)
        };
        assert!(place(&studio).is_some());
        studio.change(tell(Message::Quality(Quality::Final)));
        assert!(place(&studio).is_none() && studio.render.run.is_some());
        assert!(window(&studio).find("Queued").is_err());
        studio.change(tell(Message::Quality(Quality::Preview)));
        assert!(place(&studio).is_some());
    }

    #[test]
    fn a_keyboard_with_fewer_cameras_shows_from_one_that_it_has() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        let set = |studio: &mut Studio, cameras: &str| {
            let keyset = studio.project.now().keyset.as_deref().unwrap();
            let mut placement = keyset.placements.get("hhkb").unwrap().clone();
            placement.camera = serde_json::from_str(cameras).unwrap();
            let name = "hhkb".to_owned();
            studio.change(App::Edit(Edit::SetPlacement { name, placement }));
            studio.save_now();
            settle(studio);
        };
        set(&mut studio, r#"["front", "left"]"#);
        let hhkb = Subject::Placement("hhkb".to_owned());
        studio.change(tell(Message::Take(Some(hhkb.clone()))));
        settle(&mut studio);
        studio.change(tell(Message::Choose(hhkb)));
        studio.change(tell(Message::See(Pass::File(1))));
        settle(&mut studio);
        assert_eq!(studio.render.pass, Pass::File(1));
        set(&mut studio, r#""front""#);
        assert_eq!(studio.render.pass, Pass::File(0));
    }

    #[test]
    fn what_the_last_build_had_to_say_is_still_there() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(tell(Message::Take(None)));
        settle(&mut studio);
        let mut overview = studio.render.overview.as_deref().unwrap().clone();
        let words = "the lights could not be made right";
        overview.warnings = vec![Diagnostic::new("", "", "colour-check", words)];
        overview.colour.as_mut().unwrap().rig_scale = Some(1.04);
        studio.render.overview = Some(Arc::new(overview));
        studio.render.warnings.clear();
        let mut ui = window(&studio);
        assert!(ui.find(words).is_ok());
        assert!(
            ui.find("CIEDE2000 · build/colour-report.txt · Key 1.04×")
                .is_ok()
        );
        drop(ui);
        picture(&studio, "render-warning.png");
    }

    #[test]
    fn the_usual_cameras_stay_when_there_is_one_more() {
        let project = copy();
        let mut studio = opened_in(project.path(), &DARK);
        studio.change(App::Edit(Edit::SetCameras(NameMap::default())));
        studio.change(App::Go(Tab::Render));
        let usual: Vec<_> = studio.keyset.cameras.clone();
        assert_eq!(usual.len(), 7, "each kit, and all of them");
        studio.change(tell(Message::AddCamera));
        assert_eq!(studio.keyset.cameras[..7], usual[..]);
        assert_eq!(studio.keyset.cameras[7].name, "Camera");
        assert_eq!(studio.compiled.errors, []);
    }

    #[test]
    fn a_run_can_be_stopped_and_mistakes_come_first() {
        let (_project, tools, mut studio) = with_blender(&LIGHT);
        studio.change(tell(Message::Take(None)));
        assert!(!studio.finish() && studio.refused.is_some(), "it asks");
        assert!(studio.finish(), "and does not ask again");
        click(&mut studio, "Stop");
        assert!(studio.render.run.as_ref().unwrap().is_stopping);
        settle(&mut studio);
        assert_eq!(studio.render.trouble, Some(Trouble::Stopped));
        picture(&studio, "render-stopped.png");

        // A key on another one.
        studio.change(App::Edit(Edit::MoveKit {
            id: "numpad".to_owned(),
            at: [0.0, 0.0],
        }));
        studio.change(App::Render);
        assert!(studio.render.run.is_none() && studio.refused.is_some());
        assert!(matches!(studio.panel, Some(Panel::Problems(_))));
        studio.change(App::Undo);
        studio.change(App::ClosePanel);

        studio.save_now();
        std::fs::remove_file(tools.path().join("blender")).unwrap();
        studio.change(tell(Message::Look));
        settle(&mut studio);
        let overview = studio.render.overview.as_ref().unwrap();
        assert!(overview.trouble.is_some());
        picture(&studio, "render-no-blender.png");
    }

    /// Blender goes on for minutes, and somebody works on in the other parts meanwhile.
    #[test]
    fn a_run_does_not_get_in_the_way() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(tell(Message::Take(None)));
        let began = studio.render.run.as_ref().unwrap().began;
        studio.change(App::Go(Tab::Kits));
        let news = || {
            [
                Message::Tick(began),
                Message::Heard(Event::Building),
                Message::Looked(Ok(Arc::default()), Vec::new()),
                Message::Look,
            ]
        };
        type_into(&mut studio, Field::KeysetName, &["H", "Ha"]);
        for message in news() {
            studio.change(tell(message));
        }
        assert!(studio.typing.is_some() && studio.project.history().is_live());
        type_into(&mut studio, Field::KeysetName, &["Har"]);
        studio.change(App::Submit);
        assert_eq!(studio.keyset.name, "Har");
        assert!(!studio.finish(), "it asks");
        for message in news() {
            studio.change(tell(message));
        }
        assert_eq!(studio.refused.as_deref(), Some(GOES_ON));
        studio.change(tell(Message::Ended(Ok(()))));
        assert_eq!(studio.refused, None);
    }

    #[test]
    fn each_run_has_one_clock() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        let ticks = |studio: &mut Studio, message| {
            studio.take_work();
            studio.change(tell(message));
            studio.take_work().len()
        };
        studio.change(tell(Message::Take(None)));
        let first = studio.render.run.as_ref().unwrap().began;
        assert_eq!(ticks(&mut studio, Message::Tick(first)), 1);
        // It ends, and another one begins before the second is over.
        studio.change(tell(Message::Ended(Err(Trouble::Stopped))));
        thread::sleep(Duration::from_millis(2));
        studio.change(tell(Message::Take(None)));
        let second = studio.render.run.as_ref().unwrap().began;
        assert_eq!(ticks(&mut studio, Message::Tick(first)), 0);
        assert_eq!(ticks(&mut studio, Message::Tick(second)), 1);
    }

    #[test]
    fn a_keyset_with_a_problem_says_so_and_leads_to_it() {
        let project = copy();
        let mut studio = opened_in(project.path(), &DARK);
        let keyset = studio.project.now().keyset.as_deref().unwrap();
        let mut placement = keyset.placements.get("hhkb").unwrap().clone();
        // It has hardly a cap for a keyboard.
        placement.kits = vec!["numpad".to_owned()];
        studio.change(App::Edit(Edit::SetPlacement {
            name: "bare".to_owned(),
            placement,
        }));
        studio.save_now();
        studio.change(App::Go(Tab::Render));
        settle(&mut studio);
        assert!(studio.render.overview.is_none() && studio.render.blind.is_some());
        picture(&studio, "render-problem.png");
        click(&mut studio, "Show the Problems");
        assert!(matches!(studio.panel, Some(Panel::Problems(_))));
        studio.change(App::ClosePanel);
        assert!(studio.blind().is_some());
        studio.change(App::Undo);
        assert_eq!(studio.blind(), None, "it is solved, and not saved yet");
        studio.save_now();
        assert_eq!(studio.blind(), None, "it is saved, and Studio looks");
        settle(&mut studio);
        assert!(studio.render.overview.is_some() && studio.render.blind.is_none());
    }

    #[test]
    fn cameras_are_added_named_changed_and_taken_away() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        let cameras = |studio: &Studio| {
            let keyset = studio.project.now().keyset.as_deref().unwrap();
            let cameras = keyset.cameras.iter();
            cameras
                .map(|(name, kits)| (name.to_owned(), kits.len()))
                .collect::<Vec<_>>()
        };
        let before = cameras(&studio);
        click(&mut studio, "+ Camera");
        studio.save_now();
        settle(&mut studio);
        assert_eq!(studio.render.chosen, Some(camera("Camera")));
        assert_eq!(cameras(&studio).last(), Some(&("Camera".to_owned(), 6)));
        type_into(&mut studio, Field::CameraName, &["Overview"]);
        studio.change(App::Submit);
        assert_eq!(cameras(&studio).len(), 6, "that one is taken");
        type_into(&mut studio, Field::CameraName, &["Mine"]);
        studio.change(App::Submit);
        for kit in ["base", "numpad", "kana", "hhkb", "forty", "extras"] {
            studio.change(tell(Message::Shows(kit.to_owned(), false)));
        }
        assert!(studio.refused.take().is_some(), "it shows something");
        studio.change(tell(Message::Shows("kana".to_owned(), true)));
        assert_eq!(cameras(&studio).last(), Some(&("Mine".to_owned(), 2)));
        studio.save_now();
        settle(&mut studio);
        assert_eq!(studio.render.chosen, Some(camera("Mine")));
        picture(&studio, "render-camera.png");
        click(&mut studio, "Delete Camera");
        assert_eq!(cameras(&studio), before);
        type_into(&mut studio, Field::SheetWidth, &["2", "2400"]);
        studio.change(App::Submit);
        assert_eq!(
            studio.project.now().keyset.as_ref().unwrap().size,
            [2400, 2200]
        );
        while studio.project.history().undo_label().is_some() {
            studio.change(App::Undo);
        }
        assert_eq!(cameras(&studio), before);
        let keyset = studio.project.now().keyset.as_ref().unwrap();
        assert_eq!(keyset.size, [3200, 2200]);
    }

    #[test]
    fn files_for_the_web_need_a_final_render() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(tell(Message::Pack));
        settle(&mut studio);
        assert!(studio.render.unpacked.is_some() && studio.render.web.is_empty());
        studio.change(tell(Message::Quality(Quality::Final)));
        studio.change(tell(Message::Take(None)));
        settle(&mut studio);
        studio.change(tell(Message::Pack));
        settle(&mut studio);
        // Without avifenc there are the other files, and it says what is missing.
        assert!(studio.render.web.len() >= 5, "{:?}", studio.render.unpacked);
        picture(&studio, "render-web.png");
    }

    #[test]
    fn files_are_exported_and_said_to_be_there() {
        let (project, _tools, mut studio) = with_blender(&DARK);
        click(&mut studio, "Export");
        let counts = &studio.render.export.counts;
        assert_eq!((counts.keys, counts.caps.len()), (215, 24));
        for target in [Target::Renderer, Target::Previews, Target::Web] {
            studio.change(tell(Message::Export(target)));
            studio.change(tell(Message::Export(target)));
            settle(&mut studio);
        }
        let done = &studio.render.export.done;
        let is_done: Vec<_> = done
            .iter()
            .map(|(target, done)| (*target, done.is_ok()))
            .collect();
        assert_eq!(
            is_done,
            [
                (Target::Renderer, true),
                (Target::Previews, true),
                (Target::Web, false)
            ],
            "there is no final render"
        );
        assert!(project.path().join("export/manifest.json").is_file());
        assert!(project.path().join("previews/kits.svg").is_file());
        picture(&studio, "export.png");
        click(&mut studio, "Close");
        assert!(!studio.render.export.is_open);
    }

    #[test]
    fn one_export_at_a_time_also_if_its_window_is_closed() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(tell(Message::OpenExport));
        studio.change(tell(Message::Export(Target::Previews)));
        let going_on = studio.take_work();
        for message in [Message::Export(Target::Renderer), Message::Pack] {
            studio.change(tell(message));
        }
        // Escape closes the window, and what is below it is left alone.
        studio.change(App::Leave);
        assert!(!studio.render.export.is_open);
        studio.change(tell(Message::OpenExport));
        assert!(window(&studio).find("Writing…").is_ok());
        studio.change(tell(Message::Export(Target::Previews)));
        assert!(studio.take_work().is_empty(), "nothing else has begun");
        studio.change(tell(Message::CloseExport));
        for work in going_on {
            work(&mut |message| studio.change(message));
        }
        studio.change(tell(Message::OpenExport));
        assert!(matches!(
            studio.render.export.done[..],
            [(Target::Previews, Ok(_))]
        ));

        // What others change counts at once.
        let before = studio.render.export.counts.keys;
        studio.change(App::Edit(Edit::DeleteKit("kana".to_owned())));
        assert!(studio.render.export.counts.keys < before);
    }

    #[test]
    fn what_others_break_and_repair_is_looked_at_again() {
        let (project, _tools, mut studio) = with_blender(&DARK);
        let file = project.path().join("kits/base.json");
        let text = std::fs::read_to_string(&file).unwrap();
        for (now, is_right) in [("{", false), (&*text, true)] {
            std::fs::write(&file, now).unwrap();
            let change = fusio_studio::watch::Change::Files(vec!["kits/base.json".to_owned()]);
            studio.change(App::Follow(change));
            settle(&mut studio);
            assert_eq!(studio.render.blind.is_none(), is_right);
        }
    }

    #[test]
    fn a_long_name_leaves_the_tabs_in_reach() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(App::Edit(Edit::SetName(
            "A very long name of a keyset ".repeat(9),
        )));
        for tab in Tab::ALL {
            click(&mut studio, tab.name());
            assert_eq!(studio.tab, tab);
        }
    }

    /// The shortcut is there before Studio knows what there is.
    #[test]
    fn a_render_that_is_asked_for_early_begins_when_it_is_known_of_what() {
        let project = copy();
        let mut studio = opened_in(project.path(), &DARK);
        studio.change(App::Go(Tab::Render));
        studio.change(App::Render);
        assert!(studio.render.run.is_none());
        for work in studio.take_work() {
            work(&mut |message| studio.change(message));
        }
        let run = studio.render.run.as_ref().expect("it has begun");
        assert_eq!(run.progress.count(), (0, 11), "a camera has two");
        run.cancel.cancel();
    }

    /// A window of the usual size at 130%, and half of a large screen.
    #[test]
    fn a_narrow_bar_has_all_that_leads_somewhere() {
        let (_project, _tools, mut studio) = with_blender(&DARK);
        studio.change(App::Edit(Edit::SetName(
            "A long name of a keyset".to_owned(),
        )));
        for (tab, last) in [
            (Tab::Kits, "Render"),
            (Tab::Boards, "Render"),
            (Tab::Legends, "Render"),
            (Tab::Render, "Render Outdated (6)"),
        ] {
            studio.change(App::Go(tab));
            studio.legends.screen = crate::legends::Screen::Novelties;
            settle(&mut studio);
            for width in [1107.0, 1280.0, 1440.0] {
                let settings = iced::Settings {
                    fonts: crate::theme::FONTS.map(Into::into).to_vec(),
                    default_font: crate::theme::SANS,
                    ..iced::Settings::default()
                };
                let view = crate::views::project::view(&studio);
                let mut ui: iced_test::Simulator<'_, App> =
                    iced_test::Simulator::with_size(settings, Size::new(width, 692.0), view);
                let mut before = 0.0;
                for words in [
                    "Kits & Colours",
                    "Render Studio",
                    "Settings",
                    "Projects",
                    last,
                ] {
                    let bounds = ui.find(words).unwrap().bounds();
                    assert!(
                        bounds.x >= before,
                        "{words} at {width} in {tab:?}: {bounds:?}"
                    );
                    before = bounds.x + bounds.width;
                }
                assert!(before <= width - 14.0, "{tab:?} at {width}: {before}");
            }
        }
    }
}
