//! `fusio cap mesh` writes the file it reports.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use fusio_core::mesh::export::MeshFormat;
use fusio_core::mesh::{self, Detail, Underside};
use fusio_core::profile::spec::CapSpec;
use serde_json::{Value, json};

fn cap_mesh(spec: &str, out: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["cap", "mesh", spec, "-o"])
        .arg(out)
        .args(more)
        .output()
        .expect("fusio runs")
}

fn stdout_json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn it_writes_the_mesh_of_the_library_and_reports_it() {
    let folder = tempfile::tempdir().unwrap();
    let canonical = "cherry R3 1.75u stepped window";
    for (format, detail) in [("glb", 1), ("obj", 2), ("stl", 1)] {
        let file = folder.path().join(format!("{format}/cap.{format}"));
        let detail_text = detail.to_string();
        // Any spelling of the cap will do.
        let out = cap_mesh(
            "CHE r3 1.75u WINDOW stepped",
            &file,
            &["--json", "--detail", &detail_text],
        );
        assert_eq!(out.status.code(), Some(0), "{format}");
        assert!(out.stderr.is_empty(), "{format}");

        let cap: CapSpec = canonical.parse().unwrap();
        let density = [Detail::Normal, Detail::Fine][detail - 1];
        let mesh = mesh::build(&cap.resolve(), density).unwrap();
        let written = fs::read(&file).unwrap();
        let expected = format.parse::<MeshFormat>().unwrap();
        assert!(
            written == expected.encode(canonical, cap.profile(), &mesh),
            "{format}"
        );
        assert_eq!(
            stdout_json(&out),
            json!({
                "file": file.to_str().unwrap(),
                "cap": canonical,
                "format": format,
                "detail": detail,
                "vertices": mesh.positions.len(),
                "triangles": mesh.triangles().len(),
                "bytes": written.len(),
            })
        );
    }
}

#[test]
fn people_get_a_line_of_text() {
    let folder = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["cap", "mesh", "cherry R3 1u", "-o", "cap.glb"])
        .current_dir(folder.path())
        .output()
        .expect("fusio runs");
    assert_eq!(out.status.code(), Some(0));
    let bytes = fs::metadata(folder.path().join("cap.glb")).unwrap().len();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("cap.glb: cherry R3 1u, "), "{text}");
    assert!(text.ends_with(&format!(", {bytes} bytes\n")), "{text}");
}

#[test]
fn an_extension_that_is_no_format_is_invalid_input() {
    let folder = tempfile::tempdir().unwrap();
    for name in ["cap.step", "cap"] {
        let file = folder.path().join(name);
        let out = cap_mesh("cherry R3 1u", &file, &["--json"]);
        assert_eq!(out.status.code(), Some(2), "{name}");
        let error = &stdout_json(&out)["errors"][0];
        assert_eq!(error["code"], "unknown-mesh-format");
        assert_eq!(error["file"], file.to_str().unwrap());
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("glb, obj, stl"), "{message}");
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn a_file_that_cannot_be_written_is_an_io_error() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let out = cap_mesh("cherry R3 1u", &file.path().join("cap.stl"), &["--json"]);
    assert_eq!(out.status.code(), Some(1));
    let error = &stdout_json(&out)["errors"][0];
    assert_eq!(error["code"], "io");
    assert_eq!(error["file"], file.path().to_str().unwrap());
}

#[test]
fn a_cap_can_have_its_underside() {
    let folder = tempfile::tempdir().unwrap();
    let name = "cherry R4 2.25u";
    let cap: CapSpec = name.parse().unwrap();
    let mesh = mesh::of(&cap, Underside::Hollow, Detail::Normal).unwrap();
    for format in ["glb", "obj", "stl"] {
        let file = folder.path().join(format!("shift.{format}"));
        let out = cap_mesh(name, &file, &["--json", "--underside"]);
        assert_eq!(out.status.code(), Some(0), "{format}");
        assert_eq!(stdout_json(&out)["triangles"], mesh.triangles().len());
        let expected = format.parse::<MeshFormat>().unwrap();
        let expected = expected.encode(name, cap.profile(), &mesh);
        assert!(fs::read(&file).unwrap() == expected, "{format}");
    }
    // As quads, which is what people who edit it want.
    let text = fs::read_to_string(folder.path().join("shift.obj")).unwrap();
    let mut faces = text.lines().filter(|line| line.starts_with("f "));
    assert!(faces.all(|face| face.split(' ').count() == 5));
}
