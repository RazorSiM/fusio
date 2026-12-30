//! The seats of a keyboard that wears the caps: where each is, what it needs and what it has.
//!
//! Places are in units from the layout's origin, x to the right and y down, as in its file.

use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::layout::coverage::{Coverage, SeatReport, SeatStatus};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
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
    pub report: SeatReport,
}

impl Seats {
    /// Those of a placement. `None` if there is something wrong with its layout.
    #[must_use]
    pub fn of(keyset: &Keyset, placement: &Placement) -> Option<Self> {
        let layout = Layout::of(&placement.layout, keyset.rows()).ok()?;
        let coverage = Coverage::new(&place(keyset, &layout, Some(placement)));
        let seats = layout.seats.iter().zip(coverage.seats);
        let seats = seats.map(|(seat, report)| SeatAt {
            area: seat.rect,
            rotation_deg: seat.rotation_deg,
            report,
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

    /// What a seat has to get so that a kit covers it, for every seat that needs the same: all that
    /// are as badly off as this one.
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

    /// The key whose cap it has. `None` if it has none, or one that is made up.
    #[must_use]
    pub fn key(&self, keyset: &Keyset) -> Option<KeyAt> {
        let from = self.report.has.as_ref()?.from.as_ref()?;
        let kit = keyset.kits.iter().position(|kit| kit.id == from.kit)?;
        let mut keys = keyset.kits[kit].keys.iter();
        let key = keys.position(|key| key.index == from.key)?;
        Some(KeyAt { kit, key })
    }
}
