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
//! [stand in](super::stand_in) for its own. The best way to give them out is then the one that
//!
//! 1. has the most seats with a cap that fits, in the right row, then
//! 2. follows `swap` as above, then
//! 3. has the most caps as designed, then
//! 4. has the fewest seats without any cap, then
//! 5. has the most caps on seats [whose legend nobody knows](Seat::is_unknown), and of these the most
//!    blank ones, which are as designed there. All before is about the others: such a seat only gets
//!    what they do not need. Then it
//! 6. has the closest stand-ins, and
//! 7. goes on as above from the earliest kits, first for the caps as designed.
//!
//! Beside a picture, [`place_with_stand_ins_like`] is for the same question. It leaves as many caps
//! as possible where they are, and then takes those that the picture has nowhere, before it looks
//! for the closest stand-ins.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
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
    give_out(&Offer::new(keyset, placement), layout, placement, None)
}

/// The same, but seats also take caps whose legends can [stand in](super::stand_in) for theirs. The
/// caps are not all what the layout asks for: [`Worn::fit`] tells.
#[must_use]
pub fn place_with_stand_ins<'a>(
    keyset: &'a Keyset,
    layout: &'a Layout,
    placement: Option<&'a Placement>,
) -> Placed<'a> {
    let offer = Offer::with_stand_ins(keyset, placement);
    give_out(&offer, layout, placement, None)
}

/// The same for a keyboard that wears these caps, which are from [`place`](fn@place). As many seats
/// fare as well, as few of them as possible have another cap, and most of these are left over.
#[must_use]
pub fn place_with_stand_ins_like<'a>(keyset: &'a Keyset, shown: &Placed<'a>) -> Placed<'a> {
    let offer = Offer::with_stand_ins(keyset, shown.placement);
    give_out(&offer, shown.layout, shown.placement, Some(shown))
}

/// Give a layout's seats their caps. Those that `shown` has on them stay if they can.
fn give_out<'a>(
    offer: &Offer<'a>,
    layout: &'a Layout,
    placement: Option<&'a Placement>,
    shown: Option<&Placed<'a>>,
) -> Placed<'a> {
    let seats: Vec<&Seat> = layout.seats.iter().collect();
    let shown = shown.into_iter().flat_map(|shown| &shown.caps);
    let shown = shown.filter_map(|worn| Some((std::ptr::from_ref(worn.from?.1), worn.seat.index)));
    let shown: HashMap<*const Key, usize> = shown.collect();
    let choices = seats.iter().map(|seat| {
        let mut choices = choices_at(seat.index, offer.choices(seat));
        offer.stay(seat, &shown, &mut choices);
        choices
    });
    let choices: Vec<_> = choices.collect();
    let taken = offer.take(&seats, &choices);

    let mut names = Names::default();
    let (mut caps, mut missing) = (Vec::new(), Vec::new());
    for ((seat, taken), choices) in layout.seats.iter().zip(&taken).zip(&choices) {
        let taken = taken.and_then(|taken| {
            let mut choices = choices.iter();
            let choice = choices.find(|choice| choice.item == taken)?;
            Some((choice.about, offer.key(taken)?))
        });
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
    let mut offer = Offer::with_stand_ins(keyset, placed.placement);
    offer.caps.retain(|offered| {
        let mut unused = placed.kits[offered.rank].unused.iter();
        offered
            .key
            .is_some_and(|key| unused.any(|other| std::ptr::eq(*other, key)))
    });
    let seats: Vec<&Seat> = placed.missing.iter().map(|missing| missing.seat).collect();
    let choices = seats.iter().enumerate();
    let choices = choices.map(|(place, seat)| choices_at(place, offer.choices(seat)));
    let taken = offer.take(&seats, &choices.collect::<Vec<_>>()).into_iter();
    let keys = taken.map(|taken| Some(offer.key(taken?)?.1));
    keys.enumerate()
        .filter_map(|(place, key)| Some((place, key?)))
        .collect()
}

/// The first parts of what it costs to put a cap on a seat, the weightiest first: what the
/// [module](self) lists until the kits, see [`Offer::weigh`].
const WEIGHED: usize = 8;
/// The place of the part that says how far a stand-in is from what the seat has. Those before it say how
/// the seats fare.
const DISTANCE: usize = 5;
/// All parts. After those come the legend, the shape, the homing, the places of the key and of the seat,
/// and last how much the seat likes it.
const PARTS: usize = WEIGHED + 6;

/// A cap that a seat can have, by its place in the offer, and how its legend goes with the seat.
pub(super) type SeatChoice = Choice<PARTS, LegendFit>;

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

/// A cap on a seat, as far as that is the same for all of its keys.
#[derive(Clone, Copy)]
struct Held {
    fit: LegendFit,
    /// Whether it is sculpted for another row.
    is_wrong_row: bool,
    /// Whether it is from the kit that `swap` names, if that names one for the seat.
    is_swapped: Option<bool>,
    /// The place in the offer of the kit that it is from.
    rank: usize,
}

