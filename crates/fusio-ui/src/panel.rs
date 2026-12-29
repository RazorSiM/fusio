//! What can be open over the kit sheet.

use fusio_core::Diagnostic;
use fusio_studio::compiled::{Advisory, Compiled, MissingCap};

use crate::hsv::Hsv;

/// Something that is open over the kit sheet.
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    /// The editor of a palette colour.
    Colour { name: String, hsv: Hsv },
    /// The editor of a style.
    Style { name: String },
    /// Everything that is wrong, or worth a look.
    Problems(Shelf),
    /// The kits that can be added.
    Presets,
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
    /// A cap that this keyboard needs and no kit has.
    Missing(&'a str, &'a MissingCap),
    Hint(&'a Advisory),
    /// A keyboard on which everything is right, with how many seats it has.
    Covered(&'a str, usize),
    /// The files are all right.
    Valid,
}

/// The code of a seat that has no cap.
const MISSING: &str = "missing-cap";

impl Entry<'_> {
    pub fn shelf(&self) -> Shelf {
        match self {
            Self::Failed(_) | Self::Error(_) | Self::Missing(..) => Shelf::Errors,
            Self::Hint(_) => Shelf::Hints,
            Self::Covered(..) | Self::Valid => Shelf::Passed,
        }
    }

    /// All that there is to say about a project, the worst first. `failed` is why it cannot be drawn.
    pub fn all<'a>(compiled: &'a Compiled, failed: Option<&'a str>) -> Vec<Entry<'a>> {
        // Seats without a cap are told by the cap, because that is what can be added.
        let errors = compiled.errors.iter().filter(|error| error.code != MISSING);
        let boards = compiled.boards.iter();
        let missing = boards.clone().flat_map(|board| {
            let caps = board.missing.iter();
            caps.map(|cap| Entry::Missing(&board.name, cap))
        });
        let hints = compiled.advisories.iter().map(Entry::Hint);
        let covered = boards.filter(|board| {
            board.layout.is_some() && board.totals.missing == 0 && board.totals.wrong_row == 0
        });
        let covered = covered.map(|board| Entry::Covered(&board.name, board.totals.seats));
        let errors: Vec<_> = errors.map(Entry::Error).collect();
        let valid = errors.is_empty().then_some(Entry::Valid);
        let failed = failed.map(Entry::Failed).into_iter();
        failed
            .chain(errors)
            .chain(missing)
            .chain(hints)
            .chain(valid)
            .chain(covered)
            .collect()
    }
}
