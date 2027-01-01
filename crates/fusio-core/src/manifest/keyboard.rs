//! The keyboards of a keyset's placements, on a desk and wearing the kits' caps.

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::{DAffine3, DVec3};
use rayon::prelude::*;

use super::caps::Cap;
use super::flow::Moulded;
use super::{CapUvs, ExportFile, view};
use crate::kit::keyset::{KEYSET_FILE, Keyset, Placement, PlacementLayout};
use crate::layout::body::Body;
use crate::layout::coverage::{Coverage, Lacking};
use crate::layout::model::{Layout, Seat};
use crate::layout::place::{Placed, Worn, left_over_for, place};
use crate::layout::scene;
use crate::layout::stand::rows;
use crate::material::Grain;
use crate::mesh::export::gltf::Document;
use crate::mesh::{Detail, Underside};
use crate::schema::{CapInstance, CaseMesh, NamedCamera, PlacedLayout};
use crate::surface::atlas::LegendAtlas;
use crate::{Diagnostic, FusioError, JsonPath, ValidationError};

/// The name of a case's node. A cap's has a dot in it.
const CASE_NODE: &str = "case";

/// The layouts of a keyset's placements, in their order.
pub fn layouts(keyset: &Keyset) -> Result<Vec<(&Placement, Layout)>, ValidationError> {
    let mut problems = ValidationError::new();
    let mut layouts = Vec::new();
    for placement in &keyset.placements {
        match Layout::for_placement(placement, keyset.rows()) {
            Ok(layout) => layouts.push((placement, layout)),
            Err(wrong) => problems.extend(wrong),
        }
    }
    problems.into_result(layouts)
}

/// Those layouts with caps on. A seat without one is a problem: a keyboard with holes is not what
/// anyone means to show.
pub fn wearing<'a>(
    keyset: &'a Keyset,
    layouts: &'a [(&'a Placement, Layout)],
) -> Result<Vec<Placed<'a>>, ValidationError> {
    let mut problems = ValidationError::new();
    let placed = layouts.iter().map(|(placement, layout)| {
        let placed = place(keyset, layout, Some(placement));
        if !placed.missing.is_empty() {
            let left_over = left_over_for(keyset, &placed).into_iter();
            let left_over = left_over.map(|(seat, key)| (placed.missing[seat].seat, &*key.legend));
            let left_over: Vec<(&Seat, &str)> = left_over.collect();
            for lacking in Coverage::new(&placed).missing {
                let path = path_of(placement);
                let others = could_go_there(&lacking, &left_over, &placement.layout);
                let message = no_cap(&lacking) + &others;
                problems.push(Diagnostic::new(KEYSET_FILE, path, "missing-cap", message));
            }
        }
        placed
    });
    let placed = placed.collect();
    problems.into_result(placed)
}

/// Where a placement is in the keyset's file.
pub fn path_of(placement: &Placement) -> JsonPath {
    JsonPath::root().key("placements").key(&placement.name)
}

fn no_cap(lacking: &Lacking) -> String {
    let Lacking { legend, cap, .. } = lacking;
    let seats = match lacking.seats.as_slice() {
        [seat] => format!("the seat '{seat}'"),
        seats => format!("the seats '{}'", seats.join("', '")),
    };
    if lacking.unknown {
        return format!(
            "nobody knows the legend of {seats} ({cap}): write it into the layout, or take the seat out \
             if it is a knob"
        );
    }
    let help = lacking.not_filled.as_ref().map_or_else(
        || "add one to a kit, or name the style of made-up caps as `fill`".to_owned(),
        |why| format!("it cannot be made up: {why}"),
    );
    format!("its kits have no '{legend}' ({cap}) for {seats}: {help}")
}

/// What else could go on these seats, of the caps that are left over: the legends of these, each with a
/// seat. Nothing if there is none.
fn could_go_there(
    lacking: &Lacking,
    left_over: &[(&Seat, &str)],
    layout: &PlacementLayout,
) -> String {
    let left_over = left_over.iter();
    let left_over = left_over.filter(|(seat, _)| lacking.seats.contains(&seat.id));
    let legends: Vec<&str> = left_over.map(|(_, legend)| *legend).collect();
    let seats = match (legends.len(), lacking.seats.len()) {
        (0, _) => return String::new(),
        (_, 1) => "there".to_owned(),
        (count, all) if count == all => "on them".to_owned(),
        (count, _) => format!("on {count} of them"),
    };
    let different: BTreeSet<&str> = legends.into_iter().collect();
    let different: Vec<String> = different
        .iter()
        .map(|legend| format!("'{legend}'"))
        .collect();
    let how = match layout {
        PlacementLayout::File { .. } => "if it is in their `accepted_legends`",
        PlacementLayout::Example(_) => "in a layout file of your own that accepts it",
    };
    format!(
        ". What is left over could go {seats}, {how}: {}",
        different.join(", ")
    )
}

/// The body round the keys of each keyboard, if it has one. Those on the same layout share it.
pub fn cases(placed: &[Placed]) -> Vec<Option<Arc<Body>>> {
    let mut different: Vec<&Layout> = Vec::new();
    for Placed { layout, .. } in placed {
        if !different.contains(layout) {
            different.push(layout);
        }
    }
    let made = different.par_iter().map(|layout| layout.body());
    let made: Vec<_> = made.map(|body| body.map(Arc::new)).collect();
    let case = |keyboard: &Placed| {
        let own = different
            .iter()
            .position(|other| *other == keyboard.layout)?;
        made[own].clone()
    };
    placed.iter().map(case).collect()
}

