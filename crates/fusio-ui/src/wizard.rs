//! A new keyset that somebody puts together, and what it comes to meanwhile.
//!
//! What takes a moment is a [`Job`]: looking at the folder, drawing the picture and writing the files.
//! There is one of a kind at a time. What was changed meanwhile is done after it, once.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fusio_core::kit::iso::{IsoBundle, IsoLocale};
use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::Subject;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_studio::keyboards::BoardFamily;
use fusio_studio::palettes::Palette;
use fusio_studio::reach::{Reach, reach};
use fusio_studio::scaffold::{
    FirstKeyboard, Git, KitGrouping, Made, Order, Outlook, Site, Start, StartMode, WIZARD_BOARDS,
    full, look_at_site, new_name, said, short,
};
use iced::Size;

use crate::jobs::Picture;

#[derive(Debug, Clone)]
pub enum Message {
    Name(String),
    /// The folder that its own goes into, as it is typed.
    Parent(String),
    /// Ask for that folder.
    Browse,
    /// It was chosen.
    Chosen(PathBuf),
    Profile(ProfileId),
    /// Switch between board-first kitting and raw kit presets.
    Mode(StartMode),
    /// Toggle a target keyboard in board-first mode.
    Board(ExampleBoard),
    /// Filter boards shown in the board-first wizard (`None` = Featured 12).
    BoardFamily(Option<BoardFamily>),
    /// Search all 64 curated boards inside the board-first wizard.
    BoardSearch(String),
    /// Choose whether deduplicated caps go into one Base kit or Base + add-on kits.
    Grouping(KitGrouping),
    /// Take a kit, or leave it out (raw kit presets mode).
    Kit(KitPreset),
    /// Toggle an ISO language bundle (`NorDeUK`, `Euro`, …) in the starter project.
    IsoBundle(IsoBundle),
    /// Toggle a single ISO national locale (`uk`, `de`, `fr`, `it`, …) in the starter project.
    IsoLocale(IsoLocale),
    /// `None`: the usual one.
    BottomRow(Option<SculptRow>),
    Palette(&'static Palette),
    Modifiers(ModifierForm),
    Script(Option<Script>),
    ScriptOnly(bool),
    Keyboard(Option<ExampleBoard>),
    Git(bool),
    Schemas(bool),
    /// So large may the picture of the kits be, and that of the keyboard.
    SheetSized(Size),
    BoardSized(Size),
    Create,

    Site(Asked, Site),
    Drawn(Wanted, Result<Arc<Drawn>, String>),
    /// What came of an order.
    Made(Box<Order>, Result<Made, String>),
}

/// The name and the folder, as they are typed.
pub type Asked = (String, String);

/// What there have to be pictures of, and for how many pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    start: Start,
    sheet: Size,
    board: Size,
    scale: f32,
}

/// What a start comes to, and its pictures as far as there is room for them.
#[derive(Debug)]
pub struct Drawn {
    pub outlook: Arc<Outlook>,
    pub sheet: Option<Picture>,
    pub board: Option<Picture>,
}

/// Something that takes a moment.
#[derive(Debug, Clone)]
pub enum Job {
    Site(Asked),
    /// If it is known what the start comes to, only its pictures are new.
    Draw(Wanted, Option<Arc<Outlook>>),
    Make(Box<Order>),
}

/// How far it is with writing the files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Making {
    #[default]
    No,
    /// Somebody has asked for it.
    Asked,
    GoesOn,
}

/// A keyset that is about to be made.
#[derive(Debug)]
pub struct Wizard {
    pub name: String,
    pub parent: String,
    pub start: Start,
    pub board_family: Option<BoardFamily>,
    pub board_search: String,
    pub wants_git: bool,
    pub has_schemas: bool,
    /// The place that it would have, and for which name and folder that was found out.
    site: Option<(Asked, Site)>,
    looking_at: Option<Asked>,
    /// The last picture, and what it is of. It stays until the next one is there.
    drawn: Option<Arc<Drawn>>,
    /// Why there is none of what was wanted last.
    pub failed: Option<String>,
    answered: Option<Wanted>,
    drawing: Option<Wanted>,
    /// Of the pictures: of the kits, and of the keyboard.
    sizes: [Size; 2],
    pub making: Making,
    /// What is being made.
    ordered: Option<Box<Order>>,
    /// Why it could not be made.
    pub refused: Option<String>,
}

