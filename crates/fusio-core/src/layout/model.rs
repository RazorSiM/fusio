//! A keyboard layout with every seat resolved: which cap belongs there, and where it lies.
//!
//! Places are in units of 19.05 mm, x to the right and y down (to the typist), as in the file.
//! [`super::stand`] takes them to millimetres.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::Path;

use kurbo::{Affine, Point, Rect};

use super::ExampleBoard;
use super::body::{self, ANGLES, Body, Design, Obstacle, Plan};
use super::names::Names;
use crate::colour::HexColour;
use crate::kit::footprint::{Footprint, Spare, each_overlap};
use crate::kit::iso::{ResolvedLocale, iso_seat};
use crate::kit::keyset::{Placement, PlacementLayout};
use crate::kit::kit::{usual_homing, usual_shape};
use crate::profile::bottom_row::{self, Place, Rows};
use crate::profile::spec::{CapSpec, SpecError};
use crate::profile::{CapShape, ProfileId, SculptRow};
use crate::schema::{self, CaseEntry, LayoutFile, LayoutRef, LegendOptions, SeatEntry};
use crate::{Diagnostic, FusioError, JsonPath, ValidationError};

/// How far a keyboard can lean towards the typist, in degrees. A negative one leans away.
pub const TYPING_ANGLES: RangeInclusive<f64> = -45.0..=45.0;
/// How far a seat can be turned, in degrees.
const ROTATIONS: RangeInclusive<f64> = -360.0..=360.0;

/// The legend of a seat whose key has none that anybody knows. An import gives it to a key for the volume,
/// and to a knob.
const UNKNOWN: &str = "Blank";

/// A keyboard: its seats, and how it leans. There is only one that has no problems.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub name: String,
    /// How far the plate leans towards the typist, in degrees.
    pub typing_angle_deg: f64,
    /// The case round the keys. There is none if the file wants none, or if it says nothing and
    /// something is [in the way](body::obstacle). Then the caps are over the desk by themselves.
    pub case: Option<Case>,
    /// In the file's order.
    pub seats: Vec<Seat>,
}

/// What is known of a keyboard's case before it is made. [`Layout::body`] makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Case {
    pub colour: HexColour,
    /// Whether the file asks for it. Otherwise it is there because every layout has one that can.
    pub asked_for: bool,
    /// Whether each half of the keyboard has one of its own.
    pub split: bool,
}

impl Case {
    fn design(self) -> Design {
        Design {
            colour: self.colour,
            ..Design::default()
        }
    }
}

/// A switch position, and the cap that belongs there.
#[derive(Debug, Clone, PartialEq)]
pub struct Seat {
    /// Its place in the file's `seats`.
    pub index: usize,
    /// Its name in reports, which no other seat has: the file's, else its first legend with a
    /// number if there are several, `Shift.2`.
    pub id: String,
    /// The cap it is made for. It has a homing only if the file says so.
    pub cap: CapSpec,
    /// The box round its footprint before it is turned.
    pub rect: Rect,
    /// How far it is turned about the middle of that box, in degrees clockwise from above.
    pub rotation_deg: f64,
    /// The ids of the legends it accepts, the first choice first. There is at least one.
    pub legends: Vec<String>,
    /// True when localization moved a normally-homed legend (`F`/`J`) onto a non-index seat so
    /// [`Self::cap_from`] does not infer homing on it.
    pub suppress_homing: bool,
}

