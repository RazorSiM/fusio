//! Rendering from the Studio, with a shell script for a Blender.

#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use fusio_core::blender::{Cancel, Event, Overview, Pictures, Taken};
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::preview::kitsheet::Quality;
use fusio_core::profile::ProfileId;
use fusio_core::{FusioError, files};
use fusio_studio::config::Renderer;
use fusio_studio::render::Place::{Now, Queued};
use fusio_studio::render::{
    Order, Pass, Place, Progress, Stage, colour_report, find, open, pack_for_web, web_files,
};
use tempfile::TempDir;

/// Leaves a copy of `picture.png` for every picture that it is asked for.
const FAKE: &str = include_str!("fake-blender.sh");

struct Project {
    folder: TempDir,
}

impl Project {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        for (file, text) in ProjectTemplate::Minimal
            .files("Demo", ProfileId::Cherry)
            .unwrap()
        {
            let text = text.replace(
                "\"backdrop\"",
                r#""placements": {"desk": {"layout": "example:hhkb-7u", "kits": ["base"], "camera": ["front", "left"]}}, "backdrop""#,
            );
            files::save(&folder.path().join("demo").join(file), text.as_bytes()).unwrap();
        }
        let project = Self { folder };
        let png = grey_png(320, 240);
        files::save(&project.path("picture.png"), &png).unwrap();
        // Another process writes it: a program cannot be run while somebody has it open to write.
        fs::write(project.path("copy"), FAKE).unwrap();
        let mut install = Command::new("install");
        install.args(["-m", "755"]).arg(project.path("copy"));
        assert!(
            install
                .arg(project.path("blender"))
                .status()
                .unwrap()
                .success()
        );
        project
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn order(&self, quality: Quality) -> Order {
        Order {
            project: self.path("demo"),
            blender: Some(self.path("blender")),
            renderer: Renderer::CyclesCpu,
            quality,
            is_hollow: false,
        }
    }
}

/// A grey picture as a PNG file.
fn grey_png(width: u32, height: u32) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Sixteen);
    let mut writer = encoder.write_header().unwrap();
    let pixels = vec![0x80; (width * height * 6) as usize];
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    file
}

fn later(file: &Path, seconds: u64) {
    let file = fs::File::options().write(true).open(file).unwrap();
    let time = SystemTime::now() + Duration::from_secs(seconds);
    file.set_modified(time).unwrap();
}

#[test]
fn a_run_tells_where_every_picture_is() {
    let project = Project::new();
    let order = project.order(Quality::Preview);
    let overview = order.look().unwrap();
    let all = Pictures::default();
    let mut progress = Progress::new(&overview, &all, false);
    assert_eq!(progress.count(), (0, 4));
    let mut seen = Vec::new();
    let mut listener = |event: &Event| {
        progress.hear(event);
        let places = overview.shots.iter().map(|shot| progress.of(shot).unwrap());
        seen.push((progress.stage, places.collect::<Vec<_>>()));
    };
    order
        .take(&all, false, &Cancel::new(), &mut listener)
        .unwrap();
    let has = |stage, places: [Place; 2]| seen.contains(&(stage, places.to_vec()));
    assert!(has(Stage::Building, [Queued, Queued]), "{seen:?}");
    assert!(has(Stage::Rendering, [Now(0.125), Queued]), "{seen:?}");
    assert!(has(Stage::Rendering, [Now(0.625), Queued]), "{seen:?}");
    assert!(has(Stage::Rendering, [Place::Done, Now(0.0)]), "{seen:?}");
    assert_eq!(seen.last().unwrap().1, [Place::Done, Place::Done]);
    assert!((progress.fraction() - 1.0).abs() < 1e-6);

    let overview = order.look().unwrap();
    assert!(overview.shots.iter().all(|shot| shot.is == Taken::Current));
    assert_eq!(Progress::new(&overview, &all, false).count(), (0, 0));
    assert_eq!(Progress::new(&overview, &all, true).count(), (0, 4));
    let one = Pictures {
        placements: vec!["desk".to_owned()],
        ..Pictures::default()
    };
    let progress = Progress::new(&overview, &one, true);
    assert_eq!(progress.count(), (0, 2));
    assert_eq!(progress.of(&overview.shots[0]), None);
}

