//! Fusio Studio: a window on a keyset project.
//!
//! - [`app`]: what the window knows, and what happens in it.
//! - [`views`]: the screens, put together from [`components`] in the colours of [`theme`].
//! - [`canvas`]: the kit sheet and the keyboard. Their caps are pictures that `fusio-core` draws, so
//!   that the window and `fusio preview` cannot differ.
//! - [`jobs`]: drawing those pictures beside the window's own work.
//! - [`spatial`]: which cap is where the pointer is.

mod app;
mod canvas;
mod components;
mod icons;
mod jobs;
mod spatial;
mod theme;
mod views;

use std::path::PathBuf;
use std::process::ExitCode;

use fusio_core::kit::keyset::Keyset;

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
    let keyset = match Keyset::load(&project) {
        Ok(keyset) => keyset,
        Err(problems) => {
            eprintln!("{problems}");
            return ExitCode::from(2);
        }
    };
    match app::run(Studio::new(keyset, tokens)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("the window cannot open: {error}");
            ExitCode::FAILURE
        }
    }
}
