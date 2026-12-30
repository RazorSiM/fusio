//! The kits laid out flat: where every cap lies, and the cameras over them.

use glam::{DAffine3, DVec3};
use kurbo::{Point, Rect, Size};

use super::flow::Moulded;
use super::probe::probes;
use super::{CapUvs, tidy};
use crate::kit::keyset::{Camera, Keyset};
use crate::kit::kit::{Key, Kit};
use crate::layout::names::Names;
use crate::layout::stand::{PITCH, rows};
use crate::material::KeycapMaterials;
use crate::schema::{CapInstance, KitCamera, KitSheet};
use crate::surface::atlas::LegendAtlas;

/// The least backdrop to the left of a camera's kits, in units: the row labels go there.
const ROW_LABELS: f64 = 1.5;

/// The kit sheet of a keyset, with where each of its keys finds what it shows in the atlas.
pub fn resolve(keyset: &Keyset, uvs: &[CapUvs], atlas: &LegendAtlas) -> KitSheet {
    let mut names = Names::default();
    let keys: Vec<(&Kit, &Key)> = keyset.keys().collect();
    let caps = keys.iter().zip(uvs);
    let caps: Vec<CapInstance> = caps
        .map(|((kit, key), uvs)| {
            let name = names.cap(Some(&kit.id), &key.legend);
            instance(name, kit, key, *uvs, atlas)
        })
        .collect();
    let stands = keys.iter().map(|(kit, key)| stand(kit, key));
    let probes = probes(&keys, &stands.collect::<Vec<_>>(), &caps, atlas);
    let cameras = keyset.cameras.iter();
    KitSheet {
        cameras: cameras
            .map(|camera| resolve_camera(keyset, camera))
            .collect(),
        caps,
        probes,
    }
}

fn instance(name: String, kit: &Kit, key: &Key, uvs: CapUvs, atlas: &LegendAtlas) -> CapInstance {
    let place = key.rect + kit.at.to_vec2();
    let art = key.art.as_ref();
    let moulded = Moulded {
        name: &name,
        cap: key.cap,
        plastic: &key.style.cap,
        inks: art.map_or(&key.style.inks, |art| &art.inks),
        legend: uvs.legend.as_ref(),
    };
    let flow_marks = moulded.flow_marks(atlas);
    CapInstance {
        name,
        kit: Some(kit.id.clone()),
        mesh: key.cap.to_string(),
        style: key.style.name.clone(),
        legend: key.legend.clone(),
        row: key.cap.row(),
        art: art.map(|art| art.novelty.name().to_owned()),
        legend_uv: uvs.legend,
        underside_uv: uvs.underside,
        inks: art.map(|art| art.inks.clone()),
        flow_marks,
        matrix: rows(stand(kit, key)),
        unit_rect: Some([place.x0, place.y0, place.width(), place.height()].map(tidy)),
    }
}

/// From the frame of a key's mesh, whose foot is on z = 0 round the origin, to the kit sheet.
fn stand(kit: &Kit, key: &Key) -> DAffine3 {
    let Point { x, y } = key.rect.center() + kit.at.to_vec2();
    let place = DVec3::new(x * PITCH, -y * PITCH, 0.0);
    // Clockwise from above is against the sense of z.
    let turn = -key.rotation_deg.to_radians();
    DAffine3::from_translation(place) * DAffine3::from_rotation_z(turn)
}

fn resolve_camera(keyset: &Keyset, camera: &Camera) -> KitCamera {
    let kits = camera.kits.iter().map(|&kit| &keyset.kits[kit]);
    let boxes = kits.clone().map(|kit| kit.bounds() + kit.at.to_vec2());
    let caps = boxes.reduce(|a, b| a.union(b)).unwrap_or_default();
    let frame = frame(caps, keyset.margin, keyset.size);
    let pixel_um = frame.width() * PITCH * 1e3 / f64::from(keyset.size[0]);
    let grain = KeycapMaterials::of(keyset.profile).textured_abs.grain;
    KitCamera {
        name: camera.name.clone(),
        kits: kits.map(|kit| kit.id.clone()).collect(),
        lo_mm: [frame.x0, -frame.y1].map(|units| tidy(units * PITCH)),
        hi_mm: [frame.x1, -frame.y0].map(|units| tidy(units * PITCH)),
        size_px: keyset.size,
        grain_filter: grain.filter(pixel_um),
    }
}

/// What a picture of caps shows, all in units: the box round them and at least `margin` of backdrop
/// on each side, grown evenly to the picture's proportions.
fn frame(caps: Rect, margin: f64, [width, height]: [u32; 2]) -> Rect {
    let mut frame = caps.inflate(margin, margin);
    frame.x0 = frame.x0.min(caps.x0 - ROW_LABELS);
    let aspect = f64::from(width) / f64::from(height);
    let width = frame.width().max(frame.height() * aspect);
    Rect::from_center_size(frame.center(), Size::new(width, width / aspect))
}
