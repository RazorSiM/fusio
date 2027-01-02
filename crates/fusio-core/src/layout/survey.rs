//! Which of many keyboards a keyset's kits fit, which ones they just miss, and which caps would win the
//! most.
//!
//! [`Survey::new`] takes keyboards from anywhere, each with all layouts that it can have. All kits
//! of the keyset are looked at, in its order, by the same rules as for a single layout
//! ([`place_with_stand_ins`](super::place::place_with_stand_ins)): the kits fit a keyboard if every seat
//! of one of its layouts has a cap in its row. If all of these have the keyboard's own legends, it is
//! as designed.
//!
//! - `check`: the rules, on many layouts at once.
//! - `family`: what kind of keyboard a layout is.
//! - `advice`: the caps that would win the most.

mod advice;
mod check;
mod family;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Serialize;

pub use self::family::Family;

use self::advice::{KeyboardId, MOST_CAPS, Wishes};
use self::check::{Fit, KindId, PatternId, Patterns};
use super::ExampleBoard;
use super::coverage::OtherCap;
use super::model::Layout;
use super::place::Offer;
use crate::ValidationError;
use crate::kit::iso::ResolvedLocale;
use crate::kit::keyset::Keyset;
use crate::kit::kit::usual_shape;
use crate::profile::spec::CapSpec;
use crate::registry::registry;

/// The most caps that a keyboard lacks which the kits just miss.
const JUST_MISSED: usize = 3;
/// The most caps that a survey names in place of stand-ins.
const MOST_OWN: usize = 12;

/// A keyboard to look at.
#[derive(Debug, Clone)]
pub struct Keyboard {
    pub name: String,
    /// Whether it is in two halves: that cannot be seen by its layouts.
    pub is_split: bool,
    /// Known family for built-in curated boards. When `None`, the family is inferred from geometry.
    pub explicit_family: Option<Family>,
    /// All that it can have. Kits that fit one of them fit the keyboard.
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

/// What a keyset's kits fit: a report for programs as JSON, and for people as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Survey {
    pub totals: Totals,
    /// The keyboards by their kind, without kinds that there are none of.
    pub families: Vec<FamilyShare>,
    /// The standard layouts, which count for nothing else here.
    pub standard: Vec<KeyboardReport>,
    /// What keyboards lack that lack one to three caps, the most frequent first.
    pub near_misses: Vec<NearMiss>,
    /// The caps to add for more keyboards to fit, each step to those of the steps before.
    pub advice: Vec<Step>,
    /// The caps with keyboards' own legends that others stand in for, on the keyboards that the kits fit.
    /// Up to twelve, those for the most keyboards first.
    pub own_legends: Vec<OwnLegend>,
    /// Every keyboard that could be checked.
    pub keyboards: Vec<KeyboardReport>,
    /// Those of which no layout could be checked.
    pub unchecked: Vec<Unchecked>,
}

registry! {
    /// How a keyboard fares: as the worst of its keys.
    pub enum BoardStatus ("keyboard status") {
        /// Every key has the cap that it was designed with.
        AsDesigned = "as-designed",
        /// Every key has a cap that fits, some of them with another legend.
        CouldFit = "could-fit",
        /// So has every key but those whose legend nobody knows, such as a knob.
        UnknownOnly = "unknown-only",
        /// Every key has a cap, but some of these are sculpted for another row.
        WrongRow = "wrong-row",
        /// Some keys have no cap.
        Missing = "missing",
    }
}

impl BoardStatus {
    /// Whether the kits fit the keyboard.
    #[must_use]
    pub fn fits(self) -> bool {
        matches!(self, Self::AsDesigned | Self::CouldFit)
    }

    fn of(fit: &Fit) -> Self {
        match () {
            () if !fit.missing.is_empty() => Self::Missing,
            () if !fit.wrong_row.is_empty() => Self::WrongRow,
            () if !fit.unknown.is_empty() => Self::UnknownOnly,
            () if !fit.others.is_empty() => Self::CouldFit,
            () => Self::AsDesigned,
        }
    }
}

