//! The keys of a KLE file, by the editor's own rules.
//!
//! A file is a list of rows. A row has strings, which are keys with their labels, and objects
//! between them, which change what comes after. The size and what is special about a key are for the
//! next key only; its colours, profile, alignment and rotation stay until they are changed again.

use kurbo::{Point, Rect, Size};
use serde_json::{Map, Value};

use super::shape::{Drawn, drawn};
use super::text::{NotRows, rows};
use super::{Kle, Named, Note};
use crate::kit::import::{Key, Turn};
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, ProfileId, SculptRow};
use crate::{Diagnostic, JsonPath, ValidationError};

/// How many labels a key has: three rows of three on its top, and three on its front.
pub const SLOTS: usize = 12;

/// The slots that the lines of a key's text go to, by its alignment (`a`). `None`: such a label is
/// not shown.
const ALIGNMENTS: [[Option<usize>; SLOTS]; 8] = {
    const fn slots(places: [usize; SLOTS]) -> [Option<usize>; SLOTS] {
        let mut slots = [None; SLOTS];
        let mut line = 0;
        while line < SLOTS {
            if places[line] < SLOTS {
                slots[line] = Some(places[line]);
            }
            line += 1;
        }
        slots
    }
    /// Not shown.
    const NO: usize = SLOTS;
    [
        slots([0, 6, 2, 8, 9, 11, 3, 5, 1, 4, 7, 10]),
        slots([1, 7, NO, NO, 9, 11, 4, NO, NO, NO, NO, 10]),
        slots([3, NO, 5, NO, 9, 11, NO, NO, 4, NO, NO, 10]),
        slots([4, NO, NO, NO, 9, 11, NO, NO, NO, NO, NO, 10]),
        slots([0, 6, 2, 8, 10, NO, 3, 5, 1, 4, 7, NO]),
        slots([1, 7, NO, NO, 10, NO, 4, NO, NO, NO, NO, NO]),
        slots([3, NO, 5, NO, 10, NO, NO, NO, 4, NO, NO, NO]),
        slots([4, NO, NO, NO, 10, NO, NO, NO, NO, NO, NO, NO]),
    ]
};
/// The alignment of keys before a file says it.
const USUAL_ALIGNMENT: usize = 4;

/// The largest number a file can have for a place or a size, in units. No keyboard is as large, and
/// sums of such numbers are still exact enough.
const LARGEST: f64 = 1000.0;

/// A key that can be a cap, with what only this kind of file says of one.
#[derive(Debug, Clone, PartialEq)]
pub struct Labelled {
    /// Its path is that of its text in the file.
    pub key: Key,
    /// The profile that `p` names, if Fusio does not have it.
    pub other_profile: Option<String>,
    /// By slot, from the top left to the bottom right, then the front.
    pub labels: [String; SLOTS],
    /// The colour of the cap, as the file has it.
    pub cap: String,
    /// The colours of its labels.
    pub text: [String; SLOTS],
}

/// What the file says so far, for the next key.
struct State {
    /// Where the next key goes.
    at: Point,
    /// Where rows start and rotated keys turn.
    pivot: Point,
    degrees: f64,
    size: Size,
    /// A second rectangle, from the first one's corner. Without a size of its own it has the
    /// first one's.
    second_at: Point,
    second_size: Size,
    align: usize,
    profile: String,
    cap: String,
    /// The colour of labels that have none.
    usual_text: String,
    text: [String; SLOTS],
    ghost: bool,
    marks: Marks,
}

/// What is special about the next key only.
#[derive(Default)]
struct Marks {
    homing: bool,
    stepped: bool,
    decal: bool,
}

impl State {
    fn new() -> Self {
        Self {
            at: Point::ZERO,
            pivot: Point::ZERO,
            degrees: 0.0,
            size: Size::new(1.0, 1.0),
            second_at: Point::ZERO,
            second_size: Size::ZERO,
            align: USUAL_ALIGNMENT,
            profile: String::new(),
            cap: "#cccccc".to_owned(),
            usual_text: "#000000".to_owned(),
            text: Default::default(),
            ghost: false,
            marks: Marks::default(),
        }
    }

    /// The two rectangles of the next key.
    fn cells(&self) -> [Rect; 2] {
        let or = |own: f64, first: f64| if own == 0.0 { first } else { own };
        let second = Size::new(
            or(self.second_size.width, self.size.width),
            or(self.second_size.height, self.size.height),
        );
        [
            Rect::from_origin_size(self.at, self.size),
            Rect::from_origin_size(self.at + self.second_at.to_vec2(), second),
        ]
    }

    /// Go on after a key.
    fn next_key(&mut self) {
        self.at.x += self.size.width;
        self.size = Size::new(1.0, 1.0);
        self.second_at = Point::ZERO;
        self.second_size = Size::ZERO;
        self.marks = Marks::default();
    }

    fn next_row(&mut self) {
        self.at = Point::new(self.pivot.x, self.at.y + 1.0);
    }
}

