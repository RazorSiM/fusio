//! Boards and coverage: the keyset's keyboards, how to get another one, and what each of them is.
//!
//! A keyboard goes by the name of its placement in `keyset.json`. One whose layout cannot be read is
//! none of the loaded keyset, but it is in that file, and here is where somebody can repair it.

use std::collections::BTreeMap;
use std::sync::Arc;

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::body::ANGLES;
use fusio_core::layout::coverage::{SeatStatus, WornCap};
use fusio_core::layout::model::TYPING_ANGLES;
use fusio_core::schema::{
    CaseEntry, CaseOptions, ColourRef, KeyboardCamera, KeyboardCameras, LayoutFile, LayoutRef,
    LocaleRef, Placement,
};
use fusio_studio::audit::mark;
use fusio_studio::compiled::{MissingCap, key_for};
use fusio_studio::edit::Edit;
use fusio_studio::keyboards;
use fusio_studio::kitting;
use fusio_studio::seats::Seats;
use iced::Size;

use crate::app::{self, Studio, Tab};
use crate::audit::{self, Counting};
use crate::jobs::{self, Picture};
use crate::typing::{Field, number};

/// Human-readable title for a suggested per-board add-on kit (using curated board names and
/// locale titles instead of raw slugs).
pub(crate) fn addon_kit_title(
    placement_name: &str,
    placement: &Placement,
    draft: &fusio_studio::draft::ProjectDraft,
) -> String {
    let base = match &placement.layout {
        LayoutRef::Example(board) => crate::views::wizard::board_name(*board).to_owned(),
        LayoutRef::File(_) => humanize_slug(placement_name),
    };
    let Some(locale) = &placement.locale else {
        return sanitize_addon_title(&base);
    };
    let suffix = match locale {
        LocaleRef::Builtin(fusio_core::kit::iso::IsoLocale::Iso) => {
            return sanitize_addon_title(&base);
        }
        LocaleRef::Builtin(loc) => {
            let title = loc.title();
            if base.to_ascii_lowercase().contains("iso") {
                title.strip_suffix(" ISO").unwrap_or(title).to_owned()
            } else {
                title.to_owned()
            }
        }
        LocaleRef::File(path) => {
            if let Some(name) = draft.locales.get(path).map(|f| clean_title_chars(&f.name))
                && name.chars().any(char::is_alphanumeric)
            {
                name
            } else {
                let stem = std::path::Path::new(path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy();
                humanize_slug(&stem)
            }
        }
    };
    let clean_suffix = clean_title_chars(&suffix);
    if clean_suffix.is_empty() {
        sanitize_addon_title(&base)
    } else {
        sanitize_addon_title(&format!("{base} ({clean_suffix})"))
    }
}

/// Normalize slashes, strip forbidden/control characters, collapse whitespace, and trim
/// leading/trailing dashes and trailing dots without substituting fallback names.
fn clean_title_chars(raw: &str) -> String {
    const FORBIDDEN: &str = r#"\:*?"<>|"#;
    let normalized = raw.replace(" / ", " - ").replace('/', "-");
    let mut cleaned = String::with_capacity(normalized.len());
    let mut last_space = false;
    for ch in normalized.chars() {
        if FORBIDDEN.contains(ch) || ch.is_control() {
            continue;
        }
        if ch.is_whitespace() {
            if !last_space && !cleaned.is_empty() {
                cleaned.push(' ');
                last_space = true;
            }
        } else {
            cleaned.push(ch);
            last_space = false;
        }
    }
    cleaned
        .trim()
        .trim_matches('-')
        .trim_end_matches('.')
        .trim()
        .to_owned()
}

/// Replace or strip characters that `fusio_core::files::unfit` rejects (and avoid the reserved
/// `"Overview"` kit name) so the previewed title and created `KitFile.name` always match without
/// silently falling back to a raw hyphenated slug.
fn sanitize_addon_title(raw: &str) -> String {
    let cleaned = clean_title_chars(raw);
    if cleaned.eq_ignore_ascii_case("Overview") {
        return "Overview Add-on".to_owned();
    }
    if cleaned.is_empty() || fusio_core::files::unfit(&cleaned).is_some() {
        "Add-on".to_owned()
    } else {
        cleaned
    }
}

fn humanize_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "tkl" => "TKL".to_owned(),
            "iso" => "ISO".to_owned(),
            "ansi" => "ANSI".to_owned(),
            "hhkb" => "HHKB".to_owned(),
            "wkl" => "WKL".to_owned(),
            "xt" => "XT".to_owned(),
            "frl" => "FRL".to_owned(),
            "uk" => "UK".to_owned(),
            "us" => "US".to_owned(),
            _ => {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => {
                        let mut out = first.to_uppercase().to_string();
                        out.push_str(chars.as_str());
                        out
                    }
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What scrolls if there are many keyboards.
pub const CARDS: &str = "keyboards";
/// Stable widget ID for the built-in board search input.
pub const SEARCH: &str = "boards-search";

/// How many pictures of keyboards are drawn at once.
const AT_ONCE: usize = 2;

#[derive(Debug, Clone)]
pub enum Message {
    /// See the keyboards, or what the kits cover of the built-in curated boards.
    See(View),
    /// See a keyboard, by the name of its placement.
    Choose(String),
    /// Take a keyboard out of the keyset.
    Delete(String),

    /// This is what somebody looks for.
    Search(String),
    AddExample(ExampleBoard),
    /// What there was to know about it is known.
    HideNotes,

    /// The pointer is over this seat now.
    Over(Option<usize>),
    /// A seat was clicked.
    Press(usize),
    /// Close what is open beside a seat.
    Dismiss,
    /// See the styles that caps can be made up in.
    OfferStyles,
    /// Caps go to this kit.
    Into(String),
    /// Add the cap that the open seat wants.
    AddCap,
    /// Have the layout accept what could go on the open seat, so that pictures show it there.
    PutThere,

    /// Smart delta decision card: where all missing caps of the active board should go.
    DeltaChoice(DeltaChoice),
    /// Style for the new delta caps (`None` = auto-match alpha/mod style per cap).
    DeltaStyle(Option<String>),
    /// Apply all missing caps (or fill) in one Undo step.
    ApplyDelta,
    /// Dismiss the one-question card and inspect/fix individual seats instead.
    DismissDelta,
    /// Re-open the one-question card for the currently selected board.
    OpenDelta,
    /// Filter highlighted seats on the board canvas by status (clicking again clears).
    Filter(Option<SeatFilter>),
    /// Resolve all missing / wrong-row / stand-in seats of the current board at once.
    FixAll,
    /// Open or close the inline case colour swatch picker in the board inspector.
    ToggleCasePicker,
    /// Set or clear `Placement.case` on the active board without copying built-in layouts.
    SetBoardCase(Option<ColourRef>),

    /// Have this camera take a picture or not.
    Turn(KeyboardCamera),
    /// Localize this placement to an ISO national or custom locale (`None` = US / layout default).
    Locale(Option<LocaleRef>),
    /// Make up caps in this style, or none.
    Fill(Option<String>),
    /// Try the kit at this place earlier or later than the one before or after it.
    Earlier(usize),
    Later(usize),
    /// Take caps from this kit too, after the others.
    Use(String),
    LeaveOut(String),
    /// Take the caps of some legend from another kit first: begin with it, or do not.
    OfferSwap(bool),
    SwapLegend(String),
    SwapTo(String),
    Unswap(String),

    /// Have the project's own file of a built-in keyboard.
    Copy,
    /// Have a case, or none.
    Case(bool),
    Split(bool),

    /// A card's picture is so large.
    CardSized(Size),
    Drawn(String, (u64, u64), Result<Arc<Picture>, String>),
    InAudit(audit::Message),
}

impl Message {
    /// Whether it only tells what has come of something, and nobody has done anything.
    pub fn is_passive(&self) -> bool {
        match self {
            Self::Over(_) | Self::CardSized(_) | Self::Drawn(..) => true,
            Self::InAudit(message) => message.is_passive(),
            _ => false,
        }
    }
}

/// What this part shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Placements,
    Audit,
}

/// Active status filter on the board coverage canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatFilter {
    AsDesigned,
    CouldFit,
    WrongRow,
    Filled,
    Missing,
}

