//! Which caps would win the most keyboards.
//!
//! One step is the set of up to six caps with the most keyboards won for the square root of its
//! size, so that one cap that wins many goes before a whole row that wins a few more. Caps that have
//! nothing to do with each other are steps of their own, so that each step is one idea. The next step
//! starts from there.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use kurbo::{Point, Rect};
use rayon::prelude::*;

use super::check::Patterns;
use crate::kit::keyset::Keyset;
use crate::kit::kit::{Key, Kit, Style};
use crate::material::InkProcess;
use crate::profile::spec::CapSpec;
use crate::schema::{Inks, ResolvedInk};
use crate::surface::legends::model::Form;

/// How many steps there are.
const STEPS: usize = 8;
/// The most caps of a step.
const MOST_CAPS: usize = 6;
/// How much of what some caps win their parts have to win by themselves, for the parts to have
/// nothing to do with each other: nine of ten.
const APART: [usize; 2] = [9, 10];

/// A cap to add: what it is, and its legend.
pub type Added = (CapSpec, String);

/// A step: the caps to add to all before, and the keyboards that this wins, by their places.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub caps: Vec<Added>,
    pub wins: Vec<usize>,
}

/// What a layout lacks.
struct Lacks {
    /// The kinds of the seats without a cap, sorted.
    kinds: Vec<usize>,
    /// How many caps had been added when that was found out.
    after: usize,
}

/// The steps for keyboards that are not covered. They come as the patterns of their layouts, and
/// `missing` has the kinds of seats that each pattern has no cap for.
pub fn steps(
    keyset: &Keyset,
    patterns: &Patterns,
    keyboards: &[(usize, Vec<usize>)],
    missing: Vec<Vec<usize>>,
) -> Vec<Step> {
    let wanted = Wanted::new(keyset, patterns);
    let lacks = missing.into_iter();
    let mut lacks: Vec<Lacks> = lacks.map(|kinds| Lacks { kinds, after: 0 }).collect();
    let mut open: Vec<&(usize, Vec<usize>)> = keyboards.iter().collect();
    let mut added: Vec<Added> = Vec::new();
    let mut steps = Vec::new();
    while steps.len() < STEPS {
        let Some(caps) = best(&wanted, &open, &lacks) else {
            break;
        };
        added.extend(caps.iter().cloned());

        // What a step really wins is for the rules to say: with more caps, others can be given out
        // in another way. A cap covers one seat at most, so who lacks many more is still far off.
        let may_be_near = |pattern: &usize| {
            let Lacks { kinds, after } = &lacks[*pattern];
            kinds.len() <= MOST_CAPS + added.len() - after
        };
        let near: BTreeSet<usize> = open
            .iter()
            .flat_map(|(_, patterns)| patterns)
            .copied()
            .filter(may_be_near)
            .collect();
        let near: Vec<usize> = near.into_iter().collect();
        let fits = patterns.check(&with(keyset, &added), &near);
        for (pattern, fit) in near.into_iter().zip(fits) {
            lacks[pattern] = Lacks {
                kinds: fit.missing,
                after: added.len(),
            };
        }
        let is_won = |patterns: &[usize]| patterns.iter().any(|p| lacks[*p].kinds.is_empty());
        let (won, rest): (Vec<_>, Vec<_>) = open.into_iter().partition(|(_, p)| is_won(p));
        open = rest;
        steps.push(Step {
            caps,
            wins: won.into_iter().map(|(place, _)| *place).collect(),
        });
    }
    steps
}

/// The best set of caps to add. Those that come into question are what some layout lacks.
fn best(wanted: &Wanted, open: &[&(usize, Vec<usize>)], lacks: &[Lacks]) -> Option<Vec<Added>> {
    // The keyboards that lack no more than these kinds of seats.
    let mut sets: BTreeMap<&[usize], Vec<usize>> = BTreeMap::new();
    for (place, patterns) in open {
        for pattern in patterns {
            let kinds = lacks[*pattern].kinds.as_slice();
            if kinds.len() <= MOST_CAPS {
                sets.entry(kinds).or_default().push(*place);
            }
        }
    }
    // The caps for them, each with the seat's first legend, and how often just these are lacking.
    let mut offers: BTreeMap<Vec<usize>, usize> = BTreeMap::new();
    for (kinds, places) in &sets {
        let mut caps: Vec<usize> = kinds.iter().map(|kind| wanted.kinds[*kind].cap).collect();
        caps.sort_by(|a, b| wanted.caps[*a].cmp(&wanted.caps[*b]));
        *offers.entry(caps).or_default() += places.len();
    }
    let propose = |caps: Vec<usize>| {
        let kinds: Vec<usize> = caps
            .iter()
            .map(|cap| wanted.foot_and_legend[*cap])
            .collect();
        let served = sets.iter().filter(|(set, _)| wanted.serves(&kinds, set));
        Proposal {
            wins: served.flat_map(|(_, places)| places).copied().collect(),
            asked: offers.get(&caps).copied().unwrap_or_default(),
            names: caps.iter().map(|cap| &wanted.caps[*cap]).collect(),
            caps,
        }
    };
    let rated = offers.par_iter().map(|(caps, _)| propose(caps.clone()));
    let mut best = rated.max_by(Proposal::compare)?;
    while let Some(part) = one_idea(&best, propose) {
        best = part;
    }
    Some(best.names.into_iter().cloned().collect())
}

