//! What the window knows, and what happens in it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use fusio_core::kit::footprint::{Footprint, Spare, each_overlap};
use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::kit::{Key, Kit};
use fusio_core::schema::KeyEntry;
use fusio_core::{Diagnostic, FusioError};
use fusio_studio::compiled::{Compiled, Looks};
use fusio_studio::edit::{Edit, KeyRef};
use fusio_studio::project::{Project, Reloaded};
use fusio_studio::spatial::{self, KeyAt};
use fusio_studio::watch::{Change, watch};
use iced::futures::Stream;
use iced::keyboard::{self, key::Named};
use iced::widget::canvas;
use iced::{Element, Size, Subscription, Task, window};
use kurbo::{Rect, Vec2};

use crate::canvas::camera::Camera;
use crate::jobs::{Board, Done, Job, Sheet};
use crate::theme::{FONTS, SANS, Tokens};
use crate::views;

/// How far apart the lines of the grid are that keys stop on, in units.
pub const GRID: f64 = 0.25;

/// How long nothing has to change before it is saved.
const PAUSE: Duration = Duration::from_millis(250);

/// A millimetre of a cap in units.
pub const UNIT_MM: f64 = 19.05;

#[derive(Debug, Clone)]
pub enum Message {
    /// Show the sheet, the keyboard, or both.
    Show(Shown),
    /// The kit sheet's part of the window has this size.
    SheetSized(Size),
    BoardSized(Size),
    /// The kit sheet was zoomed or moved.
    Look(Camera),
    /// See all of the kit sheet.
    Fit,
    /// See a kit, and work on it.
    ShowKit(usize),
    Select(Vec<KeyAt>),
    /// Move the selected keys by so much from where they were when this began, in units.
    Drag(Vec2),
    /// Leave them there.
    Drop,
    /// Change something, as one step.
    Edit(Edit),
    SelectAll,
    /// Copies of the selected keys, beside them.
    Duplicate,
    Delete,
    /// Move the selected keys by a step of the grid.
    Nudge([f64; 2]),
    Undo,
    Redo,
    /// Write what has changed, if nothing has changed since this was asked for.
    Save(u64),
    /// Others have changed something on disk.
    Follow(Change),
    /// Somebody closes the window.
    Close(window::Id),
    Drawn(Done),
    /// So many pixels of the screen are one of the window.
    Scaled(f32),
}

/// What the middle of the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Split,
    Sheet,
    Keyboard,
}

pub struct Studio {
    pub tokens: &'static Tokens,
    pub project: Project,
    /// Counts what is asked to be saved.
    changes: u64,
    /// Why something could not be saved.
    pub unsaved: Option<String>,
    /// Counts how often fonts, icons and novelties may have changed.
    assets: u64,
    /// What the files come to.
    pub compiled: Compiled,
    /// The keyset to show: the last one that could be loaded.
    pub keyset: Arc<Keyset>,
    looks: Arc<Looks>,
    pub shown: Shown,
    /// In their order on the sheet, each once.
    pub selected: Vec<KeyAt>,
    /// The kit that is worked on.
    pub kit: usize,
    /// The keys that lie on another one.
    pub overlapping: BTreeSet<KeyAt>,
    /// What was not possible, until something else is done.
    pub refused: Option<String>,
    /// What somebody else did, until something is done here.
    pub news: Option<String>,

    /// How the sheet is looked at. `None` until it is known how large it is on the screen.
    pub camera: Option<Camera>,
    /// Whether that is the usual way, which goes on when the window changes its size.
    fitted: bool,
    pub scale: f32,
    sheet_size: Size,
    board_size: Size,
    pub sheet: Option<Arc<Sheet>>,
    pub board: Option<Arc<Board>>,
    drawing_sheet: bool,
    drawing_board: bool,
    pub failed: Option<String>,
    /// The caps on the sheet, until one of them moves.
    pub caps: canvas::Cache,
}