impl SeatFilter {
    pub fn matches_seat(self, seat: &fusio_studio::seats::SeatAt) -> bool {
        match self {
            Self::AsDesigned => seat.status() == SeatStatus::AsDesigned,
            Self::CouldFit => seat.status() == SeatStatus::CouldFit,
            Self::WrongRow => {
                seat.status() == SeatStatus::WrongRow
                    || seat
                        .shown
                        .as_ref()
                        .is_some_and(|s| s.cap.row() != seat.report.needs.row())
            }
            Self::Filled => seat.status() == SeatStatus::Filled,
            Self::Missing => seat.status() == SeatStatus::Missing,
        }
    }
}

/// Where the missing delta caps of a keyboard should go when resolved all at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeltaChoice {
    /// Create a new add-on kit named after the keyboard and wire the placement to wear it.
    NewKit,
    /// Append auto-packed directly into the primary (first) kit.
    IntoBase,
    /// Append auto-packed into a specific existing kit.
    IntoKit(String),
    /// Do not add caps to any kit; use placement `fill` for preview pictures only.
    FillOnly,
}

/// Active "one question" decision card for a keyboard that lacks caps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaQuestion {
    pub board: String,
    pub choice: DeltaChoice,
    /// `None` auto-matches each cap's alpha/mod style; `Some(name)` applies that style to all.
    pub style: Option<String>,
    /// Whether this board was just added in this session.
    pub just_added: bool,
}

impl DeltaQuestion {
    pub fn for_board(board: &str, just_added: bool) -> Self {
        Self {
            board: board.to_owned(),
            choice: DeltaChoice::NewKit,
            style: None,
            just_added,
        }
    }
}

/// Whether the inline case colour swatch picker is expanded in the board inspector.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CasePicker {
    #[default]
    Closed,
    Open,
}

impl CasePicker {
    pub fn is_open(self) -> bool {
        self == Self::Open
    }
}

/// What this part knows besides the project.
#[derive(Debug, Default)]
pub struct Boards {
    /// Whether it shows. When it does again, much may have happened.
    is_open: bool,
    pub view: View,
    /// The keyboard that is looked at. All parts of the studio show it, unless it cannot be shown.
    chosen: Option<String>,
    /// The place of the one that the other parts showed when this one did last.
    left_at: Option<usize>,

    /// Whether its card has to come into view, if it is not there.
    is_sought: bool,

    pub search: String,
    /// What there is to know about the keyboard that was taken in last, with its name.
    notes: Option<(String, Vec<String>)>,

