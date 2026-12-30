//! The keyboards in QMK's repository and their layouts: from a name to a list of keys with places
//! and sizes.
//!
//! A keyboard is a folder under `keyboards/`, such as `maker/board/rev1`. What it is stands in the
//! `info.json` and `keyboard.json` of every folder on the way there, and the deeper one wins. Most
//! folders on the way are the maker or a board with several revisions, and no keyboard themselves.
//! The standard layouts under `layouts/default/` have one layout each.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

use rayon::prelude::*;

use self::data::Data;
use super::archive::Archive;
use crate::kit::load::names::edits;
use crate::{Diagnostic, FusioError};

mod data;

const KEYBOARDS: &str = "keyboards";
const STANDARD: &str = "layouts/default";
/// The files of a folder that say something about its keyboards, the one that wins last.
const FILES: [&str; 2] = ["info.json", "keyboard.json"];

const UNKNOWN: &str = "unknown-board";
const UNREADABLE: &str = "unreadable-board";

/// The most names that a message has when it says which there are, and which may be meant.
const MOST_LISTED: usize = 20;
const MOST_CLOSE: usize = 5;
/// The most typing mistakes that a name may have.
const MOST_EDITS: usize = 3;
/// Longer names are not compared with others. QMK's longest has 49 characters.
const LONGEST: usize = 64;

/// A key of a layout, in units, as QMK has it but with an ISO Enter made the L that it is.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardKey {
    /// The left edge of its box before it is turned.
    pub x: f64,
    /// The top edge of its box before it is turned.
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// How far it is turned about its pivot (`rx`, `ry`), in degrees clockwise from above.
    pub r: f64,
    /// The pivot. It is the key's middle if QMK does not say, and 0 for a key that is not turned.
    pub rx: f64,
    pub ry: f64,
    /// Whether it is an ISO Enter. Its box is then that of the whole L, 1.5 x 2.
    pub iso_enter: bool,
    /// What QMK writes on it, on one line: a legend, or often only the name of a switch.
    pub label: Option<String>,
    /// Its row and column in the circuit.
    pub matrix: Option<[u32; 2]>,
}

impl BoardKey {
    /// Whether two keys are the same caps at the same place.
    fn is_like(&self, other: &Self) -> bool {
        let form = |key: &Self| {
            let numbers = [key.x, key.y, key.w, key.h, key.r, key.rx, key.ry];
            (numbers, key.iso_enter)
        };
        form(self) == form(other)
    }
}

/// One of the layouts that a keyboard can have.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardLayout {
    /// Its full name, `LAYOUT_60_ansi`.
    pub name: String,
    /// Its further names, sorted.
    pub aliases: Vec<String>,
    /// Its keys in QMK's order, which is also that of its keymaps.
    pub keys: Vec<BoardKey>,
}

/// A keyboard, or one of QMK's standard layouts.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    /// Its path under `keyboards/`, or the name of a standard layout: `standard` says which.
    pub name: String,
    pub standard: bool,
    /// Whether QMK says that it is in two halves.
    pub split: bool,
    /// Its layouts by name, at least one.
    pub layouts: Vec<BoardLayout>,
}

impl Board {
    /// The layout of this name, or the only one.
    ///
    /// A name can be an alias, can be without `LAYOUT_`, and its case does not matter. One that is
    /// exactly right goes before one that is not, and a layout's own name before an alias.
    ///
    /// The codes of its problems are `several-layouts` and `unknown-board-layout`.
    pub fn layout(&self, name: Option<&str>) -> Result<&BoardLayout, FusioError> {
        let problem = |code, message: String| {
            let layouts: Vec<_> = self.layouts.iter().map(BoardLayout::described).collect();
            let message = format!("{message}: {}", layouts.join(", "));
            FusioError::from(Diagnostic::new("", "", code, message))
        };
        let Some(asked) = name else {
            return match self.layouts.as_slice() {
                [only] => Ok(only),
                _ => Err(problem(
                    "several-layouts",
                    format!("'{}' has several layouts, choose one", self.name),
                )),
            };
        };
        self.layout_called(asked).ok_or_else(|| {
            problem(
                "unknown-board-layout",
                format!("'{}' has no layout '{}'", self.name, shown(asked)),
            )
        })
    }

    /// The layout of this name by the rules of [`layout`](Self::layout), `None` if there is none.
    pub(super) fn layout_called(&self, asked: &str) -> Option<&BoardLayout> {
        let loose = loosened(asked);
        let find = |is_it: &dyn Fn(&str) -> bool| {
            let own = self.layouts.iter().find(|layout| is_it(&layout.name));
            own.or_else(|| {
                let mut layouts = self.layouts.iter();
                layouts.find(|layout| layout.aliases.iter().any(|alias| is_it(alias)))
            })
        };
        find(&|name| name == asked).or_else(|| find(&|name| loosened(name) == loose))
    }

