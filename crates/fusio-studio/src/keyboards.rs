//! Keyboards that a keyset can get: Fusio's own examples and all of QMK's [`Catalogue`], how to find
//! one of them, and what adding it changes.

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
use fusio_core::{Diagnostic, FusioError, ValidationError, files};

use crate::catalogue::{Catalogue, Found, words};
use crate::edit::{Edit, free_name};
use crate::project::Project;

/// How far a keyboard of QMK's leans, which QMK does not say, in degrees.
const USUAL_ANGLE: f64 = 6.0;

/// What there is with some words in its name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matches<'a> {
    /// Fusio's own, each with how many keys it has.
    pub examples: Vec<(ExampleBoard, usize)>,
    pub qmk: Found<'a>,
}

/// Fusio's own, each with its names in small letters, without anything between their words, and its
/// keys.
static EXAMPLES: LazyLock<Vec<(ExampleBoard, String, usize)>> = LazyLock::new(|| {
    let boards = ExampleBoard::ALL.iter();
    let boards = boards.map(|&board| {
        let layout = board.layout();
        let names = format!("{board} {}", layout.name).to_lowercase();
        (board, words(&names).concat(), layout.seats.len())
    });
    boards.collect()
});

/// Fusio's own keyboards, in their order, each with how many keys it has.
pub fn examples() -> impl Iterator<Item = (ExampleBoard, usize)> {
    EXAMPLES.iter().map(|(board, _, keys)| (*board, *keys))
}

/// Fusio's own keyboards with all of these words in their names, and at most so many of QMK's, as
/// [`Catalogue::search`] finds them. Those that are only alike are for when there is nothing else.
/// Without words there is nothing to look for.
#[must_use]
pub fn search<'a>(catalogue: Option<&'a Catalogue>, text: &str, most: usize) -> Matches<'a> {
    let asked = words(&text.to_lowercase());
    if asked.is_empty() {
        return Matches::default();
    }
    let has_all = |name: &str| asked.iter().all(|word| name.contains(word));
    let examples = EXAMPLES.iter().filter(|(_, name, _)| has_all(name));
    let examples: Vec<_> = examples.map(|(board, _, keys)| (*board, *keys)).collect();
    let qmk = catalogue.map(|catalogue| catalogue.search(text, most));
    let qmk = qmk.filter(|found| !found.is_guess || examples.is_empty());
    Matches {
        qmk: qmk.unwrap_or_default(),
        examples,
    }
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
    let name = words(&name.to_lowercase()).join("-");
    Ok(Taken {
        // Not everything that QMK calls a keyboard can be the name of a file everywhere.
        name: match files::unfit(&name) {
            Some(_) => format!("keyboard-{name}").trim_end_matches('-').to_owned(),
            None => name,
        },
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
        locale: None,
        kits: keyset.kits.iter().map(|kit| kit.kit.clone()).collect(),
        fill: None,
        swap: NameMap::default(),
        camera: KeyboardCameras::default(),
        case: None,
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
    let file = as_file(project, *board, board.layout());
    Some(on_file(name, placement, file))
}

/// The change that has a seat accept one more legend, for this placement of the keyboard. The seat goes
/// by its place in the layout. A built-in keyboard becomes a file of the project's own. `None` if
/// there is no such seat, or no file that can be changed.
#[must_use]
pub fn accepting(project: &Project, name: &str, seat: usize, legend: &str) -> Option<Edit> {
    let now = project.now();
    let placement = now.keyset.as_deref()?.placements.get(name)?;
    let accept = |mut layout: LayoutFile| {
        let accepted = &mut layout.seats.get_mut(seat)?.accepted_legends;
        accepted.push(legend.to_owned());
        Some(layout)
    };
    match &placement.layout {
        LayoutRef::File(path) => {
            let layout = accept(LayoutFile::clone(now.layouts.get(path)?))?;
            let path = path.clone();
            Some(Edit::SetLayout { path, layout })
        }
        LayoutRef::Example(board) => {
            let file = as_file(project, *board, accept(board.layout())?);
            Some(on_file(name, placement, file))
        }
    }
}

/// A built-in keyboard's layout, which may have changed, with the path of a file for it.
fn as_file(project: &Project, board: ExampleBoard, layout: LayoutFile) -> (String, LayoutFile) {
    (project.layout_path(board.as_str(), &layout), layout)
}

/// The change that puts a placement on the layout of a file, and writes that.
fn on_file(name: &str, placement: &Placement, file: (String, LayoutFile)) -> Edit {
    let placement = Placement {
        layout: LayoutRef::File(file.0.clone()),
        ..placement.clone()
    };
    with_file(name.to_owned(), placement, Some(file))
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
    Path::new(path).starts_with("layouts") && !files::leads_outside(path)
}
