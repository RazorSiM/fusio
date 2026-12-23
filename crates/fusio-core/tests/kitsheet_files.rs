//! Kit sheets of a project: which files are read, written and left alone.

mod kitsheet_project;
mod kitsheet_render;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

use fusio_core::FusioError;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::preview::kitsheet::{KitSheets, Picture, Quality};
use kitsheet_project::template;
use kitsheet_render::render;
use serde_json::{Value, json};

const SIZE: [u32; 2] = [800, 600];
const GREY: [u16; 3] = [0x8080; 3];

/// Put a file's date some seconds after another's, or before it.
fn date(file: &Path, other: &Path, seconds: i64) {
    let other = fs::metadata(other).unwrap().modified().unwrap();
    let away = Duration::from_secs(seconds.unsigned_abs());
    let date = if seconds < 0 {
        other - away
    } else {
        other + away
    };
    let file = File::options().write(true).open(file).unwrap();
    file.set_modified(date).unwrap();
}

fn pixels(file: &Path) -> Vec<[u16; 3]> {
    let mut picture = Picture::open(file).unwrap();
    let [width, height] = picture.size_px().map(|side| side as usize);
    let mut pixels = vec![[0; 3]; width * height];
    for row in pixels.chunks_exact_mut(width) {
        picture.read_row(row).unwrap();
    }
    pixels
}

fn names(files: &[PathBuf]) -> Vec<&str> {
    let names = files.iter().map(|file| file.file_name().unwrap());
    names.map(|name| name.to_str().unwrap()).collect()
}

fn problems(error: FusioError) -> Vec<(String, String)> {
    let FusioError::Validation(error) = error else {
        panic!("{error}")
    };
    let problems = error.into_iter();
    problems.map(|p| (p.code.into_owned(), p.message)).collect()
}

#[test]
fn each_render_there_is_makes_a_sheet() {
    let project = template(ProjectTemplate::Tkl, SIZE);
    let project = project.path();
    render(project, "Base", Quality::Final, GREY);
    render(project, "Base", Quality::Preview, GREY);
    let sheets = KitSheets::open(project).unwrap();
    let base = sheets.cameras(&["Base".to_owned()]).unwrap();
    let made = sheets.make(&base).unwrap();
    assert_eq!(
        names(&made.written),
        [
            "overlay_Base.svg",
            "overlay_Base.png",
            "night-shift_Base_kit_preview.png",
            "night-shift_Base_kit.png",
        ]
    );
    assert_eq!(names(&made.kept), [""; 0]);

    for (quality, width) in [(Quality::Final, 800), (Quality::Preview, 400)] {
        let sheet = sheets.sheet(base[0], quality);
        assert_eq!(Picture::open(&sheet).unwrap().size_px()[0], width);
        let pixels = pixels(&sheet);
        // The first row label is white, and most of the sheet is the render, rounded.
        assert!(pixels.contains(&[0xFFFF; 3]));
        let untouched = pixels.iter().filter(|pixel| **pixel == GREY).count();
        assert!(untouched * 10 > pixels.len() * 9, "{untouched}");
    }
}

#[test]
fn an_edited_overlay_is_used_as_it_is() {
    let project = template(ProjectTemplate::Minimal, SIZE);
    let project = project.path();
    render(project, "HHKB", Quality::Final, GREY);
    let sheets = KitSheets::open(project).unwrap();
    let cameras = sheets.cameras(&[]).unwrap();
    sheets.make(&cameras).unwrap();
    let overlay = sheets.overlay(cameras[0]);
    let own = fs::read_to_string(&overlay).unwrap();

    let edited = own.replace("#FFFFFF", "#00FF00");
    fs::write(&overlay, &edited).unwrap();
    let manifest = project.join("build/manifest.json");
    date(&overlay, &manifest, 1);
    let made = sheets.make(&cameras).unwrap();
    assert_eq!(names(&made.kept), ["overlay_HHKB.svg"]);
    assert_eq!(
        names(&made.written),
        ["overlay_HHKB.png", "night-shift_HHKB_kit.png"]
    );
    assert_eq!(fs::read_to_string(&overlay).unwrap(), edited);
    let green = [0, 0xFFFF, 0];
    assert!(pixels(&made.written[0]).contains(&green));
    assert!(pixels(&made.written[1]).contains(&green));

    // The project was built again, twice.
    for (aside, edit) in [
        ("overlay_HHKB.edited.svg", edited.clone()),
        (
            "overlay_HHKB.edited-2.svg",
            own.replace("#FFFFFF", "#0000FF"),
        ),
    ] {
        fs::write(&overlay, &edit).unwrap();
        date(&overlay, &manifest, -1);
        let made = sheets.make(&cameras).unwrap();
        assert_eq!(names(&made.kept), [""; 0]);
        assert_eq!(names(&made.set_aside), [aside]);
        assert_eq!(fs::read_to_string(&made.set_aside[0]).unwrap(), edit);
        assert_eq!(fs::read_to_string(&overlay).unwrap(), own);
        assert!(!pixels(&made.written[2]).contains(&green));
    }

    // Nobody has touched this one.
    let made = sheets.make(&cameras).unwrap();
    assert_eq!((made.kept.len(), made.set_aside.len()), (0, 0));
}