/// How many keyboards there are of each sort.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Totals {
    /// Those that could be checked.
    pub keyboards: usize,
    /// Those that the kits fit with their own legends.
    pub as_designed: usize,
    /// Those that they fit with other legends on some keys.
    pub could_fit: usize,
    /// Those that only lack caps of the right row, and are none of the above.
    pub wrong_row: usize,
    /// Those that the kits fit but for keys whose legend nobody knows, such as a knob.
    pub unknown_only: usize,
    /// How many have keys whose legend nobody knows, whether these have caps or not. This goes by the
    /// layout that the kits fit best, and so does the next one.
    pub unknown: usize,
    /// How many have legends that are a guess by where the keys are.
    pub guessed: usize,
    /// Those of which no layout could be checked. The others do not count them.
    pub unchecked: usize,
}

impl Totals {
    /// How many keyboards the kits fit.
    #[must_use]
    pub fn fitting(&self) -> usize {
        self.as_designed + self.could_fit
    }
}

/// How many keyboards of a kind the kits fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FamilyShare {
    pub family: Family,
    pub keyboards: usize,
    pub as_designed: usize,
    pub could_fit: usize,
    pub wrong_row: usize,
}

impl FamilyShare {
    /// How many keyboards the kits fit.
    #[must_use]
    pub fn fitting(&self) -> usize {
        self.as_designed + self.could_fit
    }
}

/// How the kits fit a keyboard, by that of its layouts that they fit best.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyboardReport {
    pub name: String,
    pub family: Family,
    /// The name of that layout.
    pub layout: String,
    pub status: BoardStatus,
    /// The caps with another legend than the keyboard has.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub could_fit: Vec<StandIn>,
    /// The caps that are sculpted for another row. The keyboard lacks one of its row for each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wrong_row: Vec<StandIn>,
    /// The caps that it needs and no kit has in their row.
    pub lacks: Vec<NeededCap>,
    /// How many more seats have no cap, because nobody knows the legend of their key.
    pub unknown: usize,
    /// Whether some of its legends are a guess by where the keys are.
    pub guessed: bool,
}

/// A cap in place of the one that a keyboard was designed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StandIn {
    /// The legend that the keyboard has there.
    pub legend: String,
    /// The cap that belongs there.
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
    pub has: OtherCap,
    /// How many of it.
    pub count: usize,
    /// Whether nobody knows the legend of the key, see [`Seat::is_unknown`](super::model::Seat::is_unknown).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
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
    /// How many keyboards the kits fit then, but for keys whose legend nobody knows.
    pub fitting: usize,
}

