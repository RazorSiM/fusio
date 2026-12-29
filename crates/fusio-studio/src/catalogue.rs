//! QMK's keyboards by their names: what there is, finding one while somebody types, and what its
//! layouts come to.
//!
//! [`Catalogue::new`] reads every keyboard once, which takes a moment. [`Catalogue::search`] is quick
//! enough for every letter that is typed. [`Catalogue::variants`] and [`Catalogue::board`] read one
//! keyboard again.

use std::cmp::Reverse;
use std::sync::Arc;

use fusio_core::kit::import::LayoutImport;
use fusio_core::layout::model::Layout;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::board::{Board, Boards};
use fusio_core::qmk::import;
use fusio_core::{FusioError, ValidationError};

/// Every keyboard and standard layout of QMK.
#[derive(Debug, Clone)]
pub struct Catalogue {
    archive: Arc<Archive>,
    /// The standard layouts first, both by their names.
    boards: Vec<Listed>,
    /// Of so many more, the files are broken.
    unreadable: usize,
}

/// A keyboard by its name, and how many keys its layouts have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    /// Whether it is one of QMK's standard layouts, and no keyboard that somebody has made.
    pub is_standard: bool,
    pub layouts: Vec<ListedLayout>,
    /// Its name in lower case, the parts between the slashes, and the words in these.
    parts: Vec<String>,
    words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedLayout {
    /// `LAYOUT_60_ansi`
    pub name: String,
    pub keys: usize,
}

/// What a search finds: the best of them, and how many there are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found<'a> {
    pub boards: Vec<&'a Listed>,
    pub count: usize,
    /// Whether nothing has these words, and these are only alike.
    pub is_guess: bool,
}

/// One of a keyboard's layouts, as a layout of Fusio's.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    /// `LAYOUT_60_ansi`
    pub name: String,
    pub keys: usize,
    /// The layout, or why there is none that can be used, such as keys on each other.
    pub import: Result<LayoutImport, ValidationError>,
}

impl Listed {
    fn new(name: &str, board: &Board) -> Self {
        let lower = name.to_lowercase();
        let layouts = board.layouts.iter().map(|layout| ListedLayout {
            name: layout.name.clone(),
            keys: layout.keys.len(),
        });
        Self {
            name: name.to_owned(),
            is_standard: board.standard,
            layouts: layouts.collect(),
            parts: lower.split('/').map(joined).collect(),
            words: words(&lower),
        }
    }

    /// The fewest and the most keys that it can have.
    #[must_use]
    pub fn keys(&self) -> [usize; 2] {
        let keys = || self.layouts.iter().map(|layout| layout.keys);
        [
            keys().min().unwrap_or_default(),
            keys().max().unwrap_or_default(),
        ]
    }

    /// How well it fits what somebody looks for, from 0 for exactly that. `None`: not at all.
    fn distance(&self, asked: &[String], whole: &str) -> Option<usize> {
        let all = |fits: fn(&str, &str) -> bool| {
            let has = |asked: &String| self.words.iter().any(|word| fits(word, asked));
            asked.iter().all(has)
        };
        let name = || self.words.concat();
        let ways: [&dyn Fn() -> bool; 5] = [
            &|| name() == whole,
            &|| all(|word, asked| word == asked),
            &|| all(|word, asked| word.starts_with(asked)),
            &|| all(|word, asked| word.contains(asked)),
            &|| name().contains(whole),
        ];
        ways.iter().position(|fits| fits())
    }
}

impl Catalogue {
    #[must_use]
    pub fn new(archive: Arc<Archive>) -> Self {
        let all = Boards::new(&archive).all();
        let count = all.len();
        let boards = all.iter();
        let boards =
            boards.filter_map(|(name, board)| Some(Listed::new(name, board.as_ref().ok()?)));
        let mut boards: Vec<Listed> = boards.collect();
        boards.sort_by_key(|board| !board.is_standard);
        Self {
            unreadable: count - boards.len(),
            archive,
            boards,
        }
    }

    /// All of them, the standard layouts first.
    #[must_use]
    pub fn boards(&self) -> &[Listed] {
        &self.boards
    }

    /// What they are read from.
    #[must_use]
    pub fn archive(&self) -> &Arc<Archive> {
        &self.archive
    }

    /// How many more there are whose files are broken.
    #[must_use]
    pub fn unreadable(&self) -> usize {
        self.unreadable
    }

    /// The day of what QMK had when it was fetched, such as `2026-12-21`.
    #[must_use]
    pub fn date(&self) -> &str {
        self.archive.date()
    }

