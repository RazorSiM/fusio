//! What the window knows, and what happens in it.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use fusio_core::kit::footprint::{Footprint, Spare, each_overlap};
use fusio_core::kit::keyset::{DEFAULT_COLOURWAY, Keyset};
use fusio_core::kit::kit::{Key, Kit};
use fusio_core::kit::templates::KitPreset;
use fusio_core::schema::KeyEntry;
use fusio_core::{Diagnostic, FusioError};
use fusio_studio::colourways::Seen;
use fusio_studio::compiled::{Compiled, Looks};
use fusio_studio::draft::kit_path;
use fusio_studio::edit::{Edit, KeyRef, free_name};
use fusio_studio::project::{Project, Reloaded};
use fusio_studio::session::{Selected, Session, View};
pub use fusio_studio::session::{Shown, Tab};
use fusio_studio::spatial::{self, KeyAt};
use fusio_studio::watch::{Change, watch};
use iced::futures::channel::{mpsc, oneshot};
use iced::futures::{FutureExt, Stream, StreamExt, future};
use iced::keyboard::{self, key::Named};
use iced::widget::scrollable::RelativeOffset;
use iced::widget::{canvas, operation, pane_grid};
use iced::{Event, Size, Subscription, Task, event};
use kurbo::{Rect, Vec2};

use crate::attempts::{Attempts, Compared};
use crate::boards::{self, Boards};
use crate::canvas::camera::Camera;
use crate::components::COMMAND;
use crate::hsv::Hsv;
use crate::import::{self, Import};
use crate::iso::{self, IsoBuilder};
use crate::jobs::{Board, Done, Job, Picture, Sheet};
use crate::kit_builder::{self, KitBuilder};
use crate::legends::{self, Legends};
use crate::palette::{self, PaletteState};
use crate::panel::{AddKitTab, Panel};
use crate::render::{self, Render, Subject};
use crate::theme::Tokens;
use crate::typing::{Field, Typing};
use crate::views::compare;

/// How far apart the lines of the grid are that keys stop on, in units.
pub const GRID: f64 = 0.25;

/// How near the pointer has to be to the divider of the split view to drag it, in pixels.
pub const DIVIDER: f32 = 8.0;

/// How long nothing has to change before it is saved.
const PAUSE: Duration = Duration::from_millis(250);

/// How long nobody has to type before what is typed is a step of its own.
const REST: Duration = Duration::from_millis(1200);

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
    Drag(Grip, Vec2),
    /// Leave them there.
    Drop,
    /// Nobody would hear where the pointer lets go: leave what it drags where it is.
    LetGo,
    /// Change something, as one step.
    Edit(Edit),
    SelectAll,
    /// Copies of the selected keys, beside them.
    Duplicate,
    Delete,
    /// Move the selected keys by a step of the grid.
    Nudge([f64; 2]),
    SelectKit(usize),
    /// Hide a kit on the sheet, or show it again. Its files and the keyboards stay as they are.
    TurnKit(usize),
    /// See a key, and select it.
    ShowKey(KeyAt),

    /// This is in a field now.
    Type(Field, String),
    /// Nothing was typed for a while since this was counted.
    Rest(u64),
    /// What is typed is what was meant.
    Submit,

    Open(Panel),
    OpenColour(String),
    OpenStyle(String),
    ClosePanel,
    /// Close what is open, or else select nothing.
    Leave,
    /// The colour whose editor is open is this one now, while the pointer is down.
    PickColour(Grip, Hsv),
    KeepColour,
    AddColour,
    AddStyle,
    AddPreset(KitPreset),
    /// Toggle whether `+ Scaffold` strips duplicate caps (`true`) or adds a full standalone kit.
    PresetOnlyMissing(bool),
    /// Create a new empty kit at a clean sheet position.
    AddEmptyKit,
    /// Move kit at `index` up (`-1`) or down (`+1`) in kit priority order.
    ReorderKit(usize, isize),
    /// Toggle auto-tidying source rows when moving caps between kits.
    SetAutoTidy(bool),
    /// Stage a destination kit in the Inspector `KIT MEMBERSHIP` dropdown to preview coverage impact.
    SetMoveTarget(Option<MoveDestination>),
    /// Move currently selected caps to an existing kit or a newly created kit in one Undo step.
    MoveSelectedTo(MoveDestination),
    /// Track sidebar kit drop target hover while dragging keys from the sheet.
    HoverKitDrop(Option<MoveDestination>),
    /// Clear sidebar kit drop target only if it still matches this destination.
    LeaveKitDrop(MoveDestination),
    /// Filter/isolate caps on the sheet by board usage (`None` = All).
    IsolateByBoard(Option<BoardIsolation>),
    /// Jump to Boards & Coverage on a board with its one-question missing-caps card open.
    OpenBoardQuestion(String),
    /// Switch kit sheet pointer mode between Select (default) and Arrange.
    SetSheetMode(SheetMode),
    /// Select all keys of a functional group in the active kit (Shift adds).
    SelectGroup(fusio_studio::kitting::KeyGroup),
    /// Select the active keyboard's case in Kits & Colours to edit its colour.
    SelectCase,
    /// Set the active placement's case colour (`None` restores `Usual`).
    SetPlacementCase(Option<fusio_core::schema::ColourRef>),
    /// Choose whether clicking a palette colour while caps are selected colours caps or letters.
    SetColourTarget(ColourTarget),
    /// Apply a palette colour directly to the currently selected caps.
    ApplyColourToSelection(String),
    /// Apply an existing style directly to the currently selected caps.
    ApplyStyleToSelection(String),
    /// Preview a hovered palette colour on the currently selected caps without an Undo step.
    HoverColour(Option<String>),
    /// Clear hovered palette colour only if it still matches this name.
    LeaveColour(String),
    /// Preview a hovered style on the currently selected caps without an Undo step.
    HoverStyle(Option<String>),
    /// Clear hovered style only if it still matches this name.
    LeaveStyle(String),
    /// Track keyboard modifiers for Shift-clicking group chips and overlays.
    ModifiersChanged(keyboard::Modifiers),
    /// Change what the selected caps print (script, Latin, modifier form, blank, reset, or promote to kit).
    SetSelectedPrints(PrintChoice),
    /// Open or close the `Your own` custom text box in the Inspector `Prints` block.
    ToggleCustomPrint(bool),
    /// Switch multi-cap custom text assignment between one grapheme per cap and same on all.
    SetCustomPrintMode(CustomPrintMode),
    /// Live-edit custom text for selected cap(s) in the Inspector `Prints` block.
    CustomPrintChanged(String),
    /// Commit live custom print typing.
    CommitCustomPrint,
    /// Open inline typing popover under a double-clicked cap on the kit sheet.
    StartInlineType(KeyAt),
    /// Update inline typing text draft and re-check font coverage.
    InlineTypeChanged(String),
    /// Commit inline typing (`Enter` closes; `Tab` advances to the next cap in reading order).
    CommitInlineType {
        advance: bool,
    },
    /// Cancel inline typing without creating an Undo step.
    CancelInlineType,
    /// Apply a quick script/Latin/Blank preset from the inline typing popover.
    InlineTypePreset(PrintChoice),
    /// Open floating right-click context menu on the kit sheet.
    OpenContextMenu {
        at: iced::Point,
        key: Option<KeyAt>,
    },
    /// Expand a submenu inside the right-click context menu.
    ContextMenuSub(Option<ContextSubmenu>),
    /// Close the right-click context menu.
    CloseContextMenu,
    /// Filter current selection down to a single functional group.
    KeepOnlyGroup(fusio_studio::kitting::KeyGroup),
    /// Select all keys on the sheet matching the first selected key's style, row, or size.
    SelectSame(SameKind),
    /// Open or close the `+ Cap` quick-add popover on the kit sheet.
    ToggleAddCap,
    /// Update the legend text in the `+ Cap` popover.
    AddCapLegend(String),
    /// Pick a ranked `(width, height, row, shape)` candidate (and optional legend) in `+ Cap`.
    AddCapCandidate {
        legend: Option<String>,
        w: f64,
        h: f64,
        row: fusio_core::profile::SculptRow,
        shape: Option<fusio_core::profile::CapShape>,
    },
    /// Update custom width input in `+ Cap`.
    AddCapWidth(String),
    /// Change sculpt row in `+ Cap`.
    AddCapRow(fusio_core::profile::SculptRow),
    /// Change style in `+ Cap`.
    AddCapStyle(String),
    /// Commit the new cap in `+ Cap` (stays ready for the next cap).
    CommitAddCap,

    /// The next one of the grids that keys stop on.
    Snap,
    /// Work on the colourway whose picture was clicked.
    ShowColourway(String),
    /// See a colourway, wherever it is, and work on it.
    FindColourway(String),
    /// Begin another colourway, which looks like the one that shows.
    TryAnother,
    /// Compare the colourways by their keyboards or by their kit sheets.
    Compare(Compared),
    /// So large may the picture of a colourway be, with so many beside each other.
    AttemptSized(Size, usize),
    /// The keyset's keyboard at this place.
    ShowBoard(usize),
    /// See a keyboard by its name, and what there is to do about a seat of it.
    ShowSeat(String, Option<String>),
    Resize(pane_grid::ResizeEvent),
    Undo,
    Redo,
    /// Write what has changed, if nothing has changed since this was asked for.
    Save(u64),
    /// Others have changed something on disk.
    Follow(Change),
    /// See the first screen again.
    Projects,
    /// See the settings.
    Settings,
    /// See another part of the studio.
    Go(Tab),
    /// Render what is out of date, wherever this is asked for.
    Render,
    /// Draw again after that has failed.
    DrawAgain,
    InBoards(boards::Message),
    InIso(iso::Message),
    InKitBuilder(kit_builder::Message),
    InLegends(legends::Message),
    InRender(render::Message),
    InImport(import::Message),
    /// A file was dropped on the window that is no project.
    Dropped(PathBuf),
    /// The system's window for files is closed, and this comes of it if one was chosen.
    Asked(Option<Box<Message>>),
    Drawn(Done),
    /// What the files came to after so many moves of the pointer.
    Loaded(u64, Arc<Result<Compiled, String>>),
    /// So many pixels of the screen are one of the window.
    /// Open the `Ctrl+K` command palette.
    OpenPalette,
    ClosePalette,
    PaletteQuery(String),
    PaletteChip(String),
    PaletteMove(isize),
    PaletteRun(usize),
    PaletteRunCurrent,
    /// Open a documentation URL in the system browser.
    OpenUrl(&'static str),
    Scaled(f32),
}

/// Which drag something is about, by [`Studio::grip`] when it began. The pointer moves many times in a
/// moment, so it may still say where it drags something that was let go for it.
pub type Grip = u64;

/// Something that takes time, to be done beside the window's own work. It tells what it finds as often
/// as it wants.
pub type Work = Box<dyn FnOnce(&mut dyn FnMut(Message)) + Send>;

/// Where somebody has done something last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Used {
    Sheet,
    Panel,
    /// They have typed there, and maybe go on.
    Field,
}

/// What the pointer drags is loaded beside the window's own work, because the pointer moves more often
/// than all of a project can be loaded. What has moved meanwhile is loaded after it, once. Whatever
/// else happens is about what the files say by then, so before that the last moves are loaded at once.
#[derive(Debug, Clone, Copy, Default)]
struct Moves {
    made: u64,
    /// So many of them are in what shows.
    loaded: u64,
    is_loading: bool,
}

/// A part of the split view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Sheet,
    Keyboard,
}

/// Active board-usage isolation filter above the kit sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardIsolation {
    /// Caps used by two or more placements.
    SharedCore,
    /// Caps used exclusively by this placement and no other.
    BoardOnly(String),
}

/// Destination for moving selected caps between kits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveDestination {
    Kit(String),
    NewKit,
}

/// How left-dragging and arrow keys behave on the kit sheet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SheetMode {
    /// Dragging draws a selection box (even starting on a cap); arrow keys navigate selection.
    #[default]
    Select,
    /// Dragging moves selected caps; arrow keys nudge selected caps.
    Arrange,
}

/// What the right inspector shows when no keys are selected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CaseFocus {
    #[default]
    None,
    /// The active keyboard's case is selected in Kits & Colours.
    Selected,
}

impl CaseFocus {
    #[must_use]
    pub const fn is_selected(self) -> bool {
        matches!(self, Self::Selected)
    }
}

/// Which part of selected caps a click on a palette colour modifies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColourTarget {
    #[default]
    Caps,
    Letters,
}

/// How custom text in the Inspector `Prints` block is distributed across multiple selected caps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CustomPrintMode {
    #[default]
    OnePerCap,
    SameOnAll,
}

/// Action chosen in the Inspector `Prints` block or inline typing popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintChoice {
    Latin,
    Script(fusio_core::surface::legends::Script),
    ScriptOnly(bool),
    SmallKana(bool),
    Modifier(fusio_core::surface::legends::ModifierForm),
    Blank,
    ResetToKit,
    ApplyToWholeKit,
}

/// State of the `Your own` custom text entry in the Inspector `Prints` block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomPrintState {
    pub open: bool,
    pub text: String,
    pub mode: CustomPrintMode,
    pub warning: Option<String>,
    /// Original `prints` values of the selected keys when custom typing began, so backspacing or
    /// clearing restores trailing caps cleanly.
    pub baseline: Vec<(KeyRef, Option<fusio_core::schema::KeyPrints>)>,
}

/// Floating inline typing popover anchored under a double-clicked cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineType {
    pub key: KeyAt,
    pub text: String,
    pub warning: Option<String>,
}

/// Widget ID for focusing the double-click inline text input.
pub const INLINE_TYPE_ID: &str = "inline-cap-type-input";
/// Widget ID for focusing the `+ Cap` quick-add legend input.
pub const ADD_CAP_INPUT_ID: &str = "add-cap-legend-input";

/// Submenus inside the right-click context menu on the kit sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextSubmenu {
    Print,
    Style,
    SelectSame,
    MoveToKit,
}

/// Property to match when choosing `Select the Same` from the right-click menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameKind {
    Style,
    Row,
    Size,
}

/// Open right-click context menu anchored at a point on the kit sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContextMenu {
    pub at: iced::Point,
    pub submenu: Option<ContextSubmenu>,
}

/// Open `+ Cap` quick-add popover state.
#[derive(Debug, Clone, PartialEq)]
pub struct AddCapPopover {
    pub legend: String,
    pub w: f64,
    pub h: f64,
    pub row: fusio_core::profile::SculptRow,
    pub shape: Option<fusio_core::profile::CapShape>,
    pub style: String,
    pub custom_w: String,
}

/// User preferences for kitting workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KittingPrefs {
    /// Whether `+ Scaffold` defaults to adding only missing caps (`true`) vs full standalone kits.
    pub preset_only_missing: bool,
    /// Whether moving caps between kits automatically closes gaps in the source kit.
    pub auto_tidy_on_move: bool,
}

impl Default for KittingPrefs {
    fn default() -> Self {
        Self {
            preset_only_missing: true,
            auto_tidy_on_move: true,
        }
    }
}

pub struct Studio {
    pub tokens: &'static Tokens,
    pub project: Project,
    pub tab: Tab,
    pub boards: Boards,
    pub iso: IsoBuilder,
    pub kit_builder: KitBuilder,
    pub legends: Legends,
    pub render: Render,
    pub import: Import,
    /// What is to be done beside the window's own work, until somebody begins with it.
    work: Vec<Work>,
    /// The system's window for files, until somebody opens it.
    dialog: Option<Task<Message>>,
    /// Whether that is open, or the one for folders. All that can open one share this.
    pub is_asking: Rc<Cell<bool>>,
    last_used: Used,
    /// Counts what the pointer dragged and was let go for it.
    pub grip: Grip,
    /// Counts what is asked to be saved.
    changes: u64,
    /// Why something could not be saved.
    pub unsaved: Option<String>,
    /// Counts how often fonts, icons and novelties may have changed.
    pub assets: u64,
    /// What the files come to.
    pub compiled: Compiled,
    moves: Moves,
    /// The keyset to show: the last one that could be loaded.
    pub keyset: Arc<Keyset>,
    pub looks: Arc<Looks>,
    /// The names of the novelties in the project's folder.
    pub novelties: Vec<String>,
    /// The colourway that shows. Changes to colours are to this one.
    pub colourway: String,
    pub attempts: Attempts,
    pub compared: Compared,
    /// The keyboard that shows, by its place among the keyset's.
    pub placement: usize,
    pub panes: pane_grid::State<Part>,
    /// The grid that keys stop on, in units.
    pub snap: Option<f64>,
    pub panel: Option<Panel>,
    pub typing: Option<Typing>,
    /// Counts what is typed.
    typed: u64,
    /// What a change that is going on is called when it is kept.
    going_on: String,
    pub shown: Shown,
    /// In their order on the sheet, each once.
    pub selected: Vec<KeyAt>,
    /// The kit that is worked on.
    pub kit: usize,
    /// The ids of the kits that do not show on the sheet.
    pub hidden: BTreeSet<String>,
    /// User preferences for kitting workflows (dedup presets, auto-tidy on move).
    pub kitting: KittingPrefs,
    /// Whether dragging on the sheet selects (`Select`, default) or moves caps (`Arrange`).
    pub sheet_mode: SheetMode,
    /// Whether clicking a palette colour while caps are selected colours caps or letters.
    pub colour_target: ColourTarget,
    /// Whether the active keyboard's case is selected in Kits & Colours.
    pub selected_case: CaseFocus,
    /// Palette colour currently hovered while caps are selected (live preview without Undo).
    pub hover_colour: Option<String>,
    /// Style currently hovered while caps are selected (live preview without Undo).
    pub hover_style: Option<String>,
    /// Current keyboard modifier state (for Shift-clicking group chips).
    pub modifiers: keyboard::Modifiers,
    /// State of the `Your own` custom text input inside the Inspector `Prints` block.
    pub custom_print: CustomPrintState,
    /// Floating inline typing popover opened by double-clicking a cap on the sheet.
    pub inline_type: Option<InlineType>,
    /// Floating right-click context menu on the kit sheet.
    pub context_menu: Option<ContextMenu>,
    /// Floating `+ Cap` quick-add popover on the kit sheet.
    pub add_cap: Option<AddCapPopover>,
    /// Widget ID to focus on the next frame (such as the inline typing input).
    pub(crate) pending_focus: Option<&'static str>,
    /// Relative scroll offset to snap the command palette list to on the next `update`.
    pub(crate) pending_palette_scroll: Option<f32>,
    /// Text queued to copy to the system clipboard on the next `update`.
    pub(crate) pending_clipboard: Option<String>,
    /// `Ctrl+K` command palette state.
    pub palette: PaletteState,
    /// Active board-usage isolation filter on the kit sheet.
    pub isolation: Option<BoardIsolation>,
    /// Precomputed shared-core and per-board exclusive caps, refreshed only when `keyset` changes.
    pub board_usage: fusio_studio::kitting::BoardUsage,
    /// Staged move destination in the Inspector `KIT MEMBERSHIP` section.
    pub move_target: Option<MoveDestination>,
    /// Sidebar kit drop target currently hovered during a sheet drag.
    pub hovered_kit_drop: Option<MoveDestination>,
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
    pub sheet_size: Size,
    board_size: Size,
    pub sheet: Option<Arc<Sheet>>,
    pub board: Option<Arc<Board>>,
    drawing_sheet: bool,
    drawing_board: bool,
    pub failed: Option<String>,
    /// The caps on the sheet, until one of them moves.
    pub caps: canvas::Cache,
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
        let board_usage = fusio_studio::kitting::board_usage(&keyset);
        let mut studio = Self {
            tokens,
            project,
            tab: Tab::default(),
            boards: Boards::default(),
            iso: IsoBuilder::default(),
            kit_builder: KitBuilder::default(),
            legends: Legends::default(),
            render: Render::default(),
            import: Import::default(),
            work: Vec::new(),
            dialog: None,
            is_asking: Rc::default(),
            last_used: Used::Sheet,
            grip: 0,
            changes: 0,
            unsaved: None,
            assets: 0,
            looks: Arc::new(compiled.looks.clone()),
            novelties: Vec::new(),
            colourway: DEFAULT_COLOURWAY.to_owned(),
            attempts: Attempts::default(),
            compared: Compared::default(),
            placement: 0,
            panes: pane_grid::State::with_configuration(pane_grid::Configuration::Split {
                axis: pane_grid::Axis::Horizontal,
                ratio: 0.56,
                a: Box::new(pane_grid::Configuration::Pane(Part::Sheet)),
                b: Box::new(pane_grid::Configuration::Pane(Part::Keyboard)),
            }),
            snap: Some(GRID),
            panel: None,
            typing: None,
            typed: 0,
            going_on: String::new(),
            compiled,
            moves: Moves::default(),
            keyset,
            shown: Shown::Split,
            selected: Vec::new(),
            kit: 0,
            hidden: BTreeSet::new(),
            kitting: KittingPrefs::default(),
            sheet_mode: SheetMode::default(),
            colour_target: ColourTarget::default(),
            selected_case: CaseFocus::None,
            hover_colour: None,
            hover_style: None,
            modifiers: keyboard::Modifiers::default(),
            custom_print: CustomPrintState::default(),
            inline_type: None,
            context_menu: None,
            add_cap: None,
            pending_focus: None,
            pending_palette_scroll: None,
            pending_clipboard: None,
            palette: PaletteState::default(),
            isolation: None,
            board_usage,
            move_target: None,
            hovered_kit_drop: None,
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
        studio.find_novelties();
        studio.find_overlaps();
        Ok(studio)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let before = (self.changes, self.typed);
        self.hear(message);
        let load = self.next_load().map(beside);
        let seek = self.seek();
        let after = |pause: Duration, message| {
            beside(move || {
                thread::sleep(pause);
                message
            })
        };
        let save = (self.changes != before.0).then(|| after(PAUSE, Message::Save(self.changes)));
        let rest = (self.typed != before.1).then(|| after(REST, Message::Rest(self.typed)));
        let waits = [save, rest].into_iter().flatten();
        let work = std::mem::take(&mut self.work).into_iter();
        let work = work.map(beside_with_news);
        let dialog = self.dialog.take().unwrap_or_else(Task::none);
        let focus = self
            .pending_focus
            .take()
            .map_or_else(Task::none, |id| operation::focus(iced::widget::Id::new(id)));
        let palette_scroll = self
            .pending_palette_scroll
            .take()
            .map_or_else(Task::none, |y| {
                operation::snap_to(palette::LIST_ID, RelativeOffset { x: 0.0, y })
            });
        let clipboard = self
            .pending_clipboard
            .take()
            .map_or_else(Task::none, iced::clipboard::write);
        let rest =
            load.into_iter()
                .chain([seek, dialog, focus, palette_scroll, clipboard, self.jobs()]);
        Task::batch(waits.chain(work).chain(rest))
    }

    /// Let somebody choose a file in the system's own window. There is one at a time: whoever clicks
    /// again while it is open finds that one.
    pub fn ask<F>(
        &mut self,
        open: impl FnOnce() -> F,
        then: impl FnOnce(PathBuf) -> Message + Send + 'static,
    ) where
        F: Future<Output = Option<rfd::FileHandle>> + Send + 'static,
    {
        if !self.is_asking.replace(true) {
            self.dialog = Some(Task::perform(shown(open), |file| {
                Message::Asked(file.map(|file| Box::new(then(file.path().to_owned()))))
            }));
        }
    }

