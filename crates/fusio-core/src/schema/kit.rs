//! `kits/<name>.json`: the keys of one kit.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use super::common::{SchemaVersion, is_default, is_one, one, positive, string_or_object};
use crate::profile::{CapShape, Homing, ProfileId, SculptRow};
use crate::registry::registry;
use crate::surface::Anchor;
use crate::surface::legends::{ModifierForm, Script};

/// A kit: keycaps offered together, laid out as on a kit sheet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Fusio kit")]
pub struct KitFile {
    /// Where this file's JSON Schema is, for editors.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: SchemaVersion,
    /// The kit's name.
    pub name: String,
    /// The profile of its caps: the keyset's, also if it is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileId>,
    /// How this kit prints the standard legends.
    #[serde(default, skip_serializing_if = "is_default")]
    pub legends: LegendOptions,
    /// Its keys.
    pub keys: Vec<KeyEntry>,
}

/// How a kit prints the standard legends.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LegendOptions {
    /// How modifiers print, where nothing below or on the key says otherwise.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = ModifierForm::default()))]
    pub mods: ModifierForm,
    /// The legend ids of modifiers that print as their icon.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub icons: Vec<String>,
    /// The legend ids of modifiers that print as their icon and their word.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub both: Vec<String>,
    /// A script to print besides the Latin legends, as a sublegend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
    /// Whether the script prints instead of the Latin legends.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    pub script_only: bool,
    /// Whether hiragana or katakana come with the shifted small kana.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    pub small_kana: bool,
}

/// A key of a kit: a cap at a place, in a style, with a legend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyEntry {
    /// The left edge of its footprint, in units, to the right.
    pub x: f64,
    /// The top edge of its footprint, in units, down.
    pub y: f64,
    /// The width of its footprint, in units (an ISO Enter's is 1.5, a stepped Caps Lock's 1.75).
    #[serde(
        default = "one",
        skip_serializing_if = "is_one",
        deserialize_with = "positive"
    )]
    #[schemars(extend("default" = 1, "exclusiveMinimum" = 0))]
    pub w: f64,
    /// The height of its footprint, in units (an ISO Enter's is 2).
    #[serde(
        default = "one",
        skip_serializing_if = "is_one",
        deserialize_with = "positive"
    )]
    #[schemars(extend("default" = 1, "exclusiveMinimum" = 0))]
    pub h: f64,
    /// Its cap's sculpt row.
    pub row: SculptRow,
    /// Its style, one of the keyset's.
    pub style: String,
    /// What it prints: a standard legend id, one of the keyset's `legends`, or any text as
    /// `text:Macro`.
    pub legend: String,
    /// Its cap's shape (left out: `convex` for a Space, else `plain`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<CapShape>,
    /// Its homing (left out: the legend's own, on F, J and the numpad's 5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homing: Option<KeyHoming>,
    /// Whether it has a clear indicator window in its front.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    pub window: bool,
    /// How it prints, if it is a modifier (left out: as the kit's `legends` say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<ModifierForm>,
    /// What it prints, apart from which key `legend` identifies for coverage and layout matching.
    /// Left out: as the kit's `legends` say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prints: Option<KeyPrints>,
    /// A novelty to print instead of the legend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<Art>,
    /// How far it is turned about the middle of its footprint, in degrees clockwise from above.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = 0))]
    pub rotation_deg: f64,
}

impl KeyEntry {
    /// A 1u key with everything else as when a file leaves it out.
    pub fn new(
        x: f64,
        y: f64,
        row: SculptRow,
        style: impl Into<String>,
        legend: impl Into<String>,
    ) -> Self {
        Self {
            x,
            y,
            w: 1.0,
            h: 1.0,
            row,
            style: style.into(),
            legend: legend.into(),
            shape: None,
            homing: None,
            window: false,
            form: None,
            prints: None,
            art: None,
            rotation_deg: 0.0,
        }
    }
}