/// A cap that keyboards were designed with, and that no kit has often enough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnLegend {
    pub legend: String,
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
    /// The keyboards that fit without it. With it, one key more is as designed.
    pub keyboards: Vec<String>,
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
        let offer = Offer::with(keyset, &[]);
        let fits = patterns.check(&offer, &patterns.all());
        let needed = Needed::new(keyset, &patterns);
        let report = |known: &Known| report(known, &fits, &needed, &offer);

        let standard = standard.iter().map(report).collect();
        let reports: Vec<KeyboardReport> = keyboards.iter().map(report).collect();
        let count = |status| reports.iter().filter(|r| r.status == status).count();
        let has_unknown = |known: &&Known| fits[best(known, &fits).pattern.0].has_unknown;
        let totals = Totals {
            keyboards: reports.len(),
            as_designed: count(BoardStatus::AsDesigned),
            could_fit: count(BoardStatus::CouldFit),
            wrong_row: count(BoardStatus::WrongRow),
            unknown_only: count(BoardStatus::UnknownOnly),
            unknown: keyboards.iter().filter(has_unknown).count(),
            guessed: reports.iter().filter(|report| report.guessed).count(),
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
        let lacks = fits.iter().map(Fit::lacks).collect();
        let mut fitting = totals.fitting() + totals.unknown_only;
        let wishes = wishes(&reports);
        let steps = advice::steps(keyset, &patterns, &open, lacks, &wishes).into_iter();
        let advice = steps.map(|step| {
            fitting += step.wins.len();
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
                fitting,
            }
        });
        Self {
            totals,
            families: families(&reports),
            advice: advice.collect(),
            own_legends: own_legends(&reports),
            near_misses: near_misses(&reports),
            standard,
            keyboards: reports,
            unchecked,
        }
    }

    /// Survey all built-in curated keyboards offline.
    ///
    /// When `kit_ids` is `Some(ids)` and non-empty, only those kits of `keyset` are considered.
    /// When `locales` is non-empty, each physical ISO board is localized to each requested locale
    /// (named `"<board> (<locale>)"` when multiple locales are given, or `"<board> (<locale>)"`
    /// consistently so localized results are never confused with US-ISO).
    #[must_use]
    pub fn curated(
        keyset: &Keyset,
        kit_ids: Option<&BTreeSet<String>>,
        locales: &[ResolvedLocale],
    ) -> Self {
        let filtered;
        let active: &Keyset = match kit_ids {
            Some(ids) if !ids.is_empty() => {
                let mut cloned = keyset.clone();
                cloned.kits.retain(|kit| ids.contains(&kit.id));
                filtered = cloned;
                &filtered
            }
            _ => keyset,
        };
        let rows = active.rows();
        let mut keyboards = Vec::with_capacity(ExampleBoard::ALL.len());
        for &board in ExampleBoard::ALL {
            let file = board.layout();
            let base = Layout::new(&file, board.as_str(), rows);
            if board.is_iso() && !locales.is_empty() {
                for locale in locales {
                    let layout = base
                        .as_ref()
                        .map(|layout| layout.clone().with_locale(locale))
                        .map_err(Clone::clone);
                    keyboards.push(Keyboard {
                        name: format!("{} ({})", board.as_str(), locale.name),
                        is_split: board.is_split(),
                        explicit_family: Some(board.family()),
                        layouts: vec![Candidate {
                            layout,
                            is_guessed: false,
                        }],
                    });
                }
            } else {
                keyboards.push(Keyboard {
                    name: board.as_str().to_owned(),
                    is_split: board.is_split(),
                    explicit_family: Some(board.family()),
                    layouts: vec![Candidate {
                        layout: base,
                        is_guessed: false,
                    }],
                });
            }
        }
        Self::new(active, &keyboards, &[])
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

/// The layout of a keyboard that the kits fit best, with the fits of all patterns. Of several that they
/// fit equally well, it is the first.
fn best<'a, 'k>(known: &'k Known<'a>, fits: &[Fit]) -> &'k Checked<'a> {
    let layouts = known.layouts.iter();
    let best = layouts.min_by_key(|layout| {
        let fit = &fits[layout.pattern.0];
        let lacks = fit.missing.len() + fit.wrong_row.len();
        (
            lacks,
            fit.missing.len(),
            fit.unknown.len(),
            fit.others.len(),
        )
    });
    // `known` has none without a layout.
    best.unwrap_or(&known.layouts[0])
}

fn report(known: &Known, fits: &[Fit], needed: &Needed, offer: &Offer) -> KeyboardReport {
    let best = best(known, fits);
    // A layout with many options has the most keys, and its shape is that of the whole keyboard.
    let largest = known
        .layouts
        .iter()
        .rev()
        .max_by_key(|l| l.layout.seats.len());
    let largest = largest.map_or(best.layout, |layout| layout.layout);
    let fit = &fits[best.pattern.0];
    let lacks = fit.lacks().into_iter();
    KeyboardReport {
        name: known.keyboard.name.clone(),
        family: known
            .keyboard
            .explicit_family
            .unwrap_or_else(|| family::family(largest, known.keyboard.is_split)),
        layout: best.layout.name.clone(),
        status: BoardStatus::of(fit),
        could_fit: stand_ins(&fit.others, needed, offer),
        wrong_row: stand_ins(&fit.wrong_row, needed, offer),
        lacks: together(lacks.map(|kind| needed.caps[kind.0].clone())),
        unknown: fit.unknown.len(),
        guessed: best.is_guessed,
    }
}

/// The caps on these kinds of seats, by what the seats need, equal ones together.
fn stand_ins(caps: &[(KindId, usize)], needed: &Needed, offer: &Offer) -> Vec<StandIn> {
    let mut counts: BTreeMap<(CapSpec, &str, bool, CapSpec, &str), usize> = BTreeMap::new();
    for (kind, item) in caps {
        let (cap, legend, _) = &needed.caps[kind.0];
        let unknown = needed.unknown[kind.0];
        let (has, other) = offer.cap(*item);
        *counts
            .entry((*cap, legend, unknown, has, other))
            .or_default() += 1;
    }
    let caps = counts
        .into_iter()
        .map(|((cap, legend, unknown, has, other), count)| StandIn {
            legend: legend.to_owned(),
            cap,
            has: OtherCap {
                legend: other.to_owned(),
                cap: has,
            },
            count,
            unknown,
        });
    caps.collect()
}

/// A cap by what it is, its legend, and others that would do.
type Need = (CapSpec, String, Vec<String>);

/// What a kit would need for each kind of seat, by the number of the kind, as in a
/// [`Coverage`](super::coverage::Coverage).
struct Needed {
    caps: Vec<Need>,
    /// Whether nobody knows the legends of these keys.
    unknown: Vec<bool>,
}

impl Needed {
    fn new(keyset: &Keyset, patterns: &Patterns) -> Self {
        let options = keyset.kits.first().map(|kit| &kit.options);
        let kinds = patterns.kinds().iter().map(|seat| {
            let cap = options.map_or(seat.cap, |options| seat.cap_from(options));
            let or = seat.legends.iter().skip(1).cloned().collect();
            (cap, seat.legend().to_owned(), or)
        });
        Self {
            caps: kinds.collect(),
            unknown: patterns
                .kinds()
                .iter()
                .map(|seat| seat.is_unknown())
                .collect(),
        }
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

/// On how many keyboards each cap would be as designed and is not there. That is about those that fit,
/// or could with one step: what others were designed with says nothing about a kit that is not for them.
fn wishes(reports: &[KeyboardReport]) -> Wishes {
    let mut wishes = Wishes::new();
    let is_in_reach = |report: &&KeyboardReport| {
        let lacks = report.lacks.iter().map(|own| own.count);
        lacks.sum::<usize>() <= MOST_CAPS
    };
    for report in reports.iter().filter(is_in_reach) {
        let lacks = report.lacks.iter();
        let lacks = lacks.map(|own| ((own.cap, &*own.legend), own.count));
        let others = report.could_fit.iter().filter(|own| !own.unknown);
        let others = others.map(|own| ((own.cap, &*own.legend), own.count));
        // Several caps can stand in for the same one.
        let mut counts: BTreeMap<(CapSpec, &str), usize> = BTreeMap::new();
        for (cap, count) in lacks.chain(others) {
            *counts.entry(cap).or_default() += count;
        }
        for ((cap, legend), count) in counts {
            let keyboards = wishes.entry((cap, legend.to_owned())).or_default();
            keyboards.resize(keyboards.len().max(count), 0);
            keyboards[..count].iter_mut().for_each(|own| *own += 1);
        }
    }
    wishes
}

/// The caps that others stand in for on the keyboards that fit, those for the most keyboards first.
fn own_legends(reports: &[KeyboardReport]) -> Vec<OwnLegend> {
    let mut found: BTreeMap<(CapSpec, &str), BTreeSet<&str>> = BTreeMap::new();
    for report in reports.iter().filter(|report| report.status.fits()) {
        for own in report.could_fit.iter().filter(|own| !own.unknown) {
            let keyboards = found.entry((own.cap, &own.legend)).or_default();
            keyboards.insert(&report.name);
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    // Equal ones stay in the order of the map: that of their caps.
    found.sort_by_key(|(_, keyboards)| std::cmp::Reverse(keyboards.len()));
    let found = found.into_iter().take(MOST_OWN);
    let found = found.map(|((cap, legend), keyboards)| OwnLegend {
        legend: legend.to_owned(),
        cap,
        keyboards: keyboards.into_iter().map(str::to_owned).collect(),
    });
    found.collect()
}

fn families(reports: &[KeyboardReport]) -> Vec<FamilyShare> {
    let shares = Family::ALL.iter().map(|&family| {
        let of_kind = || reports.iter().filter(|report| report.family == family);
        let count = |status| of_kind().filter(|report| report.status == status).count();
        FamilyShare {
            family,
            keyboards: of_kind().count(),
            as_designed: count(BoardStatus::AsDesigned),
            could_fit: count(BoardStatus::CouldFit),
            wrong_row: count(BoardStatus::WrongRow),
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
        let words = cap_words(&self.cap, &self.legend);
        write!(f, "{} x {words}", self.count)
    }
}

/// `1.5u R4 Alt`, with the shape if it is not the usual one.
fn cap_words(cap: &CapSpec, legend: &str) -> String {
    let shape = if cap.shape() == usual_shape(legend) {
        String::new()
    } else {
        format!("{} ", cap.shape())
    };
    format!("{} {} {shape}{legend}", cap.size(), cap.row())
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
            guessed,
            unchecked,
            ..
        } = self.totals;
        self.write_totals(f)?;

        writeln!(
            f,
            "\n{:<11}{:>9}{:>17}{:>18}",
            "Kind", "Keyboards", "As designed", "Could fit"
        )?;
        for share in &self.families {
            let FamilyShare {
                family,
                keyboards,
                as_designed,
                could_fit,
                ..
            } = *share;
            let [own, others] = [as_designed, could_fit].map(|part| percent(part, keyboards));
            writeln!(
                f,
                "{family:<11}{keyboards:>9}{as_designed:>7}{own:>10}{could_fit:>8}{others:>10}"
            )?;
        }
        self.write_standard(f)?;

        self.write_misses(f)?;
        if !self.advice.is_empty() {
            writeln!(
                f,
                "\nCaps that would win the most, each step added to those before:"
            )?;
        }
        for (number, Step { add, wins, fitting }) in (1..).zip(&self.advice) {
            let share = percent(*fitting, keyboards);
            let (caps, wins) = (listed(add), wins.len());
            writeln!(
                f,
                "  {number}. {caps}\n     {wins} more, {fitting} in all ({share})"
            )?;
        }

        match (self.near_misses.is_empty(), self.advice.is_empty()) {
            (true, true) => {}
            (false, false) => {
                writeln!(f, "Keys whose legend nobody knows are left out of both.")?;
            }
            _ => writeln!(f, "Keys whose legend nobody knows are left out here.")?,
        }
        let unknown_only = self.totals.unknown_only;
        if unknown_only > 0 && !self.advice.is_empty() {
            writeln!(
                f,
                "The numbers in all have the {unknown_only} that fit but for such keys."
            )?;
        }
        if !self.own_legends.is_empty() {
            writeln!(
                f,
                "\nCaps that others stand in for, and on how many of the keyboards that fit:"
            )?;
        }
        for own in &self.own_legends {
            let caps = cap_words(&own.cap, &own.legend);
            writeln!(f, "  {:>4}  {caps}", own.keyboards.len())?;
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
    /// How many keyboards the kits fit, and how many they nearly do.
    fn write_totals(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let totals = self.totals;
        let Totals {
            keyboards,
            as_designed,
            could_fit,
            wrong_row,
            unknown_only,
            unknown,
            ..
        } = totals;
        let share = |part| percent(part, keyboards);
        let fitting = totals.fitting();
        writeln!(
            f,
            "The kits fit {fitting} of {keyboards} keyboards ({}):",
            share(fitting)
        )?;
        let own = share(as_designed);
        writeln!(f, "  {as_designed:>5}  as designed ({own})")?;
        let others = share(could_fit);
        writeln!(
            f,
            "  {could_fit:>5}  with other legends on some keys ({others})"
        )?;
        if wrong_row > 0 {
            let have = if wrong_row == 1 { "has" } else { "have" };
            writeln!(
                f,
                "They do not fit {wrong_row} more, which only {have} caps of a wrong row on some keys."
            )?;
        }
        if unknown_only > 0 {
            writeln!(
                f,
                "They fit {unknown_only} more but for keys whose legend nobody knows, such as a knob."
            )?;
        }
        if unknown > 0 {
            writeln!(
                f,
                "Keyboards with keys whose legend nobody knows, in the layout that fits best: {unknown}"
            )?;
        }
        Ok(())
    }

    fn write_standard(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let all = self.standard.len();
        if all == 0 {
            return Ok(());
        }
        let layouts = if all == 1 { "layout" } else { "layouts" };
        let names = |status| {
            let layouts = self.standard.iter();
            let layouts = layouts.filter(|layout| layout.status == status);
            layouts
                .map(|layout| layout.name.as_str())
                .collect::<Vec<_>>()
        };
        let [own, others] = [BoardStatus::AsDesigned, BoardStatus::CouldFit].map(names);
        let fitting = own.len() + others.len();
        if fitting == 0 {
            return writeln!(f, "\nOf {all} standard {layouts} the kits fit none.");
        }
        writeln!(f, "\nOf {all} standard {layouts} the kits fit {fitting}:")?;
        for (how, names) in [("as designed", own), ("with other legends", others)] {
            if !names.is_empty() {
                writeln!(f, "  {} {how}: {}", names.len(), names.join(", "))?;
            }
        }
        Ok(())
    }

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
            let sets = match sets {
                1 => "another set of caps".to_owned(),
                sets => format!("{sets} different sets of caps"),
            };
            writeln!(f, "  {rest:>4}  others, by {sets}")?;
        }
        Ok(())
    }
}
