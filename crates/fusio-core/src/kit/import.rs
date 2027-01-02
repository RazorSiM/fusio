//! What every import has to find out about keys, whatever it reads them from.
//!
//! A keyboard's file says where its keys are, but seldom their sculpt rows. [`layout`] makes a
//! layout of such keys, if their legends are known already. [`kle`](super::kle) reads the legends
//! from labels first. Both go through the same steps, so the same keys are the same seats. What was
//! guessed or left out is a [`Note`].
//!
//! - `labels`: labels as standard legends, and sublegends as a script.
//! - `place`: sculpt rows and the legends that depend on where a key is.

pub(crate) mod labels;
mod place;

use std::collections::BTreeMap;

use kurbo::{Affine, Point, Rect};
use serde::Serialize;

use self::labels::Printed;
use super::footprint::{Footprint, Spare, each_overlap};
use super::kit::{usual_homing, usual_shape};
use crate::profile::bottom_row::{self, Place};
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, Homing, ProfileId, SculptRow};
use crate::schema::{LayoutFile, LegendOptions, SchemaVersion, SeatEntry};
use crate::{Diagnostic, JsonPath, ValidationError};

/// Something that an import guessed or left out.
///
/// | Code | What |
/// | --- | --- |
/// | `decal`, `ghost-key` | It is no key, and is left out. |
/// | `guessed-step` | A stepped key without its raised part has the usual one. |
/// | `rows-inferred` | The sculpt rows are from where the keys are. |
/// | `other-profile` | `p` names a profile that Fusio does not have. |
/// | `literal-label` | The labels are no standard legend, and are the key's own text. |
/// | `label-dropped` | A label that the key's legend does not print. |
/// | `script-dropped` | Sublegends that are not in one script. |
/// | `no-label` | The key has no label, and prints nothing. |
/// | `legend-by-place` | Keys whose legends are not known: they go by where they are, and most are blank. |
/// | `guessed-space` | A short key without a label is taken to be a spacebar. |
/// | `homing-dropped` | A homing key whose cap cannot have a homing feature. |
/// | `unknown-colour` | A colour that is not `#rrggbb`. |
/// | `overlapping-keys` | Two keys lie on each other, which a keyset does not allow. |
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// The key or the seat in the written file, by its place there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<usize>,
    /// Where it is: a JSON path into the KLE file, such as `[2][5]`, or to the seat in the written
    /// file if the keys are from [`layout`], such as `seats[12]`. Empty for the whole file.
    pub path: String,
    /// A stable kebab-case code.
    pub code: &'static str,
    /// What was done, for people.
    pub message: String,
}

impl Note {
    pub(crate) fn new(
        key: Option<usize>,
        path: impl Into<String>,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            key,
            path: path.into(),
            code,
            message: message.into(),
        }
    }
}

/// Keys as a layout.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutImport {
    pub layout: LayoutFile,
    pub notes: Vec<Note>,
}

// ----------------------------------------------------------------- keys whose legends are known

/// A key of a keyboard: where it is, and its legend if that is known.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedKey {
    /// The box round it before it is turned, in units (y down).
    pub rect: Rect,
    /// How far it is turned about `pivot`, in degrees clockwise from above.
    pub rotation_deg: f64,
    pub pivot: Point,
    /// The outline of its cap: `Plain`, also for a spacebar, or an L such as `Iso`, whose box is
    /// 1.5 x 2 units.
    pub shape: CapShape,
    /// The id of its standard legend. `None`: its form and where it is say whether it is a Space, an
    /// Enter, a 2u Backspace or one of a numpad's tall keys, and otherwise it is a Blank.
    pub legend: Option<String>,
}

impl PlacedKey {
    /// A plain key that is not turned.
    #[must_use]
    pub fn new(rect: Rect, legend: Option<&str>) -> Self {
        Self {
            rect,
            rotation_deg: 0.0,
            pivot: Point::ZERO,
            shape: CapShape::Plain,
            legend: legend.map(str::to_owned),
        }
    }
}

