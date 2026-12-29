//! The render studio: pictures with Blender, and what is made of them.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use fusio_core::blender::{CANCELLED, Cancel, Event, Overview, Pictures, ShotState, Taken};
use fusio_core::preview::kitsheet::Quality;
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
    Looked(Result<Arc<Overview>, String>),
    /// See the pictures of a camera or a placement.
    Choose(Subject),
    See(Pass),
    Quality(Quality),
    Renderer(Renderer),
    Hollow(bool),

    /// Take these pictures, or all that are out of date.
    Take(Option<Subject>),
    Heard(Event),
    /// Another second has gone by.
    Tick,
    /// The run is over. If something went wrong, this is what.
    Ended(Result<(), Trouble>),
    Stop,

    Opened(Asked, Result<Option<Arc<Opened>>, String>),
    /// The viewer is so large.
    Sized(Size),
    Drawn(Asked, Arc<Picture>),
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
    Packed(Result<Vec<WebFile>, String>),

    OpenExport,
    CloseExport,
    Export(Target),
    Exported(Target, Result<Exported, String>),
}

/// Files for other programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Renderer,
    Previews,
    Web,
}

/// The window for that, while it is open.
#[derive(Debug)]
pub struct Export {
    pub counts: Counts,
    pub at_work: Option<Target>,
    /// What came of it.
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

/// Whether somebody looks what there is on disk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Looking {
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
    /// Whether somebody who wanted to leave knows that it goes on.
    is_told: bool,
    cancel: Cancel,
}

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
    looking: Looking,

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

    pub web: Vec<WebFile>,
    pub is_packing: bool,
    pub unpacked: Option<String>,
    pub export: Option<Export>,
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
            looking: Looking::default(),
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
            web: Vec::new(),
            is_packing: false,
            unpacked: None,
            export: None,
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

    /// Where a shot is in the run that goes on.
    pub fn place(&self, shot: &ShotState) -> Option<Place> {
        self.run.as_ref()?.progress.of(shot)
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
            Message::Looked(looked) => self.looked(looked),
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
                self.look_for_pictures();
            }
            Message::Tick if self.render.run.is_some() => self.wait_a_second(),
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
            Message::Drawn(asked, view) if self.render.asked.as_ref() == Some(&asked) => {
                if !self.render.is_near {
                    self.render.view = Some(view);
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
            Message::Pack if !self.render.is_packing => {
                self.render.is_packing = true;
                let project = self.project.folder().to_owned();
                self.later(move |send| {
                    let packed = engine::pack_for_web(&project);
                    send(tell(Message::Packed(packed.map_err(|error| plain(&error)))));
                });
            }
            Message::Packed(packed) => {
                self.render.is_packing = false;
                self.render.unpacked = packed.as_ref().err().cloned();
                // Those that were written before an error are there all the same.
                let project = self.project.folder();
                self.render.web = packed.unwrap_or_else(|_| engine::web_files(project));
            }
            _ => {}
        }
    }

    /// What happens in the window for files.
    fn export(&mut self, message: Message) {
        let Some(open) = &mut self.render.export else {
            if matches!(message, Message::OpenExport) {
                self.render.export = Some(Export {
                    counts: Counts::of(&self.keyset),
                    at_work: None,
                    done: Vec::new(),
                });
            }
            return;
        };
        match message {
            Message::CloseExport => self.render.export = None,
            Message::Exported(target, done) => {
                open.at_work = None;
                open.done.push((target, done));
                self.render.web = engine::web_files(self.project.folder());
            }
            Message::Export(target) if open.at_work.is_none() => {
                open.done.retain(|(done, _)| *done != target);
                open.at_work = Some(target);
                if !self.is_ready() {
                    self.render.export = None;
                    return;
                }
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
        if self.render.looking != Looking::Not {
            self.render.looking = Looking::Again;
            return;
        }
        self.render.looking = Looking::Once;
        let order = self.order();
        self.later(move |send| {
            let looked = order.look().map(Arc::new);
            send(tell(Message::Looked(looked.map_err(|error| plain(&error)))));
        });
    }

    /// Why it is not known what there is, unless that is solved: then Studio looks as soon as it is
    /// saved.
    pub fn blind(&self) -> Option<&str> {
        let looks = self.render.looking != Looking::Not || self.is_changed();
        let is_solved = looks && self.compiled.errors.is_empty();
        self.render.blind.as_deref().filter(|_| !is_solved)
    }

    fn looked(&mut self, looked: Result<Arc<Overview>, String>) {
        if std::mem::take(&mut self.render.looking) == Looking::Again {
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
        self.render.web = engine::web_files(self.project.folder());
        self.open_picture();
    }

    /// Read the picture that is chosen, if it is not the one that is there.
    fn open_picture(&mut self) {
        let Some(shot) = self.render.shot().cloned() else {
            (self.render.opened, self.render.view) = (None, None);
            return;
        };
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

    /// Bring what the viewer shows to its size.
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
        if self.render.is_near {
            let (part, middle) = opened.image.part(frame, self.render.middle);
            self.render.middle = middle;
            self.render.view = Some(Arc::new(Picture::of(&part)));
            return;
        }
        let (opened, asked) = (Arc::clone(opened), asked.clone());
        self.later(move |send| {
            let small = opened.image.smaller(opened.image.fitted(frame));
            send(tell(Message::Drawn(asked, Arc::new(Picture::of(&small)))));
        });
    }

    /// Render, wherever this is asked for: first go where that shows.
    pub fn render_outdated(&mut self) {
        if self.tab == Tab::Render {
            self.take(None);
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
        let cancel = Cancel::new();
        self.render.run = Some(Run {
            progress: Progress::new(&overview, &pictures, again),
            began: Instant::now(),
            is_stopping: false,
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
        self.wait_a_second();
    }

    /// Blender may say nothing for a while, and the clock goes on.
    fn wait_a_second(&mut self) {
        self.later(|send| {
            thread::sleep(Duration::from_secs(1));
            send(tell(Message::Tick));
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
        Some(program) => Command::new(program),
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
            studio.render.view.as_ref().map(|view| view.size_px)
        };
        assert_eq!(near(&mut studio, Message::Near(true)), Some([200, 160]));
        near(&mut studio, Message::Pan(Vec2::new(-9999.0, 9999.0)));
        assert_eq!(studio.render.middle, [1.0 - 100.0 / 640.0, 80.0 / 440.0]);
        near(&mut studio, Message::Pan(Vec2::new(16.0, 0.0)));
        assert_eq!(studio.render.middle[0], 1.0 - 132.0 / 640.0);
        studio.change(tell(Message::Near(false)));
        settle(&mut studio);
        assert!(!studio.render.is_near && studio.render.view.is_some());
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
        let counts = &studio.render.export.as_ref().unwrap().counts;
        assert_eq!((counts.keys, counts.caps.len()), (215, 24));
        for target in [Target::Renderer, Target::Previews, Target::Web] {
            studio.change(tell(Message::Export(target)));
            studio.change(tell(Message::Export(target)));
            settle(&mut studio);
        }
        let done = &studio.render.export.as_ref().unwrap().done;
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
        assert!(studio.render.export.is_none());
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
}
