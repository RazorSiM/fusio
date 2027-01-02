//! What can be open over the kit sheet.

use fusio_core::Diagnostic;
use fusio_core::layout::coverage::Totals;
use fusio_studio::compiled::{Advisory, Compiled, MissingCap};

use crate::hsv::Hsv;

/// Active tab inside the unified Add a Kit panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AddKitTab {
    #[default]
    FromBoards,
    RegionalIso,
    Presets,
}

/// Something that is open over the kit sheet.
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    /// The editor of a palette colour.
    Colour { name: String, hsv: Hsv },
    /// The editor of a style.
    Style { name: String },
    /// Everything that is wrong, or worth a look.
    Problems(Shelf),
    /// Unified 3-tab Add a Kit panel (`From Boards | Regional ISO | Presets`).
    AddKit(AddKitTab),
}

/// Which of the problems show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shelf {
    #[default]
    All,
    Errors,
    Hints,
    Passed,
}

/// A line in the list of problems.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry<'a> {
    /// The project cannot be drawn, whatever its files say.
    Failed(&'a str),
    Error(&'a Diagnostic),
    /// A keyboard that lacks caps — grouped into one entry with all its missing caps.
    MissingBoard {
        board: &'a str,
        missing: &'a [MissingCap],
    },
    Hint(&'a Advisory),
    /// A keyboard with a cap that fits on every seat, and how these fare.
    Fitting(&'a str, Totals),
    /// The files are all right.
    Valid,
}

impl Entry<'_> {
    pub fn shelf(&self) -> Shelf {
        match self {
            Self::Failed(_) | Self::Error(_) | Self::MissingBoard { .. } => Shelf::Errors,
            Self::Hint(_) => Shelf::Hints,
            Self::Fitting(..) | Self::Valid => Shelf::Passed,
        }
    }

    /// All that there is to say about a project, the worst first. `failed` is why it cannot be drawn.
    pub fn all<'a>(compiled: &'a Compiled, failed: Option<&'a str>) -> Vec<Entry<'a>> {
        let errors = compiled.mistakes();
        let boards = compiled.boards.iter();
        let missing = boards.clone().filter_map(|board| {
            (!board.missing.is_empty()).then_some(Entry::MissingBoard {
                board: &board.name,
                missing: &board.missing,
            })
        });
        let hints = compiled.advisories.iter().map(Entry::Hint);
        let fitting = boards.filter(|board| {
            board.layout.is_some() && board.totals.missing == 0 && board.totals.wrong_row == 0
        });
        let fitting = fitting.map(|board| Entry::Fitting(&board.name, board.totals));
        let errors: Vec<_> = errors.map(Entry::Error).collect();
        let valid = errors.is_empty().then_some(Entry::Valid);
        let failed = failed.map(Entry::Failed).into_iter();
        failed
            .chain(errors)
            .chain(missing)
            .chain(hints)
            .chain(valid)
            .chain(fitting)
            .collect()
    }
}
