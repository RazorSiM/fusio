//! Cap identity: parsing, naming and resolving a [`CapSpec`].

use std::fmt;
use std::str::FromStr;

use glam::DVec2;
use kurbo::Rect;

use super::design::{LShape, Profile};
use super::params::{ResolvedCap, Solid};
use super::{CapShape, Homing, ProfileId, SculptRow};
use crate::registry::UnknownName;

/// The word that puts an indicator window in a cap.
const WINDOW: &str = "window";

/// The narrowest cap the rules can shape, in units: much below it the top's corners would meet.
const MIN_WIDTH: f64 = 0.75;
const MAX_WIDTH: f64 = 10.0;
/// The shortest one: the homing bumps and windows are placed for a 1u top or a longer one.
const MIN_HEIGHT: f64 = 1.0;
const MAX_HEIGHT: f64 = 3.0;

/// A length in units (1u is the key pitch), held as a whole number of ten-thousandths.
///
/// Sizes are written as short decimals and compared, hashed and sorted as part of a cap's
/// identity. A whole number does all of that exactly, has no NaN, and absorbs the rounding noise of
/// sizes that were added up from others. Its `f64` is the one that the decimal itself parses to, so
/// it also prints as it was written. One step is 2 microns, far finer than any cap.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Units(u32);

impl Units {
    const PER_UNIT: f64 = 10_000.0;

    /// The nearest size to `units`, if it is within `min..=max`.
    fn within(units: f64, min: f64, max: f64) -> Option<Self> {
        let steps = (units * Self::PER_UNIT).round();
        (min * Self::PER_UNIT..=max * Self::PER_UNIT)
            .contains(&steps)
            .then_some(Self(steps as u32))
    }

    fn get(self) -> f64 {
        f64::from(self.0) / Self::PER_UNIT
    }
}

impl fmt::Debug for Units {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}u", self.get())
    }
}

/// Which cap: its profile, row, size, shape, homing and window. Only valid ones can be made.
///
/// As text, `<profile> <row> <width>[x<height>]u [shape] [homing] [window]`:
///
/// ```
/// use fusio_core::profile::spec::CapSpec;
///
/// let caps_lock: CapSpec = "CHE r3 1.75u window stepped".parse()?;
/// assert_eq!(caps_lock.to_string(), "cherry R3 1.75u stepped window");
/// # Ok::<(), fusio_core::profile::spec::SpecError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CapSpec {
    profile: ProfileId,
    row: SculptRow,
    width: Units,
    height: Units,
    shape: CapShape,
    homing: Option<Homing>,
    window: bool,
}

/// Why something is not a cap.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpecError {
    /// The text does not start with a profile, a row and a size.
    #[error(
        "cap '{0}' is incomplete (expected '<profile> <row> <width>[x<height>]u [shape] [homing] \
         [window]')"
    )]
    Incomplete(String),
    /// A word that names no profile, row, or feature of a cap.
    #[error(transparent)]
    UnknownWord(#[from] UnknownName),
    /// A size that is not written as one.
    #[error("bad size '{0}' (expected units such as '1.75u', or width by height such as '1x2u')")]
    BadSize(String),
    /// A second shape, homing or window.
    #[error("'{word}' is one {kind} too many (a cap has at most one)")]
    Repeated { kind: &'static str, word: String },
    /// A size the rules cannot shape.
    #[error("{shape} caps cannot be {size} (allowed: {allowed})")]
    SizeNotAllowed {
        shape: CapShape,
        size: String,
        allowed: String,
    },
    /// An L-shaped Enter spans two rows, and is named by one.
    #[error("{shape} caps are {expected}, not {row}")]
    WrongRow {
        shape: CapShape,
        row: SculptRow,
        expected: SculptRow,
    },
    /// A row that the profile does not have.
    #[error("{profile} caps have no row {row} (allowed: {})", rows(*profile))]
    NoSuchRow { profile: ProfileId, row: SculptRow },
    /// A homing style that the shape has no place for.
    #[error("{shape} caps cannot have a homing {homing} (allowed: {})", homings(*shape))]
    NoHoming { shape: CapShape, homing: Homing },
    /// A window in a shape that has no place for one.
    #[error("{shape} caps cannot have a window (allowed on: {})", windowed())]
    NoWindow { shape: CapShape },
}

impl SpecError {
    /// The stable kebab-case code of this kind of problem, for a [`crate::Diagnostic`].
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Incomplete(_) => "incomplete-cap",
            Self::UnknownWord(_) => "unknown-cap-word",
            Self::BadSize(_) => "bad-cap-size",
            Self::Repeated { .. } => "repeated-cap-word",
            Self::SizeNotAllowed { .. } => "cap-size-not-allowed",
            Self::WrongRow { .. } => "wrong-cap-row",
            Self::NoSuchRow { .. } => "row-not-in-profile",
            Self::NoHoming { .. } => "homing-not-allowed",
            Self::NoWindow { .. } => "window-not-allowed",
        }
    }
}