    /// Do something beside the window's own work, and let it tell what comes of it.
    pub fn later(&mut self, work: impl FnOnce(&mut dyn FnMut(Message)) + Send + 'static) {
        self.work.push(Box::new(work));
    }

    /// What nobody has begun with, for tests.
    #[cfg(test)]
    pub fn take_work(&mut self) -> Vec<Work> {
        std::mem::take(&mut self.work)
    }

    /// How it is looked at now, for the next time.
    pub fn session(&self) -> Session {
        let named = |kit: usize| Some(self.keyset.kits.get(kit)?.id.clone());
        let split = match self.panes.layout() {
            pane_grid::Node::Split { ratio, .. } => Some(*ratio),
            pane_grid::Node::Pane(_) => None,
        };
        let view = self.camera.filter(|_| !self.fitted).map(|camera| View {
            middle: [camera.middle.x, camera.middle.y],
            zoom: camera.zoom,
        });
        let keys = self.selected_keys().into_iter();
        let keys: Vec<_> = keys.map(|at| (at.kit, at.key)).collect();
        let placement = self.keyset.placements.get(self.placement);
        Session {
            tab: self.tab,
            shown: self.shown,
            hidden: self.hidden.clone(),
            kit: named(self.kit),
            colourway: Some(self.colourway.clone()),
            board: placement.map(|placement| placement.name.clone()),
            split,
            view,
            selected: (!keys.is_empty()).then(|| Selected {
                keys,
                mark: self.project.mark(),
            }),
        }
    }

    /// Go on as it was looked at the last time, as far as all that is still there.
    pub fn resume(&mut self, session: Session) {
        let has = |name: &String| self.keyset.colourway_names().contains(&&**name);
        if let Some(colourway) = session.colourway.filter(has) {
            self.colourway = colourway;
            self.recompile();
        }
        let keyset = Arc::clone(&self.keyset);
        let place_of = |id: &str| keyset.kits.iter().position(|kit| kit.id == id);
        let board = session.board.as_deref();
        let mut boards = keyset.placements.iter();
        self.placement = boards
            .position(|own| Some(&*own.name) == board)
            .unwrap_or_default();
        self.hidden = session.hidden;
        self.hidden.retain(|id| place_of(id).is_some());
        self.kit = session
            .kit
            .as_deref()
            .and_then(place_of)
            .unwrap_or_default();
        let ratio = session.split.filter(|ratio| (0.05..=0.95).contains(ratio));
        if let (Some(ratio), pane_grid::Node::Split { id, .. }) = (ratio, self.panes.layout()) {
            let id = *id;
            self.panes.resize(id, ratio);
        }
        if let Some(view) = session.view {
            let [x, y] = view.middle;
            let camera = Camera::at((x, y).into(), view.zoom);
            // If the kits are somewhere else now, there would be nothing to see.
            let area = self.sheet_area().inflate(1.0, 1.0);
            if let Some(camera) = camera.filter(|camera| area.contains(camera.middle)) {
                self.look_at(camera);
            }
        }
        let selected = session.selected;
        if let Some(selected) = selected.filter(|own| own.mark == self.project.mark()) {
            let keys = selected.keys.into_iter();
            let keys = keys.filter_map(|(kit, key)| Some(self.key_at(&KeyRef { kit, key })?.0));
            let mut keys: Vec<KeyAt> = keys.filter(|at| self.shows(at.kit)).collect();
            keys.sort_unstable();
            keys.dedup();
            self.selected = keys;
        }
        self.show(session.shown);
        self.go(session.tab);
    }

    /// Leave the project, with everything saved. Whether that is possible: if something could not be
    /// saved it is not, and whoever tries it again knows.
    pub fn finish(&mut self) -> bool {
        if let Some(why) = self.render.asks_before_it_ends() {
            self.refused = Some(why.to_owned());
            return false;
        }
        let was_told = self.unsaved.is_some();
        self.leave_off();
        self.save();
        self.unsaved.is_none() || was_told
    }

    /// Be done with what is typed and dragged.
    pub fn leave_off(&mut self) {
        self.finish_typing();
        self.let_go();
    }

    /// Leave what is dragged where it is, whatever the pointer still says about it.
    fn let_go(&mut self) {
        self.hovered_kit_drop = None;
        self.legends.leave_art();
        if self.project.history().is_live() {
            self.keep_going_on();
            self.grip += 1;
        }
    }

    /// Whether something lies over all of the project that has to be done with first.
    pub fn is_covered(&self) -> bool {
        self.import.is_open || self.render.export.is_open || self.palette.open
    }

    /// Show the window in other colours.
    pub fn wear(&mut self, tokens: &'static Tokens) {
        self.tokens = tokens;
        self.caps.clear();
    }

    fn jobs(&mut self) -> Task<Message> {
        let jobs = std::iter::from_fn(|| self.next_job());
        let tasks: Vec<_> = jobs
            .map(|job| beside(move || Message::Drawn(job.run())))
            .collect();
        Task::batch(tasks)
    }

    /// Do what a message says, with all that comes of it at once.
    pub fn change(&mut self, message: Message) {
        self.hear(message);
        self.catch_up();
    }

    fn hear(&mut self, message: Message) {
        // Whoever clicks a picture sees it, and does not want it to move.
        let was_clicked = matches!(message, Message::ShowColourway(_));
        let before = self.place();
        self.make(message);
        self.follow_boards();
        self.attempts.is_sought |= !was_clicked && self.place() != before;
    }

    /// Where the colourway that shows is among the others.
    fn place(&self) -> Option<usize> {
        let mut names = self.keyset.colourway_names().into_iter();
        names.position(|name| name == self.colourway)
    }

    /// Bring the colourway that is worked on into view, if it may be out of it.
    fn seek(&mut self) -> Task<Message> {
        if let Some(y) = self.sought_card() {
            return operation::snap_to(boards::CARDS, RelativeOffset { x: 0.0, y });
        }
        if self.shown != Shown::Compare || !std::mem::take(&mut self.attempts.is_sought) {
            return Task::none();
        }
        let y = self.attempts.how_far(&self.colourway).unwrap_or_default();
        operation::snap_to(compare::ATTEMPTS, RelativeOffset { x: 0.0, y })
    }

    /// Be done with what was going on, if somebody goes on with something else. What that is about may
    /// have another name then.
    fn go_on_with(&mut self, message: &mut Message) {
        if message.is_passive() {
            return;
        }
        self.refused = None;
        self.news = None;
        let goes_on =
            |typing: &Typing| matches!(message, Message::Type(field, _) if *field == typing.field);
        if !self.typing.as_ref().is_some_and(goes_on) {
            if let Some(renaming) = self.finish_typing() {
                message.follow(&renaming);
            }
            // Undo takes back what is dragged.
            if !message.is_of_a_drag() && !matches!(message, Message::Undo) {
                self.let_go();
            }
        }
        self.last_used = self.used_by(message);
    }

    /// Where somebody does this.
    fn used_by(&self, message: &Message) -> Used {
        match message {
            Message::Type(..)
            | Message::Submit
            | Message::CustomPrintChanged(_)
            | Message::CommitCustomPrint
            | Message::InlineTypeChanged(_)
            | Message::AddCapLegend(_)
            | Message::AddCapWidth(_)
            | Message::InIso(
                iso::Message::KitName(_)
                | iso::Message::CustomName(_)
                | iso::Message::CustomLegend(_),
            )
            | Message::InKitBuilder(
                kit_builder::Message::KitName(_) | kit_builder::Message::Search(_),
            ) => Used::Field,
            Message::Leave
                if self.panel == Some(Panel::AddKit(AddKitTab::RegionalIso))
                    && self.iso.custom_editor.is_some() =>
            {
                Used::Panel
            }
            Message::Select(_)
            | Message::SelectKit(_)
            | Message::ShowKey(_)
            | Message::Drag(..)
            | Message::Drop
            | Message::ClosePanel
            | Message::Leave => Used::Sheet,
            // These are keys as well, which people press wherever they are.
            Message::SelectAll
            | Message::Duplicate
            | Message::Delete
            | Message::Nudge(_)
            | Message::Undo
            | Message::Redo
            | Message::Fit => self.last_used,
            Message::Open(_)
            | Message::OpenColour(_)
            | Message::OpenStyle(_)
            | Message::InIso(_)
            | Message::InKitBuilder(_) => Used::Panel,
            _ if self.panel.is_some() => Used::Panel,
            _ => Used::Sheet,
        }
    }

