//! Which legends can go on a seat, and which of them is the closest.
//!
//! Size and row say whether a cap fits a seat. Its legend says something else: whether the keyboard
//! was designed with it. People put an Fn where a board has Lower. That works, but it is not what the
//! board says. So [`legend_fit`] tells the two apart.
//!
//! **As designed** is the seat's first legend, also under another name of the same key: Win, Super
//! and Command, Alt and Option, Enter and Num Enter, `ISO \` and `\`, and short names such as Return
//! and `PgUp`.
//!
//! **Could fit** is another legend that the seat accepts, and any that can stand in for its first:
//!
//! | The seat has | What can stand in |
//! | --- | --- |
//! | a modifier, of any size | any other one: Ctrl, Win, Alt, `AltGr`, Fn, Menu, Lower, Raise, System, Code, and the words of Japanese and Korean bottom rows |
//! | a key left of A, over 1u and up to 1.75u | Caps Lock, Ctrl, Fn, Tab, Esc and Backspace |
//! | a Space over 1u and under 2u | a modifier, Backspace, Enter or Shift |
//! | any 1u key that is not literal, also a Space | any legend that is not literal, also a keyset's own |
//! | a key of any size [whose legend nobody knows](super::model::Seat::is_unknown) | the same |
//!
//! A blank cap can stand in at all of these places, as the last choice. Where nobody knows the legend,
//! it is as designed.
//!
//! **Literal** legends only go where the keyboard has them: letters, digits and signs, function keys,
//! arrows and a numpad's keys, but for its Enter. All that is not in the table only takes its own
//! legend too, such as a Shift of 2.25u or a Space of 6.25u.

use super::model::Seat;
use crate::profile::SculptRow;
use crate::profile::spec::CapSpec;
use crate::surface::legends::standard::{is_literal, own_name};

/// How a legend goes with a seat, on a cap of the seat's size and row. The least is the best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LegendFit {
    /// It is the keyboard's own: the seat's first legend, or another name of the same key.
    AsDesigned,
    /// It is another one that could go there.
    CouldFit(Closeness),
}

/// How close a legend is to the one that a seat has. The least is the closest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Closeness {
    /// The seat accepts it, at this place among its legends. The first is at 0, and is as designed.
    Accepted(usize),
    /// It does nearly the same, as Fn, Lower and Raise do.
    Akin,
    /// It is of the same kind, such as another modifier.
    SameKind,
    /// It has nothing to do with it.
    Other,
    /// It prints nothing.
    Blank,
}

/// How a legend goes with a seat, on a cap of the seat's size and row. `None` if it cannot go there.
///
/// This goes by the names of legends. What they print is up to a kit: see
/// [`Worn::fit`](super::place::Worn::fit) for a cap of one.
///
/// ```
/// use fusio_core::layout::model::Layout;
/// use fusio_core::layout::stand_in::{Closeness, LegendFit, legend_fit};
/// use fusio_core::profile::ProfileId;
///
/// let file = serde_json::from_str(r#"{"schema_version": 1, "name": "One key", "seats": [
///     {"x": 0, "y": 0, "row": "R4", "accepted_legends": ["Lower"]}
/// ]}"#)?;
/// let layout = Layout::new(&file, "one.json", ProfileId::Cherry)?;
/// let fit = |legend| legend_fit(&layout.seats[0], legend);
/// assert_eq!(fit("Lower"), Some(LegendFit::AsDesigned));
/// assert_eq!(fit("Fn"), Some(LegendFit::CouldFit(Closeness::Akin)));
/// assert_eq!(fit("Alt"), Some(LegendFit::CouldFit(Closeness::SameKind)));
/// assert_eq!(fit("A"), None);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn legend_fit(seat: &Seat, legend: &str) -> Option<LegendFit> {
    Wants::new(seat).fit(Named::new(legend))
}

impl LegendFit {
    /// That of the legend at a place among those that a seat accepts.
    pub(super) fn accepted(place: usize) -> Self {
        match place {
            0 => Self::AsDesigned,
            place => Self::CouldFit(Closeness::Accepted(place)),
        }
    }

    /// Whether the seat accepts it, and it does not only stand in.
    pub(super) fn is_accepted(self) -> bool {
        matches!(
            self,
            Self::AsDesigned | Self::CouldFit(Closeness::Accepted(_))
        )
    }

    /// How far a stand-in is from the seat's legend. One that the seat accepts is not.
    pub(super) fn distance(self) -> isize {
        match self {
            Self::AsDesigned | Self::CouldFit(Closeness::Accepted(_)) => 0,
            Self::CouldFit(Closeness::Akin) => 1,
            Self::CouldFit(Closeness::SameKind) => 2,
            Self::CouldFit(Closeness::Other) => 3,
            Self::CouldFit(Closeness::Blank) => 4,
        }
    }
}

// ------------------------------------------------------------------------------------ the table