/// Keys as the seats of a keyboard that leans towards the typist by this angle, in their order.
/// `file` is where they are from, for problems.
///
/// Legends go by the key's place where that says more: a digit on a numpad is the numpad's. They are
/// what a key does, which is not always what is printed on it, so modifiers right of the spacebar
/// [accept each other](accepted_right_of_space), and Lower and Raise accept what an Fn does there.
///
/// A problem is a key that no cap fits, with the codes of
/// [`SpecError`](crate::profile::spec::SpecError).
///
/// ```
/// use fusio_core::kit::import::{self, PlacedKey};
/// use kurbo::Rect;
///
/// let key = |x: f64, y: f64, w: f64, legend| PlacedKey::new(Rect::new(x, y, x + w, y + 1.0), legend);
/// let keys = [
///     key(0.0, 0.0, 1.0, Some("Q")),
///     key(0.0, 1.0, 1.0, Some("A")),
///     key(0.0, 2.0, 1.0, Some("Z")),
///     key(0.0, 3.0, 6.25, None),
///     key(6.25, 3.0, 1.25, Some("Fn")),
/// ];
/// let import = import::layout(&keys, "board.json", "Board", 6.0)?;
/// let seats = &import.layout.seats;
/// assert_eq!(seats[3].accepted_legends, ["Space"]);
/// assert_eq!(seats[4].accepted_legends, ["Fn", "Alt", "Win", "Menu", "Ctrl"]);
/// # Ok::<(), fusio_core::ValidationError>(())
/// ```
pub fn layout(
    keys: &[PlacedKey],
    file: &str,
    name: &str,
    typing_angle_deg: f64,
) -> Result<LayoutImport, ValidationError> {
    let mut notes = Vec::new();
    let seats = JsonPath::root().key("seats");
    let own: Vec<Key> = keys
        .iter()
        .enumerate()
        .map(|(index, key)| Key {
            path: seats.index(index),
            row: None,
            shape: key.shape,
            rect: key.rect,
            turn: Turn::new(key.rotation_deg, key.pivot),
            homing: false,
        })
        .collect();
    let known = keys.iter().map(|key| key.legend.as_deref());
    let placed = own.iter().zip(known.clone());
    let placed = placed.map(|(own, legend)| (own, legend.unwrap_or("Blank")));
    let by_place = place::without_doubt(&placed.collect::<Vec<_>>());
    let printed = known.zip(by_place);
    let printed = printed.map(|(known, by_place)| known.or(by_place).unwrap_or("Blank"));
    let printed = printed.map(Printed::only).collect();
    let profile = ProfileId::default();
    let (caps, inferred) = caps(own.iter().collect(), printed, profile, file, &mut notes)?;
    if inferred > 0 {
        let message = "the keys come without sculpt rows: they go by the places of the keys";
        notes.push(Note::new(None, "", "rows-inferred", message));
    }
    note_unknown(keys, &caps, &mut notes);
    note_overlaps(&caps, Spare::ON_KEYBOARD, &mut notes);
    let placed: Vec<(&Key, &str)> = caps.iter().map(|cap| (cap.key, cap.legend())).collect();
    let accepted = |index: usize| {
        let own = placed[index].1;
        let is_layer = matches!(own, "Lower" | "Raise");
        let legend = if is_layer { "Fn" } else { own };
        let mut all = if place::is_right_of_space(&placed, index) {
            accepted_right_of_space(legend)
        } else {
            accepted(legend)
        };
        if is_layer {
            all.insert(0, own.to_owned());
        }
        all
    };
    Ok(seated(&caps, accepted, name, typing_angle_deg, notes))
}

