//! Which cap each seat of a keyboard takes.
//!
//! [`place`](fn@place) gives a layout's seats caps from a keyset's kits. A cap can go on a seat if
//! its foot has the same size and outline, and its legend is one that the seat accepts, is another
//! name of the same key, or prints the same. Each cap is there once. Of all ways to give them out,
//! the best is the one that
//!
//! 1. covers the most seats, then
//! 2. takes the most caps from the kit that `swap` names for their legend, then
//! 3. has the fewest caps in a wrong sculpt row, then
//! 4. has the most caps [as designed](LegendFit::AsDesigned), with the seat's first legend, then
//! 5. takes them from the earliest kits, then
//! 6. has the legends that the seats would rather have,
//! 7. the shapes, and
//! 8. the homing.
//!
//! Among equals the first keys of a kit are taken, and the first seats have the better choice. So a
//! seat gets its favourite unless another seat, which can have no other cap, needs it.
//!
//! A cap in a wrong row **does cover** its seat: it fits the switch and has the right legend, and
//! people do use such caps. But rows are sculpted, so it stands out from its neighbours. It is only
//! taken where no kit has the right one, and [`Worn::has_wrong_row`] tells.
//!
//! That is for pictures: they only have what the layout asks for. [`place_with_stand_ins`] is for the
//! question whether the kits fit. A seat also takes a cap of its row whose legend can
//! [stand in](super::stand_in) for its own. Before all else the most seats have a cap that fits, in the
//! right row, and the closest stand-ins are taken before the earliest kits. A seat [whose legend nobody
//! knows](Seat::is_unknown) only gets what no other needs.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use kurbo::Rect;

use super::assign::{Choice, Cost, assign};
use super::coverage::SeatStatus;
use super::model::{Layout, Seat};
use super::names::Names;
use super::stand_in::{LegendFit, Named, Wants};
use crate::kit::keyset::{Keyset, Placement, PlacementLayout};
use crate::kit::kit::{Key, KeyArt, Kit, Style};
use crate::profile::spec::CapSpec;
use crate::schema::{Inks, LayoutRef, NameMap};
use crate::surface::legends::error::LegendError;
use crate::surface::legends::model::{Form, Legend};
use crate::surface::legends::standard::find;

/// A layout wearing caps.
#[derive(Debug, Clone)]
pub struct Placed<'a> {
    pub layout: &'a Layout,
    /// The placement of the keyset that says where the caps are from. `None`: all of its kits.
    pub placement: Option<&'a Placement>,
    /// The caps on their seats, in the order of the seats.
    pub caps: Vec<Worn<'a>>,
    /// The seats that no cap is there for, in their order.
    pub missing: Vec<Missing<'a>>,
    /// The kits that the caps are from, the first choice first.
    pub kits: Vec<Supply<'a>>,
}

/// A cap on a seat.
#[derive(Debug, Clone)]
pub struct Worn<'a> {
    /// Its name, which no other cap here has: `base.Shift`, `base.Shift.2`.
    pub name: String,
    pub seat: &'a Seat,
    /// The kit it is from, and its key there. `None`: the placement made it up.
    pub from: Option<(&'a Kit, &'a Key)>,
    pub cap: CapSpec,
    /// The id of its legend.
    pub legend: &'a str,
    /// How that goes with the seat. A legend that prints the same as one that the seat accepts goes as
    /// well as that.
    pub fit: LegendFit,
    pub style: &'a Arc<Style>,
    /// What it prints. One that a key of the keyset prints as well is the same `Arc`.
    pub form: Arc<Form>,
    /// The novelty that it is, if it is one.
    pub art: Option<&'a KeyArt>,
}

/// A seat without a cap.
#[derive(Debug, Clone)]
pub struct Missing<'a> {
    pub seat: &'a Seat,
    /// The cap that a kit would need for it, with the seat's first legend.
    pub cap: CapSpec,
    /// If the placement makes up caps, why it could not make this one.
    pub not_made: Option<LegendError>,
}

/// A kit that seats took caps from.
#[derive(Debug, Clone)]
pub struct Supply<'a> {
    pub kit: &'a Kit,
    /// The keys that no seat took.
    pub unused: Vec<&'a Key>,
}

