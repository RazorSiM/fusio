//! The window itself: the first screen or a project, and the settings over either.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::process::quiet;
use fusio_studio::config::{Config, Renderer, ThemeMode};
use fusio_studio::disk;
use fusio_studio::scaffold::{Made, Scaffold, full};
use fusio_studio::session::Session;
use iced::keyboard;
use iced::widget::operation;
use iced::{Element, Size, Subscription, Task, window};

use crate::app::{self, Studio, beside};
use crate::hub::{Hub, HubImport, HubImportMsg, ImportDest, Look, Seen, Toolchain};
use crate::import;
use crate::render;
use crate::theme::{DARK, FONTS, LIGHT, SANS, Tokens};
use crate::views;
use crate::wizard::{self, Wizard};

/// How long nobody has to type before what is typed counts.
const REST: Duration = Duration::from_millis(500);

#[derive(Debug, Clone)]
pub enum Message {
    /// Something in the project that is open.
    Studio(app::Message),
    /// News of what the project had begun that was opened as this one by count. It may be closed by
    /// now.
    Came(u64, app::Message),
    /// Back to the first screen.
    Projects,
    Open(PathBuf),
    /// Something was dropped on the window.
    Dropped(PathBuf),
    /// Ask for a folder to open.
    Browse,
    /// The system's window for folders is closed, and this comes of it if one was chosen.
    Asked(Option<Box<Message>>),
    Forget(PathBuf),
    Filter(String),
    Saw(Seen),

    /// Put a new project together, beginning with these choices.
    New(Scaffold),
    /// Put a new project together using the default board-first starter (TKL only).
    NewProject,
    /// The same with the usual ones, from wherever somebody is.
    NewFromAnywhere,
    InNew(wizard::Message),
    CloseNew,

    /// Open a recent project's folder in the OS file manager.
    OpenFolder(PathBuf),
    /// First-screen import target picker actions.
    InHubImport(HubImportMsg),
    /// Open the first-screen import target picker for this source.
    ImportInto,
    Settings(bool),
    /// Close what is open over everything else.
    Leave,
    Theme(ThemeMode),
    UiScale(f32),
    Snap(Option<f64>),
    /// The path of Blender is typed.
    Blender(String),
    /// Open a native file picker to locate the Blender executable.
    BrowseBlender,
    PickedBlender(PathBuf),
    /// Reset Blender path to Auto (PATH).
    ResetBlender,
    /// Nothing was typed there for a while since this was counted.
    Rest(u64),
    Renderer(Renderer),
    /// See a page of the documentation.
    Documentation,

    /// So many pixels of the screen are one of the window at its usual size.
    Scaled(f32),
    /// Somebody comes back to the window.
    Focused,
    /// Somebody goes to another one, and maybe lets go of the pointer's button there.
    Unfocused,
    Close(window::Id),
}

pub struct Shell {
    pub config: Config,
    /// Where that is kept. `None`: nowhere.
    file: Option<PathBuf>,
    /// The folder for how projects were left. `None`: nobody remembers it.
    sessions: Option<PathBuf>,
    pub tokens: &'static Tokens,
    pub hub: Hub,
    pub studio: Option<Box<Studio>>,
    /// Counts the projects that were opened.
    opened: u64,
    pub settings: bool,
    /// Why the settings could not be saved last.
    pub unsaved: Option<String>,
    /// The path of Blender as it is typed.
    pub blender: String,
    /// Counts what is typed there.
    typed: u64,
    /// Whether the system's window for folders or files is open.
    is_asking: Rc<Cell<bool>>,
    screen_scale: f32,
}

/// Open the window, and go on there with what has [`begun`](Shell::begin).
pub fn run(shell: Shell, begun: Task<Message>) -> iced::Result {
    let start = std::cell::Cell::new(Some((shell, begun)));
    let boot = move || {
        let (shell, begun) = start.take().expect("a window opens once");
        let scale = window::latest().and_then(window::scale_factor);
        (shell, Task::batch([scale.map(Message::Scaled), begun]))
    };
    let mut app = iced::application(boot, Shell::update, Shell::view)
        .title(Shell::title)
        .theme(|shell: &Shell| shell.tokens.theme())
        .scale_factor(|shell: &Shell| shell.config.ui_scale)
        .subscription(Shell::subscription)
        .default_font(SANS)
        .antialiasing(true)
        .exit_on_close_request(false)
        .window_size(Size::new(1440.0, 900.0));
    for font in FONTS {
        app = app.font(font);
    }
    app.run()
}

fn tokens(theme: ThemeMode) -> &'static Tokens {
    match theme {
        ThemeMode::Dark => &DARK,
        ThemeMode::Light => &LIGHT,
    }
}

impl Shell {
    pub fn new(config: Config, file: Option<PathBuf>, sessions: Option<PathBuf>) -> Self {
        let blender = config.blender.as_ref();
        Self {
            tokens: tokens(config.theme),
            hub: Hub::default(),
            studio: None,
            opened: 0,
            settings: false,
            unsaved: None,
            blender: blender
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            typed: 0,
            is_asking: Rc::default(),
            screen_scale: 1.0,
            config,
            file,
            sessions,
        }
    }

    /// Begin with a project, or with the first screen. What comes of the task has to come back here, or
    /// everybody waits for it for ever. If the project cannot be opened, why.
    pub fn begin(&mut self, project: Option<&Path>) -> Result<Task<Message>, String> {
        let Some(project) = project else {
            return Ok(self.look());
        };
        let begun = self.open(project);
        match &self.studio {
            Some(_) => Ok(begun),
            None => Err(self.hub.refused.take().unwrap_or_default()),
        }
    }

    /// The theme that is on.
    pub fn theme(&self) -> ThemeMode {
        if self.tokens.is_dark() {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        }
    }

    /// Have another theme, for this time only.
    pub fn wear(&mut self, theme: ThemeMode) {
        self.tokens = tokens(theme);
    }

