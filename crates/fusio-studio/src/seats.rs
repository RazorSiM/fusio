//! The seats of a keyboard that wears the caps: where each is, what it needs and what it has.
//!
//! How a seat fares is what `fusio coverage` says about it: what the kits could do at best. Pictures only
//! take the legends that a layout accepts, so a seat can have another cap there, or none.
//!
//! Places are in units from the layout's origin, x to the right and y down, as in its file.

use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::layout::coverage::{Coverage, SeatReport, SeatStatus, WornCap};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{Placed, Worn, place, place_with_stand_ins_like};
use kurbo::{Affine, Point, Rect};

use crate::compiled::MissingCap;
use crate::spatial::{KeyAt, outline_of};

/// All seats of a keyboard, in its layout's order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seats(pub Vec<SeatAt>);

/// One of them.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatAt {
    /// The box round it before it is turned about its middle.
    pub area: Rect,
    pub rotation_deg: f64,
    /// How the kits fit it.
    pub report: SeatReport,
    /// The cap that it has in pictures.
    pub shown: Option<WornCap>,
}

/// How the kits of a keyset fit a keyboard that wears these caps of theirs in pictures.
#[must_use]
pub fn fit(keyset: &Keyset, shown: &Placed) -> Coverage {
    Coverage::new(&place_with_stand_ins_like(keyset, shown))
}

impl Seats {
    /// Those of a placement. `None` if there is something wrong with its layout.
    #[must_use]
    pub fn of(keyset: &Keyset, placement: &Placement) -> Option<Self> {
        let layout = Layout::for_placement(placement, keyset.rows()).ok()?;
        let placed = place(keyset, &layout, Some(placement));
        let shown = Coverage::new(&placed).seats.into_iter();
        let reports = fit(keyset, &placed).seats.into_iter();
        let seats = layout.seats.iter().zip(reports.zip(shown));
        let seats = seats.map(|(seat, (report, shown))| SeatAt {
            area: seat.rect,
            rotation_deg: seat.rotation_deg,
            report,
            shown: shown.has,
        });
        Some(Self(seats.collect()))
    }

    /// The seat at a place, by the outline of its cap.
    #[must_use]
    pub fn at(&self, place: Point) -> Option<usize> {
        self.0.iter().position(|seat| {
            let turn = Affine::rotate_about(seat.rotation_deg.to_radians(), seat.area.center());
            let place = turn.inverse() * place - seat.area.origin().to_vec2();
            let mut cells = seat.report.needs.cells().into_iter();
            cells.any(|cell| cell.contains(place))
        })
    }

    /// Whether the cap that could go on a seat is on none in pictures.
    #[must_use]
    pub fn is_left_over(&self, seat: usize) -> bool {
        let own = self.0.get(seat).and_then(|own| own.report.has.as_ref());
        let Some(from) = own.and_then(|has| has.from.as_ref()) else {
            return false;
        };
        let mut shown = self.0.iter().filter_map(|seat| seat.shown.as_ref());
        !shown.any(|shown| shown.from.as_ref() == Some(from))
    }

    /// The cap that pictures have on a seat as soon as the layout accepts its legend. These have to be
    /// the seats of this placement. `None` if they have it already, or would not even then: a `swap` can
    /// say so.
    #[must_use]
    pub fn to_put(&self, keyset: &Keyset, placement: &Placement, seat: usize) -> Option<&WornCap> {
        let own = self.0.get(seat).filter(|own| !own.is_shown())?;
        let cap = own.report.has.as_ref()?;
        let is_accepted = own.report.accepts.contains(&cap.legend);
        if own.status() != SeatStatus::CouldFit || is_accepted {
            return None;
        }
        let mut layout = Layout::for_placement(placement, keyset.rows()).ok()?;
        let accepted = &mut layout.seats.get_mut(seat)?.legends;
        accepted.push(cap.legend.clone());
        let placed = place(keyset, &layout, Some(placement));
        let mut worn = placed.caps.iter().filter(|worn| worn.seat.index == seat);
        let is_there = |worn: &Worn| worn.legend == cap.legend && !worn.has_wrong_row();
        worn.any(|worn| worn.from.is_some() && is_there(worn))
            .then_some(cap)
    }

    /// The cap that a seat was designed with, for every seat that needs the same: all that are as
    /// badly off as this one.
    #[must_use]
    pub fn wanted(&self, seat: usize) -> Option<MissingCap> {
        let own = &self.0.get(seat)?.report;
        let legend = |report: &SeatReport| report.accepts.first().cloned().unwrap_or_default();
        let same = self.0.iter().map(|seat| &seat.report).filter(|other| {
            other.status == own.status && other.needs == own.needs && legend(other) == legend(own)
        });
        let seats: Vec<String> = same.map(|report| report.seat.clone()).collect();
        Some(MissingCap {
            cap: own.needs,
            legend: legend(own),
            count: seats.len(),
            seats,
        })
    }
}

impl SeatAt {
    /// The corners of its cap's foot, going round it.
    #[must_use]
    pub fn outline(&self) -> Vec<Point> {
        outline_of(&self.report.needs, self.area, self.rotation_deg)
    }

    #[must_use]
    pub fn status(&self) -> SeatStatus {
        self.report.status
    }

    /// Whether pictures show it as it is told, and not with another cap or without one.
    #[must_use]
    pub fn is_shown(&self) -> bool {
        self.report.has == self.shown
    }

    /// Whether it is as the keyboard was designed, and in pictures too. There is nothing to do then.
    #[must_use]
    pub fn is_right(&self) -> bool {
        self.status() == SeatStatus::AsDesigned && self.is_shown()
    }

    /// The key whose cap it has in pictures. `None` if it has none, or one that is made up.
    #[must_use]
    pub fn key(&self, keyset: &Keyset) -> Option<KeyAt> {
        let from = self.shown.as_ref()?.from.as_ref()?;
        let kit = keyset.kits.iter().position(|kit| kit.id == from.kit)?;
        let mut keys = keyset.kits[kit].keys.iter();
        let key = keys.position(|key| key.index == from.key)?;
        Some(KeyAt { kit, key })
    }
}
