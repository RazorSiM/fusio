//! `fusio cap inspect`: a cap's numbers.

use clap::Args as ClapArgs;
use fusio_core::mesh::{self, Detail, MeshError};
use fusio_core::profile::spec::CapSpec;
use fusio_core::profile::{CapShape, Homing};
use serde::Serialize;

use super::parse;
use crate::output::{CommandResult, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The cap to inspect, such as `cherry R3 1u bar`.
    pub spec: String,
}

pub fn run(args: &Args) -> CommandResult {
    let report = Report::new(&parse(&args.spec)?)?;
    Outcome::new(&report, report.table())
}

/// A cap's numbers. x runs to the right, y to the back and z up from the middle of its foot.
#[derive(Debug, Serialize)]
struct Report {
    cap: String,
    shape: CapShape,
    homing: Option<Homing>,
    window: bool,
    /// The width and the depth of its foot.
    footprint_mm: [f64; 2],
    height_mm: f64,
    bounds_mm: Bounds,
    /// Left, front, right and back edge.
    top_rect_mm: [f64; 4],
    /// The box round a homing bar or nub: left, front, right and back edge.
    homing_mark_mm: Option<[f64; 4]>,
    /// What `fusio cap mesh` makes of it at each `--detail`.
    meshes: [Counts; 2],
}

#[derive(Debug, Serialize)]
struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
}

#[derive(Debug, Serialize)]
struct Counts {
    detail: u8,
    vertices: usize,
    faces: usize,
    triangles: usize,
}

impl Report {
    fn new(cap: &CapSpec) -> Result<Self, MeshError> {
        let resolved = cap.resolve();
        let normal = mesh::build(&resolved, Detail::Normal)?;
        let fine = mesh::build(&resolved, Detail::Fine)?;
        // The finer one comes closest to the highest point of a curved top.
        let [min, max] = fine.bounds();

        let corners = cap.footprint();
        let foot = corners.iter().fold([corners[0]; 2], |[min, max], corner| {
            [min.min(*corner), max.max(*corner)]
        });
        let top = resolved.top_rect;
        Ok(Self {
            cap: cap.to_string(),
            shape: cap.shape(),
            homing: cap.homing(),
            window: cap.window(),
            footprint_mm: (foot[1] - foot[0]).to_array(),
            height_mm: max.z - min.z,
            bounds_mm: Bounds {
                min: min.to_array(),
                max: max.to_array(),
            },
            top_rect_mm: [top.x0, top.y0, top.x1, top.y1],
            homing_mark_mm: cap.homing_mark().map(|r| [r.x0, r.y0, r.x1, r.y1]),
            meshes: [(1, normal), (2, fine)].map(|(detail, mesh)| Counts {
                detail,
                vertices: mesh.positions.len(),
                faces: mesh.faces.len(),
                triangles: mesh.triangles().len(),
            }),
        })
    }

    fn table(&self) -> String {
        let Bounds { min, max } = &self.bounds_mm;
        let range = |axis: &str, from: f64, to: f64| format!("{axis} {from:.2} to {to:.2}");
        let rect = |[left, front, right, back]: [f64; 4]| {
            format!(
                "{}, {} mm",
                range("x", left, right),
                range("y", front, back)
            )
        };
        let [width, depth] = self.footprint_mm;
        let homing = self.homing.map_or("none", Homing::as_str);
        let mut rows = vec![
            ("shape", self.shape.to_string()),
            ("homing", homing.to_owned()),
            ("window", if self.window { "yes" } else { "no" }.to_owned()),
            ("footprint", format!("{width:.2} x {depth:.2} mm")),
            ("height", format!("{:.2} mm", self.height_mm)),
            (
                "bounds",
                format!(
                    "{}, {}, {} mm",
                    range("x", min[0], max[0]),
                    range("y", min[1], max[1]),
                    range("z", min[2], max[2])
                ),
            ),
            ("printed top", rect(self.top_rect_mm)),
        ];
        rows.extend(self.homing_mark_mm.map(|mark| ("homing mark", rect(mark))));
        let details = ["detail 1", "detail 2"];
        rows.extend(details.into_iter().zip(&self.meshes).map(|(name, mesh)| {
            let Counts {
                vertices,
                faces,
                triangles,
                ..
            } = mesh;
            let counts = format!("{vertices} vertices, {faces} faces, {triangles} triangles");
            (name, counts)
        }));
        let lines = rows
            .iter()
            .map(|(name, value)| format!("\n  {name:13}{value}"));
        self.cap.clone() + &lines.collect::<String>()
    }
}