impl Job {
    pub fn run(self) -> Message {
        match self {
            Self::Site(asked) => {
                let site = look_at_site(&asked.0, &asked.1);
                Message::Site(asked, site)
            }
            Self::Draw(wanted, known) => {
                let drawn = wanted.draw(known).map(Arc::new);
                Message::Drawn(wanted, drawn.map_err(|error| said(&error)))
            }
            Self::Make(order) => {
                let made = order.make().map_err(|error| said(&error));
                Message::Made(order, made)
            }
        }
    }
}

impl Wanted {
    fn draw(&self, known: Option<Arc<Outlook>>) -> Result<Drawn, fusio_core::FusioError> {
        let outlook = match known {
            Some(outlook) => outlook,
            None => Arc::new(self.start.outlook("Preview")?),
        };
        let keyset = &outlook.keyset;
        let has_room = |size: Size| size.width > 0.0 && size.height > 0.0;
        let fitted =
            |subject: Subject<'_>, size| Picture::fitted(keyset, subject, size, self.scale);
        let preview_name = outlook.keyboard.map(ExampleBoard::as_str);
        let first = preview_name
            .and_then(|name| keyset.placements.iter().find(|p| p.name == name))
            .or_else(|| keyset.placements.first());
        let board = first.filter(|_| has_room(self.board)).map(|placement| {
            let layout = Layout::for_placement(placement, keyset.rows())?;
            let placed = place(keyset, &layout, Some(placement));
            fitted(Subject::Keyboard(&placed), self.board)
        });
        let sheet = has_room(self.sheet).then(|| fitted(Subject::Sheet, self.sheet));
        Ok(Drawn {
            sheet: sheet.transpose()?,
            board: board.transpose()?,
            outlook,
        })
    }
}

impl Wizard {
    /// Begin with these choices, in this folder.
    pub fn new(start: Start, parent: &Path) -> Self {
        Self {
            name: new_name(parent),
            parent: short(parent),
            start,
            board_family: None,
            board_search: String::new(),
            wants_git: true,
            has_schemas: true,
            site: None,
            looking_at: None,
            drawn: None,
            failed: None,
            answered: None,
            drawing: None,
            sizes: [Size::ZERO; 2],
            making: Making::default(),
            ordered: None,
            refused: None,
        }
    }

    /// The place that it would have, once that is known.
    pub fn site(&self) -> Option<&Site> {
        let known = self.site.as_ref();
        let (asked, site) = known?;
        (*asked == self.asked()).then_some(site)
    }

    fn asked(&self) -> Asked {
        (self.name.clone(), self.parent.clone())
    }

    /// Whether it can have a Git repository, as far as that is known.
    pub fn git(&self) -> Option<&Git> {
        // While somebody types, what was so a moment ago is the best guess.
        self.site.as_ref().map(|(_, site)| &site.git)
    }

    /// Whether this is what it has asked for. Another one may have done so, and was closed since.
    pub fn awaits(&self, order: &Order) -> bool {
        self.ordered.as_deref() == Some(order)
    }

    /// The last picture, and what else is known of it. It may be of the choices before these.
    pub fn drawn(&self) -> Option<&Arc<Drawn>> {
        self.drawn.as_ref()
    }

    /// How many built-in curated keyboards the kits fit, computed synchronously.
    pub fn reach(&self) -> Option<(Reach, bool)> {
        if self.start.is_empty() {
            return None;
        }
        let drawn = self.drawn.as_ref()?;
        let is_current = self.failed.is_none()
            && self
                .answered
                .as_ref()
                .is_some_and(|w| w.start == self.start);
        Some((reach(&drawn.outlook.keyset), is_current))
    }

    /// Whether it can be made, as far as anybody knows.
    pub fn can_make(&self) -> bool {
        let is_free = self.site().is_none_or(|site| site.folder.is_ok());
        self.making == Making::No && !self.start.is_empty() && is_free
    }

    /// Boards currently visible under the active search query, family filter, or featured defaults.
    #[must_use]
    pub fn visible_boards(&self) -> Vec<ExampleBoard> {
        if !self.board_search.trim().is_empty() {
            fusio_studio::keyboards::search(&self.board_search)
                .into_iter()
                .map(|(board, _)| board)
                .collect()
        } else if let Some(family) = self.board_family {
            family.boards()
        } else {
            WIZARD_BOARDS.to_vec()
        }
    }