    /// The keyset and the keyboard that the seats are of.
    seen: Option<(Arc<Keyset>, Option<String>)>,
    /// `None` if there is something wrong with the layout.
    pub seats: Option<Arc<Seats>>,
    pub over: Option<usize>,
    /// The seat that something is open beside.
    pub open: Option<usize>,
    pub offers_styles: bool,
    /// What can be put on the open seat.
    to_put: Option<ToPut>,
    /// The kit that caps go to, if somebody has chosen one.
    pub kit: Option<String>,
    /// A new entry of `swap`, while somebody makes it.
    pub swap: Option<NewSwap>,
    /// Active "one question" delta resolution card for a board with missing caps.
    pub question: Option<DeltaQuestion>,
    /// Active seat status filter highlighted on the keyboard canvas.
    pub filter: Option<SeatFilter>,
    /// Whether the inline case colour swatch picker is expanded in the board inspector.
    pub case_picker: CasePicker,

    cards: BTreeMap<String, Card>,
    card_size: Size,
    /// What tells whether the curated compatibility audit has to be counted again.
    pub(crate) mark: Option<u64>,
    pub counting: Counting,
}

/// The cap that pictures would have on a seat if the layout accepted its legend, if there is one.
#[derive(Debug)]
struct ToPut {
    seats: Arc<Seats>,
    seat: usize,
    cap: Option<WornCap>,
}

/// A legend whose caps are to be from another kit first. The kit is chosen last.
#[derive(Debug, Default)]
pub struct NewSwap {
    pub legend: Option<String>,
}

/// The picture of a keyboard on its card.
#[derive(Debug, Default)]
struct Card {
    /// What it has to look like.
    look: (u64, u64),
    picture: Option<Arc<Picture>>,
    is_drawing: bool,
    /// What it looked like when it could not be drawn.
    failed: Option<(u64, u64)>,
}

impl Boards {
    /// Bring the card of the keyboard that is looked at into view.
    pub fn seek(&mut self) {
        self.is_sought = true;
    }

    /// The cap that can be put on the open seat, so that pictures have it there.
    pub fn to_put(&self) -> Option<&WornCap> {
        self.to_put.as_ref()?.cap.as_ref()
    }

    /// The picture of a keyboard, if it is drawn.
    pub fn picture(&self, name: &str) -> Option<&Picture> {
        self.cards.get(name)?.picture.as_deref()
    }

    /// What to know about a keyboard that was taken in just now.
    pub fn notes(&self, name: &str) -> &[String] {
        let notes = self.notes.as_ref().filter(|(of, _)| of == name);
        notes.map_or(&[], |(_, notes)| notes)
    }

    /// Active one-question card for `board`, if open.
    pub fn active_question(&self, board: &str) -> Option<&DeltaQuestion> {
        self.question.as_ref().filter(|q| q.board == board)
    }

    /// Something is called differently now.
    pub fn renamed(&mut self, name: &str, new: &str) {
        for own in [
            self.chosen.as_mut(),
            self.notes.as_mut().map(|(own, _)| own),
            self.question.as_mut().map(|q| &mut q.board),
        ] {
            if let Some(own) = own.filter(|own| *own == name) {
                new.clone_into(own);
            }
        }
        if let Some(mut card) = self.cards.remove(name) {
            // Whoever draws it brings it under the name that it had.
            card.is_drawing = false;
            self.cards.insert(new.to_owned(), card);
        }
    }
}

/// Send something to this part.
pub fn tell(message: Message) -> app::Message {
    app::Message::InBoards(message)
}

impl Studio {
    /// Something happened in this part.
    pub fn in_boards(&mut self, message: Message) {
        match message {
            Message::See(view) => {
                self.boards.view = view;
                self.boards.open = None;
            }
            Message::Choose(name) => self.boards.chosen = Some(name),
            Message::Delete(name) => self.edit(false, |_| Edit::DeletePlacement(name)),

            Message::Search(text) => {
                self.boards.search = text;
            }
            Message::AddExample(board) => self.add_board(board, Vec::new()),
            Message::HideNotes => self.boards.notes = None,

            Message::CardSized(size) => self.boards.card_size = size,
            Message::Drawn(name, look, picture) => self.boards.drawn(&name, look, picture),
            Message::InAudit(message) => self.in_audit(message),
            message => self.on_board(message),
        }
    }

    /// Something happened on the keyboard that shows, or beside it.
    fn on_board(&mut self, message: Message) {
        match message {
            Message::Over(seat) => self.boards.over = seat,
            Message::Press(seat) => self.press(seat),
            Message::Dismiss => self.boards.open = None,
            Message::OfferStyles => self.boards.offers_styles = true,
            Message::Into(kit) => self.boards.kit = Some(kit),
            Message::AddCap => self.add_cap(),
            Message::PutThere => self.put_there(),
            Message::DeltaChoice(choice) => {
                if let Some(q) = &mut self.boards.question {
                    q.choice = choice;
                }
            }
            Message::DeltaStyle(style) => {
                if let Some(q) = &mut self.boards.question {
                    q.style = style;
                }
            }
            Message::ApplyDelta => self.apply_delta(),
            Message::DismissDelta => self.boards.question = None,
            Message::OpenDelta => {
                if let Some((name, _)) = self.own_board() {
                    self.boards.question = Some(DeltaQuestion::for_board(name, false));
                }
            }
            Message::Filter(filter) => {
                self.boards.filter = if self.boards.filter == filter {
                    None
                } else {
                    filter
                };
            }
            Message::FixAll => self.fix_all_seats(),
            Message::ToggleCasePicker => {
                self.boards.case_picker = if self.boards.case_picker.is_open() {
                    CasePicker::Closed
                } else {
                    CasePicker::Open
                };
            }
            Message::SetBoardCase(case) => {
                self.boards.case_picker = CasePicker::Closed;
                self.change_placement(|own| own.case = case);
            }
            message => self.on_placement_rule(message),
        }
    }