/// Open the window.
pub fn run(studio: Studio) -> iced::Result {
    let studio = std::cell::Cell::new(Some(studio));
    let boot = move || {
        let studio = studio.take().expect("a window opens once");
        let scale = window::latest().and_then(window::scale_factor);
        (studio, scale.map(Message::Scaled))
    };
    let mut app = iced::application(boot, Studio::update, Studio::view)
        .title(|studio: &Studio| format!("{} · Fusio Studio", studio.keyset.name))
        .theme(|studio: &Studio| studio.tokens.theme())
        .subscription(subscription)
        .default_font(SANS)
        .antialiasing(true)
        .exit_on_close_request(false)
        .window_size(Size::new(1440.0, 900.0));
    for font in FONTS {
        app = app.font(font);
    }
    app.run()
}

impl Studio {
    /// Open a project. If there is nothing to show of it, what is wrong with it.
    pub fn open(project: &Path, tokens: &'static Tokens) -> Result<Self, Vec<Diagnostic>> {
        let project = Project::open(project);
        let compiled = project.compile();
        let failed = |error: FusioError| vec![Diagnostic::new("", "", "failed", error.to_string())];
        let compiled = compiled.map_err(failed)?;
        let Some(keyset) = compiled.keyset.clone() else {
            return Err(compiled.errors);
        };
        let mut studio = Self {
            tokens,
            project,
            changes: 0,
            unsaved: None,
            assets: 0,
            looks: Arc::new(compiled.looks.clone()),
            compiled,
            keyset,
            shown: Shown::Split,
            selected: Vec::new(),
            kit: 0,
            overlapping: BTreeSet::new(),
            refused: None,
            news: None,
            camera: None,
            fitted: true,
            scale: 1.0,
            sheet_size: Size::ZERO,
            board_size: Size::ZERO,
            sheet: None,
            board: None,
            drawing_sheet: false,
            drawing_board: false,
            failed: None,
            caps: canvas::Cache::new(),
        };
        studio.find_overlaps();
        Ok(studio)
    }

