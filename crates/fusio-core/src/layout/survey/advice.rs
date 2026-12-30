//! Which caps would win the most keyboards.
//!
//! One step is the set of up to six caps with the most keyboards won for the square root of its
//! size, so that one cap that wins many goes before a whole row that wins a few more. Caps that have
//! nothing to do with each other are steps of their own, so that each step is one idea. The next step
//! starts from there.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use kurbo::Rect;
use rayon::prelude::*;

use super::check::{KindId, PatternId, Patterns};
use crate::kit::keyset::Keyset;
use crate::layout::model::Seat;
use crate::layout::place::{Added, Offer};
use crate::layout::stand_in::{Named, Wants};

/// How many steps there are.
const STEPS: usize = 8;
/// The most caps of a step.
const MOST_CAPS: usize = 6;
/// How much of what some caps win their parts have to win by themselves, for the parts to have
/// nothing to do with each other: nine of ten.
const APART: [usize; 2] = [9, 10];

/// The place of a keyboard among those of the survey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyboardId(pub usize);

/// The number of a cap that could be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CapId(usize);

/// A step: the caps to add to all before, and the keyboards that this wins.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub caps: Vec<Added>,
    pub wins: Vec<KeyboardId>,
}

/// What a layout lacks.
struct Lacks {
    /// The kinds of the seats without a cap that fits, sorted.
    kinds: Vec<KindId>,
    /// How many caps had been added when that was found out.
    after: usize,
}

/// The steps for keyboards that the kits do not fit. They come with the patterns of their layouts, and
/// `lacks` has the kinds of seats that each pattern has no cap for in their row, sorted.
pub fn steps(
    keyset: &Keyset,
    patterns: &Patterns,
    keyboards: &[(KeyboardId, Vec<PatternId>)],
    lacks: Vec<Vec<KindId>>,
) -> Vec<Step> {
    // Without a kit nobody knows what a cap would print.
    if keyset.kits.is_empty() {
        return Vec::new();
    }
    let wanted = Wanted::new(keyset, patterns);
    let lacks = lacks.into_iter();
    let mut lacks: Vec<Lacks> = lacks.map(|kinds| Lacks { kinds, after: 0 }).collect();
    let mut open: Vec<&(KeyboardId, Vec<PatternId>)> = keyboards.iter().collect();
    let mut added: Vec<Added> = Vec::new();
    let mut steps = Vec::new();
    while steps.len() < STEPS {
        let Some(caps) = best(&wanted, &open, &lacks) else {
            break;
        };
        let before = added.len();
        added.extend(caps.iter().map(|cap| wanted.caps[cap.0].clone()));

        // What a step really wins is for the rules to say: with more caps, others can be given out
        // in another way. A cap covers one seat at most, so who lacks many more is still far off.
        let may_be_near = |pattern: &PatternId| {
            let Lacks { kinds, after } = &lacks[pattern.0];
            kinds.len() <= MOST_CAPS + added.len() - after
        };
        let near: BTreeSet<PatternId> = open
            .iter()
            .flat_map(|(_, patterns)| patterns)
            .copied()
            .filter(may_be_near)
            .collect();
        let near: Vec<PatternId> = near.into_iter().collect();
        let fits = patterns
            .check(&Offer::with(keyset, &added), &near)
            .into_iter();
        let fits: Vec<Vec<KindId>> = fits.map(|fit| fit.lacks()).collect();

        for (pattern, kinds) in near.into_iter().zip(fits) {
            lacks[pattern.0] = Lacks {
                kinds,
                after: added.len(),
            };
        }
        let is_won = |patterns: &[PatternId]| patterns.iter().any(|p| lacks[p.0].kinds.is_empty());
        let (won, rest): (Vec<_>, Vec<_>) = open.into_iter().partition(|(_, p)| is_won(p));
        open = rest;
        steps.push(Step {
            caps: added[before..].to_vec(),
            wins: won.into_iter().map(|(keyboard, _)| *keyboard).collect(),
        });
    }
    steps
}

/// The best set of caps to add. Those that come into question are what some layout lacks.
fn best(
    wanted: &Wanted,
    open: &[&(KeyboardId, Vec<PatternId>)],
    lacks: &[Lacks],
) -> Option<Vec<CapId>> {
    // The keyboards that lack no more than these kinds of seats.
    let mut sets: BTreeMap<&[KindId], Vec<KeyboardId>> = BTreeMap::new();
    for (keyboard, patterns) in open {
        for pattern in patterns {
            let kinds = lacks[pattern.0].kinds.as_slice();
            if kinds.len() <= MOST_CAPS {
                sets.entry(kinds).or_default().push(*keyboard);
            }
        }
    }
    // The caps for them, each with the seat's first legend, and how often just these are lacking.
    let mut offers: BTreeMap<Vec<CapId>, usize> = BTreeMap::new();
    for (kinds, keyboards) in &sets {
        let mut caps: Vec<CapId> = kinds.iter().map(|kind| wanted.kinds[kind.0].cap).collect();
        caps.sort_by(|a, b| wanted.caps[a.0].cmp(&wanted.caps[b.0]));
        *offers.entry(caps).or_default() += keyboards.len();
    }
    let propose = |caps: Vec<CapId>| {
        let served = sets.iter().filter(|(kinds, _)| wanted.serves(&caps, kinds));
        Proposal {
            wins: served
                .flat_map(|(_, keyboards)| keyboards)
                .copied()
                .collect(),
            asked: offers.get(&caps).copied().unwrap_or_default(),
            names: caps.iter().map(|cap| &wanted.caps[cap.0]).collect(),
            caps,
        }
    };
    let rated = offers.par_iter().map(|(caps, _)| propose(caps.clone()));
    let mut best = rated.max_by(Proposal::compare)?;
    while let Some(part) = one_idea(&best, propose) {
        best = part;
    }
    Some(best.caps)
}