    pub fn change(&mut self, message: Message) {
        match message {
            Message::Name(name) => self.name = name,
            Message::Parent(parent) => self.parent = parent,
            Message::Chosen(folder) => self.parent = short(&folder),
            Message::Profile(profile) => self.start.set_profile(profile),
            Message::Mode(mode) => self.start.mode = mode,
            Message::Board(board) => self.start.turn_board(board),
            Message::BoardFamily(family) => {
                self.board_family = family;
                self.board_search.clear();
            }
            Message::BoardSearch(text) => {
                if !text.trim().is_empty() {
                    self.board_family = None;
                }
                self.board_search = text;
            }
            Message::Grouping(grouping) => self.start.grouping = grouping,
            Message::Kit(preset) => self.start.turn(preset),
            Message::IsoBundle(bundle) => self.start.toggle_iso_bundle(bundle),
            Message::IsoLocale(locale) => self.start.turn_iso_locale(locale),
            Message::BottomRow(row) => self.start.bottom_row = row,
            Message::Palette(palette) => self.start.palette = palette,
            Message::Modifiers(form) => self.start.modifiers = form,
            Message::Script(script) => {
                self.start.script = script;
                if script.is_none() {
                    self.start.script_only = false;
                }
            }
            Message::ScriptOnly(only) => self.start.script_only = only,
            Message::Keyboard(board) => {
                self.start.keyboard = board.map_or(FirstKeyboard::None, FirstKeyboard::This);
            }
            Message::Git(wanted) => self.wants_git = wanted,
            Message::Schemas(wanted) => self.has_schemas = wanted,
            Message::SheetSized(size) => {
                self.sizes[0] = size;
                return;
            }
            Message::BoardSized(size) => {
                self.sizes[1] = size;
                return;
            }
            Message::Create if self.can_make() => self.making = Making::Asked,
            // What another one asked for, that was closed meanwhile, is not for this one.
            Message::Site(asked, site) if self.looking_at.as_ref() == Some(&asked) => {
                self.looking_at = None;
                self.site = Some((asked, site));
                return;
            }
            Message::Drawn(wanted, drawn) if self.drawing.as_ref() == Some(&wanted) => {
                self.drawing = None;
                self.answered = Some(wanted);
                match drawn {
                    Ok(drawn) => {
                        self.drawn = Some(drawn);
                        self.failed = None;
                    }
                    Err(why) => self.failed = Some(why),
                }
                return;
            }
            Message::Made(order, made) if self.awaits(&order) => {
                (self.making, self.ordered) = (Making::No, None);
                self.refused = made.err();
                return;
            }
            Message::Site(..)
            | Message::Drawn(..)
            | Message::Made(..)
            | Message::Browse
            | Message::Create => return,
        }
        self.refused = None;
    }

    /// What has to be done beside the window, if nobody does it yet. `scale`: so many pixels of the
    /// screen are one of the window.
    pub fn jobs(&mut self, scale: f32) -> Vec<Job> {
        let mut jobs = Vec::new();
        // Until it is known whether the place is free, and what Git says there, it has to wait.
        if self.making == Making::Asked
            && let Some(site) = self.site()
        {
            if site.folder.is_ok() {
                let order = Box::new(self.order(site));
                (self.making, self.ordered) = (Making::GoesOn, Some(order.clone()));
                jobs.push(Job::Make(order));
            } else {
                self.making = Making::No;
            }
        }
        if self.looking_at.is_none() && self.site().is_none() {
            self.looking_at = Some(self.asked());
            jobs.push(Job::Site(self.asked()));
        }
        let [sheet, board] = self.sizes;
        let wanted = Wanted {
            start: self.start.clone(),
            sheet,
            board,
            scale,
        };
        // In a narrow window there is no picture, and still everything else to know.
        if self.drawing.is_none() && self.answered.as_ref() != Some(&wanted) {
            let answered = self.answered.as_ref().filter(|_| self.failed.is_none());
            let is_known = answered.is_some_and(|answered| answered.start == wanted.start);
            let known = self.drawn.as_ref().filter(|_| is_known);
            let known = known.map(|drawn| Arc::clone(&drawn.outlook));
            self.drawing = Some(wanted.clone());
            jobs.push(Job::Draw(wanted, known));
        }
        jobs
    }

    fn order(&self, site: &Site) -> Order {
        Order {
            name: self.name.clone(),
            parent: full(&self.parent),
            start: self.start.clone(),
            has_git: self.wants_git && site.git == Git::Ready,
            has_schemas: self.has_schemas,
        }
    }
}
