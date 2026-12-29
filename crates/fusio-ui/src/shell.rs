//! The window itself: the first screen or a project, and the settings over either.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_studio::config::{Config, Renderer, ThemeMode};
use fusio_studio::scaffold::Scaffold;
use iced::keyboard;
use iced::{Element, Size, Subscription, Task, window};

use crate::app::{self, Studio, beside};
use crate::hub::{Hub, New, Seen};
use crate::render;
use crate::theme::{DARK, FONTS, LIGHT, SANS, Tokens};
use crate::views;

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
    /// Ask for the folder that new projects go into.
    BrowseParent,
    Parent(PathBuf),
    /// Nobody chose a folder.
    Nothing,
    Forget(PathBuf),
    Filter(String),
    Saw(Seen),

    /// Say what a new project is to be.
    New(Scaffold),
    NewName(String),
    NewParent(String),
    Create,
    CloseNew,

    Settings(bool),
    Theme(ThemeMode),
    UiScale(f32),
    Snap(Option<f64>),
    Blender(String),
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
    pub tokens: &'static Tokens,
    pub hub: Hub,
    pub studio: Option<Box<Studio>>,
    pub settings: bool,
    /// The path of Blender as it is typed.
    pub blender: String,
    screen_scale: f32,
}

/// Open the window, with a project or the first screen.
pub fn run(shell: Shell) -> iced::Result {
    let shell = std::cell::Cell::new(Some(shell));
    let boot = move || {
        let mut shell = shell.take().expect("a window opens once");
        let scale = window::latest().and_then(window::scale_factor);
        let looks = if shell.studio.is_none() {
            shell.look()
        } else {
            Task::none()
        };
        (shell, Task::batch([scale.map(Message::Scaled), looks]))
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
    pub fn new(config: Config, file: Option<PathBuf>) -> Self {
        let blender = config.blender.as_ref();
        Self {
            tokens: tokens(config.theme),
            hub: Hub::default(),
            studio: None,
            settings: false,
            blender: blender
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            screen_scale: 1.0,
            config,
            file,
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
            Message::Browse => return pick("Open a keyset project", None, Message::Open),
            Message::BrowseParent => {
                let from = self.hub.new.as_ref().map(|new| PathBuf::from(&new.parent));
                return pick("Where the new project goes", from, Message::Parent);
            }
            Message::Saw(seen) => self.hub.saw(seen),
            Message::Create => return self.create(),
            Message::Blender(path) => {
                self.blender = path;
                let path = self.blender.trim();
                self.config.blender = (!path.is_empty()).then(|| path.into());
                self.remember();
                let look = crate::hub::Look::ForTools(self.config.blender.clone());
                let look = beside(move || Message::Saw(look.run()));
                return Task::batch([look, self.tell_of_renderer()]);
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
                let can_close = self.studio.as_mut().is_none_or(|studio| studio.finish());
                return if can_close {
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
            Message::Parent(folder) => {
                if let Some(new) = &mut self.hub.new {
                    new.parent = folder.display().to_string();
                }
            }
            Message::Forget(folder) => {
                self.config.forget(&folder);
                self.remember();
            }
            Message::Filter(filter) => self.hub.filter = filter,
            Message::New(scaffold) => {
                let (name, parent) = match self.hub.new.take() {
                    Some(new) => (new.name, new.parent),
                    None => (
                        "My keyset".to_owned(),
                        self.config.projects_folder().display().to_string(),
                    ),
                };
                self.hub.refused = None;
                self.hub.new = Some(New {
                    name,
                    parent,
                    scaffold,
                });
            }
            Message::NewName(name) => {
                if let Some(new) = &mut self.hub.new {
                    new.name = name;
                }
            }
            Message::NewParent(parent) => {
                if let Some(new) = &mut self.hub.new {
                    new.parent = parent;
                }
            }
            Message::CloseNew => self.hub.new = None,
            Message::Settings(open) => self.settings = open,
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

    fn scaled(&mut self) -> Task<Message> {
        let scale = self.screen_scale * self.config.ui_scale;
        let studio = self.studio.as_mut();
        studio.map_or_else(Task::none, |studio| {
            studio
                .update(app::Message::Scaled(scale))
                .map(Message::Studio)
        })
    }

    pub fn open(&mut self, project: &Path) -> Task<Message> {
        match Studio::open(project, self.tokens) {
            Ok(mut studio) => {
                studio.snap = self.config.snap;
                self.config.opened(studio.project.folder());
                self.studio = Some(Box::new(studio));
                self.remember();
                Task::batch([self.scaled(), self.tell_of_renderer()])
            }
            Err(problems) => {
                let why = problems
                    .first()
                    .map(ToString::to_string)
                    .unwrap_or_default();
                self.hub.refused = Some(why);
                Task::none()
            }
        }
    }

    fn close_project(&mut self) -> Task<Message> {
        if self.studio.as_mut().is_some_and(|studio| !studio.finish()) {
            return Task::none();
        }
        self.studio = None;
        self.look()
    }

    fn create(&mut self) -> Task<Message> {
        let Some(new) = self.hub.new.clone() else {
            return Task::none();
        };
        let parent = PathBuf::from(new.parent.trim());
        if !parent.is_absolute() {
            self.hub.refused =
                Some("a new project needs a folder to go into, from the root on".to_owned());
            return Task::none();
        }
        match new.scaffold.create(&new.name, &parent) {
            Ok(folder) => {
                self.config.projects = Some(parent);
                self.hub.new = None;
                self.hub.refused = None;
                self.open(&folder)
            }
            Err(error) => {
                self.hub.refused = Some(error.to_string());
                Task::none()
            }
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(window::Event::Rescaled(scale)) => Some(Message::Scaled(scale)),
            // Somebody may have edited a file elsewhere.
            iced::Event::Window(window::Event::Focused) => Some(Message::Focused),
            iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
            _ => None,
        });
        let shortcuts = keyboard::listen().filter_map(shortcut);
        let studio = self.studio.as_ref().filter(|_| !self.settings);
        let studio = studio.map_or_else(Subscription::none, |studio| {
            app::subscription(studio).map(Message::Studio)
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
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Message::Settings(false)),
        _ => None,
    }
}

/// Let somebody choose a folder, with the system's own dialog.
fn pick(title: &str, from: Option<PathBuf>, chosen: fn(PathBuf) -> Message) -> Task<Message> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
    if let Some(from) = from.filter(|folder| folder.is_dir()) {
        dialog = dialog.set_directory(from);
    }
    Task::perform(dialog.pick_folder(), move |folder| {
        folder.map_or(Message::Nothing, |folder| chosen(folder.path().to_owned()))
    })
}

/// Open a page with whatever the system opens pages with.
fn show(page: &str) {
    let mut program = if cfg!(windows) {
        let mut program = Command::new("cmd");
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
    use iced::Settings;
    use iced_test::Simulator;
    use tempfile::TempDir;

    use super::*;
    use crate::hub::Look;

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

    /// Click something by its words.
    fn click(shell: &mut Shell, words: &str) {
        let mut ui = window(shell);
        ui.click(words).unwrap();
        for message in ui.into_messages().collect::<Vec<_>>() {
            drop(shell.update(message));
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
        Shell::new(config, Some(file))
    }

    #[test]
    fn a_new_project_opens_and_is_there_next_time() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        picture(&shell, "hub-empty.png");
        click(&mut shell, "New Keyset Project");
        drop(shell.update(Message::NewName("Harbour".to_owned())));
        // The words are on the first screen as well.
        drop(shell.update(Message::New(Scaffold::Forty)));
        assert_eq!(
            shell.hub.new.as_ref().unwrap().name,
            "Harbour",
            "it stays with another start"
        );
        picture(&shell, "hub-new.png");
        click(&mut shell, "Create");
        let studio = shell.studio.as_ref().expect("it is open");
        assert_eq!(studio.keyset.name, "Harbour");
        assert_eq!(studio.compiled.errors, []);
        drop(shell.update(Message::Projects));
        assert!(shell.studio.is_none());

        // There is one of that name now.
        click(&mut shell, "New Keyset Project");
        drop(shell.update(Message::NewName("Harbour".to_owned())));
        click(&mut shell, "Create");
        assert!(shell.studio.is_none() && shell.hub.new.is_some());
        assert!(
            shell
                .hub
                .refused
                .as_ref()
                .is_some_and(|why| why.contains("already"))
        );
        click(&mut shell, "Cancel");

        for scaffold in [Scaffold::Tkl, Scaffold::Sa, Scaffold::Alice] {
            drop(shell.update(Message::New(scaffold)));
            drop(shell.update(Message::NewName(format!("My {scaffold:?}"))));
            drop(shell.update(Message::Create));
            drop(shell.update(Message::Projects));
        }
        let mut again = started(&folder);
        assert_eq!(again.config.recent.len(), 4);
        look(&mut again);
        picture(&again, "hub.png");
        drop(again.update(Message::Filter("harb".to_owned())));
        assert_eq!(again.hub.shown(&again.config).count(), 1);
        click(&mut again, "Harbour");
        assert_eq!(again.studio.as_ref().unwrap().keyset.name, "Harbour");
    }

    #[test]
    fn a_project_that_is_gone_can_be_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let gone = folder.path().join("gone");
        shell.config.opened(&gone);
        look(&mut shell);
        drop(shell.update(Message::Open(gone)));
        assert!(shell.studio.is_none() && shell.hub.refused.is_some());
        click(&mut shell, "Forget it");
        assert_eq!(shell.config.recent, []);
        assert_eq!(Config::load(shell.file.as_ref().unwrap()).recent, []);
    }

    #[test]
    fn settings_count_at_once_and_stay() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let project = Scaffold::Tkl.create("Mine", folder.path()).unwrap();
        drop(shell.open(&project));
        drop(shell.update(Message::Settings(true)));
        picture(&shell, "settings.png");
        for words in ["Light", "115%", "0.125u"] {
            click(&mut shell, words);
        }
        drop(shell.update(Message::Blender("/no/such/blender".to_owned())));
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