    fn on_placement_rule(&mut self, message: Message) {
        match message {
            Message::Turn(camera) => self.turn(camera),
            Message::Locale(locale) => {
                self.boards.open = None;
                self.change_placement(|own| own.locale = locale);
            }
            Message::Fill(style) => {
                self.boards.open = None;
                self.change_placement(|own| own.fill = style);
            }
            Message::Earlier(place) | Message::Later(place) => {
                let to = match message {
                    Message::Earlier(_) => place.checked_sub(1),
                    _ => Some(place + 1),
                };
                self.change_placement(|own| {
                    if let Some(to) = to.filter(|to| place.max(*to) < own.kits.len()) {
                        own.kits.swap(place, to);
                    }
                });
            }
            Message::Use(kit) => self.change_placement(|own| {
                if !own.kits.contains(&kit) {
                    own.kits.push(kit);
                }
            }),
            Message::LeaveOut(kit) => {
                let only = self.own_board().is_some_and(|(_, own)| own.kits == [&*kit]);
                if only {
                    self.refused = Some("a keyboard takes caps from one kit at least".to_owned());
                } else {
                    self.change_placement(|own| own.kits.retain(|other| *other != kit));
                }
            }
            Message::OfferSwap(is_open) => self.boards.swap = is_open.then(NewSwap::default),
            Message::SwapLegend(legend) => {
                self.boards.swap = Some(NewSwap {
                    legend: Some(legend),
                });
            }
            Message::SwapTo(kit) => {
                let new = self.boards.swap.take();
                if let Some(legend) = new.and_then(|new| new.legend) {
                    self.change_placement(|own| own.swap.insert(legend, kit));
                }
            }
            Message::Unswap(legend) => {
                self.change_placement(|own| drop(own.swap.remove(&legend)));
            }

            Message::Copy => {
                let name = self.own_board().map(|(name, _)| name.to_owned());
                let copy = name.and_then(|name| keyboards::copying(&self.project, &name));
                if let Some(edit) = copy {
                    self.edit(false, |_| edit);
                }
            }
            Message::Case(has_one) => self.change_layout(|layout| {
                layout.case = Some(if has_one {
                    CaseEntry::Made(CaseOptions::default())
                } else {
                    CaseEntry::None
                });
            }),
            Message::Split(split) => self.change_layout(|layout| {
                let own = case_options(layout);
                layout.case = Some(CaseEntry::Made(CaseOptions { split, ..own }));
            }),
            _ => {}
        }
    }

    /// Close what is open here. Whether there was anything.
    pub fn leave_boards(&mut self) -> bool {
        let boards = &mut self.boards;
        if boards.view == View::Audit {
            return boards.counting.selected_family.take().is_some();
        }
        if boards.open.take().is_some()
            || boards.swap.take().is_some()
            || boards.question.take().is_some()
            || std::mem::take(&mut boards.case_picker).is_open()
        {
            return true;
        }
        if boards.filter.take().is_some() {
            return true;
        }
        !std::mem::take(&mut boards.search).is_empty()
    }

    // ------------------------------------------------------------------------ what there is

    /// The keyboard that is looked at, as `keyset.json` has it.
    pub fn own_board(&self) -> Option<(&str, &Placement)> {
        let placements = &self.project.now().keyset.as_deref()?.placements;
        let shown = self.keyset.placements.get(self.placement);
        let chosen = self.boards.chosen.as_deref();
        let name = chosen
            .filter(|name| placements.contains(name))
            .or_else(|| shown.map(|shown| &*shown.name));
        let own = name.and_then(|name| placements.iter().find(|(own, _)| *own == name));
        own.or_else(|| placements.iter().next())
    }

    /// The layout of that keyboard if it is a file of the project's own, with the file's path.
    /// `None` for a built-in one, and for a file that is not there or cannot be read.
    pub fn own_layout(&self) -> Option<(&str, &LayoutFile)> {
        let (_, own) = self.own_board()?;
        let LayoutRef::File(path) = &own.layout else {
            return None;
        };
        Some((path, self.project.now().layouts.get(path)?))
    }

    /// Its place among the keyset's keyboards that can be shown.
    pub fn board_place(&self) -> Option<usize> {
        let (name, _) = self.own_board()?;
        let mut all = self.keyset.placements.iter();
        all.position(|own| own.name == name)
    }

    /// The kit that caps for the keyboard go to.
    pub fn kit_for_board(&self) -> Option<String> {
        let (name, own) = self.own_board()?;
        let chosen = self.boards.kit.clone();
        chosen
            .filter(|kit| own.kits.contains(kit))
            .or_else(|| self.kit_for(name))
    }

    // ------------------------------------------------------------------------ getting another

    pub(crate) fn add_board(&mut self, board: ExampleBoard, notes: Vec<String>) {
        self.add_board_with_locale(board, None, notes);
    }

