//! Running Blender from a program of one's own: stopping it, choosing it, and what it measures. The
//! Blender here is a shell script.

#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use fusio_core::blender::{Backend, Cancel, Event, Pictures, Renderer};
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::manifest::Underside;
use fusio_core::preview::kitsheet::Quality;
use fusio_core::profile::ProfileId;
use fusio_core::{FusioError, files};
use tempfile::TempDir;

/// Does what the real script would. With a file `stuck` beside it, it stops halfway through the
/// second picture, until its input is closed.
const FAKE: &str = r##"#!/bin/sh
here=$(dirname "$0")
while [ "$1" != -- ]; do shift; done
shift
command=$1 folder=$2
shift 2
echo $$ > "$here/pid"
echo 'FUSIO {"event": "ready"}'
if [ "$command" = build ]; then
    if [ -e "$here/slow" ]; then echo 'FUSIO {"event": "progress", "task": "a", "done": 0, "of": 1}'; cat; exit 1; fi
    date > "$folder/demo.blend"; date > "$folder/colour-report.txt"
    echo 'FUSIO {"event": "colour", "mean": 0.3, "max": 0.9, "worst": "base.Esc", "rig_scale": 1.25, "probes": [{"cap": "base.Esc", "wanted": "#D8835F", "rendered": "#D9845F", "delta_e": 0.9}, {"cap": "base.Tab", "wanted": "#3E6870", "rendered": "#3E6870", "delta_e": 0.1, "with_glints": 2.5}], "file": "x"}'
    echo 'FUSIO {"event": "built", "file": "x", "caps": 60, "seconds": 1.5}'
    exit
fi
out=$2 preset=$4
mkdir -p "$out"
for argument; do
    case $argument in
    --placement=desk) pictures="layout_desk_front layout_desk_left" ;;
    esac
done
for name in $pictures; do
    date > "$out/demo_${name}_$preset.png"
    if [ $name = layout_desk_left ] && [ -e "$here/stuck" ]; then
        echo 'FUSIO {"event": "progress", "task": "left", "done": 1, "of": 256}'
        cat
        exit 1
    fi
    printf 'FUSIO {"event": "rendered", "file": "%s", "seconds": 0.5}\n' "$out/demo_${name}_$preset.png"
done
"##;

/// A project whose keyboard has two cameras, and a Blender that is not on the `PATH`.
struct Studio {
    folder: TempDir,
}

impl Studio {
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
        // Another process writes it: a program cannot be run while somebody has it open to write.
        let studio = Self { folder };
        fs::write(studio.path("copy"), FAKE).unwrap();
        let mut install = Command::new("install");
        install
            .args(["-m", "755"])
            .arg(studio.path("copy"))
            .arg(studio.path("my-blender"));
        assert!(install.status().unwrap().success());
        studio
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn renders(&self) -> Vec<String> {
        let files = fs::read_dir(self.path("demo/renders"))
            .into_iter()
            .flatten();
        let mut names: Vec<String> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != ".fusio.json")
            .collect();
        names.sort();
        names
    }

    fn render(
        &self,
        cancel: Option<&Cancel>,
        listener: &mut dyn FnMut(&Event),
    ) -> Result<fusio_core::blender::Done, FusioError> {
        let (project, blender) = (self.path("demo"), self.path("my-blender"));
        let backend = Backend {
            project: &project,
            renderer: Renderer::Cycles { cpu: true },
            script: None,
            force: false,
            underside: Underside::Closed,
            blender: Some(&blender),
            cancel,
        };
        let pictures = Pictures {
            cameras: Vec::new(),
            placements: vec!["desk".to_owned()],
        };
        backend.render(&pictures, Quality::Preview, listener)
    }

    /// Whether the Blender that ran last has ended.
    fn has_ended(&self) -> bool {
        let id = fs::read_to_string(self.path("pid")).unwrap();
        // macOS has no `/proc`.
        let signal = Command::new("kill").args(["-0", id.trim()]).output();
        !signal.unwrap().status.success()
    }
}

fn code(error: &FusioError) -> &str {
    match error {
        FusioError::External(problem) => &problem.code,
        other => panic!("{other}"),
    }
}