    fn title(&self) -> String {
        match &self.studio {
            Some(studio) => format!("{} · Fusio Studio", studio.keyset.name),
            None => "Fusio Studio".to_owned(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let page = match &self.studio {
            Some(studio) => views::project::view(studio).map(|message| match message {
                app::Message::Projects => Message::Projects,
                app::Message::Settings => Message::Settings(true),
                app::Message::InRender(render::Message::Renderer(renderer)) => {
                    Message::Renderer(renderer)
                }
                message => Message::Studio(message),
            }),
            None => views::hub::view(self),
        };
        let settings = self.settings.then(|| views::settings::view(self));
        iced::widget::stack![page, settings].into()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let done = self.act(message);
        let jobs = self.jobs().into_iter();
        let jobs = jobs.map(|job| beside(move || Message::InNew(job.run())));
        Task::batch([done].into_iter().chain(jobs))
    }

    /// What a new project needs to be done beside the window.
    fn jobs(&mut self) -> Vec<wizard::Job> {
        let scale = self.scale();
        let new = self.hub.new.as_mut();
        new.map(|new| new.jobs(scale)).unwrap_or_default()
    }

    /// Let the project that is open hear something. What comes of that later is news for this project
    /// alone.
    fn tell(&mut self, message: app::Message) -> Task<Message> {
        let opened = self.opened;
        let studio = self.studio.as_mut();
        studio.map_or_else(Task::none, |studio| {
            let begun = studio.update(message);
            begun.map(move |message| Message::Came(opened, message))
        })
    }

    /// Whether something lies over all of the window that has to be done with first.
    fn is_covered(&self) -> bool {
        let studio = self.studio.as_ref();
        self.settings
            || self.hub.new.is_some()
            || self.hub.import.is_some()
            || studio.is_some_and(|it| it.is_covered())
    }

    fn act(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Studio(app::Message::PaletteRun(idx)) => return self.run_palette(idx),
            Message::Studio(app::Message::PaletteRunCurrent) => return self.run_palette_current(),
            Message::Studio(message) => return self.tell(message),
            Message::Came(opened, message) => {
                if matches!(message, app::Message::Asked(_)) {
                    self.is_asking.set(false);
                }
                if opened == self.opened {
                    return self.tell(message);
                }
            }
            Message::Projects => return self.close_project(),
            Message::Open(folder) => return self.open(&folder),
            Message::Dropped(path) => return self.dropped(path),
            // What is over everything has to be done with first.
            Message::Browse | Message::NewFromAnywhere if self.is_covered() => {}
            Message::Browse => return self.pick("Open a keyset project", None, Message::Open),
            Message::Asked(chosen) => {
                self.is_asking.set(false);
                return chosen.map_or_else(Task::none, |message| self.act(*message));
            }
            // Another Blender was asked for since.
            Message::Saw(Seen::Tools(tools)) if tools.asked != self.config.blender => {}
            Message::Saw(seen) => self.hub.saw(seen),
            Message::InNew(message) => return self.in_new(message),
            Message::InHubImport(message) => return self.in_hub_import(message),
            Message::ImportInto => return self.import_into(),
            Message::OpenFolder(folder) => show(&folder.to_string_lossy()),
            Message::NewFromAnywhere => return self.new_from_anywhere(),
            Message::New(scaffold) => return self.open_wizard(scaffold.board_first()),
            Message::NewProject => {
                return self.open_wizard(fusio_studio::scaffold::Start::board_first());
            }
            Message::Blender(path) => {
                self.blender = path;
                self.typed += 1;
                let typed = self.typed;
                return beside(move || {
                    thread::sleep(REST);
                    Message::Rest(typed)
                });
            }
            Message::BrowseBlender => {
                return self.pick_file("Locate Blender executable", &[], Message::PickedBlender);
            }
            Message::PickedBlender(path) => {
                self.blender = path.display().to_string();
                return self.use_blender();
            }
            Message::ResetBlender => {
                self.blender.clear();
                return self.use_blender();
            }
            Message::Rest(typed) if typed == self.typed => return self.use_blender(),
            Message::Settings(is_open) => return self.toggle_settings(is_open),
            Message::Leave if self.settings => {
                if crate::components::take_escape_closed_list() {
                    return Task::none();
                }
                self.settings = false;
                return self.use_blender();
            }
            Message::Scaled(scale) => {
                self.screen_scale = scale;
                return self.scaled();
            }
            Message::UiScale(scale) => {
                self.config.ui_scale = scale;
                self.remember();
                return self.scaled();
            }
            Message::Close(window) => {
                let looks = self.use_blender();
                return if self.leave() {
                    window::close(window)
                } else {
                    looks
                };
            }
            Message::Renderer(renderer) => {
                self.config.renderer = renderer;
                let told = self.tell_of_renderer();
                self.remember();
                return told;
            }
            Message::Focused => {
                return self.tell(app::Message::InRender(render::Message::Look));
            }
            Message::Unfocused => return self.tell(app::Message::LetGo),
            Message::Documentation => show("https://fusio.raz.wtf"),
            message => self.change(message),
        }
        Task::none()
    }

    fn open_wizard(&mut self, start: fusio_studio::scaffold::Start) -> Task<Message> {
        self.hub.refused = None;
        let parent = self.config.projects_folder();
        self.hub.new = Some(Wizard::new(start, &parent));
        // Whoever makes a keyset names it first.
        operation::focus(views::wizard::NAME).chain(operation::select_all(views::wizard::NAME))
    }

    fn new_from_anywhere(&mut self) -> Task<Message> {
        let closed = self.close_project();
        if self.studio.is_none() {
            return Task::batch([closed, self.act(Message::NewProject)]);
        }
        closed
    }

    fn run_palette_current(&mut self) -> Task<Message> {
        let idx = self.studio.as_ref().map_or(0, |studio| {
            let len = crate::palette::items_for(studio, &studio.palette.query).len();
            studio.palette.cursor.min(len.saturating_sub(1))
        });
        self.run_palette(idx)
    }

    fn run_palette(&mut self, idx: usize) -> Task<Message> {
        let Some(studio) = &mut self.studio else {
            return Task::none();
        };
        let action = crate::palette::items_for(studio, &studio.palette.query)
            .get(idx)
            .map(|item| item.action.clone());
        match action {
            Some(app::Message::Settings) => {
                studio.palette.open = false;
                self.act(Message::Settings(true))
            }
            Some(app::Message::Projects) => {
                studio.palette.open = false;
                self.act(Message::Projects)
            }
            _ => self.tell(app::Message::PaletteRun(idx)),
        }
    }

    fn toggle_settings(&mut self, is_open: bool) -> Task<Message> {
        self.settings = is_open;
        let let_go = self.tell(app::Message::LetGo);
        let looks = if is_open && self.hub.tools.blender.is_none() {
            self.look_for_tools()
        } else {
            self.use_blender()
        };
        Task::batch([let_go, looks])
    }

    /// A folder or its `keyset.json` is a project. Other files are for the one that is open.
    fn dropped(&mut self, path: PathBuf) -> Task<Message> {
        let is_project = path.is_dir() || path.file_name() == Some(KEYSET_FILE.as_ref());
        let is_for_project = self.studio.is_some() && !is_project;
        if is_for_project && !self.settings {
            // It knows what is open there, and for which files that is.
            return self.tell(app::Message::Dropped(path));
        }
        if is_for_project || self.is_covered() {
            return Task::none();
        }
        self.open(&path)
    }

    /// What needs nothing to be done beside it.
    fn change(&mut self, message: Message) {
        match message {
            Message::Forget(folder) => {
                self.config.forget(&folder);
                self.remember();
                self.forget_session(&folder);
            }
            Message::Filter(filter) => self.hub.filter = filter,
            Message::Leave => {
                if self.hub.import.is_some() {
                    if !crate::components::take_escape_closed_list() {
                        self.hub.import = None;
                    }
                } else if self.hub.new.is_some() {
                    if !crate::components::take_escape_closed_list() {
                        self.hub.new = None;
                    }
                } else if self.studio.is_none() {
                    // Clear any flag recorded when a non-modal Hub dropdown closed so it never lingers.
                    let _ = crate::components::take_escape_closed_list();
                }
            }
            Message::CloseNew => self.hub.new = None,
            Message::Theme(theme) => {
                self.config.theme = theme;
                self.tokens = tokens(theme);
                if let Some(studio) = &mut self.studio {
                    studio.wear(self.tokens);
                }
                self.remember();
            }
            Message::Snap(snap) => {
                self.config.snap = snap;
                if let Some(studio) = &mut self.studio {
                    studio.snap = snap;
                }
                self.remember();
            }
            _ => {}
        }
    }

    fn forget_session(&self, project: &Path) {
        if let Some(sessions) = &self.sessions {
            Session::forget(sessions, &disk::real(project));
        }
    }

    fn remember(&mut self) {
        let saved = self.file.as_ref().map(|file| self.config.save(file));
        let failed = saved.and_then(Result::err);
        self.unsaved = failed.map(|error| format!("the settings cannot be saved: {error}"));
        // The settings and the first screen say so themselves.
        if let (Some(why), Some(studio), false) = (&self.unsaved, &mut self.studio, self.settings) {
            studio.refused.get_or_insert_with(|| why.clone());
        }
    }

    fn look(&mut self) -> Task<Message> {
        let looks = self.hub.looks(&self.config).into_iter();
        Task::batch(looks.map(|look| beside(move || Message::Saw(look.run()))))
    }

    /// Find out what there is of the programs that Studio works with.
    fn look_for_tools(&mut self) -> Task<Message> {
        self.hub.tools = Toolchain {
            blender: None,
            ..std::mem::take(&mut self.hub.tools)
        };
        let look = Look::ForTools(self.config.blender.clone());
        beside(move || Message::Saw(look.run()))
    }

    /// Go on with the Blender whose path was typed, if it is another one.
    fn use_blender(&mut self) -> Task<Message> {
        let path = self.blender.trim();
        let path: Option<PathBuf> = (!path.is_empty()).then(|| path.into());
        if path == self.config.blender {
            return Task::none();
        }
        self.config.blender = path;
        let told = [self.look_for_tools(), self.tell_of_renderer()];
        self.remember();
        Task::batch(told)
    }

    /// Let the project know what renders its pictures.
    fn tell_of_renderer(&mut self) -> Task<Message> {
        let Some(studio) = &mut self.studio else {
            return Task::none();
        };
        studio.render.blender.clone_from(&self.config.blender);
        let renderer = render::Message::Renderer(self.config.renderer);
        self.tell(app::Message::InRender(renderer))
    }

    /// So many pixels of the screen are one of the window.
    pub fn scale(&self) -> f32 {
        self.screen_scale * self.config.ui_scale
    }

    fn scaled(&mut self) -> Task<Message> {
        self.tell(app::Message::Scaled(self.scale()))
    }

    /// Open a project. One that is open already is left first, with everything saved.
    pub fn open(&mut self, project: &Path) -> Task<Message> {
        if !self.leave() {
            return Task::none();
        }
        match Studio::open(project, self.tokens) {
            Ok(mut studio) => {
                studio.snap = self.config.snap;
                studio.is_asking = Rc::clone(&self.is_asking);
                if let Some(sessions) = &self.sessions {
                    let session = Session::load(sessions, studio.project.folder());
                    studio.resume(session);
                }
                self.config.opened(studio.project.folder());
                // Nobody sees any more what was put together meanwhile.
                self.hub.new = None;
                self.opened += 1;
                self.studio = Some(Box::new(studio));
                let told = [self.scaled(), self.tell_of_renderer()];
                // Last, or what cannot be saved is forgotten with the next thing that happens.
                self.remember();
                Task::batch(told)
            }
            Err(problems) => {
                let why = problems
                    .first()
                    .map(ToString::to_string)
                    .unwrap_or_default();
                match &mut self.studio {
                    Some(studio) => studio.refused = Some(why),
                    None => self.hub.refused = Some(why),
                }
                Task::none()
            }
        }
    }

    /// Be done with the project that is open, if one is: save everything, and remember how it is left.
    /// Whether that is possible, see [`Studio::finish`].
    fn leave(&mut self) -> bool {
        let Some(studio) = &mut self.studio else {
            return true;
        };
        if !studio.finish() {
            return false;
        }
        if let Some(sessions) = &self.sessions {
            // If it cannot be remembered, nothing is lost but the way back to it.
            let _ = studio.session().save(sessions, studio.project.folder());
        }
        true
    }

    fn close_project(&mut self) -> Task<Message> {
        if !self.leave() {
            return Task::none();
        }
        if self.studio.take().is_none() {
            return Task::none();
        }
        self.look()
    }

    fn import_into(&mut self) -> Task<Message> {
        self.hub.import = Some(HubImport::new());
        Task::none()
    }

    fn in_hub_import(&mut self, message: HubImportMsg) -> Task<Message> {
        match message {
            HubImportMsg::Cancel => {
                self.hub.import = None;
                Task::none()
            }
            HubImportMsg::SetDest(dest) => {
                if let Some(imp) = &mut self.hub.import {
                    imp.dest = dest;
                    imp.refused = None;
                }
                Task::none()
            }
            HubImportMsg::NewName(name) => {
                if let Some(imp) = &mut self.hub.import {
                    imp.new_name = name;
                    imp.refused = None;
                }
                Task::none()
            }
            HubImportMsg::ToggleKit => {
                if let Some(imp) = &mut self.hub.import {
                    imp.take_kit = !imp.take_kit;
                }
                Task::none()
            }
            HubImportMsg::ToggleLayout => {
                if let Some(imp) = &mut self.hub.import {
                    imp.take_layout = !imp.take_layout;
                }
                Task::none()
            }
            HubImportMsg::BrowseFolder => {
                self.pick("Choose an existing keyset project", None, |p| {
                    Message::InHubImport(HubImportMsg::SetDest(ImportDest::Existing(p)))
                })
            }
            HubImportMsg::BrowseKleFile => self.pick_file(
                "Choose a Keyboard Layout Editor file",
                &import::KLE_FILES,
                |p| Message::InHubImport(HubImportMsg::PickedKleFile(p)),
            ),
            HubImportMsg::PickedKleFile(path) => {
                if let Some(imp) = &mut self.hub.import {
                    if imp.new_name == "Imported Keyset"
                        && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                        && !stem.trim().is_empty()
                    {
                        imp.new_name = stem.replace(['_', '-'], " ");
                    }
                    imp.kle_file = Some(path);
                    imp.refused = None;
                }
                Task::none()
            }
            HubImportMsg::Confirm => self.confirm_hub_import(),
        }
    }

    fn confirm_hub_import(&mut self) -> Task<Message> {
        let Some(imp) = self.hub.import.clone() else {
            return Task::none();
        };
        let Some(target) = imp.kle_target() else {
            return Task::none();
        };
        let folder = match imp.dest {
            ImportDest::Existing(folder) => folder,
            ImportDest::NewKeyset => {
                let name = imp.new_name.trim();
                if name.is_empty() {
                    if let Some(cur) = &mut self.hub.import {
                        cur.refused = Some("Name the new keyset first.".to_owned());
                    }
                    return Task::none();
                }
                let parent = self.config.projects_folder();
                let order = fusio_studio::scaffold::Order {
                    name: name.to_owned(),
                    parent,
                    start: Scaffold::Tkl.start(),
                    has_git: false,
                    has_schemas: false,
                };
                match order.make() {
                    Ok(made) => made.folder,
                    Err(why) => {
                        if let Some(cur) = &mut self.hub.import {
                            cur.refused = Some(why.to_string());
                        }
                        return Task::none();
                    }
                }
            }
        };
        self.hub.import = None;
        let opened = self.open(&folder);
        if self.studio.is_none() {
            return opened;
        }
        let open_import = app::Message::InImport(import::Message::OpenWith {
            target,
            file: imp.kle_file,
        });
        Task::batch([opened, self.tell(open_import)])
    }

    /// Something happened to the new project that is put together.
    fn in_new(&mut self, message: wizard::Message) -> Task<Message> {
        let Some(new) = &mut self.hub.new else {
            return Task::none();
        };
        if matches!(message, wizard::Message::Browse) {
            let from = full(&new.parent);
            let chosen = |folder| Message::InNew(wizard::Message::Chosen(folder));
            return self.pick("Where the new project goes", Some(&from), chosen);
        }
        if let wizard::Message::Made(order, Ok(made)) = &message
            && new.awaits(order)
        {
            return self.made(made);
        }
        new.change(message);
        Task::none()
    }

    /// Open the project that was made.
    fn made(&mut self, made: &Made) -> Task<Message> {
        self.config.projects = made.folder.parent().map(Path::to_owned);
        self.hub.new = None;
        // There may have been another project in a folder of this name.
        self.forget_session(&made.folder);
        let task = self.open(&made.folder);
        if let (Some(why), Some(studio)) = (&made.without_git, &mut self.studio) {
            studio.refused = Some(format!(
                "Everything is there but a Git repository, which could not be made: {why}"
            ));
        }
        task
    }

    /// Let somebody choose a file, with the system's own dialog. There is one at a time.
    fn pick_file(
        &mut self,
        title: &str,
        extensions: &[&str],
        chosen: impl Fn(PathBuf) -> Message + Send + 'static,
    ) -> Task<Message> {
        if self.is_asking.replace(true) {
            return Task::none();
        }
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
        if !extensions.is_empty() {
            dialog = dialog.add_filter("Files", extensions);
        }
        Task::perform(app::shown(move || dialog.pick_file()), move |file| {
            Message::Asked(file.map(|file| Box::new(chosen(file.path().to_owned()))))
        })
    }

    /// Let somebody choose a folder, with the system's own dialog. There is one at a time.
    fn pick(
        &mut self,
        title: &str,
        from: Option<&Path>,
        chosen: impl Fn(PathBuf) -> Message + Send + 'static,
    ) -> Task<Message> {
        if self.is_asking.replace(true) {
            return Task::none();
        }
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
        // It may still have to be made.
        let there = from.iter().flat_map(|folder| folder.ancestors());
        if let Some(from) = there.into_iter().find(|folder| folder.is_dir()) {
            dialog = dialog.set_directory(from);
        }
        Task::perform(app::shown(move || dialog.pick_folder()), move |folder| {
            Message::Asked(folder.map(|folder| Box::new(chosen(folder.path().to_owned()))))
        })
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen_with(shell_events);
        let shortcuts = keyboard::listen().filter_map(shortcut);
        let studio = self.studio.as_ref();
        let studio = studio.map_or_else(Subscription::none, |studio| {
            app::subscription(studio, self.settings).map(Message::Studio)
        });
        let close = window::close_requests().map(Message::Close);
        Subscription::batch([events, shortcuts, studio, close])
    }
}

fn shell_events(event: iced::Event, _: iced::event::Status, _: window::Id) -> Option<Message> {
    if app::is_escape(&event) {
        return Some(Message::Leave);
    }
    match event {
        iced::Event::Window(window::Event::Rescaled(scale)) => Some(Message::Scaled(scale)),
        // Somebody may have edited a file elsewhere.
        iced::Event::Window(window::Event::Focused) => Some(Message::Focused),
        iced::Event::Window(window::Event::Unfocused) => Some(Message::Unfocused),
        iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
        _ => None,
    }
}

fn shortcut(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let keyboard::Key::Character(letter) = key else {
        return None;
    };
    // With Caps Lock, some systems tell of a capital.
    match &*letter.to_lowercase() {
        _ if !modifiers.command() => None,
        "," => Some(Message::Settings(true)),
        "o" => Some(Message::Browse),
        "n" => Some(Message::NewFromAnywhere),
        _ => None,
    }
}

/// Open a page with whatever the system opens pages with.
fn show(page: &str) {
    let mut program = if cfg!(windows) {
        let mut program = quiet("cmd");
        program.args(["/c", "start", ""]);
        program
    } else {
        Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        })
    };
    // If it does not work, nothing is lost: the address is beside it.
    let _ = program
        .arg(page)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use crate::import::Target as ImportTarget;
    use fusio_core::kit::templates::KitPreset;
    use fusio_core::layout::ExampleBoard;
    use fusio_core::profile::ProfileId;
    use fusio_core::surface::legends::{ModifierForm, Script};
    use fusio_studio::scaffold::Order;
    use std::sync::Arc;

    use std::hash::Hasher as _;

    use iced::Settings;
    use iced::advanced::subscription::{Hasher, into_recipes};
    use iced::futures::StreamExt as _;
    use iced::futures::executor::block_on;
    use iced_test::Simulator;
    use tempfile::TempDir;

    use super::*;
    use crate::panel::{Panel, Shelf};
    use crate::typing::Field;

    const WINDOW: Size = Size::new(1440.0, 900.0);

    fn window(shell: &Shell) -> Simulator<'_, Message> {
        let settings = Settings {
            fonts: FONTS.map(Into::into).to_vec(),
            default_font: SANS,
            ..Settings::default()
        };
        Simulator::with_size(settings, WINDOW, shell.view())
    }

    /// See all projects that were open.
    fn look(shell: &mut Shell) {
        for look in shell.hub.looks(&shell.config) {
            if matches!(look, Look::At(_)) {
                shell.hub.saw(look.run());
            }
        }
    }

    /// Go on until there is nothing left to do beside the window.
    fn settle(shell: &mut Shell) {
        loop {
            let mut ui = window(shell);
            // Every event tells the canvases how large they are.
            ui.simulate([iced::Event::Window(window::Event::Focused)]);
            for message in ui.into_messages().collect::<Vec<_>>() {
                drop(shell.act(message));
            }
            let jobs = shell.jobs();
            if jobs.is_empty() {
                return;
            }
            for job in jobs {
                drop(shell.act(Message::InNew(job.run())));
            }
        }
    }

    fn send(shell: &mut Shell, message: Message) {
        drop(shell.act(message));
        settle(shell);
    }

    /// Something in the new project.
    fn put(shell: &mut Shell, message: wizard::Message) {
        send(shell, Message::InNew(message));
    }

    fn new(shell: &Shell) -> &Wizard {
        shell
            .hub
            .new
            .as_ref()
            .expect("a new project is put together")
    }

    /// Click something by its words.
    fn click(shell: &mut Shell, words: &str) {
        let mut ui = window(shell);
        ui.click(words).unwrap();
        for message in ui.into_messages().collect::<Vec<_>>() {
            send(shell, message);
        }
    }

    fn picture(shell: &Shell, name: &str) {
        let Some(folder) = std::env::var_os("FUSIO_STUDIO_PICTURES") else {
            return;
        };
        let snapshot = window(shell).snapshot(&shell.tokens.theme()).unwrap();
        assert!(
            snapshot
                .matches_image(PathBuf::from(folder).join(name))
                .unwrap()
        );
    }

    fn started(folder: &TempDir) -> Shell {
        let file = folder.path().join("config/studio.json");
        let mut config = Config::load(&file);
        config.projects.get_or_insert(folder.path().join("keysets"));
        Shell::new(config, Some(file), Some(folder.path().join("sessions")))
    }

    #[test]
    fn a_new_project_opens_and_is_there_next_time() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        picture(&shell, "hub-empty.png");
        click(&mut shell, "New Keyset Project");
        put(&mut shell, wizard::Message::Name("Harbour".to_owned()));
        assert!(new(&shell).site().unwrap().folder.is_ok());
        click(&mut shell, "Create & Open Studio");
        let studio = shell.studio.as_ref().expect("it is open");
        assert_eq!(studio.keyset.name, "Harbour");
        assert_eq!(
            (&studio.compiled.errors[..], &studio.refused),
            (&[][..], &None)
        );
        assert!(folder.path().join("keysets/harbour/keyset.json").is_file());
        send(&mut shell, Message::Projects);
        assert!(shell.studio.is_none() && shell.hub.new.is_none());

        // There is one of that name now, and the window says so before anybody tries.
        click(&mut shell, "New Keyset Project");
        put(&mut shell, wizard::Message::Name("Harbour".to_owned()));
        let folder_of = new(&shell).site().unwrap().folder.clone();
        assert!(folder_of.unwrap_err().contains("already"));
        assert!(!new(&shell).can_make());
        put(&mut shell, wizard::Message::Create);
        assert!(shell.studio.is_none() && shell.hub.new.is_some());
        click(&mut shell, "Cancel");
        assert!(shell.hub.new.is_none());

        for (words, name) in [
            ("SA Spherical Classic", "Mine in SA"),
            ("TKL + Alice + Tsangan", "Mine with an Alice"),
            ("Ortho + Split 40%", "Mine is small"),
        ] {
            click(&mut shell, words);
            put(&mut shell, wizard::Message::Name(name.to_owned()));
            put(&mut shell, wizard::Message::Create);
            assert_eq!(shell.studio.as_ref().unwrap().compiled.errors, []);
            send(&mut shell, Message::Projects);
        }
        let mut again = started(&folder);
        assert_eq!(again.config.recent.len(), 4);
        look(&mut again);
        picture(&again, "hub.png");
        send(&mut again, Message::Filter("harb".to_owned()));
        assert_eq!(again.hub.shown(&again.config).count(), 1);
        click(&mut again, "Harbour");
        assert_eq!(again.studio.as_ref().unwrap().keyset.name, "Harbour");
    }

    #[test]
    fn an_import_from_the_first_screen_asks_where_it_goes() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        picture(&shell, "hub-without-projects.png");

        // Clicking Import KLE on an empty Hub opens the target picker defaulting to A new keyset.
        click(&mut shell, "Import KLE / KLE-NG");
        let imp = shell.hub.import.as_ref().expect("target picker opened");
        assert_eq!(imp.dest, ImportDest::NewKeyset);
        assert_eq!(imp.kle_target(), Some(ImportTarget::Both));
        // Cancel changes nothing and leaves the user on the first screen.
        click(&mut shell, "Cancel");
        assert!(shell.hub.import.is_none());
        assert!(shell.studio.is_none());

        // Create a project, return to Hub, then import KLE into Harbour via the target picker.
        click(&mut shell, "New Keyset Project");
        put(&mut shell, wizard::Message::Name("Harbour".to_owned()));
        put(&mut shell, wizard::Message::Create);
        send(&mut shell, Message::Projects);
        look(&mut shell);
        click(&mut shell, "Import KLE / KLE-NG");
        let imp = shell.hub.import.as_ref().expect("KLE target picker opened");
        assert_eq!(imp.dest, ImportDest::NewKeyset);
        assert_eq!(imp.kle_target(), Some(ImportTarget::Both));
        click(&mut shell, "1 kit · no issues");
        click(&mut shell, "Continue in Harbour");
        let studio = shell.studio.as_ref().expect("it is open");
        assert_eq!(studio.keyset.name, "Harbour");
        assert!(studio.import.is_open);
        assert_eq!(studio.import.target, ImportTarget::Both);

        // Return to Hub and import into a brand-new keyset.
        send(&mut shell, Message::Projects);
        look(&mut shell);
        click(&mut shell, "Import KLE / KLE-NG");
        send(
            &mut shell,
            Message::InHubImport(HubImportMsg::NewName("Fresh Board".to_owned())),
        );
        click(&mut shell, "Import as a New Keyset");
        let studio = shell.studio.as_ref().expect("new keyset created & opened");
        assert_eq!(studio.keyset.name, "Fresh Board");
        assert!(studio.import.is_open);
    }

    #[test]
    fn settings_blender_picker_and_hub_polish_work() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Harbour");
        shell.config.opened(&project);
        look(&mut shell);

        // Toolchain card opens Settings; PickedBlender sets path; ResetBlender returns to Auto.
        click(&mut shell, "LOCAL TOOLCHAIN");
        assert!(shell.settings);
        send(
            &mut shell,
            Message::PickedBlender(PathBuf::from("/opt/blender/blender")),
        );
        assert_eq!(shell.blender, "/opt/blender/blender");
        assert_eq!(
            shell.config.blender,
            Some(PathBuf::from("/opt/blender/blender"))
        );
        click(&mut shell, "Auto (PATH)");
        assert_eq!(shell.blender, "");
        assert_eq!(shell.config.blender, None);
        send(&mut shell, Message::Settings(false));

        // Filter clear button and Forget × on valid recent card work.
        send(&mut shell, Message::Filter("Harb".to_owned()));
        click(&mut shell, "×");
        assert_eq!(shell.hub.filter, "");
        click(&mut shell, "Forget ×");
        assert_eq!(shell.config.recent.len(), 0);
    }

    #[test]
    fn a_new_project_is_what_was_chosen_and_shows_it_before() {
        for (theme, name) in [(ThemeMode::Dark, "dark"), (ThemeMode::Light, "light")] {
            let folder = tempfile::tempdir().unwrap();
            let mut shell = started(&folder);
            shell.wear(theme);
            click(&mut shell, "New Keyset Project");
            picture(&shell, &format!("wizard-{name}.png"));
            assert_eq!(new(&shell).name, "My keyset");
            // That is where the window begins to type.
            let field = iced_test::selector::id(views::wizard::NAME);
            assert!(window(&shell).find(field).is_ok());
            // Starts in board-first mode with TKL selected; switch to Raw Kit Presets to test
            // direct preset selection as well.
            assert_eq!(
                new(&shell).start.mode,
                fusio_studio::scaffold::StartMode::BoardFirst
            );
            click(&mut shell, "Pick Raw Kit Presets");
            let caps = |shell: &Shell| new(shell).start.caps();
            assert_eq!(caps(&shell), 126 + 20);
            click(&mut shell, "Numpad");
            click(&mut shell, "Spacebars & Alice");
            for words in ["SA", "Peat & Bone"] {
                click(&mut shell, words);
            }
            assert_eq!(caps(&shell), 126 + 18);
            let drawn = new(&shell).drawn().unwrap();
            assert_eq!(drawn.outlook.keyset.profile, ProfileId::Sa);
            assert_eq!(drawn.outlook.keyset.keys().count(), caps(&shell));
            put(&mut shell, wizard::Message::Script(Some(Script::Katakana)));
            put(&mut shell, wizard::Message::Modifiers(ModifierForm::Icon));
            put(
                &mut shell,
                wizard::Message::Keyboard(Some(ExampleBoard::Alice)),
            );
            assert!(new(&shell).drawn().unwrap().board.is_some());
            picture(&shell, &format!("wizard-chosen-{name}.png"));

            // Without the Alice's caps, there is no such keyboard.
            click(&mut shell, "Spacebars & Alice");
            let keyboard = new(&shell).drawn().unwrap().outlook.keyboard;
            assert_eq!(keyboard, Some(ExampleBoard::TklF13Ansi));
            click(&mut shell, "Spacebars & Alice");
            click(&mut shell, "Create & Open Studio");
            let keyset = &shell.studio.as_ref().unwrap().keyset;
            assert_eq!((keyset.profile, keyset.kits.len()), (ProfileId::Sa, 2));
            assert_eq!(keyset.kits[0].options.script, Some(Script::Katakana));
            assert_eq!(keyset.kits[0].options.mods, ModifierForm::Icon);
            assert!(keyset.palette.contains("Peat"));
            assert_eq!(keyset.placements.len(), 1);
        }
    }

    #[test]
    fn the_keyboards_that_the_kits_fit_are_counted_after_each_change() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        drop(shell.act(Message::New(Scaffold::Tkl)));
        drop(shell.act(Message::InNew(wizard::Message::Mode(
            fusio_studio::scaffold::StartMode::RawPresets,
        ))));
        let mut ui = window(&shell);
        ui.simulate([iced::Event::Window(window::Event::Focused)]);
        for message in ui.into_messages().collect::<Vec<_>>() {
            drop(shell.act(message));
        }
        for preset in [None, Some(KitPreset::Spacebars)] {
            if let Some(preset) = preset {
                drop(shell.act(Message::InNew(wizard::Message::Kit(preset))));
            }
            loop {
                let jobs = shell.jobs();
                if jobs.is_empty() {
                    break;
                }
                for job in jobs {
                    drop(shell.act(Message::InNew(job.run())));
                }
            }
            assert!(new(&shell).reach().is_some_and(|(reach, is_current)| {
                is_current && reach.keyboards == ExampleBoard::ALL.len()
            }));
        }
        for preset in [KitPreset::Base, KitPreset::Numpad, KitPreset::Spacebars] {
            assert!(new(&shell).reach().is_some());
            drop(shell.act(Message::InNew(wizard::Message::Kit(preset))));
        }
        assert!(new(&shell).reach().is_none(), "no kit fits no keyboard");
        drop(shell.act(Message::CloseNew));
        drop(shell.open(&made(&folder, "Mine")));
    }

    /// There is no picture there, and everything else is as in a wide one.
    #[test]
    fn in_a_narrow_window_all_is_known_but_no_picture() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        drop(shell.act(Message::New(Scaffold::Tkl)));
        drop(shell.act(Message::InNew(wizard::Message::Mode(
            fusio_studio::scaffold::StartMode::RawPresets,
        ))));
        let go_on = |shell: &mut Shell| {
            loop {
                let jobs = shell.jobs();
                if jobs.is_empty() {
                    return;
                }
                for job in jobs {
                    drop(shell.act(Message::InNew(job.run())));
                }
            }
        };
        go_on(&mut shell);
        let drawn = new(&shell).drawn().expect("it is known what it comes to");
        assert!(drawn.sheet.is_none() && drawn.board.is_none());
        assert_eq!(drawn.outlook.keyset.kits.len(), 2);
        // The window gets wider, and nothing is counted again for that.
        for sized in [wizard::Message::SheetSized, wizard::Message::BoardSized] {
            drop(shell.act(Message::InNew(sized(Size::new(400.0, 200.0)))));
        }
        go_on(&mut shell);
        let drawn = new(&shell).drawn().unwrap();
        assert!(drawn.sheet.is_some() && drawn.board.is_some());
    }

    #[test]
    fn nothing_is_made_of_no_kits_or_no_name() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        click(&mut shell, "Pick Raw Kit Presets");
        click(&mut shell, "Base");
        click(&mut shell, "Numpad");
        assert!(!new(&shell).can_make());
        picture(&shell, "wizard-without-kits.png");
        click(&mut shell, "Numpad");
        assert!(new(&shell).can_make());
        put(&mut shell, wizard::Message::Name("   ".to_owned()));
        assert!(!new(&shell).can_make());
        let long = "A name that goes on and on until nobody can say it ".repeat(6);
        put(&mut shell, wizard::Message::Name(long));
        picture(&shell, "wizard-long-name.png");
        put(&mut shell, wizard::Message::Create);
        assert!(shell.studio.is_some());
    }

    #[test]
    fn escape_closes_what_is_uppermost() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        send(&mut shell, Message::Settings(true));
        send(&mut shell, Message::Leave);
        assert!(!shell.settings && shell.hub.new.is_some());
        send(&mut shell, Message::Leave);
        assert!(shell.hub.new.is_none());
        assert!(!folder.path().join("keysets").exists(), "nothing is made");
    }

    /// Deliver one window event with its widget status through the shell's real subscription.
    fn subscribed_messages(
        shell: &Shell,
        event: &iced::Event,
        status: iced::event::Status,
    ) -> Vec<Message> {
        use iced::futures::FutureExt as _;
        let recipes = into_recipes(shell.subscription());
        let mut out = Vec::new();
        for recipe in recipes {
            let input =
                iced::futures::stream::iter([iced::advanced::subscription::Event::Interaction {
                    window: window::Id::unique(),
                    event: event.clone(),
                    status,
                }])
                .boxed();
            let mut stream = recipe.stream(input);
            while let Some(Some(message)) = stream.next().now_or_never() {
                out.push(message);
            }
        }
        out
    }

    fn escape_event() -> iced::Event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            modified_key: keyboard::Key::Named(keyboard::key::Named::Escape),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    }

    fn click_point(ui: &mut Simulator<'_, Message>, at: iced::Point) -> Vec<iced::event::Status> {
        ui.point_at(at);
        ui.simulate([
            iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at }),
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
        ])
    }

    #[test]
    fn escape_on_open_list_closes_only_the_list_not_the_window() {
        let escape = escape_event();
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        put(&mut shell, wizard::Message::Name("Harbour".to_owned()));

        let mut ui = window(&shell);
        // Open the visible Board Family dropdown immediately to the left of the board search box.
        let search = ui.find("Search all 64 boards…").unwrap().bounds();
        let dropdown = iced::Point::new(search.x - 40.0, search.y + search.height / 2.0);
        let open_statuses = click_point(&mut ui, dropdown);
        assert_eq!(open_statuses[1], iced::event::Status::Captured);

        // First Escape closes only the dropdown; Wizard stays open with "Harbour".
        let statuses = ui.simulate([escape.clone()]);
        assert_eq!(statuses, [iced::event::Status::Captured]);
        let messages = subscribed_messages(&shell, &escape, statuses[0]);
        drop(ui);
        for message in messages {
            send(&mut shell, message);
        }
        assert_eq!(new(&shell).name, "Harbour");

        // Second Escape closes the Wizard (ModalBarrier stops fallthrough, Leave closes Wizard).
        let mut ui = window(&shell);
        let statuses = ui.simulate([escape.clone()]);
        drop(ui);
        let messages = subscribed_messages(&shell, &escape, statuses[0]);
        assert!(messages.iter().any(|m| matches!(m, Message::Leave)));
        for message in messages {
            send(&mut shell, message);
        }
        assert!(shell.hub.new.is_none());

        // Same inside an open project: open the Inspector Profile dropdown, Escape closes only it.
        let project = made(&folder, "Mine");
        drop(shell.open(&project));
        settle(&mut shell);
        let mut ui = window(&shell);
        let label = ui.find("Profile").unwrap().bounds();
        let dropdown = iced::Point::new(label.x + 24.0, label.y + label.height + 16.0);
        let open_statuses = click_point(&mut ui, dropdown);
        assert_eq!(open_statuses[1], iced::event::Status::Captured);
        let statuses = ui.simulate([escape.clone()]);
        assert_eq!(statuses, [iced::event::Status::Captured]);
        let messages = subscribed_messages(&shell, &escape, statuses[0]);
        assert!(
            !messages
                .iter()
                .any(|m| matches!(m, Message::Studio(app::Message::Leave)))
        );
        drop(ui);
        for message in messages {
            send(&mut shell, message);
        }
        // Second Escape is now Ignored (dropdown is closed).
        let mut ui = window(&shell);
        let statuses = ui.simulate([escape]);
        assert_eq!(statuses, [iced::event::Status::Ignored]);
    }

    #[test]
    fn modal_barrier_stops_escape_leaking_to_covered_layers() {
        let escape = escape_event();
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);

        // Open Settings over Wizard: 1 Escape closes Settings even when a layer is underneath.
        click(&mut shell, "New Keyset Project");
        send(&mut shell, Message::Settings(true));
        let mut ui = window(&shell);
        let statuses = ui.simulate([escape.clone()]);
        drop(ui);
        let messages = subscribed_messages(&shell, &escape, statuses[0]);
        assert!(messages.iter().any(|m| matches!(m, Message::Leave)));
        for message in messages {
            send(&mut shell, message);
        }
        assert!(!shell.settings && shell.hub.new.is_some());

        // With no dropdown open inside Wizard, 1 Escape closes Wizard even if Name is focused.
        let mut ui = window(&shell);
        let name_label = ui.find("Keyset Name").unwrap().bounds();
        let name_input =
            iced::Point::new(name_label.x + 24.0, name_label.y + name_label.height + 16.0);
        click_point(&mut ui, name_input);
        let statuses = ui.simulate([escape.clone()]);
        drop(ui);
        let messages = subscribed_messages(&shell, &escape, statuses[0]);
        assert!(messages.iter().any(|m| matches!(m, Message::Leave)));
        for message in messages {
            send(&mut shell, message);
        }
        assert!(shell.hub.new.is_none());
    }

    #[test]
    fn dropdown_escape_outside_modal_does_not_poison_next_escape_in_panel() {
        let escape = escape_event();
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Mine");
        drop(shell.open(&project));
        settle(&mut shell);

        // Open Inspector Profile dropdown outside any modal, then press Escape to close it.
        let mut ui = window(&shell);
        let label = ui.find("Profile").unwrap().bounds();
        let dropdown = iced::Point::new(label.x + 24.0, label.y + label.height + 16.0);
        let open_statuses = click_point(&mut ui, dropdown);
        assert_eq!(open_statuses[1], iced::event::Status::Captured);
        let statuses = ui.simulate([escape.clone()]);
        assert_eq!(statuses, [iced::event::Status::Captured]);
        let messages = subscribed_messages(&shell, &escape, statuses[0]);
        drop(ui);
        for message in messages {
            send(&mut shell, message);
        }

        // Now open Add a Kit and press Escape once (even with search focused): it must close
        // immediately on the FIRST Escape, proving ESCAPE_CLOSED_LIST was not poisoned.
        send(
            &mut shell,
            Message::Studio(crate::kit_builder::tell(crate::kit_builder::Message::Open(
                crate::panel::AddKitTab::FromBoards,
            ))),
        );
        let mut ui = window(&shell);
        let search_bounds = ui
            .find("Search 64 boards (tkl, alice, split, 40…)")
            .unwrap()
            .bounds();
        let search_point = iced::Point::new(
            search_bounds.x + 12.0,
            search_bounds.y + search_bounds.height / 2.0,
        );
        click_point(&mut ui, search_point);
        let statuses = ui.simulate([escape.clone()]);
        drop(ui);
        let messages = subscribed_messages(&shell, &escape, statuses[0]);
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, Message::Studio(app::Message::Leave))),
            "expected first Escape after dropdown close to leave Add a Kit, got {messages:?}"
        );
        for message in messages {
            send(&mut shell, message);
        }
        assert_eq!(shell.studio.as_ref().unwrap().panel, None);
    }

    /// In a window of this size.
    fn window_of(shell: &Shell, size: Size) -> Simulator<'_, Message> {
        let settings = Settings {
            fonts: FONTS.map(Into::into).to_vec(),
            default_font: SANS,
            ..Settings::default()
        };
        Simulator::with_size(settings, size, shell.view())
    }

    /// Whether words are in a window of this size, and nothing cuts them off.
    fn is_inside(shell: &Shell, size: Size, words: &str) -> bool {
        let Ok(found) = window_of(shell, size).find(words) else {
            return false;
        };
        let bounds = found.bounds();
        let is_there = bounds.width > 0.0 && bounds.height > 0.0;
        let whole = iced::Rectangle::with_size(size);
        is_there && bounds.is_within(&whole)
    }

    #[test]
    fn a_low_window_has_everything_in_reach() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let is_inside = |shell: &Shell, words| is_inside(shell, Size::new(1100.0, 480.0), words);
        assert!(is_inside(&shell, "LOCAL TOOLCHAIN"));
        assert!(is_inside(&shell, "Built-in Boards"));
        drop(shell.open(&made(&folder, "Mine")));
        let keyset = Arc::clone(&shell.studio.as_ref().unwrap().keyset);
        let colour = keyset.palette.names().next().unwrap();
        for message in [
            app::Message::OpenColour(colour.to_owned()),
            app::Message::OpenStyle(keyset.styles[0].name.clone()),
            app::Message::Open(Panel::AddKit(crate::panel::AddKitTab::Presets)),
            app::Message::Open(Panel::Problems(Shelf::All)),
        ] {
            let last = match &message {
                app::Message::OpenColour(_) | app::Message::OpenStyle(_) => "Done",
                app::Message::Open(Panel::AddKit(crate::panel::AddKitTab::Presets)) => {
                    "Only unique Cherry caps not already in your set are added, auto-packed cleanly."
                }
                _ => "fusio validate",
            };
            drop(shell.act(Message::Studio(message)));
            assert!(shell.studio.as_ref().unwrap().panel.is_some(), "{last}");
            assert!(is_inside(&shell, last), "{last}");
        }
    }

    #[test]
    fn a_blender_counts_when_its_path_is_typed() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        drop(shell.open(&made(&folder, "Mine")));
        // Nobody has looked for the tools yet, as the first screen would have.
        assert!(shell.act(Message::Settings(true)).units() > 0);
        let paths = ["/no", "/no/such", "/no/such/blender"];
        for path in paths {
            drop(shell.act(Message::Blender(path.to_owned())));
            assert_eq!(shell.config.blender, None, "only half of it is there");
        }
        drop(shell.act(Message::Rest(shell.typed - 1)));
        assert_eq!(shell.config.blender, None);
        drop(shell.act(Message::Rest(shell.typed)));
        assert_eq!(shell.config.blender.as_deref(), Some(Path::new(paths[2])));
        let studio = shell.studio.as_ref().unwrap();
        assert_eq!(studio.render.blender, shell.config.blender);
        // An answer about another one comes late.
        assert!(shell.hub.tools.blender.is_none());
        for (asked, counts) in [(None, false), (Some(paths[2].into()), true)] {
            let tools = Toolchain {
                asked,
                blender: Some(Ok("5.3".to_owned())),
            };
            drop(shell.act(Message::Saw(Seen::Tools(tools))));
            assert_eq!(shell.hub.tools.blender.is_some(), counts);
        }
        // Whoever is done at once has typed it as well.
        drop(shell.act(Message::Blender(String::new())));
        drop(shell.act(Message::Settings(false)));
        assert_eq!(shell.config.blender, None);
    }

    #[test]
    fn the_settings_show_the_theme_that_is_on() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        shell.wear(ThemeMode::Light);
        assert_eq!(shell.config.theme, ThemeMode::Dark, "for this time only");
        assert_eq!(shell.theme(), ThemeMode::Light);
    }

    #[test]
    fn a_new_project_and_the_settings_are_at_hand_in_a_project() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Mine");
        drop(shell.open(&project));
        click(&mut shell, "Settings");
        assert!(shell.settings);
        send(&mut shell, Message::NewFromAnywhere);
        assert!(
            shell.studio.is_some() && shell.settings,
            "one after the other"
        );
        picture(&shell, "settings-in-project.png");
        send(&mut shell, Message::Leave);
        let typed = app::Message::Type(Field::KeysetName, "Harbour".to_owned());
        drop(shell.act(Message::Studio(typed)));
        send(&mut shell, Message::NewFromAnywhere);
        assert!(shell.studio.is_none() && shell.hub.new.is_some());
        let file = std::fs::read_to_string(project.join(KEYSET_FILE)).unwrap();
        assert!(file.contains("Harbour"), "it was saved");
        put(&mut shell, wizard::Message::Name("Quay".to_owned()));
        send(&mut shell, Message::NewFromAnywhere);
        assert_eq!(new(&shell).name, "Quay", "what is begun stays");
    }

    #[test]
    fn there_is_one_window_for_folders_at_a_time() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Mine");
        assert!(shell.act(Message::Browse).units() > 0);
        assert_eq!(shell.act(Message::Browse).units(), 0);
        drop(shell.act(Message::Asked(None)));
        assert!(shell.act(Message::Browse).units() > 0);
        drop(shell.act(Message::Asked(Some(Box::new(Message::Open(project))))));
        assert!(shell.studio.is_some() && !shell.is_asking.get());
    }

    #[test]
    fn a_project_that_is_gone_can_be_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let gone = folder.path().join("gone");
        shell.config.opened(&gone);
        look(&mut shell);
        send(&mut shell, Message::Open(gone));
        assert!(shell.studio.is_none() && shell.hub.refused.is_some());
        click(&mut shell, "Forget it");
        assert_eq!(shell.config.recent, []);
        assert_eq!(Config::load(shell.file.as_ref().unwrap()).recent, []);
    }

    /// A new project in a folder of its own.
    fn made(folder: &TempDir, name: &str) -> PathBuf {
        let order = Order {
            name: name.to_owned(),
            parent: folder.path().to_owned(),
            start: Scaffold::Tkl.start(),
            has_git: false,
            has_schemas: false,
        };
        order.make().unwrap().folder
    }

    #[test]
    fn whoever_opens_another_project_loses_nothing_of_the_first() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let [first, second] = ["First", "Second"].map(|name| made(&folder, name));
        send(&mut shell, Message::Open(first.clone()));
        let type_name = |shell: &mut Shell, name: &str| {
            let typed = app::Message::Type(Field::KeysetName, name.to_owned());
            send(shell, Message::Studio(typed));
        };
        type_name(&mut shell, "Harbour");
        send(&mut shell, Message::Open(second.clone()));
        assert_eq!(shell.studio.as_ref().unwrap().keyset.name, "Second");
        let file = std::fs::read_to_string(first.join(KEYSET_FILE)).unwrap();
        assert!(file.contains("Harbour"), "it was typed a moment before");

        // The same one again: what is on disk is what was here.
        type_name(&mut shell, "Quay");
        send(&mut shell, Message::Dropped(second.clone()));
        assert_eq!(shell.studio.as_ref().unwrap().keyset.name, "Quay");

        // One that cannot be opened leaves the one that is, and says why.
        send(&mut shell, Message::Open(folder.path().join("none")));
        let studio = shell.studio.as_ref().unwrap();
        assert_eq!(studio.keyset.name, "Quay");
        assert!(studio.refused.is_some() && shell.hub.refused.is_none());

        // A render that goes on is not stopped before somebody knows.
        let take = render::Message::Take(None);
        drop(shell.act(Message::Studio(app::Message::InRender(take))));
        assert!(shell.studio.as_ref().unwrap().render.run.is_some());
        drop(shell.act(Message::Open(first.clone())));
        let studio = shell.studio.as_ref().unwrap();
        assert_eq!(studio.keyset.name, "Quay");
        assert_eq!(studio.refused.as_deref(), Some(render::GOES_ON));
        drop(shell.act(Message::Open(first)));
        assert_eq!(shell.studio.as_ref().unwrap().keyset.name, "Harbour");
    }

    /// Whoever comes back finds the project as they left it, and its files know nothing of that.
    #[test]
    fn a_project_is_gone_on_with_where_it_was_left() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Mine");
        let files = || {
            let mut files: Vec<_> = std::fs::read_dir(&project).unwrap().collect::<Vec<_>>();
            files.sort_by_key(|file| file.as_ref().unwrap().path());
            let keyset = std::fs::read_to_string(project.join(KEYSET_FILE)).unwrap();
            (files.len(), keyset)
        };
        let before = files();
        send(&mut shell, Message::Open(project.clone()));
        let own = |shell: &mut Shell, message| send(shell, Message::Studio(message));
        let studio = |shell: &Shell| shell.studio.as_ref().unwrap().session();
        assert_eq!(studio(&shell).tab, app::Tab::Kits);
        let keys = [1, 2].map(|key| fusio_studio::spatial::KeyAt { kit: 0, key });
        own(&mut shell, app::Message::ShowKit(0));
        own(&mut shell, app::Message::Select(keys.to_vec()));
        own(&mut shell, app::Message::TurnKit(1));
        own(&mut shell, app::Message::Show(app::Shown::Sheet));
        own(&mut shell, app::Message::Go(app::Tab::Legends));
        let left = studio(&shell);
        assert!(left.view.is_some() && left.hidden.len() == 1);
        send(&mut shell, Message::Projects);
        assert_eq!(files(), before);

        // Also after a new start of the program.
        let mut shell = started(&folder);
        send(&mut shell, Message::Open(project.clone()));
        assert_eq!(studio(&shell), left);
        assert_eq!(shell.studio.as_ref().unwrap().selected, keys);

        // Other keys may be at these places in other files. All else is as it was.
        send(&mut shell, Message::Projects);
        let kit = std::fs::read_dir(project.join("kits")).unwrap().next();
        let kit = kit.unwrap().unwrap().path();
        let text = std::fs::read_to_string(&kit).unwrap();
        std::fs::write(&kit, text.replacen("\"name\": \"", "\"name\": \"My ", 1)).unwrap();
        send(&mut shell, Message::Open(project.clone()));
        assert_eq!(shell.studio.as_ref().unwrap().selected, []);
        let now = studio(&shell);
        let expected = Session {
            selected: None,
            ..left
        };
        assert_eq!(now, expected);

        // Nothing of it is for a project that somebody has forgotten.
        send(&mut shell, Message::Projects);
        send(&mut shell, Message::Forget(project.clone()));
        send(&mut shell, Message::Open(project.clone()));
        assert_eq!(studio(&shell).tab, app::Tab::Kits);
        assert_eq!(studio(&shell).hidden.len(), 0);
    }

    /// The sheet is drawn at once if it is known how somebody looks at it, before there is a window.
    #[test]
    fn a_project_that_is_named_at_the_start_is_drawn() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Mine");
        drop(shell.open(&project));
        send(&mut shell, Message::Studio(app::Message::ShowKit(0)));
        send(&mut shell, Message::Projects);

        let mut shell = started(&folder);
        let begun = shell.begin(Some(&project)).unwrap();
        let studio = shell.studio.as_mut().unwrap();
        assert!(studio.next_job().is_none(), "somebody draws the sheet");
        let mut news = iced_test::runtime::task::into_stream(begun).expect("something has begun");
        let drawn = block_on(async {
            while let Some(action) = news.next().await {
                if let iced_test::runtime::Action::Output(message) = action
                    && matches!(message, Message::Came(_, app::Message::Drawn(_)))
                {
                    return Some(message);
                }
            }
            None
        });
        drop(shell.act(drawn.expect("and brings it")));
        assert!(shell.studio.as_ref().unwrap().sheet.is_some());

        assert!(
            shell.begin(None).unwrap().units() > 0,
            "it looks for projects"
        );
        let why = started(&folder).begin(Some(&folder.path().join("none")));
        assert!(why.is_err_and(|why| why.contains("keyset.json")));
    }

    #[test]
    fn a_session_of_another_time_does_no_harm() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Mine");
        let gone = || Some("gone".to_owned());
        let session = Session {
            tab: app::Tab::Boards,
            shown: app::Shown::Compare,
            hidden: ["gone".to_owned()].into(),
            kit: gone(),
            colourway: gone(),
            board: gone(),
            split: Some(7.0),
            view: Some(fusio_studio::session::View {
                middle: [9e9, 0.0],
                zoom: 40.0,
            }),
            selected: None,
        };
        let sessions = shell.sessions.clone().unwrap();
        session.save(&sessions, &disk::real(&project)).unwrap();
        drop(shell.open(&project));
        settle(&mut shell);
        let studio = shell.studio.as_ref().unwrap();
        let now = studio.session();
        assert_eq!(
            (now.tab, now.shown),
            (app::Tab::Boards, app::Shown::Compare)
        );
        assert_eq!((now.hidden.len(), &now.view), (0, &None));
        assert_eq!(
            (&*studio.colourway, studio.kit, studio.placement),
            ("default", 0, 0)
        );
        assert!(now.split.is_some_and(|split| split < 1.0));
    }

    /// What a subscription listens to, by what tells one from another.
    fn heard(shell: &Shell) -> Vec<u64> {
        let recipes = into_recipes(shell.subscription());
        let recipes = recipes.iter().map(|recipe| {
            let mut hasher = Hasher::default();
            recipe.hash(&mut hasher);
            hasher.finish()
        });
        recipes.collect()
    }

    #[test]
    fn changes_on_disk_are_heard_below_the_settings() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let before = heard(&shell);
        drop(shell.open(&made(&folder, "First")));
        let open = heard(&shell);
        send(&mut shell, Message::Settings(true));
        let below = heard(&shell);
        assert_eq!(
            (open.len(), below.len()),
            (before.len() + 2, before.len() + 1)
        );
        assert!(below.iter().all(|own| open.contains(own)), "it is the same");
    }

    #[test]
    fn settings_count_at_once_and_stay() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        drop(shell.open(&made(&folder, "Mine")));
        send(&mut shell, Message::Settings(true));
        picture(&shell, "settings.png");
        for words in ["Light", "115%", "0.125u"] {
            click(&mut shell, words);
        }
        send(&mut shell, Message::Blender("/no/such/blender".to_owned()));
        let studio = shell.studio.as_ref().unwrap();
        assert_eq!((studio.snap, studio.tokens), (Some(0.125), &LIGHT));
        assert!((studio.scale - 1.15).abs() < 1e-6);
        click(&mut shell, "Done");
        assert!(!shell.settings);
        let again = started(&folder);
        assert_eq!(again.tokens, &LIGHT);
        assert_eq!(again.blender, "/no/such/blender");
        assert_eq!(again.config, shell.config);
    }

    /// Do all that a task begins, and what comes of that.
    fn go_on(shell: &mut Shell, task: Task<Message>) {
        let mut tasks = vec![task];
        while let Some(task) = tasks.pop() {
            let Some(news) = iced_test::runtime::task::into_stream(task) else {
                continue;
            };
            for action in block_on(news.collect::<Vec<_>>()) {
                if let iced_test::runtime::Action::Output(message) = action {
                    tasks.push(shell.act(message));
                }
            }
        }
    }

    /// A project that is open in the render studio, and no Blender for it.
    fn at_renders(shell: &mut Shell, folder: &TempDir) {
        let nowhere = "/no/such/blender";
        shell.config.blender = Some(nowhere.into());
        shell.blender = nowhere.to_owned();
        let opened = shell.open(&made(folder, "Mine"));
        go_on(shell, opened);
        let there = shell.act(Message::Studio(app::Message::Go(app::Tab::Render)));
        go_on(shell, there);
        assert!(shell.studio.as_ref().unwrap().render.overview.is_some());
    }

    /// What it has begun to find out would be waited for for ever.
    #[test]
    fn a_window_that_stays_open_learns_of_the_blender_that_was_typed() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        at_renders(&mut shell, &folder);
        let take = render::Message::Take(None);
        drop(shell.act(Message::Studio(app::Message::InRender(take))));
        let studio = shell.studio.as_mut().unwrap();
        assert!(studio.render.run.is_some());
        studio.render.overview = None;
        drop(shell.act(Message::Blender("/no/other".to_owned())));
        let stays = shell.act(Message::Close(window::Id::unique()));
        let refused = shell.studio.as_ref().unwrap().refused.as_deref();
        assert_eq!(refused, Some(render::GOES_ON));
        go_on(&mut shell, stays);
        assert_eq!(shell.hub.tools.blender, Some(Err("Not found".to_owned())));
        let studio = shell.studio.as_ref().unwrap();
        assert!(studio.render.overview.is_some(), "it has looked");
    }

    #[test]
    fn a_drag_ends_below_the_settings_and_beside_the_window() {
        for message in [Message::Unfocused, Message::Settings(true)] {
            let folder = tempfile::tempdir().unwrap();
            let mut shell = started(&folder);
            drop(shell.open(&made(&folder, "Mine")));
            let own = |shell: &mut Shell, message| drop(shell.act(Message::Studio(message)));
            let at = fusio_studio::spatial::KeyAt { kit: 0, key: 1 };
            own(&mut shell, app::Message::Select(vec![at]));
            own(
                &mut shell,
                app::Message::Drag(0, kurbo::Vec2::new(0.0, -1.0)),
            );
            let is_live =
                |shell: &Shell| shell.studio.as_ref().unwrap().project.history().is_live();
            assert!(is_live(&shell));
            drop(shell.act(message));
            assert!(!is_live(&shell) && shell.studio.as_ref().unwrap().is_changed());
        }
    }

    /// Something is open over the window, and what would happen below it does not.
    #[test]
    fn nothing_happens_below_what_has_to_be_done_with_first() {
        let import = || app::Message::InImport(import::Message::Open);
        let export = || app::Message::InRender(render::Message::OpenExport);
        let folder = tempfile::tempdir().unwrap();
        let [first, second] = ["First", "Second"].map(|name| made(&folder, name));
        let mut shell = started(&folder);
        for open in [
            Message::Settings(true),
            Message::Studio(import()),
            Message::Studio(export()),
        ] {
            drop(shell.open(&first));
            shell.settings = false;
            drop(shell.act(open.clone()));
            assert_eq!(shell.act(Message::Browse).units(), 0, "{open:?}");
            for message in [
                Message::NewFromAnywhere,
                Message::Dropped(second.clone()),
                Message::Dropped(second.join(KEYSET_FILE)),
            ] {
                drop(shell.act(message));
                let studio = shell.studio.as_ref().expect("it stays open");
                assert_eq!(studio.keyset.name, "First", "{open:?}");
            }
        }
        drop(shell.open(&first));
        shell.settings = true;
        drop(shell.act(Message::Dropped("mine.kle".into())));
        assert!(!shell.studio.as_ref().unwrap().import.is_open);
        drop(shell.act(Message::Leave));
        drop(shell.act(Message::Dropped("mine.kle".into())));
        assert!(shell.studio.as_ref().unwrap().import.is_open);

        // The same on the first screen.
        let mut shell = started(&folder);
        drop(shell.act(Message::New(Scaffold::Tkl)));
        assert_eq!(shell.act(Message::Browse).units(), 0);
        drop(shell.act(Message::Dropped(second.clone())));
        assert!(shell.studio.is_none() && shell.hub.new.is_some());
        // It has a window of its own for its folder.
        assert!(shell.act(Message::InNew(wizard::Message::Browse)).units() > 0);
        // What was chosen in one that was open before is meant, and nobody sees the other any more.
        let chosen = Some(Box::new(Message::Open(second)));
        drop(shell.act(Message::Asked(chosen)));
        assert!(shell.studio.is_some() && shell.hub.new.is_none());
        assert!(shell.jobs().is_empty());
    }

    /// The window for folders and that for files are the system's, and there is one of them.
    #[test]
    fn all_that_ask_for_files_take_turns() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let [first, second] = ["First", "Second"].map(|name| made(&folder, name));
        drop(shell.open(&first));
        let browse = || app::Message::InImport(import::Message::Browse);
        drop(shell.act(Message::Studio(browse())));
        assert_eq!(shell.act(Message::Browse).units(), 0);
        drop(shell.act(Message::Came(shell.opened, app::Message::Asked(None))));
        assert!(shell.act(Message::Browse).units() > 0);
        let studio = shell.studio.as_ref().unwrap();
        assert!(studio.is_asking.get(), "the project knows of it");
        drop(shell.act(Message::Asked(None)));

        // It is open for a project that is closed by now.
        drop(shell.act(Message::Studio(browse())));
        let before = shell.opened;
        drop(shell.open(&second));
        assert_eq!(shell.act(Message::Browse).units(), 0);
        let file = import::Message::Dropped("mine.kle".into());
        let chosen = Some(Box::new(app::Message::InImport(file)));
        drop(shell.act(Message::Came(before, app::Message::Asked(chosen))));
        assert!(!shell.studio.as_ref().unwrap().import.is_open);
        assert!(shell.act(Message::Browse).units() > 0);
        // Also if there is none open at all.
        drop(shell.act(Message::Projects));
        drop(shell.act(Message::Came(before, app::Message::Asked(None))));
        assert!(shell.act(Message::Browse).units() > 0);
    }

    #[test]
    fn news_of_a_project_that_is_closed_are_not_for_the_next() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let [first, second] = ["First", "Second"].map(|name| made(&folder, name));
        drop(shell.open(&first));
        let news = || {
            let exported = crate::audit::Exported::Failed("that is not possible".to_owned());
            app::Message::InBoards(crate::boards::Message::InAudit(
                crate::audit::Message::Exported(exported),
            ))
        };
        let of_first = Message::Came(shell.opened, news());
        drop(shell.act(of_first.clone()));
        assert!(matches!(
            shell.studio.as_ref().unwrap().boards.counting.exported,
            Some(crate::audit::Exported::Failed(_))
        ));
        drop(shell.open(&second));
        drop(shell.act(of_first));
        assert_eq!(
            shell.studio.as_ref().unwrap().boards.counting.exported,
            None
        );
        let of_second = Message::Came(shell.opened, news());
        drop(shell.act(of_second));
        assert!(matches!(
            shell.studio.as_ref().unwrap().boards.counting.exported,
            Some(crate::audit::Exported::Failed(_))
        ));
    }

    #[test]
    fn shortcuts_work_with_caps_lock_as_well() {
        let pressed = |letter: &str, modifiers| {
            let key = keyboard::Key::Character(letter.into());
            shortcut(keyboard::Event::KeyPressed {
                modified_key: key.clone(),
                key,
                physical_key: keyboard::key::Physical::Unidentified(
                    keyboard::key::NativeCode::Unidentified,
                ),
                location: keyboard::Location::Standard,
                modifiers,
                text: None,
                repeat: false,
            })
        };
        let command = keyboard::Modifiers::COMMAND;
        for letter in ["o", "O"] {
            assert!(matches!(pressed(letter, command), Some(Message::Browse)));
            assert!(pressed(letter, keyboard::Modifiers::empty()).is_none());
        }
        for letter in ["n", "N"] {
            let new = pressed(letter, command);
            assert!(matches!(new, Some(Message::NewFromAnywhere)));
        }
        assert!(matches!(
            pressed(",", command),
            Some(Message::Settings(true))
        ));
    }

    /// Somebody closes a new project while its files are written, and begins with another one.
    #[test]
    fn what_a_closed_wizard_has_made_is_not_for_the_next() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let order = |shell: &mut Shell, name: &str| {
            drop(shell.act(Message::New(Scaffold::Tkl)));
            put(shell, wizard::Message::Name(name.to_owned()));
            drop(shell.act(Message::InNew(wizard::Message::Create)));
            let jobs = shell.jobs().into_iter();
            let mut makes = jobs.filter(|job| matches!(job, wizard::Job::Make(_)));
            makes.next().expect("it is being made")
        };
        let late = order(&mut shell, "Harbour").run();
        let wizard::Message::Made(ordered, Ok(_)) = &late else {
            panic!("{late:?}");
        };
        let failed = wizard::Message::Made(ordered.clone(), Err("no room".to_owned()));
        drop(shell.act(Message::CloseNew));
        let own = order(&mut shell, "Quay");
        for message in [failed, late] {
            drop(shell.act(Message::InNew(message)));
            assert!(shell.studio.is_none());
            let new = new(&shell);
            assert_eq!((&*new.name, &new.refused), ("Quay", &None));
            assert_eq!(new.making, wizard::Making::GoesOn);
        }
        drop(shell.act(Message::InNew(own.run())));
        assert_eq!(shell.studio.as_ref().unwrap().keyset.name, "Quay");
    }

    /// Whoever types a name and presses Enter at once is faster than a look at the disk.
    #[test]
    fn a_project_waits_until_it_is_known_where_it_goes() {
        let orders = |shell: &mut Shell| {
            let mut orders = Vec::new();
            loop {
                let jobs = shell.jobs();
                if jobs.is_empty() {
                    return orders;
                }
                for job in jobs {
                    match job {
                        wizard::Job::Make(order) => orders.push(order),
                        wizard::Job::Site(_) => drop(shell.act(Message::InNew(job.run()))),
                        wizard::Job::Draw(..) => {}
                    }
                }
            }
        };
        let folder = tempfile::tempdir().unwrap();
        let has_git = Command::new("git").arg("--version").output().is_ok();
        let mut shell = started(&folder);
        drop(shell.act(Message::New(Scaffold::Tkl)));
        drop(shell.act(Message::InNew(wizard::Message::Create)));
        assert_eq!(new(&shell).making, wizard::Making::Asked);
        let made = orders(&mut shell);
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].has_git, has_git, "as the window says");

        // What was known is of another folder, and this one is in a repository.
        std::fs::create_dir_all(folder.path().join("repository/.git")).unwrap();
        drop(shell.act(Message::New(Scaffold::Tkl)));
        assert_eq!(orders(&mut shell), []);
        let parent = folder.path().join("repository").display().to_string();
        for message in [
            wizard::Message::Parent(parent),
            wizard::Message::Name("Quay".to_owned()),
            wizard::Message::Create,
        ] {
            drop(shell.act(Message::InNew(message)));
        }
        let made = orders(&mut shell);
        assert_eq!((made.len(), made[0].has_git), (1, false));

        // The place is taken, and nothing is made.
        std::fs::create_dir_all(folder.path().join("keysets/mine/kits")).unwrap();
        drop(shell.act(Message::New(Scaffold::Tkl)));
        for message in [
            wizard::Message::Name("Mine".to_owned()),
            wizard::Message::Create,
        ] {
            drop(shell.act(Message::InNew(message)));
        }
        assert_eq!(orders(&mut shell), []);
        assert_eq!(new(&shell).making, wizard::Making::No);
    }

    /// There is no picture beside it, and what is told and chosen there has another place.
    #[test]
    fn a_narrow_window_says_and_has_all_but_the_pictures() {
        const NARROW: Size = Size::new(900.0, 900.0);
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        click(&mut shell, "Pick Raw Kit Presets");
        assert!(new(&shell).drawn().unwrap().sheet.is_some());
        let told = |shell: &mut Shell, size| {
            let mut ui = window_of(shell, size);
            ui.simulate([iced::Event::Window(window::Event::Focused)]);
            for message in ui.into_messages().collect::<Vec<_>>() {
                drop(shell.act(message));
            }
            for job in shell.jobs() {
                if matches!(job, wizard::Job::Draw(..)) {
                    drop(shell.act(Message::InNew(job.run())));
                }
            }
        };
        told(&mut shell, NARROW);
        let drawn = new(&shell).drawn().unwrap();
        assert!(drawn.sheet.is_none() && drawn.board.is_none());
        for words in ["First Keyboard", "Base"] {
            assert!(is_inside(&shell, NARROW, words), "{words}");
        }
        for preset in [KitPreset::Base, KitPreset::Numpad] {
            drop(shell.act(Message::InNew(wizard::Message::Kit(preset))));
        }
        told(&mut shell, NARROW);
        assert!(is_inside(&shell, NARROW, "Choose a kit to begin with."));
        drop(shell.act(Message::InNew(wizard::Message::Kit(KitPreset::Base))));
        told(&mut shell, WINDOW);
        assert!(new(&shell).drawn().unwrap().sheet.is_some());
    }

    /// The name of a kit and how many keys it has do not lie over each other.
    #[test]
    fn kits_have_room_for_their_words_in_every_window() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        click(&mut shell, "Pick Raw Kit Presets");
        let width_of = |size, words: &str| {
            let mut ui = window_of(&shell, size);
            let found = ui
                .find(words)
                .unwrap_or_else(|_| panic!("{words} at {size:?}"));
            found.bounds()
        };
        let all = [
            ("Base", "126 keys"),
            ("HHKB 60%", "60 keys"),
            ("Numpad", "20 keys"),
            ("ISO conversion", "7 keys"),
            ("Spacebars & Alice", "18 keys"),
            ("40s & Ortho", "43 keys"),
            ("Ergo & Split", "47 keys"),
            ("Extensions", "24 keys"),
        ];
        let widest = all.map(|(name, keys)| {
            [name, keys].map(|words| width_of(Size::new(1440.0, 1600.0), words).width)
        });
        for width in [
            360, 420, 480, 560, 640, 700, 900, 1007, 1008, 1100, 1300_u16,
        ] {
            let size = Size::new(width.into(), 1600.0);
            for ((name, keys), whole) in all.into_iter().zip(widest) {
                let [name_at, keys_at] = [name, keys].map(|words| width_of(size, words));
                let widths = [name_at.width, keys_at.width];
                assert_eq!(widths, whole, "{name} is cut off at {width}");
                let between = keys_at.x - (name_at.x + name_at.width);
                assert!(between >= 6.0, "{between} after {name} at {width}");
            }
        }
    }

    /// Neither the switches nor the buttons are cut off, or lie over each other.
    #[test]
    fn what_is_below_a_new_keyset_has_room_in_every_window() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        let places = |width: f32| {
            let all = [
                "Git repository",
                "Without a first commit",
                "JSON Schema links",
                "Editors complete the files",
                "Cancel",
                "Create & Open Studio",
            ];
            all.map(|words| {
                let mut ui = window_of(&shell, Size::new(width, 900.0));
                ui.find(words).unwrap().bounds()
            })
        };
        let end = |place: iced::Rectangle| place.x + place.width;
        let foot = |place: iced::Rectangle| place.y + place.height;
        let whole = places(1440.0).map(|place| place.width);
        // The dialog has 24 free at either side.
        let limit = crate::views::wizard::ONE_ROW + 48.0;
        for width in [
            360.0,
            400.0,
            480.0,
            560.0,
            640.0,
            limit - 1.0,
            limit,
            limit + 1.0,
            900.0,
            1440.0,
        ] {
            let found = places(width);
            assert_eq!(found.map(|place| place.width), whole, "at {width}");
            let [git, git_hint, schemas, schemas_hint, cancel, create] = found;
            assert!(end(cancel) + 20.0 <= create.x, "at {width}");
            assert!(end(create) <= width - 49.0, "at {width}");
            let ends = if width < limit {
                assert!(foot(git_hint) <= schemas.y, "at {width}");
                assert!(foot(schemas_hint) <= cancel.y, "at {width}");
                [width - 49.0; 2]
            } else {
                assert_eq!(git.y, schemas.y, "at {width}");
                [schemas.x, cancel.x - 9.0].map(|next| next - 28.0)
            };
            // The switch itself is at the right of its words, and 32 wide.
            for ((words, hint), last) in [(git, git_hint), (schemas, schemas_hint)]
                .into_iter()
                .zip(ends)
            {
                let free = last - end(words).max(end(hint));
                assert!(free >= 38.0, "{free} at {width}");
            }
        }
    }

    /// The words give way, as a repository can have any name.
    #[test]
    fn a_long_name_leaves_the_switch_beside_it_whole() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        let limit = crate::views::wizard::ONE_ROW + 48.0;
        for name in [
            "keyboard-projects",
            "a-repository-with-a-name-that-is-longer-than-a-switch",
        ] {
            let parent = folder.path().join(name);
            std::fs::create_dir_all(parent.join(".git")).unwrap();
            put(
                &mut shell,
                wizard::Message::Parent(parent.display().to_string()),
            );
            let hint = format!("Already in that of {name}");
            for width in [360.0, 400.0, limit - 1.0, limit, 1440.0] {
                let size = Size::new(width, 900.0);
                let place = |words: &str| window_of(&shell, size).find(words).unwrap().bounds();
                let last = if width < limit {
                    width - 49.0
                } else {
                    place("JSON Schema links").x - 28.0
                };
                let hint = place(&hint);
                let free = last - hint.x - hint.width;
                assert!(free >= 38.0, "{free} after {name} at {width}");
                assert!(hint.height < 16.0, "it is in one line");
            }
        }
    }

    #[test]
    fn a_new_keyset_can_be_made_in_a_narrow_window() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        let narrow = Size::new(400.0, 480.0);
        for words in [
            "Keyset Name",
            "Git repository",
            "JSON Schema links",
            "Cancel",
        ] {
            assert!(is_inside(&shell, narrow, words), "{words}");
        }
        let before = (new(&shell).wants_git, new(&shell).has_schemas);
        for words in ["Git repository", "JSON Schema links"] {
            let mut ui = window_of(&shell, narrow);
            ui.click(words).unwrap();
            for message in ui.into_messages().collect::<Vec<_>>() {
                drop(shell.act(message));
            }
        }
        let after = (new(&shell).wants_git, new(&shell).has_schemas);
        assert_eq!(after, (!before.0, !before.1));
    }

    /// Half of a small screen, and a large one at 130%.
    #[test]
    fn what_is_over_everything_fits_into_every_window() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        drop(shell.open(&made(&folder, "Mine")));
        let export = app::Message::InRender(render::Message::OpenExport);
        drop(shell.act(Message::Studio(export)));
        let sizes = [
            (1440.0, 900.0),
            (1107.0, 692.0),
            (738.0, 480.0),
            (560.0, 400.0),
        ];
        for (width, height) in sizes {
            let size = Size::new(width, height);
            for words in [
                "Export",
                "What there is to make, and files for other programs.",
                "Close",
            ] {
                assert!(is_inside(&shell, size, words), "{words} at {size:?}");
            }
        }
        drop(shell.act(Message::Settings(true)));
        for (width, height) in sizes {
            let size = Size::new(width, height);
            for words in ["Theme", "Done"] {
                assert!(is_inside(&shell, size, words), "{words} at {size:?}");
            }
        }
        // One that is out of sight can have no size.
        drop(window_of(&shell, Size::new(1.0, 1.0)));
    }

    #[test]
    fn settings_that_cannot_be_saved_say_so_wherever_somebody_is() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = made(&folder, "Mine");
        // Where the folder for them would be is a file.
        std::fs::write(folder.path().join("config"), "").unwrap();
        let why = "the settings cannot be saved";
        drop(shell.open(&project));
        let refused = shell.studio.as_ref().unwrap().refused.as_ref();
        assert!(refused.is_some_and(|said| said.contains(why)));
        shell.studio.as_mut().unwrap().refused = None;
        drop(shell.act(Message::Settings(true)));
        drop(shell.act(Message::Theme(ThemeMode::Light)));
        let said = shell.unsaved.clone().expect("it is known");
        assert!(window(&shell).find(said.as_str()).is_ok());
        assert_eq!(
            shell.studio.as_ref().unwrap().refused,
            None,
            "once is enough"
        );
        drop(shell.act(Message::Settings(false)));
        drop(shell.act(Message::Projects));
        assert!(
            window(&shell).find(said.as_str()).is_ok(),
            "also on the first screen"
        );

        std::fs::remove_file(folder.path().join("config")).unwrap();
        drop(shell.act(Message::Theme(ThemeMode::Dark)));
        assert_eq!(shell.unsaved, None);
    }

    #[test]
    fn board_first_wizard_deduplicates_across_keyboards_and_supports_grouping() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        assert_eq!(
            new(&shell).start.mode,
            fusio_studio::scaffold::StartMode::BoardFirst
        );
        // Add 65% ANSI, HHKB, and Alice on top of TKL — zero duplicate alphas!
        click(&mut shell, "65% ANSI");
        click(&mut shell, "HHKB");
        click(&mut shell, "Alice / Arisu");
        let drawn = new(&shell).drawn().unwrap();
        assert!(drawn.outlook.deduped_count > 100);
        let alpha_a = drawn
            .outlook
            .keyset
            .keys()
            .filter(|(_, k)| k.legend == "A")
            .count();
        assert_eq!(alpha_a, 1, "alphas are never duplicated across boards");
        assert_eq!(drawn.outlook.keyset.kits.len(), 1, "One Base Kit default");
        let selected_sum: usize = new(&shell)
            .start
            .boards
            .iter()
            .filter_map(|b| drawn.outlook.board_deltas.get(b))
            .sum();
        assert_eq!(
            selected_sum,
            drawn.outlook.keyset.keys().count(),
            "per-board delta counts must sum strictly to total unique caps"
        );
        picture(&shell, "wizard-board-first.png");

        // Switch grouping to Base + add-on kits.
        put(
            &mut shell,
            wizard::Message::Grouping(fusio_studio::scaffold::KitGrouping::BasePlusAddons),
        );
        let split_drawn = new(&shell).drawn().unwrap();
        assert!(
            split_drawn.outlook.keyset.kits.len() > 1,
            "add-on kits split out cleanly"
        );
        put(
            &mut shell,
            wizard::Message::Name("Harbour Multi".to_owned()),
        );
        click(&mut shell, "Create & Open Studio");
        let studio = shell.studio.as_ref().expect("project opened");
        assert_eq!(studio.compiled.errors, []);
        assert_eq!(studio.keyset.placements.len(), 4);
    }
}