/// A keyboard on the desk.
pub struct Keyboard<'a> {
    placement: &'a Placement,
    placed: &'a Placed<'a>,
    case: Option<Arc<Body>>,
    /// From its plate's frame to the desk's, for the case and the caps alike.
    stand: DAffine3,
}

impl<'a> Keyboard<'a> {
    pub fn new(placement: &'a Placement, placed: &'a Placed<'a>, case: Option<Arc<Body>>) -> Self {
        let layout = placed.layout;
        let stand = case.as_ref().map_or_else(
            || layout.stand(layout.pins()),
            |case| layout.stand(case.points()),
        );
        Self {
            placement,
            placed,
            case,
            stand,
        }
    }

    /// The keyboard as the manifest has it, with where each of its caps finds what it shows in the
    /// atlas. The `grain` is that of the caps.
    pub fn resolve(
        &self,
        meshes: &[Cap],
        uvs: &[CapUvs],
        atlas: &LegendAtlas,
        grain: Grain,
    ) -> PlacedLayout {
        let case = self.case.iter().flat_map(|case| case.points());
        let mut points: Vec<DVec3> = case.map(|at| self.stand.transform_point3(at)).collect();
        let caps = self.placed.caps.iter().zip(uvs);
        let caps = caps.map(|(worn, uvs)| {
            let matrix = self.stand * worn.seat.on_plate();
            let mesh = meshes.iter().find(|mesh| mesh.spec == worn.cap);
            let corners = mesh.into_iter().flat_map(|mesh| mesh.corners);
            points.extend(corners.map(|corner| matrix.transform_point3(corner)));
            instance(worn, matrix, *uvs, atlas)
        });
        let caps: Vec<CapInstance> = caps.collect();
        // They have to see all of the points that the caps have brought.
        let cameras = self.placement.camera.iter().map(|from| NamedCamera {
            name: from.to_string(),
            camera: view::camera(from, &points, grain),
        });
        let mut cameras: Vec<NamedCamera> = cameras.collect();
        let first = cameras[0].camera.clone();
        if !self.placement.camera.has_several() {
            cameras.clear();
        }
        PlacedLayout {
            name: self.placement.name.clone(),
            layout: self.placed.layout.name.clone(),
            typing_angle_deg: self.placed.layout.typing_angle_deg,
            caps,
            case: self.case.as_ref().map(|_| CaseMesh {
                file: self.case_file(),
                node: CASE_NODE.to_owned(),
                matrix: rows(self.stand),
            }),
            camera: first,
            cameras,
        }
    }

    /// Its files: the case at the origin if it has one, and all of it as it stands.
    pub fn files(&self, underside: Underside) -> Result<Vec<ExportFile>, FusioError> {
        let mut scene = Document::default();
        let (placed, stand) = (self.placed, self.stand);
        scene::add_caps(&mut scene, placed, stand, underside, Detail::Normal)?;
        let mut files = Vec::new();
        if let Some(case) = &self.case {
            case.add_to(&mut scene, CASE_NODE, self.stand);
            let mut own = Document::default();
            case.add_to(&mut own, CASE_NODE, DAffine3::IDENTITY);
            files.push(ExportFile {
                name: self.case_file(),
                bytes: own.finish(),
            });
        }
        files.push(ExportFile {
            name: format!("layout_{}.glb", self.placement.name),
            bytes: scene.finish(),
        });
        Ok(files)
    }

    fn case_file(&self) -> String {
        format!("case_{}.glb", self.placement.name)
    }
}

fn instance(worn: &Worn, matrix: DAffine3, uvs: CapUvs, atlas: &LegendAtlas) -> CapInstance {
    let moulded = Moulded {
        name: &worn.name,
        cap: worn.cap,
        plastic: &worn.style.cap,
        inks: worn.art.map_or(&worn.style.inks, |art| &art.inks),
        legend: uvs.legend.as_ref(),
    };
    CapInstance {
        name: worn.name.clone(),
        kit: worn.from.map(|(kit, _)| kit.id.clone()),
        mesh: worn.cap.to_string(),
        style: worn.style.name.clone(),
        legend: worn.legend.to_owned(),
        row: worn.cap.row(),
        art: worn.art.map(|art| art.novelty.name().to_owned()),
        legend_uv: uvs.legend,
        underside_uv: uvs.underside,
        inks: worn.art.map(|art| art.inks.clone()),
        flow_marks: moulded.flow_marks(atlas),
        matrix: rows(matrix),
        unit_rect: None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::layout::ExampleBoard;
    use crate::schema::{CaseEntry, LayoutFile};

    #[test]
    fn a_case_is_made_once_for_all_keyboards_on_a_layout() {
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
        let keyset = Keyset::load(&demo).unwrap();
        let layout = |change: fn(&mut LayoutFile)| {
            let mut file = ExampleBoard::Hhkb7u.layout();
            change(&mut file);
            Layout::new(&file, "layout.json", keyset.rows()).unwrap()
        };
        let layouts = [
            layout(|_| {}),
            layout(|file| file.typing_angle_deg = 4.0),
            layout(|_| {}),
            layout(|file| file.case = Some(CaseEntry::None)),
        ];
        let placed = layouts
            .each_ref()
            .map(|layout| place(&keyset, layout, None));
        let cases = cases(&placed);
        let [Some(first), Some(other), Some(same), None] = cases.as_slice() else {
            panic!("three of four have a case")
        };
        assert!(Arc::ptr_eq(first, same) && !Arc::ptr_eq(first, other));
        assert_ne!(first.mesh(), other.mesh());
    }
}
