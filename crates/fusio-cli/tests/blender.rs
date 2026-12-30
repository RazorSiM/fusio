//! `fusio blender` runs Blender when there is something to do for it, and makes sense of what it
//! says. The Blender here is a shell script.

#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::TempDir;

/// Writes the files that the real script would, and says so in the same way. `calls` gets its
/// arguments, and `$MOOD` makes it go wrong.
const FAKE_BLENDER: &str = r#"#!/bin/sh
here=$(dirname "$0")
script="" name=demo-octane report=colour-report-octane.txt
while [ "$1" != -- ]; do
    case $1 in
    -P) script=$2; shift ;;
    # Octane's add-on is only there with the user's own settings.
    --factory-startup) name=demo report=colour-report.txt ;;
    esac
    shift
done
shift
command=$1 folder=$2
shift 2
echo "$script" >> "$here/scripts"
echo "$command" "$@" | sed "s|-o [^ ]* ||" >> "$here/calls"
echo 'FUSIO {"event": "ready"}'
echo "Fra:1 Mem:12M"
echo "WARNING no such library" >&2
case $MOOD in
old) echo 'FUSIO {"event": "error", "code": "old-blender", "message": "this is Blender 4.2, and 5.3 is needed"}'; exit 1 ;;
no-add-on) echo 'FUSIO {"event": "error", "code": "missing-octane", "message": "it is not enabled"}'; exit 1 ;;
no-server) echo 'FUSIO {"event": "error", "code": "octane-server-down", "message": "it is not running"}'; exit 1 ;;
no-shader) echo 'FUSIO {"event": "error", "code": "osl-compile-failed", "message": "it failed"}'; exit 1 ;;
clumsy) echo 'Traceback'; echo 'FUSIO {"event": "error", "code": "internal", "message": "KeyError(3)"}'; exit 1 ;;
crash) seq 30; kill -SEGV $$ ;;
lazy) exit 0 ;;
esac

if [ "$command" = build ]; then
    case $MOOD in
    # Without the folder the test is over.
    slow) touch "$here/building"; until [ -e "$here/go" ] || [ ! -d "$here" ]; do sleep 0.01; done ;;
    disturbed) echo '{}' > "$folder/manifest.json" ;;
    esac
    date > "$folder/$name.blend"
    if [ $name = demo-octane ]; then date > "$folder/$name-legends.png"; fi
    if [ "$1" != --no-colour-check ]; then
        date > "$folder/$report"
        echo 'FUSIO {"event": "colour", "mean": 0.3, "max": 1.25, "worst": "base.Esc", "file": "x"}'
        echo 'FUSIO {"event": "warning", "code": "colours-off", "message": "the limits are 0.6 and 1"}'
    fi
    echo 'FUSIO {"event": "built", "file": "x", "caps": 60, "seconds": 1.5}'
    exit
fi

[ -f "$folder" ] && [ "${folder##*/}" = $name.blend ] || exit 1
take() {
    echo 'FUSIO {"event": "progress", "task": "'$1'", "done": 0, "of": 256}'
    date > "$out/demo_$1_$preset.png"
    # Not all of Blender's lines have ended when the script says something.
    printf 'Saved: FUSIO {"event": "rendered", "file": "%s", "seconds": 0.5}\n' "$out/demo_$1_$preset.png"
    if [ "$MOOD" = stuck ]; then
        echo half > "$out/demo_Two_$preset.png"
        touch "$here/stuck"
        cat
        touch "$here/ended"
        exit 1
    fi
}
for argument; do
    case $argument in
    --camera=*) pictures="$pictures ${argument#*=}" shadows="$shadows ${argument#*=}_shadow" ;;
    --placement=*) pictures="$pictures layout_${argument#*=}" ;;
    esac
done
out=$2 preset=$4
mkdir -p "$out"
for name in $pictures $shadows; do take $name; done
"#;

const ONE: [&str; 2] = ["demo_One_preview.png", "demo_One_shadow_preview.png"];
const TWO: [&str; 2] = ["demo_Two_preview.png", "demo_Two_shadow_preview.png"];
const DESK: [&str; 1] = ["demo_layout_desk_preview.png"];

/// A project with two cameras and a placement, and a Blender for it.
struct Studio {
    folder: TempDir,
    fusio: PathBuf,
    mood: &'static str,
}