impl Layout {
    /// Resolve a layout for a keyset's caps, or for the usual ones of a profile, or find everything
    /// that is wrong with it. `file` names it in problems.
    ///
    /// Their codes are `empty-list`, `angle-out-of-range`, `duplicate-seat`, `overlapping-seats`,
    /// `wrong-case-angle`, `halves-too-close` and those of [`SpecError`] for a seat that no cap
    /// fits.
    pub fn new(
        layout: &LayoutFile,
        file: &str,
        rows: impl Into<Rows>,
    ) -> Result<Self, ValidationError> {
        let caps = rows.into();
        let mut checked = Checked {
            file,
            problems: ValidationError::new(),
        };
        let root = JsonPath::root();
        let angle = layout.typing_angle_deg;
        checked.angle(root.key("typing_angle_deg"), angle, &TYPING_ANGLES);
        if layout.seats.is_empty() {
            let message = "a layout has at least one seat";
            checked.report(root.key("seats"), "empty-list", message);
        }
        let ids = checked.ids(&layout.seats);
        let rows = bottom_row::on_seats(caps, &places(&layout.seats));
        let seats = layout.seats.iter().zip(rows).zip(ids).enumerate();
        let seats: Vec<Seat> = seats
            .filter_map(|(index, (seat, id))| checked.seat(index, seat, id, caps.profile))
            .collect();
        checked.overlaps(&seats);
        let mut resolved = Self {
            name: layout.name.clone(),
            typing_angle_deg: angle,
            case: None,
            seats,
        };
        checked.case(layout.case, &mut resolved);
        checked.problems.into_result(resolved)
    }

    /// The layout of a keyset's placement.
    pub fn of(layout: &PlacementLayout, rows: impl Into<Rows>) -> Result<Self, ValidationError> {
        match layout {
            PlacementLayout::Example(board) => Self::example(*board, rows),
            PlacementLayout::File { file, layout } => Self::new(layout, file, rows),
        }
    }

    /// The layout of a placement with any placement-level locale and case colour override applied.
    pub fn for_placement(
        placement: &Placement,
        rows: impl Into<Rows>,
    ) -> Result<Self, ValidationError> {
        let mut layout = Self::of(&placement.layout, rows)?;
        if let Some(locale) = &placement.locale {
            layout = layout.with_locale(locale);
        }
        if let (Some(case), Some(colour)) = (&mut layout.case, &placement.case) {
            case.colour = colour.hex;
        }
        Ok(layout)
    }

    /// Remap physical ISO seats to the legends of an ISO national layout.
    ///
    /// Expects an unlocalized US-ISO layout. Only 1u plain seats matching the canonical physical ISO
    /// seat's sculpt row (or all-R3 flat layouts) are remapped; non-conflicting secondary
    /// `accepted_legends` are preserved (except `"\\"` on `"ISO \\"`), physical index-finger homing
    /// on `"F"`/`"J"` is preserved when those seats are remapped, all seat IDs are regenerated
    /// without collisions, and the title suffix is guarded against double-appending.
    #[must_use]
    pub fn with_locale(mut self, locale: &ResolvedLocale) -> Self {
        let is_flat_layout = self.seats.len() > 1
            && self.seats.iter().all(|s| s.cap.row() == SculptRow::R3)
            && self
                .seats
                .iter()
                .any(|s| matches!(s.legend(), "1" | "Q" | "Z"));
        let mut remapped_seats = vec![false; self.seats.len()];
        let mut any_remapped = false;

        for (seat, was_remapped) in self.seats.iter_mut().zip(&mut remapped_seats) {
            let primary = seat.legends.first().cloned().unwrap_or_default();
            let Some(iso) = iso_seat(&primary) else {
                continue;
            };
            let size_matches = (seat.cap.width() - iso.width).abs() <= 1e-3
                && (seat.cap.height() - 1.0).abs() <= 1e-3
                && seat.cap.shape() == CapShape::Plain;
            let row_matches = seat.cap.row() == iso.row || is_flat_layout;
            if !size_matches || !row_matches {
                continue;
            }
            let Some(mapped) = locale.legend_for(&primary) else {
                continue;
            };

            *was_remapped = true;
            any_remapped = true;

            let mut legends = vec![mapped.to_owned()];
            for alt in seat.legends.iter().skip(1) {
                if alt == mapped || (primary == "ISO \\" && alt == "\\") {
                    continue;
                }
                legends.push(alt.clone());
            }
            seat.legends = legends;

            // Preserve physical home-row homing when F/J seats are remapped to another letter, and
            // explicitly suppress inferred homing when a non-F/J seat is remapped to F/J (including
            // R3-to-R3 remaps and flat all-R3 layouts).
            if matches!(primary.as_str(), "F" | "J")
                && seat.cap.homing().is_none()
                && !matches!(mapped, "F" | "J")
            {
                let cap = seat.cap;
                let homing = usual_homing(
                    cap.profile(),
                    &primary,
                    cap.shape(),
                    &LegendOptions::default(),
                );
                seat.cap = CapSpec::new(
                    cap.profile(),
                    cap.row(),
                    [cap.width(), cap.height()],
                    cap.shape(),
                    homing,
                    false,
                )
                .unwrap_or(cap);
            } else if !matches!(primary.as_str(), "F" | "J")
                && seat.cap.homing().is_none()
                && matches!(mapped, "F" | "J")
            {
                seat.suppress_homing = true;
            }
        }

        // Regenerate seat IDs cleanly across all seats so remapped seats can never collide with
        // existing (including disambiguated `.2`) seat IDs.
        let mut names = Names::default();
        for (seat, &was_remapped) in self.seats.iter_mut().zip(&remapped_seats) {
            if !was_remapped {
                seat.id = names.unique(&seat.id);
            }
        }
        for (seat, &was_remapped) in self.seats.iter_mut().zip(&remapped_seats) {
            if was_remapped {
                let base = seat.legend().to_owned();
                seat.id = names.unique(&base);
            }
        }

        if any_remapped && !locale.name.is_empty() {
            let suffix = format!(" ({})", locale.name);
            if !self.name.ends_with(&suffix) {
                self.name.push_str(&suffix);
            }
        }
        self
    }