/// Keys that have several names.
const SAME_KEY: [(&str, &str); 5] = [
    ("Super", "Win"),
    ("Command", "Win"),
    ("Option", "Alt"),
    ("Num Enter", "Enter"),
    ("ISO \\", "\\"),
];

const MODIFIERS: [&str; 17] = [
    "Ctrl",
    "Win",
    "Alt",
    "AltGr",
    "Fn",
    "Menu",
    "Lower",
    "Raise",
    "System",
    "Code",
    "Henkan",
    "Muhenkan",
    "Kana",
    "Kana Mac",
    "Eisu",
    "Han/Yeong",
    "Hanja",
];

const NAVIGATION: [&str; 9] = [
    "Insert",
    "Delete",
    "Home",
    "End",
    "Page Up",
    "Page Down",
    "Print Screen",
    "Scroll Lock",
    "Pause",
];

/// What people have left of A.
const LEFT_OF_A: [&str; 7] = [
    "Caps Lock",
    "JIS Caps",
    "Ctrl",
    "Fn",
    "Tab",
    "Esc",
    "Backspace",
];

/// What goes on a short spacebar besides the modifiers.
const ON_THUMBS: [&str; 3] = ["Backspace", "Enter", "Shift"];

/// Keys that do nearly the same.
const AKIN: [&[&str]; 2] = [&["Fn", "Lower", "Raise"], &["Alt", "AltGr"]];

const SPACE: &str = "Space";
const BLANK: &str = "Blank";

/// A legend by the key that it is for.
#[derive(Debug, Clone, Copy)]
pub(super) struct Named<'a> {
    /// One name for each key.
    key: &'a str,
    is_literal: bool,
}

impl<'a> Named<'a> {
    pub fn new(legend: &'a str) -> Self {
        let name = own_name(legend);
        let same = SAME_KEY.iter().find(|(other, _)| *other == name);
        let key = same.map_or(name, |(_, key)| key);
        Self {
            key,
            is_literal: is_literal(key),
        }
    }
}

/// What a seat wants to have on it.
pub(super) struct Wants<'a> {
    cap: CapSpec,
    /// Its legends, in their order.
    legends: Vec<Named<'a>>,
}

impl<'a> Wants<'a> {
    pub fn new(seat: &'a Seat) -> Self {
        let legends = seat.legends.iter();
        Self {
            cap: seat.cap,
            legends: legends.map(|legend| Named::new(legend)).collect(),
        }
    }

    /// How a legend goes with the seat.
    pub fn fit(&self, legend: Named) -> Option<LegendFit> {
        let mut places = 0..self.legends.len();
        let accepted = places.find(|place| self.is_same_key(*place, legend));
        accepted
            .map(LegendFit::accepted)
            .or_else(|| self.stand_in(legend).map(LegendFit::CouldFit))
    }

    /// Whether a legend is for the same key as the one at this place among the seat's.
    pub fn is_same_key(&self, place: usize, legend: Named) -> bool {
        self.legends[place].key == legend.key
    }

    /// How close a legend is that can stand in for the seat's first, whatever else it accepts.
    pub fn stand_in(&self, legend: Named) -> Option<Closeness> {
        let own = self.legends.first()?;
        if own.is_literal || legend.is_literal {
            return None;
        }
        let both = |keys: &[&str]| keys.contains(&own.key) && keys.contains(&legend.key);
        let (width, is_low) = (self.cap.width(), self.cap.height() <= 1.0);
        let is_small = is_low && width <= 1.0;
        // By what is on it, and not by where it is: seats that want the same take the same caps.
        let is_left_of_a = is_low
            && self.cap.row() == SculptRow::R3
            && (width > 1.0 && width <= 1.75)
            && LEFT_OF_A.contains(&own.key);
        let is_for_a_thumb = is_low && own.key == SPACE && (width > 1.0 && width < 2.0);

        if own.key == BLANK {
            // A blank cap is the same key, and no stand-in.
            return Some(Closeness::Other);
        }
        if legend.key == BLANK {
            let is_there =
                is_small || is_left_of_a || is_for_a_thumb || MODIFIERS.contains(&own.key);
            return is_there.then_some(Closeness::Blank);
        }
        if AKIN.iter().any(|keys| both(keys)) {
            return Some(Closeness::Akin);
        }
        let is_same_kind = both(&MODIFIERS)
            || (is_small && both(&NAVIGATION))
            || (is_left_of_a && LEFT_OF_A.contains(&legend.key));
        if is_same_kind {
            return Some(Closeness::SameKind);
        }
        if is_small {
            // A short spacebar prints nothing either.
            let is_empty = legend.key == SPACE;
            return Some(if is_empty {
                Closeness::Blank
            } else {
                Closeness::Other
            });
        }
        let goes_on_thumbs = MODIFIERS.contains(&legend.key) || ON_THUMBS.contains(&legend.key);
        (is_for_a_thumb && goes_on_thumbs).then_some(Closeness::Other)
    }
}