impl<'a> Worn<'a> {
    fn of_key(
        names: &mut Names,
        (seat, fit): (&'a Seat, LegendFit),
        (kit, key): (&'a Kit, &'a Key),
    ) -> Self {
        Self {
            name: names.cap(Some(&kit.id), &key.legend),
            seat,
            from: Some((kit, key)),
            cap: key.cap,
            legend: &key.legend,
            fit,
            style: &key.style,
            form: Arc::clone(&key.form),
            art: key.art.as_ref(),
        }
    }

    /// The colours it prints in, and how each is made: its style's, or its novelty's.
    #[must_use]
    pub fn inks(&self) -> &'a Inks {
        self.art.map_or(&self.style.inks, |art| &art.inks)
    }

    /// Whether it is sculpted for another row than its seat is in.
    #[must_use]
    pub fn has_wrong_row(&self) -> bool {
        self.cap.row() != self.seat.cap.row()
    }
}

/// The placements of a keyset that are on a layout, named as for [`Layout::load`].
#[must_use]
pub fn placements_on<'a>(keyset: &'a Keyset, layout: &LayoutRef) -> Vec<&'a Placement> {
    let named = match layout {
        LayoutRef::Example(_) => None,
        LayoutRef::File(file) => std::fs::canonicalize(file).ok(),
    };
    let is_on = |placement: &&Placement| match (&placement.layout, layout) {
        (PlacementLayout::Example(board), LayoutRef::Example(named)) => board == named,
        (PlacementLayout::File { file, .. }, LayoutRef::File(_)) => {
            let own = std::fs::canonicalize(keyset.folder.join(file)).ok();
            own.is_some() && own == named
        }
        _ => false,
    };
    keyset.placements.iter().filter(is_on).collect()
}

/// Put caps on a layout: from the kits of a placement as it says, or from all kits of the keyset in
/// its order. The same input always gives the same caps.
#[must_use]
pub fn place<'a>(
    keyset: &'a Keyset,
    layout: &'a Layout,
    placement: Option<&'a Placement>,
) -> Placed<'a> {
    give_out(&Offer::new(keyset, placement), layout, placement)
}

/// The same, but seats also take caps whose legends can [stand in](super::stand_in) for theirs. The
/// caps are not all what the layout asks for: [`Worn::fit`] tells.
#[must_use]
pub fn place_with_stand_ins<'a>(
    keyset: &'a Keyset,
    layout: &'a Layout,
    placement: Option<&'a Placement>,
) -> Placed<'a> {
    let offer = Offer {
        has_stand_ins: true,
        ..Offer::new(keyset, placement)
    };
    give_out(&offer, layout, placement)
}

fn give_out<'a>(
    offer: &Offer<'a>,
    layout: &'a Layout,
    placement: Option<&'a Placement>,
) -> Placed<'a> {
    let seats = layout.seats.iter();
    let choices = seats.map(|seat| choices_at(seat.index, offer.choices(seat)));
    let taken = offer.take(&choices.collect::<Vec<_>>());

    let mut names = Names::default();
    let (mut caps, mut missing) = (Vec::new(), Vec::new());
    for (seat, taken) in layout.seats.iter().zip(&taken) {
        let taken = taken.and_then(|taken| Some((offer.fit(seat, taken)?, offer.key(taken)?)));
        if let Some((fit, key)) = taken {
            caps.push(Worn::of_key(&mut names, (seat, fit), key));
            continue;
        }
        let made = placement.and_then(|placement| {
            let style = placement.fill.as_ref()?;
            offer.make(seat, style, &mut names)
        });
        match made {
            Some(Ok(made)) => caps.push(made),
            none => missing.push(Missing {
                seat,
                cap: offer.wanted(seat),
                not_made: none.and_then(Result::err),
            }),
        }
    }
    let taken: HashSet<usize> = taken.into_iter().flatten().collect();
    let kits = offer.kits.iter().enumerate().map(|(rank, kit)| {
        let all = offer.caps.iter().enumerate();
        let unused = all.filter(|(n, offered)| offered.rank == rank && !taken.contains(n));
        Supply {
            kit,
            unused: unused.filter_map(|(_, offered)| offered.key).collect(),
        }
    });
    Placed {
        layout,
        placement,
        caps,
        missing,
        kits: kits.collect(),
    }
}