    pub(crate) fn add_board_with_locale(
        &mut self,
        board: ExampleBoard,
        locale: Option<fusio_core::schema::LocaleRef>,
        notes: Vec<String>,
    ) {
        let Some((name, edit)) = keyboards::adding_with_locale(&self.project, board, locale) else {
            return;
        };
        if self.edited(false, |_| edit) {
            let has_missing = self
                .compiled
                .boards
                .iter()
                .any(|b| b.name == name && !b.missing.is_empty());
            let boards = &mut self.boards;
            boards.chosen = Some(name.clone());
            boards.is_sought = true;
            boards.notes = Some((name.clone(), notes));
            boards.search.clear();
            boards.view = View::Placements;
            boards.question = has_missing.then(|| DeltaQuestion::for_board(&name, true));
        }
    }

    /// Open Boards & Coverage on `board` with its one-question delta card active.
    pub fn open_board_question(&mut self, board: &str) {
        self.panel = None;
        self.go(Tab::Boards);
        self.show_new_board(board.to_owned());
        self.follow_boards();
        let has_missing = self
            .compiled
            .boards
            .iter()
            .any(|b| b.name == board && !b.missing.is_empty());
        if has_missing {
            self.boards.question = Some(DeltaQuestion::for_board(board, false));
        }
    }

    /// Temporary fill style index used to render missing caps "as they would look" while the
    /// one-question delta card is active for the currently displayed board.
    pub fn preview_fill_style(&self) -> Option<usize> {
        if self.tab != Tab::Boards || self.boards.view != View::Placements {
            return None;
        }
        let placement = self.keyset.placements.get(self.placement)?;
        let q = self.boards.active_question(&placement.name)?;
        let board = self.compiled.boards.get(self.placement)?;
        if board.missing.is_empty() {
            return None;
        }
        if let Some(style_name) = &q.style
            && let Some(idx) = self
                .keyset
                .styles
                .iter()
                .position(|s| s.name == *style_name)
        {
            return Some(idx);
        }
        // Default preview fill: pick the majority style that `Auto-matched (alpha / mod)` will
        // actually assign to the missing caps (e.g., cream `alpha` for spacebars/letters).
        let available: Vec<&str> = self.keyset.styles.iter().map(|s| s.name.as_str()).collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for cap in &board.missing {
            let style = kitting::default_style_for(&cap.legend, &available);
            *counts.entry(style).or_insert(0) += cap.count;
        }
        if let Some((best, _)) = counts.into_iter().max_by_key(|(_, n)| *n)
            && let Some(idx) = self.keyset.styles.iter().position(|s| s.name == best)
        {
            return Some(idx);
        }
        (!self.keyset.styles.is_empty()).then_some(0)
    }

    /// Apply the active one-question delta resolution in a single Undo step.
    fn apply_delta(&mut self) {
        let Some(question) = self.boards.question.clone() else {
            return;
        };
        let Some(board_report) = self
            .compiled
            .boards
            .iter()
            .find(|b| b.name == question.board)
        else {
            self.boards.question = None;
            return;
        };
        let missing = board_report.missing.clone();
        if missing.is_empty() {
            self.boards.question = None;
            return;
        }
        let Some(placement) = self
            .project
            .now()
            .keyset
            .as_deref()
            .and_then(|ks| ks.placements.get(&question.board))
            .cloned()
        else {
            return;
        };
        match self.build_delta_edit(&question, &missing, placement) {
            Ok(edit) => {
                if self.edited(false, |_| edit) {
                    self.boards.question = None;
                    self.boards.open = None;
                }
            }
            Err(why) => self.refused = Some(why),
        }
    }

    fn build_delta_edit(
        &self,
        question: &DeltaQuestion,
        missing: &[fusio_studio::compiled::MissingCap],
        placement: Placement,
    ) -> Result<Edit, String> {
        let fallback_style = self
            .keyset
            .styles
            .first()
            .map(|s| s.name.clone())
            .ok_or_else(|| "add a style before adding caps".to_owned())?;
        let build_keys = |options: &fusio_core::schema::LegendOptions| {
            self.delta_key_entries(missing, question.style.as_deref(), options)
        };

        match question.choice {
            DeltaChoice::FillOnly => {
                let fill_style = question.style.clone().unwrap_or_else(|| {
                    self.preview_fill_style()
                        .and_then(|idx| self.keyset.styles.get(idx))
                        .map_or(fallback_style, |s| s.name.clone())
                });
                let mut updated = placement;
                updated.fill = Some(fill_style);
                Ok(Edit::SetPlacement {
                    name: question.board.clone(),
                    placement: updated,
                })
            }
            DeltaChoice::NewKit => {
                let title = addon_kit_title(&question.board, &placement, self.project.now());
                let (new_id, add_empty) = kitting::empty_kit_edit(&self.keyset, &title);
                let Edit::AddKit { id, mut kit, at } = add_empty else {
                    return Err("could not create a new kit".to_owned());
                };
                if let Some(first_kit) = self.keyset.kits.first() {
                    kit.legends = first_kit.options.clone();
                }
                let mut keys = build_keys(&kit.legends);
                kitting::pack_entries(&mut keys, 0.0);
                kit.keys = keys;
                let mut updated = placement;
                if !updated.kits.contains(&new_id) {
                    updated.kits.push(new_id);
                }
                Ok(Edit::Several(vec![
                    Edit::AddKit { id, kit, at },
                    Edit::SetPlacement {
                        name: question.board.clone(),
                        placement: updated,
                    },
                ]))
            }
            DeltaChoice::IntoBase | DeltaChoice::IntoKit(_) => {
                self.append_delta_into_kit(question, missing, placement)
            }
        }
    }

