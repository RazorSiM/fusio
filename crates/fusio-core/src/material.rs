//! Physical material descriptors: textured and metallic ABS, ink processes, clear plastic, grain.
//!
//! A material here is a surface, not a colour: colours come from the keyset's palette. The
//! numbers are physical (micrometres, slopes, refractive indices), so one [`KeycapMaterials`]
//! holds from a whole kit sheet to a 1:1 macro, in any renderer. [`KeycapMaterials::of`] has the
//! calibrated set of each profile, as their moulds have textures of their own.
//!
//! The relief is meant to be rendered as a bump (it changes the normal, not the geometry). Where
//! a pixel is too wide to show it, [`Grain::filter`] turns it into roughness.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::colour::HexColour;
use crate::profile::ProfileId;
use crate::registry::registry;

registry! {
    /// The plastic of a palette colour.
    #[derive(Default)]
    pub enum Finish ("finish") {
        /// Textured ABS in one opaque colour.
        #[default]
        Solid = "solid",
        /// The same ABS with aluminium flakes in the resin.
        Metallic = "metallic",
    }
}

registry! {
    /// How an ink is put on a cap.
    pub enum InkProcess ("ink process") {
        /// Moulded from its own plastic: flush, with the cap's texture and either finish.
        Doubleshot = "doubleshot",
        /// Printed on the surface: a thin, opaque, matte film, never metallic.
        UvPrint = "uv-print",
    }
}

/// Everything a renderer needs to shade a keycap besides its colours and legend coverage.
///
/// `Default` is the set of the Cherry profile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeycapMaterials {
    /// The moulded surface of every cap and every doubleshot ink, whatever its finish.
    pub textured_abs: TexturedAbs,
    /// What the metallic finish adds to that surface.
    pub metallic_abs: MetallicAbs,
    /// The outline of every ink, whatever its process.
    pub ink_edge: InkEdge,
    /// The joint round a doubleshot ink.
    pub doubleshot: DoubleshotInk,
    /// The film of a printed ink.
    pub uv_print: UvPrintInk,
    /// The clear second piece of a cap: an indicator window or a relegendable cap's lid.
    pub clear: ClearPlastic,
}

impl KeycapMaterials {
    /// The materials of a profile's caps.
    #[must_use]
    pub fn of(profile: ProfileId) -> Self {
        match profile {
            ProfileId::Cherry => Self::default(),
            ProfileId::Sa => Self {
                textured_abs: TexturedAbs::SA,
                doubleshot: DoubleshotInk::SA,
                ..Self::default()
            },
        }
    }
}

/// Textured ABS: a grain all over the cap, deeper and glossier on the top than on the walls.
///
/// The surface normal says which is which. With `z` its component along the cap's upward axis,
/// a point is wall up to `wall_max_normal_z`, top from `top_min_normal_z`, and a smooth step
/// between, so the change falls on the bevel round the top.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TexturedAbs {
    /// Refractive index; it alone sets the strength of the surface's reflection.
    pub index_of_refraction: f64,
    /// The largest upward component of the unit normal that is still all wall.
    pub wall_max_normal_z: f64,
    /// The smallest upward component of the unit normal that is already all top.
    pub top_min_normal_z: f64,
    /// Microfacet roughness (GGX, perceptual, 0 to 1) of the top, between its grain's slopes.
    pub top_roughness: f64,
    /// The same of the walls, which are satin.
    pub wall_roughness: f64,
    pub grain: Grain,
    /// Share of the diffuse light that scatters inside the plastic, 0 (opaque) to 1.
    pub subsurface_weight: f64,
    /// How far that light travels in plastic that absorbs none of it, in millimetres. Pigment stops
    /// it sooner: for a channel of a colour, multiply this by the channel's linear light. So a red
    /// legend looks smoother than the dark cap round it, though both have the same grain.
    pub subsurface_radius_mm: f64,
}