    /// Whether one of its layouts is that of a keyboard in two halves. Many boards say so. Others
    /// only have a layout with the name of one of QMK's standard layouts for halves, and those
    /// themselves say nothing either.
    #[must_use]
    pub fn is_split(&self, layout: &BoardLayout) -> bool {
        let name = loosened(&layout.name);
        let columns = name.strip_prefix("split_");
        let has_columns = columns.is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
        self.split || has_columns || name.starts_with("ergodox")
    }

    /// Whether its layouts are those of another one, with the same names. What the circuit and the
    /// labels are does not matter.
    fn has_layouts_of(&self, other: &Self) -> bool {
        let same = |(a, b): (&BoardLayout, &BoardLayout)| {
            let mut keys = a.keys.iter().zip(&b.keys);
            a.name == b.name && a.keys.len() == b.keys.len() && keys.all(|(a, b)| a.is_like(b))
        };
        self.split == other.split
            && self.layouts.len() == other.layouts.len()
            && self.layouts.iter().zip(&other.layouts).all(same)
    }
}

impl BoardLayout {
    /// The standard layout with this name, such as `60_ansi`.
    pub(super) fn of_standard(archive: &Archive, name: &str) -> Option<Self> {
        let path = format!("{STANDARD}/{name}/{}", FILES[0]);
        let data = data::read(archive.file(&path)?, &path).ok()?;
        let mut layouts = data.layouts.into_iter();
        let (full_name, keys) = layouts.find(|(full_name, _)| loosened(&full_name.0) == name)?;
        Some(Self {
            name: full_name.0,
            aliases: Vec::new(),
            keys: keys.layout,
        })
    }

    /// Which key of another layout each of its keys is, by their places and sizes. `None` if one is
    /// not there. The gaps between the parts of a keyboard can differ a little.
    pub(super) fn keys_in(&self, other: &Self) -> Option<Vec<usize>> {
        /// Two keys cannot both be nearer to a place than this, in units.
        const NEAR: f64 = 0.5;
        let corner = |keys: &[BoardKey]| {
            let least =
                |at: fn(&BoardKey) -> f64| keys.iter().map(at).fold(f64::INFINITY, f64::min);
            [least(|key| key.x), least(|key| key.y)]
        };
        let [own, others] = [corner(&self.keys), corner(&other.keys)];
        let is_at = |key: &BoardKey, there: &BoardKey| {
            let size = |key: &BoardKey| ([key.w, key.h], key.iso_enter);
            let x = (key.x - own[0]) - (there.x - others[0]);
            let y = (key.y - own[1]) - (there.y - others[1]);
            size(key) == size(there) && x.abs() < NEAR && y.abs() < NEAR
        };
        let index = |key| other.keys.iter().position(|there| is_at(key, there));
        self.keys.iter().map(index).collect()
    }

    /// `LAYOUT_60_ansi (61 keys)`, for a message.
    fn described(&self) -> String {
        let keys = self.keys.len();
        let plural = if keys == 1 { "" } else { "s" };
        let mut also = String::new();
        if !self.aliases.is_empty() {
            also = format!(", also {}", self.aliases.join(" and "));
        }
        format!("{} ({keys} key{plural}{also})", self.name)
    }
}

/// The keyboards and standard layouts of an archive.
#[derive(Debug)]
pub struct Boards<'a> {
    archive: &'a Archive,
    /// The names of the keyboards.
    keyboards: BTreeSet<&'a str>,
    /// The folders above them: makers, and boards with several revisions.
    above: BTreeSet<&'a str>,
    /// The names of the standard layouts that no keyboard has.
    standard: BTreeSet<&'a str>,
    /// What is in their files by their paths, once somebody has asked for it: many keyboards share
    /// the file of a folder above them.
    files: HashMap<&'a str, OnceLock<Result<Data, Diagnostic>>>,
}