/// Say how many keys have no known legend, and what they are now.
fn note_unknown(keys: &[PlacedKey], caps: &[Cap], notes: &mut Vec<Note>) {
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    let unknown = keys
        .iter()
        .zip(caps)
        .filter(|(key, _)| key.legend.is_none());
    for (_, cap) in unknown {
        *found.entry(cap.legend()).or_default() += 1;
    }
    if found.is_empty() {
        return;
    }
    let count: usize = found.values().sum();
    let legends = found
        .iter()
        .map(|(legend, count)| format!("{legend} ({count})"));
    let message = format!(
        "no legend is known for {count} of {} keys: they go by their places, as {}",
        keys.len(),
        legends.collect::<Vec<_>>().join(" and ")
    );
    notes.push(Note::new(None, "", "legend-by-place", message));
}

// ------------------------------------------------------------------------- what a seat accepts

/// The legends that a seat accepts whose key has this one: first its own, then other names for what
/// the key does.
#[must_use]
pub fn accepted(legend: &str) -> Vec<String> {
    let others: &[&str] = match legend {
        "Win" => &["Super"],
        "Super" => &["Win"],
        "AltGr" => &["Alt"],
        "ISO \\" => &["\\"],
        _ => &[],
    };
    let all = [legend].into_iter().chain(others.iter().copied());
    all.map(str::to_owned).collect()
}

/// The legends that a seat right of the spacebar accepts whose key has this one.
///
/// Boards and kits differ in which modifiers are there and in which order. So Alt, Win, Fn, Menu and
/// Ctrl accept each other, after all that they [accept anywhere](accepted). An Alt there is `AltGr`
/// on many ISO boards, so that is next after its own. Other keys are as anywhere.
#[must_use]
pub fn accepted_right_of_space(legend: &str) -> Vec<String> {
    const MODIFIERS: [&str; 5] = ["Alt", "Win", "Fn", "Menu", "Ctrl"];
    let mut all = accepted(legend);
    if legend == "Alt" {
        all.push("AltGr".to_owned());
    }
    if all
        .iter()
        .any(|legend| MODIFIERS.contains(&legend.as_str()))
    {
        for other in MODIFIERS {
            if !all.iter().any(|legend| legend == other) {
                all.push(other.to_owned());
            }
        }
    }
    all
}

// ----------------------------------------------------------------------- what all imports share

/// A key that can be a cap.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Key {
    /// Where it is, for notes and problems.
    pub path: JsonPath,
    /// Its sculpt row, if it is said.
    pub row: Option<SculptRow>,
    /// The shape it is drawn in.
    pub shape: CapShape,
    /// The box round it before it is turned, in units.
    pub rect: Rect,
    pub turn: Turn,
    /// Whether it is a homing key.
    pub homing: bool,
}

impl Key {
    /// Where it is, in a row.
    fn in_row(&self, row: SculptRow) -> Place {
        Place {
            rect: self.rect,
            turn: self.turn.affine(),
            row,
        }
    }
}

/// A rotation about a point, in degrees clockwise as seen from above.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Turn {
    pub degrees: f64,
    pub pivot: Point,
}

impl Turn {
    /// No rotation is the same about any point.
    pub fn new(degrees: f64, pivot: Point) -> Self {
        if degrees == 0.0 {
            Self::default()
        } else {
            Self { degrees, pivot }
        }
    }

    /// As it moves a place in units, y down.
    pub fn affine(self) -> Affine {
        Affine::rotate_about(self.degrees.to_radians(), self.pivot)
    }
}

/// A key with everything found out about it.
pub(super) struct Cap<'a> {
    pub key: &'a Key,
    pub spec: CapSpec,
    pub printed: Printed,
}