/// How the legend of a cap goes with a seat.
struct Liked {
    fit: LegendFit,
    /// Whether the seat accepts it, and it does not only stand in.
    is_accepted: bool,
    /// Which one a seat would rather have, of those that go equally well.
    order: usize,
}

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

    /// The same for seats that take stand-ins.
    fn with_stand_ins(keyset: &'a Keyset, placement: Option<&Placement>) -> Self {
        Self {
            has_stand_ins: true,
            ..Self::new(keyset, placement)
        }
    }

    /// All kits of a keyset, and after them one more with these caps, which prints as the first does.
    /// Seats take stand-ins.
    pub(super) fn with(keyset: &'a Keyset, added: &'a [Added]) -> Self {
        let mut offer = Self::with_stand_ins(keyset, None);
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

    /// The place in the offer of the cap that each of these seats takes, if that is what they can
    /// choose from.
    pub(super) fn take(&self, seats: &[&Seat], choices: &[Vec<SeatChoice>]) -> Vec<Option<usize>> {
        assign(choices, self.caps.len(), |place| {
            let mut cost = [0; PARTS];
            cost[..WEIGHED].copy_from_slice(&self.weigh(seats[place], None));
            Cost(cost)
        })
    }

    /// Have a seat keep the key that is `shown` on it, or else take one that is on no seat, if that makes
    /// none fare worse.
    fn stay(&self, seat: &Seat, shown: &HashMap<*const Key, usize>, choices: &mut [SeatChoice]) {
        // Each is more than what all seats of a keyboard can have of the one before: that is a distance.
        const IS_ELSEWHERE: isize = 10_000;
        const STAYS: isize = 100_000_000;
        for choice in choices {
            let key = self
                .key(choice.item)
                .map(|(_, key)| std::ptr::from_ref(key));
            choice.cost.0[DISTANCE] += match key.and_then(|key| shown.get(&key)) {
                Some(own) if *own == seat.index => -STAYS,
                Some(_) => IS_ELSEWHERE,
                None => 0,
            };
        }
    }

    /// How a seat fares with one of its choices.
    pub(super) fn status(&self, seat: &Seat, choice: &SeatChoice) -> SeatStatus {
        let row = self.caps[choice.item].cap.row();
        SeatStatus::of(choice.about, row != seat.cap.row())
    }

    /// The first parts of the cost of a cap on a seat, or of none.
    fn weigh(&self, seat: &Seat, held: Option<Held>) -> [isize; WEIGHED] {
        let is_missing = held.is_none();
        let is_wrong_row = held.is_some_and(|held| held.is_wrong_row);
        let is_own = held.is_some_and(|held| held.fit == LegendFit::AsDesigned);
        let swap = held.and_then(|held| held.is_swapped);
        let rank = held.map_or(0, |held| held.rank.cast_signed());
        if !self.has_stand_ins {
            let is_other = !is_missing && !is_own;
            let parts = [is_missing, swap == Some(false), is_wrong_row, is_other];
            let [missing, swap, row, legend] = parts.map(isize::from);
            return [missing, swap, row, legend, rank, 0, 0, 0];
        }
        let swap = -isize::from(swap == Some(true));
        if seat.is_unknown() {
            // More than all seats of a keyboard.
            const NONE: isize = 10_000;
            let unknown = match held {
                None => NONE,
                Some(_) => isize::from(!is_own),
            };
            return [0, swap, 0, 0, unknown, 0, 0, rank];
        }
        let is_unfit = is_missing || is_wrong_row;
        let is_as_designed = is_own && !is_unfit;
        let distance = match held.map(|held| held.fit) {
            Some(LegendFit::CouldFit(closeness)) => closeness as isize + 1,
            _ => 0,
        };
        let parts = [is_unfit, !is_as_designed, is_missing];
        let [unfit, other, missing] = parts.map(isize::from);
        // A key gives its cap from the first kit to none that only could have it.
        let [own_rank, rank] = if is_as_designed { [rank, 0] } else { [0, rank] };
        [unfit, swap, other, missing, 0, distance, own_rank, rank]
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
        // After all that a seat accepts, however many that are.
        const LAST: usize = 1000;
        let mut accepted = seat.legends.iter().zip(prints).enumerate();
        let accepted = accepted.find_map(|(place, (id, prints))| {
            let way = match () {
                () if id == cap.legend => 0,
                () if prints.is_some() && *prints == cap.prints => 1,
                () if wants.is_same_key(place, cap.named) => 2,
                () => return None,
            };
            Some(Liked {
                fit: wants.listed(place),
                is_accepted: true,
                order: WAYS * place + way,
            })
        });
        if accepted.is_some() || !self.has_stand_ins || cap.cap.row() != seat.cap.row() {
            return accepted;
        }
        Some(Liked {
            fit: wants.fit(cap.named)?,
            is_accepted: false,
            order: LAST,
        })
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
            let Liked {
                fit,
                is_accepted,
                order,
            } = self.liked(seat, &wants, prints, offered)?;
            // A swap is about the legends that a seat accepts, and not about what else could fit.
            let is_first = first == Some(&rank) && is_accepted;
            if rank >= self.open && !is_first {
                return None;
            }
            let is_wrong_row = cap.row() != seat.cap.row();
            // Who does not know what belongs there does not know that this would, but for its row.
            if self.has_stand_ins && is_wrong_row && seat.is_unknown() {
                return None;
            }
            let held = Held {
                fit,
                is_wrong_row,
                is_swapped: first.map(|_| is_first),
                rank,
            };
            let mut cost = [0; PARTS];
            cost[..WEIGHED].copy_from_slice(&self.weigh(seat, Some(held)));
            cost[WEIGHED..PARTS - 2].copy_from_slice(&[
                order.cast_signed(),
                isize::from(cap.shape() != seat.cap.shape()),
                isize::from(cap.homing() != *homing),
                item.cast_signed(),
            ]);
            Some(Choice {
                item,
                cost: Cost(cost),
                about: fit,
            })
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
        let wants = Wants::new(seat);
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
                        fit: wants.listed(place),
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