    /// Whether this is about a drag that is over.
    fn is_late(&self, message: &Message) -> bool {
        matches!(message, Message::Drag(grip, _)
            | Message::PickColour(grip, _)
            | Message::InLegends(legends::Message::Drag(grip, _)) if *grip != self.grip)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "top-level UI message dispatch delegates to focused handlers"
    )]
    fn make(&mut self, mut message: Message) {
        if self.is_late(&message) {
            return;
        }
        if !message.is_a_move() && !matches!(message, Message::Drawn(_) | Message::Loaded(..)) {
            self.catch_up();
        }
        self.go_on_with(&mut message);
        match message {
            Message::Show(shown) => self.show(shown),
            Message::SheetSized(size) => {
                self.sheet_size = size;
                if self.fitted || self.camera.is_none() {
                    self.fit();
                }
            }
            Message::BoardSized(size) => self.board_size = size,
            Message::Look(camera) => {
                self.fitted = false;
                self.look_through(camera);
            }
            Message::Fit => self.fit(),
            Message::Select(keys) => self.select_keys(keys),
            Message::PresetOnlyMissing(only) => self.kitting.preset_only_missing = only,
            Message::SetAutoTidy(tidy) => self.kitting.auto_tidy_on_move = tidy,
            Message::SetMoveTarget(target) => self.move_target = target,
            Message::HoverKitDrop(target) => {
                // Only arm a sidebar drop target while an actual sheet drag is live.
                self.hovered_kit_drop = target.filter(|_| self.project.history().is_live());
            }
            Message::LeaveKitDrop(dest) => {
                if self.hovered_kit_drop.as_ref() == Some(&dest) {
                    self.hovered_kit_drop = None;
                }
            }
            Message::IsolateByBoard(isolation) => self.isolate_by_board(isolation),
            Message::OpenBoardQuestion(board) => self.open_board_question(&board),
            Message::SetSheetMode(mode) => self.sheet_mode = mode,
            Message::SelectGroup(group) => self.select_group(group),
            Message::SelectCase => {
                if self.custom_print.open && self.project.history().is_live() {
                    self.keep_going_on();
                }
                self.selected.clear();
                self.move_target = None;
                self.hovered_kit_drop = None;
                self.hover_colour = None;
                self.hover_style = None;
                self.inline_type = None;
                self.add_cap = None;
                self.context_menu = None;
                self.custom_print = CustomPrintState::default();
                self.panel = None;
                self.selected_case = if self.keyset.placements.is_empty() {
                    CaseFocus::None
                } else {
                    CaseFocus::Selected
                };
                self.caps.clear();
            }
            Message::SetPlacementCase(case) => self.set_placement_case(case),
            Message::SetColourTarget(target) => self.colour_target = target,
            Message::ApplyColourToSelection(name) => self.apply_colour_to_selection(&name),
            Message::ApplyStyleToSelection(name) => {
                self.context_menu = None;
                self.apply_style_to_selection(&name);
            }
            Message::HoverColour(name) => {
                self.hover_colour = name.filter(|_| !self.selected.is_empty());
            }
            Message::LeaveColour(name) => {
                if self.hover_colour.as_deref() == Some(name.as_str()) {
                    self.hover_colour = None;
                }
            }
            Message::HoverStyle(name) => {
                self.hover_style = name.filter(|_| !self.selected.is_empty());
            }
            Message::LeaveStyle(name) => {
                if self.hover_style.as_deref() == Some(name.as_str()) {
                    self.hover_style = None;
                }
            }
            Message::ModifiersChanged(mods) => self.modifiers = mods,
            Message::SetSelectedPrints(_)
            | Message::ToggleCustomPrint(_)
            | Message::SetCustomPrintMode(_)
            | Message::CustomPrintChanged(_)
            | Message::CommitCustomPrint
            | Message::StartInlineType(_)
            | Message::InlineTypeChanged(_)
            | Message::CommitInlineType { .. }
            | Message::CancelInlineType
            | Message::InlineTypePreset(_)
            | Message::OpenContextMenu { .. }
            | Message::ContextMenuSub(_)
            | Message::CloseContextMenu
            | Message::KeepOnlyGroup(_)
            | Message::SelectSame(_)
            | Message::ToggleAddCap
            | Message::AddCapLegend(_)
            | Message::AddCapCandidate { .. }
            | Message::AddCapWidth(_)
            | Message::AddCapRow(_)
            | Message::AddCapStyle(_)
            | Message::CommitAddCap => self.make_sheet_popover(message),
            // Whoever types goes on with that, and it is kept after a while.
            Message::LetGo if self.typing.is_none() => self.let_go(),
            Message::Save(change) if change == self.changes => self.save(),
            // If somebody types no more, what goes on is something else, such as a drag.
            Message::Rest(typed) if typed == self.typed => {
                if self.typing.is_some() {
                    self.keep_going_on();
                } else if self.custom_print.open && self.project.history().is_live() {
                    self.keep_going_on();
                    self.capture_custom_print_baseline();
                }
            }
            Message::Snap => {
                self.snap = match self.snap {
                    Some(snap) if snap > 0.2 => Some(GRID / 2.0),
                    Some(_) => None,
                    None => Some(GRID),
                }
            }
            Message::Resize(split) => self.panes.resize(split.split, split.ratio),
            Message::Open(panel) => self.panel = Some(panel),
            Message::OpenColour(name) => {
                let colour = self
                    .keyset
                    .palette
                    .get(&name)
                    .map(|colour| colour.hex.into());
                self.panel = colour.map(|hsv| Panel::Colour { name, hsv });
            }
            Message::OpenStyle(name) => self.panel = Some(Panel::Style { name }),
            Message::ClosePanel => {
                self.iso.custom_editor = None;
                self.panel = None;
            }
            Message::Leave => self.leave(),
            Message::Follow(change) => {
                let reloaded = self.project.follow(change);
                self.told_of(&reloaded);
            }
            Message::Drawn(done) => self.drawn(done),
            Message::Loaded(moves, compiled) => {
                self.moves.is_loading = false;
                if moves > self.moves.loaded {
                    self.loaded(moves, Result::clone(&compiled));
                }
            }
            Message::DrawAgain => {
                self.failed = None;
                self.recompile();
            }
            Message::Scaled(scale) => {
                self.scale = scale;
                self.caps.clear();
                if self.fitted {
                    self.fit();
                }
                self.draw_view();
            }
            Message::OpenPalette => {
                self.inline_type = None;
                self.add_cap = None;
                self.context_menu = None;
                self.palette.open = true;
                self.palette.query.clear();
                self.palette.cursor = 0;
                self.pending_focus = Some(palette::SEARCH_ID);
                self.pending_palette_scroll = Some(0.0);
            }
            Message::ClosePalette => {
                self.palette.open = false;
            }
            Message::PaletteQuery(query) => {
                self.palette.query = query;
                self.palette.cursor = 0;
                self.pending_palette_scroll = Some(0.0);
            }
            Message::PaletteChip(query) => {
                self.palette.query = query;
                self.palette.cursor = 0;
                self.pending_focus = Some(palette::SEARCH_ID);
                self.pending_palette_scroll = Some(0.0);
            }
            Message::PaletteMove(delta) => {
                let len = palette::items_for(self, &self.palette.query).len();
                if len > 0 {
                    let cur = self.palette.cursor.min(len - 1).cast_signed();
                    let next = (cur + delta).rem_euclid(len.cast_signed()).cast_unsigned();
                    self.palette.cursor = next;
                    let y = if len <= 1 {
                        0.0
                    } else {
                        next as f32 / (len - 1) as f32
                    };
                    self.pending_palette_scroll = Some(y);
                }
            }
            Message::PaletteRun(idx) => {
                let action = palette::items_for(self, &self.palette.query)
                    .get(idx)
                    .map(|item| item.action.clone());
                self.palette.open = false;
                if let Some(action) = action {
                    self.run_palette_action(action);
                }
            }
            Message::PaletteRunCurrent => {
                let items = palette::items_for(self, &self.palette.query);
                let idx = self.palette.cursor.min(items.len().saturating_sub(1));
                let action = items.get(idx).map(|item| item.action.clone());
                self.palette.open = false;
                if let Some(action) = action {
                    self.run_palette_action(action);
                }
            }
            Message::OpenUrl(url) => open_url_nonblocking(url),
            _ => self.change_files(message),
        }
    }

    fn make_sheet_popover(&mut self, message: Message) {
        match message {
            Message::SetSelectedPrints(choice) => self.set_selected_prints(choice),
            Message::ToggleCustomPrint(open) => {
                self.context_menu = None;
                if !open && self.custom_print.open && self.project.history().is_live() {
                    self.keep_going_on();
                }
                self.custom_print.open = open;
                self.custom_print.warning = None;
                if open {
                    self.panel = None;
                    self.capture_custom_print_baseline();
                    self.custom_print.text = if self.selected.len() == 1 {
                        self.entry(self.selected[0])
                            .and_then(|e| e.prints.as_ref()?.text.clone())
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                }
            }
            Message::SetCustomPrintMode(mode) => {
                self.custom_print.mode = mode;
                if !self.custom_print.text.is_empty() {
                    let text = self.custom_print.text.clone();
                    self.apply_custom_print_text(&text);
                }
            }
            Message::CustomPrintChanged(text) => self.apply_custom_print_text(&text),
            Message::CommitCustomPrint => {
                self.keep_going_on();
                self.capture_custom_print_baseline();
            }
            Message::StartInlineType(key) => self.start_inline_type(key),
            Message::InlineTypeChanged(text) => self.inline_type_changed(text),
            Message::CommitInlineType { advance } => self.commit_inline_type(advance),
            Message::CancelInlineType => self.inline_type = None,
            Message::InlineTypePreset(choice) => {
                self.inline_type = None;
                self.context_menu = None;
                self.set_selected_prints(choice);
            }
            Message::OpenContextMenu { at, key } => self.open_context_menu(at, key),
            Message::ContextMenuSub(sub) => {
                if let Some(menu) = &mut self.context_menu {
                    menu.submenu = if menu.submenu == sub { None } else { sub };
                }
            }
            Message::CloseContextMenu => self.context_menu = None,
            Message::KeepOnlyGroup(group) => {
                self.context_menu = None;
                self.keep_only_group(group);
            }
            Message::SelectSame(kind) => {
                self.context_menu = None;
                self.select_same(kind);
            }
            Message::ToggleAddCap => self.toggle_add_cap(),
            Message::AddCapLegend(legend) => self.add_cap_legend_changed(legend),
            Message::AddCapCandidate {
                legend,
                w,
                h,
                row,
                shape,
            } => {
                if let Some(pop) = &mut self.add_cap {
                    if let Some(l) = legend {
                        pop.legend = l;
                    }
                    pop.w = w;
                    pop.h = h;
                    pop.row = row;
                    pop.shape = shape;
                    pop.custom_w = format!("{w}");
                }
            }
            Message::AddCapWidth(text) => self.add_cap_width_changed(text),
            Message::AddCapRow(row) => {
                if let Some(pop) = &mut self.add_cap {
                    pop.row = row;
                }
            }
            Message::AddCapStyle(style) => {
                if let Some(pop) = &mut self.add_cap {
                    pop.style = style;
                }
            }
            Message::CommitAddCap => self.commit_add_cap(),
            _ => {}
        }
    }

    fn add_cap_width_changed(&mut self, text: String) {
        if let Some(pop) = &mut self.add_cap {
            if let Some(w) = crate::typing::number(&text).filter(|&v| v > 0.0 && v <= 12.0) {
                if (w - pop.w).abs() > 1e-6
                    && matches!(
                        pop.shape,
                        Some(
                            fusio_core::profile::CapShape::Iso
                                | fusio_core::profile::CapShape::BigEnter
                        )
                    )
                {
                    pop.h = 1.0;
                    pop.shape = None;
                }
                pop.w = w;
            }
            pop.custom_w = text;
        }
    }

    pub(crate) fn select_keys(&mut self, keys: Vec<KeyAt>) {
        self.see_keys();
        self.set_selected_keys(keys);
    }

    pub(crate) fn set_selected_keys(&mut self, mut keys: Vec<KeyAt>) {
        keys.retain(|&at| spatial::has(&self.keyset, at));
        keys.sort_unstable();
        keys.dedup();
        if let Some(first) = keys.first() {
            self.kit = first.kit;
        }
        let kits: BTreeSet<usize> = keys.iter().map(|at| at.kit).collect();
        for kit in kits {
            self.reveal(kit);
        }
        self.selected = keys;
        self.selected_case = CaseFocus::None;
        self.move_target = None;
        self.hovered_kit_drop = None;
        self.inline_type = None;
        self.context_menu = None;
        if self.custom_print.open && self.project.history().is_live() {
            self.keep_going_on();
        }
        self.custom_print = CustomPrintState::default();
        if self.selected.len() == 1
            && let Some(text) = self
                .entry(self.selected[0])
                .and_then(|e| e.prints.as_ref()?.text.clone())
                .filter(|t| !t.is_empty())
        {
            self.custom_print.open = true;
            self.custom_print.text = text;
            self.capture_custom_print_baseline();
        }
        if self.selected.is_empty() {
            self.hover_colour = None;
            self.hover_style = None;
        }
        self.caps.clear();
    }

    pub(crate) fn capture_custom_print_baseline(&mut self) {
        self.custom_print.baseline = self
            .selected
            .iter()
            .map(|&at| {
                (
                    at.in_file(&self.keyset),
                    self.entry(at).and_then(|e| e.prints.clone()),
                )
            })
            .collect();
    }

    fn run_palette_action(&mut self, action: Message) {
        match &action {
            Message::Duplicate | Message::Delete | Message::SetSelectedPrints(_)
                if self.tab != Tab::Kits || self.shown == Shown::Keyboard =>
            {
                return;
            }
            Message::Show(_)
            | Message::ShowBoard(_)
            | Message::SelectCase
            | Message::ToggleAddCap
            | Message::SelectGroup(..)
            | Message::SetSheetMode(_)
            | Message::ShowKit(_)
            | Message::AddEmptyKit
            | Message::TryAnother
            | Message::InIso(iso::Message::Open)
            | Message::InKitBuilder(kit_builder::Message::Open(_))
            | Message::Open(Panel::Colour { .. } | Panel::AddKit(_)) => {
                if self.tab != Tab::Kits {
                    self.go(Tab::Kits);
                }
                match &action {
                    Message::ToggleAddCap
                    | Message::SetSheetMode(_)
                    | Message::SelectGroup(..)
                    | Message::ShowKit(_)
                    | Message::AddEmptyKit
                        if matches!(self.shown, Shown::Keyboard | Shown::Compare) =>
                    {
                        self.shown = if self.keyset.placements.is_empty() {
                            Shown::Sheet
                        } else {
                            Shown::Split
                        };
                    }
                    Message::SelectCase | Message::ShowBoard(_)
                        if matches!(self.shown, Shown::Sheet | Shown::Compare) =>
                    {
                        self.shown = Shown::Split;
                    }
                    Message::Open(Panel::Colour { .. }) if self.shown == Shown::Compare => {
                        self.shown = Shown::Split;
                    }
                    _ => {}
                }
            }
            Message::InBoards(_) if self.tab != Tab::Boards => {
                self.go(Tab::Boards);
            }
            Message::InLegends(_) if self.tab != Tab::Legends => {
                self.go(Tab::Legends);
            }
            _ => {}
        }
        self.hear(action);
    }

    fn leave(&mut self) {
        self.hovered_kit_drop = None;
        if self.palette.open {
            self.palette.open = false;
            return;
        }
        if crate::components::take_escape_closed_list() {
            return;
        }
        if self.inline_type.take().is_some() {
            return;
        }
        if self.context_menu.take().is_some() {
            return;
        }
        if self.add_cap.take().is_some() {
            return;
        }
        if self.import.is_open {
            self.import.is_open = false;
            return;
        }
        if self.render.export.is_open {
            self.in_render(render::Message::CloseExport);
            return;
        }
        if self.tab == Tab::Boards && self.panel.is_none() && self.leave_boards() {
            return;
        }
        if self.tab == Tab::Legends && self.panel.is_none() && self.leave_legends() {
            return;
        }
        if self.panel == Some(Panel::AddKit(AddKitTab::RegionalIso))
            && self.iso.custom_editor.take().is_some()
        {
            return;
        }
        if self.panel.take().is_none() {
            self.isolation = None;
            self.selected.clear();
            self.selected_case = CaseFocus::None;
            self.move_target = None;
            self.hover_colour = None;
            self.hover_style = None;
            self.caps.clear();
        }
    }

    /// What is for one part of the studio, or leads to another one.
    fn in_part(&mut self, message: Message) {
        match message {
            Message::Go(tab) => self.go(tab),
            Message::Render => self.render_outdated(),
            Message::InBoards(message) => self.in_boards(message),
            Message::InIso(message) => self.in_iso(message),
            Message::InKitBuilder(message) => self.in_kit_builder(message),
            Message::InLegends(message) => self.in_legends(message),
            Message::InRender(message) => self.in_render(message),
            Message::InImport(message) => self.in_import(message),
            Message::Dropped(_) if self.render.export.is_open => {}
            Message::Dropped(file) => match kind_of(&file).as_deref() {
                // What is open over everything takes other files.
                Some("svg" | "ttf" | "otf") if !self.import.is_open => {
                    self.go(Tab::Legends);
                    self.in_legends(legends::Message::Dropped(file));
                }
                Some(kind) if import::KLE_FILES.contains(&kind) => {
                    self.in_import(import::Message::Dropped(file));
                }
                _ => {}
            },
            Message::Asked(chosen) => {
                self.is_asking.set(false);
                if let Some(message) = chosen {
                    self.make(*message);
                }
            }
            _ => {}
        }
    }

    /// What shows another kit, key, keyboard or colourway.
    fn look_elsewhere(&mut self, message: Message) {
        match message {
            Message::ShowKit(kit) => {
                self.see_keys();
                self.show_kit(kit);
            }
            Message::ShowKey(at) => {
                self.see_keys();
                self.show_key(at);
            }
            Message::TurnKit(kit) => self.turn_kit(kit),
            Message::SelectKit(kit) => {
                self.see_keys();
                self.reveal(kit);
                let own = self.keyset.kits.get(kit);
                let keys = (0..own.map_or(0, |kit| kit.keys.len()))
                    .map(|key| KeyAt { kit, key })
                    .collect();
                self.select_keys(keys);
                self.kit = kit;
            }
            Message::ShowColourway(name) | Message::FindColourway(name) => {
                self.colourway = name;
                self.recompile();
            }
            Message::Compare(compared) => {
                self.compared = compared;
                self.attempts.clear();
                self.follow_attempts();
            }
            Message::AttemptSized(size, columns) => self.attempts.sized(size, columns),
            Message::ShowBoard(place) => self.show_board(place),
            Message::ShowSeat(board, seat) => {
                self.panel = None;
                self.go(Tab::Boards);
                self.show_seat(board, seat.as_deref());
            }
            _ => self.in_part(message),
        }
    }

    /// See another one of the keyset's keyboards.
    pub fn show_board(&mut self, place: usize) {
        self.placement = place;
        self.board = None;
        self.attempts.clear();
        self.follow_attempts();
    }

    /// What changes the project's files.
    fn change_files(&mut self, message: Message) {
        match message {
            Message::Type(field, text) => self.type_in(field, text),
            Message::PickColour(_, hsv) => self.pick(hsv),
            Message::AddColour => self.add_colour(),
            Message::AddStyle => self.add_style(),
            Message::TryAnother => self.try_another(),
            Message::AddPreset(preset) => {
                self.add_preset(preset, self.kitting.preset_only_missing);
            }
            Message::AddEmptyKit => self.add_empty_kit(),
            Message::ReorderKit(index, delta) => self.reorder_kit(index, delta),
            Message::MoveSelectedTo(dest) => {
                self.context_menu = None;
                self.move_selected_to(dest);
            }
            Message::Drag(_, by) => self.edit(true, |keys| Edit::MoveKeys {
                keys,
                by: [by.x, by.y],
            }),
            Message::Drop => {
                if let Some(dest) = self.hovered_kit_drop.take() {
                    // Discard the temporary live sheet-position drag so the move into `dest`
                    // commits cleanly as a single Undo step from pre-drag positions.
                    if self.project.history().is_live() {
                        let _ = self.project.undo();
                        self.grip += 1;
                        self.recompile();
                    }
                    self.move_selected_to(dest);
                } else {
                    self.keep_going_on();
                }
            }
            Message::KeepColour => self.keep_going_on(),
            Message::Edit(edit) => self.edit(false, |_| edit),
            // Nobody sees the keys anywhere else.
            Message::SelectAll | Message::Duplicate | Message::Delete | Message::Nudge(_)
                if self.tab != Tab::Kits => {}
            Message::SelectAll if self.shown != Shown::Compare => {
                let all = self.keys_on_sheet().map(|(at, _, _)| at).collect();
                self.select_keys(all);
            }
            Message::Duplicate if !self.selected.is_empty() => {
                self.context_menu = None;
                self.duplicate();
            }
            Message::Delete if !self.selected.is_empty() => {
                self.context_menu = None;
                if self.edited(false, Edit::DeleteKeys) {
                    self.selected.clear();
                }
            }
            Message::Nudge(by) if self.shown != Shown::Compare => match self.sheet_mode {
                SheetMode::Select => self.step_selection(by),
                SheetMode::Arrange if !self.selected.is_empty() => {
                    self.edit(false, |keys| Edit::MoveKeys { keys, by });
                }
                SheetMode::Arrange => {}
            },
            Message::Undo => {
                if let Some(reloaded) = self.project.undo() {
                    self.legends.leave_art();
                    self.grip += 1;
                    self.changes += 1;
                    self.recompile();
                    self.told_of(&reloaded);
                }
            }
            Message::Redo if self.project.redo() => {
                self.changes += 1;
                self.recompile();
            }
            _ => self.look_elsewhere(message),
        }
    }

    fn drawn(&mut self, done: Done) {
        let failed = match done {
            Done::Sheet(sheet) => {
                self.drawing_sheet = false;
                self.caps.clear();
                sheet.map(|sheet| self.sheet = Some(sheet))
            }
            Done::Board(placement, board) => {
                self.drawing_board = false;
                if placement == self.placement {
                    board.map(|board| self.board = Some(board))
                } else {
                    Ok(())
                }
            }
            Done::Attempt(name, picture) => {
                let (picture, error) = match picture {
                    Ok(picture) => (Some(picture), Ok(())),
                    Err(error) => (None, Err(error)),
                };
                self.attempts.drawn(&name, picture);
                error
            }
            Done::Legends(done) => {
                self.made_for_legends(done);
                Ok(())
            }
        };
        if let Err(error) = failed {
            self.failed = Some(error);
        }
    }

    /// Something that shows and is not drawn as it should be, if nobody draws it yet.
    pub fn next_job(&mut self) -> Option<Job> {
        if self.failed.is_some() {
            return None;
        }
        if self.tab == Tab::Legends
            && let Some(job) = self.next_in_legends()
        {
            return Some(Job::Legends(Box::new(job)));
        }
        if self.tab == Tab::Legends && self.project.history().is_live() {
            // What shows comes first while something is dragged. The others wait until it is dropped.
            return None;
        }
        if self.shown == Shown::Compare {
            let next = self
                .attempts
                .next_job(self.compared, self.placement, self.scale);
            if next.is_some() {
                return next;
            }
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
        // One whose layout has problems cannot be drawn.
        let has_board = self.compiled.boards.get(self.placement);
        let has_board = has_board.is_some_and(|board| board.layout.is_some());
        if !self.drawing_board && has_board && self.board_size.width > 0.0 {
            let drawn = self.board.as_ref().map(|board| &board.picture);
            // How large the keyboard is shows when it is drawn for the first time.
            let wanted = drawn.map_or(1.0, |board| self.board_scale(board));
            let look = self.board_look();
            let is_right = |board: &Picture| board.look == look && board.is_at(wanted);
            if !drawn.is_some_and(is_right) {
                self.drawing_board = true;
                let keyset = Arc::clone(&self.keyset);
                let preview_fill = self.preview_fill_style();
                return Some(Job::Board(
                    keyset,
                    self.placement,
                    wanted,
                    look,
                    preview_fill,
                ));
            }
        }
        None
    }

    fn board_look(&self) -> (u64, u64) {
        let fill_tag = self.preview_fill_style().map_or(0_u64, |idx| {
            (idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        });
        let place_tag = (self.placement as u64 + 1).wrapping_mul(0x517C_C1B7_2722_0A95);
        (self.looks.boards ^ fill_tag ^ place_tag, self.assets)
    }

    /// How many pixels a millimetre of the keyboard has, so that all of it is in its place.
    fn board_scale(&self, board: &Picture) -> f64 {
        Picture::scale_for(board.size_mm, self.board_size, self.scale)
    }

    fn look_through(&mut self, camera: Camera) {
        self.camera = Some(camera);
        self.caps.clear();
    }

    /// Look at the sheet in a way that somebody has chosen.
    pub fn look_at(&mut self, camera: Camera) {
        self.fitted = false;
        self.look_through(camera);
    }

    /// See a kit, and work on it.
    pub fn show_kit(&mut self, kit: usize) {
        let Some(own) = self.keyset.kits.get(kit) else {
            return;
        };
        let area = (own.bounds() + own.at.to_vec2()).inflate(1.75, 0.75);
        self.set_selected_keys(Vec::new());
        self.reveal(kit);
        self.kit = kit;
        self.look_at(Camera::on(area, self.sheet_size, self.scale));
    }

    /// Count something that was typed.
    pub fn typed(&mut self) {
        self.typed += 1;
    }

    fn fit(&mut self) {
        self.fitted = true;
        if self.sheet_size.width > 0.0 {
            self.look_through(Camera::on(
                self.sheet_area().inflate(0.75, 0.4),
                self.sheet_size,
                self.scale,
            ));
        }
    }

    /// Whether a kit is on the sheet, and not hidden there.
    pub fn shows(&self, kit: usize) -> bool {
        let kit = self.keyset.kits.get(kit);
        kit.is_some_and(|kit| !self.hidden.contains(&kit.id))
    }

    /// The keys that can be seen on the sheet, in the order that they are painted in.
    pub fn keys_on_sheet(&self) -> impl DoubleEndedIterator<Item = (KeyAt, &Kit, &Key)> {
        spatial::keys(&self.keyset).filter(|(_, kit, _)| !self.hidden.contains(&kit.id))
    }

    fn turn_kit(&mut self, kit: usize) {
        if !self.shows(kit) {
            self.reveal(kit);
            return;
        }
        let id = self.keyset.kits[kit].id.clone();
        self.hidden.insert(id);
        self.selected.retain(|at| at.kit != kit);
        self.sheet_changed();
    }

    /// Show a kit again that was hidden.
    pub fn reveal(&mut self, kit: usize) {
        let id = self.keyset.kits.get(kit).map(|kit| &kit.id);
        if id.is_some_and(|id| self.hidden.remove(id)) {
            self.sheet_changed();
        }
    }

    /// Other kits are on the sheet now. Whoever sees all of it still does.
    fn sheet_changed(&mut self) {
        self.caps.clear();
        if self.fitted {
            self.fit();
        }
    }

    /// What the kits lie on, with the keyset's margin round them, in units. Without those that are
    /// hidden, unless all are.
    pub fn sheet_area(&self) -> Rect {
        let kits = self.keyset.kits.iter();
        let is_empty = kits.clone().all(|kit| self.hidden.contains(&kit.id));
        let kits = kits.filter(|kit| is_empty || !self.hidden.contains(&kit.id));
        let boxes = kits.map(|kit| kit.bounds() + kit.at.to_vec2());
        let area = boxes.reduce(|a, b| a.union(b)).unwrap_or_default();
        area.inflate(self.keyset.margin, self.keyset.margin)
    }

    /// The kit that is worked on. `None` if the keyset has none.
    pub fn kit(&self) -> Option<&Kit> {
        self.keyset.kits.get(self.kit)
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

    /// What a key looks like, see [`Looks`].
    pub fn look(&self, at: KeyAt) -> u64 {
        self.looks.keys[at.kit][at.key]
    }

    /// Whether something still has to be saved.
    pub fn is_changed(&self) -> bool {
        !self.project.unsaved().is_empty()
    }

    pub fn save(&mut self) {
        let saved = self.project.save();
        let failed = saved.failed.first();
        self.unsaved = failed.map(|(file, error)| format!("{file} cannot be saved: {error}"));
        self.told_of(&saved.reloaded);
        self.look_for_pictures();
    }

    /// Go on with what others have changed.
    fn told_of(&mut self, reloaded: &Reloaded) {
        if reloaded.is_empty() {
            return;
        }
        // The keys of a kit may be others now, or have lost their form to somebody else.
        if let Some(typing) = &mut self.typing {
            let is_new = |kit: &str| reloaded.files.contains(&kit_path(kit));
            typing.forms.retain(|(at, _)| !is_new(&at.kit));
        }
        self.assets += u64::from(reloaded.assets);
        if reloaded.assets {
            self.find_novelties();
        }
        self.news = match (&reloaded.broken[..], &reloaded.files[..]) {
            ([], []) => self.news.take(),
            ([broken, ..], []) => Some(format!("{broken} has a mistake in it now")),
            _ if !reloaded.over.is_empty() => Some(format!(
                "{} has changed on disk, and so your own change there is a step back: {COMMAND} Z",
                reloaded.over.join(" and ")
            )),
            (_, [file]) => Some(format!("{file} has changed on disk")),
            (_, files) => Some(format!("{} files have changed on disk", files.len())),
        };
        self.recompile();
        self.look_for_pictures();
        self.look_at_import_again();
    }

    pub fn selected_keys(&self) -> Vec<KeyRef> {
        let keys = self.selected.iter();
        keys.map(|at| at.in_file(&self.keyset)).collect()
    }

    /// Make a change to the selected keys or anything else, for now or as a step. If it is about
    /// colours, it is to the colourway that shows.
    pub fn edit(&mut self, is_live: bool, edit: impl FnOnce(Vec<KeyRef>) -> Edit) {
        self.edited(is_live, edit);
    }

    /// The same, and whether it was possible. If not, `refused` says why.
    pub fn edited(&mut self, is_live: bool, edit: impl FnOnce(Vec<KeyRef>) -> Edit) -> bool {
        if !is_live {
            // It may come of something that ends while somebody types or drags.
            self.let_go();
        }
        let edit = edit(self.selected_keys()).in_colourway(&self.colourway);
        let done = if is_live {
            self.project.edit_live(&edit)
        } else {
            self.project.edit(&edit)
        };
        let is_done = done.is_ok();
        match done {
            Ok(()) => {
                if is_live {
                    self.going_on = edit.label();
                }
                self.changes += u64::from(!is_live);
                match edit {
                    Edit::AddColourway { name, .. } => self.colourway = name,
                    Edit::RenameColourway { name, new } if name == self.colourway => {
                        self.colourway = new;
                    }
                    Edit::RenamePlacement { name, new } => self.boards.renamed(&name, &new),
                    Edit::UseColourway(_) => DEFAULT_COLOURWAY.clone_into(&mut self.colourway),
                    Edit::RenameLegend { new, .. } => self.legend_is_now(new),
                    _ => {}
                }
                if is_live {
                    self.moves.made += 1;
                } else {
                    self.recompile();
                }
            }
            Err(error) => self.refused = Some(error.to_string()),
        }
        is_done
    }

    /// Make a step of a change that is going on.
    pub fn keep_going_on(&mut self) {
        if self.project.history().is_live() {
            let reloaded = self.project.keep(self.going_on.clone());
            self.changes += 1;
            self.told_of(&reloaded);
        }
    }

    /// Load what has changed, if that has not happened yet.
    pub fn catch_up(&mut self) {
        if self.moves.loaded < self.moves.made {
            self.load(self.project.compile_after(&self.compiled)());
        }
    }

    /// Loading the last moves of the pointer, if nobody does that yet.
    fn next_load(&mut self) -> Option<impl FnOnce() -> Message + Send + use<>> {
        let Moves { made, loaded, .. } = self.moves;
        if loaded == made || std::mem::replace(&mut self.moves.is_loading, true) {
            return None;
        }
        let compile = self.project.compile_after(&self.compiled);
        Some(move || {
            let compiled = compile().map_err(|error| error.to_string());
            Message::Loaded(made, Arc::new(compiled))
        })
    }

    /// Load the project again after a change of its files.
    fn recompile(&mut self) {
        self.load(self.project.compile());
    }

    fn load(&mut self, compiled: Result<Compiled, FusioError>) {
        self.loaded(self.moves.made, compiled.map_err(|error| error.to_string()));
    }

    /// Go on with what the files came to after so many moves.
    fn loaded(&mut self, moves: u64, compiled: Result<Compiled, String>) {
        self.moves.loaded = moves;
        match compiled {
            Ok(compiled) => {
                self.compiled = compiled;
                // What could not be drawn may be another thing now.
                self.failed = None;
            }
            Err(error) => {
                self.failed = Some(error);
                return;
            }
        }
        if let Some(keyset) = &self.compiled.keyset {
            if let Ok(Cow::Owned(shown)) = keyset.with_colourway(&self.colourway) {
                self.looks = Arc::new(Looks::of(&shown));
                self.keyset = Arc::new(shown);
            } else {
                // It is in it already, or it is gone.
                DEFAULT_COLOURWAY.clone_into(&mut self.colourway);
                self.looks = Arc::new(self.compiled.looks.clone());
                self.keyset = Arc::clone(keyset);
            }
        }
        self.follow_panel();
        if self.keyset.kits.is_empty() {
            self.add_cap = None;
        } else if let Some(pop) = &mut self.add_cap
            && self.keyset.profile.profile().row(pop.row).is_none()
        {
            pop.row = self.keyset.bottom_row;
        }
        if self.custom_print.open && !self.project.history().is_live() {
            if self.selected.len() == 1 {
                self.custom_print.text = self
                    .entry(self.selected[0])
                    .and_then(|e| e.prints.as_ref()?.text.clone())
                    .unwrap_or_default();
                self.capture_custom_print_baseline();
            } else if self.selected.is_empty() {
                self.custom_print = CustomPrintState::default();
            }
        }
        self.placement = self
            .placement
            .min(self.keyset.placements.len().saturating_sub(1));
        let keyset = &self.keyset;
        self.selected.retain(|&at| spatial::has(keyset, at));
        if self.selected.is_empty() {
            self.move_target = None;
            self.hover_colour = None;
            self.hover_style = None;
            self.context_menu = None;
        }
        if let Some(inline) = &self.inline_type
            && !spatial::has(keyset, inline.key)
        {
            self.inline_type = None;
        }
        if keyset.placements.is_empty() {
            self.selected_case = CaseFocus::None;
        }
        if let Some(BoardIsolation::BoardOnly(board)) = &self.isolation
            && !keyset.placements.iter().any(|p| p.name == *board)
        {
            self.isolation = None;
        }
        self.kit = self.kit.min(keyset.kits.len().saturating_sub(1));
        self.hidden.retain(|id| keyset.kit(id).is_some());
        self.board_usage = fusio_studio::kitting::board_usage(keyset);
        self.caps.clear();
        self.find_overlaps();
        self.follow_attempts();
        self.count_caps();
    }

    fn show(&mut self, shown: Shown) {
        self.shown = shown;
        if matches!(shown, Shown::Keyboard | Shown::Compare) {
            self.inline_type = None;
            self.context_menu = None;
            self.add_cap = None;
        }
        if shown == Shown::Compare {
            // Nobody sees which keys are selected there, so nothing can happen to them.
            self.selected.clear();
            self.selected_case = CaseFocus::None;
            self.hover_colour = None;
            self.hover_style = None;
            self.caps.clear();
            self.follow_attempts();
            self.attempts.is_sought = true;
        }
    }

    /// See a part of the studio.
    pub fn go(&mut self, tab: Tab) {
        self.tab = tab;
        // The editors and sheet popovers belong to Kits & Colours only.
        if tab != Tab::Kits {
            self.inline_type = None;
            self.context_menu = None;
            self.add_cap = None;
            self.hover_colour = None;
            self.hover_style = None;
            if !matches!(self.panel, Some(Panel::Problems(_))) {
                self.panel = None;
            }
        }
        self.look_for_pictures();
    }

    /// Whether Delete, the arrows and the like are for the keys on the sheet. In a panel, somebody who
    /// has typed or picked something presses them without a thought of what is selected below it. A
    /// field without a panel keeps the keys that it knows, and up and down are none of those.
    pub(crate) fn keys_are_for_sheet(&self) -> bool {
        match self.last_used {
            Used::Sheet => true,
            Used::Panel => self.panel.is_none(),
            Used::Field => false,
        }
    }

    /// Go where keys show.
    fn see_keys(&mut self) {
        self.go(Tab::Kits);
        if self.shown == Shown::Compare {
            self.shown = Shown::Split;
        }
    }

    /// Compare the colourways as they are now, if they show.
    fn follow_attempts(&mut self) {
        // A keyboard whose layout has problems cannot be drawn.
        let board = self.compiled.boards.get(self.placement);
        if board.is_none_or(|board| board.layout.is_none()) {
            self.compared = Compared::Sheet;
        }
        if self.shown == Shown::Compare {
            let (of, place) = (self.compared, self.placement);
            self.attempts.follow(&self.keyset, of, place, self.assets);
        }
    }

    /// Begin another colourway, and see it beside the one that it was made from.
    fn try_another(&mut self) {
        let name = free_name("attempt", "-", self.keyset.colourway_names());
        let like = self.colourway.clone();
        if self.edited(false, |_| Edit::AddColourway { name, like }) {
            self.show(Shown::Compare);
        }
    }

    /// The colours, styles and backdrop of the colourway that shows, as the files have them.
    pub fn seen(&self) -> Option<Seen<'_>> {
        let keyset = self.project.now().keyset.as_deref()?;
        Seen::of(keyset, &self.colourway)
    }

    /// Keys currently highlighted by `self.isolation` (cached; empty when `self.isolation` is `None`).
    pub fn isolated_keys(&self) -> &[KeyAt] {
        match &self.isolation {
            None => &[],
            Some(BoardIsolation::SharedCore) => &self.board_usage.shared_core,
            Some(BoardIsolation::BoardOnly(board)) => self
                .board_usage
                .board_only
                .iter()
                .find(|(name, _)| name == board)
                .map_or(&[], |(_, keys)| keys.as_slice()),
        }
    }

    fn isolate_by_board(&mut self, isolation: Option<BoardIsolation>) {
        self.see_keys();
        self.hovered_kit_drop = None;
        let auto_stage_new = matches!(isolation, Some(BoardIsolation::BoardOnly(_)));
        self.isolation = isolation;
        let keys = self.isolated_keys().to_vec();
        if self.isolation.is_some() {
            self.select_keys(keys);
        } else {
            self.select_keys(Vec::new());
        }
        self.move_target =
            (auto_stage_new && !self.selected.is_empty()).then_some(MoveDestination::NewKit);
    }

    fn add_empty_kit(&mut self) {
        let (new_id, edit) = fusio_studio::kitting::empty_kit_edit(&self.keyset, "New Kit");
        if self.edited(false, |_| edit)
            && let Some(idx) = self.keyset.kits.iter().position(|k| k.id == new_id)
        {
            self.set_selected_keys(Vec::new());
            self.kit = idx;
            self.reveal(idx);
        }
    }

    fn reorder_kit(&mut self, index: usize, delta: isize) {
        let len = self.keyset.kits.len();
        let Ok(target) = usize::try_from(index.cast_signed() + delta) else {
            return;
        };
        if index >= len || target >= len || index == target {
            return;
        }
        let mut order: Vec<String> = self.keyset.kits.iter().map(|k| k.id.clone()).collect();
        let moved_id = order[index].clone();
        order.swap(index, target);
        if self.edited(false, |_| Edit::ReorderKits(order))
            && let Some(pos) = self.keyset.kits.iter().position(|k| k.id == moved_id)
        {
            self.kit = pos;
        }
    }

    /// Move `self.selected` into an existing kit or a brand-new kit in one single Undo step,
    /// auto-packing into destination, optionally tidying source rows, and auto-wiring any
    /// affected placement so renders stay 100% covered.
    fn move_selected_to(&mut self, dest: MoveDestination) {
        if self.selected.is_empty() {
            return;
        }
        let selected = self.selected.clone();
        let key_refs = self.selected_keys();
        let tidy = self.kitting.auto_tidy_on_move;

        let (dest_id, mut edits, before_dest_len) = match dest {
            MoveDestination::Kit(id) => {
                if !key_refs.iter().any(|r| r.kit != id) {
                    self.move_target = None;
                    return;
                }
                let before_len = self
                    .keyset
                    .kits
                    .iter()
                    .find(|k| k.id == id)
                    .map_or(0, |k| k.keys.len());
                (id, Vec::new(), before_len)
            }
            MoveDestination::NewKit => {
                let suggested = match &self.isolation {
                    Some(BoardIsolation::BoardOnly(board)) => {
                        format!("{} Extras", crate::views::inspector::capital(board))
                    }
                    _ => "New Kit".to_owned(),
                };
                let (new_id, mut add_edit) =
                    fusio_studio::kitting::empty_kit_edit(&self.keyset, &suggested);
                // Preserve the source kit's legend options (`mods`, `script`) on the new kit.
                if let Some(first) = selected.first()
                    && let Edit::AddKit { kit, .. } = &mut add_edit
                {
                    kit.legends = self.key(*first).0.options.clone();
                }
                (new_id, vec![add_edit], 0)
            }
        };

        // Check live coverage impact before moving; auto-wire placements that would lose coverage
        // so renders stay complete automatically.
        let impacts = fusio_studio::kitting::move_impact(&self.keyset, &selected, &dest_id);
        edits.push(Edit::MoveKeysToKit {
            keys: key_refs,
            to: dest_id.clone(),
            tidy_source: tidy,
        });
        if let Some(keyset_file) = self.project.now().keyset.as_deref() {
            for impact in impacts {
                if impact.regressed()
                    && let Some(placement) = keyset_file.placements.get(&impact.board)
                    && !placement.kits.contains(&dest_id)
                {
                    let mut updated = placement.clone();
                    updated.kits.push(dest_id.clone());
                    edits.push(Edit::SetPlacement {
                        name: impact.board,
                        placement: updated,
                    });
                }
            }
        }

        let edit = if edits.len() == 1 {
            edits.remove(0)
        } else {
            Edit::Several(edits)
        };

        self.hovered_kit_drop = None;
        if self.edited(false, |_| edit) {
            self.isolation = None;
            self.move_target = None;
            if let Some(kit_idx) = self.keyset.kits.iter().position(|k| k.id == dest_id) {
                let total = self.keyset.kits[kit_idx].keys.len();
                let moved = (before_dest_len..total)
                    .map(|key| KeyAt { kit: kit_idx, key })
                    .collect();
                self.set_selected_keys(moved);
                self.reveal(kit_idx);
                self.kit = kit_idx;
            }
        }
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
        if !self.edited(false, |_| Edit::Several(edits)) {
            return;
        }
        let new_keys = spatial::keys(&self.keyset)
            .map(|(at, _, _)| at)
            .filter(|at| before.get(at.kit).is_none_or(|n| at.key >= *n))
            .collect();
        self.set_selected_keys(new_keys);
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

impl Message {
    /// Whether it only tells what has come of something, and nobody has done anything.
    fn is_passive(&self) -> bool {
        match self {
            Self::Drawn(_)
            | Self::Loaded(..)
            | Self::SheetSized(_)
            | Self::BoardSized(_)
            | Self::AttemptSized(..)
            | Self::Scaled(_)
            | Self::Save(_)
            | Self::Rest(_)
            | Self::Look(_)
            | Self::Resize(_)
            | Self::LetGo
            | Self::Follow(_)
            | Self::Asked(_)
            | Self::HoverKitDrop(_)
            | Self::LeaveKitDrop(_)
            | Self::HoverColour(_)
            | Self::LeaveColour(_)
            | Self::HoverStyle(_)
            | Self::LeaveStyle(_)
            | Self::ModifiersChanged(_)
            | Self::InImport(import::Message::Came(_) | import::Message::Sized(_)) => true,
            Self::InBoards(message) => message.is_passive(),
            Self::InLegends(message) => message.is_passive(),
            Self::InRender(message) => message.is_passive(),
            _ => false,
        }
    }

    /// Whether the pointer says it that drags something.
    fn is_of_a_drag(&self) -> bool {
        self.is_a_move()
            || matches!(
                self,
                Self::Drop | Self::KeepColour | Self::InLegends(legends::Message::Drop)
            )
    }

    /// Whether it says where something is dragged now.
    fn is_a_move(&self) -> bool {
        matches!(
            self,
            Self::Drag(..)
                | Self::PickColour(..)
                | Self::CustomPrintChanged(_)
                | Self::InLegends(legends::Message::Drag(..))
        )
    }

    /// Be about the same thing after `renaming` has given it another name, see [`Edit::follow`].
    pub(crate) fn follow(&mut self, renaming: &Edit) {
        match (renaming, self) {
            (_, Self::Edit(edit)) => edit.follow(renaming),
            (
                Edit::RenameColour { name, new },
                Self::OpenColour(own)
                | Self::ApplyColourToSelection(own)
                | Self::HoverColour(Some(own))
                | Self::LeaveColour(own),
            )
            | (
                Edit::RenameStyle { name, new },
                Self::OpenStyle(own)
                | Self::ApplyStyleToSelection(own)
                | Self::HoverStyle(Some(own))
                | Self::LeaveStyle(own),
            )
            | (
                Edit::RenameColourway { name, new },
                Self::ShowColourway(own) | Self::FindColourway(own),
            )
            | (
                Edit::RenamePlacement { name, new },
                Self::ShowSeat(own, _)
                | Self::InBoards(boards::Message::Choose(own) | boards::Message::Delete(own))
                | Self::InRender(
                    render::Message::Choose(Subject::Placement(own))
                    | render::Message::Take(Some(Subject::Placement(own))),
                ),
            )
            | (
                Edit::RenameCamera { name, new },
                Self::InRender(
                    render::Message::Choose(Subject::Camera(own))
                    | render::Message::Take(Some(Subject::Camera(own)))
                    | render::Message::DeleteCamera(own),
                ),
            )
            | (
                Edit::RenameLegend { id: name, new },
                Self::InLegends(
                    legends::Message::ChooseLegend(own) | legends::Message::PutLegendOn(own, _),
                ),
            ) if own == name => new.clone_into(own),
            _ => {}
        }
    }
}

/// What happens outside the window's own parts. `is_covered`: something lies over all of it.
pub fn subscription(studio: &Studio, is_covered: bool) -> Subscription<Message> {
    let folder = studio.project.folder().to_owned();
    // What is below a window that has to be done with first is not to be changed by keys.
    let keys = if is_covered {
        Subscription::none()
    } else if studio.palette.open {
        event::listen_with(event_in_palette)
    } else if studio.is_covered() {
        event::listen_with(event_in_covered)
    } else if studio.inline_type.is_some() {
        event::listen_with(event_in_inline_type)
    } else if studio.add_cap.is_some() {
        event::listen_with(event_in_add_cap)
    } else if studio.panel.is_some() {
        event::listen_with(event_in_panel)
    } else if studio.keys_are_for_sheet() {
        event::listen_with(event_in_sheet)
    } else {
        event::listen_with(event_in_field)
    };
    Subscription::batch([
        keys,
        Subscription::run_with(folder, changes_on_disk).map(Message::Follow),
    ])
}

/// What a file is by the end of its name, however that is written.
fn kind_of(file: &Path) -> Option<String> {
    Some(file.extension()?.to_str()?.to_lowercase())
}

/// Do something that takes time beside the window's own work. iced tries every task on the window's
/// own thread first, so one that never waits for anything would hold it up.
pub fn beside<M: Send + 'static>(work: impl FnOnce() -> M + Send + 'static) -> Task<M> {
    let (sender, done) = oneshot::channel();
    thread::spawn(move || {
        // If nobody waits for it any more, the window is closed.
        let _ = sender.send(work());
    });
    let done = done.into_stream();
    Task::stream(done.filter_map(|done| future::ready(done.ok())))
}

/// The same for something that has news while it goes on.
fn beside_with_news(work: Work) -> Task<Message> {
    let (sender, news) = mpsc::unbounded();
    thread::spawn(move || {
        work(&mut |message| {
            let _ = sender.unbounded_send(message);
        });
    });
    Task::stream(news)
}

/// Show the system's own window for files, and wait for what somebody chooses in it.
#[cfg(not(test))]
pub fn shown<F>(open: impl FnOnce() -> F) -> F {
    open()
}

/// Nobody chooses anything in a test. macOS shows such a window only in an app that runs.
#[cfg(test)]
pub fn shown<F>(_: impl FnOnce() -> F) -> future::Pending<Option<rfd::FileHandle>> {
    future::pending()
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

/// Whether somebody pressed Escape. Open lists and focused fields capture it first so only an
/// uncaptured Escape closes the surrounding window.
pub fn is_escape(event: &Event) -> bool {
    let escape = keyboard::Key::Named(Named::Escape);
    matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) if *key == escape)
}

/// Route an Escape key press while consuming any `ESCAPE_CLOSED_LIST` flag left by an
/// [`EscapablePickList`](crate::components::list) so closing a dropdown never closes its enclosing
/// panel/modal and never poisons subsequent Escape presses.
fn escape_message(status: iced::event::Status, allow_captured: bool) -> Option<Message> {
    match status {
        iced::event::Status::Captured => {
            if crate::components::take_escape_closed_list() {
                None
            } else {
                allow_captured.then_some(Message::Leave)
            }
        }
        iced::event::Status::Ignored => {
            let _ = crate::components::take_escape_closed_list();
            Some(Message::Leave)
        }
    }
}

fn event_in_covered(
    event: Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::ModifiersChanged(m)),
        event if is_escape(&event) => escape_message(status, true),
        _ => None,
    }
}