/// The rows that a profile has, for people.
fn rows(profile: ProfileId) -> String {
    let rows = SculptRow::ALL.iter();
    let rows = rows.filter(|row| profile.profile().row(**row).is_some());
    let names: Vec<_> = rows.map(|row| row.as_str()).collect();
    names.join(", ")
}

/// Whether a shape can carry a homing style. A stepped, L-shaped or relegendable cap has one dish
/// and no homing; a convex top can carry a bump but has no scoop to deepen.
fn takes_homing(shape: CapShape, homing: Homing) -> bool {
    match shape {
        CapShape::Plain => true,
        CapShape::Convex => homing != Homing::Scoop,
        CapShape::Stepped | CapShape::Iso | CapShape::BigEnter | CapShape::Releg => false,
    }
}

/// The homing styles a shape can carry, for people.
fn homings(shape: CapShape) -> String {
    let names: Vec<_> = Homing::ALL
        .iter()
        .filter(|h| takes_homing(shape, **h))
        .map(|h| h.as_str())
        .collect();
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    }
}

/// Whether an indicator window can be cut into a shape. An L-shaped Enter and a relegendable cap
/// have no plain dish with one front wall below it.
fn takes_window(shape: CapShape) -> bool {
    match shape {
        CapShape::Plain | CapShape::Convex | CapShape::Stepped => true,
        CapShape::Iso | CapShape::BigEnter | CapShape::Releg => false,
    }
}

/// The shapes that can have a window, for people.
fn windowed() -> String {
    let names: Vec<_> = CapShape::ALL
        .iter()
        .filter(|s| takes_window(**s))
        .map(|s| s.as_str())
        .collect();
    names.join(", ")
}

/// `1.75u`, or `1x2u` for a cap that is not 1u high.
fn size_text(width: f64, height: f64) -> String {
    if (height - 1.0).abs() < f64::EPSILON {
        format!("{width}u")
    } else {
        format!("{width}x{height}u")
    }
}

impl CapSpec {
    /// The cap with these features, if there is one. `size` is its width and height in units,
    /// rounded to 0.0001u; an L-shaped or stepped cap's is that of its whole foot.
    pub fn new(
        profile: ProfileId,
        row: SculptRow,
        size: [f64; 2],
        shape: CapShape,
        homing: Option<Homing>,
        window: bool,
    ) -> Result<Self, SpecError> {
        let numbers = profile.profile();
        if numbers.row(row).is_none() {
            return Err(SpecError::NoSuchRow { profile, row });
        }
        let [width, height] = checked_size(numbers, shape, size)?;
        if let Some(l) = numbers.l_shape(shape)
            && l.row != row
        {
            return Err(SpecError::WrongRow {
                shape,
                row,
                expected: l.row,
            });
        }
        if let Some(homing) = homing.filter(|h| !takes_homing(shape, *h)) {
            return Err(SpecError::NoHoming { shape, homing });
        }
        if window && !takes_window(shape) {
            return Err(SpecError::NoWindow { shape });
        }
        Ok(Self {
            profile,
            row,
            width,
            height,
            shape,
            homing,
            window,
        })
    }

    #[must_use]
    pub fn profile(&self) -> ProfileId {
        self.profile
    }

    #[must_use]
    pub fn row(&self) -> SculptRow {
        self.row
    }

    /// The width of its foot, in units.
    #[must_use]
    pub fn width(&self) -> f64 {
        self.width.get()
    }

    /// The height of its foot in plan (front to back), in units.
    #[must_use]
    pub fn height(&self) -> f64 {
        self.height.get()
    }

    #[must_use]
    pub fn shape(&self) -> CapShape {
        self.shape
    }

    #[must_use]
    pub fn homing(&self) -> Option<Homing> {
        self.homing
    }

    #[must_use]
    pub fn window(&self) -> bool {
        self.window
    }

    /// Its size as text: `1.75u`, or `1x2u` for a cap that is not 1u high.
    #[must_use]
    pub fn size(&self) -> String {
        size_text(self.width(), self.height())
    }