    pub fn view(&self) -> Element<'_, Message> {
        views::kits::view(self)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        if let Message::Close(window) = message {
            return self.close(window);
        }
        let before = self.changes;
        self.change(message);
        let save = if self.changes == before {
            Task::none()
        } else {
            let change = self.changes;
            Task::perform(async { thread::sleep(PAUSE) }, move |()| {
                Message::Save(change)
            })
        };
        Task::batch([save, self.jobs()])
    }

    /// Close the window, unless something could not be saved: whoever then closes it again knows.
    fn close(&mut self, window: window::Id) -> Task<Message> {
        let was_told = self.unsaved.is_some();
        self.project.stop();
        self.save();
        if self.unsaved.is_some() && !was_told {
            return Task::none();
        }
        window::close(window)
    }

    fn jobs(&mut self) -> Task<Message> {
        let jobs = std::iter::from_fn(|| self.next_job());
        let tasks: Vec<_> = jobs
            .map(|job| Task::perform(async move { job.run() }, Message::Drawn))
            .collect();
        Task::batch(tasks)
    }

    fn change(&mut self, message: Message) {
        if !matches!(
            message,
            Message::Drawn(_) | Message::SheetSized(_) | Message::BoardSized(_)
        ) {
            self.refused = None;
        }
        if !matches!(
            message,
            Message::Drawn(_)
                | Message::SheetSized(_)
                | Message::BoardSized(_)
                | Message::Save(_)
                | Message::Look(_)
                | Message::Follow(_)
        ) {
            self.news = None;
        }
        match message {
            Message::Show(shown) => self.shown = shown,
            Message::SheetSized(size) => {
                self.sheet_size = size;
                if self.fitted || self.camera.is_none() {
                    self.fit();
                }
            }
            Message::BoardSized(size) => self.board_size = size,
            Message::Look(camera) => {
                self.fitted = false;
                self.look(camera);
            }
            Message::Fit => self.fit(),
            Message::ShowKit(kit) => {
                self.kit = kit;
                self.selected.clear();
                let kit = &self.keyset.kits[kit];
                let area = kit.bounds() + kit.at.to_vec2();
                self.fitted = false;
                self.look(Camera::on(
                    area.inflate(1.75, 0.75),
                    self.sheet_size,
                    self.scale,
                ));
            }
            Message::Select(mut keys) => {
                keys.sort_unstable();
                keys.dedup();
                if let Some(first) = keys.first() {
                    self.kit = first.kit;
                }
                self.selected = keys;
                self.caps.clear();
            }
            Message::Save(change) if change == self.changes => self.save(),
            Message::Follow(change) => {
                let reloaded = self.project.follow(change);
                self.told_of(&reloaded);
            }
            Message::Drawn(done) => self.drawn(done),
            Message::Scaled(scale) => {
                self.scale = scale;
                self.caps.clear();
                if self.fitted {
                    self.fit();
                }
            }
            _ => self.change_files(message),
        }
    }

    /// What changes the project's files.
    fn change_files(&mut self, message: Message) {
        match message {
            Message::Drag(by) => self.edit(true, |keys| Edit::MoveKeys {
                keys,
                by: [by.x, by.y],
            }),
            Message::Drop => {
                let label = Edit::MoveKeys {
                    keys: self.selected_keys(),
                    by: [0.0; 2],
                };
                let reloaded = self.project.keep(label.label());
                self.changes += 1;
                self.told_of(&reloaded);
            }
            Message::Edit(edit) => self.edit(false, |_| edit),
            Message::SelectAll => {
                self.selected = spatial::keys(&self.keyset).map(|(at, _, _)| at).collect();
                self.caps.clear();
            }
            Message::Duplicate if !self.selected.is_empty() => self.duplicate(),
            Message::Delete if !self.selected.is_empty() => {
                self.edit(false, Edit::DeleteKeys);
                self.selected.clear();
            }
            Message::Nudge(by) if !self.selected.is_empty() => {
                self.edit(false, |keys| Edit::MoveKeys { keys, by });
            }
            Message::Undo if self.project.undo() => {
                self.changes += 1;
                self.recompile();
            }
            Message::Redo if self.project.redo() => {
                self.changes += 1;
                self.recompile();
            }
            _ => {}
        }
    }

    fn drawn(&mut self, done: Done) {
        let failed = match done {
            Done::Sheet(sheet) => {
                self.drawing_sheet = false;
                self.caps.clear();
                sheet.map(|sheet| self.sheet = Some(sheet))
            }
            Done::Board(board) => {
                self.drawing_board = false;
                board.map(|board| self.board = Some(board))
            }
        };
        if let Err(error) = failed {
            self.failed = Some(error);
        }
    }

    /// Something that shows and is not drawn as it should be, if nobody draws it yet.
    fn next_job(&mut self) -> Option<Job> {
        if self.failed.is_some() {
            return None;
        }
        let is =
            |drawn: Option<f64>, wanted: f64| drawn.is_some_and(|px| (px - wanted).abs() < 1e-6);
        if !self.drawing_sheet
            && let Some(camera) = &self.camera
        {
            let wanted = camera.px_per_mm(self.scale);
            let sheet = self.sheet.as_ref();
            let has_all =
                sheet.is_some_and(|sheet| sheet.assets == self.assets && sheet.has(&self.looks));
            if !has_all || !is(sheet.map(|sheet| sheet.px_per_mm), wanted) {
                self.drawing_sheet = true;
                let (keyset, looks) = (Arc::clone(&self.keyset), Arc::clone(&self.looks));
                return Some(Job::Sheet(keyset, looks, wanted, self.assets));
            }
        }
        if !self.drawing_board && !self.keyset.placements.is_empty() && self.board_size.width > 0.0
        {
            let drawn = self.board.as_ref();
            // How large the keyboard is shows when it is drawn for the first time.
            let wanted = drawn.map_or(1.0, |board| self.board_scale(board));
            let is_new = drawn.is_none_or(|board| board.look != self.board_look());
            if is_new || !is(drawn.map(|board| board.px_per_mm), wanted) {
                self.drawing_board = true;
                let keyset = Arc::clone(&self.keyset);
                return Some(Job::Board(keyset, 0, wanted, self.board_look()));
            }
        }
        None
    }

    fn board_look(&self) -> (u64, u64) {
        (self.looks.boards, self.assets)
    }

    /// How many pixels a millimetre of the keyboard has, so that all of it is in its place.
    fn board_scale(&self, board: &Board) -> f64 {
        let size = [self.board_size.width, self.board_size.height];
        let fits = size.map(|side| f64::from(side * self.scale));
        let [across, down] = [0, 1].map(|n| fits[n] / board.size_mm[n]);
        across.min(down).max(0.1)
    }

    fn look(&mut self, camera: Camera) {
        self.camera = Some(camera);
        self.caps.clear();
    }

    fn fit(&mut self) {
        self.fitted = true;
        if self.sheet_size.width > 0.0 {
            self.look(Camera::on(
                self.sheet_area().inflate(0.75, 0.4),
                self.sheet_size,
                self.scale,
            ));
        }
    }

    /// What the kits lie on, with the keyset's margin round them, in units.
    pub fn sheet_area(&self) -> Rect {
        let kits = self.keyset.kits.iter();
        let boxes = kits.map(|kit| kit.bounds() + kit.at.to_vec2());
        let area = boxes.reduce(|a, b| a.union(b)).unwrap_or_default();
        area.inflate(self.keyset.margin, self.keyset.margin)
    }

    pub fn key(&self, at: KeyAt) -> (&Kit, &Key) {
        let kit = &self.keyset.kits[at.kit];
        (kit, &kit.keys[at.key])
    }

    /// The key as its file has it.
    pub fn entry(&self, at: KeyAt) -> Option<&KeyEntry> {
        let KeyRef { kit, key } = at.in_file(&self.keyset);
        self.project.now().kits.get(&kit)?.keys.get(key)
    }

    /// Whether something still has to be saved.
    pub fn is_changed(&self) -> bool {
        !self.project.unsaved().is_empty()
    }

    fn save(&mut self) {
        let saved = self.project.save();
        let failed = saved.failed.first();
        self.unsaved = failed.map(|(file, error)| format!("{file} cannot be saved: {error}"));
        self.told_of(&saved.reloaded);
    }

    /// Go on with what others have changed.
    fn told_of(&mut self, reloaded: &Reloaded) {
        if reloaded.is_empty() {
            return;
        }
        self.assets += u64::from(reloaded.assets);
        self.news = match (&reloaded.broken[..], &reloaded.files[..]) {
            ([], []) => self.news.take(),
            ([broken, ..], []) => Some(format!("{broken} has a mistake in it now")),
            _ if !reloaded.over.is_empty() => Some(format!(
                "{} has changed on disk, and so your own change there is a step back: Ctrl Z",
                reloaded.over.join(" and ")
            )),
            (_, [file]) => Some(format!("{file} has changed on disk")),
            (_, files) => Some(format!("{} files have changed on disk", files.len())),
        };
        self.recompile();
    }

    fn selected_keys(&self) -> Vec<KeyRef> {
        let keys = self.selected.iter();
        keys.map(|at| at.in_file(&self.keyset)).collect()
    }

    /// Make a change to the selected keys or anything else, for now or as a step.
    fn edit(&mut self, is_live: bool, edit: impl FnOnce(Vec<KeyRef>) -> Edit) {
        let edit = edit(self.selected_keys());
        let done = if is_live {
            self.project.edit_live(&edit)
        } else {
            let reloaded = self.project.stop();
            self.told_of(&reloaded);
            self.project.edit(&edit)
        };
        match done {
            Ok(()) => {
                self.changes += u64::from(!is_live);
                self.recompile();
            }
            Err(error) => self.refused = Some(error.to_string()),
        }
    }

    /// Load the project again after a change of its files.
    fn recompile(&mut self) {
        match self.project.compile() {
            Ok(compiled) => self.compiled = compiled,
            Err(error) => {
                self.failed = Some(error.to_string());
                return;
            }
        }
        if let Some(keyset) = &self.compiled.keyset {
            self.keyset = Arc::clone(keyset);
            self.looks = Arc::new(self.compiled.looks.clone());
        }
        let kits = &self.keyset.kits;
        let is_there = |at: &KeyAt| kits.get(at.kit).is_some_and(|kit| at.key < kit.keys.len());
        self.selected.retain(is_there);
        self.kit = self.kit.min(kits.len().saturating_sub(1));
        self.caps.clear();
        self.find_overlaps();
    }

    /// Put copies of the selected keys beside them, as far as they reach themselves, and select those.
    fn duplicate(&mut self) {
        let mut copies: BTreeMap<String, Vec<KeyEntry>> = BTreeMap::new();
        let boxes = self.selected.iter().map(|&at| {
            let (kit, key) = self.key(at);
            spatial::rect(kit, key)
        });
        let width = boxes.reduce(|a, b| a.union(b)).unwrap_or_default().width();
        for &at in &self.selected {
            if let Some(entry) = self.entry(at) {
                let mut copy = entry.clone();
                copy.x += width;
                copies
                    .entry(self.key(at).0.id.clone())
                    .or_default()
                    .push(copy);
            }
        }
        let before: Vec<usize> = self.keyset.kits.iter().map(|kit| kit.keys.len()).collect();
        let edits = copies
            .into_iter()
            .map(|(kit, keys)| Edit::AddKeys { kit, keys });
        let edits = edits.collect();
        self.edit(false, |_| Edit::Several(edits));
        let new = spatial::keys(&self.keyset).map(|(at, _, _)| at);
        self.selected = new
            .filter(|at| before.get(at.kit).is_none_or(|n| at.key >= *n))
            .collect();
    }

    fn find_overlaps(&mut self) {
        let (keys, footprints): (Vec<KeyAt>, Vec<Footprint>) = spatial::keys(&self.keyset)
            .map(|(at, kit, key)| (at, key.footprint().moved(kit.at.to_vec2())))
            .unzip();
        self.overlapping.clear();
        each_overlap(&footprints, Spare::ON_SHEET, |a, b| {
            self.overlapping.extend([keys[a], keys[b]]);
        });
    }
}