impl<'a> Boards<'a> {
    /// Find the names. The files are read when they are needed.
    #[must_use]
    pub fn new(archive: &'a Archive) -> Self {
        let (mut folders, mut above) = (BTreeMap::new(), BTreeSet::new());
        let (mut standard, mut files) = (BTreeSet::new(), HashMap::new());
        for path in archive.paths().filter(|path| is_plain(path)) {
            let Some((folder, file)) = path.rsplit_once('/') else {
                continue;
            };
            if !FILES.contains(&file) {
                continue;
            }
            if let Some(name) = within(folder, KEYBOARDS) {
                *folders.entry(name).or_insert(false) |= file == FILES[1];
                above.extend(folders_above(name));
            } else if let Some(name) = within(folder, STANDARD).filter(|name| !name.contains('/')) {
                standard.insert(name);
            } else {
                continue;
            }
            files.insert(path, OnceLock::new());
        }
        // QMK builds a keyboard for each `keyboard.json`. An `info.json` is for those below it.
        let keyboards = folders.into_iter();
        let keyboards = keyboards.filter(|(name, is_built)| *is_built || !above.contains(name));
        let keyboards: BTreeSet<_> = keyboards.map(|(name, _)| name).collect();
        above.retain(|name| !keyboards.contains(name));
        standard.retain(|name| !keyboards.contains(name) && !above.contains(name));
        Self {
            archive,
            keyboards,
            above,
            standard,
            files,
        }
    }

    /// The names of all keyboards, then those of the standard layouts, both sorted. A standard
    /// layout is not there if a keyboard has its name.
    pub fn names(&self) -> impl Iterator<Item = &'a str> {
        self.keyboards.iter().chain(&self.standard).copied()
    }

    /// The keyboard of this name, or else the standard layout.
    ///
    /// A revision can be left out if all have the same layouts: it is then the first of them that
    /// can be read, and the board's name says which.
    ///
    /// The code of a wrong name is `unknown-board`. A keyboard whose files are broken is an
    /// [`External`](FusioError::External) `unreadable-board`: that is not the fault of who asks.
    pub fn find(&self, name: &str) -> Result<Board, FusioError> {
        if self.keyboards.contains(name) || self.standard.contains(name) {
            return self.read(name).map_err(FusioError::External);
        }
        if self.above.contains(name) {
            return self.revision(name);
        }
        let near = self.close_names(name);
        let hint = match near.as_slice() {
            [] => String::new(),
            [one] => format!(": did you mean '{one}'?"),
            [first @ .., last] => format!(": did you mean '{}' or '{last}'?", first.join("', '")),
        };
        let message = format!("QMK has no board '{}'{hint}", shown(name));
        Err(Diagnostic::new("", "", UNKNOWN, message).into())
    }

    /// Every keyboard and standard layout with its name, in the order of [`names`](Self::names), or
    /// why it cannot be read.
    #[must_use]
    pub fn all(&self) -> Vec<(&'a str, Result<Board, FusioError>)> {
        let names: Vec<_> = self.names().collect();
        let read = |name| (name, self.read(name).map_err(FusioError::External));
        names.into_par_iter().map(read).collect()
    }

    /// Read a keyboard or a standard layout that is there.
    fn read(&self, name: &str) -> Result<Board, Diagnostic> {
        let standard = !self.keyboards.contains(name);
        let root = if standard { STANDARD } else { KEYBOARDS };
        let mut split = false;
        let (mut layouts, mut aliases) = (BTreeMap::new(), BTreeMap::new());
        let folders = folders_above(name).chain([name]);
        let paths = folders.flat_map(|folder| FILES.map(|file| format!("{root}/{folder}/{file}")));
        for data in paths.filter_map(|path| self.data(&path)) {
            let data = data.as_ref().map_err(Diagnostic::clone)?;
            split = data.split.enabled.unwrap_or(split);
            for (name, keys) in &data.layouts {
                if !keys.layout.is_empty() {
                    layouts.insert(&name.0, &keys.layout);
                }
            }
            for (alias, of) in &data.layout_aliases {
                aliases.insert(&alias.0, &of.0);
            }
        }
        if layouts.is_empty() {
            let message = format!("QMK's files about '{name}' have no layout");
            return Err(Diagnostic::new("", "", UNREADABLE, message));
        }
        let aliases_of = |name: &String| {
            let aliases = aliases
                .iter()
                .filter(|(alias, of)| **of == name && !layouts.contains_key(*alias));
            aliases.map(|(alias, _)| (*alias).clone()).collect()
        };
        let layouts = layouts.iter().map(|(name, keys)| BoardLayout {
            name: (*name).clone(),
            aliases: aliases_of(name),
            keys: (*keys).clone(),
        });
        Ok(Board {
            name: name.to_owned(),
            standard,
            split,
            layouts: layouts.collect(),
        })
    }

    /// What is in a file, `None` if there is none.
    fn data(&self, path: &str) -> Option<&Result<Data, Diagnostic>> {
        let (path, data) = self.files.get_key_value(path)?;
        let text = self.archive.file(path)?;
        Some(data.get_or_init(|| data::read(text, path)))
    }

    /// The keyboard for a folder that is none itself, but has some in it.
    fn revision(&self, folder: &str) -> Result<Board, FusioError> {
        let start = format!("{folder}/");
        let inside = self.keyboards.range(start.as_str()..);
        let inside: Vec<&str> = inside
            .take_while(|name| name.starts_with(&start))
            .copied()
            .collect();
        let mut read = inside.iter().map(|name| self.read(name));
        let Some(Ok(first)) = read.find(Result::is_ok) else {
            // None of them can be read, so what is wrong with the first is as good as any.
            return self.read(inside[0]).map_err(FusioError::External);
        };
        if read.flatten().all(|other| other.has_layouts_of(&first)) {
            return Ok(first);
        }
        let listed = inside[..inside.len().min(MOST_LISTED)].join(", ");
        let more = match inside.len().saturating_sub(MOST_LISTED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        let message = format!(
            "'{folder}' is several boards with different layouts, choose one: {listed}{more}"
        );
        Err(Diagnostic::new("", "", UNKNOWN, message).into())
    }

    /// The names that this one may be a typo or a part of, the nearest first.
    fn close_names(&self, name: &str) -> Vec<&'a str> {
        let asked = name.trim_matches('/').to_lowercase();
        let asked = asked.replace([' ', '-'], "_");
        let length = asked.chars().count();
        if length > LONGEST {
            return Vec::new();
        }
        let most = (length / 3).min(MOST_EDITS);
        let names = self.names().chain(self.above.iter().copied());
        let mut near: Vec<_> = names
            .filter_map(|name| Some((distance(&asked, name, most)?, name.len(), name)))
            .collect();
        near.sort_unstable();
        let nearest = near.first().map_or(0, |(distance, ..)| *distance);
        let near = near.iter().map(|(distance, _, name)| (*distance, *name));
        let near = near.take_while(|(distance, _)| *distance <= nearest + 1);
        near.map(|(_, name)| name).take(MOST_CLOSE).collect()
    }
}

