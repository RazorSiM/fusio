//! How a keyset's caps fit many layouts, by the rules of [`place`](crate::layout::place).
//!
//! Most keyboards share their layouts, and nearly all layouts share their kinds of seats. So what
//! can go on a kind of seat is worked out once, and so is each different layout.

use std::collections::HashMap;

use rayon::prelude::*;

use crate::kit::keyset::Keyset;
use crate::layout::coverage::SeatStatus;
use crate::layout::model::{Layout, Seat};
use crate::layout::place::{Added, Offer, choices_at, status};
use crate::profile::spec::CapSpec;

/// The legend of a seat whose key has none that anybody knows.
const UNKNOWN: &str = "Blank";

/// The number of a kind of seat: seats that are for the same cap and accept the same legends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KindId(pub usize);

/// The number of a pattern: layouts with the same kinds of seats in the same order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PatternId(pub usize);

/// Different layouts, each as the kinds of its seats in their order. Where the seats are is nothing
/// to the caps.
#[derive(Default)]
pub struct Patterns<'a> {
    /// The first seat of each kind.
    kinds: Vec<&'a Seat>,
    /// The kinds of the seats of each pattern.
    kinds_of: Vec<Vec<KindId>>,
    kind_of: HashMap<(CapSpec, &'a [String]), KindId>,
    pattern_of: HashMap<Vec<KindId>, PatternId>,
}

impl<'a> Patterns<'a> {
    /// The number of a layout's pattern, which it shares with those that have the same seats.
    pub fn add(&mut self, layout: &'a Layout) -> PatternId {
        let kinds = layout.seats.iter().map(|seat| {
            let next = KindId(self.kinds.len());
            let kind = self.kind_of.entry((seat.cap, &seat.legends));
            let kind = *kind.or_insert(next);
            if kind == next {
                self.kinds.push(seat);
            }
            kind
        });
        let kinds: Vec<KindId> = kinds.collect();
        let next = PatternId(self.kinds_of.len());
        if let Some(known) = self.pattern_of.get(&kinds) {
            return *known;
        }
        self.pattern_of.insert(kinds.clone(), next);
        self.kinds_of.push(kinds);
        next
    }

    /// All of them, in the order of their numbers.
    pub fn all(&self) -> Vec<PatternId> {
        (0..self.kinds_of.len()).map(PatternId).collect()
    }

    /// The kinds of seats, each as one seat of it.
    pub fn kinds(&self) -> &[&'a Seat] {
        &self.kinds
    }

    /// How the caps of all kits of a keyset fit these patterns, in their order, with some caps
    /// added.
    pub fn check(&self, keyset: &Keyset, added: &[Added], patterns: &[PatternId]) -> Vec<Fit> {
        let offer = Offer::with(keyset, added);
        let kinds = self.kinds.par_iter();
        let of_kinds: Vec<_> = kinds.map(|seat| offer.choices(seat)).collect();
        let check = |pattern: &PatternId| {
            let kinds = &self.kinds_of[pattern.0];
            let choices = kinds.iter().enumerate();
            let choices = choices.map(|(place, kind)| choices_at(place, of_kinds[kind.0].clone()));
            let taken = offer.take(&choices.collect::<Vec<_>>());
            let seats = kinds.iter().zip(taken).map(|(kind, taken)| match taken {
                None => SeatStatus::Missing,
                Some(cap) => {
                    let choice = of_kinds[kind.0].iter().find(|choice| choice.item == cap);
                    choice.map_or(SeatStatus::Missing, status)
                }
            });
            self.fit(kinds, seats.collect())
        };
        patterns.par_iter().map(check).collect()
    }

    fn fit(&self, kinds: &[KindId], seats: Vec<SeatStatus>) -> Fit {
        let of = |wanted| {
            let seats = kinds.iter().zip(&seats);
            seats.filter(move |(_, status)| **status == wanted)
        };
        let missing = of(SeatStatus::Missing).map(|(kind, _)| *kind);
        let is_unknown = |kind: &KindId| self.kinds[kind.0].legend() == UNKNOWN;
        let (unknown, mut missing): (Vec<_>, Vec<_>) = missing.partition(is_unknown);
        missing.sort_unstable();
        Fit {
            wrong_row: of(SeatStatus::WrongRow).count(),
            missing,
            unknown,
            seats,
        }
    }
}

/// How caps fit a layout.
#[derive(Debug, Clone)]
pub struct Fit {
    /// Its seats in their order.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "tests compare it with a report")
    )]
    pub seats: Vec<SeatStatus>,
    /// The kinds of the seats that have no cap, sorted.
    pub missing: Vec<KindId>,
    /// Those of the seats without a cap whose legend nobody knows. A knob needs no cap, and what is
    /// on another such key is not for a kit to guess.
    pub unknown: Vec<KindId>,
    /// How many caps are sculpted for another row.
    pub wrong_row: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::templates::ProjectTemplate;
    use crate::layout::ExampleBoard;
    use crate::layout::coverage::Coverage;
    use crate::layout::place::place;
    use crate::profile::ProfileId;
    use crate::schema::LayoutRef;

    /// `fusio coverage` and the survey are to say the same about every seat.
    #[test]
    fn every_seat_fares_as_in_the_report_on_the_layout() {
        for template in ProjectTemplate::ALL {
            let folder = tempfile::tempdir().unwrap();
            for (file, text) in template.files("Test", ProfileId::default()).unwrap() {
                let file = folder.path().join(file);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, text).unwrap();
            }
            let keyset = Keyset::load(folder.path()).unwrap();
            let layouts = ExampleBoard::ALL.iter().map(|board| {
                let layout = LayoutRef::Example(*board);
                Layout::load(&layout, keyset.rows()).unwrap()
            });
            let layouts: Vec<Layout> = layouts.collect();
            let mut patterns = Patterns::default();
            let of_layouts: Vec<PatternId> = layouts.iter().map(|l| patterns.add(l)).collect();
            let fits = patterns.check(&keyset, &[], &of_layouts);
            assert_eq!(fits.len(), ExampleBoard::ALL.len());
            for (layout, fit) in layouts.iter().zip(fits) {
                let report = Coverage::new(&place(&keyset, layout, None));
                let seats: Vec<SeatStatus> = report.seats.iter().map(|seat| seat.status).collect();
                assert_eq!(fit.seats, seats, "{template} on {}", layout.name);
                let missing = fit.missing.len() + fit.unknown.len();
                assert_eq!(missing, report.totals.missing);
                assert_eq!(fit.wrong_row, report.totals.wrong_row);
            }
        }
    }
}