#[test]
fn a_mistake_in_an_edited_overlay_names_its_line() {
    let project = template(ProjectTemplate::Minimal, SIZE);
    render(project.path(), "HHKB", Quality::Final, GREY);
    let sheets = KitSheets::open(project.path()).unwrap();
    let cameras = sheets.cameras(&[]).unwrap();
    sheets.make(&cameras).unwrap();
    let overlay = sheets.overlay(cameras[0]);
    let svg = fs::read_to_string(&overlay).unwrap();
    fs::write(&overlay, svg.replace("\"Jost\"", "\"Futura\"")).unwrap();
    let error = sheets.make(&cameras).unwrap_err();
    let text = error.to_string();
    assert!(
        text.contains("overlay_HHKB.svg: line 3: unknown font 'Futura'"),
        "{text}"
    );
}

#[test]
fn what_is_missing_comes_with_the_command_that_makes_it() {
    let folder = tempfile::tempdir().unwrap();
    let [(code, message)] = &problems(KitSheets::open(folder.path()).unwrap_err())[..] else {
        panic!("one problem")
    };
    assert_eq!(code, "missing-build");
    assert!(message.contains("`fusio blender build "), "{message}");

    let project = template(ProjectTemplate::Tkl, SIZE);
    render(project.path(), "Numpad", Quality::Preview, GREY);
    let sheets = KitSheets::open(project.path()).unwrap();
    let problems = problems(sheets.make(&sheets.cameras(&[]).unwrap()).unwrap_err());
    let expected = [("missing-render", "Base"), ("missing-render", "Overview")];
    assert_eq!(problems.len(), expected.len());
    for ((code, message), (expected, camera)) in problems.iter().zip(expected) {
        assert_eq!(code, expected);
        let command = format!("--camera {camera} --preset final`");
        assert!(message.contains("`fusio blender render "), "{message}");
        assert!(message.contains(&command), "{message}");
    }
    assert!(!sheets.overlay(sheets.cameras(&[]).unwrap()[1]).exists());
}

#[test]
fn a_camera_goes_by_its_name() {
    let project = template(ProjectTemplate::Tkl, SIZE);
    let sheets = KitSheets::open(project.path()).unwrap();
    let cameras = |names: &[&str]| {
        let names: Vec<_> = names.iter().map(|name| (*name).to_owned()).collect();
        let cameras = sheets.cameras(&names);
        cameras.map(|c| c.iter().map(|c| c.name.as_str()).collect::<Vec<_>>())
    };
    assert_eq!(cameras(&[]).unwrap(), ["Base", "Numpad", "Overview"]);
    assert_eq!(
        cameras(&["Overview", "Base", "Overview"]).unwrap(),
        ["Overview", "Base"]
    );
    let error = cameras(&["Bsae", "Base", "All"]).unwrap_err();
    assert_eq!(error.len(), 2);
    assert_eq!(error.diagnostics[0].code, "unknown-camera");
    let message = &error.diagnostics[0].message;
    assert!(
        message.contains("'Bsae': did you mean 'Base'?"),
        "{message}"
    );
}

#[test]
fn a_render_of_other_proportions_is_refused() {
    let project = template(ProjectTemplate::Minimal, SIZE);
    render(project.path(), "HHKB", Quality::Final, GREY);
    let sheets = KitSheets::open(project.path()).unwrap();
    let cameras = sheets.cameras(&[]).unwrap();
    let file = File::create(sheets.render(cameras[0], Quality::Final)).unwrap();
    let mut encoder = png::Encoder::new(file, 40, 40);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0; 40 * 40 * 3]).unwrap();
    writer.finish().unwrap();
    let error = problems(sheets.make(&cameras).unwrap_err());
    assert_eq!(error[0].0, "wrong-proportions");
}

#[test]
fn a_manifest_names_nothing_outside_the_project() {
    let project = template(ProjectTemplate::Minimal, SIZE);
    let file = project.path().join("build/manifest.json");
    let own = fs::read_to_string(&file).unwrap();
    let absolute = project.path().join("elsewhere").display().to_string();
    let slug = "/slug";
    let camera = "/kit_sheet/cameras/0/name";
    let image = "/atlas/image";
    for (place, value, path, code) in [
        (slug, "../../night-shift", "slug", "bad-name"),
        (slug, absolute.as_str(), "slug", "bad-name"),
        (slug, "..", "slug", "bad-name"),
        (
            camera,
            "/../../HHKB",
            "kit_sheet.cameras[0].name",
            "bad-name",
        ),
        (camera, "..\\HHKB", "kit_sheet.cameras[0].name", "bad-name"),
        (camera, "", "kit_sheet.cameras[0].name", "bad-name"),
        (
            image,
            "../legends.png",
            "atlas.image",
            "path-outside-export",
        ),
        (
            image,
            absolute.as_str(),
            "atlas.image",
            "path-outside-export",
        ),
        (
            image,
            "C:\\legends.png",
            "atlas.image",
            "path-outside-export",
        ),
    ] {
        let mut manifest: Value = serde_json::from_str(&own).unwrap();
        *manifest.pointer_mut(place).unwrap() = json!(value);
        fs::write(&file, manifest.to_string()).unwrap();
        let FusioError::Validation(error) = KitSheets::open(project.path()).unwrap_err() else {
            panic!("{value}")
        };
        let [problem] = &error.diagnostics[..] else {
            panic!("{error}")
        };
        assert_eq!(problem.file, "build/manifest.json");
        assert_eq!((&*problem.path, &*problem.code), (path, code), "{value}");
    }
    fs::write(&file, own).unwrap();
    KitSheets::open(project.path()).unwrap();
}
