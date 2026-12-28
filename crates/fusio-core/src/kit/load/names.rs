//! The names that parts of a project refer to each other by, and the nearest one to a typo.

use crate::{Diagnostic, JsonPath, ValidationError};

/// What a part of a file names, in its order.
#[derive(Debug)]
pub struct Names<T> {
    /// The code of a name that is not there.
    code: &'static str,
    /// What one of them is, for people.
    kind: &'static str,
    /// An entry with a problem of its own has no value.
    entries: Vec<(String, Option<T>)>,
    /// Whether there may be others: the file did not tell them all.
    open: bool,
}

impl<T> Names<T> {
    pub fn new(code: &'static str, kind: &'static str, open: bool) -> Self {
        Self {
            code,
            kind,
            entries: Vec::new(),
            open,
        }
    }

    /// Add an entry, `None` for one whose own problem has been reported.
    pub fn add(&mut self, name: impl Into<String>, value: Option<T>) {
        self.entries.push((name.into(), value));
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|(known, _)| known == name)
    }

    pub fn get(&self, name: &str) -> Option<&T> {
        self.entries
            .iter()
            .find(|(known, _)| known == name)?
            .1
            .as_ref()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> + Clone {
        self.entries.iter().map(|(known, _)| known.as_str())
    }

    /// The entries that have a value.
    pub fn into_values(self) -> impl Iterator<Item = T> {
        self.entries.into_iter().filter_map(|(_, value)| value)
    }

    /// What a place in a file names. A name that is not there is a problem of that place, unless it
    /// may only be missing because of one that has been reported.
    pub fn find(
        &self,
        name: &str,
        file: &str,
        path: impl Into<String>,
        problems: &mut ValidationError,
    ) -> Option<&T> {
        let entry = self.entries.iter().find(|(known, _)| known == name);
        if entry.is_none() && !self.open {
            let known = self.entries.iter().map(|(known, _)| known.as_str());
            let message = unknown(self.kind, name, known);
            problems.push(Diagnostic::new(file, path, self.code, message));
        }
        entry?.1.as_ref()
    }
}

/// The message about a name that is not there: with the one it may be a typo of, or all of them.
pub fn unknown<'a>(kind: &str, name: &str, known: impl Iterator<Item = &'a str> + Clone) -> String {
    let hint = did_you_mean(name, known.clone()).unwrap_or_else(|| {
        let known: Vec<_> = known.collect();
        if known.is_empty() {
            " (there are none)".to_owned()
        } else {
            format!(" (one of: {})", known.join(", "))
        }
    });
    format!("unknown {kind} '{name}'{hint}")
}

/// `: did you mean 'alpha'?`, if one of the names is near.
pub fn did_you_mean<'a>(name: &str, known: impl IntoIterator<Item = &'a str>) -> Option<String> {
    nearest(name, known).map(|near| format!(": did you mean '{near}'?"))
}

/// The most edits a typo has.
const MOST_EDITS: usize = 2;
/// Longer names are not compared: the work grows with the square of the length.
const LONGEST: usize = 64;

/// The name that this one may be a typo of. Case counts for nothing, and about one in three
/// characters can be wrong.
fn nearest<'a>(name: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let letters = |text: &str| text.to_lowercase().chars().collect::<Vec<_>>();
    let name = letters(name);
    if name.len() > LONGEST {
        return None;
    }
    let most = ((name.len() + 1) / 3).min(MOST_EDITS);
    known
        .into_iter()
        .filter_map(|known| {
            let letters = letters(known);
            let near = letters.len().abs_diff(name.len()) <= most;
            let edits = near.then(|| edits(&name, &letters))?;
            (edits <= most).then_some((edits, known))
        })
        .min_by_key(|(edits, _)| *edits)
        .map(|(_, known)| known)
}

/// How many letters to change, add, leave out or swap with the next to turn one word into another.
pub fn edits(from: &[char], to: &[char]) -> usize {
    let mut before = Vec::new();
    let mut above: Vec<usize> = (0..=to.len()).collect();
    for (i, a) in from.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, b) in to.iter().enumerate() {
            let change = above[j] + usize::from(a != b);
            let mut least = change.min(above[j + 1] + 1).min(row[j] + 1);
            if i > 0 && j > 0 && *a == to[j - 1] && from[i - 1] == *b {
                let swap: &Vec<usize> = &before;
                least = least.min(swap[j - 1] + 1);
            }
            row.push(least);
        }
        before = std::mem::replace(&mut above, row);
    }
    above[to.len()]
}

/// A path is within another if it leads to the same place or further into it.
pub fn is_within(path: &str, place: &JsonPath) -> bool {
    path.strip_prefix(&place.to_string())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typo_finds_the_nearest_name() {
        let known = ["alpha", "mod", "accent", "Page Up", "Shift", "Q", "W"];
        for (typo, meant) in [
            ("alpa", Some("alpha")),
            ("gold", None),
            ("ALPHA", Some("alpha")),
            ("mods", Some("mod")),
            ("Shfit", Some("Shift")),
            ("page up", Some("Page Up")),
            ("q", Some("Q")),
            ("E", None),
            ("novelty", None),
            ("", None),
        ] {
            assert_eq!(nearest(typo, known), meant, "{typo}");
        }
    }
}
