//! Fusio Studio: a window on a keyset project.
//!
//! - [`shell`]: the window, with the first screen, [`hub`], or a project, and the settings.
//! - [`app`]: what is known of the project that is open, and what happens in it.
//! - [`views`]: the screens, put together from [`components`] in the colours of [`theme`].
//! - [`canvas`]: the kit sheet and the keyboard. Their caps are pictures that `fusio-core` draws, so
//!   that the window and `fusio preview` cannot differ.
//! - [`panel`] and [`typing`]: what is open over the kit sheet, and what is typed into fields.
//! - [`attempts`], [`boards`], [`legends`], [`render`], [`import`]: what the parts of the studio know
//!   besides the project. Each has its screen in [`views`].
//! - [`qmk`]: QMK's keyboards, which two of them need.
//! - [`jobs`]: drawing those pictures beside the window's own work.
//! - [`wizard`]: a new keyset that somebody puts together on the first screen.
//!
//! What a project is and every change to it is in `fusio-studio`, which knows no window.

// On Windows, the program that people get has no terminal beside its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod attempts;
mod audit;
mod boards;
mod canvas;
mod components;
mod deeds;
mod hsv;
mod hub;
mod icons;
mod import;
mod iso;
mod jobs;
mod legends;
mod palette;
mod panel;
mod qmk;
mod render;
mod shell;
#[cfg(test)]
mod testing;
mod theme;
mod typing;
mod views;
mod wizard;

use std::path::PathBuf;
use std::process::ExitCode;

use fusio_studio::config::{self, Config, ThemeMode};
use fusio_studio::session;

use shell::Shell;

const USAGE: &str = "\
usage: fusio-studio [--dark | --light] [<project>]

<project>: a folder with a keyset.json, or that file. Without one, the first screen lists those that
were open. --dark and --light are for this time only.";

fn main() -> ExitCode {
    let (mut project, mut theme) = (None, None);
    for argument in std::env::args_os().skip(1) {
        match argument.to_str() {
            Some("--light") => theme = Some(ThemeMode::Light),
            Some("--dark") => theme = Some(ThemeMode::Dark),
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Some(other) if other.starts_with('-') => return misused(),
            _ if project.is_some() => return misused(),
            _ => project = Some(PathBuf::from(argument)),
        }
    }
    let file = config::usual_file();
    let config = file.as_deref().map(Config::load).unwrap_or_default();
    let mut shell = Shell::new(config, file, session::usual_folder());
    if let Some(theme) = theme {
        shell.wear(theme);
    }
    let begun = match shell.begin(project.as_deref()) {
        Ok(begun) => begun,
        Err(why) => {
            say(&why);
            return ExitCode::from(2);
        }
    };
    match shell::run(shell, begun) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say(&format!("the window cannot open: {error}"));
            ExitCode::FAILURE
        }
    }
}

fn misused() -> ExitCode {
    say(USAGE);
    ExitCode::from(2)
}

/// Say why there is no window. Where nobody sees a terminal, that takes a small one.
fn say(why: &str) {
    eprintln!("{why}");
    if cfg!(all(windows, not(debug_assertions))) {
        let dialog = rfd::MessageDialog::new().set_title("Fusio Studio");
        let dialog = dialog.set_level(rfd::MessageLevel::Error);
        let _ = dialog.set_description(why).show();
    }
}
