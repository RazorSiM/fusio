//! Physical material descriptors: textured and metallic ABS, ink processes, clear plastic, grain.
//!
//! A material here is a surface, not a colour: colours come from the keyset's palette. The
//! numbers are physical (micrometres, slopes, refractive indices), so one [`KeycapMaterials`]
//! holds from a whole kit sheet to a 1:1 macro, in any renderer. `Default` is the calibrated set.
//!
//! The relief is meant to be rendered as a bump (it changes the normal, not the geometry). Where
//! a pixel is too wide to show it, [`TopSurface::grain_filter`] turns it into roughness.

use std::f64::consts::PI;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::colour::HexColour;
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

/// Textured ABS: a cap whose top is a field of fine glossy nodules and whose walls are satin.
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
    pub top: TopSurface,
    pub walls: WallSurface,
    /// Share of the diffuse light that scatters inside the plastic, 0 (opaque) to 1.
    pub subsurface_weight: f64,
    /// How far that light travels, in millimetres.
    pub subsurface_radius_mm: f64,
}

impl Default for TexturedAbs {
    fn default() -> Self {
        Self {
            index_of_refraction: 1.54,
            wall_max_normal_z: 0.45,
            top_min_normal_z: 0.80,
            top: TopSurface::default(),
            walls: WallSurface::default(),
            subsurface_weight: 0.0,
            subsurface_radius_mm: 0.6,
        }
    }
}

/// The texture of a cap's top: nodules (round domes) scattered over a flatter ground.
///
/// The relief is a sum of three layers, as shares of `nodule_height_um`: nodules `nodule_spacing_um`
/// apart (0.6), nodules at 1.9 times that frequency (0.3), and a smooth noise at 4 times (0.15).
/// Each nodule is a dome `(1 - (r / radius)^2)^2` of random height, 0.35 to 1 of its layer's.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TopSurface {
    /// Microfacet roughness (GGX, perceptual, 0 to 1) of the ground between the nodules.
    pub ground_roughness: f64,
    /// Microfacet roughness of the nodules: glossier, so each can catch a glint.
    pub nodule_roughness: f64,
    /// Mean distance between neighbouring nodules, in micrometres.
    pub nodule_spacing_um: f64,
    /// Height of the texture, in micrometres: what its layers take their shares of.
    pub nodule_height_um: f64,
    /// A nodule's radius as a share of the spacing: 0.5 leaves gaps between them, 0.7 overlaps.
    pub nodule_radius_ratio: f64,
}

impl Default for TopSurface {
    fn default() -> Self {
        Self {
            ground_roughness: 0.35,
            nodule_roughness: 0.10,
            nodule_spacing_um: 120.0,
            nodule_height_um: 14.0,
            nodule_radius_ratio: 0.4,
        }
    }
}

/// The satin texture of a cap's walls: a fine grain and a slow waviness that breaks up reflections.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WallSurface {
    /// Microfacet roughness (GGX, perceptual, 0 to 1).
    pub roughness: f64,
    /// Feature size of the grain, in micrometres.
    pub grain_size_um: f64,
    /// Peak-to-valley depth of the grain, in micrometres.
    pub grain_depth_um: f64,
    /// Feature size of the waviness, in micrometres.
    pub wave_size_um: f64,
    /// Peak-to-valley depth of the waviness, in micrometres.
    pub wave_depth_um: f64,
}

impl Default for WallSurface {
    fn default() -> Self {
        Self {
            roughness: 0.45,
            grain_size_um: 40.0,
            grain_depth_um: 1.5,
            wave_size_um: 500.0,
            wave_depth_um: 0.8,
        }
    }
}

/// Metallic ABS: aluminium flakes in the resin, under the same moulded surface.
///
/// The palette colour stays the body's exact colour. The flakes add a mirror-like lobe on top of
/// it that only light from the right angle reaches, and the melt's flow leaves its marks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetallicAbs {
    pub flakes: Flakes,
    pub marbling: Marbling,
    pub weld_lines: WeldLines,
}

/// The aluminium flakes, moulded nearly flat to the surface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Flakes {
    /// Mean distance between neighbouring flakes, in micrometres.
    pub spacing_um: f64,
    /// Share of the flakes near enough the surface to glint, 0 to 1.
    pub visible_share: f64,
    /// Largest random tilt of a flake off the surface, as a slope (the tangent of the angle).
    pub max_tilt_slope: f64,
    /// Microfacet roughness (GGX, perceptual, 0 to 1) of a flake's reflection.
    pub roughness: f64,
    /// Strength of a flake's reflection, 0 to 1.
    pub reflectance: f64,
    /// How far the plastic's colour, at full brightness, tints the reflection: 0 is bare
    /// aluminium, 1 the full tint.
    pub tint: f64,
}