    fn append_delta_into_kit(
        &self,
        question: &DeltaQuestion,
        missing: &[fusio_studio::compiled::MissingCap],
        placement: Placement,
    ) -> Result<Edit, String> {
        let target_id = match question.choice {
            DeltaChoice::IntoKit(ref id) => id.clone(),
            _ => self
                .keyset
                .kits
                .first()
                .map(|k| k.id.clone())
                .ok_or_else(|| "there is no kit to add caps into".to_owned())?,
        };
        let target_kit = self.project.now().kits.get(&target_id).ok_or_else(|| {
            format!("kits/{target_id}.json cannot be read, so nothing can be added")
        })?;
        let start_y = target_kit
            .keys
            .iter()
            .map(|k| kitting::entry_bounds(k).y1)
            .fold(0.0_f64, f64::max);
        let start_y = if start_y > 0.0 {
            ((start_y + 0.25) * 4.0).ceil() / 4.0
        } else {
            0.0
        };
        let mut keys =
            self.delta_key_entries(missing, question.style.as_deref(), &target_kit.legends);
        kitting::pack_entries(&mut keys, start_y);
        let new_bounds = target_kit
            .keys
            .iter()
            .chain(keys.iter())
            .map(kitting::entry_bounds)
            .reduce(|a, b| a.union(b))
            .unwrap_or_default();
        let mut edits = vec![Edit::AddKeys {
            kit: target_id.clone(),
            keys,
        }];
        edits.extend(kitting::kit_shifts_for_growth(
            &self.keyset,
            &target_id,
            new_bounds,
        ));
        if !placement.kits.contains(&target_id) {
            let mut updated = placement;
            updated.kits.push(target_id);
            edits.push(Edit::SetPlacement {
                name: question.board.clone(),
                placement: updated,
            });
        }
        Ok(if edits.len() == 1 {
            edits.remove(0)
        } else {
            Edit::Several(edits)
        })
    }

    fn delta_key_entries(
        &self,
        missing: &[fusio_studio::compiled::MissingCap],
        style_override: Option<&str>,
        options: &fusio_core::schema::LegendOptions,
    ) -> Vec<fusio_core::schema::KeyEntry> {
        let available: Vec<&str> = self.keyset.styles.iter().map(|s| s.name.as_str()).collect();
        let mut entries = Vec::new();
        for cap in missing {
            let style = style_override.map_or_else(
                || kitting::default_style_for(&cap.legend, &available),
                str::to_owned,
            );
            for _ in 0..cap.count {
                entries.push(key_for(&cap.cap, &cap.legend, &style, options, [0.0, 0.0]));
            }
        }
        entries
    }

    /// Show one that has come from elsewhere.
    pub fn show_new_board(&mut self, name: String) {
        self.boards.chosen = Some(name);
        self.boards.is_sought = true;
        self.boards.view = View::Placements;
    }

    /// See one of the keyset's keyboards, with what there is to do about a seat open beside it.
    pub fn show_seat(&mut self, board: String, seat: Option<&str>) {
        // Whatever this part does when it opens comes first.
        self.follow_boards();
        self.show_new_board(board);
        self.follow_boards();
        let seats = self.boards.seats.as_ref();
        self.boards.offers_styles = false;
        self.boards.open = seat.zip(seats).and_then(|(seat, seats)| {
            let mut seats = seats.0.iter();
            seats.position(|own| own.report.seat == seat)
        });
    }

    // ----------------------------------------------------------------------------- its seats

    /// A seat that is right leads to its key. Beside any other there is what can be done about it.
    fn press(&mut self, seat: usize) {
        let own = self.boards.seats.as_ref().and_then(|all| all.0.get(seat));
        let Some(own) = own else { return };
        if own.is_right() {
            if let Some(key) = own.key(&self.keyset) {
                self.change(app::Message::ShowKey(key));
            }
            return;
        }
        self.boards.open = Some(seat);
        self.boards.offers_styles = false;
    }

    fn add_cap(&mut self) {
        let seats = self.boards.seats.clone();
        let wanted = self.boards.open.zip(seats);
        let wanted = wanted.and_then(|(seat, seats)| seats.wanted(seat));
        if let (Some(cap), Some(kit)) = (wanted, self.kit_for_board()) {
            self.add_missing(&kit, &cap);
        }
    }

    /// Resolve every lacking seat of the current board at once: if caps are missing, open the
    /// one-question delta card; otherwise pack all needed wrong-row / stand-in caps cleanly into
    /// the target kit (shifting kits below if needed) in 1 Undo step.
    fn fix_all_seats(&mut self) {
        let Some((name, placement)) = self.own_board() else {
            return;
        };
        let (name, placement) = (name.to_owned(), placement.clone());
        let has_missing = self
            .compiled
            .boards
            .iter()
            .any(|b| b.name == name && !b.missing.is_empty());
        if has_missing {
            self.boards.open = None;
            self.boards.question = Some(DeltaQuestion::for_board(&name, false));
            return;
        }
        let Some(seats) = self.boards.seats.clone() else {
            return;
        };
        let Some(kit_id) = self.kit_for_board() else {
            return;
        };
        let mut counts: BTreeMap<(fusio_core::profile::spec::CapSpec, String), usize> =
            BTreeMap::new();
        for seat in &seats.0 {
            if !matches!(seat.status(), SeatStatus::WrongRow | SeatStatus::CouldFit) {
                continue;
            }
            let legend = seat.report.accepts.first().cloned().unwrap_or_default();
            if !legend.is_empty() {
                *counts.entry((seat.report.needs, legend)).or_insert(0) += 1;
            }
        }
        let needed: Vec<MissingCap> = counts
            .into_iter()
            .map(|((cap, legend), count)| MissingCap {
                cap,
                legend,
                count,
                seats: Vec::new(),
            })
            .collect();
        if needed.is_empty() {
            return;
        }
        let question = DeltaQuestion {
            board: name,
            choice: DeltaChoice::IntoKit(kit_id),
            style: None,
            just_added: false,
        };
        match self.append_delta_into_kit(&question, &needed, placement) {
            Ok(edit) => {
                if self.edited(false, |_| edit) {
                    self.boards.open = None;
                }
            }
            Err(why) => self.refused = Some(why),
        }
    }

