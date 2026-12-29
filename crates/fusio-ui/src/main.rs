//! Fusio Studio: a window on a keyset project.
//!
//! - [`app`]: what the window knows, and what happens in it.
//! - [`views`]: the screens, put together from [`components`] in the colours of [`theme`].
//! - [`canvas`]: the kit sheet and the keyboard. Their caps are pictures that `fusio-core` draws, so
//!   that the window and `fusio preview` cannot differ.
//! - [`panel`] and [`typing`]: what is open over the kit sheet, and what is typed into fields.
//! - [`jobs`]: drawing those pictures beside the window's own work.
//!
//! What a project is and every change to it is in `fusio-studio`, which knows no window.

mod app;
mod canvas;
mod components;
mod deeds;
mod hsv;
mod icons;
mod jobs;
mod panel;
mod theme;
mod typing;
mod views;

use std::path::PathBuf;
use std::process::ExitCode;

use app::Studio;
use theme::{DARK, LIGHT};

const USAGE: &str = "usage: fusio-studio [--light] <project>";

fn main() -> ExitCode {
    let (mut project, mut tokens) = (None, &DARK);
    for argument in std::env::args_os().skip(1) {
        if argument == "--light" {
            tokens = &LIGHT;
        } else if project.is_none() && !argument.to_string_lossy().starts_with('-') {
            project = Some(PathBuf::from(argument));
        } else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    let Some(project) = project else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let studio = match Studio::open(&project, tokens) {
        Ok(studio) => studio,
        Err(problems) => {
            for problem in problems {
                eprintln!("{problem}");
            }
            return ExitCode::from(2);
        }
    };
    match app::run(studio) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("the window cannot open: {error}");
            ExitCode::FAILURE
        }
    }
}