/// Events handled while a panel (`AddKit`, `Colour`, `Style`, `Problems`) is open: Escape closes
/// an open dropdown first or steps back/closes the panel even if a text input holds focus, while
/// all non-Escape panel shortcuts still fire on `Status::Ignored`.
fn event_in_panel(
    event: Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::ModifiersChanged(m)),
        event if is_escape(&event) => escape_message(status, true),
        Event::Keyboard(kb) if status == iced::event::Status::Ignored => shortcut_in_panel(kb),
        _ => None,
    }
}

fn event_in_sheet(
    event: Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::ModifiersChanged(m)),
        event if is_escape(&event) => escape_message(status, false),
        Event::Keyboard(kb) if status == iced::event::Status::Ignored => shortcut(kb),
        _ => None,
    }
}

fn event_in_field(
    event: Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::ModifiersChanged(m)),
        event if is_escape(&event) => escape_message(status, false),
        Event::Keyboard(kb) if status == iced::event::Status::Ignored => shortcut_in_panel(kb),
        _ => None,
    }
}

/// Events handled while the double-click inline typing popover is open (even when its
/// `text_input` is focused): Escape cancels, Tab commits and jumps to the next cap.
fn event_in_inline_type(
    event: Event,
    _: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    let Event::Keyboard(event) = event else {
        return None;
    };
    if let keyboard::Event::ModifiersChanged(m) = event {
        return Some(Message::ModifiersChanged(m));
    }
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    match key.as_ref() {
        keyboard::Key::Named(Named::Escape) => {
            let _ = crate::components::take_escape_closed_list();
            Some(Message::CancelInlineType)
        }
        keyboard::Key::Named(Named::Tab) => Some(Message::CommitInlineType { advance: true }),
        _ => None,
    }
}

/// Events handled while the `+ Cap` popover is open: Escape closes an open Row/Style dropdown
/// first (via `escape_message`), or closes the popover itself even with its input focused.
fn event_in_add_cap(
    event: Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Message> {
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::ModifiersChanged(m)),
        event if is_escape(&event) => escape_message(status, true),
        _ => None,
    }
}

/// Events handled while the `Ctrl+K` command palette is open (even with search input focused).
fn event_in_palette(event: Event, _: iced::event::Status, _: iced::window::Id) -> Option<Message> {
    let Event::Keyboard(event) = event else {
        return None;
    };
    if let keyboard::Event::ModifiersChanged(m) = event {
        return Some(Message::ModifiersChanged(m));
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    match key.as_ref() {
        keyboard::Key::Named(Named::Escape) => {
            let _ = crate::components::take_escape_closed_list();
            Some(Message::ClosePalette)
        }
        keyboard::Key::Named(Named::Enter) => Some(Message::PaletteRunCurrent),
        keyboard::Key::Named(Named::ArrowUp) => Some(Message::PaletteMove(-1)),
        keyboard::Key::Named(Named::ArrowDown) => Some(Message::PaletteMove(1)),
        keyboard::Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("k") => {
            Some(Message::ClosePalette)
        }
        _ => None,
    }
}

/// Launch a documentation URL in the system browser without blocking the UI thread.
fn open_url_nonblocking(url: &str) {
    let mut program = if cfg!(windows) {
        let mut cmd = fusio_core::process::quiet("cmd");
        cmd.args(["/c", "start", ""]);
        cmd
    } else {
        std::process::Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        })
    };
    let _ = program
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// The same without what is for the keys on the sheet.
fn shortcut_in_panel(event: keyboard::Event) -> Option<Message> {
    shortcut(event).filter(|message| {
        !matches!(
            message,
            Message::Delete | Message::Nudge(_) | Message::SelectAll | Message::Duplicate
        )
    })
}