/// Read a KLE file, or say everything that is wrong with it.
pub fn read(text: &str, file: &str) -> Result<Kle, ValidationError> {
    let rows = rows(text).map_err(|error| {
        let (code, message) = match error {
            NotRows::Unreadable(what) => (
                "not-json",
                format!("neither JSON nor the text of the editor's Raw data tab: {what}"),
            ),
            NotRows::Other => (
                "not-kle",
                "not a keyboard-layout-editor file: that is a list of rows of keys".to_owned(),
            ),
        };
        Diagnostic::new(file, "", code, message)
    })?;
    let mut reader = Reader {
        file,
        state: State::new(),
        kle: Kle::default(),
        other: None,
        problems: ValidationError::new(),
    };
    for (index, row) in rows.iter().enumerate() {
        let path = JsonPath::root().index(index);
        match row {
            Value::Array(items) => reader.row(items, &path),
            Value::Object(metadata) if index == 0 => {
                let name = metadata.get("name").and_then(Value::as_str);
                let name = name.map(str::trim).filter(|name| !name.is_empty());
                reader.kle.name = name.map(str::to_owned);
            }
            Value::Object(_) => reader.invalid(
                path,
                "an object here: only the first entry of the file can be its metadata",
            ),
            other => reader.invalid(path, format!("{other} is not a row of keys")),
        }
    }
    if let (Some(first), Some((path, other))) = (reader.kle.profile, reader.other.take()) {
        let message = format!(
            "this cap is {other}, but the file named {first} before: all caps of a file have one \
             profile"
        );
        reader.report(path, "mixed-profiles", message);
    }
    let Reader {
        kle, mut problems, ..
    } = reader;
    if kle.keys.is_empty() && problems.is_empty() {
        let message = "there is no key in it that can be a cap";
        problems.push(Diagnostic::new(file, "", "no-keys", message));
    }
    problems.into_result(kle)
}

struct Reader<'a> {
    file: &'a str,
    state: State,
    kle: Kle,
    /// The first key of another profile than the ones before it.
    other: Option<(JsonPath, ProfileId)>,
    problems: ValidationError,
}