/// Files can change on disk between a look at them and a run.
#[test]
fn a_run_that_takes_more_than_was_known_counts_right() {
    let project = Project::new();
    let order = project.order(Quality::Preview);
    let camera = order.look().unwrap().shots[0].clone();
    let mut progress = Progress::new(&Overview::default(), &Pictures::default(), false);
    assert_eq!(progress.count(), (0, 0));
    progress.hear(&Event::Rendering { pictures: 2 });
    let half = Event::Progress {
        task: String::new(),
        done: 1,
        of: 2,
    };
    progress.hear(&half);
    assert_eq!((progress.count(), progress.fraction()), ((0, 2), 0.25));
    for (n, place) in [(0, Now(0.5)), (1, Place::Done)] {
        progress.hear(&Event::Rendered {
            file: camera.files[n].clone(),
            seconds: 1.0,
        });
        assert_eq!(progress.count(), (n + 1, 2));
        assert_eq!(progress.of(&camera), Some(place));
    }
    assert!((progress.fraction() - 1.0).abs() < 1e-6);
}

#[test]
fn a_kit_sheet_has_its_labels_and_gets_them_again_when_they_change() {
    let project = Project::new();
    let order = project.order(Quality::Preview);
    let folder = &order.project;
    let shot = &order.look().unwrap().shots[0];
    let labelled = || find(folder, shot, Pass::Labelled, Quality::Preview);
    assert_eq!(labelled().unwrap(), None, "it is not built");
    let raw = |n| find(folder, shot, Pass::File(n), Quality::Preview).unwrap();
    assert_eq!(raw(0), None);
    let all = Pictures::default();
    order
        .take(&all, false, &Cancel::new(), &mut |_| {})
        .unwrap();
    let sheet = labelled().unwrap().unwrap();
    assert!(raw(0).is_some() && raw(1).is_some() && raw(2).is_none());
    let opened = open(folder, shot, Pass::Labelled, Quality::Preview)
        .unwrap()
        .unwrap();
    assert_eq!((opened.image.size_px, &opened.file), ([320, 240], &sheet));
    let grey = [0x80, 0x80, 0x80, 0xff];
    let pixels = opened.image.rgba.as_chunks::<4>().0;
    assert!(pixels.contains(&grey) && pixels.iter().any(|pixel| *pixel != grey));

    // Somebody edits the labels.
    let made = fs::metadata(&sheet).unwrap().modified().unwrap();
    let labels = project.path("demo/renders/overlay_HHKB.svg");
    let svg = fs::read_to_string(&labels).unwrap();
    fs::write(
        &labels,
        svg.replace(
            "</svg>",
            "<rect width=\"9999\" height=\"9999\" fill=\"#f00\"/></svg>",
        ),
    )
    .unwrap();
    later(&labels, 5);
    let opened = open(folder, shot, Pass::Labelled, Quality::Preview)
        .unwrap()
        .unwrap();
    assert_eq!(opened.image.rgba[..4], [0xff, 0, 0, 0xff]);
    assert!(opened.changed.unwrap() >= made);
    assert!(
        fs::read_to_string(&labels).unwrap().contains("9999"),
        "they stay"
    );
}

#[test]
fn each_renderer_has_its_report_on_the_colours() {
    assert_eq!(colour_report(Renderer::Cycles), "colour-report.txt");
    assert_eq!(colour_report(Renderer::Octane), "colour-report-octane.txt");
}

#[test]
fn the_web_gets_final_kit_sheets_only() {
    let project = Project::new();
    let order = project.order(Quality::Preview);
    let all = Pictures::default();
    let folder = &order.project;
    assert_eq!(web_files(folder), []);
    order
        .take(&all, false, &Cancel::new(), &mut |_| {})
        .unwrap();
    let error = pack_for_web(folder).unwrap_err().to_string();
    assert!(error.contains("Final"), "{error}");
    let order = project.order(Quality::Final);
    order
        .take(&all, false, &Cancel::new(), &mut |_| {})
        .unwrap();
    match pack_for_web(folder) {
        Ok(files) => assert_eq!(files, web_files(folder)),
        // Without that program, the WebP file is there all the same.
        Err(error) => assert!(error.to_string().contains("avifenc"), "{error}"),
    }
    let files = web_files(folder);
    assert!(!files.is_empty() && files.iter().all(|file| file.bytes > 0));
}

#[test]
fn a_run_that_is_stopped_leaves_no_mistake_behind() {
    let project = Project::new();
    let order = project.order(Quality::Preview);
    let cancel = Cancel::new();
    cancel.cancel();
    let all = Pictures::default();
    let error = order.take(&all, false, &cancel, &mut |_| {}).unwrap_err();
    assert!(matches!(error, FusioError::External(problem) if problem.code == "cancelled"));
    order
        .take(&all, false, &Cancel::new(), &mut |_| {})
        .unwrap();
}