impl Cap<'_> {
    /// The id of its legend.
    pub fn legend(&self) -> &str {
        &self.printed.legend
    }

    /// Its shape, if a file has to say it.
    pub fn own_shape(&self) -> Option<CapShape> {
        let shape = self.spec.shape();
        (shape != usual_shape(self.legend())).then_some(shape)
    }

    /// The homing that its legend has by itself in a kit that prints like this.
    pub fn usual_homing(&self, options: &LegendOptions) -> Option<Homing> {
        let spec = &self.spec;
        usual_homing(spec.profile(), self.legend(), spec.shape(), options)
    }

    /// The homing of a key that is marked as a homing key and has none by itself: as F has it there,
    /// if the cap can. `index` is its place among the caps.
    pub fn marked_homing(
        &self,
        index: usize,
        options: &LegendOptions,
        notes: &mut Vec<Note>,
    ) -> Option<Homing> {
        let spec = &self.spec;
        let homing = usual_homing(spec.profile(), "F", spec.shape(), options);
        let homing = homing.unwrap_or(Homing::Bar);
        let size = [spec.width(), spec.height()];
        let with = CapSpec::new(
            spec.profile(),
            spec.row(),
            size,
            spec.shape(),
            Some(homing),
            false,
        );
        if let Err(error) = with {
            let message = format!("'{}' has no homing: {error}", self.legend());
            let path = self.key.path.clone();
            notes.push(Note::new(Some(index), path, "homing-dropped", message));
            return None;
        }
        Some(homing)
    }

    fn footprint(&self) -> Footprint {
        let Key { rect, turn, .. } = self.key;
        Footprint::new(&self.spec, rect.origin(), turn.degrees, turn.pivot)
    }
}

/// Find out what is not said about keys that print this, for caps of a profile, and how many of their
/// sculpt rows go by where they are.
pub(super) fn caps<'a>(
    keys: Vec<&'a Key>,
    printed: Vec<Printed>,
    profile: ProfileId,
    file: &str,
    notes: &mut Vec<Note>,
) -> Result<(Vec<Cap<'a>>, usize), ValidationError> {
    let printed = by_place(&keys, printed, notes);
    let (rows, inferred) = rows(&keys, &printed, profile);
    let mut problems = ValidationError::new();
    let mut caps = Vec::with_capacity(keys.len());
    for ((key, printed), row) in keys.into_iter().zip(printed).zip(rows) {
        let size = [key.rect.width(), key.rect.height()];
        let cap = |shape| CapSpec::new(profile, row, size, shape, None, false);
        // A Space has its usual shape if there is one of its size.
        let usual = usual_shape(&printed.legend);
        let is_plain = key.shape == CapShape::Plain && usual != CapShape::Plain;
        let spec = if is_plain { cap(usual) } else { cap(key.shape) };
        match spec.or_else(|_| cap(key.shape)) {
            Ok(spec) => caps.push(Cap { key, spec, printed }),
            Err(error) => problems.push(Diagnostic::new(
                file,
                key.path.clone(),
                error.code(),
                format!("'{}': {error}", printed.legend),
            )),
        }
    }
    problems.into_result((caps, inferred))
}

/// Change the legends that depend on where a key is.
fn by_place(keys: &[&Key], mut printed: Vec<Printed>, notes: &mut Vec<Note>) -> Vec<Printed> {
    let numpads = place::on_numpads(&placed(keys, &printed));
    for (printed, legend) in printed.iter_mut().zip(numpads) {
        printed.legend = legend.unwrap_or_else(|| std::mem::take(&mut printed.legend));
    }
    let placed = placed(keys, &printed);
    let changed: Vec<Option<&str>> = placed
        .iter()
        .enumerate()
        .map(|(index, (key, legend))| match *legend {
            "\\" if place::is_before_letter(&placed, index) => Some("ISO \\"),
            "\\" if place::is_before_iso_enter(&placed, index) => Some("ISO #"),
            "ISO #" if key.rect.width() > 1.05 => Some("\\"),
            "Blank" if key.shape == CapShape::Convex => Some("Space"),
            "Blank" if place::is_spacebar(&placed, index) => {
                let width = key.rect.width();
                if width < 3.0 {
                    let message = format!(
                        "a {width}u key without a label in the bottom row is taken to be a Space"
                    );
                    let path = key.path.clone();
                    notes.push(Note::new(Some(index), path, "guessed-space", message));
                }
                Some("Space")
            }
            _ => None,
        })
        .collect();
    for (printed, legend) in printed.iter_mut().zip(changed) {
        if let Some(legend) = legend {
            legend.clone_into(&mut printed.legend);
        }
    }
    printed
}