    /// The layout that a command names: an example, or a file whose path is from the working
    /// folder.
    pub fn load(layout: &LayoutRef, rows: impl Into<Rows>) -> Result<Self, FusioError> {
        let file = match layout {
            LayoutRef::Example(board) => return Ok(Self::example(*board, rows)?),
            LayoutRef::File(file) => file,
        };
        let text = fs::read_to_string(file).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => {
                let message = "there is no such file";
                Diagnostic::new(file, "", "missing-file", message).into()
            }
            io::ErrorKind::InvalidData => {
                Diagnostic::new(file, "", "not-json", "it is not UTF-8 text").into()
            }
            _ => FusioError::io(Path::new(file), error),
        })?;
        let mut problems = ValidationError::new();
        match schema::read(&text, file, &mut problems) {
            Some(layout) => Ok(Self::new(&layout, file, rows)?),
            None => Err(problems.into()),
        }
    }

    fn example(board: ExampleBoard, rows: impl Into<Rows>) -> Result<Self, ValidationError> {
        let name = LayoutRef::Example(board).to_string();
        Self::new(&board.layout(), &name, rows)
    }

    /// Its case as a solid, in the [plate's frame](super::stand). This takes some milliseconds, so
    /// make it once.
    #[must_use]
    pub fn body(&self) -> Option<Body> {
        Body::new(self, &self.case?.design())
    }

    /// Its case from straight above, in the [plate's frame](super::stand): a plan for each piece.
    #[must_use]
    pub fn plan(&self) -> Option<Vec<Plan>> {
        Plan::new(self, &self.case?.design())
    }

    /// The box round its seats.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        let boxes = self.seats.iter().map(|seat| seat.footprint().bounds());
        boxes.reduce(|a, b| a.union(b)).unwrap_or_default()
    }

    /// Whether this layout has physical ISO seats (ISO Enter, `ISO #`, or `ISO \`).
    #[must_use]
    pub fn is_iso(&self) -> bool {
        self.seats
            .iter()
            .any(|s| s.cap.shape() == CapShape::Iso || matches!(s.legend(), "ISO #" | "ISO \\"))
    }
}

