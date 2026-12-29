//! Keyboards that a keyset can get: Fusio's own examples and all that QMK knows, how to find one of
//! them, and what adding it changes.

use std::path::Path;
use std::sync::LazyLock;

use fusio_core::kit::import::Note;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::model::Layout;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::board::Boards;
use fusio_core::qmk::import;
use fusio_core::schema::{KeyboardCameras, LayoutFile, LayoutRef, NameMap, Placement};
use fusio_core::{Diagnostic, FusioError, ValidationError};

use crate::edit::{Edit, free_name};
use crate::project::Project;

/// How far a keyboard of QMK's leans, which QMK does not say, in degrees.
const USUAL_ANGLE: f64 = 6.0;

/// A keyboard of QMK's, or one of its standard layouts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub is_standard: bool,
    /// At least one.
    pub layouts: Vec<ListedLayout>,
    /// Its name as it is looked for.
    plain: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedLayout {
    /// `LAYOUT_60_ansi`
    pub name: String,
    pub keys: usize,
}

/// All that can be chosen in QMK's repository. Reading it takes a moment, so do it once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalogue {
    pub boards: Vec<Listed>,
}

impl Catalogue {
    /// Those whose files can be read.
    #[must_use]
    pub fn of(archive: &Archive) -> Self {
        let all = Boards::new(archive).all().into_iter();
        let boards = all.filter_map(|(name, board)| {
            let board = board.ok()?;
            let layouts = board.layouts.iter().map(|layout| ListedLayout {
                name: layout.name.clone(),
                keys: layout.keys.len(),
            });
            Some(Listed {
                name: name.to_owned(),
                is_standard: board.standard,
                layouts: layouts.collect(),
                plain: plain(name),
            })
        });
        Self {
            boards: boards.collect(),
        }
    }
}

/// A keyboard that was looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found<'a> {
    /// One of Fusio's own, with how many keys it has.
    Example(ExampleBoard, usize),
    Qmk(&'a Listed),
}

/// Fusio's own, each with its plain name and its keys.
static EXAMPLES: LazyLock<Vec<(ExampleBoard, String, usize)>> = LazyLock::new(|| {
    let boards = ExampleBoard::ALL.iter();
    let boards = boards.map(|&board| {
        let layout = board.layout();
        let name = plain(&format!("{board} {}", layout.name));
        (board, name, layout.seats.len())
    });
    boards.collect()
});

/// Fusio's own keyboards, in their order.
pub fn examples() -> impl Iterator<Item = Found<'static>> {
    let examples = EXAMPLES.iter();
    examples.map(|(board, _, keys)| Found::Example(*board, *keys))
}

/// Every keyboard with all of these words in its name, the likeliest first: Fusio's own, then the
/// standard layouts, then the others. Whether words are parted by a space, `_`, `-` or `/` makes no
/// difference. Without words there is nothing to look for.
#[must_use]
pub fn search<'a>(catalogue: Option<&'a Catalogue>, text: &str) -> Vec<Found<'a>> {
    let text = plain(text);
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let has_all = |name: &str| words.iter().all(|word| name.contains(word));
    let examples = EXAMPLES.iter().filter(|(_, name, _)| has_all(name));
    let examples = examples.map(|(board, _, keys)| Found::Example(*board, *keys));
    let listed = catalogue.into_iter().flat_map(|all| &all.boards);
    let mut listed: Vec<&Listed> = listed.filter(|board| has_all(&board.plain)).collect();
    // A word that begins a part of the name is likelier what was meant than one inside it.
    let begins = |name: &str| {
        let mut parts = name.split(' ');
        parts.any(|part| part.starts_with(words[0]))
    };
    listed.sort_by_cached_key(|board| {
        let name = &board.plain;
        (
            *name != text,
            !board.is_standard,
            !begins(name),
            name.len(),
            name.clone(),
        )
    });
    examples.chain(listed.into_iter().map(Found::Qmk)).collect()
}

/// A name in small letters, with nothing but spaces between its parts.
fn plain(name: &str) -> String {
    let parts = name.split(|letter: char| !letter.is_alphanumeric());
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    parts.join(" ").to_lowercase()
}

// ------------------------------------------------------------------------------------ taking one

/// A keyboard that is taken in from elsewhere.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    /// What its placement and its file can be called.
    pub name: String,
    pub layout: LayoutFile,
    /// What had to be guessed or left out.
    pub notes: Vec<Note>,
}

