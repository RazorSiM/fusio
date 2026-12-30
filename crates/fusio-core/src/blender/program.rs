//! Running the script inside Blender, and hearing what it has to say.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::Renderer;
use super::record::{digest, identity};
use crate::colour::HexColour;
use crate::process::quiet;
use crate::{Diagnostic, FusioError, files};

/// Shared Python helpers imported by Blender backend scripts.
const COMMON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../backends/blender/fusio_common.py"
));
const COMMON_FILE: &str = "fusio_common.py";
const DOWNLOADS: &str = "https://www.blender.org/download/";

/// Ends Blender when its standard input does. Only this process has the other end of that, so
/// Blender ends however this process does, even if it has no time to say goodbye.
const END_WITH_INPUT: &str = "\
import os, threading
def watch():
    try:
        while os.read(0, 1):
            pass
    finally:
        os._exit(1)
threading.Thread(target=watch, daemon=True).start()
";

/// How many lines of Blender's own output an error quotes.
const LAST_LINES: usize = 20;

/// Blender, with the script to run.
pub struct Program {
    blender: PathBuf,
    renderer: Renderer,
    /// A script to run instead of the usual one.
    script: Option<PathBuf>,
    /// Another one if either is replaced, or for another renderer.
    id: String,
}

/// What the script says, in the lines meant for its caller.
#[derive(Debug, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Line {
    Ready,
    Progress { task: String, done: u32, of: u32 },
    Warning { code: String, message: String },
    Error { code: String, message: String },
    Colour(ColourCheck),
    Built { seconds: f64 },
    Rendered { file: PathBuf, seconds: f64 },
}

/// How far the rendered colours are from the palette's, as CIEDE2000 differences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColourCheck {
    pub mean: f64,
    pub max: f64,
    /// The name of the cap with the largest one.
    pub worst: String,
    /// How strong the lights are with which this was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig_scale: Option<f64>,
    /// Every cap that was measured, the one that is furthest off first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<ProbeResult>,
}

/// What a cap's top was measured to have, against what it should.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeResult {
    /// The cap's name.
    pub cap: String,
    /// Its colour in the palette.
    pub wanted: HexColour,
    pub rendered: HexColour,
    /// How far they are apart, as a CIEDE2000 difference.
    pub delta_e: f64,
    /// The same with the sheen and the glints of the flakes, for a metallic one: pictures show those,
    /// and they are left out otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_glints: Option<f64>,
}

/// Stops a run from another thread, by any of its copies. One that was used stops every run that it
/// is given to.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<Stop>);

#[derive(Debug, Default)]
struct Stop {
    is_asked: AtomicBool,
    /// The Blender that runs now.
    blender: Mutex<Option<Arc<Running>>>,
}

/// The code of a run that was stopped.
pub const CANCELLED: &str = "cancelled";

impl Cancel {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Stop. Blender ends at once, and the run with it: it returns the error [`CANCELLED`]. Pictures
    /// that are done by then stay, and nothing is left of the one that is not.
    pub fn cancel(&self) {
        self.0.is_asked.store(true, Ordering::SeqCst);
        if let Some(blender) = held(&self.0.blender).take() {
            blender.end();
        }
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.is_asked.load(Ordering::SeqCst)
    }

    /// The error of a run that was stopped, if this one was.
    pub(super) fn check(&self) -> Result<(), FusioError> {
        if self.is_cancelled() {
            return Err(failure(CANCELLED, "the run was stopped", ""));
        }
        Ok(())
    }

    fn holds(&self, blender: Option<Arc<Running>>) {
        *held(&self.0.blender) = blender;
        // Somebody may have asked for it just before.
        if self.is_cancelled() {
            self.cancel();
        }
    }
}

/// Blender in the hands of whoever may stop it, for as long as the run goes on.
struct Held<'a>(&'a Cancel);

impl<'a> Held<'a> {
    fn by(cancel: &'a Cancel, blender: &Arc<Running>) -> Self {
        cancel.holds(Some(Arc::clone(blender)));
        Self(cancel)
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        // However the run ends, nothing but the run itself may keep Blender.
        self.0.holds(None);
    }
}