impl Seat {
    /// Its place in the layout's file, `seats[12]`.
    #[must_use]
    pub fn path(&self) -> JsonPath {
        path_of(self.index)
    }

    /// Its first choice of a legend.
    #[must_use]
    pub fn legend(&self) -> &str {
        self.legends.first().map_or("", String::as_str)
    }

    /// Whether nobody knows the legend of its key. Somebody who writes a layout can also mean a blank cap
    /// by it. There is no telling these two apart, so other keys go before it.
    #[must_use]
    pub fn is_unknown(&self) -> bool {
        self.legend() == UNKNOWN
    }

    /// What it covers of the keyboard.
    #[must_use]
    pub fn footprint(&self) -> Footprint {
        let middle = self.rect.center();
        Footprint::new(&self.cap, self.rect.origin(), self.rotation_deg, middle)
    }

    /// The very cap it wants from a kit that prints with these options: if the file says nothing
    /// about its homing, that is what the kit usually gives such a key.
    #[must_use]
    pub fn cap_from(&self, options: &LegendOptions) -> CapSpec {
        let cap = self.cap;
        let homing = cap.homing().or_else(|| {
            if self.suppress_homing
                || (matches!(self.legend(), "F" | "J") && cap.row() != SculptRow::R3)
            {
                None
            } else {
                usual_homing(cap.profile(), self.legend(), cap.shape(), options)
            }
        });
        let size = [cap.width(), cap.height()];
        CapSpec::new(cap.profile(), cap.row(), size, cap.shape(), homing, false).unwrap_or(cap)
    }
}

/// Where a seat is, and the row that the file gives it.
fn place(seat: &SeatEntry) -> Place {
    Place {
        rect: Rect::new(seat.x, seat.y, seat.x + seat.w, seat.y + seat.h),
        // With y down, this turns clockwise.
        turn: Affine::rotate_about(seat.rotation_deg.to_radians(), Point::new(seat.rx, seat.ry)),
        row: seat.row,
    }
}

fn places(seats: &[SeatEntry]) -> Vec<Place> {
    seats.iter().map(place).collect()
}

fn path_of(seat: usize) -> JsonPath {
    JsonPath::root().key("seats").index(seat)
}

/// The problems of a file, as they are found.
struct Checked<'a> {
    file: &'a str,
    problems: ValidationError,
}