fn subscription(studio: &Studio) -> Subscription<Message> {
    let window = iced::event::listen_with(|event, _, _| match event {
        iced::Event::Window(window::Event::Rescaled(scale)) => Some(Message::Scaled(scale)),
        _ => None,
    });
    let folder = studio.project.folder().to_owned();
    Subscription::batch([
        keyboard::listen().filter_map(shortcut),
        window::close_requests().map(Message::Close),
        Subscription::run_with(folder, changes_on_disk).map(Message::Follow),
        window,
    ])
}

/// What others change in a folder, as long as somebody listens.
#[expect(clippy::ptr_arg, reason = "a subscription passes what it is told by")]
fn changes_on_disk(folder: &PathBuf) -> impl Stream<Item = Change> + use<> {
    let folder = folder.clone();
    iced::stream::channel(64, async move |output| {
        let told = watch(&folder, move |change| {
            // If there is no room for another one, much happens at once and more will follow.
            let _ = output.clone().try_send(change);
        });
        match told {
            // The watcher watches as long as it is there.
            Ok(_watcher) => iced::futures::future::pending().await,
            Err(error) => eprintln!("changes on disk will not show: {error}"),
        }
    })
}

fn shortcut(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    match key.as_ref() {
        keyboard::Key::Named(named) => {
            let step = if modifiers.shift() { 1.0 } else { GRID };
            match named {
                Named::Escape => Some(Message::Select(Vec::new())),
                Named::Delete | Named::Backspace => Some(Message::Delete),
                Named::ArrowLeft => Some(Message::Nudge([-step, 0.0])),
                Named::ArrowRight => Some(Message::Nudge([step, 0.0])),
                Named::ArrowUp => Some(Message::Nudge([0.0, -step])),
                Named::ArrowDown => Some(Message::Nudge([0.0, step])),
                _ => None,
            }
        }
        keyboard::Key::Character(letter) if modifiers.command() => {
            match (&*letter.to_lowercase(), modifiers.shift()) {
                ("z", false) => Some(Message::Undo),
                ("z", true) | ("y", false) => Some(Message::Redo),
                ("0", _) => Some(Message::Fit),
                ("a", false) => Some(Message::SelectAll),
                ("d", false) => Some(Message::Duplicate),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
pub mod tests {
    use iced::{Settings, Vector, mouse};
    use iced_test::Simulator;
    use kurbo::Point;
    use tempfile::TempDir;

    use super::*;
    use crate::theme::{DARK, LIGHT};

    const WINDOW: Size = Size::new(1440.0, 900.0);

    fn folder() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo")
    }

    pub fn demo() -> Keyset {
        Keyset::load(&folder()).unwrap()
    }

    fn window(studio: &Studio) -> Simulator<'_, Message> {
        let settings = Settings {
            fonts: FONTS.map(Into::into).to_vec(),
            default_font: SANS,
            ..Settings::default()
        };
        Simulator::with_size(settings, WINDOW, studio.view())
    }

    /// Let the window go on until there is nothing left to draw.
    fn settle(studio: &mut Studio) {
        loop {
            let mut ui = window(studio);
            // Every event tells the canvases how large they are.
            ui.simulate([iced::Event::Window(window::Event::Focused)]);
            for message in ui.into_messages().collect::<Vec<_>>() {
                studio.change(message);
            }
            let Some(job) = studio.next_job() else {
                return;
            };
            studio.change(Message::Drawn(job.run()));
        }
    }

    /// A copy of the demo, as the window writes to what it has open.
    fn copy() -> TempDir {
        let copy = tempfile::tempdir().unwrap();
        std::fs::create_dir(copy.path().join("kits")).unwrap();
        for file in demo()
            .kits
            .iter()
            .map(|kit| &*kit.file)
            .chain(["keyset.json"])
        {
            std::fs::copy(folder().join(file), copy.path().join(file)).unwrap();
        }
        copy
    }

    fn opened(tokens: &'static Tokens) -> Studio {
        opened_in(&folder(), tokens)
    }

    fn opened_in(folder: &Path, tokens: &'static Tokens) -> Studio {
        let mut studio = Studio::open(folder, tokens).unwrap();
        // Pictures of tests have two pixels for one of the window.
        studio.change(Message::Scaled(2.0));
        settle(&mut studio);
        studio
    }

    /// A picture of the window, for whoever wants to look at it: `FUSIO_STUDIO_PICTURES` names a
    /// folder without older ones.
    fn picture(studio: &Studio, name: &str) {
        let Some(folder) = std::env::var_os("FUSIO_STUDIO_PICTURES") else {
            return;
        };
        let snapshot = window(studio).snapshot(&studio.tokens.theme()).unwrap();
        let file = PathBuf::from(folder).join(name);
        assert!(snapshot.matches_image(file).unwrap());
    }

    fn named(studio: &Studio, legend: &str) -> KeyAt {
        let mut keys = spatial::keys(&studio.keyset);
        let found = keys.find(|(_, _, key)| key.legend == legend);
        found.map(|(at, _, _)| at).unwrap()
    }

    #[test]
    fn the_window_draws_the_sheet_and_the_keyboard_at_the_size_they_show() {
        for (tokens, name) in [(&DARK, "dark.png"), (&LIGHT, "light.png")] {
            let mut studio = opened(tokens);
            assert_eq!(studio.failed, None);
            let camera = studio.camera.unwrap();
            let sheet = studio.sheet.as_ref().unwrap();
            assert!((sheet.px_per_mm - camera.px_per_mm(2.0)).abs() < 1e-6);
            assert!(sheet.has(&studio.compiled.looks));
            let board = studio.board.as_ref().unwrap();
            assert!((board.px_per_mm - studio.board_scale(board)).abs() < 1e-6);
            assert_eq!(board.totals.missing, 0);
            studio.change(Message::ShowKit(0));
            settle(&mut studio);
            picture(&studio, &format!("near-{name}"));
            studio.change(Message::Fit);

            studio.change(Message::Select(vec![named(&studio, "Caps Lock")]));
            settle(&mut studio);
            picture(&studio, name);
        }
    }

    #[test]
    fn a_drag_is_one_step_back_and_leaves_the_files_alone() {
        let mut studio = opened(&DARK);
        let at = named(&studio, "Caps Lock");
        let start = studio.key(at).1.rect;
        studio.change(Message::Select(vec![at]));
        for by in [0.25, 0.5, 1.0] {
            studio.change(Message::Drag(Vec2::new(by, 0.0)));
        }
        studio.change(Message::Drop);
        assert_eq!(studio.key(at).1.rect, start + Vec2::new(1.0, 0.0));
        assert!(studio.overlapping.contains(&at), "it lies on its neighbour");
        assert!(studio.is_changed());

        studio.change(Message::Undo);
        assert_eq!(studio.key(at).1.rect, start);
        assert!(studio.overlapping.is_empty() && !studio.is_changed());
        studio.change(Message::Redo);
        assert_eq!(studio.key(at).1.rect, start + Vec2::new(1.0, 0.0));
        assert_eq!(demo().kits[at.kit].keys[at.key].rect, start);
    }

    /// Do something with the pointer over the sheet, beginning and ending at places on it.
    fn point(studio: &mut Studio, button: mouse::Button, places: &[Point]) {
        let camera = studio.camera.unwrap();
        let size = studio.sheet_size;
        let mut ui = window(studio);
        let title = format!("KIT SHEET · {}", studio.keyset.kits[studio.kit].file);
        let title = ui.find(title.as_str()).unwrap().bounds();
        // The sheet is below the title, in the same column.
        let corner = Vector::new(269.0, title.center_y() + 19.0);
        ui.simulate([iced::Event::Window(window::Event::Focused)]);
        for (n, &place) in places.iter().enumerate() {
            let at = camera.to_screen(place, size) + corner;
            ui.point_at(at);
            ui.simulate([iced::Event::Mouse(mouse::Event::CursorMoved {
                position: at,
            })]);
            if n == 0 {
                ui.simulate([iced::Event::Mouse(mouse::Event::ButtonPressed(button))]);
            }
        }
        ui.simulate([iced::Event::Mouse(mouse::Event::ButtonReleased(button))]);
        for message in ui.into_messages().collect::<Vec<_>>() {
            studio.change(message);
        }
    }

    #[test]
    fn the_pointer_selects_drags_and_draws_boxes() {
        let mut studio = opened(&DARK);
        let left = mouse::Button::Left;
        let escape = named(&studio, "Esc");
        let place = Point::new(0.4, 0.6);
        point(&mut studio, left, &[place]);
        assert_eq!(studio.selected, [escape]);
        assert!(!studio.is_changed());

        // It stops on the grid, whatever the pointer does.
        let start = studio.key(escape).1.rect;
        point(
            &mut studio,
            left,
            &[
                place,
                place + Vec2::new(0.1, 0.0),
                place + Vec2::new(0.55, -0.6),
            ],
        );
        assert_eq!(studio.key(escape).1.rect, start + Vec2::new(0.5, -0.5));
        studio.change(Message::Undo);
        assert_eq!(studio.key(escape).1.rect, start);

        // From the left of the first kit over the first four of its number row.
        point(
            &mut studio,
            left,
            &[Point::new(-0.3, 1.4), Point::new(3.5, 2.0)],
        );
        assert_eq!(studio.selected.len(), 4);
        point(&mut studio, left, &[Point::new(-0.3, 1.4)]);
        assert_eq!(studio.selected, []);

        let before = studio.camera.unwrap();
        point(
            &mut studio,
            mouse::Button::Middle,
            &[place, place + Vec2::new(2.0, 1.0)],
        );
        let moved = before.middle - studio.camera.unwrap().middle;
        assert!((moved - Vec2::new(2.0, 1.0)).hypot() < 0.01, "{moved:?}");
    }

    #[test]
    fn keys_are_deleted_copied_and_nudged() {
        let mut studio = opened(&DARK);
        let count = |studio: &Studio| studio.keyset.kits[0].keys.len();
        let at = named(&studio, "F1");
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Nudge([0.0, -2.0]));
        studio.change(Message::Duplicate);
        assert_eq!((count(&studio), studio.selected.len()), (88, 1));
        let (_, copy) = studio.key(studio.selected[0]);
        assert_eq!(
            (&*copy.legend, copy.rect.x0, copy.rect.y0),
            ("F1", 3.0, -2.0)
        );
        studio.change(Message::Delete);
        assert_eq!((count(&studio), studio.selected.len()), (87, 0));
        assert_eq!(studio.project.history().undo_label(), Some("Delete a key"));

        // Everything is drawn again for keys that look different, and nothing for the same ones.
        settle(&mut studio);
        studio.change(Message::SelectAll);
        assert_eq!(studio.selected.len(), 215);
        studio.change(Message::Nudge([0.25, 0.0]));
        assert!(studio.next_job().is_none());
        for _ in 0..4 {
            studio.change(Message::Undo);
        }
        assert!(!studio.is_changed() && studio.project.history().undo_label().is_none());

        // Not every kit can go.
        for kit in ["numpad", "kana", "base"] {
            studio.change(Message::Edit(Edit::DeleteKit(kit.to_owned())));
        }
        assert!(studio.refused.is_none(), "{:?}", studio.refused);
        studio.change(Message::Edit(Edit::DeleteStyle("mod".to_owned())));
        assert!(
            studio
                .refused
                .as_ref()
                .is_some_and(|why| why.contains("in use"))
        );
        settle(&mut studio);
    }

    #[test]
    fn what_is_done_is_saved_and_what_others_do_shows() {
        let folder = copy();
        let read = |file: &str| std::fs::read_to_string(folder.path().join(file)).unwrap();
        let mut studio = opened_in(folder.path(), &DARK);
        let at = named(&studio, "Caps Lock");
        studio.change(Message::Select(vec![at]));
        let before = read("kits/base.json");
        studio.change(Message::Nudge([0.0, 0.25]));
        let first = studio.changes;
        studio.change(Message::Nudge([0.0, 0.25]));
        studio.change(Message::Save(first));
        assert_eq!(read("kits/base.json"), before, "something was done since");
        studio.change(Message::Save(studio.changes));
        assert_ne!(read("kits/base.json"), before);
        assert!(!studio.is_changed() && studio.unsaved.is_none() && studio.news.is_none());

        let theirs = read("keyset.json")
            .replace("First Pour", "Theirs")
            .replace("#D9773F", "#3F77D9");
        std::fs::write(folder.path().join("keyset.json"), theirs).unwrap();
        let change = Change::Files(vec!["keyset.json".to_owned()]);
        studio.change(Message::Follow(change));
        assert_eq!(studio.keyset.name, "Theirs");
        assert_eq!(
            studio.news.as_deref(),
            Some("keyset.json has changed on disk")
        );
        assert!(studio.next_job().is_some(), "caps have another colour");
        settle(&mut studio);
        studio.change(Message::Undo);
        studio.change(Message::Save(studio.changes));
        assert!(read("keyset.json").contains("First Pour"));

        let drawn = studio.assets;
        studio.change(Message::Follow(Change::Files(vec![
            "icons/a.svg".to_owned(),
        ])));
        assert_eq!(studio.assets, drawn + 1);
        settle(&mut studio);
        assert!(studio.next_job().is_none());

        std::fs::write(folder.path().join("kits/base.json"), "{").unwrap();
        studio.change(Message::Follow(Change::Files(vec![
            "kits/base.json".to_owned(),
        ])));
        let codes: Vec<_> = studio
            .compiled
            .errors
            .iter()
            .map(|error| &*error.code)
            .collect();
        // The key that was moved lies on the one below it.
        assert_eq!(codes, ["not-json", "overlapping-keys"]);
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Nudge([0.0, 0.25]));
        assert!(
            studio
                .refused
                .as_ref()
                .is_some_and(|why| why.contains("mistake"))
        );
        assert_eq!(read("kits/base.json"), "{");
    }
}