impl Default for Flakes {
    fn default() -> Self {
        Self {
            spacing_um: 45.0,
            visible_share: 0.8,
            max_tilt_slope: 0.25,
            roughness: 0.2,
            reflectance: 1.0,
            tint: 0.8,
        }
    }
}

/// Swirls the melt's flow leaves: patches where the flakes lean the same way, light or dark as
/// the light moves.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Marbling {
    /// Size of a patch, in micrometres.
    pub patch_size_um: f64,
    /// Largest shared lean of a patch's flakes, as a slope (the tangent of the angle).
    pub max_tilt_slope: f64,
}

impl Default for Marbling {
    fn default() -> Self {
        Self {
            patch_size_um: 2000.0,
            max_tilt_slope: 0.34,
        }
    }
}

/// Thin dark lines where two fronts of the melt met and the flakes stand on edge. They run along
/// the borders of large irregular cells, faint on most caps and marked on a few.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeldLines {
    /// Size of the cells the lines bound, in micrometres.
    pub cell_size_um: f64,
    /// Width of a line, in micrometres.
    pub width_um: f64,
    /// How much darker the body is on the strongest line, 0 to 1. No flake glints there.
    pub darkening: f64,
}

impl Default for WeldLines {
    fn default() -> Self {
        Self {
            cell_size_um: 9000.0,
            width_um: 25.0,
            darkening: 0.3,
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
    /// Width of the groove, as the range of ink coverage (0 to 1) it spans, centred on 0.5.
    pub seam_coverage_width: f64,
    /// Depth of the groove, in micrometres; 0 is flush, with no visible seam.
    pub seam_depth_um: f64,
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

/// How to render a top's texture through pixels of one size.
///
/// A pixel that covers several nodules cannot show them: rendered as a bump there, they are one
/// random glint a pixel, which is noise. A camera sees their average, a softer highlight. So the
/// bump fades out as nodules shrink to a pixel, and the slopes it loses become roughness.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrainFilter {
    /// Multiplies the height of the top's texture: 1 as modelled, 0 gone.
    pub bump_scale: f64,
    /// The roughness that stands for the slopes the bump lost, to fold into the top's own as
    /// `min(1, (roughness^4 + added_roughness^4)^(1/4))`.
    pub added_roughness: f64,
}

impl GrainFilter {
    /// The texture as modelled.
    pub const UNFILTERED: Self = Self {
        bump_scale: 1.0,
        added_roughness: 0.0,
    };

    /// A surface's roughness with the lost slopes folded in. The variances of the slopes add up,
    /// and each goes as the fourth power of its roughness.
    #[must_use]
    pub fn fold_into(self, roughness: f64) -> f64 {
        let variance = roughness.powi(4) + self.added_roughness.powi(4);
        variance.powf(0.25).min(1.0)
    }
}

/// Pixels a nodule spans where its bump is gone, and from where it is whole. At about a pixel
/// each, nodules still read as a fine sand, so they stay whole down to there.
const BUMP_FADE_PIXELS: (f64, f64) = (0.55, 1.1);

/// The two nodule layers of [`TopSurface`] have the slopes of one layer this much of the full
/// height tall. Slope variance goes as (height x frequency)^2 and the mean square of a random
/// height in 0.35 to 1 is 0.491, so it is the root of (0.6^2 + (0.3 x 1.9)^2) x 0.491. The noise
/// layer is left out.
const LAYERED_HEIGHT_RATIO: f64 = 0.58;

impl TopSurface {
    /// How to render this texture through pixels `pixel_um` micrometres wide on the cap: the
    /// width of the camera's field there over the image's width in pixels. 0 leaves it as
    /// modelled, and infinity gives the look from afar.
    #[must_use]
    pub fn grain_filter(&self, pixel_um: f64) -> GrainFilter {
        if pixel_um <= 0.0 {
            return GrainFilter::UNFILTERED;
        }
        let (gone, whole) = BUMP_FADE_PIXELS;
        let nodule_pixels = self.nodule_spacing_um / pixel_um;
        let fade = ((nodule_pixels - gone) / (whole - gone)).clamp(0.0, 1.0);
        let bump_scale = fade * fade * (3.0 - 2.0 * fade);

        let modelled = nodule_slope_variance(
            self.nodule_spacing_um,
            self.nodule_height_um * LAYERED_HEIGHT_RATIO,
            self.nodule_radius_ratio,
        );
        // The bump keeps bump_scale^2 of its slope variance. A GGX lobe of roughness r has slope
        // variance r^4 (both axes together), so the rest is the roughness of its fourth root.
        let lost = modelled * (1.0 - bump_scale * bump_scale);
        GrainFilter {
            bump_scale,
            added_roughness: lost.powf(0.25).min(1.0),
        }
    }
}

/// The mean squared slope, both axes together, of a layer of nodules.
///
/// Over one dome `height (1 - (r / radius)^2)^2` the squared slope integrates to
/// `4 pi / 3 height^2`, whatever its radius, and each nodule has a cell of `spacing^2`. Domes
/// wider than their cell overlap, and only the cell's share of each counts.
fn nodule_slope_variance(spacing: f64, height: f64, radius_ratio: f64) -> f64 {
    let cell_share = (1.0 / (PI * radius_ratio * radius_ratio)).min(1.0);
    4.0 * PI / 3.0 * (height / spacing).powi(2) * cell_share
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

        json["textured_abs"]["top"]["shininess"] = 1.0.into();
        assert!(!validator.is_valid(&json));
        assert!(serde_json::from_value::<KeycapMaterials>(json).is_err());
    }

    #[test]
    fn golden_grain_filter_values() {
        let top = TopSurface::default();
        for (pixel_um, bump_scale, added_roughness) in [
            (0.0, 1.0, 0.0),
            (30.0, 1.0, 0.0),
            (109.0, 1.0, 0.0),
            (110.0, 0.999_189_415_436, 0.074_665_952_917),
            (120.0, 0.912_847_483_095, 0.237_793_299_688),
            (150.0, 0.432_006_010_518, 0.353_412_323_368),
            (180.0, 0.115_897_264_658, 0.370_886_717_877),
            (219.0, 0.0, 0.372_142_734_009),
            (f64::INFINITY, 0.0, 0.372_142_734_009),
        ] {
            let filter = top.grain_filter(pixel_um);
            assert_close(filter.bump_scale, bump_scale, 1e-9);
            assert_close(filter.added_roughness, added_roughness, 1e-9);
        }
        let afar = top.grain_filter(2000.0);
        assert_close(
            afar.fold_into(top.ground_roughness),
            0.429_993_017_757,
            1e-9,
        );
    }

    #[test]
    fn slope_variance_matches_a_numerical_integral_of_the_dome() {
        // The summed squared slope of one dome over its disc, by the midpoint rule.
        let (spacing, height, radius_ratio) = (50.0, 14.0, 0.3);
        let radius = radius_ratio * spacing;
        let steps = 10_000;
        let dr = radius / f64::from(steps);
        let integral: f64 = (0..steps)
            .map(|i| {
                let r = (f64::from(i) + 0.5) * dr;
                let slope = 4.0 * height * r * (1.0 - (r / radius).powi(2)) / radius.powi(2);
                slope.powi(2) * 2.0 * PI * r * dr
            })
            .sum();
        let variance = nodule_slope_variance(spacing, height, radius_ratio);
        assert_close(variance, integral / spacing.powi(2), 1e-6);

        // Overlapping domes: wider than their cell by pi 0.6^2.
        let overlapping = nodule_slope_variance(spacing, height, 0.6);
        assert_close(overlapping, variance / (PI * 0.36), 1e-12);
    }

    #[test]
    fn wider_pixels_only_ever_move_bump_into_roughness() {
        let top = TopSurface::default();
        let filters: Vec<_> = (0..60)
            .map(|i| top.grain_filter(5.0 * f64::from(i)))
            .collect();
        for pair in filters.windows(2) {
            assert!(pair[1].bump_scale <= pair[0].bump_scale);
            assert!(pair[1].added_roughness >= pair[0].added_roughness);
        }
    }

    #[test]
    fn roughness_never_passes_one() {
        let craggy = TopSurface {
            nodule_height_um: 5000.0,
            ..TopSurface::default()
        };
        let filter = craggy.grain_filter(1e5);
        assert_close(filter.added_roughness, 1.0, 1e-12);
        assert_close(filter.fold_into(0.9), 1.0, 1e-12);
        assert_close(GrainFilter::UNFILTERED.fold_into(0.3), 0.3, 1e-12);
    }
}