/// Take a keyboard of QMK's for these caps. One with several layouts needs the name of one.
pub fn take(
    archive: &Archive,
    board: &str,
    layout: Option<&str>,
    rows: Rows,
) -> Result<Taken, String> {
    let failed = |error: FusioError| match error {
        FusioError::Validation(problems) => told(&problems),
        FusioError::External(problem) => problem.message,
        error => error.to_string(),
    };
    let board = Boards::new(archive).find(board).map_err(failed)?;
    let own = board.layout(layout).map_err(failed)?;
    let import = import::layout(archive, &board, own, USUAL_ANGLE).map_err(|error| told(&error))?;
    Layout::new(&import.layout, &board.name, rows).map_err(|error| told(&error))?;
    // Whose keyboard it is makes the name long, and the layout says it.
    let short = board.name.split_once('/').map(|(_, name)| name);
    let mut name = short.unwrap_or(&board.name).to_owned();
    if board.layouts.len() > 1 {
        let own = own.name.trim_start_matches("LAYOUT");
        name = format!("{name} {own}");
    }
    Ok(Taken {
        name: plain(&name).replace(' ', "-"),
        layout: import.layout,
        notes: import.notes,
    })
}

/// The first problem in words for people.
fn told(problems: &ValidationError) -> String {
    let first = problems.diagnostics.first();
    first.map_or_else(String::new, |problem| match &*problem.code {
        "overlapping-seats" => "its keys lie on each other here, because QMK draws all options of \
                                this layout at once: take another of its layouts"
            .to_owned(),
        _ => problem.message.clone(),
    })
}

/// The name of a board and that of its layout, as QMK calls them, from the name that an import gives a
/// layout.
#[must_use]
pub fn origin(layout: &str) -> (&str, Option<&str>) {
    match layout.split_once(' ') {
        Some((board, layout)) => (board, Some(layout)),
        None => (layout, None),
    }
}

// ---------------------------------------------------------------------------- what that changes

/// A keyboard for a keyset.
#[derive(Debug, Clone, PartialEq)]
pub enum New {
    Example(ExampleBoard),
    Taken(Box<Taken>),
}

/// The change that gives a project another keyboard, which takes caps from all kits in their order,
/// and what it is called there. `None` if the project cannot be read.
#[must_use]
pub fn adding(project: &Project, new: New) -> Option<(String, Edit)> {
    let keyset = project.now().keyset.as_deref()?;
    let (name, file) = match new {
        New::Example(board) => (board.to_string(), Err(LayoutRef::Example(board))),
        New::Taken(taken) => (taken.name, Ok(taken.layout)),
    };
    let name = free_name(&name, "-", keyset.placements.names());
    let (layout, file) = match file {
        Ok(layout) => {
            let path = project.layout_path(&name, &layout);
            (LayoutRef::File(path.clone()), Some((path, layout)))
        }
        Err(example) => (example, None),
    };
    let placement = Placement {
        layout,
        kits: keyset.kits.iter().map(|kit| kit.kit.clone()).collect(),
        fill: None,
        swap: NameMap::default(),
        camera: KeyboardCameras::default(),
    };
    Some((name.clone(), with_file(name, placement, file)))
}

/// The change that writes a built-in keyboard as a file of the project's own, for this placement of
/// it. `None` if it is no built-in one.
#[must_use]
pub fn copying(project: &Project, name: &str) -> Option<Edit> {
    let placement = project.now().keyset.as_deref()?.placements.get(name)?;
    let LayoutRef::Example(board) = &placement.layout else {
        return None;
    };
    let layout = board.layout();
    let path = project.layout_path(board.as_str(), &layout);
    let placement = Placement {
        layout: LayoutRef::File(path.clone()),
        ..placement.clone()
    };
    Some(with_file(name.to_owned(), placement, Some((path, layout))))
}

fn with_file(name: String, placement: Placement, file: Option<(String, LayoutFile)>) -> Edit {
    let placement = Edit::SetPlacement { name, placement };
    match file {
        Some((path, layout)) => Edit::Several(vec![placement, Edit::SetLayout { path, layout }]),
        None => placement,
    }
}

/// What would be wrong with a layout after a change that was not wrong before it. The project's
/// keyboard would be gone from view with it, so better do not make such a change.
#[must_use]
pub fn harm(before: &LayoutFile, after: &LayoutFile, rows: Rows) -> Option<Diagnostic> {
    let problems = |layout| {
        let problems = Layout::new(layout, "", rows).err();
        problems.map(|problems| problems.diagnostics)
    };
    let known = problems(before).unwrap_or_default();
    let mut new = problems(after).unwrap_or_default().into_iter();
    new.find(|problem| known.iter().all(|known| known.code != problem.code))
}

/// Whether a path is that of a layout in the usual folder.
#[must_use]
pub fn is_own(path: &str) -> bool {
    Path::new(path).starts_with("layouts")
}