impl TexturedAbs {
    /// The plastic of SA caps: glossier than that of Cherry caps, with a finer and shallower grain,
    /// and walls that are nearly smooth. The top's gloss is measured in photographs, by how wide a
    /// lamp's highlight is in the round dish. The size of the grain is measured as well, and its
    /// depth and the walls are judged by eye.
    const SA: Self = Self {
        index_of_refraction: 1.54,
        wall_max_normal_z: 0.45,
        top_min_normal_z: 0.80,
        top_roughness: 0.22,
        wall_roughness: 0.28,
        grain: Grain {
            dome_spacing_um: [35.0, 70.0, 140.0],
            dome_height_ratio: 0.045,
            wall_share: 0.1,
        },
        subsurface_weight: 1.0,
        subsurface_radius_mm: 1.0,
    };
}

impl Default for TexturedAbs {
    fn default() -> Self {
        Self {
            index_of_refraction: 1.54,
            wall_max_normal_z: 0.45,
            top_min_normal_z: 0.80,
            top_roughness: 0.17,
            wall_roughness: 0.45,
            grain: Grain::default(),
            subsurface_weight: 1.0,
            subsurface_radius_mm: 1.0,
        }
    }
}

/// The moulded texture: round domes of three sizes, packed so that they meet in creases, with no
/// flat ground between them, as macro photographs of moulded caps show it.
///
/// The relief is the sum of a layer for each size. A layer has one point at random in every cube
/// of a grid `dome_spacing_um` wide, and its height is `-dome_height_ratio * d^2 / spacing`, with `d`
/// the distance to the nearest of its points. That is a cellular (Voronoi) texture, squared.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grain {
    /// Mean distance between neighbouring domes of each layer, in micrometres.
    pub dome_spacing_um: [f64; 3],
    /// How far a dome falls over one spacing, as a share of that spacing.
    pub dome_height_ratio: f64,
    /// Height of the relief on the walls, as a share of its height on the top.
    pub wall_share: f64,
}

impl Default for Grain {
    fn default() -> Self {
        Self {
            dome_spacing_um: [50.0, 100.0, 200.0],
            dome_height_ratio: 0.14,
            wall_share: 0.5,
        }
    }
}

/// Metallic ABS: aluminium flakes in the resin, under the same moulded surface.
///
/// Nearly all of its light is mirrored by the flakes: tops shine, and walls that face nothing bright
/// go dark. The palette's colour is what a level top shows, sheen included, so the plastic between
/// the flakes has only what the sheen and the flakes leave of it.
///
/// The melt leaves marks where it flowed. Folds are all over a cap, and where its lines and arcs run
/// is worked out for each cap from its legend: [`FlowMarks`](crate::schema::FlowMarks).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetallicAbs {
    pub sheen: Sheen,
    pub flakes: Flakes,
    pub folds: Folds,
    pub swirls: Swirls,
    pub flow_lines: FlowLines,
}

/// The even shine of the flakes that lie flat under the surface, which are too many and too small to
/// be seen one by one.
///
/// It is the sum of two mirror-like lobes (GGX). The broad one is deeper in colour than the palette
/// and the tight one paler, because its light has passed less pigment: so gold is pale where it is
/// bright and orange where it is dark. Together they have the palette's colour.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sheen {
    /// Share of a level top's light that is sheen, 0 to 1.
    pub share: f64,
    /// Microfacet roughness (GGX, perceptual, 0 to 1) of the broad lobe.
    pub roughness: f64,
    /// Share of the sheen that is in the tight lobe, 0 to 1.
    pub tight_share: f64,
    /// Roughness of the tight lobe.
    pub tight_roughness: f64,
    /// How much of the palette's hue is in the tight lobe: 0 is the grey of the same luminance, 1 the
    /// palette's colour. The broad lobe has as much more as the tight one has less.
    pub tight_tint: f64,
    /// How far the sheen follows the grain of the surface: 0 not at all, 1 as the surface does.
    pub grain_share: f64,
    /// Largest random tilt of the flat flakes, as a slope (the tangent of the angle). Each cell of the
    /// flakes' grid has one.
    pub max_tilt_slope: f64,
}

impl Default for Sheen {
    fn default() -> Self {
        Self {
            share: 0.82,
            roughness: 0.52,
            tight_share: 0.38,
            tight_roughness: 0.34,
            tight_tint: 0.5,
            grain_share: 0.25,
            max_tilt_slope: 0.14,
        }
    }
}