/// The better part of some caps, if they fall into two that have nothing to do with each other: by
/// themselves, the two win nearly all that they win together. Two of the same cap do not, as one of
/// them alone wins less.
fn one_idea<'a>(
    whole: &Proposal<'a>,
    propose: impl Fn(Vec<CapId>) -> Proposal<'a>,
) -> Option<Proposal<'a>> {
    // Every way to part them is there once if the first cap is always on the same side.
    let ways = (1..(1_u32 << whole.caps.len()) - 1).filter(|side| side & 1 == 1);
    let parted = ways.filter_map(|side| {
        let part = |wanted: u32| {
            let caps = whole.caps.iter().enumerate();
            let caps = caps.filter(|(place, _)| (side >> place) & 1 == wanted);
            propose(caps.map(|(_, cap)| *cap).collect())
        };
        let (a, b) = (part(1), part(0));
        let apart = a.wins.union(&b.wins).count();
        let [most, of] = APART;
        (apart * of >= whole.wins.len() * most).then_some([a, b])
    });
    parted.flatten().max_by(Proposal::compare)
}

/// Caps that could be added.
struct Proposal<'a> {
    /// The keyboards that lack nothing more with them.
    wins: BTreeSet<KeyboardId>,
    /// How many layouts lack just these, with their first legends.
    asked: usize,
    /// In the order of their names.
    caps: Vec<CapId>,
    names: Vec<&'a Added>,
}

impl Proposal<'_> {
    /// How many of them are spacebars of less than 2u.
    fn short_spaces(&self) -> usize {
        let names = self.names.iter();
        let short = names.filter(|(cap, legend)| legend == "Space" && cap.width() < 2.0);
        short.count()
    }

    /// Which is better: keyboards won per square root of the caps, then the fewer caps. Many legends can
    /// stand in for each other, so many sets win the same. Then a set with fewer blank thumb keys is
    /// better, as hardly any kit has these, then what is asked for most often, and at last the first by
    /// name, so that there is always one best.
    fn compare(&self, other: &Self) -> Ordering {
        // Squared, both sides are whole numbers.
        let rate = |own: &Self, other: &Self| own.wins.len().pow(2) * other.caps.len();
        rate(self, other)
            .cmp(&rate(other, self))
            .then_with(|| other.caps.len().cmp(&self.caps.len()))
            .then_with(|| other.short_spaces().cmp(&self.short_spaces()))
            .then_with(|| self.asked.cmp(&other.asked))
            .then_with(|| other.names.cmp(&self.names))
    }
}

/// What the kinds of seats want.
struct Wanted {
    /// By [`KindId`].
    kinds: Vec<Wanting>,
    /// By [`CapId`]: every cap that some kind has as its first choice.
    caps: Vec<Added>,
}

struct Wanting {
    /// Its first choice.
    cap: CapId,
    /// Whether it takes each cap, by [`CapId`].
    takes: Vec<bool>,
}

impl Wanted {
    fn new(keyset: &Keyset, patterns: &Patterns) -> Self {
        let mut caps: Vec<Added> = Vec::new();
        let mut numbers: HashMap<Added, CapId> = HashMap::new();
        let options = keyset.kits.first().map(|kit| &kit.options);
        let firsts = patterns.kinds().iter().map(|seat| {
            let cap = options.map_or(seat.cap, |options| seat.cap_from(options));
            let added = (cap, seat.legend().to_owned());
            let next = CapId(caps.len());
            let number = *numbers.entry(added.clone()).or_insert(next);
            if number == next {
                caps.push(added);
            }
            number
        });
        let firsts: Vec<CapId> = firsts.collect();
        let feet: Vec<Vec<Rect>> = caps.iter().map(|(cap, _)| cap.cells()).collect();
        let named: Vec<Named> = caps.iter().map(|(_, legend)| Named::new(legend)).collect();
        // The same rules as those by which caps are given out, but for what legends print.
        let takes = |seat: &&Seat| {
            let (foot, row) = (seat.cap.cells(), seat.cap.row());
            let wants = Wants::new(seat);
            let caps = caps.iter().zip(&feet).zip(&named);
            let takes = caps.map(|(((cap, _), own), named)| {
                cap.row() == row && *own == foot && wants.fit(*named).is_some()
            });
            takes.collect::<Vec<bool>>()
        };
        let takes: Vec<Vec<bool>> = patterns.kinds().par_iter().map(takes).collect();
        let kinds = firsts.into_iter().zip(takes);
        Self {
            kinds: kinds.map(|(cap, takes)| Wanting { cap, takes }).collect(),
            caps,
        }
    }

    /// Whether these caps are enough for these kinds of seats, a cap for each.
    fn serves(&self, given: &[CapId], kinds: &[KindId]) -> bool {
        fn give(wanted: &Wanted, given: &[CapId], used: u32, kinds: &[KindId]) -> bool {
            let Some((first, rest)) = kinds.split_first() else {
                return true;
            };
            let takes = &wanted.kinds[first.0].takes;
            let mut each = given.iter().enumerate();
            each.any(|(place, cap)| {
                let bit = 1 << place;
                used & bit == 0 && takes[cap.0] && give(wanted, given, used | bit, rest)
            })
        }
        kinds.len() <= given.len() && give(self, given, 0, kinds)
    }
}