fn shortcut(event: keyboard::Event) -> Option<Message> {
    if let keyboard::Event::ModifiersChanged(m) = event {
        return Some(Message::ModifiersChanged(m));
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    match key.as_ref() {
        keyboard::Key::Named(named) => {
            let step = if modifiers.shift() { 1.0 } else { GRID };
            match named {
                Named::Escape => Some(Message::Leave),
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
                ("k", false) => Some(Message::OpenPalette),
                ("z", false) => Some(Message::Undo),
                ("z", true) | ("y", false) => Some(Message::Redo),
                ("0", _) => Some(Message::Fit),
                ("1", _) => Some(Message::Go(Tab::Kits)),
                ("2", _) => Some(Message::Go(Tab::Boards)),
                ("3", _) => Some(Message::Go(Tab::Legends)),
                ("4", _) => Some(Message::Go(Tab::Render)),
                ("r", false) => Some(Message::Render),
                ("i", false) => Some(Message::InImport(import::Message::Open)),
                ("a", false) => Some(Message::SelectAll),
                ("d", false) => Some(Message::Duplicate),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use fusio_core::surface::legends::ModifierForm;
    use iced::widget::canvas::Program as _;
    use iced::{Vector, mouse, window as windows};
    use kurbo::Point;

    use super::*;
    use crate::canvas::overlay::{Overlay, Pointer};
    use crate::panel::{Entry, Shelf};
    use crate::testing::{
        click, copy, demo, folder, named, opened, opened_in, picture, renderer, settle, type_into,
        window,
    };
    use crate::theme::{DARK, LIGHT};

    #[test]
    fn the_window_draws_the_sheet_and_the_keyboard_at_the_size_they_show() {
        for (tokens, name) in [(&DARK, "dark.png"), (&LIGHT, "light.png")] {
            let mut studio = opened(tokens);
            assert_eq!(studio.failed, None);
            let camera = studio.camera.unwrap();
            let sheet = studio.sheet.as_ref().unwrap();
            assert!((sheet.px_per_mm - camera.px_per_mm(2.0)).abs() < 1e-6);
            assert!(sheet.has(&studio.looks));
            let board = studio.board.as_ref().unwrap();
            assert!(board.picture.is_at(studio.board_scale(&board.picture)));
            assert_eq!(board.totals.missing, 0);
            studio.change(Message::ShowKit(0));
            settle(&mut studio);
            picture(&studio, &format!("near-{name}"));
            if tokens == &DARK {
                // Under tiny-skia, zoomed Kit Sheet sprites must never bleed over the Inspector
                // divider (x = 1136..1440) or the Live Keyboard Preview title bar.
                let dir = tempfile::tempdir().unwrap();
                let target = dir.path().join("near.png");
                let snapshot = window(&studio).snapshot(&tokens.theme()).unwrap();
                assert!(snapshot.matches_image(&target).unwrap());
                let png_path = std::fs::read_dir(dir.path())
                    .unwrap()
                    .next()
                    .unwrap()
                    .unwrap()
                    .path();
                let decoder = png::Decoder::new(std::io::BufReader::new(
                    std::fs::File::open(png_path).unwrap(),
                ));
                let mut reader = decoder.read_info().unwrap();
                let mut buf = vec![0; reader.output_buffer_size().unwrap()];
                let info = reader.next_frame(&mut buf).unwrap();
                let bpp = info.line_size / info.width as usize;
                let scale = info.width as f32 / 1440.0;
                let header = window(&studio)
                    .find("LIVE KEYBOARD PREVIEW")
                    .unwrap()
                    .bounds();
                let [sr, sg, sb, _] = tokens.surface.into_rgba8();
                let [cr, cg, cb, _] = tokens.canvas.into_rgba8();
                // Sample a patch to the right of the Live Keyboard Preview badges where sprites
                // previously bled across the pane divider.
                let y = ((header.center_y() * scale) as u32).min(info.height - 1);
                let x0 = (880.0 * scale) as u32;
                let x1 = (1120.0 * scale) as u32;
                for x in x0..x1 {
                    let i = (y as usize * info.width as usize + x as usize) * bpp;
                    let px = &buf[i..i + 3];
                    assert!(
                        px[0].abs_diff(cr) <= 2
                            && px[1].abs_diff(cg) <= 2
                            && px[2].abs_diff(cb) <= 2,
                        "sprite bled onto keyboard header at ({x}, {y}): got {px:?}, expected canvas {:?}",
                        [cr, cg, cb]
                    );
                }
                // Sample the empty right margin of the Inspector column.
                let ix = (1432.0 * scale) as u32;
                let y0 = (200.0 * scale) as u32;
                let y1 = (700.0 * scale) as u32;
                for y in y0..y1 {
                    let i = (y as usize * info.width as usize + ix as usize) * bpp;
                    let px = &buf[i..i + 3];
                    assert!(
                        px[0].abs_diff(sr) <= 2
                            && px[1].abs_diff(sg) <= 2
                            && px[2].abs_diff(sb) <= 2,
                        "sprite bled onto inspector margin at ({ix}, {y}): got {px:?}, expected surface {:?}",
                        [sr, sg, sb]
                    );
                }
            }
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
            studio.change(Message::Drag(studio.grip, Vec2::new(by, 0.0)));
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
        let top = if let Ok(found) = ui.find("Select:") {
            let b = found.bounds();
            b.y + b.height + 12.0
        } else {
            let title = format!("KIT SHEET · {}", studio.keyset.kits[studio.kit].file);
            let title = ui.find(title.as_str()).unwrap().bounds();
            title.center_y() + 19.0
        };
        // The sheet is below the header (and group chips strip), in the same column.
        let corner = Vector::new(269.0, top);
        ui.simulate([iced::Event::Window(windows::Event::Focused)]);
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
    fn who_drags_the_divider_drags_no_key() {
        let mut studio = opened(&DARK);
        let key = named(&studio, "F");
        for (above, expected) in [(3.0, vec![]), (12.0, vec![key])] {
            // Bring a key to the lower edge, and press so many pixels above that.
            let (kit, found) = studio.key(key);
            let middle = spatial::rect(kit, found).center();
            let zoom = studio.camera.unwrap().zoom;
            let half = f64::from(studio.sheet_size.height) / 2.0;
            let look = Camera {
                middle: middle - Vec2::new(0.0, (half - 8.0) / zoom),
                zoom,
            };
            studio.change(Message::Look(look));
            let from = middle + Vec2::new(0.0, (8.0 - above) / zoom);
            point(&mut studio, mouse::Button::Left, &[from]);
            assert_eq!(studio.selected, expected, "{above}");
            settle(&mut studio);
        }
        assert!(!studio.is_changed());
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

        // In default Select mode, dragging even from a cap draws a box instead of moving it.
        let start = studio.key(escape).1.rect;
        point(&mut studio, left, &[place, Point::new(3.6, 2.0)]);
        assert_eq!(
            studio.key(escape).1.rect,
            start,
            "Select mode never moves caps"
        );
        assert!(
            studio.selected.len() >= 4,
            "box from cap selects caps whose centers lie inside"
        );
        assert!(!studio.is_changed());

        // In Arrange mode, dragging moves selected caps and stops on the grid.
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
        point(&mut studio, left, &[place]);
        assert_eq!(studio.selected, [escape]);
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
            &[Point::new(-0.3, 1.4), Point::new(3.6, 2.0)],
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
        // In Select mode, arrows step selection to the nearest neighbour without moving caps.
        studio.change(Message::Nudge([0.25, 0.0]));
        assert_eq!(studio.selected, [named(&studio, "F2")]);
        assert!(!studio.is_changed());

        // In Arrange mode, arrows nudge the selected caps.
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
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

    /// The sheet's overlay, with the pointer somewhere, and what an event there comes to.
    fn over_sheet(
        studio: &Studio,
        pointer: &mut Pointer,
        event: mouse::Event,
        at: Option<Point>,
    ) -> Option<Message> {
        let bounds = iced::Rectangle::with_size(studio.sheet_size);
        let camera = studio.camera.unwrap();
        let cursor = at.map(|at| camera.to_screen(at, studio.sheet_size));
        let cursor = cursor.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available);
        let event = iced::Event::Mouse(event);
        let action = Overlay(studio).update(pointer, &event, bounds, cursor);
        action.and_then(|action| action.into_inner().0)
    }

    /// Draw it, without a window.
    fn draw_overlay(studio: &Studio, pointer: &Pointer) {
        let renderer = renderer();
        let bounds = iced::Rectangle::with_size(studio.sheet_size);
        let theme = studio.tokens.theme();
        Overlay(studio).draw(
            pointer,
            &renderer,
            &theme,
            bounds,
            mouse::Cursor::Unavailable,
        );
    }

    #[test]
    fn a_key_that_is_gone_is_below_the_pointer_no_more() {
        let mut studio = opened(&DARK);
        let last = spatial::keys(&studio.keyset).map(|(at, _, _)| at).max();
        let last = last.unwrap();
        let (kit, key) = studio.key(last);
        let place = spatial::rect(kit, key).center();
        let moved = |place: Point| mouse::Event::CursorMoved {
            position: iced::Point::new(place.x as f32, place.y as f32),
        };
        let left = mouse::Button::Left;
        for is_held in [false, true] {
            let mut pointer = Pointer::default();
            let first = over_sheet(&studio, &mut pointer, moved(place), Some(place));
            assert!(matches!(first, Some(Message::SheetSized(_))));
            over_sheet(&studio, &mut pointer, moved(place), Some(place));
            if is_held {
                let pressed = mouse::Event::ButtonPressed(left);
                over_sheet(&studio, &mut pointer, pressed, Some(place));
            }
            studio.change(Message::Select(vec![last]));
            studio.change(Message::Delete);
            assert!(!spatial::has(&studio.keyset, last));
            draw_overlay(&studio, &pointer);
            let far = place + Vec2::new(3.0, 0.0);
            let dragged = over_sheet(&studio, &mut pointer, moved(far), Some(far));
            assert!(dragged.is_none(), "{dragged:?}");
            // It may come from a view that is older than the change.
            for late in [
                Message::Select(vec![last]),
                Message::ShowKey(last),
                Message::ShowKit(99),
                Message::SelectKit(99),
            ] {
                studio.change(late);
                assert_eq!(studio.selected, []);
            }
            studio.change(Message::Undo);
        }
    }

    #[test]
    fn a_form_goes_only_to_keys_that_can_have_one() {
        let mut studio = opened(&DARK);
        let [ctrl, shift, space, home] =
            ["Ctrl", "Shift", "Space", "Home"].map(|legend| named(&studio, legend));
        let form = |studio: &Studio, at| studio.entry(at).unwrap().form;
        let is_offered = |studio: &Studio| window(studio).find("Word").is_ok();

        studio.change(Message::Select(vec![space, ctrl, home, shift]));
        for (words, own) in [
            ("Word", ModifierForm::Text),
            ("Icon", ModifierForm::Icon),
            ("Both", ModifierForm::Both),
        ] {
            click(&mut studio, words);
            for at in [ctrl, shift] {
                assert_eq!(form(&studio, at), Some(own));
            }
            for at in [space, home] {
                assert_eq!(form(&studio, at), None);
            }
            assert_eq!(studio.compiled.errors, []);
            studio.change(Message::Undo);
            assert!(!studio.is_changed(), "one step takes {words} back");
        }

        for at in [space, home] {
            studio.change(Message::Select(vec![at]));
            assert!(!is_offered(&studio));
        }
        studio.change(Message::Select(vec![space, home]));
        assert!(!is_offered(&studio));
        studio.change(Message::Select(vec![ctrl]));
        assert!(is_offered(&studio));
    }

    /// Two keys with forms of their own, and what they are now.
    fn two_with_forms(
        studio: &mut Studio,
    ) -> impl Fn(&Studio) -> [(String, Option<ModifierForm>); 2] + use<> {
        let keys = ["Ctrl", "Alt"].map(|legend| named(studio, legend));
        for (at, words) in keys.into_iter().zip(["Icon", "Both"]) {
            studio.change(Message::Select(vec![at]));
            click(studio, words);
        }
        studio.change(Message::Select(keys.to_vec()));
        move |studio| {
            keys.map(|at| {
                let entry = studio.entry(at).unwrap();
                (entry.legend.clone(), entry.form)
            })
        }
    }

    const FORMS: [Option<ModifierForm>; 2] = [Some(ModifierForm::Icon), Some(ModifierForm::Both)];

    /// Letter by letter, as somebody types. On the way from Ctrl to Shift is S, which has no icon.
    #[test]
    fn a_key_whose_legend_is_typed_has_its_form_wherever_it_can() {
        let mut studio = opened(&DARK);
        let own = two_with_forms(&mut studio);
        let before = own(&studio);
        let is_told = |studio: &Studio| {
            let mut errors = studio.compiled.errors.iter();
            errors.any(|error| error.code == "no-icon-form")
        };
        for has_pauses in [false, true] {
            for (legend, forms) in [("Space", [None; 2]), ("Shift", FORMS)] {
                for end in 1..=legend.len() {
                    type_into(&mut studio, Field::Legend, &[&legend[..end]]);
                    assert!(!is_told(&studio), "{}", &legend[..end]);
                    if has_pauses {
                        studio.change(Message::Rest(studio.typed));
                    }
                }
                studio.change(Message::Submit);
                assert_eq!(own(&studio), forms.map(|form| (legend.to_owned(), form)));
                assert_eq!(studio.compiled.errors, []);
                // A pause makes a step.
                for _ in 0..if has_pauses { legend.len() } else { 1 } {
                    assert_ne!(own(&studio), before);
                    studio.change(Message::Undo);
                    assert!(!is_told(&studio));
                }
                assert_eq!(own(&studio), before, "{legend}");
            }
        }
    }

    #[test]
    fn a_form_that_somebody_takes_out_of_a_file_does_not_come_back() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let own = two_with_forms(&mut studio);
        studio.change(Message::Save(studio.changes));
        let file = folder.path().join("kits/base.json");
        type_into(&mut studio, Field::Legend, &["S"]);
        studio.change(Message::Rest(studio.typed));
        studio.change(Message::Save(studio.changes));
        let theirs = std::fs::read_to_string(&file).unwrap();
        assert!(!theirs.contains("\"form\""));
        std::fs::write(&file, theirs.replace("\"Base\"", "\"Theirs\"")).unwrap();
        let change = Change::Files(vec!["kits/base.json".to_owned()]);
        studio.change(Message::Follow(change));
        type_into(&mut studio, Field::Legend, &["Shift"]);
        assert_eq!(own(&studio), [(); 2].map(|()| ("Shift".to_owned(), None)));
    }

    #[test]
    fn a_form_comes_back_after_a_change_to_another_file() {
        for (path, before, after) in [
            ("keyset.json", "First Pour", "Second Pour"),
            ("kits/forty.json", "\"40\"", "\"Forty\""),
        ] {
            let folder = copy();
            let mut studio = opened_in(folder.path(), &DARK);
            let own = two_with_forms(&mut studio);
            type_into(&mut studio, Field::Legend, &["S"]);
            studio.change(Message::Rest(studio.typed));
            studio.change(Message::Save(studio.changes));
            let file = folder.path().join(path);
            let theirs = std::fs::read_to_string(&file).unwrap();
            assert!(theirs.contains(before));
            std::fs::write(&file, theirs.replace(before, after)).unwrap();
            let change = Change::Files(vec![path.to_owned()]);
            studio.change(Message::Follow(change));
            assert!(studio.news.as_ref().is_some_and(|news| news.contains(path)));
            type_into(&mut studio, Field::Legend, &["Shift"]);
            assert_eq!(
                own(&studio),
                FORMS.map(|form| ("Shift".to_owned(), form)),
                "{path}"
            );
        }
    }

    #[test]
    fn a_button_that_is_let_go_outside_the_window_is_up() {
        let mut studio = opened(&DARK);
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
        let place = Point::new(0.4, 0.6);
        let far = place + Vec2::new(1.0, 0.0);
        let (left, moved) = (
            mouse::Button::Left,
            mouse::Event::CursorMoved {
                position: iced::Point::ORIGIN,
            },
        );
        let mut pointer = Pointer::default();
        for (event, at) in [
            (moved, Some(place)),
            (moved, Some(place)),
            (mouse::Event::ButtonPressed(left), Some(place)),
            (moved, Some(far)),
        ] {
            if let Some(message) = over_sheet(&studio, &mut pointer, event, at) {
                studio.change(message);
            }
        }
        assert!(studio.project.history().is_live());
        let dropped = over_sheet(
            &studio,
            &mut pointer,
            mouse::Event::ButtonReleased(left),
            None,
        );
        assert!(matches!(dropped, Some(Message::Drop)), "{dropped:?}");
        studio.change(dropped.unwrap());
        assert!(!studio.project.history().is_live() && studio.is_changed());
    }

    #[test]
    fn keys_pressed_in_a_panel_are_not_for_the_sheet() {
        let mut studio = opened(&DARK);
        let pressed = |key: Named| keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modified_key: keyboard::Key::Named(key),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        };
        let at = named(&studio, "F1");
        studio.change(Message::Select(vec![at]));
        assert!(studio.keys_are_for_sheet());
        studio.change(Message::OpenColour("Ember".to_owned()));
        type_into(&mut studio, Field::ColourHex, &["#00F"]);
        assert!(!studio.keys_are_for_sheet());
        for key in [Named::Backspace, Named::Delete, Named::ArrowLeft] {
            assert!(shortcut(pressed(key)).is_some());
            assert!(shortcut_in_panel(pressed(key)).is_none());
        }
        assert!(shortcut_in_panel(pressed(Named::Escape)).is_some());
        // The sheet beside the panel can be worked on all the same.
        studio.change(Message::Select(vec![at]));
        assert!(studio.panel.is_some() && studio.keys_are_for_sheet());
        studio.change(Message::PickColour(studio.grip, BLUE));
        studio.change(Message::KeepColour);
        assert!(!studio.keys_are_for_sheet());
        studio.change(Message::ClosePanel);
        assert!(studio.keys_are_for_sheet());
    }

    #[test]
    fn keys_that_cannot_be_deleted_stay_selected() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let at = named(&studio, "F1");
        std::fs::write(folder.path().join("kits/base.json"), "{").unwrap();
        let change = Change::Files(vec!["kits/base.json".to_owned()]);
        studio.change(Message::Follow(change));
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Delete);
        assert!(studio.refused.is_some());
        assert_eq!(studio.selected, [at]);
    }

    #[test]
    fn there_is_one_window_for_files_at_a_time() {
        let mut studio = opened(&DARK);
        let browse = || Message::InImport(import::Message::Browse);
        let opens = |studio: &mut Studio| {
            studio.change(browse());
            assert!(studio.is_asking.get());
            studio.dialog.take().is_some()
        };
        assert!(opens(&mut studio));
        assert!(!opens(&mut studio), "the first is still open");
        studio.change(Message::Asked(None));
        assert!(opens(&mut studio));
        let file = folder().join("keyset.json");
        let chosen = Message::InImport(import::Message::Dropped(file));
        studio.change(Message::Asked(Some(Box::new(chosen))));
        assert!(studio.import.is_open && !studio.is_asking.get());
    }

    #[test]
    fn a_file_of_keyboard_layout_editor_may_be_called_anything() {
        for name in ["mine.json", "mine.txt", "mine.KLE"] {
            let mut studio = opened(&DARK);
            studio.change(Message::Dropped(PathBuf::from(name)));
            assert!(studio.import.is_open, "{name}");
        }
        let mut studio = opened(&DARK);
        studio.change(Message::Dropped(PathBuf::from("mine.png")));
        assert!(!studio.import.is_open);
    }

    /// It is a matter of what somebody sees, and of no file.
    #[test]
    fn a_kit_that_is_hidden_is_out_of_the_way_until_somebody_goes_there() {
        let mut studio = opened(&DARK);
        let place = |id: &str| demo().kits.iter().position(|kit| kit.id == id).unwrap();
        let (base, extras) = (place("base"), place("extras"));
        let [f1, enter] = [
            KeyAt { kit: base, key: 1 },
            KeyAt {
                kit: extras,
                key: 0,
            },
        ];
        let (kit, key) = studio.key(enter);
        let at = spatial::rect(kit, key).center();
        let on = |studio: &Studio| spatial::key_at(studio.keys_on_sheet(), &[], at);
        assert_eq!(on(&studio), Some(enter));
        let (all, board) = (studio.sheet_area(), studio.compiled.boards[0].totals);

        studio.change(Message::Select(vec![f1, enter]));
        studio.change(Message::TurnKit(extras));
        assert_eq!((on(&studio), &studio.selected[..]), (None, &[f1][..]));
        settle(&mut studio);
        picture(&studio, "hidden-kit.png");
        studio.change(Message::SelectAll);
        assert_eq!(studio.selected.len(), 215 - demo().kits[extras].keys.len());
        assert!(studio.selected.iter().all(|at| at.kit != extras));
        assert_eq!(
            studio.compiled.boards[0].totals, board,
            "keyboards wear it still"
        );
        assert!(!studio.is_changed());

        // Only what shows has to fit, and all of it if nothing does.
        for kit in 0..studio.keyset.kits.len() {
            if kit != base && studio.shows(kit) {
                studio.change(Message::TurnKit(kit));
            }
        }
        assert!(studio.sheet_area().height() < all.height());
        studio.change(Message::TurnKit(base));
        settle(&mut studio);
        assert_eq!(studio.sheet_area(), all);
        studio.change(Message::TurnKit(base));

        // Whoever wants to see a key, a kit or several keys of one does.
        for go in [
            Message::ShowKey(enter),
            Message::ShowKit(extras),
            Message::SelectKit(extras),
            Message::Select(vec![f1, enter]),
        ] {
            assert!(!studio.shows(extras));
            studio.change(go);
            assert!(studio.shows(extras));
            studio.change(Message::TurnKit(extras));
        }
        studio.change(Message::Edit(Edit::DeleteKit("extras".to_owned())));
        assert!(!studio.hidden.contains("extras"));
        studio.change(Message::Undo);
        assert!(studio.shows(extras), "it is back, and shows");
    }

    #[test]
    fn a_click_on_its_square_hides_a_kit_and_does_not_go_to_it() {
        let mut studio = opened(&DARK);
        let press = |studio: &mut Studio| {
            let mut ui = window(studio);
            let name = ui.find("Extras").unwrap().bounds();
            let at = iced::Point::new(name.x - 11.0, name.center_y());
            ui.point_at(at);
            let left = mouse::Button::Left;
            ui.simulate([
                iced::Event::Mouse(mouse::Event::CursorMoved { position: at }),
                iced::Event::Mouse(mouse::Event::ButtonPressed(left)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(left)),
            ]);
            for message in ui.into_messages().collect::<Vec<_>>() {
                studio.change(message);
            }
        };
        let before = studio.camera;
        press(&mut studio);
        assert_eq!(studio.hidden.iter().collect::<Vec<_>>(), ["extras"]);
        assert_eq!(studio.kit, 0, "it is not worked on");
        press(&mut studio);
        assert_eq!((studio.hidden.len(), studio.camera), (0, before));
    }

    /// The pause after typing makes a step of what was typed, and not of what comes after it.
    #[test]
    fn a_drag_right_after_typing_is_one_step() {
        let mut studio = opened(&DARK);
        type_into(&mut studio, Field::KeysetName, &["Harbour"]);
        let at = named(&studio, "F1");
        let start = studio.key(at).1.rect;
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Drag(studio.grip, Vec2::new(0.0, -1.0)));
        studio.change(Message::Rest(studio.typed));
        assert!(studio.project.history().is_live());
        studio.change(Message::Drag(studio.grip, Vec2::new(0.0, -2.0)));
        studio.change(Message::Drop);
        assert_eq!(studio.key(at).1.rect, start + Vec2::new(0.0, -2.0));
    }

    /// The part that the drag is in does not show any more, so it hears nothing of the pointer.
    #[test]
    fn a_drag_ends_where_its_part_of_the_studio_does() {
        for leave in [Message::Go(Tab::Boards), Message::Leave] {
            let mut studio = opened(&DARK);
            studio.change(Message::OpenColour("Ember".to_owned()));
            studio.change(Message::PickColour(studio.grip, BLUE));
            assert!(studio.project.history().is_live());
            studio.change(leave);
            assert!(!studio.project.history().is_live());
            assert_eq!(in_file(&studio, "default", "Ember"), "#0000FF");
        }
    }

    #[test]
    fn what_cannot_be_drawn_says_why_and_is_tried_again() {
        let mut studio = opened(&DARK);
        studio.change(Message::Drawn(Done::Sheet(
            Err("no room for it".to_owned()),
        )));
        studio.change(Message::Snap);
        assert!(studio.failed.is_some() && studio.next_job().is_none());
        click(&mut studio, "Cannot draw");
        assert!(window(&studio).find("no room for it").is_ok());
        picture(&studio, "cannot-draw.png");
        click(&mut studio, "Try Again");
        assert_eq!(studio.failed, None);

        // Any change may be the one that helps.
        studio.change(Message::Drawn(Done::Sheet(
            Err("no room for it".to_owned()),
        )));
        studio.change(Message::OpenColour("Ember".to_owned()));
        studio.change(Message::PickColour(studio.grip, BLUE));
        assert!(studio.next_job().is_some());
        settle(&mut studio);
        assert_eq!(studio.failed, None);
    }

    /// A cap with something wrong shows nowhere, so it cannot be selected.
    #[test]
    fn a_cap_or_a_kit_that_cannot_be_loaded_is_added_all_the_same() {
        let mut studio = opened(&DARK);
        let cap = fusio_studio::compiled::MissingCap {
            cap: "cherry R3 1u".parse().unwrap(),
            legend: "No such legend".to_owned(),
            count: 2,
            seats: Vec::new(),
        };
        let before = studio.keyset.kits[0].keys.len();
        let kit = studio.keyset.kits[0].id.clone();
        studio.add_missing(&kit, &cap);
        let now = &studio.keyset.kits[0];
        let new = studio.selected.iter().map(|at| now.keys[at.key].index);
        assert!(new.clone().all(|index| index >= before));
        assert_eq!(new.count(), now.keys.len() - before);
        assert_ne!(studio.compiled.errors, []);
    }

    #[test]
    fn what_is_done_is_saved_and_what_others_do_shows() {
        let folder = copy();
        let read = |file: &str| std::fs::read_to_string(folder.path().join(file)).unwrap();
        let mut studio = opened_in(folder.path(), &DARK);
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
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

    #[test]
    fn what_is_typed_shows_at_once_and_is_one_step() {
        let mut studio = opened(&DARK);
        let at = named(&studio, "Caps Lock");
        studio.change(Message::Select(vec![at]));
        type_into(&mut studio, Field::Width, &["1", "1.", "1.5"]);
        assert_eq!(studio.key(at).1.cap.width(), 1.5);
        type_into(&mut studio, Field::Width, &["1.5x"]);
        let typing = studio.typing.as_ref().unwrap();
        assert!(!typing.is_good && typing.text == "1.5x");
        assert_eq!(studio.key(at).1.cap.width(), 1.5, "what was good stays");
        // Somebody goes to another field, and then somewhere else.
        type_into(&mut studio, Field::Legend, &["t", "text:", "text:Hi"]);
        assert_eq!(studio.key(at).1.legend, "text:Hi");
        studio.change(Message::Select(Vec::new()));
        assert!(studio.typing.is_none());
        for _ in 0..2 {
            studio.change(Message::Undo);
        }
        assert!(
            studio.project.history().undo_label().is_none(),
            "two fields were two steps"
        );
        assert_eq!(studio.key(at).1.cap.width(), 1.75);

        // A pause makes a step, and the field stays as it is.
        studio.change(Message::Select(vec![at]));
        type_into(&mut studio, Field::KeyX, &["1."]);
        studio.change(Message::Rest(studio.typed));
        assert!(studio.is_changed() && !studio.project.history().is_live());
        assert_eq!(studio.typing.as_ref().unwrap().text, "1.");
    }

    #[test]
    fn a_colour_is_picked_named_and_deleted() {
        let mut studio = opened(&DARK);
        studio.change(Message::OpenColour("Ember".to_owned()));
        let hex =
            |studio: &Studio, name: &str| studio.keyset.palette.get(name).unwrap().hex.to_string();
        for hue in [100.0, 200.0, 240.0] {
            studio.change(Message::PickColour(
                studio.grip,
                Hsv {
                    hue,
                    saturation: 1.0,
                    value: 1.0,
                },
            ));
        }
        assert_eq!(hex(&studio, "Ember"), "#0000FF");
        studio.change(Message::KeepColour);
        type_into(&mut studio, Field::ColourHex, &["#00f", "00ff00"]);
        assert_eq!(hex(&studio, "Ember"), "#00FF00");
        let Some(Panel::Colour { hsv, .. }) = &studio.panel else {
            panic!("it is open");
        };
        assert!((hsv.hue - 120.0).abs() < 1e-9, "the field follows");
        type_into(&mut studio, Field::ColourName, &["L", "Le", "Leaf"]);
        assert!(!studio.keyset.palette.contains("Le"));
        studio.change(Message::Submit);
        assert_eq!(hex(&studio, "Leaf"), "#00FF00");
        assert!(matches!(&studio.panel, Some(Panel::Colour { name, .. }) if name == "Leaf"));
        type_into(&mut studio, Field::ColourSwatch, &["R", "RAL 6018"]);
        let swatch = |studio: &Studio| studio.keyset.palette.get("Leaf").unwrap().swatch.clone();
        assert_eq!(swatch(&studio).as_deref(), Some("RAL 6018"));
        type_into(&mut studio, Field::ColourSwatch, &[" "]);
        assert_eq!(swatch(&studio), None);
        // One that is taken is not taken.
        type_into(&mut studio, Field::ColourName, &["Ink"]);
        studio.change(Message::Submit);
        assert!(
            studio
                .refused
                .as_ref()
                .is_some_and(|why| why.contains("already"))
        );
        assert!(matches!(&studio.panel, Some(Panel::Colour { name, .. }) if name == "Leaf"));

        studio.change(Message::AddColour);
        studio.change(Message::AddColour);
        assert!(studio.keyset.palette.contains("New colour 2"));
        studio.change(Message::Edit(Edit::DeleteColour("New colour 2".to_owned())));
        assert!(studio.panel.is_none(), "there is nothing to edit any more");
        for _ in 0..6 {
            studio.change(Message::Undo);
        }
        assert!(!studio.is_changed() && hex(&studio, "Ember") == "#D9773F");
    }

    #[test]
    fn kits_and_what_a_keyboard_lacks_are_added() {
        let mut studio = opened(&DARK);
        studio.change(Message::PresetOnlyMissing(false));
        for &preset in KitPreset::ALL {
            studio.change(Message::AddPreset(preset));
            assert_eq!(studio.refused, None);
        }
        assert_eq!(studio.keyset.kits.len(), 14);
        assert_eq!(
            studio.compiled.errors,
            [],
            "they lie on nothing and have names of their own"
        );
        assert_eq!(studio.kit, 13);

        // A keyboard that has only the numpad to wear.
        let placement =
            serde_json::from_str(r#"{"layout": "example:hhkb-7u", "kits": ["numpad"]}"#);
        let edit = Edit::SetPlacement {
            name: "bare".to_owned(),
            placement: placement.unwrap(),
        };
        studio.change(Message::Edit(edit));
        studio.change(Message::ShowBoard(1));
        for _ in 0..100 {
            let next =
                Entry::all(&studio.compiled, None)
                    .into_iter()
                    .find_map(|entry| match entry {
                        Entry::MissingBoard { board, missing } => {
                            Some((board.to_owned(), missing.first()?.clone()))
                        }
                        _ => None,
                    });
            let Some((board, cap)) = next else { break };
            let kit = studio.kit_for(&board).unwrap();
            assert_eq!(kit, "numpad");
            studio.add_missing(&kit, &cap);
        }
        assert_eq!(studio.compiled.errors, []);
        assert_eq!(studio.compiled.boards[1].totals.missing, 0);
        settle(&mut studio);
        assert_eq!(studio.failed, None);
    }

    #[test]
    fn a_problem_leads_to_its_key() {
        let mut studio = opened(&DARK);
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
        let at = named(&studio, "F2");
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Nudge([-0.5, 0.0]));
        studio.change(Message::Select(Vec::new()));
        let shown = studio.key_of(&studio.compiled.errors[0]).unwrap();
        studio.change(Message::ShowKey(shown));
        assert_eq!(studio.key(studio.selected[0]).1.legend, "F2");
        for shelf in [Shelf::All, Shelf::Errors, Shelf::Hints, Shelf::Passed] {
            studio.change(Message::Open(Panel::Problems(shelf)));
            settle(&mut studio);
        }
        picture(&studio, "problems.png");
        studio.change(Message::OpenStyle("kana".to_owned()));
        settle(&mut studio);
        picture(&studio, "style.png");
        studio.change(Message::AddStyle);
        settle(&mut studio);
        assert!(window(&studio).find("On 1 cap in 1 kit").is_ok());
        picture(&studio, "style-new.png");
        studio.change(Message::Undo);
        studio.change(Message::Select(Vec::new()));
        studio.change(Message::AddStyle);
        settle(&mut studio);
        assert!(window(&studio).find("On 0 caps in 0 kits").is_ok());
        studio.change(Message::Undo);
        studio.change(Message::OpenColour("Ember".to_owned()));
        settle(&mut studio);
        picture(&studio, "colour.png");
        studio.change(Message::Open(Panel::AddKit(AddKitTab::Presets)));
        settle(&mut studio);
        picture(&studio, "presets.png");
    }

    /// A colour that only prints is on caps as much as one that they are moulded in.
    #[test]
    fn a_colour_says_how_many_caps_have_it() {
        let mut studio = opened(&DARK);
        let legends = |style: &fusio_core::kit::kit::Style| {
            let inks = [&style.inks.legend, &style.inks.sub, &style.inks.sub2];
            let mut inks = inks.into_iter().map(|ink| ink.colour.name.as_deref());
            style.cap.name.as_deref() == Some("Ink") || inks.any(|name| name == Some("Ink"))
        };
        let caps = studio.keys_like(legends);
        let moulded = studio.keys_like(|style| style.cap.name.as_deref() == Some("Ink"));
        assert!(caps.len() > moulded.len());
        let styles = studio.keyset.styles.iter().filter(|style| legends(style));
        let words = format!("In {} styles, on {} caps", styles.count(), caps.len());
        studio.change(Message::OpenColour("Ink".to_owned()));
        assert!(window(&studio).find(words.as_str()).is_ok());
        let select_btn = format!("Select {} caps →", caps.len());
        click(&mut studio, &select_btn);
        assert_eq!(studio.selected, caps);
    }

    /// A colour as the files have it: of the keyset itself, or of a colourway.
    fn in_file(studio: &Studio, colourway: &str, name: &str) -> String {
        let keyset = studio.project.now().keyset.as_deref().unwrap();
        let seen = Seen::of(keyset, colourway).unwrap();
        seen.colour(name).unwrap().hex.to_string()
    }

    const BLUE: Hsv = Hsv {
        hue: 240.0,
        saturation: 1.0,
        value: 1.0,
    };

    #[test]
    fn attempts_are_compared_and_one_is_chosen() {
        let mut studio = opened(&DARK);
        click(&mut studio, "Colourways");
        settle(&mut studio);
        picture(&studio, "compare-first.png");
        click(&mut studio, "Try Another");
        assert_eq!(
            (&*studio.colourway, studio.refused.take()),
            ("attempt", None)
        );
        let drawn = studio.attempts.all[1].picture.as_ref().unwrap();
        assert_eq!(
            drawn.look,
            studio.attempts.all[0].picture.as_ref().unwrap().look
        );

        // Only the picture of the one that changes is drawn again.
        settle(&mut studio);
        studio.change(Message::OpenColour("Ember".to_owned()));
        settle(&mut studio);
        studio.change(Message::PickColour(studio.grip, BLUE));
        let job = studio.next_job();
        assert!(matches!(&job, Some(Job::Attempt(name, ..)) if name == "attempt"));
        studio.change(Message::Drawn(job.unwrap().run()));
        let others = studio.attempts.next_job(Compared::Keyboard, 0, 2.0);
        assert!(others.is_none(), "{others:?}");
        studio.change(Message::KeepColour);
        settle(&mut studio);
        picture(&studio, "compare-colour.png");
        assert_eq!(in_file(&studio, "attempt", "Ember"), "#0000FF");
        assert_eq!(in_file(&studio, "default", "Ember"), "#D9773F");
        studio.change(Message::ClosePanel);

        // The keyset's own change alone as well.
        click(&mut studio, "default");
        assert_eq!(studio.colourway, "default");
        studio.change(Message::OpenColour("Damson".to_owned()));
        type_into(&mut studio, Field::ColourHex, &["#112233"]);
        studio.change(Message::ClosePanel);
        assert_eq!(in_file(&studio, "attempt", "Damson"), "#5B4C5C");

        click(&mut studio, "attempt");
        settle(&mut studio);
        picture(&studio, "compare.png");
        click(&mut studio, "Use This One");
        assert_eq!(studio.colourway, "default");
        assert_eq!(in_file(&studio, "default", "Ember"), "#0000FF");
        assert_eq!(in_file(&studio, "earlier", "Ember"), "#D9773F");
        assert_eq!(in_file(&studio, "earlier", "Damson"), "#112233");
        assert_eq!(studio.compiled.errors, []);
        for _ in 0..4 {
            studio.change(Message::Undo);
        }
        assert!(!studio.is_changed() && studio.attempts.all.len() == 1);
    }

    #[test]
    fn an_attempt_is_named_and_deleted_and_shows_kit_sheets() {
        let mut studio = opened(&LIGHT);
        for hex in ["#2E323B", "#4A5A48", "#24596B"] {
            studio.change(Message::TryAnother);
            studio.change(Message::OpenColour("Damson".to_owned()));
            type_into(&mut studio, Field::ColourHex, &[hex]);
            studio.change(Message::ClosePanel);
        }
        type_into(&mut studio, Field::ColourwayName, &["l", "lagoon"]);
        assert_eq!(
            studio.colourway, "attempt-3",
            "a name counts when it is finished"
        );
        studio.change(Message::Submit);
        assert_eq!(
            (&*studio.colourway, studio.refused.take()),
            ("lagoon", None)
        );
        for (name, why) in [
            ("Default", "called that"),
            ("Attempt", "already"),
            ("a/b", "/"),
        ] {
            type_into(&mut studio, Field::ColourwayName, &[name]);
            studio.change(Message::Submit);
            assert!(
                studio
                    .refused
                    .as_ref()
                    .is_some_and(|said| said.contains(why))
            );
            assert_eq!(studio.colourway, "lagoon");
        }
        settle(&mut studio);
        click(&mut studio, "Kit Sheet");
        // That is the first of these words, which shows the sheet alone.
        assert_eq!(studio.shown, Shown::Sheet);
        studio.change(Message::Show(Shown::Compare));
        studio.change(Message::Compare(Compared::Sheet));
        settle(&mut studio);
        picture(&studio, "compare-sheets.png");
        for own in &studio.attempts.all {
            let [width, height] = own.picture.as_ref().unwrap().size_px;
            assert!(
                width > height && f64::from(width) < 900.0,
                "{width} {height}"
            );
        }
        click(&mut studio, "Delete This Attempt");
        assert_eq!(
            (&*studio.colourway, studio.attempts.all.len()),
            ("default", 3)
        );
    }

    #[test]
    fn the_chosen_attempt_comes_into_view() {
        let mut studio = opened(&DARK);
        for _ in 0..19 {
            studio.change(Message::TryAnother);
        }
        settle(&mut studio);
        let sought = |studio: &mut Studio| {
            let is_sought = std::mem::take(&mut studio.attempts.is_sought);
            is_sought.then(|| studio.attempts.how_far(&studio.colourway).unwrap())
        };
        assert_eq!(sought(&mut studio), Some(1.0), "a new one is the last");
        studio.change(Message::ShowColourway("attempt-3".to_owned()));
        assert_eq!(sought(&mut studio), None, "it was clicked");
        // With an editor beside them, fewer tiles are beside each other.
        studio.change(Message::OpenColour("Ember".to_owned()));
        settle(&mut studio);
        assert_eq!(sought(&mut studio), Some(1.0 / 9.0));
        studio.change(Message::FindColourway("attempt-10".to_owned()));
        assert_eq!(sought(&mut studio), Some(5.0 / 9.0));
        studio.change(Message::ClosePanel);
        settle(&mut studio);
        assert_eq!(sought(&mut studio), Some(3.0 / 6.0));
        type_into(&mut studio, Field::ColourwayName, &["moss"]);
        studio.change(Message::Submit);
        assert_eq!(sought(&mut studio), None, "it is where it was");
        assert_eq!(studio.colourway, "moss");
        studio.change(Message::Edit(Edit::UseColourway("moss".to_owned())));
        assert_eq!(sought(&mut studio), Some(0.0));
    }

    #[test]
    fn a_keyset_without_anything_is_no_problem() {
        let folder = copy();
        let file = folder.path().join("keyset.json");
        let text = std::fs::read_to_string(&file).unwrap();
        let mut keyset: serde_json::Value = serde_json::from_str(&text).unwrap();
        for (field, empty) in [("kits", "[]"), ("placements", "{}"), ("cameras", "{}")] {
            keyset[field] = serde_json::from_str(empty).unwrap();
        }
        std::fs::write(&file, keyset.to_string()).unwrap();
        std::fs::remove_dir_all(folder.path().join("kits")).unwrap();
        let mut studio = opened_in(folder.path(), &DARK);
        for tab in Tab::ALL {
            studio.change(Message::Go(tab));
            settle(&mut studio);
        }
        studio.change(Message::Go(Tab::Kits));
        for shown in [Shown::Sheet, Shown::Keyboard, Shown::Compare, Shown::Split] {
            studio.change(Message::Show(shown));
            settle(&mut studio);
        }
        picture(&studio, "no-kit.png");
        // What has nothing to do with a kit can be typed.
        type_into(&mut studio, Field::KeysetName, &["Harbour"]);
        studio.change(Message::OpenColour("Ember".to_owned()));
        type_into(&mut studio, Field::ColourHex, &["#112233"]);
        type_into(&mut studio, Field::KitName, &["None"]);
        assert!(!studio.typing.as_ref().unwrap().is_good);
        studio.change(Message::ClosePanel);
        assert_eq!(studio.keyset.name, "Harbour");
        assert_eq!(in_file(&studio, "default", "Ember"), "#112233");
        click(&mut studio, "Add a Kit");
        studio.change(Message::AddPreset(KitPreset::ALL[0]));
        settle(&mut studio);
        assert_eq!(
            (studio.keyset.kits.len(), &studio.failed, &studio.refused),
            (1, &None, &None)
        );
    }

    #[test]
    fn a_keyboard_that_cannot_be_drawn_stops_nothing() {
        let folder = copy();
        std::fs::create_dir(folder.path().join("layouts")).unwrap();
        std::fs::write(folder.path().join("layouts/broken.json"), "{").unwrap();
        let file = folder.path().join("keyset.json");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(
            &file,
            text.replace("example:hhkb-7u", "layouts/broken.json"),
        )
        .unwrap();
        let mut studio = opened_in(folder.path(), &DARK);
        studio.change(Message::TryAnother);
        settle(&mut studio);
        assert_eq!((studio.compared, &studio.failed), (Compared::Sheet, &None));
        assert!(studio.attempts.all.iter().all(|own| own.picture.is_some()));
    }

    #[test]
    fn the_parts_of_the_studio_are_a_click_apart() {
        let mut studio = opened(&DARK);
        let at = named(&studio, "F1");
        studio.change(Message::Select(vec![at]));
        for tab in [
            Tab::Boards,
            Tab::Legends,
            Tab::Render,
            Tab::Kits,
            Tab::Boards,
        ] {
            click(&mut studio, tab.name());
            assert_eq!(studio.tab, tab);
            settle(&mut studio);
        }
        // Keys that nobody sees are safe, and whoever wants to see one goes there.
        studio.change(Message::Delete);
        assert!(!studio.is_changed());
        studio.change(Message::ShowKey(at));
        assert_eq!((studio.tab, &*studio.selected), (Tab::Kits, &[at][..]));
        // What takes time tells its news one by one.
        studio.later(|tell| {
            for tab in [Tab::Render, Tab::Legends] {
                tell(Message::Go(tab));
            }
        });
        settle(&mut studio);
        assert_eq!(studio.tab, Tab::Legends);
    }

    #[test]
    fn keys_that_nobody_sees_are_safe() {
        let mut studio = opened(&DARK);
        studio.change(Message::SelectAll);
        studio.change(Message::Show(Shown::Compare));
        for message in [
            Message::Delete,
            Message::SelectAll,
            Message::Duplicate,
            Message::Delete,
            Message::Nudge([1.0, 0.0]),
        ] {
            studio.change(message);
        }
        assert!(!studio.is_changed() && studio.shown == Shown::Compare);
        // Whoever wants to see keys goes to where they show.
        let at = named(&studio, "F1");
        studio.change(Message::Select(vec![at]));
        assert_eq!((studio.shown, &*studio.selected), (Shown::Split, &[at][..]));
    }

    #[test]
    fn a_style_and_the_backdrop_are_those_of_the_attempt() {
        let mut studio = opened(&DARK);
        studio.change(Message::TryAnother);
        studio.change(Message::OpenStyle("mod".to_owned()));
        settle(&mut studio);
        let style = studio.seen().unwrap().style("mod").unwrap().clone();
        let style = fusio_core::schema::Style {
            cap: "Ember".to_owned(),
            ..style
        };
        let name = "mod".to_owned();
        studio.change(Message::Edit(Edit::SetStyle { name, style }));
        let backdrop = "#101010".parse().unwrap();
        studio.change(Message::Edit(Edit::SetBackdrop(backdrop)));
        settle(&mut studio);
        picture(&studio, "compare-style.png");
        let seen = studio.seen().unwrap();
        assert_eq!(seen.style("mod").unwrap().cap, "Ember");
        assert_eq!(studio.keyset.backdrop.hex.to_string(), "#101010");
        let own = studio.project.now().keyset.as_deref().unwrap();
        assert_eq!(own.styles.get("mod").unwrap().cap, "Damson");
        assert_eq!(own.backdrop.to_string(), "Putty");
        let label = studio.project.history().undo_label();
        assert_eq!(label, Some("Change the backdrop in attempt"));
        // Another one is looked at, and changes nothing.
        studio.change(Message::ShowColourway("default".to_owned()));
        assert_eq!(studio.keyset.backdrop.hex.to_string(), "#9C9088");
    }

    /// The keys of a file that is broken now cannot be changed.
    fn break_base(studio: &mut Studio, folder: &Path) {
        std::fs::write(folder.join("kits/base.json"), "{").unwrap();
        let change = Change::Files(vec!["kits/base.json".to_owned()]);
        studio.change(Message::Follow(change));
    }

    /// Whatever somebody does while the button is down, what was dragged stays where it was, and the
    /// pointer that goes on does not move it once more.
    #[test]
    fn what_is_dragged_is_let_go_wherever_somebody_goes() {
        for go in [
            Message::Go(Tab::Boards),
            Message::Leave,
            Message::LetGo,
            Message::Show(Shown::Compare),
            Message::Show(Shown::Keyboard),
            Message::OpenColour("Ember".to_owned()),
            Message::OpenStyle("mod".to_owned()),
            Message::Open(Panel::AddKit(AddKitTab::Presets)),
            Message::ClosePanel,
            Message::Render,
            Message::InImport(import::Message::Open),
            Message::InRender(render::Message::OpenExport),
            Message::InLegends(legends::Message::Show(legends::Screen::Novelties)),
            Message::InLegends(legends::Message::OpenFace("Jost".to_owned())),
            Message::Edit(Edit::SetName("Harbour".to_owned())),
        ] {
            let mut studio = opened(&DARK);
            let at = named(&studio, "F1");
            let start = studio.key(at).1.rect;
            studio.change(Message::Select(vec![at]));
            let (grip, by) = (studio.grip, Vec2::new(0.0, -1.0));
            studio.change(Message::Drag(grip, by));
            studio.change(go.clone());
            assert!(!studio.project.history().is_live(), "{go:?}");
            assert_eq!(studio.key(at).1.rect, start + by, "{go:?}");
            // It may have moved on before it heard of that.
            studio.change(Message::Drag(grip, by * 2.0));
            studio.change(Message::Drop);
            assert_eq!(studio.key(at).1.rect, start + by, "{go:?}");
            assert!(!studio.project.history().is_live());
            // The next drag is one of its own.
            studio.change(Message::Select(vec![at]));
            studio.change(Message::Drag(studio.grip, by));
            studio.change(Message::Drop);
            assert_eq!(studio.key(at).1.rect, start + by * 2.0, "{go:?}");
        }
    }

    #[test]
    fn a_colour_is_let_go_as_well() {
        let green = Hsv { hue: 120.0, ..BLUE };
        let mut studio = opened(&DARK);
        studio.change(Message::OpenColour("Ember".to_owned()));
        let grip = studio.grip;
        studio.change(Message::PickColour(grip, BLUE));
        studio.change(Message::OpenColour("Damson".to_owned()));
        // The editor is the same one in the window, for another colour.
        studio.change(Message::PickColour(grip, green));
        assert_eq!(in_file(&studio, "default", "Ember"), "#0000FF");
        assert_eq!(in_file(&studio, "default", "Damson"), "#5B4C5C");
        studio.change(Message::PickColour(studio.grip, green));
        studio.change(Message::KeepColour);
        assert_eq!(in_file(&studio, "default", "Damson"), "#00FF00");
    }

    /// The pointer moves more often than the window is drawn.
    #[test]
    fn many_moves_of_a_moment_are_loaded_once() {
        let mut studio = opened(&DARK);
        studio.change(Message::OpenColour("Ember".to_owned()));
        let ember = |studio: &Studio| studio.keyset.palette.get("Ember").unwrap().hex;
        let pick = |studio: &mut Studio, hue| {
            studio.hear(Message::PickColour(studio.grip, Hsv { hue, ..BLUE }));
            Hsv { hue, ..BLUE }.hex()
        };
        let before = ember(&studio);
        assert!(studio.next_load().is_none(), "nothing has moved");
        let red = pick(&mut studio, 0.0);
        let first = studio.next_load().unwrap();
        for hue in [60.0, 120.0, 240.0] {
            pick(&mut studio, hue);
            assert!(studio.next_load().is_none(), "one at a time");
        }
        assert_eq!(ember(&studio), before);
        // The editor and the palette show it already.
        assert_eq!(in_file(&studio, "default", "Ember"), "#0000FF");
        studio.hear(first());
        assert_eq!(ember(&studio), red, "as it was when that began");
        let second = studio.next_load().unwrap();
        studio.hear(second());
        assert_eq!(ember(&studio), BLUE.hex());
        assert!(studio.next_load().is_none());
        assert!(studio.project.history().is_live(), "it goes on");

        // Whatever comes next is about what the files say by then, and what is late counts no more.
        pick(&mut studio, 60.0);
        let late = studio.next_load().unwrap();
        let green = pick(&mut studio, 120.0);
        studio.hear(Message::KeepColour);
        assert_eq!(ember(&studio), green);
        studio.hear(late());
        assert_eq!(ember(&studio), green);
        studio.hear(Message::Undo);
        assert_eq!(ember(&studio), before);
        // The next drag is loaded as well.
        pick(&mut studio, 0.0);
        let next = studio.next_load().unwrap();
        studio.hear(next());
        assert_eq!(ember(&studio), red);
    }

    /// Undo takes it back, and does not keep it first.
    #[test]
    fn a_step_back_in_the_middle_of_a_drag_ends_it() {
        let mut studio = opened(&DARK);
        let at = named(&studio, "F1");
        let start = studio.key(at).1.rect;
        studio.change(Message::Select(vec![at]));
        let grip = studio.grip;
        studio.change(Message::Drag(grip, Vec2::new(0.0, -1.0)));
        studio.change(Message::Undo);
        studio.change(Message::Drag(grip, Vec2::new(0.0, -2.0)));
        assert_eq!(studio.key(at).1.rect, start);
        assert!(!studio.is_changed() && studio.project.history().redo_label().is_none());
    }

    /// The pointer over the sheet as the window has it: the view is another one after each message.
    #[test]
    fn the_pointer_drags_nothing_twice_and_other_buttons_do_not_matter() {
        let mut studio = opened(&DARK);
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
        let at = named(&studio, "Esc");
        let start = studio.key(at).1.rect;
        let (left, right) = (mouse::Button::Left, mouse::Button::Right);
        let moved = mouse::Event::CursorMoved {
            position: iced::Point::ORIGIN,
        };
        let place = Point::new(0.4, 0.6);
        // A step of the grid is one.
        let up = |steps: f64| place - Vec2::new(0.0, steps * GRID);
        let mut pointer = Pointer::default();
        let mut say = |studio: &mut Studio, event, at| {
            let told = over_sheet(studio, &mut pointer, event, Some(at));
            let words = format!("{told:?}");
            if let Some(message) = told {
                studio.change(message);
            }
            words
        };
        for event in [moved, moved, mouse::Event::ButtonPressed(left)] {
            say(&mut studio, event, place);
        }
        say(&mut studio, moved, up(1.0));
        assert_eq!(studio.key(at).1.rect, start - Vec2::new(0.0, 1.0 * GRID));
        for event in [
            mouse::Event::ButtonPressed(right),
            mouse::Event::ButtonReleased(right),
        ] {
            assert_eq!(say(&mut studio, event, up(1.0)), "None");
        }
        say(&mut studio, moved, up(2.0));
        assert!(studio.project.history().is_live(), "the drag goes on");
        assert_eq!(studio.key(at).1.rect, start - Vec2::new(0.0, 2.0 * GRID));

        // Ctrl 1, and the button is still down.
        studio.change(Message::Go(Tab::Kits));
        say(&mut studio, moved, up(3.0));
        assert_eq!(studio.key(at).1.rect, start - Vec2::new(0.0, 2.0 * GRID));
        assert_eq!(
            say(&mut studio, mouse::Event::ButtonReleased(left), up(3.0)),
            "Some(Drop)"
        );
        assert!(!studio.project.history().is_live());

        // It went up again where nobody heard it: the next click ends that, and the one after it counts.
        let now = up(2.0);
        for (event, at) in [
            (mouse::Event::ButtonPressed(left), now),
            (moved, up(3.0)),
            (mouse::Event::ButtonPressed(left), up(3.0)),
        ] {
            say(&mut studio, event, at);
        }
        assert!(!studio.project.history().is_live());
        assert_eq!(studio.key(at).1.rect, start - Vec2::new(0.0, 3.0 * GRID));
        for (event, at) in [
            (mouse::Event::ButtonPressed(left), up(3.0)),
            (moved, up(4.0)),
            (mouse::Event::ButtonReleased(left), up(4.0)),
        ] {
            say(&mut studio, event, at);
        }
        assert_eq!(studio.key(at).1.rect, start - Vec2::new(0.0, 4.0 * GRID));
    }

    /// A key is pressed, and the button goes up in another window.
    #[test]
    fn a_key_does_not_follow_a_pointer_that_has_let_it_go_elsewhere() {
        let mut studio = opened(&DARK);
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
        let place = Point::new(0.4, 0.6);
        let moved = mouse::Event::CursorMoved {
            position: iced::Point::ORIGIN,
        };
        let pressed = mouse::Event::ButtonPressed(mouse::Button::Left);
        for is_left in [false, true] {
            let mut pointer = Pointer::default();
            for event in [moved, moved, pressed] {
                over_sheet(&studio, &mut pointer, event, Some(place));
            }
            if is_left {
                let left = iced::Event::Window(windows::Event::Unfocused);
                let bounds = iced::Rectangle::with_size(studio.sheet_size);
                let cursor = mouse::Cursor::Unavailable;
                let told = Overlay(&studio).update(&mut pointer, &left, bounds, cursor);
                assert!(told.is_none());
            }
            let far = place + Vec2::new(1.0, 0.0);
            let dragged = over_sheet(&studio, &mut pointer, moved, Some(far));
            assert_eq!(matches!(dragged, Some(Message::Drag(..))), !is_left);
        }
    }

    /// Whoever types goes to another window and comes back, and has not finished.
    #[test]
    fn what_is_typed_outlives_a_look_at_another_window() {
        let mut studio = opened(&DARK);
        type_into(&mut studio, Field::KeysetName, &["Harb"]);
        studio.change(Message::LetGo);
        assert!(studio.typing.is_some() && studio.project.history().is_live());
        type_into(&mut studio, Field::KeysetName, &["Harbour"]);
        studio.change(Message::Submit);
        studio.change(Message::Undo);
        assert!(!studio.is_changed(), "it is one step");
    }

    /// The button was drawn before the name was finished, and is about what has it.
    #[test]
    fn a_name_that_is_typed_counts_for_what_is_clicked_next() {
        let colours = |studio: &Studio| studio.keyset.palette.names().len();
        let mut studio = opened(&DARK);
        let before = colours(&studio);
        studio.change(Message::OpenColour("Ember".to_owned()));
        type_into(&mut studio, Field::ColourName, &["Leaf"]);
        click(&mut studio, "Metallic ABS");
        let leaf = studio.seen().unwrap().colour("Leaf").unwrap();
        assert_eq!(leaf.finish, fusio_core::material::Finish::Metallic);
        assert!(studio.seen().unwrap().colour("Ember").is_none());
        assert_eq!((colours(&studio), &studio.refused), (before, &None));
        // Its name is free, and it is in use.
        type_into(&mut studio, Field::ColourName, &["Moss"]);
        click(&mut studio, "Delete");
        assert!(
            studio
                .refused
                .as_ref()
                .is_some_and(|why| why.contains("'Moss' is in use")),
            "{:?}",
            studio.refused
        );
        studio.change(Message::AddColour);
        type_into(&mut studio, Field::ColourName, &["Gone"]);
        click(&mut studio, "Delete");
        assert_eq!((colours(&studio), &studio.refused), (before, &None));

        studio.change(Message::OpenStyle("mod".to_owned()));
        let styles = studio.keyset.styles.len();
        type_into(&mut studio, Field::StyleName, &["mods"]);
        click(&mut studio, "uv-print");
        assert_eq!(
            (studio.keyset.styles.len(), &studio.refused),
            (styles, &None)
        );
        assert!(
            studio
                .keyset
                .styles
                .iter()
                .any(|style| style.name == "mods")
        );
        assert!(matches!(&studio.panel, Some(Panel::Style { name }) if name == "mods"));
        studio.change(Message::AddStyle);
        type_into(&mut studio, Field::StyleName, &["gone"]);
        click(&mut studio, "Delete");
        assert_eq!(
            (studio.keyset.styles.len(), &studio.refused),
            (styles, &None)
        );

        for (words, left) in [("Use This One", 2), ("Delete This Attempt", 1)] {
            studio.change(Message::TryAnother);
            type_into(&mut studio, Field::ColourwayName, &["lagoon"]);
            click(&mut studio, words);
            assert_eq!(studio.refused, None);
            assert_eq!(studio.colourway, DEFAULT_COLOURWAY);
            assert_eq!(studio.keyset.colourway_names().len(), left, "{words}");
            studio.change(Message::Edit(Edit::DeleteColourway("earlier".to_owned())));
        }
    }

    /// If the name was not possible, all is as it was, and the click is about that.
    #[test]
    fn a_name_that_is_taken_changes_nothing_for_the_next_click() {
        let mut studio = opened(&DARK);
        studio.change(Message::OpenColour("Ember".to_owned()));
        type_into(&mut studio, Field::ColourName, &["Ink"]);
        click(&mut studio, "Metallic ABS");
        assert!(studio.refused.is_some());
        let ember = studio.seen().unwrap().colour("Ember").unwrap();
        assert_eq!(ember.finish, fusio_core::material::Finish::Metallic);
        // It says so, and something that comes after it is possible all the same.
        type_into(&mut studio, Field::ColourName, &["Ink"]);
        studio.change(Message::AddColour);
        assert!(matches!(&studio.panel, Some(Panel::Colour { name, .. }) if name == "New colour"));
    }

    #[test]
    fn keys_that_cannot_be_copied_stay_selected() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let at = named(&studio, "F1");
        break_base(&mut studio, folder.path());
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Duplicate);
        assert!(studio.refused.is_some());
        assert_eq!(studio.selected, [at]);
    }

    /// Files wait while something is dragged. When a copy is made they are there, and none of their
    /// keys is a copy.
    #[test]
    fn copies_are_told_from_keys_that_others_add_meanwhile() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let at = named(&studio, "F1");
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Drag(studio.grip, Vec2::new(0.0, -2.0)));
        let file = folder.path().join("kits/numpad.json");
        let text = std::fs::read_to_string(&file).unwrap();
        let mut kit: serde_json::Value = serde_json::from_str(&text).unwrap();
        let keys = kit["keys"].as_array_mut().unwrap();
        let mut new = keys[0].clone();
        new["y"] = 9.into();
        keys.push(new);
        std::fs::write(&file, kit.to_string()).unwrap();
        let change = Change::Files(vec!["kits/numpad.json".to_owned()]);
        studio.change(Message::Follow(change));
        studio.change(Message::Duplicate);
        assert_eq!(studio.selected.len(), 1);
        assert_eq!(studio.key(studio.selected[0]).0.id, "base");
    }

    /// The field of the inspector has no use for up and down, and the keys below have.
    #[test]
    fn keys_pressed_in_a_field_are_not_for_the_sheet() {
        let mut studio = opened(&DARK);
        let at = named(&studio, "F1");
        studio.change(Message::Select(vec![at]));
        type_into(&mut studio, Field::KeyX, &["2"]);
        assert!(studio.panel.is_none() && !studio.keys_are_for_sheet());
        studio.change(Message::Submit);
        assert!(!studio.keys_are_for_sheet(), "the field is still there");
        for next in [
            Message::ShowKit(0),
            Message::Select(vec![at]),
            Message::Edit(Edit::SetName("Harbour".to_owned())),
        ] {
            type_into(&mut studio, Field::KeyX, &["2"]);
            studio.change(next);
            assert!(studio.keys_are_for_sheet());
        }

        // A click in a panel is one in the panel, whatever it is on.
        studio.change(Message::OpenColour("Ember".to_owned()));
        studio.change(Message::Select(vec![at]));
        assert!(studio.keys_are_for_sheet());
        click(&mut studio, "Metallic ABS");
        assert!(studio.panel.is_some() && !studio.keys_are_for_sheet());
        studio.change(Message::Select(vec![at]));
        studio.change(Message::Nudge([0.0, 0.25]));
        studio.change(Message::Undo);
        assert!(studio.keys_are_for_sheet(), "keys do not change that");
    }

    #[test]
    fn what_cannot_be_drawn_is_no_success() {
        let mut studio = opened(&DARK);
        studio.change(Message::Open(Panel::Problems(Shelf::All)));
        assert!(window(&studio).find("exit code 0").is_ok());
        studio.change(Message::Drawn(Done::Sheet(Err("no room".to_owned()))));
        assert!(window(&studio).find("1 to correct").is_ok());
        assert!(window(&studio).find("exit code 0").is_err());
        assert!(window(&studio).find("exit code 1").is_ok());
        studio.change(Message::DrawAgain);
        studio.change(Message::SetSheetMode(SheetMode::Arrange));
        studio.change(Message::Nudge([0.0, 0.0]));
        studio.change(Message::Select(vec![named(&studio, "F2")]));
        studio.change(Message::Nudge([-0.5, 0.0]));
        studio.change(Message::Open(Panel::Problems(Shelf::All)));
        assert!(window(&studio).find("exit code 2").is_ok());
    }

    /// Each of these windows takes its own files, or none.
    #[test]
    fn a_file_is_not_for_what_is_below_another_window() {
        let mut studio = opened(&DARK);
        studio.change(Message::InImport(import::Message::Open));
        studio.change(Message::Dropped(PathBuf::from("wave.svg")));
        assert_eq!(studio.tab, Tab::Kits);
        studio.change(Message::Dropped(PathBuf::from("mine.kle")));
        assert!(studio.import.is_open);
        studio.change(Message::Leave);
        studio.change(Message::InRender(render::Message::OpenExport));
        for file in ["wave.svg", "mine.kle"] {
            studio.change(Message::Dropped(PathBuf::from(file)));
            assert!(!studio.import.is_open && studio.tab == Tab::Kits, "{file}");
        }
    }

    #[test]
    fn moving_caps_empty_kits_reordering_and_board_isolation_work_in_one_step() {
        let mut studio = opened(&DARK);
        let initial_kits = studio.keyset.kits.len();

        // 1. Add an empty kit cleanly and reorder kit priority.
        studio.change(Message::AddEmptyKit);
        assert_eq!(studio.keyset.kits.len(), initial_kits + 1);
        let empty_id = studio.keyset.kits.last().unwrap().id.clone();
        assert_eq!(studio.keyset.kits.last().unwrap().keys.len(), 0);
        studio.change(Message::ReorderKit(initial_kits, -1));
        assert_eq!(studio.keyset.kits[initial_kits - 1].id, empty_id);
        studio.change(Message::Undo);
        assert_eq!(studio.keyset.kits[initial_kits].id, empty_id);

        // 2. Dragging a cap while hovering a sidebar drop target moves it in one Undo step.
        let esc = named(&studio, "Esc");
        let base_before = studio.keyset.kits[0].keys.len();
        studio.change(Message::Select(vec![esc]));
        studio.change(Message::Drag(studio.grip, Vec2::new(1.0, 0.0)));
        studio.change(Message::HoverKitDrop(Some(MoveDestination::Kit(
            empty_id.clone(),
        ))));
        studio.change(Message::Drop);
        assert_eq!(studio.keyset.kits[0].keys.len(), base_before - 1);
        assert_eq!(studio.keyset.kit(&empty_id).unwrap().keys.len(), 1);
        // One Undo restores the cap cleanly back into `base`.
        studio.change(Message::Undo);
        assert_eq!(studio.keyset.kits[0].keys.len(), base_before);
        assert_eq!(studio.keyset.kit(&empty_id).unwrap().keys.len(), 0);

        // 3. Add a second board so `Isolate by board` has Shared core + board-only chips, then
        //    isolate HHKB-only caps and extract them into a new kit in one Undo step.
        studio.change(Message::InBoards(boards::Message::AddExample(
            fusio_core::layout::ExampleBoard::TklAnsi,
        )));
        studio.change(Message::Go(Tab::Kits));
        studio.change(Message::IsolateByBoard(Some(BoardIsolation::BoardOnly(
            "hhkb".to_owned(),
        ))));
        let isolated_count = studio.selected.len();
        assert!(isolated_count > 0, "hhkb has exclusive caps vs tkl-ansi");
        settle(&mut studio);
        picture(&studio, "kits-isolated-board.png");

        let kits_before_extract = studio.keyset.kits.len();
        studio.change(Message::MoveSelectedTo(MoveDestination::NewKit));
        assert_eq!(studio.refused, None);
        assert_eq!(studio.keyset.kits.len(), kits_before_extract + 1);
        let new_kit = studio.keyset.kits.last().unwrap();
        assert_eq!(new_kit.keys.len(), isolated_count);
        // HHKB placement was auto-wired to include the extracted kit so coverage stays 100%.
        let hhkb_board = studio
            .compiled
            .boards
            .iter()
            .find(|b| b.name == "hhkb")
            .unwrap();
        assert_eq!(hhkb_board.totals.missing, 0);

        // One Ctrl Z reverts extraction + placement wiring cleanly.
        studio.change(Message::Undo);
        assert_eq!(studio.keyset.kits.len(), kits_before_extract);
    }

    #[test]
    fn move_into_base_shifts_kits_preserves_script_and_never_sticks_hover() {
        let mut studio = opened(&DARK);
        let kits_before = studio.keyset.kits.len();
        let hhkb_kit = studio
            .keyset
            .kits
            .iter()
            .position(|k| k.id == "hhkb")
            .unwrap();
        studio.change(Message::Select(vec![KeyAt {
            kit: hhkb_kit,
            key: 0,
        }]));
        studio.change(Message::MoveSelectedTo(MoveDestination::Kit(
            "base".to_owned(),
        )));
        assert_eq!(
            studio.compiled.errors,
            [],
            "moving into base must shift lower kits without overlaps"
        );
        studio.change(Message::Undo);

        let kana_kit = studio
            .keyset
            .kits
            .iter()
            .position(|k| k.id == "kana")
            .unwrap();
        studio.change(Message::Select(vec![KeyAt {
            kit: kana_kit,
            key: 0,
        }]));
        studio.change(Message::MoveSelectedTo(MoveDestination::NewKit));
        let extracted = studio.keyset.kits.last().unwrap();
        assert_eq!(
            extracted.options.script,
            Some(fusio_core::surface::legends::Script::Hiragana),
            "extracted kit inherits source kit script"
        );
        studio.change(Message::Undo);

        let esc = named(&studio, "Esc");
        studio.change(Message::Select(vec![esc]));
        studio.change(Message::HoverKitDrop(Some(MoveDestination::NewKit)));
        assert_eq!(
            studio.hovered_kit_drop, None,
            "hover without live drag must not arm drop"
        );
        studio.change(Message::Leave);
        studio.change(Message::Select(vec![esc]));
        studio.change(Message::Drag(studio.grip, Vec2::new(0.25, 0.0)));
        studio.change(Message::Drop);
        assert_eq!(
            studio.keyset.kits.len(),
            kits_before,
            "sheet drag did not accidentally create a new kit"
        );
    }

    #[test]
    fn group_chips_colour_apply_prints_inline_paste_case_and_context_menu() {
        let mut studio = opened(&DARK);

        // 1. Group chips select functional groups by legend and label the inspector heading.
        studio.change(Message::SelectGroup(
            fusio_studio::kitting::KeyGroup::Alphas,
        ));
        assert_eq!(studio.selected.len(), 26);
        assert!(window(&studio).find("Alphas").is_ok());

        // 2. Clicking a palette colour with selection applies it in 1 Undo step (Caps & Letters)
        //    and works in Colourways without altering `default`.
        studio.change(Message::Select(vec![
            named(&studio, "A"),
            named(&studio, "S"),
        ]));
        studio.change(Message::ApplyColourToSelection("Ember".to_owned()));
        assert_eq!(
            studio.key(named(&studio, "A")).1.style.cap.name.as_deref(),
            Some("Ember")
        );
        assert_eq!(
            studio.key(named(&studio, "S")).1.style.cap.name.as_deref(),
            Some("Ember")
        );
        assert_eq!(studio.compiled.errors, []);
        studio.change(Message::Undo);
        assert_eq!(
            studio.key(named(&studio, "A")).1.style.cap.name.as_deref(),
            Some("Plaster")
        );

        // Letters target
        studio.change(Message::Select(vec![named(&studio, "A")]));
        studio.change(Message::SetColourTarget(ColourTarget::Letters));
        studio.change(Message::ApplyColourToSelection("Ember".to_owned()));
        assert_eq!(
            studio
                .key(named(&studio, "A"))
                .1
                .style
                .inks
                .legend
                .colour
                .name
                .as_deref(),
            Some("Ember")
        );
        studio.change(Message::Undo);
        studio.change(Message::SetColourTarget(ColourTarget::Caps));

        // Colourway isolation when splitting a style on selected caps:
        studio.change(Message::TryAnother);
        let cw = studio.colourway.clone();
        studio.change(Message::Select(vec![named(&studio, "A")]));
        studio.change(Message::ApplyColourToSelection("Ember".to_owned()));
        assert_eq!(
            studio.key(named(&studio, "A")).1.style.cap.name.as_deref(),
            Some("Ember")
        );
        studio.change(Message::ShowColourway(DEFAULT_COLOURWAY.to_owned()));
        assert_eq!(
            studio.key(named(&studio, "A")).1.style.cap.name.as_deref(),
            Some("Plaster"),
            "default colourway stays visually unchanged when applying colour in another colourway"
        );
        studio.change(Message::ShowColourway(cw));
        studio.change(Message::Undo);
        studio.change(Message::Undo);

        // 3. Docked colour editor shows live contrast check (including sub channels) & Keyboard mode hides sheet-only tools.
        studio.change(Message::OpenColour("Ember".to_owned()));
        assert!(window(&studio).find("LEGEND READABILITY").is_ok());
        assert!(window(&studio).find("LOW CONTRAST").is_ok());
        assert!(window(&studio).find("← Back").is_ok());
        studio.change(Message::ClosePanel);
        studio.change(Message::Show(Shown::Keyboard));
        assert!(window(&studio).find("Fit").is_err());
        studio.change(Message::Show(Shown::Split));
    }

    #[test]
    fn prints_inline_paste_case_and_context_menu_work() {
        let mut studio = opened(&DARK);

        // 4. Unified Prints block: script override keeps `legend` identity & 1-per-cap paste.
        let keys_abc = vec![
            named(&studio, "A"),
            named(&studio, "S"),
            named(&studio, "D"),
        ];
        studio.change(Message::Select(keys_abc.clone()));
        studio.change(Message::SetSelectedPrints(PrintChoice::Script(
            fusio_core::surface::legends::Script::Hangul,
        )));
        for &at in &keys_abc {
            let entry = studio.entry(at).unwrap();
            assert_eq!(
                entry.prints.as_ref().and_then(|p| p.script),
                Some(fusio_core::surface::legends::Script::Hangul)
            );
        }
        assert_eq!(studio.entry(keys_abc[0]).unwrap().legend, "A");
        studio.change(Message::Undo);
        assert_eq!(studio.entry(keys_abc[0]).unwrap().prints, None);

        // Multi-cap 1-grapheme-per-cap paste + live backspace restores trailing caps in 1 Undo step:
        studio.change(Message::Select(keys_abc.clone()));
        studio.change(Message::ToggleCustomPrint(true));
        studio.change(Message::CustomPrintChanged("あいう".to_owned()));
        assert_eq!(
            studio
                .entry(keys_abc[0])
                .unwrap()
                .prints
                .as_ref()
                .and_then(|p| p.text.as_deref()),
            Some("あ")
        );
        assert_eq!(
            studio
                .entry(keys_abc[1])
                .unwrap()
                .prints
                .as_ref()
                .and_then(|p| p.text.as_deref()),
            Some("い")
        );
        assert_eq!(
            studio
                .entry(keys_abc[2])
                .unwrap()
                .prints
                .as_ref()
                .and_then(|p| p.text.as_deref()),
            Some("う")
        );
        studio.change(Message::CustomPrintChanged("あい".to_owned()));
        assert_eq!(studio.entry(keys_abc[2]).unwrap().prints, None);
        studio.change(Message::CommitCustomPrint);
        assert_eq!(studio.compiled.errors, []);
        studio.change(Message::Undo);
        assert_eq!(studio.entry(keys_abc[0]).unwrap().prints, None);

        // 5. Double-click inline typing: Tab commits and jumps to next cap; switching tab clears popover.
        let key_q = named(&studio, "Q");
        studio.change(Message::StartInlineType(key_q));
        assert!(studio.inline_type.is_some());
        studio.change(Message::InlineTypeChanged("ㅂ".to_owned()));
        studio.change(Message::CommitInlineType { advance: true });
        assert_eq!(
            studio
                .entry(key_q)
                .unwrap()
                .prints
                .as_ref()
                .and_then(|p| p.text.as_deref()),
            Some("ㅂ")
        );
        assert!(
            studio
                .inline_type
                .as_ref()
                .is_some_and(|i| i.key == named(&studio, "W")),
            "Tab advances inline typing to the next cap (W)"
        );
        // Clicking "Size, Place & Ink…" (Go(Tab::Legends)) clears inline_type so shortcuts never trap.
        studio.change(Message::Go(Tab::Legends));
        assert!(studio.inline_type.is_none());
        studio.change(Message::Go(Tab::Kits));
        // Re-selecting Q pre-populates its custom text and allows collapsing the input.
        studio.change(Message::Select(vec![key_q]));
        assert_eq!(studio.custom_print.text, "ㅂ");
        studio.change(Message::ToggleCustomPrint(false));
        assert!(!studio.custom_print.open);
        studio.change(Message::Undo);
    }

    #[test]
    fn case_inspector_context_menu_and_add_cap_work() {
        let mut studio = opened(&DARK);

        // 6. Case Inspector sets Placement.case without copying built-in layouts.
        studio.change(Message::SelectCase);
        assert!(studio.selected_case.is_selected());
        assert!(window(&studio).find("CASE COLOUR").is_ok());
        assert!(window(&studio).find("Usual").is_ok());
        studio.change(Message::SetPlacementCase(Some(
            fusio_core::schema::ColourRef::Name("Damson".to_owned()),
        )));
        let hhkb = studio
            .project
            .now()
            .keyset
            .as_deref()
            .unwrap()
            .placements
            .get("hhkb")
            .unwrap();
        assert_eq!(
            hhkb.case,
            Some(fusio_core::schema::ColourRef::Name("Damson".to_owned()))
        );
        assert!(
            matches!(hhkb.layout, fusio_core::schema::LayoutRef::Example(_)),
            "recolouring case keeps built-in layout reference without copying"
        );
        studio.change(Message::Undo);

        // 7. Right-click context menu & `+ Cap` quick adder work cleanly in 1 Undo step.
        let key_f = named(&studio, "F");
        studio.change(Message::OpenContextMenu {
            at: iced::Point::new(100.0, 100.0),
            key: Some(key_f),
        });
        assert!(studio.context_menu.is_some());
        assert_eq!(studio.selected, [key_f]);
        studio.change(Message::SelectSame(SameKind::Style));
        assert!(studio.context_menu.is_none());
        assert!(studio.selected.len() > 20);

        let before_keys = studio.keyset.kits[0].keys.len();
        studio.change(Message::ToggleAddCap);
        studio.change(Message::AddCapLegend("Fn".to_owned()));
        studio.change(Message::CommitAddCap);
        assert_eq!(studio.keyset.kits[0].keys.len(), before_keys + 1);
        let added_key = studio.keyset.kits[0].keys.last().unwrap();
        assert!(
            added_key.rect.y0 <= 6.5,
            "+ Cap places directly below Base's rows (y={}), not past lower kits",
            added_key.rect.y0
        );
        assert_eq!(studio.compiled.errors, []);
        assert!(
            studio.add_cap.is_some(),
            "popover stays ready for the next cap"
        );
        studio.change(Message::Leave);
        assert!(studio.add_cap.is_none());
        studio.change(Message::Undo);
        assert_eq!(studio.keyset.kits[0].keys.len(), before_keys);
    }

    #[test]
    fn ctrl_k_palette_finds_by_synonyms_and_dispatches_undoable_actions() {
        let mut studio = opened(&DARK);
        let key_a = named(&studio, "A");
        studio.change(Message::Select(vec![key_a]));

        // Open palette, search by synonym "korean" -> finds Hangul actions & docs.
        studio.change(Message::OpenPalette);
        assert!(studio.palette.open);
        assert!(studio.is_covered());
        studio.change(Message::PaletteQuery("korean".to_owned()));
        let items = crate::palette::items_for(&studio, &studio.palette.query);
        assert!(
            items.iter().any(
                |i| i.title.contains("Hangul") && i.group == crate::palette::PaletteGroup::DoIt
            )
        );
        assert!(
            items
                .iter()
                .any(|i| i.group == crate::palette::PaletteGroup::ReadAboutIt)
        );

        // Execute first Hangul action -> prints Hangul on selected cap in 1 Undo step!
        studio.change(Message::PaletteRun(0));
        assert!(!studio.palette.open);
        let entry = studio.entry(key_a).unwrap();
        assert_eq!(
            entry.prints.as_ref().and_then(|p| p.script),
            Some(fusio_core::surface::legends::Script::Hangul)
        );
        studio.change(Message::Undo);
        assert_eq!(studio.entry(key_a).unwrap().prints, None);

        // Synonym "body" finds Case Colour and selects Case Inspector.
        studio.change(Message::OpenPalette);
        studio.change(Message::PaletteQuery("body".to_owned()));
        let body_items = crate::palette::items_for(&studio, "body");
        let case_idx = body_items
            .iter()
            .position(|i| i.title.contains("case colour"))
            .expect("body synonym finds case colour");
        studio.change(Message::PaletteRun(case_idx));
        assert_eq!(studio.selected_case, CaseFocus::Selected);

        // Chip click re-focuses search input and PaletteRunCurrent executes from Compare mode,
        // automatically switching out of Colourways so the Case Colour inspector is visible.
        studio.change(Message::Show(Shown::Compare));
        studio.change(Message::OpenPalette);
        studio.change(Message::PaletteChip("case colour".to_owned()));
        assert_eq!(studio.pending_focus, Some(crate::palette::SEARCH_ID));
        studio.change(Message::PaletteRunCurrent);
        assert!(!studio.palette.open);
        assert_eq!(studio.shown, Shown::Split);
        assert_eq!(studio.selected_case, CaseFocus::Selected);

        // + Cap from Keyboard mode switches back to Split so the popover is visible (not trapped).
        studio.change(Message::Show(Shown::Keyboard));
        studio.change(Message::OpenPalette);
        studio.change(Message::PaletteQuery("add a cap".to_owned()));
        studio.change(Message::PaletteRunCurrent);
        assert_eq!(studio.shown, Shown::Split);
        assert!(studio.add_cap.is_some());
        studio.change(Message::Leave);
        assert!(studio.add_cap.is_none());

        // Show board from Boards tab switches back to Kits & Split view.
        studio.change(Message::Go(Tab::Boards));
        studio.change(Message::OpenPalette);
        studio.change(Message::PaletteQuery("show board".to_owned()));
        studio.change(Message::PaletteRunCurrent);
        assert_eq!(studio.tab, Tab::Kits);
        assert_eq!(studio.shown, Shown::Split);

        // Escape closes open palette cleanly.
        studio.change(Message::OpenPalette);
        assert!(studio.palette.open);
        studio.change(Message::Leave);
        assert!(!studio.palette.open);
    }

    #[test]
    fn blank_whitespace_apply_kit_prints_and_one_per_cap_fixes() {
        use fusio_core::surface::legends::Script;
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let key_a = named(&studio, "A");
        let key_b = named(&studio, "B");
        let key_c = named(&studio, "C");

        // Blank choice sets KeyPrints.blank (zero validation errors), whitespace custom text
        // is refused, and OnePerCap "A B" skips whitespace.
        studio.change(Message::Select(vec![key_a]));
        studio.change(Message::SetSelectedPrints(PrintChoice::Blank));
        assert!(
            studio
                .entry(key_a)
                .unwrap()
                .prints
                .as_ref()
                .is_some_and(|p| p.blank && p.text.is_none())
        );
        assert_eq!(studio.compiled.errors, []);

        studio.change(Message::ToggleCustomPrint(true));
        studio.change(Message::CustomPrintChanged("   ".to_owned()));
        assert!(studio.custom_print.warning.is_some());
        assert!(
            studio
                .entry(key_a)
                .unwrap()
                .prints
                .as_ref()
                .is_some_and(|p| p.blank)
        );
        studio.change(Message::StartInlineType(key_a));
        studio.change(Message::InlineTypeChanged("   ".to_owned()));
        studio.change(Message::CommitInlineType { advance: false });
        assert!(
            studio
                .entry(key_a)
                .unwrap()
                .prints
                .as_ref()
                .is_some_and(|p| p.blank)
        );

        studio.change(Message::Select(vec![key_a, key_b]));
        studio.change(Message::ToggleCustomPrint(true));
        // Whitespace-only input warns without changing caps in OnePerCap mode.
        studio.change(Message::CustomPrintChanged("   ".to_owned()));
        assert!(studio.custom_print.warning.is_some());
        assert_eq!(studio.entry(key_b).unwrap().prints, None);

        studio.change(Message::CustomPrintChanged("A B".to_owned()));
        assert_eq!(
            studio
                .entry(key_a)
                .unwrap()
                .prints
                .as_ref()
                .and_then(|p| p.text.as_deref()),
            Some("A")
        );
        assert_eq!(
            studio
                .entry(key_b)
                .unwrap()
                .prints
                .as_ref()
                .and_then(|p| p.text.as_deref()),
            Some("B")
        );
        assert_eq!(studio.compiled.errors, []);

        // After idle autosave refreshes baseline, backspacing/clearing in OnePerCap clears text.
        studio.change(Message::Rest(studio.typed));
        assert!(!studio.project.history().is_live());
        studio.change(Message::CustomPrintChanged("A".to_owned()));
        assert_eq!(studio.entry(key_b).unwrap().prints, None);
        studio.change(Message::CustomPrintChanged(String::new()));
        assert_eq!(studio.entry(key_a).unwrap().prints, None);

        // Closing Your own while a live edit is open finalizes history.
        studio.change(Message::CustomPrintChanged("XY".to_owned()));
        assert!(studio.project.history().is_live());
        studio.change(Message::ToggleCustomPrint(false));
        assert!(!studio.custom_print.open);
        assert!(!studio.project.history().is_live());

        // ApplyToWholeKit resolves unambiguous script override even when selected[0] is plain
        // or custom text, and refuses conflicting overrides or multi-kit selections.
        studio.change(Message::Select(vec![key_c]));
        studio.change(Message::SetSelectedPrints(PrintChoice::Script(
            Script::Hangul,
        )));
        studio.change(Message::Select(vec![key_a, key_c]));
        assert_eq!(
            studio.promotable_script_override(&studio.selected),
            Some(("base".to_owned(), Some(Script::Hangul), false, false))
        );
        studio.change(Message::SetSelectedPrints(PrintChoice::ApplyToWholeKit));
        assert_eq!(
            studio.key(key_c).0.options.script,
            Some(Script::Hangul),
            "kit should adopt Hangul from key_c even though key_a was selected[0]"
        );
        assert_eq!(studio.entry(key_c).unwrap().prints, None);
    }

    #[test]
    fn novelty_custom_legend_hover_and_selection_cleanup() {
        use fusio_core::surface::legends::Script;
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let key_a = named(&studio, "A");

        // Applying a novelty or custom legend clears KeyEntry.prints.
        studio.change(Message::Select(vec![key_a]));
        studio.change(Message::Edit(Edit::ChangeKeys {
            keys: vec![key_a.in_file(&studio.keyset)],
            change: crate::legends::wear(Some("fusio/pour")),
        }));
        assert_eq!(studio.entry(key_a).unwrap().prints, None);
        assert_eq!(studio.compiled.errors, []);

        studio.change(Message::SetSelectedPrints(PrintChoice::Script(
            Script::Hiragana,
        )));
        assert!(studio.entry(key_a).unwrap().prints.is_some());
        studio.change(Message::InLegends(legends::Message::PutLegendOn(
            "A".to_owned(),
            vec![key_a.in_file(&studio.keyset)],
        )));
        assert_eq!(studio.entry(key_a).unwrap().prints, None);

        // Identity-bearing Leave* messages ignore stale exits after entering another row.
        studio.change(Message::Select(vec![key_a]));
        studio.change(Message::HoverColour(Some("Ink".to_owned())));
        studio.change(Message::LeaveColour("Plaster".to_owned()));
        assert_eq!(studio.hover_colour.as_deref(), Some("Ink"));
        studio.change(Message::LeaveColour("Ink".to_owned()));
        assert_eq!(studio.hover_colour, None);

        studio.change(Message::HoverStyle(Some("alpha".to_owned())));
        studio.change(Message::LeaveStyle("mod".to_owned()));
        assert_eq!(studio.hover_style.as_deref(), Some("alpha"));
        studio.change(Message::LeaveStyle("alpha".to_owned()));
        assert_eq!(studio.hover_style, None);

        // SelectKit resets stale custom_print baseline and selected_case; SelectCase resets
        // inline_type/add_cap/context_menu/hover_style.
        studio.change(Message::Select(vec![key_a]));
        studio.change(Message::ToggleCustomPrint(true));
        studio.change(Message::CustomPrintChanged("X".to_owned()));
        studio.change(Message::SelectCase);
        assert!(!studio.custom_print.open);
        assert_eq!(studio.hover_style, None);
        assert!(studio.inline_type.is_none());
        assert!(studio.add_cap.is_none());
        studio.change(Message::SelectKit(0));
        assert_eq!(studio.selected_case, CaseFocus::None);
        assert!(!studio.custom_print.open);
        assert_eq!(studio.kit, 0);
    }

    #[test]
    fn custom_print_autosave_clear_add_cap_and_mixed_add_style() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let key_a = named(&studio, "A");
        let key_shift = named(&studio, "Shift");

        // Your own idle-autosaves on Rest, clears existing text, and closes docked panels.
        studio.change(Message::Select(vec![key_a]));
        studio.change(Message::OpenColour("Ember".to_owned()));
        assert!(studio.panel.is_some());
        studio.change(Message::ToggleCustomPrint(true));
        assert!(studio.panel.is_none());
        studio.change(Message::CustomPrintChanged("HI".to_owned()));
        assert!(studio.project.history().is_live());
        studio.change(Message::Rest(studio.typed));
        assert!(!studio.project.history().is_live());
        studio.change(Message::CustomPrintChanged(String::new()));
        studio.change(Message::CommitCustomPrint);
        assert_eq!(studio.entry(key_a).unwrap().prints, None);

        // ISO Enter candidate uses R3, width edit resets Iso shape, invalid width refused.
        studio.change(Message::ToggleAddCap);
        studio.change(Message::AddCapLegend("Enter".to_owned()));
        let iso = studio
            .add_cap_candidates("Enter")
            .into_iter()
            .find(|c| c.shape == Some(fusio_core::profile::CapShape::Iso))
            .expect("ISO Enter candidate");
        assert_eq!(iso.row, fusio_core::profile::SculptRow::R3);
        studio.change(Message::AddCapCandidate {
            legend: None,
            w: iso.w,
            h: iso.h,
            row: iso.row,
            shape: iso.shape,
        });
        studio.change(Message::AddCapWidth("1.75".to_owned()));
        let pop = studio.add_cap.as_ref().unwrap();
        assert_eq!(pop.shape, None);
        assert!((pop.h - 1.0).abs() < 1e-9);
        studio.change(Message::AddCapWidth("abc".to_owned()));
        let before_len = studio.keyset.kits[0].keys.len();
        studio.change(Message::CommitAddCap);
        assert_eq!(studio.keyset.kits[0].keys.len(), before_len);
        studio.change(Message::ToggleAddCap);

        // add_style in non-default colourway preserves default appearance on mixed styles.
        studio.change(Message::Edit(Edit::AddColourway {
            name: "night".to_owned(),
            like: DEFAULT_COLOURWAY.to_owned(),
        }));
        assert_eq!(studio.colourway, "night");
        let default_a_cap = studio.compiled.keyset.as_ref().unwrap().kits[key_a.kit].keys
            [key_a.key]
            .style
            .cap
            .hex;
        let default_shift_cap = studio.compiled.keyset.as_ref().unwrap().kits[key_shift.kit].keys
            [key_shift.key]
            .style
            .cap
            .hex;
        studio.change(Message::Select(vec![key_a, key_shift]));
        studio.change(Message::AddStyle);
        let default_ks = studio.compiled.keyset.as_ref().unwrap();
        assert_eq!(
            default_ks.kits[key_a.kit].keys[key_a.key].style.cap.hex,
            default_a_cap
        );
        assert_eq!(
            default_ks.kits[key_shift.kit].keys[key_shift.key]
                .style
                .cap
                .hex,
            default_shift_cap
        );
    }

    #[test]
    fn stale_board_job_and_palette_guards_work() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let key_a = named(&studio, "A");

        // board_look incorporates self.placement and stale Done::Board is ignored.
        let look0 = studio.board_look();
        studio.placement = 1;
        assert_ne!(studio.board_look(), look0);
        studio.board = None;
        studio.drawing_board = true;
        studio.drawn(Done::Board(0, Err("stale board error".to_owned())));
        assert!(!studio.drawing_board);
        assert!(studio.board.is_none());
        assert!(studio.failed.is_none());
        studio.placement = 0;

        // Palette hides selection items outside Tab::Kits and guards inapplicable ones.
        studio.change(Message::Select(vec![key_a]));
        let on_kits = crate::palette::items_for(&studio, "delete");
        assert!(on_kits.iter().any(|i| i.title.contains("Delete")));
        let latin_script = crate::palette::items_for(&studio, "replace latin");
        assert!(
            !latin_script
                .iter()
                .any(|i| i.title.contains("Replace Latin"))
        );
        let mod_items = crate::palette::items_for(&studio, "print selected modifiers");
        assert!(mod_items.is_empty());

        studio.change(Message::Go(Tab::Boards));
        let on_boards = crate::palette::items_for(&studio, "delete");
        assert!(!on_boards.iter().any(|i| i.title.contains("Delete")));
        let before_keys = studio.keyset.kits[key_a.kit].keys.len();
        studio.run_palette_action(Message::Delete);
        assert_eq!(studio.keyset.kits[key_a.kit].keys.len(), before_keys);

        // Print <script> on all of <kit> clears small_kana on non-kana scripts.
        studio.change(Message::Go(Tab::Kits));
        let kana_idx = studio
            .keyset
            .kits
            .iter()
            .position(|k| k.id == "kana")
            .unwrap();
        studio.kit = kana_idx;
        let opts = fusio_core::schema::LegendOptions {
            script: Some(fusio_core::surface::legends::Script::Hiragana),
            small_kana: true,
            ..Default::default()
        };
        studio.change(Message::Edit(Edit::SetKitLegends {
            id: "kana".to_owned(),
            options: opts,
        }));
        let hangul_item = crate::palette::items_for(&studio, "print hangul on all")
            .into_iter()
            .find(|i| i.title.contains("Print Hangul on all"))
            .expect("Print Hangul on all item");
        studio.run_palette_action(hangul_item.action);
        let kana = studio.keyset.kits.iter().find(|k| k.id == "kana").unwrap();
        assert_eq!(
            kana.options.script,
            Some(fusio_core::surface::legends::Script::Hangul)
        );
        assert!(!kana.options.small_kana);
        assert_eq!(studio.compiled.errors, []);

        // Font of script legends navigates to Typography; fill style navigates to Placements.
        let font_item = crate::palette::items_for(&studio, "font of the hangul")
            .into_iter()
            .find(|i| i.title.contains("Font of the hangul"))
            .unwrap();
        assert!(matches!(
            font_item.action,
            Message::InLegends(legends::Message::Show(legends::Screen::Typography))
        ));
        let fill_item = crate::palette::items_for(&studio, "seats without a cap")
            .into_iter()
            .find(|i| i.title.contains("Seats Without a Cap"))
            .unwrap();
        assert!(matches!(
            fill_item.action,
            Message::InBoards(boards::Message::See(boards::View::Placements))
        ));
    }

    #[test]
    fn shift_and_space_selection_does_not_show_mixed_note() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let key_shift = named(&studio, "Shift");
        let key_space = named(&studio, "Space");
        studio.change(Message::Select(vec![key_shift, key_space]));
        let mut shown = window(&studio);
        assert!(
            shown.find("Mixed:").is_err(),
            "Shift + Space should not render a bogus Mixed note"
        );
    }

    #[test]
    fn opening_iso_panel_takes_keyboard_focus_from_sheet_and_escape_steps_back_from_custom_editor()
    {
        let mut studio = opened(&DARK);
        let pressed = |key: Named| keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modified_key: keyboard::Key::Named(key),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        };
        let at = named(&studio, "F1");
        let before_count = studio.keyset.kits[at.kit].keys.len();
        let before_pos = studio.key(at).1.rect;
        studio.change(Message::Select(vec![at]));
        assert!(studio.keys_are_for_sheet());
        assert_eq!(studio.last_used, Used::Sheet);

        // Opening `+ ISO` must switch last_used to Used::Panel so Delete/Backspace/Arrows do not
        // mutate selected caps behind the panel.
        studio.change(Message::InIso(iso::Message::Open));
        assert_eq!(studio.panel, Some(Panel::AddKit(AddKitTab::RegionalIso)));
        assert_eq!(studio.last_used, Used::Panel);
        assert!(!studio.keys_are_for_sheet());
        for key in [
            Named::Backspace,
            Named::Delete,
            Named::ArrowLeft,
            Named::ArrowRight,
            Named::ArrowUp,
            Named::ArrowDown,
        ] {
            assert!(
                shortcut_in_panel(pressed(key)).is_none(),
                "{key:?} must not trigger sheet actions while Panel::AddKit(RegionalIso) is open"
            );
        }
        assert_eq!(studio.keyset.kits[at.kit].keys.len(), before_count);
        assert_eq!(studio.key(at).1.rect, before_pos);

        // Opening Custom Locale Editor and pressing Escape returns to Regional ISO tab (keeping
        // Panel::AddKit open and sheet keys blocked), then a second Escape closes the panel.
        studio.change(Message::InIso(iso::Message::OpenNewCustom));
        assert!(studio.iso.custom_editor.is_some());
        studio.change(Message::Leave);
        assert!(
            studio.iso.custom_editor.is_none(),
            "first Escape should close only the Custom Locale Editor"
        );
        assert_eq!(
            studio.panel,
            Some(Panel::AddKit(AddKitTab::RegionalIso)),
            "Panel::AddKit(RegionalIso) must remain open after stepping back from Custom Locale Editor"
        );
        assert_eq!(studio.last_used, Used::Panel);
        assert!(!studio.keys_are_for_sheet());

        studio.change(Message::Leave);
        assert_eq!(studio.panel, None, "second Escape should close Panel::Iso");
        assert!(studio.keys_are_for_sheet());
    }

    #[test]
    fn panel_escape_works_on_captured_input_and_preserves_non_escape_shortcuts() {
        let _ = crate::components::take_escape_closed_list();
        let escape = Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Escape),
            modified_key: keyboard::Key::Named(Named::Escape),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        });
        let command_key = |ch: &str| {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Character(ch.into()),
                modified_key: keyboard::Key::Character(ch.into()),
                physical_key: keyboard::key::Physical::Unidentified(
                    keyboard::key::NativeCode::Unidentified,
                ),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::COMMAND,
                text: None,
                repeat: false,
            })
        };
        let win = iced::window::Id::unique();

        // Focused text input inside a panel emits Status::Captured Escape without setting
        // ESCAPE_CLOSED_LIST: event_in_panel must emit Message::Leave on the first Escape.
        assert!(matches!(
            event_in_panel(escape.clone(), iced::event::Status::Captured, win),
            Some(Message::Leave)
        ));

        // Non-Escape panel shortcuts still fire on Status::Ignored.
        assert!(matches!(
            event_in_panel(command_key("z"), iced::event::Status::Ignored, win),
            Some(Message::Undo)
        ));
        assert!(matches!(
            event_in_panel(command_key("k"), iced::event::Status::Ignored, win),
            Some(Message::OpenPalette)
        ));
        assert!(matches!(
            event_in_panel(command_key("2"), iced::event::Status::Ignored, win),
            Some(Message::Go(Tab::Boards))
        ));

        // Closing a dropdown outside a modal must consume ESCAPE_CLOSED_LIST so it cannot poison
        // the next Captured Escape inside a panel.
        crate::components::set_escape_closed_list_for_test();
        assert!(event_in_sheet(escape.clone(), iced::event::Status::Captured, win).is_none());
        assert!(matches!(
            event_in_panel(escape.clone(), iced::event::Status::Captured, win),
            Some(Message::Leave)
        ));

        // When ESCAPE_CLOSED_LIST is set inside a panel, the Captured Escape closes only the
        // dropdown and does not emit Message::Leave.
        crate::components::set_escape_closed_list_for_test();
        assert!(event_in_panel(escape, iced::event::Status::Captured, win).is_none());
    }
}
