//! QMK's keyboards for a [`Survey`](crate::layout::survey::Survey) of what kits cover.

use std::collections::BTreeMap;

use rayon::prelude::*;
use serde::Serialize;

use super::archive::Archive;
use super::board::{Board, BoardLayout, Boards};
use super::import;
use crate::layout::model::Layout;
use crate::layout::survey::{Candidate, Keyboard, Survey};
use crate::profile::bottom_row::Rows;
use crate::{Diagnostic, FusioError};

/// The fewest keys of a keyboard. What has less is a numpad or a macro pad, and so is a layout of
/// one half only.
pub const LEAST_KEYS: usize = 30;

/// The keyboards of an archive with 30 keys or more, and the standard layouts of that size.
#[derive(Debug, Clone)]
pub struct Keyboards {
    /// By their names. All that is in one folder of a maker is one keyboard, with the layouts of all
    /// its revisions: they are one design.
    pub keyboards: Vec<Keyboard>,
    /// By their names.
    pub standard: Vec<Keyboard>,
}

impl Keyboards {
    /// All of them, with layouts for a keyset's caps, or for the usual ones of a profile.
    #[must_use]
    pub fn new(archive: &Archive, rows: impl Into<Rows>) -> Self {
        let rows = rows.into();
        let all = Boards::new(archive).all().into_par_iter();
        let all = all.filter_map(|(name, board)| match board {
            Ok(board) => {
                let layouts = board.layouts.iter();
                let layouts = layouts.filter(|layout| layout.keys.len() >= LEAST_KEYS);
                let layouts = layouts.map(|layout| candidate(archive, &board, layout, rows));
                let keyboard = Keyboard {
                    name: name.to_owned(),
                    is_split: board.layouts.iter().any(|layout| board.is_split(layout)),
                    layouts: layouts.collect(),
                };
                (!keyboard.layouts.is_empty()).then_some((board.standard, keyboard))
            }
            Err(error) => Some((false, unreadable(name, error))),
        });
        let (standard, boards): (Vec<_>, Vec<_>) = all
            .collect::<Vec<_>>()
            .into_iter()
            .partition(|(is_standard, _)| *is_standard);
        let mut keyboards: BTreeMap<String, Keyboard> = BTreeMap::new();
        for (_, board) in boards {
            let name = design(&board.name);
            if let Some(known) = keyboards.get_mut(name) {
                known.is_split |= board.is_split;
                known.layouts.extend(board.layouts);
            } else {
                let name = name.to_owned();
                keyboards.insert(name.clone(), Keyboard { name, ..board });
            }
        }
        Self {
            keyboards: keyboards.into_values().collect(),
            standard: standard.into_iter().map(|(_, layout)| layout).collect(),
        }
    }
}

/// What the kits cover of an archive's keyboards, as `fusio coverage --qmk --json` answers it.
#[derive(Debug, Clone, Serialize)]
pub struct Report<'a> {
    source: Source<'a>,
    #[serde(flatten)]
    survey: &'a Survey,
}

/// Which state of QMK's repository a survey is of.
#[derive(Debug, Clone, Serialize)]
struct Source<'a> {
    /// `None` if the archive does not say.
    commit: Option<&'a str>,
    date: &'a str,
    least_keys: usize,
}

impl<'a> Report<'a> {
    #[must_use]
    pub fn new(archive: &'a Archive, survey: &'a Survey) -> Self {
        Self {
            source: Source {
                commit: Some(archive.commit()).filter(|commit| !commit.is_empty()),
                date: archive.date(),
                least_keys: LEAST_KEYS,
            },
            survey,
        }
    }
}

/// The keyboard that a folder is a revision of: `maker/board` for `maker/board/rev1`.
fn design(name: &str) -> &str {
    let end = name.match_indices('/').nth(1);
    end.map_or(name, |(end, _)| &name[..end])
}

fn candidate(archive: &Archive, board: &Board, layout: &BoardLayout, rows: Rows) -> Candidate {
    match import::layout(archive, board, layout, 0.0) {
        Ok(import) => Candidate {
            layout: Layout::new(&import.layout, &layout.name, rows),
            is_guessed: import
                .notes
                .iter()
                .any(|note| note.code == "legend-by-place"),
        },
        Err(problems) => Candidate {
            layout: Err(problems),
            is_guessed: false,
        },
    }
}

/// A keyboard whose files are broken.
fn unreadable(name: &str, error: FusioError) -> Keyboard {
    let problems = match error {
        FusioError::Validation(problems) => problems,
        FusioError::External(problem) => problem.into(),
        other => Diagnostic::new("", "", "unreadable-board", other.to_string()).into(),
    };
    Keyboard {
        name: name.to_owned(),
        is_split: false,
        layouts: vec![Candidate {
            layout: Err(problems),
            is_guessed: false,
        }],
    }
}