/// The better part of some caps, if they fall into two that have nothing to do with each other: by
/// themselves, the two win nearly all that they win together. Two of the same cap do not, as one of
/// them alone wins less.
fn one_idea<'a>(
    whole: &Proposal<'a>,
    propose: impl Fn(Vec<usize>) -> Proposal<'a>,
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
    /// The keyboards that lack nothing more with them, by their places.
    wins: BTreeSet<usize>,
    /// How many layouts lack just these, with their first legends.
    asked: usize,
    /// By their numbers, in the order of their names.
    caps: Vec<usize>,
    names: Vec<&'a Added>,
}

impl Proposal<'_> {
    /// Which is better: keyboards won per square root of the caps, then the fewer caps. Modifiers
    /// can stand for each other, so many sets win the same: then what is asked for most often, and
    /// at last the first by name, so that there is always one best.
    fn compare(&self, other: &Self) -> Ordering {
        // Squared, both sides are whole numbers.
        let rate = |own: &Self, other: &Self| own.wins.len().pow(2) * other.caps.len();
        rate(self, other)
            .cmp(&rate(other, self))
            .then_with(|| other.caps.len().cmp(&self.caps.len()))
            .then_with(|| self.asked.cmp(&other.asked))
            .then_with(|| other.names.cmp(&self.names))
    }
}

/// What the kinds of seats want.
struct Wanted {
    /// By the number of the kind.
    kinds: Vec<Wants>,
    /// Every cap that some kind has as its first choice.
    caps: Vec<Added>,
    /// By the number of the cap: the same number for caps with the same foot and legend.
    foot_and_legend: Vec<usize>,
}

struct Wants {
    /// Its first choice, by its number.
    cap: usize,
    /// The feet with legends that it takes, sorted.
    takes: Vec<usize>,
}

impl Wanted {
    fn new(keyset: &Keyset, patterns: &Patterns) -> Self {
        let mut feet: Vec<Vec<Rect>> = Vec::new();
        let mut numbers: HashMap<(usize, &str), usize> = HashMap::new();
        let mut caps: Vec<Added> = Vec::new();
        let mut cap_numbers: HashMap<Added, usize> = HashMap::new();
        let mut foot_and_legend = Vec::new();
        let options = keyset.kits.first().map(|kit| &kit.options);
        let kinds = patterns.kinds().iter().map(|seat| {
            let cap = options.map_or(seat.cap, |options| seat.cap_from(options));
            let cells = cap.cells();
            let known = feet.iter().position(|foot| *foot == cells);
            let foot = known.unwrap_or_else(|| {
                feet.push(cells);
                feet.len() - 1
            });
            let mut number = |legend| {
                let next = numbers.len();
                *numbers.entry((foot, legend)).or_insert(next)
            };
            let mut takes: Vec<usize> = seat.legends.iter().map(|l| number(l)).collect();
            let first = takes[0];
            takes.sort_unstable();
            let next = caps.len();
            let added = (cap, seat.legend().to_owned());
            let cap = *cap_numbers.entry(added.clone()).or_insert(next);
            if cap == next {
                caps.push(added);
                foot_and_legend.push(first);
            }
            Wants { cap, takes }
        });
        Self {
            kinds: kinds.collect(),
            caps,
            foot_and_legend,
        }
    }

    /// Whether caps with these feet and legends are enough for these kinds of seats, a cap for each.
    fn serves(&self, caps: &[usize], kinds: &[usize]) -> bool {
        fn give(wanted: &Wanted, caps: &[usize], used: u32, kinds: &[usize]) -> bool {
            let Some((first, rest)) = kinds.split_first() else {
                return true;
            };
            let takes = &wanted.kinds[*first].takes;
            let mut caps_left = caps.iter().enumerate();
            caps_left.any(|(place, cap)| {
                let bit = 1 << place;
                used & bit == 0 && takes.contains(cap) && give(wanted, caps, used | bit, rest)
            })
        }
        kinds.len() <= caps.len() && give(self, caps, 0, kinds)
    }
}

/// A keyset with one more kit, of these caps. It prints as the first kit does.
fn with(keyset: &Keyset, added: &[Added]) -> Keyset {
    let mut keyset = keyset.clone();
    let Some(first) = keyset.kits.first() else {
        return keyset;
    };
    // The rules do not look at colours.
    let ink = || ResolvedInk {
        colour: keyset.backdrop.clone(),
        process: InkProcess::Doubleshot,
    };
    let style = Arc::new(Style {
        name: String::new(),
        cap: keyset.backdrop.clone(),
        inks: Inks {
            legend: ink(),
            sub: ink(),
            sub2: ink(),
        },
    });
    let keys = added.iter().enumerate().map(|(index, (cap, legend))| Key {
        index,
        cap: *cap,
        rect: Rect::ZERO,
        rotation_deg: 0.0,
        legend: legend.clone(),
        style: Arc::clone(&style),
        form: Arc::new(Form::default()),
        art: None,
    });
    let kit = Kit {
        id: String::new(),
        file: String::new(),
        name: String::new(),
        at: Point::ZERO,
        options: first.options.clone(),
        legends: Arc::clone(&first.legends),
        keys: keys.collect(),
    };
    keyset.kits.push(kit);
    keyset
}
