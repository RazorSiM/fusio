//! Giving things out so that all takers together are served best.

use std::collections::{BTreeMap, VecDeque};
use std::ops::{Add, Sub};

/// What a choice costs, the weightiest part first: costs are compared by their first part that
/// differs, and added part by part. So one unit of a part is worse than any number of the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cost<const N: usize>(pub [isize; N]);

impl<const N: usize> Cost<N> {
    const NOTHING: Self = Self([0; N]);
}

impl<const N: usize> Add for Cost<N> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(std::array::from_fn(|n| self.0[n] + other.0[n]))
    }
}

impl<const N: usize> Sub for Cost<N> {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(std::array::from_fn(|n| self.0[n] - other.0[n]))
    }
}

/// An item that a taker can have, and what else there is to know about that.
#[derive(Debug, Clone, Copy)]
pub struct Choice<const N: usize, T = ()> {
    pub item: usize,
    pub cost: Cost<N>,
    pub about: T,
}

/// How an item can be got on the way to a better deal: who takes it, and what all changes up to
/// there cost.
#[derive(Clone, Copy)]
struct Step<const N: usize> {
    cost: Cost<N>,
    taker: usize,
}

/// The item of each taker, `None` for one that goes without, which costs what `without` says for its
/// place. No item is taken twice, and no other way to give them out costs less in sum. Items count from
/// 0 to `items`.
///
/// Takers come one after the other. Each gets what costs the least if those before may change to
/// another of their choices to make room, and so on (successive shortest paths). Takers that want
/// different items never meet, so this is quick for many of them with a few choices each.
pub fn assign<const N: usize, T>(
    takers: &[Vec<Choice<N, T>>],
    items: usize,
    without: impl Fn(usize) -> Cost<N>,
) -> Vec<Option<usize>> {
    // To go without is to take an item that nobody else can.
    let choices = |taker: usize| {
        let own = takers[taker].iter().map(|choice| Choice {
            item: choice.item,
            cost: choice.cost,
            about: (),
        });
        own.chain([Choice {
            item: items + taker,
            cost: without(taker),
            about: (),
        }])
    };
    let mut taker_of: Vec<Option<usize>> = vec![None; items + takers.len()];
    let mut held: Vec<Option<Choice<N>>> = vec![None; takers.len()];
    for new in 0..takers.len() {
        let mut steps: BTreeMap<usize, Step<N>> = BTreeMap::new();
        let mut looking = VecDeque::from([(new, Cost::NOTHING)]);
        while let Some((taker, so_far)) = looking.pop_front() {
            for Choice { item, cost, .. } in choices(taker) {
                let cost = so_far + cost;
                if steps.get(&item).is_some_and(|known| known.cost <= cost) {
                    continue;
                }
                steps.insert(item, Step { cost, taker });
                if let Some(other) = taker_of[item]
                    && let Some(given_up) = held[other]
                {
                    looking.push_back((other, cost - given_up.cost));
                }
            }
        }
        let free = steps.iter().filter(|(item, _)| taker_of[**item].is_none());
        let mut end = free
            .min_by_key(|(_, step)| step.cost)
            .map(|(item, _)| *item);
        // Back along the changes, each taker letting go of what the next one takes.
        while let Some(item) = end {
            let taker = steps[&item].taker;
            let before = held[taker];
            held[taker] = choices(taker).find(|choice| choice.item == item);
            taker_of[item] = Some(taker);
            end = before.map(|choice| choice.item);
        }
    }
    let item = |choice: Option<Choice<N>>| choice.map(|choice| choice.item);
    held.into_iter()
        .map(|choice| item(choice).filter(|item| *item < items))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WITHOUT: Cost<2> = Cost([1, 0]);

    fn total(takers: &[Vec<Choice<2>>], given: &[Option<usize>]) -> Cost<2> {
        let costs = takers.iter().zip(given).map(|(choices, item)| {
            let choice = choices.iter().find(|choice| Some(choice.item) == *item);
            choice.map_or(WITHOUT, |choice| choice.cost)
        });
        costs.fold(Cost::NOTHING, Add::add)
    }

    /// The least cost of all ways to give out the items.
    fn least(takers: &[Vec<Choice<2>>], taken: &mut Vec<usize>) -> Cost<2> {
        let Some((first, rest)) = takers.split_first() else {
            return Cost::NOTHING;
        };
        let mut best = WITHOUT + least(rest, taken);
        for choice in first {
            if !taken.contains(&choice.item) {
                taken.push(choice.item);
                best = best.min(choice.cost + least(rest, taken));
                taken.pop();
            }
        }
        best
    }

    #[test]
    fn nothing_costs_less() {
        // A small generator of the same numbers every time.
        let mut state = 7_u64;
        let mut below = |n: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as usize % n
        };
        for _ in 0..500 {
            let (count, items) = (1 + below(6), 1 + below(6));
            let takers: Vec<Vec<Choice<2>>> = (0..count)
                .map(|_| {
                    let wanted = (0..items).filter(|_| below(2) == 0).collect::<Vec<_>>();
                    let choice = |item| Choice {
                        item,
                        cost: Cost([0, below(5).cast_signed()]),
                        about: (),
                    };
                    wanted.into_iter().map(choice).collect()
                })
                .collect();
            let given = assign(&takers, items, |_| WITHOUT);
            let mut taken: Vec<usize> = given.iter().flatten().copied().collect();
            taken.sort_unstable();
            assert!(
                taken.is_sorted_by(|a, b| a < b),
                "one is taken twice: {given:?}"
            );
            assert_eq!(total(&takers, &given), least(&takers, &mut Vec::new()));
        }
    }
}
