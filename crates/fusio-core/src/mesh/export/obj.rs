//! Wavefront OBJ.

use std::fmt::{self, Write};

use super::{Distinct, SLOTS, single};
use crate::mesh::{CapMesh, Corner};
use crate::schema::MaterialSlot;

/// A cap as the text of an `.obj` file: millimetres, z up, with the polygons of the mesh as they
/// are. The faces of each [`MaterialSlot`] are a group and have a material, both under the slot's
/// name. There is no material library.
#[must_use]
pub fn obj(name: &str, mesh: &CapMesh) -> String {
    let mut uvs = Distinct::new();
    let mut normals = Distinct::new();
    let mut faces = String::new();
    for slot in SLOTS {
        let mut own = mesh.faces.iter().filter(|f| f.slot == slot).peekable();
        if own.peek().is_some() {
            let slot = MaterialSlot::from(slot);
            line(&mut faces, format_args!("g {slot}\nusemtl {slot}"));
        }
        for face in own {
            faces.push('f');
            for Corner { vertex, normal, uv } in mesh.corners_of(face) {
                let uv = uvs.place(uv.to_array().map(single));
                let normal = normals.place(normal.to_array().map(single));
                // They count from 1.
                let _ = write!(faces, " {}/{}/{}", vertex + 1, uv + 1, normal + 1);
            }
            faces.push('\n');
        }
    }

    let mut file = format!("# fusio {}, mm, z up\no {name}\n", crate::VERSION);
    for at in &mesh.positions {
        let [x, y, z] = at.to_array().map(single);
        line(&mut file, format_args!("v {x} {y} {z}"));
    }
    for [u, v] in uvs.values {
        line(&mut file, format_args!("vt {u} {v}"));
    }
    for [x, y, z] in normals.values {
        line(&mut file, format_args!("vn {x} {y} {z}"));
    }
    file + &faces
}

fn line(file: &mut String, text: fmt::Arguments) {
    // Writing to a string cannot fail.
    let _ = writeln!(file, "{text}");
}
