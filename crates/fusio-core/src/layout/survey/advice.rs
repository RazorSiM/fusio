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
pub const MOST_CAPS: usize = 6;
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

/// On how many keyboards in reach a cap would be as designed and is not there: at the first place at
/// least once, at the second at least twice, and so on.
pub type Wishes = HashMap<Added, Vec<usize>>;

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
    wishes: &Wishes,
) -> Vec<Step> {
    // Without a kit nobody knows what a cap would print.
    if keyset.kits.is_empty() {
        return Vec::new();
    }
    let wanted = Wanted::new(keyset, patterns, wishes);
    let lacks = lacks.into_iter();
    let mut lacks: Vec<Lacks> = lacks.map(|kinds| Lacks { kinds, after: 0 }).collect();
    let mut open: Vec<&(KeyboardId, Vec<PatternId>)> = keyboards.iter().collect();
    let mut added: Vec<Added> = Vec::new();
    let mut steps = Vec::new();
    while steps.len() < STEPS {
        let Some(caps) = best(&wanted, &open, &lacks, &added) else {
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
    added: &[Added],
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
    // The caps for them, each with the seat's first legend.
    let offers = sets.keys().map(|kinds| {
        let mut caps: Vec<CapId> = kinds.iter().map(|kind| wanted.kinds[kind.0].cap).collect();
        caps.sort_by(|a, b| wanted.caps[a.0].cmp(&wanted.caps[b.0]));
        caps
    });
    let offers: BTreeSet<Vec<CapId>> = offers.collect();
    let propose = |caps: Vec<CapId>| {
        let served = sets.iter().filter(|(kinds, _)| wanted.serves(&caps, kinds));
        Proposal {
            wins: served
                .flat_map(|(_, keyboards)| keyboards)
                .copied()
                .collect(),
            wishes: wanted.wishes(&caps, added),
            names: caps.iter().map(|cap| &wanted.caps[cap.0]).collect(),
            caps,
        }
    };
    let rated = offers.par_iter().map(|caps| propose(caps.clone()));
    let mut best = rated.max_by(Proposal::compare)?;
    while let Some(part) = one_idea(&best, propose) {
        best = part;
    }
    Some(most_wished(wanted, &best, added, propose))
}

/// The same caps with other legends where these win as much, and more keyboards were designed with them.
/// So a cap that any word is good enough for is a Shift, and not the word that some layout lacks. A
/// cap that prints nothing is the last choice, as hardly any kit has one.
fn most_wished<'a>(
    wanted: &Wanted,
    best: &Proposal<'a>,
    added: &[Added],
    propose: impl Fn(Vec<CapId>) -> Proposal<'a>,
) -> Vec<CapId> {
    let mut caps = best.caps.clone();
    for place in 0..caps.len() {
        let others: Vec<CapId> = caps
            .iter()
            .enumerate()
            .filter_map(|(other, cap)| (other != place).then_some(*cap))
            .collect();
        let rank = |cap: CapId| {
            let wishes = wanted.wish(cap, &others, added);
            let name = std::cmp::Reverse(&wanted.caps[cap.0]);
            (!wanted.is_blank(cap), wishes, name)
        };
        let own = caps[place];
        let mut choices: Vec<CapId> = (0..wanted.caps.len()).map(CapId).collect();
        choices.retain(|cap| wanted.is_same_place(*cap, own) && rank(*cap) > rank(own));
        choices.sort_by(|a, b| rank(*b).cmp(&rank(*a)));
        let wins_as_much = |cap: &CapId| {
            let mut changed = others.clone();
            changed.push(*cap);
            propose(changed).wins.is_superset(&best.wins)
        };
        caps[place] = choices.into_iter().find(wins_as_much).unwrap_or(own);
    }
    caps.sort_by(|a, b| wanted.caps[a.0].cmp(&wanted.caps[b.0]));
    caps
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
    /// On how many keyboards they would be as designed and are not there, each counted by itself.
    wishes: usize,
    /// In the order of their names.
    caps: Vec<CapId>,
    names: Vec<&'a Added>,
}

impl Proposal<'_> {
    /// Which is better: keyboards won per square root of the caps, then the fewer caps. Many legends can
    /// stand in for each other, so many sets win the same: then what the most keyboards were designed
    /// with, and at last the first by name, so that there is always one best.
    fn compare(&self, other: &Self) -> Ordering {
        // Squared, both sides are whole numbers.
        let rate = |own: &Self, other: &Self| own.wins.len().pow(2) * other.caps.len();
        rate(self, other)
            .cmp(&rate(other, self))
            .then_with(|| other.caps.len().cmp(&self.caps.len()))
            .then_with(|| self.wishes.cmp(&other.wishes))
            .then_with(|| other.names.cmp(&self.names))
    }
}

/// What the kinds of seats want.
struct Wanted {
    /// By [`KindId`].
    kinds: Vec<Wanting>,
    /// By [`CapId`]: every cap that some kind has as its first choice.
    caps: Vec<Added>,
    /// By [`CapId`] as well, see [`Wishes`].
    wishes: Vec<Vec<usize>>,
}

struct Wanting {
    /// Its first choice.
    cap: CapId,
    /// Whether it takes each cap, by [`CapId`].
    takes: Vec<bool>,
}

impl Wanted {
    fn new(keyset: &Keyset, patterns: &Patterns, wishes: &Wishes) -> Self {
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
        let wishes = caps.iter().map(|cap| wishes.get(cap).cloned());
        Self {
            kinds: kinds.map(|(cap, takes)| Wanting { cap, takes }).collect(),
            wishes: wishes.map(Option::unwrap_or_default).collect(),
            caps,
        }
    }

    /// On how many keyboards one more of a cap would be as designed, beside these and what was added.
    fn wish(&self, cap: CapId, others: &[CapId], added: &[Added]) -> usize {
        let there = others.iter().filter(|other| **other == cap).count();
        let before = added.iter().filter(|own| **own == self.caps[cap.0]).count();
        let wishes = self.wishes[cap.0].get(there + before);
        wishes.copied().unwrap_or_default()
    }

    /// The same for all of these caps.
    fn wishes(&self, caps: &[CapId], added: &[Added]) -> usize {
        let each = caps.iter().enumerate();
        each.map(|(place, cap)| self.wish(*cap, &caps[..place], added))
            .sum()
    }

    /// Whether a cap prints nothing and is no spacebar for more than a thumb key.
    fn is_blank(&self, cap: CapId) -> bool {
        let (cap, legend) = &self.caps[cap.0];
        legend == "Blank" || (legend == "Space" && cap.width() < 2.0)
    }

    /// Whether two caps have the same foot and row.
    fn is_same_place(&self, one: CapId, other: CapId) -> bool {
        let [one, other] = [one, other].map(|cap| self.caps[cap.0].0);
        one.row() == other.row() && one.cells() == other.cells()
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