/// The flakes that are tilted, and so glint one by one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Flakes {
    /// Mean distance between neighbouring flakes, in micrometres: one in every cube of a grid that
    /// wide.
    pub spacing_um: f64,
    /// Share of them that is tilted, 0 to 1.
    pub tilted_share: f64,
    /// Largest random tilt of these, as a slope (the tangent of the angle).
    pub max_tilt_slope: f64,
    /// Microfacet roughness (GGX, perceptual, 0 to 1) of a flake's reflection.
    pub roughness: f64,
    /// Strength of the brightest flake's reflection in a white plastic. In another one multiply it by
    /// the root of the colour's luminance, for the pigment dims it.
    pub reflectance: f64,
    /// How rare bright ones are: a flake has a random number from 0 to 1 to the power of this as its
    /// share of `reflectance`.
    pub rarity: f64,
    /// How far the plastic's colour, at full brightness, tints them: 0 is bare aluminium, 1 the full
    /// tint.
    pub tint: f64,
    /// Strength on the side walls, as a share of that elsewhere.
    pub side_wall_share: f64,
    /// What all of them add to a level top on average, as a share of `reflectance`.
    pub mean_share: f64,
}

impl Default for Flakes {
    fn default() -> Self {
        Self {
            spacing_um: 32.0,
            tilted_share: 0.35,
            max_tilt_slope: 0.5,
            roughness: 0.28,
            reflectance: 0.6,
            rarity: 6.0,
            tint: 0.88,
            side_wall_share: 0.6,
            mean_share: 0.035,
        }
    }
}

/// Folds in the melt: long lines side by side, each with a sharp edge on one side that fades to the
/// other. They run to the front on a top and down its front wall, and slant to the front down the
/// side walls, where they show most.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Folds {
    /// Mean distance between two folds, in millimetres.
    pub spacing_mm: f64,
    /// How far they wander, in spacings.
    pub wander: f64,
    /// Over what width they change their place, and over what length, in millimetres.
    pub patch_mm: [f64; 2],
    /// Sine of the angle by which they slant on the side walls, off the upright.
    pub side_wall_slant: f64,
    /// How much brighter and darker the sheen is by them on a top, 0 to 1.
    pub top_contrast: f64,
    /// The same on the front and back walls.
    pub front_wall_contrast: f64,
    /// The same on the side walls.
    pub side_wall_contrast: f64,
    /// Lean of the flakes in them on a top, as a slope (the tangent of the angle).
    pub top_lean_slope: f64,
    /// The same on the side walls.
    pub side_wall_lean_slope: f64,
}

impl Default for Folds {
    fn default() -> Self {
        Self {
            spacing_mm: 3.8,
            wander: 2.6,
            patch_mm: [5.0, 14.0],
            side_wall_slant: 0.55,
            top_contrast: 0.05,
            front_wall_contrast: 0.06,
            side_wall_contrast: 0.26,
            top_lean_slope: 0.012,
            side_wall_lean_slope: 0.05,
        }
    }
}

/// Swirls on a top: folds that are finer and softer than [`Folds`], and dark. Most of them are in front
/// of the legend, on either side of the lines where the melt met again.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Swirls {
    /// Mean distance between two of them, in millimetres.
    pub spacing_mm: f64,
    /// How far they wander, in spacings.
    pub wander: f64,
    /// Over what width they change their place, and over what length, in millimetres.
    pub patch_mm: [f64; 2],
    /// How much of the sheen the darkest takes away, 0 to 1.
    pub contrast: f64,
    /// How far from a line behind the legend they are at their strongest, in millimetres.
    pub wake_width_mm: f64,
    /// How strong they are elsewhere on the top, as a share of that.
    pub elsewhere_share: f64,
}

impl Default for Swirls {
    fn default() -> Self {
        Self {
            spacing_mm: 1.6,
            wander: 2.4,
            patch_mm: [3.5, 9.0],
            contrast: 0.5,
            wake_width_mm: 3.2,
            elsewhere_share: 0.4,
        }
    }
}

