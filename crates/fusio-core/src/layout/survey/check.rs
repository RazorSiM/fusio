//! How a keyset's caps fit many layouts, by the rules of
//! [`place_with_stand_ins`](crate::layout::place::place_with_stand_ins).
//!
//! Most keyboards share their layouts, and nearly all layouts share their kinds of seats. So what
//! can go on a kind of seat is worked out once, and so is each different layout.

use std::collections::HashMap;

use rayon::prelude::*;

use crate::layout::coverage::SeatStatus;
use crate::layout::model::{Layout, Seat};
use crate::layout::place::{Offer, choices_at};
use crate::profile::spec::CapSpec;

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

    /// How the caps of an offer fit these patterns, in their order.
    pub fn check(&self, offer: &Offer, patterns: &[PatternId]) -> Vec<Fit> {
        let kinds = self.kinds.par_iter();
        let of_kinds: Vec<_> = kinds.map(|seat| offer.choices(seat)).collect();
        let check = |pattern: &PatternId| {
            let kinds = &self.kinds_of[pattern.0];
            let choices = kinds.iter().enumerate();
            let choices = choices.map(|(place, kind)| choices_at(place, of_kinds[kind.0].clone()));
            let seats: Vec<&Seat> = kinds.iter().map(|kind| self.kinds[kind.0]).collect();
            let taken = offer.take(&seats, &choices.collect::<Vec<_>>());
            let mut fit = Fit::default();
            for (kind, taken) in kinds.iter().zip(taken) {
                let choice = taken.and_then(|taken| {
                    let mut choices = of_kinds[kind.0].iter();
                    choices.find(|choice| choice.item == taken)
                });
                let seat = self.kinds[kind.0];
                let is_unknown = seat.is_unknown();
                fit.has_unknown |= is_unknown;
                let status =
                    choice.map_or(SeatStatus::Missing, |choice| offer.status(seat, choice));
                #[cfg(test)]
                fit.seats.push(status);
                match (status, choice) {
                    (SeatStatus::CouldFit, Some(choice)) => {
                        fit.others.push((*kind, choice.item));
                    }
                    (SeatStatus::WrongRow, Some(choice)) => {
                        fit.wrong_row.push((*kind, choice.item));
                    }
                    (SeatStatus::Missing, _) if is_unknown => fit.unknown.push(*kind),
                    (SeatStatus::Missing, _) => fit.missing.push(*kind),
                    _ => {}
                }
            }
            fit
        };
        patterns.par_iter().map(check).collect()
    }
}

/// How caps fit a layout.
#[derive(Debug, Clone, Default)]
pub struct Fit {
    /// Its seats in their order, to compare with a report.
    #[cfg(test)]
    pub seats: Vec<SeatStatus>,
    /// The kinds of the seats that have no cap.
    pub missing: Vec<KindId>,
    /// Those of the seats without a cap whose legend nobody knows. A knob needs no cap, and what is
    /// on another such key is not for a kit to guess.
    pub unknown: Vec<KindId>,
    /// Those of the seats whose cap is sculpted for another row, each with its place in the offer.
    pub wrong_row: Vec<(KindId, usize)>,
    /// Those of the seats that have a cap with another legend, each with its place in the offer.
    pub others: Vec<(KindId, usize)>,
    /// Whether nobody knows the legend of some seat, with a cap or without.
    pub has_unknown: bool,
}

impl Fit {
    /// The kinds of the seats that need a cap which no kit has in their row, sorted.
    pub fn lacks(&self) -> Vec<KindId> {
        let wrong_row = self.wrong_row.iter().map(|(kind, _)| *kind);
        let mut lacks: Vec<KindId> = self.missing.iter().copied().chain(wrong_row).collect();
        lacks.sort_unstable();
        lacks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::keyset::Keyset;
    use crate::kit::templates::ProjectTemplate;
    use crate::layout::ExampleBoard;
    use crate::layout::coverage::Coverage;
    use crate::layout::place::place_with_stand_ins;
    use crate::profile::ProfileId;
    use crate::profile::SculptRow::R1;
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
            let mut layouts: Vec<Layout> = layouts.collect();
            // One where nobody knows the legends of some keys, and others are in the row of the digits.
            let mut other = layouts[1].clone();
            for (place, seat) in other.seats.iter_mut().enumerate() {
                let cap = seat.cap;
                let size = [cap.width(), cap.height()];
                let in_r1 = CapSpec::new(cap.profile(), R1, size, cap.shape(), None, false);
                match place % 6 {
                    0 => seat.legends = vec!["Blank".to_owned()],
                    3 => seat.cap = in_r1.unwrap(),
                    _ => {}
                }
            }
            layouts.push(other);
            let mut patterns = Patterns::default();
            let of_layouts: Vec<PatternId> = layouts.iter().map(|l| patterns.add(l)).collect();
            let fits = patterns.check(&Offer::with(&keyset, &[]), &of_layouts);
            assert_eq!(fits.len(), ExampleBoard::ALL.len() + 1);
            for (layout, fit) in layouts.iter().zip(fits) {
                let report = Coverage::new(&place_with_stand_ins(&keyset, layout, None));
                let seats: Vec<SeatStatus> = report.seats.iter().map(|seat| seat.status).collect();
                assert_eq!(fit.seats, seats, "{template} on {}", layout.name);
                let missing = fit.missing.len() + fit.unknown.len();
                assert_eq!(missing, report.totals.missing);
                assert_eq!(fit.wrong_row.len(), report.totals.wrong_row);
                assert_eq!(fit.others.len(), report.totals.could_fit);
            }
        }
    }
}
