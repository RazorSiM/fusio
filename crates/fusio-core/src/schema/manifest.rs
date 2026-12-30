//! `manifest.json`: everything a renderer needs, resolved.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::{NameMap, SchemaVersion};
use crate::colour::HexColour;
use crate::material::{Finish, GrainFilter, InkProcess, KeycapMaterials};
use crate::profile::SculptRow;
use crate::registry::registry;

/// What `fusio export` hands to a renderer, everything resolved: no other file of the keyset is
/// needed, only the images and meshes named here, whose paths are relative to this file.
///
/// Lengths are millimetres in a right-handed frame: x to the right, y to the back, z up, so the
/// front of a cap, where the typist sits, is towards -y. A `matrix` is a list of rows and moves
/// points as columns: its last column is the translation and its last row 0, 0, 0, 1. UVs have
/// their origin at the bottom left, u to the right and v up (glTF stores v the other way round,
/// and its importers turn it back), and a UV rectangle is `[u0, v0, u1, v1]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Fusio build manifest")]
pub struct Manifest {
    /// Where this file's JSON Schema is, for editors.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: SchemaVersion,
    /// What wrote this file.
    pub tool: Tool,
    /// The SHA-256 of everything that went in, as 64 hexadecimal digits: equal for equal builds.
    #[schemars(regex(pattern = "^[0-9a-f]{64}$"))]
    pub fingerprint: String,
    /// The keyset's name.
    pub name: String,
    /// The name as files carry it: lower-case letters, digits and hyphens.
    pub slug: String,
    /// The keyset's colours, in its order.
    pub palette: Vec<ResolvedColour>,
    /// The colour behind the caps on a kit sheet.
    pub backdrop: ResolvedColour,
    /// The keyset's styles, by the name caps refer to them with.
    pub styles: NameMap<ResolvedStyle>,
    /// The surfaces of the plastics and inks, whatever their colours.
    pub materials: KeycapMaterials,
    /// The image with every legend.
    pub atlas: Atlas,
    /// The cap meshes, by the id caps refer to them with: one for each distinct cap.
    pub meshes: NameMap<CapMesh>,
    /// The kits laid out flat. Left out if they were not exported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit_sheet: Option<KitSheet>,
    /// The keyboards wearing the kits' caps.
    pub placements: Vec<PlacedLayout>,
}

/// The program that wrote a manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub name: String,
    pub version: String,
}

/// A colour in the forms renderers want, with its plastic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolvedColour {
    /// Its name in the palette. Left out if it is not from there: a novelty's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The colour, gamma-encoded sRGB.
    pub hex: HexColour,
    /// The same colour as linear light with sRGB primaries, 0 to 1.
    pub linear_rgb: [f64; 3],
    /// The plastic. A printed ink is `solid` even in a metallic colour.
    pub finish: Finish,
}

impl ResolvedColour {
    #[must_use]
    pub fn new(name: Option<String>, hex: HexColour, finish: Finish) -> Self {
        Self {
            name,
            hex,
            linear_rgb: hex.to_linear(),
            finish,
        }
    }
}

/// A style's colours, and how its inks are made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolvedStyle {
    /// The cap's colour.
    pub cap: ResolvedColour,
    pub inks: Inks,
}

/// The three inks of a cap, each the colour of one channel of the legend atlas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inks {
    /// The main legend: the atlas's red channel.
    pub legend: ResolvedInk,
    /// The first sublegend: the green channel.
    pub sub: ResolvedInk,
    /// The second sublegend: the blue channel.
    pub sub2: ResolvedInk,
}

/// An ink's colour, and how it is made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolvedInk {
    pub colour: ResolvedColour,
    pub process: InkProcess,
}

/// The legend atlas: how much of each ink covers a point, as plain numbers, not a colour. Red is
/// the legend, green the first sublegend, blue the second.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Atlas {
    /// The PNG file.
    pub image: String,
    /// Its width and height, in pixels.
    pub size_px: [u32; 2],
    /// How many of its pixels cover a millimetre of cap.
    pub px_per_mm: f64,
}

/// The mesh of one distinct cap. It stands on z = 0, the middle of its footprint at the origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapMesh {
    /// The `.glb` file: in metres with y up, as glTF is, so an importer brings it back upright.
    pub file: String,
    /// The mesh's node in that file.
    pub node: String,
    /// The cap: `<profile> <row> <width>[x<height>]u [shape] [homing] [window]`.
    pub spec: String,
    /// The printed top, seen from above: left, front, right and back edge. Its canonical UVs run
    /// from (0, 0) at the front left to (1, 1) at the back right.
    pub top_rect_mm: [f64; 4],
    /// What each of the mesh's materials stands for, in the file's order.
    pub material_slots: Vec<MaterialSlot>,
}

registry! {
    /// A part of a cap mesh with a material of its own.
    pub enum MaterialSlot ("material slot") {
        /// The cap itself: its style's plastic, with the legend.
        Keycap = "keycap",
        /// A clear second piece: an indicator window or a relegendable cap's lid.
        Clear = "clear",
    }
}