/// What a lock holds. Nothing here leaves it half changed, so it does not matter whether somebody
/// who had it has failed.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Program {
    /// The Blender at a path, or else the one on the `PATH`, with the script for a renderer or one's
    /// own.
    pub fn find(
        renderer: Renderer,
        script: Option<&Path>,
        blender: Option<&Path>,
    ) -> Result<Self, FusioError> {
        let blender = match blender {
            Some(file) if file.is_file() => file.to_owned(),
            Some(file) => {
                let message = format!("there is no Blender at {}", file.display());
                return Err(failure("missing-blender", &message, ""));
            }
            None => Self::on_path(renderer)?,
        };
        let (text, common): (Cow<[u8]>, Cow<[u8]>) = match script {
            Some(file) => {
                let text = fs::read(file).map_err(|error| FusioError::io(file, error))?;
                let sibling = file.parent().map(|dir| dir.join(COMMON_FILE));
                let common = match sibling {
                    Some(path) if path.is_file() => {
                        fs::read(&path).map_err(|error| FusioError::io(&path, error))?
                    }
                    _ => Vec::new(),
                };
                (text.into(), common.into())
            }
            None => (
                renderer.script().1.as_bytes().into(),
                COMMON.as_bytes().into(),
            ),
        };
        Ok(Self {
            id: digest([
                identity(&blender)?.as_bytes(),
                renderer.name().as_bytes(),
                &text,
                &common,
            ]),
            blender,
            renderer,
            script: script.map(Path::to_owned),
        })
    }

    fn on_path(renderer: Renderer) -> Result<PathBuf, FusioError> {
        let folders = env::var_os("PATH").unwrap_or_default();
        let name = format!("blender{}", env::consts::EXE_SUFFIX);
        let mut files = env::split_paths(&folders).map(|folder| folder.join(&name));
        files.find(|file| file.is_file()).ok_or_else(|| {
            let message = format!(
                "Blender is not installed, or `blender` is not on the PATH: get version \
                 {} or a newer one from {DOWNLOADS}",
                renderer.oldest_blender()
            );
            failure("missing-blender", &message, "")
        })
    }

    /// What tells one result from another: the digest of what it shows, and of what makes it.
    pub fn key(&self, shows: &str) -> String {
        digest([self.id.as_bytes(), shows.as_bytes()])
    }

    /// Run the script, and pass on what it says. Returns the last lines of Blender's own output,
    /// for the case that the script has not done what it should.
    ///
    /// The usual script is put into a fresh temporary folder so files in a project's `build/`
    /// folder can never shadow its imports.
    pub fn run(
        &self,
        arguments: &[OsString],
        cancel: Option<&Cancel>,
        mut listener: impl FnMut(Line) -> Result<(), FusioError>,
    ) -> Result<String, FusioError> {
        let unused = Cancel::new();
        let cancel = cancel.unwrap_or(&unused);
        cancel.check()?;
        let (mut staging, script) = if let Some(script) = &self.script {
            (None, script.clone())
        } else {
            let staging = tempfile::Builder::new()
                .prefix("fusio-blender-")
                .tempdir()
                .map_err(|error| FusioError::io(env::temp_dir(), error))?;
            files::save(&staging.path().join(COMMON_FILE), COMMON.as_bytes())?;
            let (name, text) = self.renderer.script();
            let file = staging.path().join(name);
            files::save(&file, text.as_bytes())?;
            (Some(staging), file)
        };
        let failed = |error| FusioError::io(&self.blender, error);
        let (blender, output) = self.start(&script, arguments).map_err(failed)?;
        let blender = Arc::new(blender);
        let _held = Held::by(cancel, &blender);
        let mut last_lines = VecDeque::new();
        let mut problem = None;
        for line in BufReader::new(output).split(b'\n') {
            let line = line.map_err(failed)?;
            let line = String::from_utf8_lossy(&line);
            match parse(&line) {
                Some(Line::Ready) => {
                    // Blender has loaded both scripts; drop the temp folder now so stopping
                    // this process (Ctrl-C or kill) leaves nothing behind.
                    staging.take();
                }
                Some(Line::Error { code, message }) => {
                    staging.take();
                    problem = Some((code, message));
                }
                Some(line) => {
                    staging.take();
                    listener(line)?;
                }
                None if line.trim().is_empty() => {}
                None => {
                    if last_lines.len() == LAST_LINES {
                        last_lines.pop_front();
                    }
                    last_lines.push_back(line.trim_end().to_owned());
                }
            }
        }
        let status = blender.wait().map_err(failed)?;
        cancel.check()?;
        let last_lines = Vec::from(last_lines).join("\n");
        match problem {
            Some((code, message)) => Err(self.explain(code, &message, &last_lines)),
            None if status.success() => Ok(last_lines),
            None => {
                let message = format!("Blender crashed ({status})");
                Err(failure("blender-crashed", &message, &last_lines))
            }
        }
    }

    /// Start Blender. What it prints comes out of one pipe, errors and all.
    fn start(
        &self,
        script: &Path,
        arguments: &[OsString],
    ) -> io::Result<(Running, io::PipeReader)> {
        let (output, writer) = io::pipe()?;
        let mut child = quiet(&self.blender)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .arg("-b")
            .args(self.renderer.startup())
            .args(["--python-exit-code", "1"])
            .args(["--python-expr", END_WITH_INPUT, "-P"])
            .arg(script)
            .arg("--")
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(writer.try_clone()?)
            .stderr(writer)
            .spawn()?;
        let running = Running {
            input: Mutex::new(child.stdin.take()),
            child: Mutex::new(child),
        };
        Ok((running, output))
    }

    /// The error that the script reports, with what helps to deal with it.
    fn explain(&self, code: String, message: &str, last_lines: &str) -> FusioError {
        match code.as_str() {
            "old-blender" => {
                let message = format!(
                    "{message}: get a newer one from {DOWNLOADS} and put it on the PATH before {}",
                    self.blender.display()
                );
                failure(code, &message, "")
            }
            "missing-octane" => {
                let message = format!(
                    "{message}: install OctaneRender for Blender, turn its add-on on in Blender's \
                     preferences and save them"
                );
                failure(code, &message, "")
            }
            "octane-server-down" => {
                let message = format!("{message}: start OctaneServer, and then run this again");
                failure(code, &message, "")
            }
            "osl-compile-failed" => {
                let message = format!(
                    "{message}: OctaneServer and the add-on have to be of the same version"
                );
                failure(code, &message, "")
            }
            // Python's own report of the error is among them.
            "internal" => failure(code, message, last_lines),
            _ => failure(code, message, ""),
        }
    }
}

