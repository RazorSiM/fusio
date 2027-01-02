//! Keyboards that a keyset can get: Fusio's curated built-in layouts, how to find one, and what
//! adding it changes.

use std::path::Path;
use std::sync::LazyLock;

use fusio_core::layout::ExampleBoard;
use fusio_core::layout::model::Layout;
use fusio_core::layout::survey::Family;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::schema::{KeyboardCameras, LayoutFile, LayoutRef, LocaleRef, NameMap, Placement};
use fusio_core::{Diagnostic, files};

use crate::audit::family_name;
use crate::edit::{Edit, free_name};
use crate::project::Project;

/// The 9 curated keyboard families presented across the Wizard, Boards sidebar, and Kit Builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BoardFamily {
    Sixty,
    SixtyFive,
    SeventyFive,
    Tkl,
    FullAndNum,
    Forty,
    Ortho,
    AliceAndErgo,
    Split,
}

impl BoardFamily {
    /// All 9 families in display order, partitioning every board in [`ExampleBoard::ALL`].
    pub const ALL: [Self; 9] = [
        Self::Sixty,
        Self::SixtyFive,
        Self::SeventyFive,
        Self::Tkl,
        Self::FullAndNum,
        Self::Forty,
        Self::Ortho,
        Self::AliceAndErgo,
        Self::Split,
    ];

    /// Full heading label for sidebars and section headers.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sixty => "60%",
            Self::SixtyFive => "65%",
            Self::SeventyFive => "75%",
            Self::Tkl => "TKL (80%)",
            Self::FullAndNum => "1800, 96%, Full & Numpad",
            Self::Forty => "40% & Sub-40%",
            Self::Ortho => "Ortholinear",
            Self::AliceAndErgo => "Alice & Ergo",
            Self::Split => "Split",
        }
    }

    /// Compact label for filter pills and chips.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Sixty => "60%",
            Self::SixtyFive => "65%",
            Self::SeventyFive => "75%",
            Self::Tkl => "TKL",
            Self::FullAndNum => "1800 / Full",
            Self::Forty => "40%",
            Self::Ortho => "Ortho",
            Self::AliceAndErgo => "Alice / Ergo",
            Self::Split => "Split",
        }
    }

    /// Classify a curated [`ExampleBoard`] into one of the 9 UI families.
    #[must_use]
    pub const fn of(board: ExampleBoard) -> Self {
        match board.family() {
            Family::Sixty => Self::Sixty,
            Family::SixtyFive => Self::SixtyFive,
            Family::SeventyFive => Self::SeventyFive,
            Family::Tkl => Self::Tkl,
            Family::NinetySix | Family::FullSize | Family::Numpad => Self::FullAndNum,
            Family::Forty => Self::Forty,
            Family::Ortho => Self::Ortho,
            Family::Alice | Family::Ergo => Self::AliceAndErgo,
            Family::Split | Family::Other => Self::Split,
        }
    }

    /// Every curated board belonging to this family, preserving [`ExampleBoard::ALL`] order.
    #[must_use]
    pub fn boards(self) -> Vec<ExampleBoard> {
        ExampleBoard::ALL
            .iter()
            .copied()
            .filter(|&board| Self::of(board) == self)
            .collect()
    }
}

/// Normalized lowercase alphanumeric words from `text`.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Fusio's built-in keyboards, each with its searchable text (slug, display name, family) and
/// seat count.
static EXAMPLES: LazyLock<Vec<(ExampleBoard, String, usize)>> = LazyLock::new(|| {
    ExampleBoard::ALL
        .iter()
        .map(|&board| {
            let layout = board.layout();
            let names = format!("{board} {} {}", layout.name, family_name(board.family()));
            (board, words(&names).concat(), layout.seats.len())
        })
        .collect()
});

/// Fusio's built-in keyboards, in their order, each with how many keys it has.
pub fn examples() -> impl Iterator<Item = (ExampleBoard, usize)> {
    EXAMPLES.iter().map(|(board, _, keys)| (*board, *keys))
}

/// Built-in keyboards with all of these words in their slug, name, or family.
/// Returns an empty list when `text` has no searchable words.
#[must_use]
pub fn search(text: &str) -> Vec<(ExampleBoard, usize)> {
    let asked = words(text);
    if asked.is_empty() {
        return Vec::new();
    }
    EXAMPLES
        .iter()
        .filter(|(_, name, _)| asked.iter().all(|word| name.contains(word)))
        .map(|(board, _, keys)| (*board, *keys))
        .collect()
}

// ---------------------------------------------------------------------------- what that changes

/// The change that gives a project another built-in keyboard, taking caps from all kits in their
/// order, and what it is called there. `None` if the project cannot be read.
#[must_use]
pub fn adding(project: &Project, board: ExampleBoard) -> Option<(String, Edit)> {
    adding_with_locale(project, board, None)
}

/// Like [`adding`], optionally attaching an ISO locale override and suffixing the placement name.
#[must_use]
pub fn adding_with_locale(
    project: &Project,
    board: ExampleBoard,
    locale: Option<LocaleRef>,
) -> Option<(String, Edit)> {
    let keyset = project.now().keyset.as_deref()?;
    let base = match &locale {
        Some(LocaleRef::Builtin(loc)) => format!("{board}-{}", loc.as_str()),
        Some(LocaleRef::File(path)) => {
            let stem = Path::new(path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if stem.is_empty() || files::unfit(&stem).is_some() {
                board.to_string()
            } else {
                format!("{board}-{stem}")
            }
        }
        None => board.to_string(),
    };
    let name = free_name(&base, "-", keyset.placements.names());
    let placement = Placement {
        layout: LayoutRef::Example(board),
        locale,
        kits: keyset.kits.iter().map(|kit| kit.kit.clone()).collect(),
        fill: None,
        swap: NameMap::default(),
        camera: KeyboardCameras::default(),
        case: None,
    };
    Some((name.clone(), Edit::SetPlacement { name, placement }))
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