    /// Everything its mesh is built from.
    #[must_use]
    pub fn resolve(&self) -> ResolvedCap {
        let profile = self.profile.profile();
        let (width, height) = (self.width(), self.height());
        let mut fused = Vec::new();
        let host = match self.shape {
            CapShape::Iso => return profile.l_cap(&profile.iso).into(),
            CapShape::BigEnter => return profile.l_cap(&profile.big_enter).into(),
            CapShape::Releg => return profile.releg(width, height),
            CapShape::Convex => profile.convex(width, height),
            CapShape::Stepped => {
                let [raised, ledge] = profile.stepped(self.row, width, height);
                fused.push(Solid::cap(ledge));
                raised
            }
            CapShape::Plain => {
                let scoop = (self.homing == Some(Homing::Scoop)).then_some(&profile.scoop);
                profile.plain(self.row, width, height, scoop)
            }
        };
        if let Some(bump) = self.homing.and_then(|h| profile.bump(h)) {
            fused.push(Solid::Capsule(bump.on(&host.dish)));
        }
        profile.assemble(host, fused, self.window)
    }

    /// The printed top in plan: what a legend's coordinates span (mm from the middle of the foot,
    /// y to the back).
    #[must_use]
    pub fn top_rect(&self) -> Rect {
        self.resolve().top_rect
    }

    /// The box in plan of the homing bar or nub, if it has one (mm from the middle of the foot, y
    /// to the back). A scoop leaves the top clear.
    #[must_use]
    pub fn homing_mark(&self) -> Option<Rect> {
        let bump = self.profile.profile().bump(self.homing?)?;
        let reach = DVec2::new(bump.half + bump.radius, bump.radius);
        let (min, max) = (bump.at - reach, bump.at + reach);
        Some(Rect::new(min.x, min.y, max.x, max.y))
    }

    /// The outline of its foot with sharp corners, counter-clockwise from the front left (mm from
    /// the middle of its bounding box, y to the back): four corners, or an L's six.
    #[must_use]
    pub fn footprint(&self) -> Vec<DVec2> {
        let profile = self.profile.profile();
        if let Some(shape) = profile.l_shape(self.shape) {
            return profile.l_foot(shape).to_vec();
        }
        let half = profile.foot_half(self.width(), self.height());
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|corner| half * DVec2::from(corner))
            .to_vec()
    }

    /// The rectangles it takes up on a layout's grid: one, or an L's upper and lower row. In units
    /// from the top left corner of its bounding box, y down, as layouts count.
    #[must_use]
    pub fn cells(&self) -> Vec<Rect> {
        let (width, height) = (self.width(), self.height());
        match self.profile.profile().l_shape(self.shape) {
            Some(l) => vec![
                Rect::new(width - l.upper, 0.0, width, 1.0),
                Rect::new(width - l.lower, 1.0, width, 2.0),
            ],
            None => vec![Rect::new(0.0, 0.0, width, height)],
        }
    }
}

/// A size as `Units`, if a cap of this shape can have it.
fn checked_size(
    profile: &Profile,
    shape: CapShape,
    [width, height]: [f64; 2],
) -> Result<[Units; 2], SpecError> {
    let only = profile.l_shape(shape).map(LShape::size);
    let narrowest = match shape {
        // The raised part is a cap of its own.
        CapShape::Stepped => MIN_WIDTH + profile.stepped.step,
        CapShape::Releg => 1.0,
        _ => MIN_WIDTH,
    };
    let tallest = match shape {
        // Further out, a spacebar's arc and a ledge's tilt would run down to the foot.
        CapShape::Convex | CapShape::Stepped => MIN_HEIGHT,
        _ => MAX_HEIGHT,
    };
    let min = only.unwrap_or([narrowest, MIN_HEIGHT]);
    let max = only.unwrap_or([MAX_WIDTH, tallest]);
    match (
        Units::within(width, min[0], max[0]),
        Units::within(height, min[1], max[1]),
    ) {
        (Some(width), Some(height)) => Ok([width, height]),
        _ => Err(SpecError::SizeNotAllowed {
            shape,
            size: size_text(width, height),
            allowed: match only {
                Some([w, h]) => size_text(w, h),
                None => [min, max].map(|[w, h]| size_text(w, h)).join(" to "),
            },
        }),
    }
}

impl fmt::Display for CapSpec {
    /// The canonical text, which parses back to the same cap.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.profile, self.row, self.size())?;
        if self.shape != CapShape::Plain {
            write!(f, " {}", self.shape)?;
        }
        if let Some(homing) = self.homing {
            write!(f, " {homing}")?;
        }
        if self.window {
            write!(f, " {WINDOW}")?;
        }
        Ok(())
    }
}

