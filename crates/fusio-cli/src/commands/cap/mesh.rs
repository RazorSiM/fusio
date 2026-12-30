//! `fusio cap mesh`: a cap as a 3D model file.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use fusio_core::files;
use fusio_core::mesh::export::MeshFormat;
use fusio_core::mesh::{self, Detail};
use serde_json::json;

use super::parse;
use crate::commands::export::underside;
use crate::output::{CommandResult, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Such as `cherry R3 2.25u` or `cherry R3 1.75u stepped window`.
    pub spec: String,
    /// The file to write. Its extension names the format: .glb is in metres with y up, as glTF
    /// prescribes, and has preview materials; .obj (which keeps the quads) and .stl are in
    /// millimetres with z up. A window's insert or a clear lid is a separate solid in the same
    /// file, and in .glb and .obj it has a material of its own.
    #[arg(short, long)]
    pub out: PathBuf,
    /// Mesh density: 1 (renders) or 2 (close-ups).
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=2))]
    pub detail: u8,
    /// Make it hollow, with stems and ribs, to turn it over.
    #[arg(long)]
    pub underside: bool,
}

pub fn run(args: &Args) -> CommandResult {
    let cap = parse(&args.spec)?;
    let format = MeshFormat::of(&args.out)?;
    let detail = if args.detail == 1 {
        Detail::Normal
    } else {
        Detail::Fine
    };
    let mesh = mesh::of(&cap, underside(args.underside), detail)?;
    let bytes = format.encode(&cap.to_string(), cap.profile(), &mesh);
    files::save(&args.out, &bytes)?;

    let file = args.out.display().to_string();
    let (vertices, triangles) = (mesh.positions.len(), mesh.triangles().len());
    let text = format!(
        "{file}: {cap}, {vertices} vertices, {triangles} triangles, {} bytes",
        bytes.len()
    );
    Outcome::new(
        &json!({
            "file": file,
            "cap": cap.to_string(),
            "format": format,
            "detail": args.detail,
            "vertices": vertices,
            "triangles": triangles,
            "bytes": bytes.len(),
        }),
        text,
    )
}