    fn put_there(&mut self) {
        let own = self.own_board().map(|(name, _)| name.to_owned());
        let open = self.boards.open.zip(self.boards.to_put());
        let Some(((seat, cap), name)) = open.zip(own) else {
            return;
        };
        match keyboards::accepting(&self.project, &name, seat, &cap.legend) {
            Some(edit) => self.edit(false, |_| edit),
            None => self.refused = Some(format!("the layout of {name} cannot be changed")),
        }
    }

    // ------------------------------------------------------------------------ what it says

    fn change_placement(&mut self, change: impl FnOnce(&mut Placement)) {
        let Some((name, own)) = self.own_board() else {
            return;
        };
        let (name, mut placement) = (name.to_owned(), own.clone());
        change(&mut placement);
        self.edit(false, |_| Edit::SetPlacement { name, placement });
    }

    fn turn(&mut self, camera: KeyboardCamera) {
        self.change_placement(|own| {
            let mut cameras: Vec<_> = own.camera.iter().collect();
            match cameras.iter().position(|other| *other == camera) {
                Some(place) => drop(cameras.remove(place)),
                None => cameras.push(camera),
            }
            // The last one stays: a keyboard has a picture.
            if let Some(cameras) = KeyboardCameras::new(cameras) {
                own.camera = cameras;
            }
        });
    }

    /// The change of the layout's file, or why it cannot be: with a new mistake in it, the keyboard
    /// would not show any more.
    fn layout_edit(&self, change: impl FnOnce(&mut LayoutFile)) -> Option<Result<Edit, String>> {
        let (path, before) = self.own_layout()?;
        let mut layout = before.clone();
        change(&mut layout);
        let path = path.to_owned();
        let harm = keyboards::harm(before, &layout, self.keyset.rows());
        Some(match harm {
            Some(problem) => Err(problem.message),
            None => Ok(Edit::SetLayout { path, layout }),
        })
    }

    fn change_layout(&mut self, change: impl FnOnce(&mut LayoutFile)) {
        match self.layout_edit(change) {
            Some(Ok(edit)) => self.edit(false, |_| edit),
            Some(Err(why)) => self.refused = Some(why),
            None => {}
        }
    }