#[test]
fn every_camera_takes_a_picture_and_every_cap_is_measured() {
    let studio = Studio::new();
    let done = studio.render(None, &mut |_| {}).unwrap();
    let both = [
        "demo_layout_desk_front_preview.png",
        "demo_layout_desk_left_preview.png",
    ];
    assert_eq!(studio.renders(), both);
    assert_eq!(
        done.written.len(),
        4,
        "the .blend file and its report are new too"
    );
    let colour = done.colour.unwrap();
    assert_eq!(colour.rig_scale, Some(1.25));
    let probes: Vec<_> = colour
        .probes
        .iter()
        .map(|probe| (&*probe.cap, probe.delta_e, probe.with_glints))
        .collect();
    assert_eq!(
        probes,
        [("base.Esc", 0.9, None), ("base.Tab", 0.1, Some(2.5))]
    );

    // It is known the next time too.
    let again = studio.render(None, &mut |_| {}).unwrap();
    assert_eq!((again.written.len(), again.skipped.len()), (0, 2));
    assert_eq!(again.colour.unwrap(), colour);
}

#[test]
fn a_run_is_stopped_from_another_thread() {
    let studio = Studio::new();
    fs::write(studio.path("stuck"), "").unwrap();
    let cancel = Cancel::new();
    let (sender, stuck) = mpsc::channel();
    let started = Instant::now();
    let result = thread::scope(|scope| {
        let run = scope.spawn(|| {
            studio.render(Some(&cancel), &mut |event| {
                if matches!(event, Event::Progress { .. }) {
                    sender.send(()).unwrap();
                }
            })
        });
        stuck.recv_timeout(Duration::from_secs(20)).unwrap();
        let ended = studio.has_ended();
        cancel.clone().cancel();
        // Not before: a test that fails here would wait for the run without end.
        assert!(!ended);
        run.join().unwrap()
    });
    assert_eq!(code(&result.unwrap_err()), "cancelled");
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(studio.has_ended());
    assert_eq!(
        studio.renders(),
        ["demo_layout_desk_front_preview.png"],
        "what was done stays"
    );

    // One that was used stops at once. Another run goes on where this one was.
    assert_eq!(
        code(&studio.render(Some(&cancel), &mut |_| {}).unwrap_err()),
        "cancelled"
    );
    fs::remove_file(studio.path("stuck")).unwrap();
    let done = studio.render(Some(&Cancel::new()), &mut |_| {}).unwrap();
    assert_eq!(
        (done.written.len(), studio.renders().len()),
        (2, 2),
        "one keyboard is one shot"
    );
    // Also if there is nothing left to do.
    assert_eq!(
        code(&studio.render(Some(&cancel), &mut |_| {}).unwrap_err()),
        "cancelled"
    );
    let done = studio.render(None, &mut |_| {}).unwrap();
    assert_eq!(done.written, [""; 0].map(PathBuf::from));
}

#[test]
fn whoever_waits_for_another_run_can_be_stopped() {
    let studio = Studio::new();
    fs::write(studio.path("slow"), "").unwrap();
    let (first, second) = (Cancel::new(), Cancel::new());
    thread::scope(|scope| {
        let (sender, told) = mpsc::channel();
        let at_work = sender.clone();
        let one = scope.spawn(|| {
            studio.render(Some(&first), &mut move |event| {
                if matches!(event, Event::Progress { .. }) {
                    at_work.send("works").unwrap();
                }
            })
        });
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok("works"));
        let two = scope.spawn(|| {
            studio.render(Some(&second), &mut move |event| {
                if matches!(event, Event::Waiting) {
                    sender.send("waits").unwrap();
                }
            })
        });
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok("waits"));
        second.cancel();
        assert_eq!(code(&two.join().unwrap().unwrap_err()), "cancelled");
        assert!(!first.is_cancelled() && !one.is_finished());
        first.cancel();
        assert_eq!(code(&one.join().unwrap().unwrap_err()), "cancelled");
    });
    assert!(studio.has_ended());
}

