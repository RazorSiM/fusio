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
use super::names::Names;
use crate::kit::footprint::{Footprint, each_overlap};
use crate::kit::keyset::PlacementLayout;
use crate::kit::kit::{usual_homing, usual_shape};
use crate::profile::ProfileId;
use crate::profile::spec::{CapSpec, SpecError};
use crate::schema::{self, LayoutFile, LayoutRef, LegendOptions, SeatEntry};
use crate::{Diagnostic, FusioError, JsonPath, ValidationError};

/// How far a keyboard can lean towards the typist, in degrees. A negative one leans away.
pub const TYPING_ANGLES: RangeInclusive<f64> = -45.0..=45.0;
/// How far a seat can be turned, in degrees.
const ROTATIONS: RangeInclusive<f64> = -360.0..=360.0;

/// How far places can be apart that are the same, in units.
const SAME_PLACE: f64 = 1e-6;

/// How far angles can be apart that are the same, in degrees.
const SAME_ANGLE: f64 = 1e-6;

/// A keyboard: its seats, and how it leans. There is only one that has no problems.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub name: String,
    /// How far the plate leans towards the typist, in degrees.
    pub typing_angle_deg: f64,
    /// The example board whose case is under the caps.
    pub case: Option<ExampleBoard>,
    /// In the file's order.
    pub seats: Vec<Seat>,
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
}

impl Layout {
    /// Resolve a layout for caps of a profile, or find everything that is wrong with it. `file`
    /// names it in problems.
    ///
    /// Their codes are `empty-list`, `angle-out-of-range`, `duplicate-seat`, `overlapping-seats`,
    /// `wrong-case-angle`, `seats-off-case` and those of [`SpecError`] for a seat that no cap fits.
    pub fn new(
        layout: &LayoutFile,
        file: &str,
        profile: ProfileId,
    ) -> Result<Self, ValidationError> {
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
        let seats = layout.seats.iter().zip(ids).enumerate();
        let seats: Vec<Seat> = seats
            .filter_map(|(index, (seat, id))| checked.seat(index, seat, id, profile))
            .collect();
        checked.overlaps(&seats);
        if let Some(board) = layout.case {
            checked.case(board, layout);
        }
        checked.problems.into_result(Self {
            name: layout.name.clone(),
            typing_angle_deg: angle,
            case: layout.case,
            seats,
        })
    }

    /// The layout of a keyset's placement.
    pub fn of(layout: &PlacementLayout, profile: ProfileId) -> Result<Self, ValidationError> {
        match layout {
            PlacementLayout::Example(board) => Self::example(*board, profile),
            PlacementLayout::File { file, layout } => Self::new(layout, file, profile),
        }
    }

    /// The layout that a command names: an example, or a file whose path is from the working
    /// folder.
    pub fn load(layout: &LayoutRef, profile: ProfileId) -> Result<Self, FusioError> {
        let file = match layout {
            LayoutRef::Example(board) => return Ok(Self::example(*board, profile)?),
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
            Some(layout) => Ok(Self::new(&layout, file, profile)?),
            None => Err(problems.into()),
        }
    }

    fn example(board: ExampleBoard, profile: ProfileId) -> Result<Self, ValidationError> {
        let name = LayoutRef::Example(board).to_string();
        Self::new(&board.layout(), &name, profile)
    }

    /// The box round its seats.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        let boxes = self.seats.iter().map(|seat| seat.footprint().bounds());
        boxes.reduce(|a, b| a.union(b)).unwrap_or_default()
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
        let homing = cap
            .homing()
            .or_else(|| usual_homing(self.legend(), cap.shape(), options));
        let size = [cap.width(), cap.height()];
        CapSpec::new(cap.profile(), cap.row(), size, cap.shape(), homing, false).unwrap_or(cap)
    }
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
        seat: &SeatEntry,
        id: String,
        profile: ProfileId,
    ) -> Option<Seat> {
        let path = path_of(index);
        self.angle(path.key("rotation_deg"), seat.rotation_deg, &ROTATIONS);
        let legend = seat.accepted_legends.first().map_or("", String::as_str);
        let shape = seat.shape.unwrap_or_else(|| usual_shape(legend));
        let cap = CapSpec::new(
            profile,
            seat.row,
            [seat.w, seat.h],
            shape,
            seat.homing,
            false,
        );
        let cap = match cap {
            Ok(cap) => cap,
            Err(error) => {
                let path = match error {
                    SpecError::WrongRow { .. } => path.key("row"),
                    SpecError::NoHoming { .. } => path.key("homing"),
                    _ => path,
                };
                self.report(path, error.code(), error.to_string());
                return None;
            }
        };
        let rect = Rect::new(seat.x, seat.y, seat.x + seat.w, seat.y + seat.h);
        // With y down, this turns clockwise.
        let turn =
            Affine::rotate_about(seat.rotation_deg.to_radians(), Point::new(seat.rx, seat.ry));
        let middle = rect.center();
        Some(Seat {
            index,
            id,
            cap,
            rect: rect + (turn * middle - middle),
            rotation_deg: seat.rotation_deg,
            legends: seat.accepted_legends.clone(),
        })
    }

    fn overlaps(&mut self, seats: &[Seat]) {
        let footprints: Vec<Footprint> = seats.iter().map(Seat::footprint).collect();
        // By the later seat: those that it lies on.
        let mut overlaps: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        each_overlap(&footprints, |earlier, later| {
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

    /// Check that the layout leans as the board's case does, which is flat on the desk only so, and
    /// that every seat is over one of the board's switches.
    fn case(&mut self, board: ExampleBoard, layout: &LayoutFile) {
        let own = board.layout();
        let (leans, angle) = (own.typing_angle_deg, layout.typing_angle_deg);
        if (leans - angle).abs() > SAME_ANGLE {
            let message = format!("the case of {board} stands at {leans} degrees, not at {angle}");
            let path = JsonPath::root().key("typing_angle_deg");
            self.report(path, "wrong-case-angle", message);
        }
        let switches = own.seats;
        let on_switch = |seat: &SeatEntry| {
            let place = |s: &SeatEntry| [s.x, s.y, s.w, s.h, s.rotation_deg];
            switches.iter().any(|switch| {
                let mut apart = place(switch).into_iter().zip(place(seat));
                apart.all(|(a, b)| (a - b).abs() < SAME_PLACE)
            })
        };
        let seats = layout.seats.iter();
        let mut off = seats.enumerate().filter(|(_, seat)| !on_switch(seat));
        if let Some((first, _)) = off.next() {
            let more = match off.count() {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let message = format!(
                "{} is not over a switch of {board}{more}: its case takes that board's own seats, \
                 from the same origin",
                path_of(first)
            );
            self.report(JsonPath::root().key("case"), "seats-off-case", message);
        }
    }
}