/// What a single cap prints, overriding its kit's script options while keeping `legend` as the
/// key's identity for layout matching and coverage.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyPrints {
    /// A script to print on this cap (overrides the kit's `legends.script`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
    /// Whether the script prints instead of the Latin legend.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    pub script_only: bool,
    /// Whether hiragana or katakana come with the shifted small kana.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    pub small_kana: bool,
    /// Literal text to print instead of the standard legend (such as `"あ"` or `"Macro"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The font face (a name from `fonts.faces`, or a bundled font) used for `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Whether to print nothing on this cap while keeping `legend` as the key's identity.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = false))]
    pub blank: bool,
}

registry! {
    /// A key's homing: a feature, or none where its legend would bring one.
    pub enum KeyHoming ("homing") {
        /// A raised bar near the front of the dish.
        Bar = "bar",
        /// A small dome in the middle of the dish.
        Nub = "nub",
        /// A deeper dish.
        Scoop = "scoop",
        /// No homing, whatever the legend.
        None = "none",
    }
}

impl From<Option<Homing>> for KeyHoming {
    fn from(homing: Option<Homing>) -> Self {
        match homing {
            Some(Homing::Bar) => Self::Bar,
            Some(Homing::Nub) => Self::Nub,
            Some(Homing::Scoop) => Self::Scoop,
            None => Self::None,
        }
    }
}

impl From<KeyHoming> for Option<Homing> {
    fn from(homing: KeyHoming) -> Self {
        match homing {
            KeyHoming::Bar => Some(Homing::Bar),
            KeyHoming::Nub => Some(Homing::Nub),
            KeyHoming::Scoop => Some(Homing::Scoop),
            KeyHoming::None => None,
        }
    }
}

/// A novelty on a key: its name, or with its place, `{"name": ..., "at": ..., "offset": ...}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(from = "ArtForm", into = "ArtForm")]
pub struct Art {
    /// `pour` for the keyset's `novelties/pour.svg`, `fusio/pour` for one of Fusio's own.
    pub name: String,
    /// Where on the printed top it hangs.
    pub at: Anchor,
    /// Then moved to the right and to the front, in millimetres.
    pub offset: [f64; 2],
}

impl From<String> for Art {
    /// The novelty in the middle of the printed top.
    fn from(name: String) -> Self {
        Self {
            name,
            at: Anchor::Middle,
            offset: [0.0; 2],
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
enum ArtForm {
    /// `pour` for the keyset's `novelties/pour.svg`, `fusio/pour` for one of Fusio's own.
    Name(String),
    Placed(PlacedArt),
}

/// A novelty with its place.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PlacedArt {
    /// `pour` for the keyset's `novelties/pour.svg`, `fusio/pour` for one of Fusio's own.
    name: String,
    /// Where on the printed top it hangs.
    #[serde(default = "middle", skip_serializing_if = "is_middle")]
    #[schemars(extend("default" = middle()))]
    at: Anchor,
    /// Then moved to the right and to the front, in millimetres.
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = [0, 0]))]
    offset: [f64; 2],
}

const fn middle() -> Anchor {
    Anchor::Middle
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_middle(at: &Anchor) -> bool {
    *at == middle()
}

impl From<String> for ArtForm {
    fn from(name: String) -> Self {
        Self::Name(name)
    }
}

impl From<PlacedArt> for ArtForm {
    fn from(art: PlacedArt) -> Self {
        Self::Placed(art)
    }
}

impl<'de> Deserialize<'de> for ArtForm {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        string_or_object::<_, String, PlacedArt, _>(deserializer)
    }
}

impl From<ArtForm> for Art {
    fn from(form: ArtForm) -> Self {
        match form {
            ArtForm::Name(name) => name.into(),
            ArtForm::Placed(PlacedArt { name, at, offset }) => Self { name, at, offset },
        }
    }
}

impl From<Art> for ArtForm {
    fn from(art: Art) -> Self {
        if art == Art::from(art.name.clone()) {
            Self::Name(art.name)
        } else {
            let Art { name, at, offset } = art;
            Self::Placed(PlacedArt { name, at, offset })
        }
    }
}
