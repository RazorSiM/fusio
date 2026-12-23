//! The keyboards of a keyset's placements, on a desk and wearing the kits' caps.

use std::collections::{BTreeMap, BTreeSet};

use glam::{DAffine3, DVec3};
use rayon::prelude::*;

use super::caps::Cap;
use super::{ExportFile, view};
use crate::kit::keyset::{KEYSET_FILE, Keyset, Placement};
use crate::layout::ExampleBoard;
use crate::layout::coverage::{Coverage, Lacking};
use crate::layout::hhkb::Case;
use crate::layout::model::Layout;
use crate::layout::place::{Placed, Worn, place};
use crate::layout::scene;
use crate::layout::stand::rows;
use crate::mesh::Detail;
use crate::mesh::export::gltf::Document;
use crate::schema::{CapInstance, CaseMesh, LegendUv, PlacedLayout};
use crate::{Diagnostic, FusioError, JsonPath, ValidationError};

/// The name of a case's node. A cap's has a dot in it.
const CASE_NODE: &str = "case";

/// The layouts of a keyset's placements, in their order.
pub fn layouts(keyset: &Keyset) -> Result<Vec<(&Placement, Layout)>, ValidationError> {
    let mut problems = ValidationError::new();
    let mut layouts = Vec::new();
    for placement in &keyset.placements {
        match Layout::of(&placement.layout, keyset.profile) {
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
        for lacking in Coverage::new(&placed).missing {
            let path = path_of(placement);
            let message = no_cap(&lacking);
            problems.push(Diagnostic::new(KEYSET_FILE, path, "missing-cap", message));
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
    let help = lacking.not_filled.as_ref().map_or_else(
        || "add one to a kit, or name the style of made-up caps as `fill`".to_owned(),
        |why| format!("it cannot be made up: {why}"),
    );
    format!("its kits have no '{legend}' ({cap}) for {seats}: {help}")
}

/// The cases of the boards under these caps, each built once.
pub fn cases(placed: &[Placed]) -> BTreeMap<ExampleBoard, Case> {
    let boards: BTreeSet<_> = placed.iter().filter_map(|p| p.layout.case).collect();
    let cases = boards.into_par_iter().map(|board| (board, board.case()));
    cases.collect()
}

/// A keyboard on the desk.
pub struct Keyboard<'a> {
    /// Its placement's name.
    name: &'a str,
    placed: &'a Placed<'a>,
    case: Option<&'a Case>,
    /// From its plate's frame to the desk's, for the case and the caps alike.
    stand: DAffine3,
}

impl<'a> Keyboard<'a> {
    pub fn new(
        name: &'a str,
        placed: &'a Placed<'a>,
        cases: &'a BTreeMap<ExampleBoard, Case>,
    ) -> Self {
        let layout = placed.layout;
        let case = layout.case.and_then(|board| cases.get(&board));
        let stand = case.map_or_else(
            || layout.stand(layout.pins()),
            |case| layout.stand(case.points()),
        );
        Self {
            name,
            placed,
            case,
            stand,
        }
    }

    /// The keyboard as the manifest has it, with where the legend of each of its caps is.
    pub fn resolve(&self, meshes: &[Cap], legends: &[Option<LegendUv>]) -> PlacedLayout {
        let case = self.case.into_iter().flat_map(Case::points);
        let mut points: Vec<DVec3> = case.map(|at| self.stand.transform_point3(at)).collect();
        let caps = self.placed.caps.iter().zip(legends);
        let caps = caps.map(|(worn, legend_uv)| {
            let matrix = self.stand * worn.seat.on_plate();
            let mesh = meshes.iter().find(|mesh| mesh.spec == worn.cap);
            let corners = mesh.into_iter().flat_map(|mesh| mesh.corners);
            points.extend(corners.map(|corner| matrix.transform_point3(corner)));
            instance(worn, matrix, *legend_uv)
        });
        PlacedLayout {
            name: self.name.to_owned(),
            layout: self.placed.layout.name.clone(),
            typing_angle_deg: self.placed.layout.typing_angle_deg,
            caps: caps.collect(),
            case: self.case.map(|_| CaseMesh {
                file: self.case_file(),
                node: CASE_NODE.to_owned(),
                matrix: rows(self.stand),
            }),
            camera: view::camera(&points),
        }
    }

    /// Its files: the case at the origin if it has one, and all of it as it stands.
    pub fn files(&self) -> Result<Vec<ExportFile>, FusioError> {
        let mut scene = Document::default();
        scene::add_caps(&mut scene, self.placed, self.stand, Detail::Normal)?;
        let mut files = Vec::new();
        if let Some(case) = self.case {
            case.add_to(&mut scene, CASE_NODE, self.stand);
            let mut own = Document::default();
            case.add_to(&mut own, CASE_NODE, DAffine3::IDENTITY);
            files.push(ExportFile {
                name: self.case_file(),
                bytes: own.finish(),
            });
        }
        files.push(ExportFile {
            name: format!("layout_{}.glb", self.name),
            bytes: scene.finish(),
        });
        Ok(files)
    }

    fn case_file(&self) -> String {
        format!("case_{}.glb", self.name)
    }
}

fn instance(worn: &Worn, matrix: DAffine3, legend_uv: Option<LegendUv>) -> CapInstance {
    CapInstance {
        name: worn.name.clone(),
        kit: worn.from.map(|(kit, _)| kit.id.clone()),
        mesh: worn.cap.to_string(),
        style: worn.style.name.clone(),
        legend: worn.legend.to_owned(),
        row: worn.cap.row(),
        art: worn.art.map(|art| art.novelty.name().to_owned()),
        legend_uv,
        inks: worn.art.map(|art| art.inks.clone()),
        matrix: rows(matrix),
        unit_rect: None,
    }
}
