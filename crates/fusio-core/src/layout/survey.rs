//! Which of many keyboards a keyset's kits cover, which ones they just miss, and which caps would
//! win the most.
//!
//! [`Survey::new`] takes keyboards from anywhere, each with all layouts that it can have. All kits
//! of the keyset are looked at, in its order, by the same rules as for a single layout
//! ([`place`](super::place)): a keyboard is covered if every seat of one of its layouts has a cap.
//!
//! - `check`: the rules, on many layouts at once.
//! - `family`: what kind of keyboard a layout is.
//! - `advice`: the caps that would win the most.

mod advice;
mod check;
mod family;

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

pub use self::family::Family;

use self::advice::KeyboardId;
use self::check::{Fit, PatternId, Patterns};
use super::model::Layout;
use crate::ValidationError;
use crate::kit::keyset::Keyset;
use crate::kit::kit::usual_shape;
use crate::profile::spec::CapSpec;

/// The most caps that a keyboard lacks which the kits just miss.
const JUST_MISSED: usize = 3;

/// A keyboard to look at.
#[derive(Debug, Clone)]
pub struct Keyboard {
    pub name: String,
    /// Whether it is in two halves: that cannot be seen by its layouts.
    pub is_split: bool,
    /// All that it can have. Kits that cover one of them cover the keyboard.
    pub layouts: Vec<Candidate>,
}

/// One of a keyboard's layouts.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// Its seats, or why there is no checking it.
    pub layout: Result<Layout, ValidationError>,
    /// Whether some of its legends are only a guess, by where the keys are.
    pub is_guessed: bool,
}

/// What a keyset's kits cover: a report for programs as JSON, and for people as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Survey {
    pub totals: Totals,
    /// The keyboards by their kind, without kinds that there are none of.
    pub families: Vec<FamilyShare>,
    /// The standard layouts, which count for nothing else here.
    pub standard: Vec<KeyboardReport>,
    /// What keyboards lack that lack one to three caps, the most frequent first.
    pub near_misses: Vec<NearMiss>,
    /// The caps to add, each step to those of the steps before.
    pub advice: Vec<Step>,
    /// Every keyboard that could be checked.
    pub keyboards: Vec<KeyboardReport>,
    /// Those of which no layout could be checked.
    pub unchecked: Vec<Unchecked>,
}

/// How many keyboards there are of each sort.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Totals {
    /// Those that could be checked.
    pub keyboards: usize,
    pub covered: usize,
    /// How many of the covered ones take a cap that is sculpted for another row.
    pub wrong_row: usize,
    /// Those that are covered but for keys whose legend nobody knows, such as a knob.
    pub unknown_only: usize,
    /// How many have legends that are a guess by where the keys are.
    pub guessed: usize,
    /// Those of which no layout could be checked. The others do not count them.
    pub unchecked: usize,
}

/// How many keyboards of a kind are covered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FamilyShare {
    pub family: Family,
    pub keyboards: usize,
    pub covered: usize,
    pub wrong_row: usize,
}

/// How the kits fit a keyboard, by that of its layouts that they fit best.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyboardReport {
    pub name: String,
    pub family: Family,
    /// The name of that layout.
    pub layout: String,
    pub covered: bool,
    /// How many caps on it are sculpted for another row.
    pub wrong_row: usize,
    /// The caps that it lacks.
    pub lacks: Vec<NeededCap>,
    /// How many more seats have no cap, because nobody knows the legend of their key.
    pub unknown: usize,
    /// Whether some of its legends are a guess by where the keys are.
    pub guessed: bool,
}

/// A cap that no kit has, or not often enough.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct NeededCap {
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
    pub legend: String,
    /// Other legends that would do on this keyboard.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub or: Vec<String>,
    /// How many of it.
    pub count: usize,
}

/// Keyboards that lack the same few caps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NearMiss {
    pub lacks: Vec<NeededCap>,
    pub keyboards: Vec<String>,
}

/// Caps to add to the kits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub add: Vec<NeededCap>,
    /// The keyboards that lack nothing more with them, and did before.
    pub wins: Vec<String>,
    /// How many keyboards are covered then, but for keys whose legend nobody knows.
    pub covered: usize,
}

/// A keyboard of which no layout could be checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unchecked {
    pub name: String,
    /// What is wrong with its first layout.
    pub reason: String,
}

fn as_text<S: serde::Serializer>(cap: &CapSpec, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(cap)
}