/// What the lines and arcs of a cap's [`FlowMarks`](crate::schema::FlowMarks) look like: dark
/// hairlines where two fronts of the melt met, with a soft lean of the flakes on either side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FlowLines {
    /// Half the width of a line behind the legend, in micrometres: `exp(-(d / width)^2)` is how much
    /// of it there is at a distance `d` from its middle.
    pub line_width_um: f64,
    /// The same of an arc at the foot of the front wall.
    pub arc_width_um: f64,
    /// How strong an arc is beside a line.
    pub arc_share: f64,
    /// How high the arcs reach, in millimetres above the foot.
    pub arc_height_mm: f64,
    /// How much of the sheen and of the flakes' glints the strongest line takes away, 0 to 1.
    pub sheen_loss: f64,
    /// How much darker the plastic between them is on it, 0 to 1.
    pub darkening: f64,
    /// How far from a line the flakes lean most, in millimetres.
    pub fold_width_mm: f64,
    /// How much they lean, as a slope (the tangent of the angle).
    pub fold_lean_slope: f64,
    /// How far a line wanders to either side of its way, in millimetres.
    pub wander_mm: f64,
    /// Over what length it does so, in millimetres.
    pub wander_length_mm: f64,
}

impl Default for FlowLines {
    fn default() -> Self {
        Self {
            line_width_um: 32.0,
            arc_width_um: 90.0,
            arc_share: 0.9,
            arc_height_mm: 5.5,
            sheen_loss: 0.8,
            darkening: 0.55,
            fold_width_mm: 0.45,
            fold_lean_slope: 0.25,
            wander_mm: 1.9,
            wander_length_mm: 13.3,
        }
    }
}

/// An ink's outline on the cap: a little soft and uneven, at any legend atlas resolution.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InkEdge {
    /// Width of the soft ramp from cap colour to ink colour, in micrometres.
    pub blur_um: f64,
    /// How far the outline wanders off the artwork, over about 0.1 mm along it, in micrometres.
    pub wobble_um: f64,
}

impl Default for InkEdge {
    fn default() -> Self {
        Self {
            blur_um: 70.0,
            wobble_um: 15.0,
        }
    }
}

/// The hairline groove where a doubleshot ink's plastic meets the cap's.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DoubleshotInk {
    /// Width of the groove, as the range of ink coverage (0 to 1) it spans, centred on 0.5. The
    /// coverage goes from 0 to 1 over the ink edge's `blur_um`, so 1 is a groove of that width.
    pub seam_coverage_width: f64,
    /// Depth of the groove, in micrometres; 0 is flush, with no visible seam.
    pub seam_depth_um: f64,
}

impl DoubleshotInk {
    /// The joint of SA caps: in a glare, legends of nearly the cap's colour show by it alone.
    const SA: Self = Self {
        seam_coverage_width: 1.0,
        seam_depth_um: 4.0,
    };
}

impl Default for DoubleshotInk {
    fn default() -> Self {
        Self {
            seam_coverage_width: 0.35,
            seam_depth_um: 0.0,
        }
    }
}

/// A UV-printed ink: a thin matte film that follows the texture under it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UvPrintInk {
    /// Microfacet roughness (GGX, perceptual, 0 to 1).
    pub roughness: f64,
    /// Thickness of the film over the surface, in micrometres.
    pub height_um: f64,
    /// How much of the texture under it the film levels out: 0 none, 1 all.
    pub texture_fill: f64,
}

impl Default for UvPrintInk {
    fn default() -> Self {
        Self {
            roughness: 0.50,
            height_um: 2.0,
            texture_fill: 0.1,
        }
    }
}

/// Clear plastic (acrylic): fully transmissive, polished, no texture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClearPlastic {
    /// Colour of the light it lets through.
    pub tint: HexColour,
    /// Microfacet roughness (GGX, perceptual, 0 to 1).
    pub roughness: f64,
    /// Refractive index.
    pub index_of_refraction: f64,
}

impl Default for ClearPlastic {
    fn default() -> Self {
        Self {
            tint: HexColour::new(0xFF, 0xFF, 0xFF),
            roughness: 0.03,
            index_of_refraction: 1.49,
        }
    }
}