impl FromStr for CapSpec {
    type Err = SpecError;

    /// Reads the profile, row and size, then the shape, homing and window in any order. Case does
    /// not matter.
    fn from_str(text: &str) -> Result<Self, SpecError> {
        let mut words = text.split_whitespace();
        let (Some(profile), Some(row), Some(size)) = (words.next(), words.next(), words.next())
        else {
            return Err(SpecError::Incomplete(text.to_owned()));
        };
        let (profile, row) = (profile.parse()?, row.parse()?);
        let size = parse_size(size)?;
        let (mut shape, mut homing, mut window) = (None, None, None);
        for word in words {
            if let Ok(found) = word.parse::<CapShape>() {
                set_once(&mut shape, found, "shape", word)?;
            } else if let Ok(found) = word.parse::<Homing>() {
                set_once(&mut homing, found, "homing", word)?;
            } else if word.eq_ignore_ascii_case(WINDOW) {
                set_once(&mut window, (), WINDOW, word)?;
            } else {
                return Err(unknown_feature(word));
            }
        }
        Self::new(
            profile,
            row,
            size,
            shape.unwrap_or_default(),
            homing,
            window.is_some(),
        )
    }
}

fn set_once<T>(
    slot: &mut Option<T>,
    value: T,
    kind: &'static str,
    word: &str,
) -> Result<(), SpecError> {
    if slot.replace(value).is_some() {
        return Err(SpecError::Repeated {
            kind,
            word: word.to_owned(),
        });
    }
    Ok(())
}

fn unknown_feature(word: &str) -> SpecError {
    let shapes = CapShape::ALL.iter().map(|s| s.as_str());
    let homings = Homing::ALL.iter().map(|h| h.as_str());
    SpecError::UnknownWord(UnknownName {
        kind: "cap feature",
        name: word.to_owned(),
        known: shapes.chain(homings).chain([WINDOW]).collect(),
    })
}

/// `1.75u` or `1x2u`, as width and height.
fn parse_size(word: &str) -> Result<[f64; 2], SpecError> {
    // Only plain decimals: `f64` alone would also take "inf", "1e3" and "+1".
    let number = |text: &str| -> Option<f64> {
        let plain = text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        plain.then(|| text.parse().ok()).flatten()
    };
    let parse = || {
        let size = word.strip_suffix(['u', 'U'])?;
        let (width, height) = size.split_once(['x', 'X']).unwrap_or((size, "1"));
        Some([number(width)?, number(height)?])
    };
    parse().ok_or_else(|| SpecError::BadSize(word.to_owned()))
}

/// The widths of rectangular caps in keycap sets, and some in between.
const WIDTHS: [f64; 11] = [1.0, 1.1, 1.25, 1.5, 1.6, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0];

/// The widths of convex spacebars.
const SPACEBARS: [f64; 13] = [
    1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.75, 3.0, 3.5, 5.0, 6.0, 6.25, 7.0,
];

/// Homing caps, windows, and the shapes that come in few sizes.
const SPECIALS: [&str; 13] = [
    "R3 1u scoop",
    "R3 1u bar",
    "R3 1u nub",
    "R2 1.25u bar",
    "R3 1.75u stepped",
    "R3 1.5x2u iso",
    "R2 2.25x2u big-enter",
    "R1 1u releg",
    "R1 1u window",
    "R3 1.75u window",
    "R3 1.75u stepped window",
    "R2 1.5u window",
    "R4 1u window",
];

/// A representative set of a profile's caps, to check a whole profile with: every row at every
/// common width and as a vertical cap if it has one, the spacebars, and every special shape.
#[must_use]
pub fn catalogue(profile: ProfileId) -> Vec<CapSpec> {
    let numbers = profile.profile();
    let mut names = Vec::new();
    for row in SculptRow::ALL {
        let Some(design) = numbers.row(*row) else {
            continue;
        };
        names.extend(WIDTHS.map(|width| format!("{row} {width}u")));
        if design.tall.is_some() {
            names.push(format!("{row} 1x2u"));
        }
    }
    let row = numbers.bottom_row;
    names.extend(SPACEBARS.map(|width| format!("{row} {width}u convex")));
    names.extend(SPECIALS.map(str::to_owned));
    names
        .iter()
        .map(|name| format!("{profile} {name}").parse())
        .collect::<Result<_, _>>()
        .expect("every cap of the catalogue is valid")
}