    /// The edit that a text in one of this part's fields asks for.
    pub fn typed_on_board(&self, field: Field, text: &str) -> Option<Edit> {
        let text = text.trim();
        match field {
            Field::BoardName => {
                let (name, _) = self.own_board()?;
                (!text.is_empty()).then(|| Edit::RenamePlacement {
                    name: name.to_owned(),
                    new: text.to_owned(),
                })
            }
            Field::TypingAngle => {
                let angle = number(text).filter(|angle| TYPING_ANGLES.contains(angle))?;
                let edit = self.layout_edit(|layout| layout.typing_angle_deg = angle)?;
                edit.ok()
            }
            Field::CaseColour => {
                let hex = format!("#{}", text.trim_start_matches('#')).parse().ok()?;
                let edit = self.layout_edit(|layout| {
                    let own = case_options(layout);
                    layout.case = Some(CaseEntry::Made(CaseOptions {
                        colour: Some(hex),
                        ..own
                    }));
                })?;
                let layout_edit = edit.ok()?;
                // Clear any placement-level override so the new layout hex is visible immediately.
                if let Some((name, placement)) = self.own_board()
                    && placement.case.is_some()
                {
                    let mut updated = placement.clone();
                    updated.case = None;
                    return Some(Edit::Several(vec![
                        layout_edit,
                        Edit::SetPlacement {
                            name: name.to_owned(),
                            placement: updated,
                        },
                    ]));
                }
                Some(layout_edit)
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------------------- keeping up

    /// How far down the card of the keyboard is that was added or asked for elsewhere, from 0 for the
    /// first to 1 for the last. Once: then whoever scrolls stays where they are.
    pub fn sought_card(&mut self) -> Option<f32> {
        let shows = self.tab == Tab::Boards && self.boards.view == View::Placements;
        if !shows || !std::mem::take(&mut self.boards.is_sought) {
            return None;
        }
        let (name, _) = self.own_board()?;
        let mut names = self.project.now().keyset.as_deref()?.placements.names();
        let last = names.len().saturating_sub(1).max(1);
        Some(names.position(|own| own == name)? as f32 / last as f32)
    }

    /// Do what this part needs after anything has happened anywhere, while it shows.
    pub fn follow_boards(&mut self) {
        if self.tab != Tab::Boards {
            if std::mem::take(&mut self.boards.is_open) {
                self.boards.left_at = Some(self.placement);
            }
            return;
        }
        if !std::mem::replace(&mut self.boards.is_open, true) {
            // One that cannot be shown is chosen only here.
            if self.boards.left_at != Some(self.placement) {
                self.boards.chosen = None;
            }
            self.boards.is_sought = true;
            self.boards.open = None;
            self.boards.over = None;
        }
        self.follow_keyset();
        self.follow_open();
        self.draw_cards();
        self.count_again();
    }

    fn follow_keyset(&mut self) {
        let name = self.own_board().map(|(name, _)| name.to_owned());
        let place = self.board_place();
        // It stays the same one when others come and go before it.
        self.boards.chosen.clone_from(&name);
        if let Some(place) = place.filter(|place| *place != self.placement) {
            self.show_board(place);
        }
        let boards = &mut self.boards;
        if let Some((keyset, of)) = &boards.seen {
            if *of != name {
                boards.open = None;
                boards.swap = None;
                boards.filter = None;
                boards.case_picker = CasePicker::Closed;
                if boards.question.as_ref().map(|q| &q.board) != name.as_ref() {
                    boards.question = None;
                }
            } else if Arc::ptr_eq(keyset, &self.keyset) {
                return;
            }
        }
        // Close the one-question card once its board has no missing caps left.
        if let Some(q) = &boards.question {
            let still_missing = self
                .compiled
                .boards
                .iter()
                .any(|b| b.name == q.board && !b.missing.is_empty());
            if !still_missing {
                boards.question = None;
            }
        }
        boards.seen = Some((Arc::clone(&self.keyset), name));
        let seats = place.and_then(|place| {
            let placement = &self.keyset.placements[place];
            Seats::of(&self.keyset, placement).map(Arc::new)
        });
        let own = |seat: &usize| seats.as_ref()?.0.get(*seat);
        boards.open = boards
            .open
            .filter(|n| own(n).is_some_and(|seat| !seat.is_right()));
        boards.over = boards.over.filter(|n| own(n).is_some());
        boards.seats = seats;
        let own = self.project.now().keyset.as_deref();
        boards.mark = own.map(|own| mark(&self.keyset, own));

        let mut before = std::mem::take(&mut boards.cards);
        let shown = self.keyset.placements.iter().zip(&self.compiled.boards);
        for (placement, _) in shown.filter(|(_, board)| board.layout.is_some()) {
            let look = self.looks.of_board(&self.keyset, placement);
            let mut card = before.remove(&placement.name).unwrap_or_default();
            card.look = (look, self.assets);
            boards.cards.insert(placement.name.clone(), card);
        }
    }

    /// Find out what can be put on the seat that something is open beside. That takes as long as a
    /// picture's caps do, so it is done once for each.
    fn follow_open(&mut self) {
        let of = self.boards.open.zip(self.boards.seats.clone());
        let Some((seat, seats)) = of else {
            self.boards.to_put = None;
            return;
        };
        let known = self.boards.to_put.as_ref();
        if known.is_some_and(|known| known.seat == seat && Arc::ptr_eq(&known.seats, &seats)) {
            return;
        }
        let placement = self.board_place();
        let placement = placement.map(|place| &self.keyset.placements[place]);
        let cap = placement.and_then(|own| seats.to_put(&self.keyset, own, seat));
        let cap = cap.cloned();
        self.boards.to_put = Some(ToPut { seats, seat, cap });
    }

    /// Begin with pictures of keyboards that are not there yet, or not as they should be.
    fn draw_cards(&mut self) {
        let size = self.boards.card_size;
        if size.width <= 0.0 {
            return;
        }
        let scale = self.scale;
        let mut drawing = self
            .boards
            .cards
            .values()
            .filter(|card| card.is_drawing)
            .count();
        let mut work = Vec::new();
        for (place, placement) in self.keyset.placements.iter().enumerate() {
            let Some(card) = self.boards.cards.get_mut(&placement.name) else {
                continue;
            };
            let is_right = card.picture.as_ref().is_some_and(|picture| {
                let wanted = Picture::scale_for(picture.size_mm, size, scale);
                picture.look == card.look && picture.is_at(wanted)
            });
            if is_right || card.is_drawing || card.failed == Some(card.look) {
                continue;
            }
            if drawing >= AT_ONCE {
                break;
            }
            drawing += 1;
            card.is_drawing = true;
            work.push((place, placement.name.clone(), card.look));
        }
        for (place, name, look) in work {
            let keyset = Arc::clone(&self.keyset);
            self.later(move |tell_all| {
                let placement = &keyset.placements[place];
                let picture = jobs::Board::fitting(&keyset, placement, size, scale, look);
                let picture = picture.map(Arc::new).map_err(|error| error.to_string());
                tell_all(tell(Message::Drawn(name, look, picture)));
            });
        }
    }
}

impl Boards {
    fn drawn(&mut self, name: &str, look: (u64, u64), picture: Result<Arc<Picture>, String>) {
        let Some(card) = self.cards.get_mut(name) else {
            return;
        };
        card.is_drawing = false;
        match picture {
            Ok(picture) => card.picture = Some(picture),
            Err(_) => card.failed = Some(look),
        }
    }
}

/// What a layout says about its case. Without one, what is usual.
pub fn case_options(layout: &LayoutFile) -> CaseOptions {
    match layout.case {
        Some(CaseEntry::Made(options)) => options,
        _ => CaseOptions::default(),
    }
}

/// Why a layout that says nothing about a case has none.
pub fn leans_too_far(layout: &LayoutFile) -> bool {
    layout.case.is_none() && !ANGLES.contains(&layout.typing_angle_deg)
}

#[cfg(test)]
mod tests;