/// Blender while it runs. It does not outlive this.
#[derive(Debug)]
struct Running {
    /// It ends when this is closed, see [`END_WITH_INPUT`].
    input: Mutex<Option<ChildStdin>>,
    child: Mutex<Child>,
}

impl Running {
    /// Make it end. Closing its input does that too if what was started, and is killed here, is only
    /// a launcher. Neither does anything if it has ended by itself.
    fn end(&self) {
        drop(held(&self.input).take());
        let _ = held(&self.child).kill();
    }

    /// Wait for its end, which has to be near: nobody can kill it in the meantime.
    fn wait(&self) -> io::Result<ExitStatus> {
        drop(held(&self.input).take());
        held(&self.child).wait()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.end();
        let _ = self.wait();
    }
}

/// What the script says in a line of Blender's output, if it is one of its own. Blender may have
/// left half a line of something else before it.
fn parse(line: &str) -> Option<Line> {
    let (_, event) = line.split_once("FUSIO ")?;
    serde_json::from_str(event).ok()
}

/// The error of a run that has gone wrong, with the last lines of Blender's output if they help.
pub fn failure(code: impl Into<Cow<'static, str>>, message: &str, last_lines: &str) -> FusioError {
    let message = if last_lines.is_empty() {
        message.to_owned()
    } else {
        format!("{message}. The last lines of its output:\n{last_lines}")
    };
    FusioError::External(Diagnostic::new("", "", code, message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_lines_of_the_script_count() {
        assert!(matches!(
            parse(r#"FUSIO {"event": "ready"}"#),
            Some(Line::Ready)
        ));
        assert!(matches!(
            parse(r#"FUSIO {"event": "built", "file": "a.blend", "caps": 3, "seconds": 1.5}"#),
            Some(Line::Built { .. })
        ));
        assert!(matches!(
            parse(r#"Fra:1 Mem:12FUSIO {"event": "progress", "task": "A", "done": 1, "of": 8}"#),
            Some(Line::Progress { done: 1, of: 8, .. })
        ));
        for noise in [
            "",
            "FUSIO built",
            r#"FUSIO {"event": "rendered"}"#,
            r#"{"event": "built", "seconds": 1}"#,
        ] {
            assert!(parse(noise).is_none(), "{noise}");
        }
    }
}