/// A keyboard with those of its layouts that can be checked.
struct Known<'a> {
    keyboard: &'a Keyboard,
    layouts: Vec<Checked<'a>>,
}

struct Checked<'a> {
    layout: &'a Layout,
    is_guessed: bool,
    pattern: PatternId,
}

impl Survey {
    /// Look at these keyboards, and apart from them at the standard layouts. The same input always
    /// gives the same report, with the keyboards in the order in which they come.
    #[must_use]
    pub fn new(keyset: &Keyset, keyboards: &[Keyboard], standard: &[Keyboard]) -> Self {
        let mut patterns = Patterns::default();
        let (keyboards, unchecked) = known(keyboards, &mut patterns);
        let (standard, _) = known(standard, &mut patterns);
        let fits = patterns.check(keyset, &[], &patterns.all());
        let needed = Needed::new(keyset, &patterns);
        let report = |known: &Known| report(known, &fits, &needed);

        let standard = standard.iter().map(report).collect();
        let reports: Vec<KeyboardReport> = keyboards.iter().map(report).collect();
        let count = |is: fn(&KeyboardReport) -> bool| reports.iter().filter(|r| is(r)).count();
        let covered = count(|report| report.covered);
        let unknown_only = count(|report| report.lacks.is_empty() && !report.covered);
        let totals = Totals {
            keyboards: reports.len(),
            covered,
            wrong_row: count(|report| report.covered && report.wrong_row > 0),
            unknown_only,
            guessed: count(|report| report.guessed),
            unchecked: unchecked.len(),
        };

        let open = reports.iter().enumerate();
        let open = open.filter(|(_, report)| !report.lacks.is_empty());
        let open = open.map(|(place, _)| {
            let layouts = keyboards[place].layouts.iter();
            let patterns = layouts.map(|layout| layout.pattern);
            (KeyboardId(place), patterns.collect())
        });
        let open: Vec<(KeyboardId, Vec<PatternId>)> = open.collect();
        let missing = fits.iter().map(|fit| fit.missing.clone()).collect();
        let mut covered = covered + unknown_only;
        let steps = advice::steps(keyset, &patterns, &open, missing).into_iter();
        let advice = steps.map(|step| {
            covered += step.wins.len();
            let wins = step
                .wins
                .iter()
                .map(|keyboard| reports[keyboard.0].name.clone());
            Step {
                add: together(
                    step.caps
                        .into_iter()
                        .map(|(cap, legend)| (cap, legend, vec![])),
                ),
                wins: wins.collect(),
                covered,
            }
        });
        Self {
            totals,
            families: families(&reports),
            advice: advice.collect(),
            near_misses: near_misses(&reports),
            standard,
            keyboards: reports,
            unchecked,
        }
    }
}

/// The keyboards with the layouts that can be checked, and those that have none.
fn known<'a>(
    keyboards: &'a [Keyboard],
    patterns: &mut Patterns<'a>,
) -> (Vec<Known<'a>>, Vec<Unchecked>) {
    let (mut known, mut unchecked) = (Vec::new(), Vec::new());
    for keyboard in keyboards {
        let layouts = keyboard.layouts.iter().filter_map(|candidate| {
            let layout = candidate.layout.as_ref().ok()?;
            Some(Checked {
                layout,
                is_guessed: candidate.is_guessed,
                pattern: patterns.add(layout),
            })
        });
        let layouts: Vec<Checked> = layouts.collect();
        if layouts.is_empty() {
            let mut problems = keyboard
                .layouts
                .iter()
                .filter_map(|c| c.layout.as_ref().err());
            let first = problems.next().and_then(|p| p.diagnostics.first());
            unchecked.push(Unchecked {
                name: keyboard.name.clone(),
                reason: first.map_or_else(|| "it has no layout".to_owned(), ToString::to_string),
            });
        } else {
            known.push(Known { keyboard, layouts });
        }
    }
    (known, unchecked)
}