/// The keys that are left over and could go on the seats without a cap, each with the place of its seat
/// among [`Placed::missing`]. As many of these as possible have one.
#[must_use]
pub fn left_over_for<'a>(keyset: &'a Keyset, placed: &Placed<'a>) -> Vec<(usize, &'a Key)> {
    let mut offer = Offer {
        has_stand_ins: true,
        ..Offer::new(keyset, placed.placement)
    };
    offer.caps.retain(|offered| {
        let mut unused = placed.kits[offered.rank].unused.iter();
        offered
            .key
            .is_some_and(|key| unused.any(|other| std::ptr::eq(*other, key)))
    });
    let seats = placed.missing.iter().enumerate();
    let choices = seats.map(|(place, missing)| choices_at(place, offer.choices(missing.seat)));
    let taken = offer.take(&choices.collect::<Vec<_>>()).into_iter();
    let keys = taken.map(|taken| Some(offer.key(taken?)?.1));
    keys.enumerate()
        .filter_map(|(place, key)| Some((place, key?)))
        .collect()
}

/// The parts of what it costs to put a cap on a seat, the weightiest first: whether it does not fit,
/// if there are stand-ins, and the eight that the [module](self) lists. After the first of these comes
/// whether a stand-in is on a seat whose legend nobody knows, and after the fourth how far it is from
/// the seat's legend. Then come the places of the key and of the seat, and last how much the seat likes
/// it.
const PARTS: usize = 14;

/// Where two of them are that say how a seat fares with a cap.
const WRONG_ROW: usize = 4;
const NOT_AS_DESIGNED: usize = 5;

/// A cap that a seat can have, by its place in the offer.
pub(super) type SeatChoice = Choice<PARTS>;

/// How a seat fares with one of its choices.
pub(super) fn status(choice: &SeatChoice) -> SeatStatus {
    let is = |part: usize| choice.cost.0[part] > 0;
    match () {
        () if is(WRONG_ROW) => SeatStatus::WrongRow,
        () if is(NOT_AS_DESIGNED) => SeatStatus::CouldFit,
        () => SeatStatus::AsDesigned,
    }
}

/// A cap that no kit has: what it is, and its legend.
pub(super) type Added = (CapSpec, String);

/// The caps that seats can choose from.
pub(super) struct Offer<'a> {
    keyset: &'a Keyset,
    /// The first choice first. Those that only `swap` names are at the end.
    kits: Vec<&'a Kit>,
    /// How many of them any seat can take from.
    open: usize,
    /// Legend ids, each with the rank of the kit that its seats try first.
    swap: NameMap<usize>,
    caps: Vec<Offered<'a>>,
    /// Whether seats take legends that can stand in for theirs.
    has_stand_ins: bool,
}

struct Offered<'a> {
    /// The place in the offer of the kit that it is from.
    rank: usize,
    /// Its key there. `None`: it is an [added](Offer::with) one.
    key: Option<&'a Key>,
    cap: CapSpec,
    /// The id of its legend.
    legend: &'a str,
    named: Named<'a>,
    /// The outline of its foot.
    cells: Vec<Rect>,
    /// What its legend prints, see [`printed`].
    prints: Option<Cow<'a, Legend>>,
}

/// What the legends of a seat print in a kit, `None` for nothing, see [`printed`].
type Prints<'a> = Vec<Option<Cow<'a, Legend>>>;

/// How the legend of a cap goes with a seat, and the cost of that among those that the seat accepts.
type Liked = (LegendFit, usize);

impl<'a> Offer<'a> {
    pub(super) fn new(keyset: &'a Keyset, placement: Option<&Placement>) -> Self {
        let mut kits: Vec<usize> = match placement {
            Some(placement) => placement.kits.clone(),
            None => (0..keyset.kits.len()).collect(),
        };
        let open = kits.len();
        let swaps = placement.into_iter().flat_map(|p| p.swap.iter());
        let swap = swaps.map(|(legend, kit)| {
            let known = kits.iter().position(|known| known == kit);
            let rank = known.unwrap_or_else(|| {
                kits.push(*kit);
                kits.len() - 1
            });
            (legend, rank)
        });
        let swap = swap.collect();
        let kits: Vec<&Kit> = kits.into_iter().map(|kit| &keyset.kits[kit]).collect();
        let mut offer = Self {
            keyset,
            caps: Vec::new(),
            open,
            swap,
            kits,
            has_stand_ins: false,
        };
        for (rank, kit) in offer.kits.clone().into_iter().enumerate() {
            for key in &kit.keys {
                offer.add(rank, Some(key), key.cap, &key.legend);
            }
        }
        offer
    }

