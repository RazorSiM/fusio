//! QMK's keyboards for a [`Survey`](crate::layout::survey::Survey) of what kits cover.

use std::collections::BTreeMap;

use rayon::prelude::*;

use super::archive::Archive;
use super::board::{Board, BoardLayout, Boards, loosened};
use super::import;
use crate::layout::model::Layout;
use crate::layout::survey::{Candidate, Keyboard};
use crate::profile::ProfileId;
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
    /// All of them, with layouts for caps of this profile.
    #[must_use]
    pub fn new(archive: &Archive, profile: ProfileId) -> Self {
        let all = Boards::new(archive).all().into_par_iter();
        let all = all.filter_map(|(name, board)| match board {
            Ok(board) => {
                let layouts = board.layouts.iter();
                let layouts = layouts.filter(|layout| layout.keys.len() >= LEAST_KEYS);
                let layouts = layouts.map(|layout| candidate(archive, &board, layout, profile));
                let keyboard = Keyboard {
                    name: name.to_owned(),
                    is_split: is_split(&board),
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

/// The keyboard that a folder is a revision of: `maker/board` for `maker/board/rev1`.
fn design(name: &str) -> &str {
    let end = name.match_indices('/').nth(1);
    end.map_or(name, |(end, _)| &name[..end])
}

fn candidate(
    archive: &Archive,
    board: &Board,
    layout: &BoardLayout,
    profile: ProfileId,
) -> Candidate {
    match import::layout(archive, board, layout, 0.0) {
        Ok(import) => Candidate {
            layout: Layout::new(&import.layout, &layout.name, profile),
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

/// Whether a board is in two halves. Many say so. Others only have a layout with the name of one of
/// QMK's standard layouts for halves, and those themselves say nothing either.
fn is_split(board: &Board) -> bool {
    let is_of_halves = |layout: &BoardLayout| {
        let name = loosened(&layout.name);
        let columns = name.strip_prefix("split_");
        columns.is_some_and(|name| name.starts_with(|c: char| c.is_ascii_digit()))
            || name.starts_with("ergodox")
    };
    board.split || board.layouts.iter().any(is_of_halves)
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
