//! Binary STL.

use glam::DVec3;

use crate::mesh::CapMesh;

/// A cap as a binary `.stl` file: millimetres, z up. Its clear piece, if it has one, is a second
/// closed solid in it, after the cap.
///
/// The normals are those of the flat triangles, as the format has no others.
#[must_use]
pub fn stl(name: &str, mesh: &CapMesh) -> Vec<u8> {
    const HEADER: usize = 80;
    let triangles = mesh.triangles();
    // Readers take a file that starts with "solid" for a text one.
    let title = format!("fusio {}, mm, z up: {name}", crate::VERSION);
    let mut file = title.into_bytes();
    file.resize(HEADER, b' ');
    file.extend((triangles.len() as u32).to_le_bytes());
    for triangle in &triangles {
        let corners = triangle
            .corners
            .map(|c| mesh.position(c).to_array().map(super::single));
        // From the corners as they are in the file.
        let [a, b, c] = corners.map(|at| DVec3::from_array(at.map(f64::from)));
        let normal = (b - a).cross(c - a).normalize_or_zero().to_array();
        let numbers = [normal.map(super::single)].into_iter().chain(corners);
        file.extend(numbers.flatten().flat_map(f32::to_le_bytes));
        file.extend([0; 2]);
    }
    file
}