/// The keys with their legends.
fn placed<'a>(keys: &[&'a Key], printed: &'a [Printed]) -> Vec<(&'a Key, &'a str)> {
    let legends = printed.iter().map(|printed| printed.legend.as_str());
    keys.iter().copied().zip(legends).collect()
}

/// Every key's sculpt row: the one it is said to have, else by where it is. And how many are the
/// latter.
fn rows(keys: &[&Key], printed: &[Printed], profile: ProfileId) -> (Vec<SculptRow>, usize) {
    let numbers = profile.profile();
    let placed = placed(keys, printed);
    let in_rows = keys.iter().zip(place::rows(&placed));
    let in_rows: Vec<Place> = in_rows.map(|(key, row)| key.in_row(row)).collect();
    let by_place = bottom_row::sculpted(profile.into(), &in_rows);
    let mut inferred = 0;
    let rows = placed.into_iter().zip(by_place);
    let rows = rows.map(|((key, legend), by_place)| {
        let is_space = key.shape == CapShape::Convex || legend == "Space";
        if let Some(l_shape) = numbers.l_shape(key.shape) {
            l_shape.row
        } else if let Some(row) = key.row {
            row
        } else if is_space {
            numbers.bottom_row
        } else {
            inferred += 1;
            by_place
        }
    });
    let rows = rows.collect();
    (rows, inferred)
}

/// Say which caps are in each other's way.
pub(super) fn note_overlaps(caps: &[Cap], spare: Spare, notes: &mut Vec<Note>) {
    let footprints: Vec<Footprint> = caps.iter().map(Cap::footprint).collect();
    // By the later one: the first that it lies on.
    let mut found: BTreeMap<usize, usize> = BTreeMap::new();
    each_overlap(&footprints, spare, |earlier, later| {
        let first = found.entry(later).or_insert(earlier);
        *first = earlier.min(*first);
    });
    for (later, earlier) in found {
        let [on, under] = [later, earlier].map(|index| &caps[index]);
        let message = format!(
            "'{}' lies on '{}' ({})",
            on.legend(),
            under.legend(),
            under.key.path
        );
        let path = on.key.path.clone();
        notes.push(Note::new(Some(later), path, "overlapping-keys", message));
    }
}

/// Caps as the seats of a keyboard that leans by this angle. `accepted` has the legends that a seat
/// takes, by its place.
pub(super) fn seated(
    caps: &[Cap],
    accepted: impl Fn(usize) -> Vec<String>,
    name: &str,
    typing_angle_deg: f64,
    mut notes: Vec<Note>,
) -> LayoutImport {
    let options = LegendOptions::default();
    let seats = caps.iter().enumerate().map(|(index, cap)| {
        let Key { rect, turn, .. } = cap.key;
        // What a seat's legend has by itself is up to the kit.
        let is_marked = cap.key.homing && cap.usual_homing(&options).is_none();
        let homing = is_marked.then(|| cap.marked_homing(index, &options, &mut notes));
        SeatEntry {
            w: tidy(rect.width()),
            h: tidy(rect.height()),
            accepted_legends: accepted(index),
            shape: cap.own_shape(),
            homing: homing.flatten(),
            rotation_deg: turn.degrees,
            rx: turn.pivot.x,
            ry: turn.pivot.y,
            ..SeatEntry::new(tidy(rect.x0), tidy(rect.y0), cap.spec.row(), cap.legend())
        }
    });
    let seats = seats.collect();
    LayoutImport {
        layout: LayoutFile {
            schema: None,
            schema_version: SchemaVersion,
            name: name.to_owned(),
            typing_angle_deg,
            case: None,
            seats,
        },
        notes,
    }
}

/// A place or a size without the noise of the sums it comes from. What is left is far smaller than
/// what caps may reach over each other.
pub(super) fn tidy(units: f64) -> f64 {
    const PER_UNIT: f64 = 1e7;
    // Adding 0 makes -0 a 0.
    (units * PER_UNIT).round() / PER_UNIT + 0.0
}