impl Checked<'_> {
    fn report(&mut self, path: JsonPath, code: &'static str, message: impl Into<String>) {
        self.problems
            .push(Diagnostic::new(self.file, path, code, message));
    }

    fn angle(&mut self, path: JsonPath, angle: f64, range: &RangeInclusive<f64>) {
        if !range.contains(&angle) {
            let (least, most) = (range.start(), range.end());
            let message = format!("{angle} is not an angle from {least} to {most} degrees");
            self.report(path, "angle-out-of-range", message);
        }
    }

    /// Each seat's own name. Those that the file gives go first.
    fn ids(&mut self, seats: &[SeatEntry]) -> Vec<String> {
        let mut given: HashSet<&str> = HashSet::new();
        let mut names = Names::default();
        for (index, seat) in seats.iter().enumerate() {
            let Some(id) = &seat.id else { continue };
            if given.insert(id) {
                names.unique(id);
            } else {
                let message = format!("the seat '{id}' is there twice");
                self.report(path_of(index).key("id"), "duplicate-seat", message);
            }
        }
        let own = |seat: &SeatEntry| {
            let legend = seat.accepted_legends.first().map_or("", String::as_str);
            let id = seat.id.clone();
            id.unwrap_or_else(|| names.unique(legend))
        };
        seats.iter().map(own).collect()
    }

    /// A seat, `None` if no cap fits it.
    fn seat(
        &mut self,
        index: usize,
        (seat, row): (&SeatEntry, SculptRow),
        id: String,
        profile: ProfileId,
    ) -> Option<Seat> {
        let path = path_of(index);
        self.angle(path.key("rotation_deg"), seat.rotation_deg, &ROTATIONS);
        let legend = seat.accepted_legends.first().map_or("", String::as_str);
        let shape = seat.shape.unwrap_or_else(|| usual_shape(legend));
        // An L-shaped Enter has one row, wherever it is.
        let is_l = profile.profile().l_shape(shape).is_some();
        let row = if is_l { seat.row } else { row };
        let cap = CapSpec::new(profile, row, [seat.w, seat.h], shape, seat.homing, false);
        let cap = match cap {
            Ok(cap) => cap,
            Err(error) => {
                let path = match error {
                    SpecError::WrongRow { .. } | SpecError::NoSuchRow { .. } => path.key("row"),
                    SpecError::NoHoming { .. } => path.key("homing"),
                    _ => path,
                };
                self.report(path, error.code(), error.to_string());
                return None;
            }
        };
        let Place { rect, turn, .. } = place(seat);
        let middle = rect.center();
        Some(Seat {
            index,
            id,
            cap,
            rect: rect + (turn * middle - middle),
            rotation_deg: seat.rotation_deg,
            legends: seat.accepted_legends.clone(),
            suppress_homing: false,
        })
    }

    fn overlaps(&mut self, seats: &[Seat]) {
        let footprints: Vec<Footprint> = seats.iter().map(Seat::footprint).collect();
        // By the later seat: those that it lies on.
        let mut overlaps: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        each_overlap(&footprints, Spare::ON_KEYBOARD, |earlier, later| {
            overlaps.entry(later).or_default().push(earlier);
        });
        for (later, mut others) in overlaps {
            others.sort_unstable();
            let (seat, other) = (&seats[later], &seats[others[0]]);
            let more = match others.len() - 1 {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let message = format!(
                "'{}' lies on '{}' ({}){more}",
                seat.id,
                other.id,
                other.path()
            );
            self.report(seat.path(), "overlapping-seats", message);
        }
    }

    /// Give a layout the case that its file wants. If the file asks for one that cannot be made,
    /// that is a problem. If it says nothing, the layout just has none.
    fn case(&mut self, entry: Option<CaseEntry>, layout: &mut Layout) {
        let options = match entry {
            Some(CaseEntry::None) => return,
            Some(CaseEntry::Made(options)) => Some(options),
            None => None,
        };
        let design = Design::default();
        let split = options.is_some_and(|case| case.split);
        let obstacles = body::obstacles(layout, split, &design);
        if obstacles.is_empty() {
            let colour = options.and_then(|case| case.colour);
            layout.case = Some(Case {
                colour: colour.unwrap_or(design.colour),
                asked_for: options.is_some(),
                split,
            });
        }
        let angle = layout.typing_angle_deg;
        for obstacle in obstacles {
            match obstacle {
                // One that no keyboard can have is a problem already.
                Obstacle::Angle if options.is_some() && TYPING_ANGLES.contains(&angle) => {
                    let (least, most) = (ANGLES.start(), ANGLES.end());
                    let message = format!(
                        "a case leans from {least} to {most} degrees, not by {angle}: change the \
                         angle, or leave out `case`"
                    );
                    let path = JsonPath::root().key("typing_angle_deg");
                    self.report(path, "wrong-case-angle", message);
                }
                Obstacle::HalvesTooClose(by) => {
                    let message = match by {
                        Some(by) => format!(
                            "there is no room for a case round each half: move them apart by \
                             another {by}u"
                        ),
                        None => {
                            "there are no two halves: no gap near the middle parts the keys".into()
                        }
                    };
                    let path = JsonPath::root().key("case").key("split");
                    self.report(path, "halves-too-close", message);
                }
                // That there are no seats has its own code.
                Obstacle::Angle | Obstacle::NoKeys => {}
            }
        }
    }
}