/// However a run ends, Blender ends with it, also if somebody still could stop it.
#[test]
fn a_listener_that_fails_leaves_no_blender() {
    let studio = Studio::new();
    fs::write(studio.path("stuck"), "").unwrap();
    let cancel = Cancel::new();
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = studio.render(Some(&cancel), &mut |event| {
            assert!(
                !matches!(event, Event::Progress { .. }),
                "this listener fails"
            );
        });
    }));
    assert!(failed.is_err() && studio.has_ended());
}

#[test]
fn a_blender_that_is_not_there() {
    let studio = Studio::new();
    fs::remove_file(studio.path("my-blender")).unwrap();
    let error = studio.render(None, &mut |_| {}).unwrap_err();
    assert_eq!(code(&error), "missing-blender");
    assert!(error.to_string().contains("my-blender"), "{error}");
}

#[test]
fn what_there_is_can_be_looked_at_without_blender() {
    use fusio_core::blender::Taken::{Current, Missing, Outdated};
    let studio = Studio::new();
    let look = || {
        let (project, blender) = (studio.path("demo"), studio.path("my-blender"));
        let backend = Backend {
            project: &project,
            renderer: Renderer::Cycles { cpu: true },
            script: None,
            force: false,
            underside: Underside::Closed,
            blender: Some(&blender),
            cancel: None,
        };
        let overview = backend.look(Quality::Preview).unwrap();
        let shots = overview.shots.iter();
        let shots = shots.map(|shot| (shot.name.clone(), shot.is_placement, shot.is));
        (shots.collect::<Vec<_>>(), overview)
    };
    let is = |sheet, desk| {
        vec![
            ("HHKB".to_owned(), false, sheet),
            ("desk".to_owned(), true, desk),
        ]
    };
    let (shots, overview) = look();
    assert_eq!(shots, is(Missing, Missing));
    assert_eq!((overview.blend, overview.colour), (None, None));
    assert!(!studio.path("demo/build").exists(), "it writes nothing");
    assert!(!studio.path("pid").exists(), "and runs nothing");

    studio.render(None, &mut |_| {}).unwrap();
    let (shots, overview) = look();
    assert_eq!(shots, is(Missing, Current));
    assert!(overview.blend.unwrap().ends_with("build/demo.blend"));
    assert_eq!(overview.colour.unwrap().probes.len(), 2);
    let files = &overview.shots[1].files;
    assert!(files.len() == 2 && files.iter().all(|file| file.is_file()));

    let keyset = studio.path("demo/keyset.json");
    let text = fs::read_to_string(&keyset).unwrap();
    fs::write(
        &keyset,
        text.replacen('#', "#0", 1).replacen("\",", "\" ,", 1),
    )
    .unwrap();
    let broken = look_error(&studio);
    assert!(broken.contains("keyset.json"), "{broken}");
    // Another colour, and then other pictures.
    let at = text.find('#').unwrap() + 1;
    let digit = if text.as_bytes()[at] == b'1' {
        "2"
    } else {
        "1"
    };
    let other = format!("{}{digit}{}", &text[..at], &text[at + 1..]);
    fs::write(&keyset, other).unwrap();
    assert_eq!(look().0, is(Missing, Outdated));
    fs::write(&keyset, text.replace("\"front\", ", "")).unwrap();
    assert_eq!(look().0, is(Missing, Missing));
    fs::write(&keyset, text).unwrap();
    assert_eq!(look().0, is(Missing, Current));
    fs::remove_file(studio.path("demo/renders/demo_layout_desk_left_preview.png")).unwrap();
    assert_eq!(look().0, is(Missing, Missing));

    fs::remove_file(studio.path("my-blender")).unwrap();
    let (_, overview) = look();
    assert_eq!(overview.trouble.unwrap().code, "missing-blender");
    assert_eq!(overview.shots.len(), 2);
}

fn look_error(studio: &Studio) -> String {
    let backend = Backend {
        project: &studio.path("demo"),
        renderer: Renderer::Octane,
        script: None,
        force: false,
        underside: Underside::Closed,
        blender: None,
        cancel: None,
    };
    backend.look(Quality::Final).unwrap_err().to_string()
}