    /// All kits of a keyset, and after them one more with these caps, which prints as the first does.
    /// Seats take stand-ins.
    pub(super) fn with(keyset: &'a Keyset, added: &'a [Added]) -> Self {
        let mut offer = Self {
            has_stand_ins: true,
            ..Self::new(keyset, None)
        };
        if let (Some(first), false) = (keyset.kits.first(), added.is_empty()) {
            let rank = offer.kits.len();
            offer.kits.push(first);
            offer.open += 1;
            for (cap, legend) in added {
                offer.add(rank, None, *cap, legend);
            }
        }
        offer
    }

    fn add(&mut self, rank: usize, key: Option<&'a Key>, cap: CapSpec, legend: &'a str) {
        self.caps.push(Offered {
            rank,
            key,
            cap,
            legend,
            named: Named::new(legend),
            cells: cap.cells(),
            prints: printed(self.keyset, self.kits[rank], legend),
        });
    }

    /// The place in the offer of the cap that each seat takes, if these are what they can choose
    /// from.
    pub(super) fn take(&self, choices: &[Vec<SeatChoice>]) -> Vec<Option<usize>> {
        // Without a cap, a seat has none that fits either.
        let mut missing = [0; PARTS];
        missing[..2].copy_from_slice(&[isize::from(self.has_stand_ins), 1]);
        assign(choices, self.caps.len(), Cost(missing))
    }

    /// The cap at a place in the offer, and the id of its legend.
    pub(super) fn cap(&self, place: usize) -> (CapSpec, &'a str) {
        let Offered { cap, legend, .. } = self.caps[place];
        (cap, legend)
    }

    /// The kit and the key that the cap at a place is from. An added one has none.
    fn key(&self, place: usize) -> Option<(&'a Kit, &'a Key)> {
        let Offered { rank, key, .. } = self.caps[place];
        key.map(|key| (self.kits[rank], key))
    }

