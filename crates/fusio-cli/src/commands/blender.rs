//! `fusio blender`: the optional headless Blender/Cycles backend.

use std::io::{IsTerminal, stderr};
use std::path::PathBuf;

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use clap::{Args as ClapArgs, Subcommand};
use fusio_core::blender::{Backend, ColourCheck, Done, Event, Pictures};
use fusio_core::preview::kitsheet::Quality;

use super::export;
use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Export the project to its build folder and make a calibrated .blend file there.
    ///
    /// Needs `blender` on the PATH. Does nothing if the .blend file is up to date. It is written
    /// over when it is not, so save your own changes to it under another name.
    Build {
        /// The keyset project: a folder holding keyset.json, or that file.
        project: PathBuf,
        /// Do not calibrate the lights and measure the colours. `render` still does.
        #[arg(long)]
        no_colour_check: bool,
        /// Build even if nothing has changed.
        #[arg(long)]
        force: bool,
        /// Render on the processor, and leave the graphics card alone. That is slower.
        #[arg(long)]
        cpu: bool,
        /// Make the caps hollow, with stems and ribs, to turn them over in Blender.
        #[arg(long)]
        underside: bool,
        /// Run this script instead of the embedded one, to work on it.
        #[arg(long)]
        script: Option<PathBuf>,
    },
    /// Render the project's pictures with Cycles, into its renders folder.
    ///
    /// Needs `blender` on the PATH. Builds the project first if that is out of date, and takes only
    /// the pictures that are missing or out of date. Without --camera or --placement that is any
    /// of them.
    Render {
        /// The keyset project: a folder holding keyset.json, or that file.
        project: PathBuf,
        /// This camera of the kit sheet (repeatable).
        #[arg(long = "camera", value_name = "NAME")]
        cameras: Vec<String>,
        /// The keyboard of this placement (repeatable).
        #[arg(long = "placement", value_name = "NAME")]
        placements: Vec<String>,
        /// Size and number of samples.
        #[arg(long, default_value_t = Quality::Preview, value_parser = presets())]
        preset: Quality,
        /// Build and render even if nothing has changed.
        #[arg(long)]
        force: bool,
        /// Render on the processor, and leave the graphics card alone. That is slower.
        #[arg(long)]
        cpu: bool,
        /// Build with hollow caps, as `build --underside` does.
        #[arg(long)]
        underside: bool,
        /// Run this script instead of the embedded one, to work on it.
        #[arg(long)]
        script: Option<PathBuf>,
    },
}

fn presets() -> impl TypedValueParser<Value = Quality> {
    let names = Quality::ALL.iter();
    let names = names.map(|q| PossibleValue::new(q.as_str()).help(q.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<Quality>())
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let mut progress = Progress::new();
    let mut listener = |event: &Event| progress.show(event);
    let done = match &args.command {
        Command::Build {
            project,
            no_colour_check,
            force,
            cpu,
            underside,
            script,
        } => {
            let backend = Backend {
                project,
                script: script.as_deref(),
                force: *force,
                cpu: *cpu,
                underside: export::underside(*underside),
            };
            backend.build(!no_colour_check, &mut listener)?
        }
        Command::Render {
            project,
            cameras,
            placements,
            preset,
            force,
            cpu,
            underside,
            script,
        } => {
            let pictures = Pictures {
                cameras: cameras.clone(),
                placements: placements.clone(),
            };
            let backend = Backend {
                project,
                script: script.as_deref(),
                force: *force,
                cpu: *cpu,
                underside: export::underside(*underside),
            };
            backend.render(&pictures, *preset, &mut listener)?
        }
    };
    Outcome::new(&done, summary(&done))
}

fn summary(done: &Done) -> String {
    let skipped = done.skipped.iter();
    let skipped = skipped.map(|file| format!("Skipped {}: it is up to date", file.display()));
    let written = done.written.iter();
    let written = written.map(|file| format!("Wrote {}", file.display()));
    let colour = done.colour.iter().map(colours);
    let lines: Vec<_> = skipped.chain(written).chain(colour).collect();
    lines.join("\n")
}

fn colours(check: &ColourCheck) -> String {
    let ColourCheck { mean, max, worst } = check;
    format!(
        "Colours are off by {mean:.2} on average, and by {max:.2} at most, on {worst} (Delta E 2000)"
    )
}

/// What people see of a run while it goes on, on standard error.
struct Progress {
    /// Whether a line can be written over.
    is_terminal: bool,
    /// What is being rendered.
    task: String,
}

impl Progress {
    fn new() -> Self {
        Self {
            is_terminal: stderr().is_terminal(),
            task: String::new(),
        }
    }

    fn show(&mut self, event: &Event) {
        let line = match event {
            Event::Waiting => "Waiting for another run on this project to end".to_owned(),
            Event::Building => "Building with Blender".to_owned(),
            Event::Rendering { pictures: 1 } => "Rendering 1 picture with Blender".to_owned(),
            Event::Rendering { pictures } => format!("Rendering {pictures} pictures with Blender"),
            Event::Colour(check) => colours(check),
            Event::Built { file, seconds } | Event::Rendered { file, seconds } => {
                let name = file.file_name().unwrap_or_default().display();
                format!("Finished {name} in {seconds:.1} s")
            }
            Event::Warning(warning) => format!("warning: {warning}"),
            Event::Progress { task, done, of } => {
                self.show_progress(task, *done, *of);
                return;
            }
        };
        self.clear();
        eprintln!("{line}");
    }

    /// On a terminal this is a line that keeps changing. Elsewhere there is one for each task.
    fn show_progress(&mut self, task: &str, done: u32, of: u32) {
        if self.is_terminal {
            self.clear();
            eprint!("{task}: {done} of {of} samples");
        } else if self.task != task {
            eprintln!("{task}: {of} samples");
        }
        task.clone_into(&mut self.task);
    }

    fn clear(&self) {
        if self.is_terminal && !self.task.is_empty() {
            eprint!("\r\x1b[2K");
        }
    }
}

impl Drop for Progress {
    /// What comes next, an error maybe, starts on an empty line.
    fn drop(&mut self) {
        self.clear();
    }
}