/// The report about a keyboard, with the fits of all patterns. If the kits fit several of its layouts
/// equally well, it is by the first.
fn report(known: &Known, fits: &[Fit], needed: &Needed) -> KeyboardReport {
    let layouts = known.layouts.iter();
    let best = layouts.min_by_key(|layout| {
        let fit = &fits[layout.pattern.0];
        (fit.missing.len(), fit.unknown.len(), fit.wrong_row)
    });
    // `known` has none without a layout.
    let best = best.unwrap_or(&known.layouts[0]);
    // A layout with many options has the most keys, and its shape is that of the whole keyboard.
    let largest = known
        .layouts
        .iter()
        .rev()
        .max_by_key(|l| l.layout.seats.len());
    let largest = largest.map_or(best.layout, |layout| layout.layout);
    let fit = &fits[best.pattern.0];
    KeyboardReport {
        name: known.keyboard.name.clone(),
        family: family::family(largest, known.keyboard.is_split),
        layout: best.layout.name.clone(),
        covered: fit.missing.is_empty() && fit.unknown.is_empty(),
        wrong_row: fit.wrong_row,
        lacks: together(fit.missing.iter().map(|kind| needed.0[kind.0].clone())),
        unknown: fit.unknown.len(),
        guessed: best.is_guessed,
    }
}

/// A cap by what it is, its legend, and others that would do.
type Need = (CapSpec, String, Vec<String>);

/// What a kit would need for each kind of seat, by the number of the kind, as in a
/// [`Coverage`](super::coverage::Coverage).
struct Needed(Vec<Need>);

impl Needed {
    fn new(keyset: &Keyset, patterns: &Patterns) -> Self {
        let options = keyset.kits.first().map(|kit| &kit.options);
        let kinds = patterns.kinds().iter().map(|seat| {
            let cap = options.map_or(seat.cap, |options| seat.cap_from(options));
            let or = seat.legends.iter().skip(1).cloned().collect();
            (cap, seat.legend().to_owned(), or)
        });
        Self(kinds.collect())
    }
}

/// These caps in their order, equal ones together.
fn together(needs: impl Iterator<Item = Need>) -> Vec<NeededCap> {
    let mut counts: BTreeMap<Need, usize> = BTreeMap::new();
    for need in needs {
        *counts.entry(need).or_default() += 1;
    }
    let caps = counts
        .into_iter()
        .map(|((cap, legend, or), count)| NeededCap {
            cap,
            legend,
            or,
            count,
        });
    caps.collect()
}

fn families(reports: &[KeyboardReport]) -> Vec<FamilyShare> {
    let shares = Family::ALL.iter().map(|&family| {
        let of_kind = || reports.iter().filter(|report| report.family == family);
        let covered = || of_kind().filter(|report| report.covered);
        FamilyShare {
            family,
            keyboards: of_kind().count(),
            covered: covered().count(),
            wrong_row: covered().filter(|report| report.wrong_row > 0).count(),
        }
    });
    shares.filter(|share| share.keyboards > 0).collect()
}

/// Keyboards that lack one to three caps, by what they lack. Whether another legend would do as well
/// is left out: the first one always does.
fn near_misses(reports: &[KeyboardReport]) -> Vec<NearMiss> {
    let mut found: BTreeMap<Vec<NeededCap>, Vec<String>> = BTreeMap::new();
    for report in reports {
        let count: usize = report.lacks.iter().map(|cap| cap.count).sum();
        if (1..=JUST_MISSED).contains(&count) {
            let each = report.lacks.iter().flat_map(|cap| {
                let need = (cap.cap, cap.legend.clone(), Vec::new());
                std::iter::repeat_n(need, cap.count)
            });
            found
                .entry(together(each))
                .or_default()
                .push(report.name.clone());
        }
    }
    let misses = found.into_iter();
    let mut misses: Vec<NearMiss> = misses
        .map(|(lacks, keyboards)| NearMiss { lacks, keyboards })
        .collect();
    // Equal ones stay in the order of the map: that of their caps.
    misses.sort_by_key(|miss| std::cmp::Reverse(miss.keyboards.len()));
    misses
}

// ----------------------------------------------------------------------------------- as text

/// How many sets of missing caps the text has.
const MOST_MISSES: usize = 10;
/// How many of the keyboards that could not be checked it has.
const MOST_UNCHECKED: usize = 5;

impl fmt::Display for NeededCap {
    /// As a designer would say it: `2 x 1.5u R4 Alt`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { cap, count, .. } = self;
        write!(f, "{count} x {} {} ", cap.size(), cap.row())?;
        if cap.shape() != usual_shape(&self.legend) {
            write!(f, "{} ", cap.shape())?;
        }
        write!(f, "{}", self.legend)
    }
}

/// Caps side by side.
fn listed(caps: &[NeededCap]) -> String {
    let caps: Vec<String> = caps.iter().map(ToString::to_string).collect();
    caps.join(", ")
}

