//! The web's versions of a final kit sheet.

mod kitsheet_project;
mod kitsheet_render;

use std::fs::{self, File};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use fusio_core::FusioError;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::preview::kitsheet::{KitSheets, Picture, Quality};
use fusio_core::preview::web::{WebFormat, webp};
use kitsheet_project::template;
use kitsheet_render::render;

fn has_avifenc() -> bool {
    let found = Command::new("avifenc").arg("--version").output().is_ok();
    if !found {
        eprintln!("skipped: avifenc is not installed");
    }
    found
}

fn names(files: &[PathBuf]) -> Vec<&str> {
    let names = files.iter().map(|file| file.file_name().unwrap());
    names.map(|name| name.to_str().unwrap()).collect()
}

/// Write an 8-bit sheet with a gradient and grain.
fn write_sheet(file: &Path, [width, height]: [u32; 2]) -> Vec<u8> {
    let pixels: Vec<u8> = (0..width * height)
        .flat_map(|i| {
            let grain = i.wrapping_mul(2_654_435_761) >> 29;
            [i % width / 2 + grain, 90 + grain, i / width + grain].map(|value| value as u8)
        })
        .collect();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut encoder = png::Encoder::new(File::create(file).unwrap(), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    pixels
}

#[test]
fn a_webp_has_the_very_same_pixels() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("sheet.png");
    let pixels = write_sheet(&file, [317, 211]);
    let webp = webp(Picture::open(&file).unwrap()).unwrap();
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(webp)).unwrap();
    assert!(!decoder.is_lossy());
    assert_eq!(decoder.dimensions(), (317, 211));
    let mut read = vec![0; decoder.output_buffer_size().unwrap()];
    decoder.read_image(&mut read).unwrap();
    assert_eq!(read.len(), pixels.len());
    let differs = read.iter().zip(&pixels).position(|(a, b)| a != b);
    assert_eq!(differs, None);
}

#[test]
fn every_camera_gets_both_formats_and_only_when_they_are_old() {
    if !has_avifenc() {
        return;
    }
    let project = template(ProjectTemplate::Tkl, [400, 300]);
    let sheets = KitSheets::open(project.path()).unwrap();
    let cameras = sheets.cameras(&[]).unwrap();
    for camera in &cameras {
        write_sheet(&sheets.sheet(camera, Quality::Final), [400, 300]);
    }
    let files = sheets.export_for_web(&cameras).unwrap();
    let all = [
        "night-shift_Base.webp",
        "night-shift_Numpad.webp",
        "night-shift_Overview.webp",
        "night-shift_Base.avif",
        "night-shift_Numpad.avif",
        "night-shift_Overview.avif",
    ];
    assert_eq!(names(&files.written), all);
    assert_eq!(names(&files.skipped), [""; 0]);
    let web = project.path().join("renders/web");
    assert_eq!(
        fs::read_dir(&web).unwrap().count(),
        all.len(),
        "nothing else is left there"
    );

    let files = sheets.export_for_web(&cameras).unwrap();
    assert_eq!(names(&files.written), [""; 0]);
    assert_eq!(names(&files.skipped), all);

    let sheet = File::options()
        .write(true)
        .open(sheets.sheet(cameras[1], Quality::Final));
    let later = SystemTime::now() + Duration::from_secs(5);
    sheet.unwrap().set_modified(later).unwrap();
    let files = sheets.export_for_web(&cameras).unwrap();
    assert_eq!(names(&files.written), [all[1], all[4]]);
}

#[test]
fn an_avif_has_ten_bits_full_colour_resolution_and_says_that_it_is_srgb() {
    if !has_avifenc() {
        return;
    }
    let project = template(ProjectTemplate::Minimal, [400, 300]);
    let sheets = KitSheets::open(project.path()).unwrap();
    let cameras = sheets.cameras(&[]).unwrap();
    write_sheet(&sheets.sheet(cameras[0], Quality::Final), [400, 300]);
    sheets.export_for_web(&cameras).unwrap();
    let avif = fs::read(sheets.web(cameras[0], WebFormat::Avif)).unwrap();
    // The contents of a box in the file, which start after its name.
    let contents = |name: &[u8]| {
        let at = avif.windows(name.len()).position(|bytes| bytes == name);
        &avif[at.unwrap() + name.len()..]
    };
    assert!(contents(b"ftyp").starts_with(b"avif"));
    assert_eq!(contents(b"ispe")[4..12], [0, 0, 1, 144, 0, 0, 1, 44]);
    // Colour by numbers: primaries 1, transfer 13, matrix 6, full range.
    assert!(contents(b"colr").starts_with(b"nclx\x00\x01\x00\x0D\x00\x06\x80"));
    // Of the codec's settings: profile 1, which has 4:4:4, and a high bit depth, but not twelve
    // bits, nor grey, nor chroma at half the resolution.
    let settings = contents(b"av1C");
    assert_eq!(settings[1] >> 5, 1);
    assert_eq!(settings[2] & 0b0111_1100, 0b0100_0000);
}

#[test]
fn only_final_sheets_go_out() {
    let project = template(ProjectTemplate::Tkl, [400, 300]);
    render(project.path(), "Base", Quality::Final, [9; 3]);
    let sheets = KitSheets::open(project.path()).unwrap();
    let cameras = sheets.cameras(&[]).unwrap();
    write_sheet(&sheets.sheet(cameras[1], Quality::Preview), [200, 150]);
    let Err(FusioError::Validation(error)) = sheets.export_for_web(&cameras[..2]) else {
        panic!("there is no final sheet");
    };
    let [base, numpad] = &error.diagnostics[..] else {
        panic!("{error}");
    };
    assert_eq!(
        (&*base.code, &*numpad.code),
        ("missing-sheet", "missing-sheet")
    );
    // One is rendered already.
    assert!(base.message.contains("run `fusio sheet "), "{base}");
    assert!(
        numpad.message.contains("run `fusio blender render "),
        "{numpad}"
    );
    assert!(
        numpad.message.contains("and then `fusio sheet "),
        "{numpad}"
    );
}