    /// What a seat's legends print in the kit at a place in the offer.
    fn prints(&self, seat: &Seat, rank: usize) -> Prints<'a> {
        let legends = seat.legends.iter();
        let legends = legends.map(|legend| printed(self.keyset, self.kits[rank], legend));
        legends.collect()
    }

    /// How the legend of a cap goes with a seat that wants this and whose legends print that in the
    /// cap's kit. `None` if it does not.
    fn liked(&self, seat: &Seat, wants: &Wants, prints: &Prints, cap: &Offered) -> Option<Liked> {
        // The name itself, then what looks like it, then the same key by another name.
        const WAYS: usize = 3;
        let mut accepted = seat.legends.iter().zip(prints).enumerate();
        let accepted = accepted.find_map(|(place, (id, prints))| {
            let way = match () {
                () if id == cap.legend => 0,
                () if prints.is_some() && *prints == cap.prints => 1,
                () if wants.is_same_key(place, cap.named) => 2,
                () => return None,
            };
            Some((LegendFit::accepted(place), WAYS * place + way))
        });
        if accepted.is_some() || !self.has_stand_ins || cap.cap.row() != seat.cap.row() {
            return accepted;
        }
        Some((LegendFit::CouldFit(wants.stand_in(cap.named)?), 0))
    }

    /// How the legend of the cap at a place goes with a seat.
    fn fit(&self, seat: &Seat, place: usize) -> Option<LegendFit> {
        let cap = &self.caps[place];
        let prints = self.prints(seat, cap.rank);
        let liked = self.liked(seat, &Wants::new(seat), &prints, cap);
        liked.map(|(fit, _)| fit)
    }

    /// The caps that can go on a seat, the best first. That depends on the cap that it is made for
    /// and the legends that it accepts, and not on where it is: [`choices_at`] adds that.
    pub(super) fn choices(&self, seat: &Seat) -> Vec<SeatChoice> {
        let cells = seat.cap.cells();
        let first = seat.legends.iter().find_map(|legend| self.swap.get(legend));
        // By kit: the homing that it would give the seat's cap, and what the seat's legends print.
        let kits = self.kits.iter().enumerate().map(|(rank, kit)| {
            let homing = seat.cap_from(&kit.options).homing();
            (homing, self.prints(seat, rank))
        });
        let kits: Vec<_> = kits.collect();
        let wants = Wants::new(seat);
        let caps = self.caps.iter().enumerate();
        let choices = caps.filter_map(|(item, offered)| {
            let Offered { rank, cap, .. } = *offered;
            if offered.cells != cells {
                return None;
            }
            let (homing, prints) = &kits[rank];
            let (fit, legend) = self.liked(seat, &wants, prints, offered)?;
            // A swap is about the legends that a seat accepts. What else could fit is no better than one
            // of these from another kit, or it would take the cap from the seat that wants it.
            let is_first = first == Some(&rank) && fit.is_accepted();
            let is_not_first = first.is_some() || !fit.is_accepted();
            if rank >= self.open && !is_first {
                return None;
            }
            let is_wrong_row = cap.row() != seat.cap.row();
            let is_unfit = self.has_stand_ins && is_wrong_row;
            let cost = Cost([
                isize::from(is_unfit),
                0,
                isize::from(self.has_stand_ins && seat.is_unknown()),
                isize::from(is_not_first && !is_first),
                isize::from(is_wrong_row),
                isize::from(is_unfit || fit != LegendFit::AsDesigned),
                fit.distance(),
                rank.cast_signed(),
                legend.cast_signed(),
                isize::from(cap.shape() != seat.cap.shape()),
                isize::from(cap.homing() != *homing),
                item.cast_signed(),
                0,
                0,
            ]);
            Some(Choice { item, cost })
        });
        let mut choices: Vec<_> = choices.collect();
        choices.sort_by_key(|choice| choice.cost);
        choices
    }

    /// The cap that a kit would need for a seat. The first kit says what is usual.
    pub(super) fn wanted(&self, seat: &Seat) -> CapSpec {
        let kit = self.kits.first();
        kit.map_or(seat.cap, |kit| seat.cap_from(&kit.options))
    }

    /// Make up a cap for a seat, with its first legend that the first kit can print.
    fn make(
        &self,
        seat: &'a Seat,
        style: &'a Arc<Style>,
        names: &mut Names,
    ) -> Option<Result<Worn<'a>, LegendError>> {
        let kit = self.kits.first()?;
        let context = &self.keyset.context;
        let cap = self.wanted(seat);
        let form = |legend: &String| {
            let legend = find(&kit.legends, legend, kit.profile, context)?;
            let form = legend.for_cap(&cap);
            let mut items = form.items.iter();
            items.try_for_each(|item| item.check(form, context))?;
            Ok(form.clone())
        };
        let mut wrong = None;
        for (place, legend) in seat.legends.iter().enumerate() {
            match form(legend) {
                Ok(form) => {
                    let mut known = self.keyset.keys().map(|(_, key)| &key.form);
                    let known = known.find(|known| ***known == form).cloned();
                    return Some(Ok(Worn {
                        name: names.cap(None, legend),
                        seat,
                        from: None,
                        cap,
                        legend,
                        fit: LegendFit::accepted(place),
                        style,
                        form: known.unwrap_or_else(|| Arc::new(form)),
                        art: None,
                    }));
                }
                Err(error) => wrong = wrong.or(Some(error)),
            }
        }
        wrong.map(Err)
    }
}

/// The choices of the seat at this place in its layout, from those that any seat like it has.
pub(super) fn choices_at(seat: usize, mut choices: Vec<SeatChoice>) -> Vec<SeatChoice> {
    for (place, choice) in choices.iter_mut().enumerate() {
        choice.cost.0[PARTS - 2] = seat.cast_signed();
        // The sum of these is the least if earlier seats have what they like better.
        choice.cost.0[PARTS - 1] = -(seat * place).cast_signed();
    }
    choices
}

/// What a kit prints for a legend, `None` if it is nothing or the kit does not have it. Legends
/// with different ids that print the same, as `Return` and `Enter` do, are the same cap.
fn printed<'a>(keyset: &'a Keyset, kit: &'a Kit, legend: &str) -> Option<Cow<'a, Legend>> {
    let legend = find(&kit.legends, legend, kit.profile, &keyset.context).ok()?;
    (*legend != Legend::default()).then_some(legend)
}