/// How to render the grain through pixels of one size.
///
/// A dome about as wide as a pixel is one glint there or none, which is the shimmer of the real
/// plastic. Of domes much smaller than that a pixel shows the average, a softer highlight, and
/// rendered as a bump they are only noise. So each layer's bump fades out as its domes shrink within
/// a pixel, and the slopes it loses become roughness.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrainFilter {
    /// Multiplies the height of each layer of the grain: 1 as modelled, 0 gone.
    pub bump_scale: [f64; 3],
    /// The roughness that stands for the slopes the bump lost, to fold into the top's own as
    /// `min(1, (roughness^4 + added_roughness^4)^(1/4))`. For the walls, first multiply it by the
    /// root of the grain's `wall_share`.
    pub added_roughness: f64,
}

impl GrainFilter {
    /// The grain as modelled.
    pub const UNFILTERED: Self = Self {
        bump_scale: [1.0; 3],
        added_roughness: 0.0,
    };

    /// The top's roughness with the lost slopes folded in. The variances of the slopes add up, and
    /// each goes as the fourth power of its roughness.
    #[must_use]
    pub fn fold_into(self, roughness: f64) -> f64 {
        let variance = roughness.powi(4) + self.added_roughness.powi(4);
        variance.powf(0.25).min(1.0)
    }
}

/// Pixels a dome spans where its bump is gone, and from where it is whole. Even three domes to
/// a pixel's width do not even out: without their bump, more than a third of the shimmer goes.
const BUMP_FADE_PIXELS: (f64, f64) = (0.1, 0.25);

/// The mean squared slope, both axes together, of a layer whose domes fall by one spacing over one
/// spacing: four times the mean square of the level distance to the nearest point.
const DOME_SLOPE_VARIANCE: f64 = 0.80;

