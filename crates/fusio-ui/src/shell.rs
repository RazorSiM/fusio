//! The window itself: the first screen or a project, and the settings over either.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
use crate::hub::{Hub, Look, Seen, Toolchain};
use crate::import::{self, Source};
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
    /// The same with the usual ones, from wherever somebody is.
    NewFromAnywhere,
    InNew(wizard::Message),
    CloseNew,

    /// Open the project that was open last, and take something into it.
    ImportInto(Source),
    Settings(bool),
    /// Close what is open over everything else.
    Leave,
    Theme(ThemeMode),
    UiScale(f32),
    Snap(Option<f64>),
    /// The path of Blender is typed.
    Blender(String),
    /// Nothing was typed there for a while since this was counted.
    Rest(u64),
    Renderer(Renderer),
    /// See a page of the documentation.
    Documentation,

    /// So many pixels of the screen are one of the window at its usual size.
    Scaled(f32),
    /// Somebody comes back to the window.
    Focused,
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
    pub settings: bool,
    /// The path of Blender as it is typed.
    pub blender: String,
    /// Counts what is typed there.
    typed: u64,
    /// Whether the system's window for folders is open.
    is_asking: bool,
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
            settings: false,
            blender: blender
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            typed: 0,
            is_asking: false,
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
        new.map(|new| new.jobs(scale, &mut self.hub.designs))
            .unwrap_or_default()
    }

    fn act(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Studio(message) => {
                let studio = self.studio.as_mut();
                return studio.map_or_else(Task::none, |studio| {
                    studio.update(message).map(Message::Studio)
                });
            }
            Message::Projects => return self.close_project(),
            Message::Open(folder) => return self.open(&folder),
            Message::Dropped(path) => {
                // A folder or its keyset.json is a project. Other files are for the one that is open.
                let is_project = path.is_dir() || path.file_name() == Some(KEYSET_FILE.as_ref());
                return match &mut self.studio {
                    Some(studio) if !is_project => {
                        let dropped = app::Message::Dropped(path);
                        studio.update(dropped).map(Message::Studio)
                    }
                    _ => self.open(&path),
                };
            }
            Message::Browse => return self.pick("Open a keyset project", None, Message::Open),
            Message::Asked(chosen) => {
                self.is_asking = false;
                return chosen.map_or_else(Task::none, |message| self.act(*message));
            }
            // Another Blender was asked for since.
            Message::Saw(Seen::Tools(tools)) if tools.asked != self.config.blender => {}
            Message::Saw(seen) => self.hub.saw(seen),
            Message::InNew(message) => return self.in_new(message),
            Message::ImportInto(source) => return self.import_into(source),
            // What is over everything has to be done with first.
            Message::NewFromAnywhere if self.settings || self.hub.new.is_some() => {}
            Message::NewFromAnywhere => {
                let closed = self.close_project();
                if self.studio.is_none() {
                    return Task::batch([closed, self.act(Message::New(Scaffold::Tkl))]);
                }
                return closed;
            }
            Message::New(scaffold) => {
                self.hub.refused = None;
                let parent = self.config.projects_folder();
                self.hub.new = Some(Wizard::new(scaffold.start(), &parent));
                // Whoever makes a keyset names it first.
                return operation::focus(views::wizard::NAME)
                    .chain(operation::select_all(views::wizard::NAME));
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
            Message::Rest(typed) if typed == self.typed => return self.use_blender(),
            Message::Settings(is_open) => {
                self.settings = is_open;
                // Whoever opened a project at once has not seen the first screen, which looks.
                return if is_open && self.hub.tools.blender.is_none() {
                    self.look_for_tools()
                } else {
                    self.use_blender()
                };
            }
            Message::Leave if self.settings => {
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
                drop(self.use_blender());
                return if self.leave() {
                    window::close(window)
                } else {
                    Task::none()
                };
            }
            Message::Renderer(renderer) => {
                self.config.renderer = renderer;
                self.remember();
                return self.tell_of_renderer();
            }
            Message::Focused => {
                let look = app::Message::InRender(render::Message::Look);
                let studio = self.studio.as_mut();
                return studio.map_or_else(Task::none, |studio| {
                    studio.update(look).map(Message::Studio)
                });
            }
            Message::Documentation => show("https://fusio.raz.wtf"),
            message => self.change(message),
        }
        Task::none()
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
            Message::Leave | Message::CloseNew => self.hub.new = None,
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
        if let Some(Err(error)) = saved {
            self.hub.refused = Some(format!("the settings cannot be saved: {error}"));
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
        self.remember();
        Task::batch([self.look_for_tools(), self.tell_of_renderer()])
    }

    /// Let the project know what renders its pictures.
    fn tell_of_renderer(&mut self) -> Task<Message> {
        let Some(studio) = &mut self.studio else {
            return Task::none();
        };
        studio.render.blender.clone_from(&self.config.blender);
        let renderer = render::Message::Renderer(self.config.renderer);
        let renderer = studio.update(app::Message::InRender(renderer));
        renderer.map(Message::Studio)
    }

    /// So many pixels of the screen are one of the window.
    pub fn scale(&self) -> f32 {
        self.screen_scale * self.config.ui_scale
    }

    fn scaled(&mut self) -> Task<Message> {
        let scale = self.scale();
        let studio = self.studio.as_mut();
        studio.map_or_else(Task::none, |studio| {
            studio
                .update(app::Message::Scaled(scale))
                .map(Message::Studio)
        })
    }

    /// Open a project. One that is open already is left first, with everything saved.
    pub fn open(&mut self, project: &Path) -> Task<Message> {
        if !self.leave() {
            return Task::none();
        }
        match Studio::open(project, self.tokens) {
            Ok(mut studio) => {
                studio.snap = self.config.snap;
                if let Some(sessions) = &self.sessions {
                    let session = Session::load(sessions, studio.project.folder());
                    studio.resume(session);
                }
                self.config.opened(studio.project.folder());
                self.hub.designs = None;
                self.studio = Some(Box::new(studio));
                self.remember();
                Task::batch([self.scaled(), self.tell_of_renderer()])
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

    /// The project that was open last and is still there, and its name.
    pub fn latest(&self) -> Option<(&Path, &str)> {
        let mut projects = self.config.recent.iter();
        projects.find_map(|recent| {
            let card = self.hub.cards.get(&recent.folder)?.as_ref()?;
            Some((&*recent.folder, &*card.name))
        })
    }

    fn import_into(&mut self, source: Source) -> Task<Message> {
        let Some(folder) = self.latest().map(|(folder, _)| folder.to_owned()) else {
            return Task::none();
        };
        let opened = self.open(&folder);
        let studio = self.studio.as_mut();
        let asked = studio.map_or_else(Task::none, |studio| {
            let open = app::Message::InImport(import::Message::OpenOn(source));
            studio.update(open).map(Message::Studio)
        });
        Task::batch([opened, asked])
    }

    /// Something happened to the new project that is put together.
    fn in_new(&mut self, message: wizard::Message) -> Task<Message> {
        if let wizard::Message::Counted(_, Some((designs, _))) = &message
            && self.studio.is_none()
        {
            // The next one needs them as well, also if this one is closed by now.
            self.hub.designs = Some(designs.clone());
        }
        let Some(new) = &mut self.hub.new else {
            return Task::none();
        };
        if matches!(message, wizard::Message::Browse) {
            let from = full(&new.parent);
            let chosen = |folder| Message::InNew(wizard::Message::Chosen(folder));
            return self.pick("Where the new project goes", Some(&from), chosen);
        }
        if let wizard::Message::Made(Ok(made)) = &message {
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

    /// Let somebody choose a folder, with the system's own dialog. There is one at a time.
    fn pick(
        &mut self,
        title: &str,
        from: Option<&Path>,
        chosen: impl Fn(PathBuf) -> Message + Send + 'static,
    ) -> Task<Message> {
        if std::mem::replace(&mut self.is_asking, true) {
            return Task::none();
        }
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
        // It may still have to be made.
        let there = from.iter().flat_map(|folder| folder.ancestors());
        if let Some(from) = there.into_iter().find(|folder| folder.is_dir()) {
            dialog = dialog.set_directory(from);
        }
        Task::perform(dialog.pick_folder(), move |folder| {
            Message::Asked(folder.map(|folder| Box::new(chosen(folder.path().to_owned()))))
        })
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen_with(|event, _, _| match event {
            event if app::is_escape(&event) => Some(Message::Leave),
            iced::Event::Window(window::Event::Rescaled(scale)) => Some(Message::Scaled(scale)),
            // Somebody may have edited a file elsewhere.
            iced::Event::Window(window::Event::Focused) => Some(Message::Focused),
            iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
            _ => None,
        });
        let shortcuts = keyboard::listen().filter_map(shortcut);
        let studio = self.studio.as_ref();
        let studio = studio.map_or_else(Subscription::none, |studio| {
            app::subscription(studio, self.settings).map(Message::Studio)
        });
        let close = window::close_requests().map(Message::Close);
        Subscription::batch([events, shortcuts, studio, close])
    }
}

fn shortcut(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    match key.as_ref() {
        keyboard::Key::Character(",") if modifiers.command() => Some(Message::Settings(true)),
        keyboard::Key::Character("o") if modifiers.command() => Some(Message::Browse),
        keyboard::Key::Character("n") if modifiers.command() => Some(Message::NewFromAnywhere),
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
    use fusio_core::kit::templates::KitPreset;
    use fusio_core::layout::ExampleBoard;
    use fusio_core::profile::ProfileId;
    use fusio_core::qmk::archive::Archive;
    use fusio_core::surface::legends::{ModifierForm, Script};
    use fusio_studio::reach::Designs;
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
                let news = match job {
                    // Which keyboards are on this computer has nothing to do with a test.
                    wizard::Job::Count(keyset, _) => wizard::Message::Counted(keyset, None),
                    job => job.run(),
                };
                drop(shell.act(Message::InNew(news)));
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
    fn an_import_from_the_first_screen_goes_into_the_latest_project() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        picture(&shell, "hub-without-projects.png");
        click(&mut shell, "Import QMK Keyboard");
        assert!(shell.studio.is_none(), "there is none");
        click(&mut shell, "New Keyset Project");
        put(&mut shell, wizard::Message::Name("Harbour".to_owned()));
        put(&mut shell, wizard::Message::Create);
        send(&mut shell, Message::Projects);
        look(&mut shell);
        click(&mut shell, "Into Harbour");
        let studio = shell.studio.as_ref().expect("it is open");
        assert_eq!(studio.keyset.name, "Harbour");
        assert!(studio.import.is_open);
        assert_eq!(studio.import.source, Source::Kle);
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
            let caps = |shell: &Shell| new(shell).start.caps();
            assert_eq!(caps(&shell), 87 + 17);
            click(&mut shell, "Numpad");
            click(&mut shell, "Alice extras");
            for words in ["SA", "Peat & Bone"] {
                click(&mut shell, words);
            }
            assert_eq!(caps(&shell), 87 + 16, "an Alice has one key more in SA");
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
            click(&mut shell, "Alice extras");
            let keyboard = new(&shell).drawn().unwrap().outlook.keyboard;
            assert_eq!(keyboard, Some(ExampleBoard::TklAnsi));
            click(&mut shell, "Alice extras");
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
        let keys = "{\"x\": 0, \"y\": 0}, ".repeat(39);
        let board = format!(
            "{{\"layouts\": {{\"LAYOUT\": {{\"layout\": [{keys}{{\"x\": 1, \"y\": 0}}]}}}}}}"
        );
        let file = (
            "keyboards/maker/board/keyboard.json".to_owned(),
            board.into_bytes(),
        );
        let archive = Arc::new(Archive::from_files("0123abc", "2026-12-21", [file]));
        shell.hub.designs = Designs::new(archive, ProfileId::Cherry.into());
        let mut ui = window(&shell);
        ui.simulate([iced::Event::Window(window::Event::Focused)]);
        for message in ui.into_messages().collect::<Vec<_>>() {
            drop(shell.act(message));
        }
        let mut counted = Vec::new();
        for preset in [None, Some(KitPreset::Alice)] {
            if let Some(preset) = preset {
                drop(shell.act(Message::InNew(wizard::Message::Kit(preset))));
            }
            loop {
                let jobs = shell.jobs();
                if jobs.is_empty() {
                    break;
                }
                for job in jobs {
                    if let wizard::Job::Count(keyset, designs) = &job {
                        assert!(designs.is_some(), "they are read only once");
                        counted.push(keyset.kits.len());
                    }
                    drop(shell.act(Message::InNew(job.run())));
                }
            }
            assert!(
                new(&shell)
                    .reach()
                    .is_some_and(|(_, is_current)| is_current)
            );
        }
        assert_eq!(counted, [2, 3], "once for each choice of kits");
        drop(shell.act(Message::CloseNew));
        assert!(shell.hub.designs.is_some());
        drop(shell.open(&made(&folder, "Mine")));
        assert!(shell.hub.designs.is_none());
    }

    /// There is no picture there, and everything else is as in a wide one.
    #[test]
    fn in_a_narrow_window_all_is_known_but_no_picture() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        drop(shell.act(Message::New(Scaffold::Tkl)));
        let mut counts = 0;
        let mut go_on = |shell: &mut Shell| {
            loop {
                let jobs = shell.jobs();
                if jobs.is_empty() {
                    return;
                }
                for job in jobs {
                    counts += usize::from(matches!(job, wizard::Job::Count(..)));
                    let news = match job {
                        wizard::Job::Count(keyset, _) => wizard::Message::Counted(keyset, None),
                        job => job.run(),
                    };
                    drop(shell.act(Message::InNew(news)));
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
        assert_eq!(counts, 1);
    }

    #[test]
    fn nothing_is_made_of_no_kits_or_no_name() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        click(&mut shell, "New Keyset Project");
        click(&mut shell, "TKL base");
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

    /// In a window that is this high.
    fn low_window(shell: &Shell, height: f32) -> Simulator<'_, Message> {
        let settings = Settings {
            fonts: FONTS.map(Into::into).to_vec(),
            default_font: SANS,
            ..Settings::default()
        };
        Simulator::with_size(settings, Size::new(1100.0, height), shell.view())
    }

    #[test]
    fn a_low_window_has_everything_in_reach() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let is_inside = |shell: &Shell, words: &str| {
            let bounds = low_window(shell, 480.0).find(words).unwrap().bounds();
            bounds.y >= 0.0 && bounds.y + bounds.height <= 480.0 && bounds.height > 0.0
        };
        assert!(is_inside(&shell, "LOCAL TOOLCHAIN"));
        assert!(is_inside(&shell, "QMK Snapshot"));
        drop(shell.open(&made(&folder, "Mine")));
        let keyset = Arc::clone(&shell.studio.as_ref().unwrap().keyset);
        let colour = keyset.palette.names().next().unwrap();
        for message in [
            app::Message::OpenColour(colour.to_owned()),
            app::Message::OpenStyle(keyset.styles[0].name.clone()),
            app::Message::Open(Panel::Presets),
            app::Message::Open(Panel::Problems(Shelf::All)),
        ] {
            let last = match &message {
                app::Message::OpenColour(_) | app::Message::OpenStyle(_) => "Done",
                app::Message::Open(Panel::Presets) => {
                    "They are Cherry caps, in the keyset's own styles."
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
                qmk: None,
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
        assert!(shell.studio.is_some() && !shell.is_asking);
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
                    && matches!(message, Message::Studio(app::Message::Drawn(_)))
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
}
