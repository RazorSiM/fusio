//! `layouts/<name>.json`: a keyboard's seats.

use std::borrow::Cow;
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::value::MapAccessDeserializer;
use serde::de::{Error, MapAccess, Unexpected, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::common::{SchemaVersion, at_least_one, is_default, is_one, one, positive};
use crate::colour::HexColour;
use crate::layout::ExampleBoard;
use crate::profile::{CapShape, Homing, SculptRow};

/// A keyboard layout: the seats of its switches, each waiting for a cap.
///
/// Places are in units of 19.05 mm, x to the right and y down (to the typist), from any origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Fusio keyboard layout")]
pub struct LayoutFile {
    /// Where this file's JSON Schema is, for editors.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: SchemaVersion,
    /// The layout's name.
    pub name: String,
    /// How far the plate leans towards the typist, in degrees.
    #[serde(
        default = "default_typing_angle",
        skip_serializing_if = "is_default_typing_angle"
    )]
    #[schemars(extend("default" = 6))]
    pub typing_angle_deg: f64,
    /// The case round its keys (left out: one in the usual colour, if one can be made).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<CaseEntry>,
    /// Its seats.
    pub seats: Vec<SeatEntry>,
}

const fn default_typing_angle() -> f64 {
    6.0
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    clippy::float_cmp,
    reason = "serde passes a reference; the default is exact"
)]
fn is_default_typing_angle(angle: &f64) -> bool {
    *angle == default_typing_angle()
}

/// What a layout says about its case: whether there is one, and what is special about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseEntry {
    /// `false`: there is none.
    None,
    /// `true`, or an object with what is special about it.
    Made(CaseOptions),
}

/// What is special about a case.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaseOptions {
    /// Its colour (left out: `#CFCAC0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<HexColour>,
    /// Whether each half of a split keyboard has a case of its own, which follows its keys.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    pub split: bool,
}

/// What files say that were made when only the example board had a case. It is read as `true`, and
/// never written.
const EXAMPLES_CASE: &str = "hhkb-7u";

impl Serialize for CaseEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::None => serializer.serialize_bool(false),
            Self::Made(options) if is_default(options) => serializer.serialize_bool(true),
            Self::Made(options) => options.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for CaseEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Forms;

        impl<'de> Visitor<'de> for Forms {
            type Value = CaseEntry;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(r##"true, false or an object such as {"colour": "#30343A"}"##)
            }

            fn visit_bool<E: Error>(self, wanted: bool) -> Result<CaseEntry, E> {
                Ok(if wanted {
                    CaseEntry::Made(CaseOptions::default())
                } else {
                    CaseEntry::None
                })
            }

            fn visit_str<E: Error>(self, text: &str) -> Result<CaseEntry, E> {
                if text == EXAMPLES_CASE {
                    self.visit_bool(true)
                } else {
                    Err(E::invalid_value(Unexpected::Str(text), &self))
                }
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<CaseEntry, A::Error> {
                CaseOptions::deserialize(MapAccessDeserializer::new(map)).map(CaseEntry::Made)
            }
        }

        deserializer.deserialize_any(Forms)
    }
}

impl JsonSchema for CaseEntry {
    fn schema_name() -> Cow<'static, str> {
        "Case".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A keyboard's case, which is made round its keys.",
            "anyOf": [
                {"type": "boolean", "description": "Whether there is one."},
                generator.subschema_for::<CaseOptions>(),
                {"const": EXAMPLES_CASE, "description": "The same as `true`, from older files."},
            ],
        })
    }
}

/// A seat: a switch position, the size of its cap, and the legends it accepts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SeatEntry {
    /// A name for the seat in reports (left out: its first legend).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The left edge of its footprint before it is turned, in units.
    pub x: f64,
    /// The top edge of its footprint before it is turned, in units.
    pub y: f64,
    /// The width of its footprint, in units.
    #[serde(
        default = "one",
        skip_serializing_if = "is_one",
        deserialize_with = "positive"
    )]
    #[schemars(extend("default" = 1, "exclusiveMinimum" = 0))]
    pub w: f64,
    /// The height of its footprint, in units.
    #[serde(
        default = "one",
        skip_serializing_if = "is_one",
        deserialize_with = "positive"
    )]
    #[schemars(extend("default" = 1, "exclusiveMinimum" = 0))]
    pub h: f64,
    /// The sculpt row of the cap that belongs here. In front of the lower letters, a keyset's own
    /// `bottom_row` counts instead.
    pub row: SculptRow,
    /// The legend ids it accepts: first that of the keyboard, then others that pictures can show there,
    /// such as `["Lower", "Fn"]`.
    #[serde(deserialize_with = "at_least_one")]
    #[schemars(length(min = 1))]
    pub accepted_legends: Vec<String>,
    /// The shape of the cap that belongs here (left out: `convex` for a Space, else `plain`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<CapShape>,
    /// The homing it prefers where a kit has several caps for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homing: Option<Homing>,
    /// How far it is turned about its pivot (`rx`, `ry`), in degrees clockwise from above.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = 0))]
    pub rotation_deg: f64,
    /// The pivot's x, in units.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = 0))]
    pub rx: f64,
    /// The pivot's y, in units.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = 0))]
    pub ry: f64,
}

impl SeatEntry {
    /// A 1u seat for one legend, with everything else as when a file leaves it out.
    pub fn new(x: f64, y: f64, row: SculptRow, legend: impl Into<String>) -> Self {
        Self {
            id: None,
            x,
            y,
            w: 1.0,
            h: 1.0,
            row,
            accepted_legends: vec![legend.into()],
            shape: None,
            homing: None,
            rotation_deg: 0.0,
            rx: 0.0,
            ry: 0.0,
        }
    }
}

/// Where a layout comes from: `example:<board>` for one built into Fusio, or a `.json` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum LayoutRef {
    Example(ExampleBoard),
    File(String),
}

const EXAMPLE: &str = "example:";

impl FromStr for LayoutRef {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if let Some(board) = text.strip_prefix(EXAMPLE) {
            board
                .parse()
                .map(Self::Example)
                .map_err(|e: crate::registry::UnknownName| e.to_string())
        } else if Path::new(text).extension().is_some_and(|ext| ext == "json") {
            Ok(Self::File(text.to_owned()))
        } else {
            let boards = ExampleBoard::ALL
                .iter()
                .map(|&board| Self::Example(board).to_string());
            Err(format!(
                "'{text}' is neither a layout's .json file nor an example ({})",
                boards.collect::<Vec<_>>().join(", ")
            ))
        }
    }
}

impl TryFrom<String> for LayoutRef {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<LayoutRef> for String {
    fn from(layout: LayoutRef) -> Self {
        layout.to_string()
    }
}

impl fmt::Display for LayoutRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Example(board) => write!(f, "{EXAMPLE}{board}"),
            Self::File(path) => f.write_str(path),
        }
    }
}

impl JsonSchema for LayoutRef {
    fn schema_name() -> Cow<'static, str> {
        "LayoutRef".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let examples: Vec<_> = ExampleBoard::ALL
            .iter()
            .map(|&board| Self::Example(board))
            .collect();
        json_schema!({
            "description": "A layout: one built into Fusio, or a file such as `layouts/65.json`.",
            "anyOf": [
                {"type": "string", "enum": examples},
                {"type": "string", "pattern": r"[^/]\.json$"},
            ],
        })
    }
}