impl Studio {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let studio = Self {
            folder,
            fusio: env!("CARGO_BIN_EXE_fusio").into(),
            mood: "",
        };
        fs::create_dir(studio.path("bin")).unwrap();
        studio.write_program("bin/blender", FAKE_BLENDER.as_bytes());
        let init = studio.command(&["init"]).output().unwrap();
        assert_eq!(init.status.code(), Some(0), "{init:?}");
        studio.edit("demo/keyset.json", |keyset| {
            keyset["cameras"] = json!({"One": ["base"], "Two": ["base"]});
            keyset["placements"] = json!({"desk": {"layout": "example:hhkb-7u", "kits": ["base"]}});
        });
        studio
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Another process does it: a program cannot be run while somebody has it open to write, and
    /// what the other tests start at that moment would have it open as well.
    fn write_program(&self, name: &str, bytes: &[u8]) {
        let copy = self.path("program");
        fs::write(&copy, bytes).unwrap();
        let mut install = Command::new("install");
        install.args(["-m", "755"]).arg(copy).arg(self.path(name));
        assert!(install.status().unwrap().success());
    }

    fn edit(&self, file: &str, edit: impl FnOnce(&mut Value)) {
        let mut value = serde_json::from_slice(&fs::read(self.path(file)).unwrap()).unwrap();
        edit(&mut value);
        fs::write(self.path(file), value.to_string()).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut path = self.path("bin").into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap());
        let mut command = Command::new(&self.fusio);
        command.args(args).arg("demo").current_dir(&self.folder);
        command.env("PATH", path).env("MOOD", self.mood);
        command
    }

    /// What Blender was asked to do since the last time.
    fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.path("bin/calls")).unwrap_or_default();
        let _ = fs::remove_file(self.path("bin/calls"));
        calls.lines().map(str::to_owned).collect()
    }

    /// Which `-P` scripts Blender was asked to run since the last time.
    fn scripts(&self) -> Vec<PathBuf> {
        let scripts = fs::read_to_string(self.path("bin/scripts")).unwrap_or_default();
        let _ = fs::remove_file(self.path("bin/scripts"));
        scripts.lines().map(PathBuf::from).collect()
    }

    /// Run a `fusio blender` command that works. Returns its report and what it said to people.
    fn run(&self, args: &[&str]) -> (Value, String) {
        let args = [&["blender"], args, &["--json"]].concat();
        let out = self.command(&args).output().unwrap();
        let log = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(0), "{log}");
        (serde_json::from_slice(&out.stdout).unwrap(), log)
    }

    /// Run one that fails. Returns its only error.
    fn fail(&self, args: &[&str], code: i32) -> Value {
        let args = [&["blender"], args, &["--json"]].concat();
        let out = self.command(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["errors"].as_array().unwrap().len(), 1, "{report}");
        report["errors"][0].clone()
    }

    /// Render, and check which pictures that takes.
    #[track_caller]
    fn takes(&self, args: &[&str], pictures: &[&str]) {
        let (report, _) = self.run(&[&["render"], args].concat());
        let written = report["written"].as_array().unwrap().iter();
        let written = written.filter_map(|file| file.as_str()?.strip_prefix("demo/renders/"));
        let mut written: Vec<_> = written.collect();
        let mut expected = pictures.to_vec();
        written.sort_unstable();
        expected.sort_unstable();
        assert_eq!(written, expected);
    }
}

fn wait_for(file: &Path) {
    wait_until(file, || file.exists());
}