/// A cap where it stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapInstance {
    /// A name no other cap here has: `base.Shift`, and `base.Shift.2` for the second.
    pub name: String,
    /// The kit it is from, by file name. Left out for a cap a placement made up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<String>,
    /// Its mesh, one of `meshes`.
    pub mesh: String,
    /// Its style, one of `styles`.
    pub style: String,
    /// The id of its legend.
    pub legend: String,
    /// Its sculpt row.
    pub row: SculptRow,
    /// The novelty it prints instead of its legend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    /// Where its legend is. Left out for a blank cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend_uv: Option<LegendUv>,
    /// Where the plastics inside it are, in the same inks. `cap` is beyond the printed top: the UVs of
    /// an inside start at 2. Left out for a cap that is not hollow, and for one that is the cap's
    /// plastic throughout, as nothing of its legend is moulded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underside_uv: Option<LegendUv>,
    /// The inks to use instead of its style's: a novelty brings its own colours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inks: Option<Inks>,
    /// What the melt left on it where it flowed. Left out for a cap that is not metallic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow_marks: Option<FlowMarks>,
    /// From the mesh's frame to where the cap stands.
    pub matrix: [[f64; 4]; 4],
    /// On a kit sheet, its footprint before it is turned: x, y, width and height in units of
    /// 19.05 mm, y down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_rect: Option<[f64; 4]>,
}

/// Where a cap's legend is: one rectangle on the cap and the same one in the atlas. Nothing is
/// printed outside it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LegendUv {
    /// In the mesh's canonical UVs.
    pub cap: [f64; 4],
    /// In the atlas's UVs.
    pub atlas: [f64; 4],
}

/// Where fronts of the melt met on a metallic cap, always the same for the same cap. All places are
/// in millimetres in the mesh's frame. What the marks look like is in the materials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowMarks {
    /// Behind the legend, the strongest first: at most four, and none on a cap without a doubleshot
    /// legend.
    pub lines: Vec<FlowLine>,
    /// At the foot of the front wall, to the left and to the right of its middle: the melt came in
    /// there, and closed round it.
    pub arcs: [FlowArc; 2],
}

/// A line from the legend to the front, where the melt that had parted round the ink met again. It
/// runs over the front edge and down the wall. It passes under the ink, so it can begin in the
/// counter of a letter and go on below it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowLine {
    /// Where it begins.
    pub from_mm: [f64; 2],
    /// Where it has drifted to. From there it keeps its x.
    pub to_mm: [f64; 2],
    /// The y at which it ends. Left out if it goes on to the foot of the front wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_y_mm: Option<f64>,
    /// How marked it is, 0 to 1.
    pub strength: f64,
}

/// A mark that rises from the foot of the front wall and away from its middle, fading as it does: at a
/// height z it is at x = `foot_x_mm` + `lean` * z.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowArc {
    /// Where it stands on the foot.
    pub foot_x_mm: f64,
    /// How far it leans for each millimetre up: to the left if less than 0.
    pub lean: f64,
    /// How marked it is, 0 to 1.
    pub strength: f64,
}

/// The kits laid out flat on the backdrop, z = 0, and the cameras over them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KitSheet {
    pub caps: Vec<CapInstance>,
    pub cameras: Vec<KitCamera>,
    /// Where to measure rendered colours against the palette.
    pub probes: Vec<Probe>,
}

/// An orthographic camera looking straight down, the back of the caps at the top of its picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KitCamera {
    pub name: String,
    /// The kits it frames, by file name.
    pub kits: Vec<String>,
    /// The x and y of its picture's bottom left corner.
    pub lo_mm: [f64; 2],
    /// The x and y of its picture's top right corner. The frame has the picture's proportions.
    pub hi_mm: [f64; 2],
    /// Its picture's width and height, in pixels.
    pub size_px: [u32; 2],
    /// How to render the caps' grain at the size of its pixels.
    pub grain_filter: GrainFilter,
}

/// A point to measure a rendered colour at: on the flat of a cap's top, clear of ink and homing
/// marks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    /// The cap's name.
    pub cap: String,
    /// The point, on the kit sheet.
    pub point_mm: [f64; 3],
    /// The colour a calibrated render shows there.
    pub reference: HexColour,
}

/// A keyboard wearing caps. It stands on a desk at z = 0, and the typing angle is already in every
/// matrix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlacedLayout {
    /// The placement's name.
    pub name: String,
    /// The layout's name.
    pub layout: String,
    /// How far the plate leans towards the typist, in degrees.
    pub typing_angle_deg: f64,
    pub caps: Vec<CapInstance>,
    /// The keyboard's case, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<CaseMesh>,
    /// The camera that takes its picture. If there are several, the first of them.
    pub camera: PlacedCamera,
    /// All of its cameras, if there are several. A picture from one is called after the placement and
    /// the camera, `desk_front`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cameras: Vec<NamedCamera>,
}

/// One of several cameras of a keyboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedCamera {
    /// Its name in the placement: `front`.
    pub name: String,
    pub camera: PlacedCamera,
}

/// A perspective camera that has the whole keyboard in its picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlacedCamera {
    /// From the camera's frame to where it stands. In its own frame it looks along -z, with x to
    /// the right of its picture and y to the top, as in glTF.
    pub matrix: [[f64; 4]; 4],
    /// Its focal length.
    pub lens_mm: f64,
    /// The part of its sensor that the picture's width covers. The height follows from `size_px`.
    pub sensor_width_mm: f64,
    /// Its picture's width and height, in pixels.
    pub size_px: [u32; 2],
    /// How to render the caps' grain at the size its pixels have in the middle of
    /// the keyboard.
    pub grain_filter: GrainFilter,
}

/// The mesh of a keyboard's case, and where it stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaseMesh {
    /// The `.glb` file, in metres with y up.
    pub file: String,
    /// The mesh's node in that file.
    pub node: String,
    /// From the mesh's frame to where the case stands.
    pub matrix: [[f64; 4]; 4],
}