/// A share as people say it, `37 %`. Only all is 100 %, and only none is 0 %.
fn percent(part: usize, all: usize) -> String {
    let percent = (100 * part + all / 2).checked_div(all).unwrap_or(0);
    match percent {
        0 if part > 0 => "under 1 %".to_owned(),
        100 if part < all => "99 %".to_owned(),
        percent => format!("{percent} %"),
    }
}

impl fmt::Display for Survey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Totals {
            keyboards,
            covered,
            wrong_row,
            unknown_only,
            guessed,
            unchecked,
        } = self.totals;
        let share = percent(covered, keyboards);
        writeln!(
            f,
            "The kits cover {covered} of {keyboards} keyboards ({share})."
        )?;
        if wrong_row > 0 {
            writeln!(
                f,
                "On {wrong_row} of these, some caps are sculpted for another row."
            )?;
        }
        if unknown_only > 0 {
            writeln!(
                f,
                "They cover {unknown_only} more but for keys whose legend nobody knows, such as a knob."
            )?;
        }

        writeln!(f, "\n{:<11}{:>9}{:>9}", "Kind", "Keyboards", "Covered")?;
        for share in &self.families {
            let FamilyShare {
                family,
                keyboards,
                covered,
                ..
            } = share;
            let percent = percent(*covered, *keyboards);
            writeln!(f, "{family:<11}{keyboards:>9}{covered:>9}  {percent:>9}")?;
        }

        let standard = self.standard.iter().filter(|layout| layout.covered);
        let standard: Vec<&str> = standard.map(|layout| layout.name.as_str()).collect();
        let all = self.standard.len();
        match standard.as_slice() {
            [] if all == 0 => {}
            [] => writeln!(f, "\nOf {all} standard layouts the kits cover none.")?,
            names => {
                let (count, names) = (names.len(), names.join(", "));
                writeln!(
                    f,
                    "\nOf {all} standard layouts the kits cover {count}:\n  {names}"
                )?;
            }
        }

        self.write_misses(f)?;
        if !self.advice.is_empty() {
            writeln!(
                f,
                "\nCaps that would win the most, each step added to those before:"
            )?;
        }
        for (number, Step { add, wins, covered }) in (1..).zip(&self.advice) {
            let share = percent(*covered, keyboards);
            let (caps, wins) = (listed(add), wins.len());
            writeln!(
                f,
                "  {number}. {caps}\n     {wins} more, {covered} in all ({share})"
            )?;
        }

        match (self.near_misses.is_empty(), self.advice.is_empty()) {
            (true, true) => {}
            (false, false) => {
                writeln!(f, "Keys whose legend nobody knows are left out of both.")?;
            }
            _ => writeln!(f, "Keys whose legend nobody knows are left out here.")?,
        }

        if guessed > 0 {
            writeln!(
                f,
                "\nKeyboards on which some legends are a guess by where the keys are: {guessed}"
            )?;
        }
        if unchecked > 0 {
            writeln!(
                f,
                "\nKeyboards that could not be checked, and count nowhere: {unchecked}"
            )?;
        }
        for Unchecked { name, reason } in self.unchecked.iter().take(MOST_UNCHECKED) {
            writeln!(f, "  {name}: {reason}")?;
        }
        if let Some(more @ 1..) = unchecked.checked_sub(MOST_UNCHECKED) {
            writeln!(f, "  and {more} more (--json has them all)")?;
        }
        Ok(())
    }
}

impl Survey {
    fn write_misses(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let misses = &self.near_misses;
        let total: usize = misses.iter().map(|miss| miss.keyboards.len()).sum();
        if total == 0 {
            return Ok(());
        }
        writeln!(f, "\nKeyboards that lack one to three caps: {total}")?;
        for NearMiss { lacks, keyboards } in misses.iter().take(MOST_MISSES) {
            writeln!(f, "  {:>4}  {}", keyboards.len(), listed(lacks))?;
        }
        let rest = misses.iter().skip(MOST_MISSES);
        let rest: Vec<usize> = rest.map(|miss| miss.keyboards.len()).collect();
        if !rest.is_empty() {
            let (sets, rest) = (rest.len(), rest.iter().sum::<usize>());
            writeln!(f, "  {rest:>4}  others, by {sets} different sets of caps")?;
        }
        Ok(())
    }
}