/// How many typing mistakes are between what somebody has asked for and a name, `None` for more
/// than `most`. Not everybody knows a board's maker, so it can be missing, and so can the version. If
/// the maker is a wrong one, or if they have typed only a part of the board's own name, that counts
/// as `most`.
fn distance(asked: &str, name: &str, most: usize) -> Option<usize> {
    let ends = |text: &str| -> Vec<Vec<char>> {
        let starts = text.match_indices('/').map(|(at, _)| at + 1);
        let starts = [0].into_iter().chain(starts);
        starts
            .map(|start| text[start..].chars().collect())
            .collect()
    };
    let (asked, name) = (ends(asked), ends(name));
    let whole = &asked[0];
    let own = &name[name.len().saturating_sub(asked.len())];
    let is_part = !whole.is_empty() && own.windows(whole.len()).any(|part| part == whole);
    let mut least = is_part.then_some(most);
    for (index, asked) in asked.iter().enumerate() {
        let wrong_maker = if index > 0 { most } else { 0 };
        for name in &name {
            let is_version = is_version_of(name, asked);
            if is_version || asked.len().abs_diff(name.len()) <= most {
                let mistakes = if is_version { 0 } else { edits(asked, name) } + wrong_maker;
                least = Some(least.map_or(mistakes, |least| least.min(mistakes)));
            }
        }
    }
    least.filter(|least| *least <= most)
}

/// Whether a name is another one with a version behind it, such as `board_v2` and `boardrev1` for
/// `board`. Who asks for a board often does not know that it has several.
fn is_version_of(name: &[char], board: &[char]) -> bool {
    let Some(rest) = name.strip_prefix(board).filter(|_| !board.is_empty()) else {
        return false;
    };
    let rest: String = rest.iter().collect();
    let rest = rest.trim_start_matches('_');
    let mut words = ["rev", "r", "v"].into_iter();
    let number = words.find_map(|word| rest.strip_prefix(word));
    number.is_some_and(|number| {
        number.starts_with(|c: char| c.is_ascii_digit()) && !number.contains('/')
    })
}

/// The name of a folder under `root`, `None` if it is not in there.
fn within<'a>(folder: &'a str, root: &str) -> Option<&'a str> {
    folder.strip_prefix(root)?.strip_prefix('/')
}

/// The folders on the way to one: `maker` and `maker/board` for `maker/board/rev1`.
fn folders_above(name: &str) -> impl Iterator<Item = &str> {
    name.match_indices('/').map(|(end, _)| &name[..end])
}

/// Whether a name of the archive can be printed as it is, and typed.
fn is_plain(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_graphic())
}

/// What somebody has typed, fit to be printed again.
fn shown(name: &str) -> String {
    name.replace(char::is_control, "\u{fffd}")
}

/// A layout's name as people write it: without `LAYOUT_`, in lower case.
pub(super) fn loosened(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    name.strip_prefix("layout_")
        .map(str::to_owned)
        .unwrap_or(name)
}
