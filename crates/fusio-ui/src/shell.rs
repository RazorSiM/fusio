//! The window itself: the first screen or a project, and the settings over either.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_studio::config::{Config, Renderer, ThemeMode};
use fusio_studio::scaffold::{Made, Scaffold, full};
use iced::keyboard;
use iced::widget::operation;
use iced::{Element, Size, Subscription, Task, window};

use crate::app::{self, Studio, beside};
use crate::hub::{Hub, Seen};
use crate::import::{self, Source};
use crate::render;
use crate::theme::{DARK, FONTS, LIGHT, SANS, Tokens};
use crate::views;
use crate::wizard::{self, Wizard};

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
    /// Nobody chose a folder.
    Nothing,
    Forget(PathBuf),
    Filter(String),
    Saw(Seen),

    /// Put a new project together, beginning with these choices.
    New(Scaffold),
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
            Message::Browse => return pick("Open a keyset project", None, Message::Open),
            Message::Saw(seen) => self.hub.saw(seen),
            Message::InNew(message) => return self.in_new(message),
            Message::ImportInto(source) => return self.import_into(source),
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
            Message::Forget(folder) => {
                self.config.forget(&folder);
                self.remember();
            }
            Message::Filter(filter) => self.hub.filter = filter,
            Message::Settings(open) => self.settings = open,
            Message::Leave if self.settings => self.settings = false,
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

    pub fn open(&mut self, project: &Path) -> Task<Message> {
        match Studio::open(project, self.tokens) {
            Ok(mut studio) => {
                studio.snap = self.config.snap;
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
            return pick("Where the new project goes", Some(&from), chosen);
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
        let task = self.open(&made.folder);
        if let (Some(why), Some(studio)) = (&made.without_git, &mut self.studio) {
            studio.refused = Some(format!(
                "Everything is there but a Git repository, which could not be made: {why}"
            ));
        }
        task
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
        _ => None,
    }
}

/// Let somebody choose a folder, with the system's own dialog.
fn pick(
    title: &str,
    from: Option<&Path>,
    chosen: impl Fn(PathBuf) -> Message + Send + 'static,
) -> Task<Message> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
    // It may still have to be made.
    let there = from.iter().flat_map(|folder| folder.ancestors());
    if let Some(from) = there.into_iter().find(|folder| folder.is_dir()) {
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
    use fusio_core::kit::templates::KitPreset;
    use fusio_core::layout::ExampleBoard;
    use fusio_core::profile::ProfileId;
    use fusio_core::qmk::archive::Archive;
    use fusio_core::surface::legends::{ModifierForm, Script};
    use fusio_studio::reach::Designs;
    use fusio_studio::scaffold::Order;
    use std::sync::Arc;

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
        Shell::new(config, Some(file))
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
        let order = Order {
            name: "Mine".to_owned(),
            parent: folder.path().to_owned(),
            start: Scaffold::Tkl.start(),
            has_git: false,
            has_schemas: false,
        };
        drop(shell.open(&order.make().unwrap().folder));
        assert!(shell.hub.designs.is_none());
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

    #[test]
    fn settings_count_at_once_and_stay() {
        let folder = tempfile::tempdir().unwrap();
        let mut shell = started(&folder);
        let order = Order {
            name: "Mine".to_owned(),
            parent: folder.path().to_owned(),
            start: Scaffold::Tkl.start(),
            has_git: false,
            has_schemas: false,
        };
        let project = order.make().unwrap().folder;
        drop(shell.open(&project));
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