impl Grain {
    /// How to render this grain through pixels `pixel_um` micrometres wide on the cap: the width of
    /// the camera's field there over the image's width in pixels. 0 leaves it as modelled, and
    /// infinity gives the look from afar.
    #[must_use]
    pub fn filter(&self, pixel_um: f64) -> GrainFilter {
        if pixel_um <= 0.0 {
            return GrainFilter::UNFILTERED;
        }
        let (gone, whole) = BUMP_FADE_PIXELS;
        let bump_scale = self.dome_spacing_um.map(|spacing| {
            let fade = ((spacing / pixel_um - gone) / (whole - gone)).clamp(0.0, 1.0);
            fade * fade * (3.0 - 2.0 * fade)
        });
        // A layer keeps bump_scale^2 of its slope variance, which is the same for each. A GGX lobe
        // of roughness r has slope variance r^4 (both axes together), so the rest is the roughness
        // of its fourth root.
        let layer = DOME_SLOPE_VARIANCE * self.dome_height_ratio.powi(2);
        let lost: f64 = bump_scale.iter().map(|b| layer * (1.0 - b * b)).sum();
        GrainFilter {
            bump_scale,
            added_roughness: lost.powf(0.25).min(1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(got: f64, want: f64, tolerance: f64) {
        assert!((got - want).abs() < tolerance, "{got} is not {want}");
    }

    #[test]
    fn enums_use_their_schema_names() {
        assert_eq!(
            serde_json::to_value((Finish::ALL, InkProcess::ALL)).unwrap(),
            serde_json::json!([["solid", "metallic"], ["doubleshot", "uv-print"]])
        );
        assert_eq!(Finish::default(), Finish::Solid);
        assert!(serde_json::from_str::<InkProcess>(r#""print""#).is_err());
    }

    #[test]
    fn the_calibrated_set_round_trips_and_matches_its_schema() {
        let materials = KeycapMaterials::default();
        let mut json = serde_json::to_value(materials).unwrap();
        let schema = schemars::schema_for!(KeycapMaterials);
        let validator = jsonschema::validator_for(schema.as_value()).unwrap();
        assert!(validator.is_valid(&json));
        assert_eq!(
            serde_json::from_value::<KeycapMaterials>(json.clone()).unwrap(),
            materials
        );

        json["textured_abs"]["grain"]["shininess"] = 1.0.into();
        assert!(!validator.is_valid(&json));
        assert!(serde_json::from_value::<KeycapMaterials>(json).is_err());
    }

    #[test]
    fn each_profile_has_plastic_of_its_own() {
        assert_eq!(
            KeycapMaterials::of(ProfileId::Cherry),
            KeycapMaterials::default()
        );
        let afar = |profile| {
            let plastic = KeycapMaterials::of(profile).textured_abs;
            let filter = plastic.grain.filter(f64::INFINITY);
            filter.fold_into(plastic.top_roughness)
        };
        assert_close(afar(ProfileId::Cherry), 0.467_764_946_049, 1e-9);
        // A lamp's highlight in the dish of a cap like that is as wide as in the photographs.
        assert_close(afar(ProfileId::Sa), 0.291_320_952_467, 1e-9);
    }

    #[test]
    fn golden_grain_filter_values() {
        let plastic = TexturedAbs::default();
        for (pixel_um, bump_scale, added_roughness) in [
            (0.0, [1.0, 1.0, 1.0], 0.0),
            (200.0, [1.0, 1.0, 1.0], 0.0),
            (320.0, [0.316_406_250_000, 1.0, 1.0], 0.344_654_155_630),
            (500.0, [0.0, 0.740_740_740_741, 1.0], 0.388_397_163_390),
            (800.0, [0.0, 0.074_074_074_074, 1.0], 0.420_528_790_550),
            (1250.0, [0.0, 0.0, 0.352_000_000_000], 0.460_826_408_437),
            (f64::INFINITY, [0.0; 3], 0.465_711_356_301),
        ] {
            let filter = plastic.grain.filter(pixel_um);
            for (got, want) in filter.bump_scale.into_iter().zip(bump_scale) {
                assert_close(got, want, 1e-9);
            }
            assert_close(filter.added_roughness, added_roughness, 1e-9);
        }
        let afar = plastic.grain.filter(2000.0);
        assert_close(
            afar.fold_into(plastic.top_roughness),
            0.467_764_946_049,
            1e-9,
        );
    }

    #[test]
    fn slope_variance_matches_domes_round_random_points() {
        // Even numbers in 0 to 1, always the same (SplitMix64).
        let mut state = 7_u64;
        let mut random = || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
        };
        // Within the middle one of 5 x 5 x 5 cubes with a point in each, the slope of -d^2.
        let places = 20_000;
        let sum: f64 = (0..places)
            .map(|_| {
                let here = [0.0; 3].map(|_| 2.0 + random());
                let offsets = (0..125).map(|i| {
                    let cube = [i % 5, i / 5 % 5, i / 25].map(f64::from);
                    let point = cube.map(|low| low + random());
                    [0, 1, 2].map(|axis| here[axis] - point[axis])
                });
                let length = |v: &[f64; 3]| v.iter().map(|x| x * x).sum::<f64>();
                let nearest = offsets.min_by(|a, b| length(a).total_cmp(&length(b)));
                let [x, y, _] = nearest.unwrap();
                4.0 * (x * x + y * y)
            })
            .sum();
        assert_close(sum / f64::from(places), DOME_SLOPE_VARIANCE, 0.02);
    }

    #[test]
    fn wider_pixels_only_ever_move_bump_into_roughness() {
        let grain = Grain::default();
        let filters: Vec<_> = (0..100)
            .map(|i| grain.filter(10.0 * f64::from(i)))
            .collect();
        for pair in filters.windows(2) {
            let mut layers = pair[0].bump_scale.iter().zip(pair[1].bump_scale);
            assert!(layers.all(|(narrow, wide)| wide <= *narrow));
            assert!(pair[1].added_roughness >= pair[0].added_roughness);
        }
    }

    #[test]
    fn roughness_never_passes_one() {
        let craggy = Grain {
            dome_height_ratio: 50.0,
            ..Grain::default()
        };
        let filter = craggy.filter(1e5);
        assert_close(filter.added_roughness, 1.0, 1e-12);
        assert_close(filter.fold_into(0.9), 1.0, 1e-12);
        assert_close(GrainFilter::UNFILTERED.fold_into(0.3), 0.3, 1e-12);
    }
}