fn wait_until(file: &Path, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{}",
            file.display()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn hollow_caps_are_built_when_asked_for_and_not_again() {
    let studio = Studio::new();
    let manifest = || fs::read_to_string(studio.path("demo/build/manifest.json")).unwrap();
    studio.run(&["build", "--underside"]);
    assert!(manifest().contains("underside_uv"));
    studio.run(&["build", "--underside"]);
    assert_eq!(studio.calls().len(), 1);
    studio.run(&["build"]);
    assert!(!manifest().contains("underside_uv"));
    assert_eq!(studio.calls().len(), 1);
}

#[test]
fn pictures_are_taken_once_unless_forced() {
    let studio = Studio::new();
    let everything = [
        "build",
        "render --preset preview --camera=One --camera=Two --placement=desk",
    ];
    let (report, log) = studio.run(&["render"]);
    assert_eq!(studio.calls(), everything);
    let build = json!(["demo/build/colour-report.txt", "demo/build/demo.blend"]);
    let pictures = [ONE[0], TWO[0], DESK[0], ONE[1], TWO[1]];
    let pictures = pictures.map(|name| format!("demo/renders/{name}"));
    let colour = json!({"mean": 0.3, "max": 1.25, "worst": "base.Esc"});
    let warning = json!({"file": "", "path": "", "code": "colours-off", "message": "the limits are 0.6 and 1"});
    let mut written = build.as_array().unwrap().clone();
    written.extend(pictures.iter().map(|file| json!(file)));
    let expected =
        json!({"written": written, "skipped": [], "colour": colour, "warnings": [warning]});
    assert_eq!(report, expected);
    for file in &pictures {
        assert!(studio.path(file).is_file(), "{file}");
    }
    assert!(!studio.path("demo/renders/.unfinished").exists());
    for says in [
        "Rendering 5 pictures",
        "One: 256 samples",
        "Finished demo_One_preview.png in 0.5 s",
        "warning: the limits",
    ] {
        assert!(log.contains(says), "{log}");
    }
    assert!(
        !log.contains("Fra:") && !log.contains("no such library"),
        "{log}"
    );

    let (report, log) = studio.run(&["render"]);
    assert_eq!(report["written"], json!([]));
    assert_eq!(report["skipped"].as_array().unwrap().len(), 5);
    assert_eq!(
        (&report["colour"], &report["warnings"][0]),
        (&colour, &warning)
    );
    assert!(
        log.starts_with("warning: ") && log.lines().count() == 1,
        "{log}"
    );
    let (report, _) = studio.run(&["build"]);
    assert_eq!(
        (&report["written"], &report["skipped"]),
        (&json!([]), &build)
    );
    let out = studio.command(&["blender", "render"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.starts_with("Skipped demo/renders/demo_One_preview.png: "),
        "{text}"
    );
    assert_eq!(studio.calls(), [""; 0]);

    studio.run(&["render", "--force"]);
    assert_eq!(studio.calls(), everything);
}

#[test]
fn only_what_is_missing_or_outdated_is_done_again() {
    let studio = Studio::new();
    studio.takes(&["--camera", "One"], &ONE);
    studio.takes(&["--placement", "desk", "--camera", "One"], &DESK);
    studio.takes(&[], &TWO);
    let calls = ["build", "render --preset preview --camera=One"];
    assert_eq!(studio.calls()[..2], calls);

    // Files that somebody has deleted or changed.
    fs::remove_file(studio.path("demo/renders").join(ONE[1])).unwrap();
    studio.takes(&[], &ONE);
    fs::write(studio.path("demo/renders").join(DESK[0]), "mine").unwrap();
    studio.takes(&[], &DESK);
    fs::remove_dir_all(studio.path("demo/build")).unwrap();
    studio.takes(&[], &[]);
    assert_eq!(
        studio.calls().len(),
        2,
        "no build for pictures that are there"
    );
    fs::remove_file(studio.path("demo/renders").join(TWO[0])).unwrap();
    studio.takes(&["--camera=One"], &[]);
    studio.takes(&[], &TWO);
    assert_eq!(studio.calls()[0], "build");

    // A project that has changed.
    let keyset = studio.path("demo/keyset.json");
    let text = fs::read_to_string(&keyset).unwrap();
    fs::write(&keyset, text + "\n").unwrap();
    studio.takes(&[], &[]);
    assert_eq!(studio.calls(), [""; 0], "that comes out the same");
    studio.edit("demo/keyset.json", |keyset| {
        let desk = keyset["placements"]["desk"].clone();
        keyset["placements"]["shelf"] = desk;
    });
    studio.takes(&[], &["demo_layout_shelf_preview.png"]);
    studio.edit("demo/keyset.json", |keyset| {
        keyset["size"] = json!([800, 600]);
    });
    studio.takes(&["--camera", "Two"], &TWO);
    let rest = [&ONE[..], &DESK, &["demo_layout_shelf_preview.png"]].concat();
    studio.takes(&[], &rest);
    studio.takes(
        &["--preset=final", "--camera", "One"],
        &["demo_One_final.png", "demo_One_shadow_final.png"],
    );
    studio.takes(&[], &[]);
}

#[test]
fn another_blender_or_script_makes_everything_again() {
    let studio = Studio::new();
    studio.takes(&["--camera", "One"], &ONE);
    assert!(!studio.path("demo/build/fusio_cycles.py").exists());
    assert!(!studio.path("demo/build/fusio_common.py").exists());
    let blender = format!("{FAKE_BLENDER}# newer\n");
    studio.write_program("bin/blender", blender.as_bytes());
    studio.takes(&["--camera", "One"], &ONE);
    fs::write(studio.path("mine.py"), "pass").unwrap();
    let with_mine = ["--camera", "One", "--script", "mine.py"];
    studio.takes(&with_mine, &ONE);
    studio.takes(&with_mine, &[]);
    // A sibling fusio_common.py beside --script is hashed into the build key.
    fs::write(studio.path("fusio_common.py"), "# v1\n").unwrap();
    studio.takes(&with_mine, &ONE);
    studio.takes(&with_mine, &[]);
    fs::write(studio.path("fusio_common.py"), "# v2\n").unwrap();
    studio.takes(&with_mine, &ONE);
    assert_eq!(studio.calls().len(), 10);
}

#[test]
fn bundled_scripts_run_outside_build_and_ignore_planted_python_files() {
    let studio = Studio::new();
    let build = studio.path("demo/build");
    fs::create_dir_all(build.join("__pycache__")).unwrap();
    fs::write(build.join("numpy.py"), "raise RuntimeError('planted')").unwrap();
    fs::write(
        build.join("__pycache__/fusio_common.cpython-313.pyc"),
        b"planted",
    )
    .unwrap();
    studio.takes(&["--camera", "One"], &ONE);
    let scripts = studio.scripts();
    assert_eq!(scripts.len(), 2);
    for script in &scripts {
        assert!(!script.starts_with(&build), "ran from build/: {script:?}");
        assert_eq!(
            script.file_name().and_then(|n| n.to_str()),
            Some("fusio_cycles.py")
        );
        // The temporary staging directory is removed once Blender exits.
        assert!(!script.exists(), "staging file leaked: {script:?}");
    }
    // Custom --script still points directly at the user's file so it finds fusio_common.py beside it.
    let custom = studio.path("custom/fusio_cycles.py");
    fs::create_dir_all(custom.parent().unwrap()).unwrap();
    fs::write(&custom, "pass").unwrap();
    fs::write(custom.parent().unwrap().join("fusio_common.py"), "pass").unwrap();
    studio.takes(
        &["--camera", "One", "--script", "custom/fusio_cycles.py"],
        &ONE,
    );
    assert_eq!(
        studio.scripts(),
        vec![
            PathBuf::from("custom/fusio_cycles.py"),
            PathBuf::from("custom/fusio_cycles.py"),
        ]
    );
}

#[test]
fn a_ctrl_c_run_leaves_no_temporary_scripts() {
    let mut studio = Studio::new();
    let tmp = studio.path("tmp");
    fs::create_dir(&tmp).unwrap();
    let staged_dirs = || -> Vec<_> {
        fs::read_dir(&tmp)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("fusio-blender-")
            })
            .collect()
    };

    studio.mood = "slow";
    let mut running = studio
        .command(&["blender", "build"])
        .env("TMPDIR", &tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(&studio.path("bin/building"));
    // Once Blender has emitted `ready`, Fusio drops the staging directory while Blender is still
    // running.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !staged_dirs().is_empty() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        staged_dirs().is_empty(),
        "staging folder still exists while Blender runs"
    );

    let status = Command::new("kill")
        .args(["-INT", &running.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let _ = running.wait().unwrap();
    assert!(
        staged_dirs().is_empty(),
        "Ctrl-C left fusio-blender-* behind"
    );
}

/// Another version of Fusio may export something else of the same project.
#[cfg(target_os = "linux")]
#[test]
fn another_fusio_makes_again_what_it_exports_differently() {
    let mut studio = Studio::new();
    studio.takes(&[], &[&ONE[..], &TWO, &DESK].concat());
    studio.calls();
    let program = fs::read(&studio.fusio).unwrap();
    studio.write_program("same", &program);
    studio.fusio = studio.path("same");
    studio.takes(&[], &[]);
    assert_eq!(studio.calls(), [""; 0]);

    // One with another name for something that only a placement has.
    let (old, new) = (b"typing_angle_deg", b"TYPING_ANGLE_DEG");
    let mut program = program;
    let places = program.windows(old.len()).enumerate();
    let places: Vec<usize> = places
        .filter(|(_, text)| text == old)
        .map(|(at, _)| at)
        .collect();
    assert_ne!(places, [0; 0]);
    for at in places {
        program[at..at + new.len()].copy_from_slice(new);
    }
    studio.write_program("newer", &program);
    studio.fusio = studio.path("newer");
    studio.takes(&[], &DESK);
    studio.takes(&[], &[]);
}

#[test]
fn the_processor_can_do_it_all_and_its_pictures_count_as_well() {
    let studio = Studio::new();
    studio.takes(&["--camera=One", "--cpu"], &ONE);
    let calls = ["build --cpu", "render --preset preview --cpu --camera=One"];
    assert_eq!(studio.calls(), calls);
    studio.takes(&["--camera=One"], &[]);
    studio.run(&["build", "--cpu"]);
    assert_eq!(studio.calls(), [""; 0]);
}

#[test]
fn octane_has_a_blend_file_of_its_own_and_pictures_of_the_same_names() {
    let studio = Studio::new();
    let blend = json!(["demo/build/colour-report.txt", "demo/build/demo.blend"]);
    let octane = json!([
        "demo/build/colour-report-octane.txt",
        "demo/build/demo-octane-legends.png",
        "demo/build/demo-octane.blend",
    ]);
    let nothing = json!([]);
    for (args, files, script) in [
        (&["build"][..], &blend, "fusio_cycles.py"),
        (&["build", "--octane"], &octane, "fusio_octane.py"),
    ] {
        let (report, _) = studio.run(args);
        assert_eq!((&report["written"], &report["skipped"]), (files, &nothing));
        let scripts = studio.scripts();
        assert!(
            scripts.len() == 1 && scripts[0].ends_with(script),
            "{scripts:?}"
        );
    }
    // Neither made the other out of date.
    for (args, files) in [(&["build"][..], &blend), (&["build", "--octane"], &octane)] {
        let (report, _) = studio.run(args);
        assert_eq!((&report["written"], &report["skipped"]), (&nothing, files));
    }
    assert_eq!(studio.calls(), ["build", "build"]);

    let one = ["--camera", "One"];
    studio.takes(&one, &ONE);
    studio.takes(&["--octane", "--camera", "One"], &ONE);
    studio.takes(&["--octane", "--camera", "One"], &[]);
    studio.takes(&one, &ONE);
    let render = "render --preset preview --camera=One";
    assert_eq!(studio.calls(), [render; 3], "both .blend files were there");

    // Its legends are a part of the file.
    fs::remove_file(studio.path("demo/build/demo-octane-legends.png")).unwrap();
    studio.run(&["build"]);
    assert_eq!(studio.calls(), [""; 0]);
    studio.run(&["build", "--octane"]);
    assert_eq!(studio.calls(), ["build"]);
}

#[test]
fn a_build_from_before_octane_still_counts() {
    let studio = Studio::new();
    studio.run(&["build"]);
    studio.edit("demo/build/.fusio.json", |record| {
        let octane = record.as_object_mut().unwrap().remove("octane");
        assert_eq!(octane, Some(Value::Null));
    });
    studio.run(&["build"]);
    assert_eq!(studio.calls(), ["build"]);
    studio.run(&["build", "--octane"]);
    assert_eq!(studio.calls(), ["build"]);
}

#[test]
fn octane_takes_a_script_but_not_the_processor() {
    let studio = Studio::new();
    fs::write(studio.path("mine.py"), "# mine\n").unwrap();
    studio.run(&["build", "--octane", "--script", "mine.py"]);
    assert_eq!(studio.scripts(), [Path::new("mine.py")]);
    assert!(studio.path("demo/build/demo-octane.blend").is_file());
    studio.calls();

    for command in ["build", "render"] {
        let mut fusio = studio.command(&["blender", command, "--octane", "--cpu"]);
        let out = fusio.output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let says = String::from_utf8(out.stderr).unwrap();
        assert!(
            says.contains("--octane") && says.contains("--cpu"),
            "{says}"
        );
    }
    assert_eq!(studio.calls(), [""; 0]);
}

#[test]
fn what_octane_needs_is_said_and_leaves_nothing() {
    let mut studio = Studio::new();
    for (mood, code, advice) in [
        ("no-add-on", "missing-octane", "turn its add-on on"),
        ("no-server", "octane-server-down", "start OctaneServer"),
        ("no-shader", "osl-compile-failed", "the same version"),
    ] {
        studio.mood = mood;
        for command in ["build", "render"] {
            let error = studio.fail(&[command, "--octane"], 1);
            assert_eq!(error["code"], code);
            let message = error["message"].as_str().unwrap();
            assert!(message.contains(advice), "{message}");
            assert!(!studio.path("demo/build/demo-octane.blend").exists());
        }
    }
    studio.calls();
    studio.mood = "";
    studio.takes(&["--octane", "--placement", "desk"], &DESK);
    assert_eq!(studio.calls()[0], "build", "what went wrong does not count");
}

#[test]
fn renders_need_calibrated_lights() {
    let studio = Studio::new();
    let (report, _) = studio.run(&["build", "--no-colour-check"]);
    assert_eq!(
        report,
        json!({"written": ["demo/build/demo.blend"], "skipped": [], "colour": null, "warnings": []})
    );
    studio.run(&["build", "--no-colour-check"]);
    assert_eq!(studio.calls(), ["build --no-colour-check"]);
    studio.takes(&["--camera", "One"], &ONE);
    assert_eq!(studio.calls()[0], "build");
    studio.run(&["build", "--no-colour-check"]);
    assert_eq!(studio.calls(), [""; 0], "it is there, and better");
}

#[test]
fn a_run_that_is_stopped_takes_blender_with_it_and_keeps_what_was_done() {
    let mut studio = Studio::new();
    studio.run(&["render"]);
    studio.calls();
    studio.mood = "stuck";
    let mut stopped = studio
        .command(&["blender", "render", "--force"])
        .spawn()
        .unwrap();
    wait_for(&studio.path("bin/stuck"));

    // Another run waits for its turn.
    studio.mood = "";
    let mut next = studio.command(&["blender", "render", "--json"]);
    let mut next = next
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut log = String::new();
    let mut stderr = BufReader::new(next.stderr.take().unwrap());
    stderr.read_line(&mut log).unwrap();
    assert!(log.starts_with("Waiting for another run"), "{log}");

    stopped.kill().unwrap();
    stopped.wait().unwrap();
    wait_for(&studio.path("bin/ended"));
    let drain = thread::spawn(move || stderr.lines().count());
    let Output { status, stdout, .. } = next.wait_with_output().unwrap();
    drain.join().unwrap();
    assert_eq!(status.code(), Some(0));
    let report: Value = serde_json::from_slice(&stdout).unwrap();
    // The first picture was done, but not its shadow, which comes with it. The rest was still
    // that of the first run, but somebody had asked for new ones.
    assert_eq!(report["skipped"], json!([]));
    let build = "build";
    let all = "render --preset preview --camera=One --camera=Two --placement=desk";
    assert_eq!(studio.calls(), [build, all, all]);
    let second = fs::read_to_string(studio.path("demo/renders").join(TWO[0])).unwrap();
    assert_ne!(second, "half\n");
    assert!(!studio.path("demo/renders/.unfinished").exists());
}

#[test]
fn an_export_to_the_same_folder_waits_for_blender() {
    let mut studio = Studio::new();
    studio.mood = "slow";
    let mut build = studio.command(&["blender", "build"]).spawn().unwrap();
    wait_for(&studio.path("bin/building"));
    let manifest = || -> Value {
        serde_json::from_slice(&fs::read(studio.path("demo/build/manifest.json")).unwrap()).unwrap()
    };
    let placements = |manifest: &Value| manifest["placements"].as_array().map_or(0, Vec::len);
    assert_eq!(placements(&manifest()), 1);

    // This one has no keyboards in it.
    let export = ["export", "--target", "kits", "-o", "demo/build", "--json"];
    let mut export = studio.command(&export);
    let export = export.stdout(Stdio::null()).stderr(Stdio::piped());
    let mut export = export.spawn().unwrap();
    let mut log = String::new();
    let mut stderr = BufReader::new(export.stderr.take().unwrap());
    stderr.read_line(&mut log).unwrap();
    assert!(log.starts_with("Waiting for a run of Blender"), "{log}");
    assert_eq!(placements(&manifest()), 1);
    // Another folder is free.
    let elsewhere = studio.command(&["export", "-o", "elsewhere"]).output();
    assert!(elsewhere.unwrap().status.success());

    fs::write(studio.path("bin/go"), "").unwrap();
    assert!(build.wait().unwrap().success());
    assert!(export.wait().unwrap().success());
    assert_eq!(placements(&manifest()), 0);
    // The .blend file is still right, so the keyboard's picture does not need a new one.
    studio.calls();
    studio.mood = "";
    studio.takes(&["--placement", "desk"], &DESK);
    assert_eq!(studio.calls(), ["render --preset preview --placement=desk"]);
}

#[test]
fn a_build_does_not_count_if_its_export_was_changed_meanwhile() {
    let mut studio = Studio::new();
    studio.mood = "disturbed";
    let error = studio.fail(&["render"], 1);
    assert_eq!(error["code"], "export-changed", "{error}");
    assert_eq!(studio.calls(), ["build"]);
    studio.mood = "";
    studio.takes(&["--placement", "desk"], &DESK);
    let again = ["build", "render --preset preview --placement=desk"];
    assert_eq!(studio.calls(), again);
}

#[test]
fn a_stopped_run_does_not_have_to_take_finished_pictures_again() {
    let mut studio = Studio::new();
    studio.mood = "stuck";
    let args = ["blender", "render", "--placement", "desk"];
    let mut stopped = studio.command(&args).spawn().unwrap();
    wait_for(&studio.path("bin/stuck"));
    // A picture is there a moment before it is noted as done.
    let record = studio.path("demo/renders/.fusio.json");
    let is_noted = || fs::read_to_string(&record).is_ok_and(|text| text.contains(DESK[0]));
    wait_until(&record, is_noted);
    stopped.kill().unwrap();
    stopped.wait().unwrap();
    wait_for(&studio.path("bin/ended"));
    assert!(!studio.path("demo/renders").join(TWO[0]).exists());
    studio.mood = "";
    studio.takes(&[], &[&ONE[..], &TWO].concat());
}

#[test]
fn what_goes_wrong_in_blender_is_said() {
    let mut studio = Studio::new();
    let mut fail = |mood, args: &[&str]| {
        studio.mood = mood;
        let error = studio.fail(args, 1);
        let text = |key: &str| error[key].as_str().unwrap().to_owned();
        (text("code"), text("message"))
    };
    let (code, message) = fail("old", &["render"]);
    assert_eq!(code, "old-blender");
    assert!(
        message.starts_with("this is Blender 4.2, and 5.3 is needed: get a newer one"),
        "{message}"
    );
    let (code, message) = fail("clumsy", &["build"]);
    assert_eq!(code, "internal");
    assert!(
        message.contains("KeyError(3)") && message.contains("\nTraceback"),
        "{message}"
    );
    let (code, message) = fail("crash", &["build"]);
    assert_eq!(code, "blender-crashed");
    assert!(
        message.contains("SIGSEGV") && message.ends_with("\n28\n29\n30"),
        "{message}"
    );
    assert!(!message.contains("\n10\n"), "only the end: {message}");
    let (code, message) = fail("lazy", &["build"]);
    assert_eq!(code, "unfinished");
    assert!(
        message.contains("demo.blend") && message.contains("no such library"),
        "{message}"
    );

    fail("", &["render", "--camera", "One", "--script", "nowhere.py"]);
    studio.mood = "";
    studio.takes(&["--camera", "One"], &ONE);
    studio.mood = "crash";
    studio.fail(&["render", "--force"], 1);
    studio.mood = "";
    studio.takes(&["--camera", "One"], &ONE);
}

#[test]
fn a_missing_blender_is_said_with_what_to_do() {
    let studio = Studio::new();
    let mut command = studio.command(&["blender", "render", "--json"]);
    let out = command.env("PATH", studio.path("demo")).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["errors"][0]["code"], "missing-blender");
    let message = report["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("get version 5.3 or a newer one from https://"),
        "{message}"
    );
}

#[test]
fn problems_of_the_project_do_not_get_as_far_as_blender() {
    let studio = Studio::new();
    let error = studio.fail(&["render", "--camera", "Won"], 2);
    assert_eq!(error["code"], "unknown-camera");
    assert_eq!(error["message"], "unknown camera 'Won' (one of: One, Two)");
    let error = studio.fail(&["render", "--placement", "One"], 2);
    assert_eq!(error["code"], "unknown-placement");
    studio.edit("demo/keyset.json", |keyset| {
        keyset["placements"]["desk"]["kits"] = json!(["bass"]);
    });
    assert_eq!(studio.fail(&["render"], 2)["code"], "unknown-kit");
    assert!(!studio.path("demo/build").exists());
    assert_eq!(studio.calls(), [""; 0]);
}