impl Reader<'_> {
    fn report(&mut self, path: JsonPath, code: &'static str, message: impl Into<String>) {
        self.problems
            .push(Diagnostic::new(self.file, path, code, message));
    }

    fn invalid(&mut self, path: JsonPath, message: impl Into<String>) {
        self.report(path, "invalid-value", message);
    }

    fn row(&mut self, items: &[Value], path: &JsonPath) {
        for (index, item) in items.iter().enumerate() {
            let path = path.index(index);
            match item {
                Value::String(text) => {
                    self.key(text, path);
                    self.state.next_key();
                }
                Value::Object(properties) => self.properties(properties, &path, index == 0),
                other => {
                    self.invalid(path, format!("{other} is neither a key nor its properties"));
                }
            }
        }
        self.state.next_row();
    }

    /// Take in what an object says about the keys after it.
    fn properties(&mut self, properties: &Map<String, Value>, path: &JsonPath, first: bool) {
        // `null` says nothing, and neither does a 0 or an empty text where the editor has one.
        let has = |name: &str| properties.get(name).is_some_and(|value| !value.is_null());
        for name in ["r", "rx", "ry"] {
            if has(name) && !first {
                let message = "only the first key of a row can start a rotation";
                self.report(path.key(name), "misplaced-rotation", message);
            }
        }
        let mut number = |name: &str| self.number(properties, path, name);
        let degrees = number("r");
        let pivot = (number("rx"), number("ry"));
        let align = number("a");
        let by = (number("x"), number("y"));
        let second_at = (number("x2"), number("y2"));
        let mut length = |name: &str| self.length(properties, path, name);
        let size = (length("w"), length("h"));
        let second_size = (length("w2"), length("h2"));

        let state = &mut self.state;
        state.degrees = degrees.unwrap_or(state.degrees);
        if pivot != (None, None) {
            state.pivot.x = pivot.0.unwrap_or(state.pivot.x);
            state.pivot.y = pivot.1.unwrap_or(state.pivot.y);
            state.at = state.pivot;
        }
        state.at.x += by.0.unwrap_or_default();
        state.at.y += by.1.unwrap_or_default();
        if let Some(width) = size.0 {
            (state.size.width, state.second_size.width) = (width, width);
        }
        if let Some(height) = size.1 {
            (state.size.height, state.second_size.height) = (height, height);
        }
        let second = &mut state.second_size;
        second.width = second_size.0.unwrap_or(second.width);
        second.height = second_size.1.unwrap_or(second.height);
        state.second_at.x = second_at.0.unwrap_or(state.second_at.x);
        state.second_at.y = second_at.1.unwrap_or(state.second_at.y);
        if let Some(align) = align {
            // Colours of labels in the same object go by it.
            if align.fract() == 0.0 && (0.0..ALIGNMENTS.len() as f64).contains(&align) {
                state.align = align as usize;
            } else {
                let message = format!("alignment {align} is not one of 0 to 7");
                self.invalid(path.key("a"), message);
            }
        }

        if let Some(profile) = self.text(properties, path, "p") {
            self.state.profile = profile.to_owned();
        }
        if let Some(cap) = self.text(properties, path, "c") {
            self.state.cap = cap.to_owned();
        }
        if let Some(colours) = self.text(properties, path, "t") {
            let state = &mut self.state;
            let first = colours.split('\n').next().unwrap_or_default();
            if !first.is_empty() {
                first.clone_into(&mut state.usual_text);
            }
            state.text = in_slots(colours, state.align);
        }
        for (name, field) in [
            ("n", &mut self.state.marks.homing as &mut bool),
            ("l", &mut self.state.marks.stepped),
            ("d", &mut self.state.marks.decal),
        ] {
            *field |= is_set(properties.get(name));
        }
        if has("g") {
            self.state.ghost = is_set(properties.get("g"));
        }
    }

    /// A number, if the property is there and is one.
    fn number(
        &mut self,
        properties: &Map<String, Value>,
        path: &JsonPath,
        name: &str,
    ) -> Option<f64> {
        let value = properties.get(name).filter(|value| !value.is_null())?;
        match value.as_f64() {
            Some(number) if number.abs() <= LARGEST => return Some(number),
            Some(number) => {
                let message = format!("{number} is out of range (at most {LARGEST} either way)");
                self.invalid(path.key(name), message);
            }
            None => self.invalid(path.key(name), format!("{value} is not a number")),
        }
        None
    }

    /// A size. The editor ignores one of 0.
    fn length(
        &mut self,
        properties: &Map<String, Value>,
        path: &JsonPath,
        name: &str,
    ) -> Option<f64> {
        let number = self.number(properties, path, name)?;
        if number < 0.0 {
            self.invalid(path.key(name), format!("{number} is less than 0"));
        }
        (number > 0.0).then_some(number)
    }

    /// A text that is not empty.
    fn text<'v>(
        &mut self,
        properties: &'v Map<String, Value>,
        path: &JsonPath,
        name: &str,
    ) -> Option<&'v str> {
        match properties.get(name)? {
            Value::String(text) => return Some(text).filter(|t| !t.is_empty()).map(String::as_str),
            Value::Null => {}
            other => self.invalid(path.key(name), format!("{other} is not a text")),
        }
        None
    }

    fn key(&mut self, text: &str, path: JsonPath) {
        let state = &self.state;
        let labels = in_slots(text, state.align);
        let shown = labels.iter().find(|label| !label.is_empty());
        let shown = shown.map_or("a key without a label", |label| label);
        let left_out = [
            (state.marks.decal, "decal", "a decal is no key"),
            (state.ghost, "ghost-key", "a ghost key is not there"),
        ];
        if let Some((_, code, why)) = left_out.into_iter().find(|(is, ..)| *is) {
            let message = format!("left out {shown:?}: {why}");
            self.kle.notes.push(Note::new(None, path, code, message));
            return;
        }

        let named = Named::parse(&state.profile);
        if let Some(own) = named.profile
            && *self.kle.profile.get_or_insert(own) != own
        {
            self.other.get_or_insert((path.clone(), own));
        }
        let profile = self.kle.profile.unwrap_or_default();
        let Drawn {
            shape,
            rect,
            guessed,
        } = match drawn(profile.profile(), state.cells(), state.marks.stepped) {
            Ok(drawn) => drawn,
            Err(message) => {
                let message = format!("{shown:?}: {message}");
                return self.report(path, "unknown-cap-shape", message);
            }
        };
        let shape = if named.space && shape == CapShape::Plain {
            CapShape::Convex
        } else {
            shape
        };
        // The row only matters to an L-shaped Enter, which is named by one.
        let row = profile.profile().l_shape(shape).map(|l| l.row);
        let size = [rect.width(), rect.height()];
        let row = row.unwrap_or(SculptRow::R3);
        if let Err(error) = CapSpec::new(profile, row, size, shape, None, false) {
            return self.report(path, error.code(), format!("{shown:?}: {error}"));
        }
        if guessed {
            let message = format!(
                "{shown:?} is stepped, but the file does not say where: its raised part is taken to \
                 be the usual one"
            );
            let key = Some(self.kle.keys.len());
            let note = Note::new(key, path.clone(), "guessed-step", message);
            self.kle.notes.push(note);
        }
        let mut colours = state.text.clone();
        for colour in colours.iter_mut().filter(|colour| colour.is_empty()) {
            colour.clone_from(&state.usual_text);
        }
        self.kle.keys.push(Labelled {
            key: Key {
                path,
                row: named.row,
                shape,
                rect,
                turn: Turn::new(state.degrees, state.pivot),
                homing: state.marks.homing,
            },
            other_profile: named.other,
            labels,
            cap: state.cap.clone(),
            text: colours,
        });
    }
}

/// The lines of a text in the slots that an alignment gives them.
fn in_slots(text: &str, align: usize) -> [String; SLOTS] {
    let mut slots: [String; SLOTS] = Default::default();
    for (line, slot) in text.split('\n').zip(ALIGNMENTS[align]) {
        if let Some(slot) = slot {
            line.clone_into(&mut slots[slot]);
        }
    }
    slots
}

/// Whether a switch is on, as the editor sees it.
fn is_set(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(on)) => *on,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
        Some(Value::Null) | None => false,
    }
}