    /// Those that have all of these words in their names, the best ones first and `most` of them at the
    /// most. If there is none, those whose names are nearly like it. Without words, all fit.
    ///
    /// Case does not matter, nor what is between words: `65 ansi`, `65_ANSI` and `65ansi` are the same.
    #[must_use]
    pub fn search(&self, text: &str, most: usize) -> Found<'_> {
        let asked = words(&text.to_lowercase());
        let whole = asked.concat();
        let found = self.boards.iter();
        let found = found.filter_map(|board| Some((board.distance(&asked, &whole)?, board)));
        let mut found: Vec<_> = found.collect();
        let is_guess = found.is_empty();
        if is_guess {
            found = self.alike(&whole);
        }
        if !asked.is_empty() {
            found.sort_by_key(|(distance, board)| {
                // Not everybody knows a board's maker, or that it has revisions.
                let is_part = board.parts.contains(&whole);
                // A short name has less in it that nobody has asked for.
                let length = board.name.len();
                (*distance, Reverse((board.is_standard, is_part)), length)
            });
        }
        let count = found.len();
        let boards = found.into_iter().take(most).map(|(_, board)| board);
        Found {
            boards: boards.collect(),
            count,
            is_guess: is_guess && count > 0,
        }
    }

    /// Those that this may be a typing mistake for.
    fn alike(&self, whole: &str) -> Vec<(usize, &Listed)> {
        let asked: Vec<char> = whole.chars().collect();
        // One in four letters may be wrong. In what is longer than any name, nothing is looked for.
        let most = asked.len().div_ceil(4).min(3);
        if !(3..=40).contains(&asked.len()) {
            return Vec::new();
        }
        let found = self.boards.iter().filter_map(|board| {
            let name = board.words.concat();
            let names = board.parts.iter().map(String::as_str).chain([&*name]);
            let near = names.map(|name| mistakes(&asked, name, most)).min()?;
            (near <= most).then_some((near, board))
        });
        found.collect()
    }

    /// One of them, with where its keys are.
    pub fn board(&self, name: &str) -> Result<Board, FusioError> {
        Boards::new(&self.archive).find(name)
    }

    /// All layouts that a board can have, for a keyboard that leans by this angle and for caps with
    /// these rows.
    pub fn variants(
        &self,
        board: &str,
        typing_angle_deg: f64,
        rows: Rows,
    ) -> Result<Vec<Variant>, FusioError> {
        let board = self.board(board)?;
        let variants = board.layouts.iter().map(|layout| {
            let import = import::layout(&self.archive, &board, layout, typing_angle_deg);
            // What Fusio cannot use is no use to anybody here.
            let import = import.and_then(|import| {
                Layout::new(&import.layout, "", rows)?;
                Ok(import)
            });
            Variant {
                name: layout.name.clone(),
                keys: layout.keys.len(),
                import,
            }
        });
        Ok(variants.collect())
    }
}

/// The variant to begin with: the first one that can be used. Those with all options at once have more
/// keys than anybody's keyboard.
#[must_use]
pub fn first_choice(variants: &[Variant]) -> Option<&Variant> {
    let usable = || variants.iter().filter(|variant| variant.import.is_ok());
    let is_all = |variant: &&Variant| variant.name.to_lowercase().ends_with("_all");
    usable()
        .find(|variant| !is_all(variant))
        .or(usable().next())
}

/// The words of a name in lower case: what is between slashes, underscores and the like.
pub(crate) fn words(name: &str) -> Vec<String> {
    let words = name.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn joined(name: &str) -> String {
    words(name).concat()
}

/// How many letters of a name are wrong, missing or too many. More than `most` are not counted.
fn mistakes(asked: &[char], name: &str, most: usize) -> usize {
    let name: Vec<char> = name.chars().collect();
    if name.len().abs_diff(asked.len()) > most {
        return most + 1;
    }
    let mut before: Vec<usize> = (0..=name.len()).collect();
    for (row, letter) in asked.iter().enumerate() {
        let mut now = vec![row + 1];
        for (column, other) in name.iter().enumerate() {
            let changed = before[column] + usize::from(letter != other);
            now.push(changed.min(before[column + 1] + 1).min(now[column] + 1));
        }
        before = now;
    }
    before.last().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_are_counted() {
        let of = |asked: &str, name| mistakes(&asked.chars().collect::<Vec<_>>(), name, 3);
        assert_eq!(of("harbour", "harbour"), 0);
        assert_eq!(of("harbor", "harbour"), 1);
        assert_eq!(of("hrabour", "harbour"), 2);
        assert_eq!(of("ha", "harbour"), 4);
        assert_eq!(of("", ""), 0);
    }

    #[test]
    fn words_are_what_people_type() {
        assert_eq!(words("65_ansi blocker/v2"), ["65", "ansi", "blocker", "v2"]);
        assert_eq!(words(" -- "), Vec::<String>::new());
    }
}
