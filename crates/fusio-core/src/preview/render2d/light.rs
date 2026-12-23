//! The light on the caps: one soft lamp at the back left, and how plastic answers it.
//!
//! All of it is worked out in linear light. What a surface sends up to the eye is its own colour,
//! as strongly as it faces the lamp, and a little of the lamp's white on top. The second part is
//! what makes a black cap readable, which has hardly any colour to be shaded.
//!
//! The level middle of a cap's top shows exactly the palette's colour.

use glam::{DVec2, DVec3, FloatExt, Vec3Swizzles};

use crate::colour::{HexColour, linear_to_srgb};
use crate::material::Finish;
use crate::schema::ResolvedColour;

/// Where the lamp is, seen from the caps (x to the right, y to the back, z up).
const LAMP: DVec3 = DVec3::new(-0.32, 0.50, 0.80);

/// The share of a colour that shows where no lamp shines.
const AMBIENT: f64 = 0.30;

/// How far round an edge the soft light reaches, as the cosine it adds.
const WRAP: f64 = 0.45;

/// The light that a wall mirrors at most, as it is seen at a low angle: that of the lamp's side.
const WALL_GLOSS: f64 = 0.07;

/// The light that a rounded edge mirrors at most, where it faces the lamp.
const EDGE_GLOSS: f64 = 0.10;

/// What a finish mirrors on a top, which is rough and so spreads it widely.
struct Sheen {
    strength: f64,
    /// How quickly it falls off as the surface turns away.
    focus: i32,
    /// How much of the plastic's own colour is in it, from 0 for the white of the lamp.
    tint: f64,
}

const fn sheen(finish: Finish) -> Sheen {
    match finish {
        Finish::Solid => Sheen {
            strength: 0.035,
            focus: 10,
            tint: 0.0,
        },
        // The flakes mirror far more, in their own colour.
        Finish::Metallic => Sheen {
            strength: 0.55,
            focus: 12,
            tint: 0.75,
        },
    }
}

/// A plastic under the lamp.
#[derive(Debug, Clone, Copy)]
pub struct Shading {
    /// The direction to the lamp, as the cap sees it.
    lamp: DVec3,
    own: [f64; 3],
    finish: Finish,
}

impl Shading {
    /// Of a cap that is turned clockwise by some degrees: to it, the lamp has turned the other way.
    pub fn new(colour: &ResolvedColour, turned_deg: f64) -> Self {
        let turned = DVec2::from_angle(turned_deg.to_radians()).rotate(LAMP.xy());
        Self {
            lamp: turned.extend(LAMP.z).normalize(),
            own: colour.linear_rgb,
            finish: colour.finish,
        }
    }

    /// From above, the direction that the light comes from.
    pub fn from(&self) -> DVec2 {
        self.lamp.xy().normalize()
    }

    /// The plastic's own colour, linear, with a share of the light.
    pub fn dimmed(&self, share: f64) -> [f64; 3] {
        self.own.map(|own| own * share)
    }

    /// How brightly the lamp lights a surface.
    fn lit(&self, normal: DVec3) -> f64 {
        AMBIENT + (1.0 - AMBIENT) * (normal.dot(self.lamp) + WRAP).max(0.0)
    }

    /// The colour of a wall.
    pub fn wall(&self, normal: DVec3) -> [f64; 3] {
        let share = self.lit(normal) / self.lit(DVec3::Z);
        self.own.map(|own| own * share + self.wall_gloss(normal))
    }

    /// The colour of a rounded edge where it has a normal: at 0 that of the wall under it, at 1
    /// that of a top, which shows its own where it faces `level`.
    pub fn edge(&self, normal: DVec3, t: f64, level: DVec3) -> [f64; 3] {
        let Sheen {
            strength,
            focus,
            tint,
        } = sheen(self.finish);
        let mirror = (self.lamp + DVec3::Z).normalize();
        let mirrored = |n: DVec3| strength * n.dot(mirror).max(0.0).powi(focus);
        let sheen = t * (mirrored(normal) - mirrored(level));
        // The palette's colour has no white in it that could be missing.
        let tint = if sheen < 0.0 { 1.0 } else { tint };
        let share = self.lit(normal) / self.lit(DVec3::Z).lerp(self.lit(level), t);
        let gloss = self.wall_gloss(normal) + 4.0 * t * (1.0 - t) * self.edge_gloss(normal);
        self.own
            .map(|own| own * share + sheen * (1.0 - tint * (1.0 - own)) + gloss)
    }

    /// The colour of something small and round that stands on a top.
    pub fn bump(&self, normal: DVec3) -> [f64; 3] {
        let share = self.lit(normal) / self.lit(DVec3::Z);
        self.own.map(|own| own * share + self.edge_gloss(normal))
    }

    fn edge_gloss(&self, normal: DVec3) -> f64 {
        EDGE_GLOSS * normal.dot(self.lamp).max(0.0).powi(4)
    }

    fn wall_gloss(&self, normal: DVec3) -> f64 {
        let towards = normal.xy().dot(self.from()).max(0.0);
        WALL_GLOSS * (1.0 - normal.z).max(0.0).powi(3) * (0.1 + 0.9 * towards)
    }
}

/// A linear colour as it is encoded in files, not rounded. Each channel is from 0 to 1.
pub fn encoded(linear: [f64; 3]) -> [f64; 3] {
    linear.map(|channel| linear_to_srgb(channel).clamp(0.0, 1.0))
}

/// A linear colour as it is written.
pub fn hex(linear: [f64; 3]) -> HexColour {
    HexColour::from_srgb(encoded(linear))
}
