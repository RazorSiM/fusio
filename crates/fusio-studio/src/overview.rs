//! What a project is, at a glance: for a list of projects.

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use fusio_core::FusioError;
use fusio_core::colour::HexColour;
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::{Bitmap, Subject, draw_rgba};
use fusio_core::profile::ProfileId;

use crate::project::Project;

/// A project at a glance.
#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    pub name: String,
    pub profile: ProfileId,
    pub kits: usize,
    pub caps: usize,
    /// The first colours of its palette.
    pub colours: Vec<HexColour>,
    /// How many mistakes its files have.
    pub errors: usize,
    /// How many different caps its keyboards lack.
    pub missing: usize,
    /// When one of its files was changed last.
    pub changed: Option<SystemTime>,
    /// Its first keyboard, or else its kits.
    pub picture: Option<Bitmap>,
}

/// Look at the project in a folder. `None` if there is none to be read. Its picture is so many
/// pixels wide or less.
#[must_use]
pub fn look_at(folder: &Path, width: u32) -> Option<Overview> {
    let compiled = Project::open(folder).compile().ok()?;
    let keyset = compiled.keyset.as_deref()?;
    Some(Overview {
        name: keyset.name.clone(),
        profile: keyset.profile,
        kits: keyset.kits.len(),
        caps: keyset.keys().count(),
        colours: keyset
            .palette
            .iter()
            .take(3)
            .map(|(_, colour)| colour.hex)
            .collect(),
        errors: compiled.mistakes().count(),
        missing: compiled.missing(),
        changed: changed(folder),
        // What cannot be drawn leaves a card without a picture.
        picture: draw(keyset, width).ok(),
    })
}

fn draw(keyset: &Keyset, width: u32) -> Result<Bitmap, FusioError> {
    let layout = keyset.placements.iter().find_map(|placement| {
        let layout = Layout::for_placement(placement, keyset.rows()).ok()?;
        Some((placement, layout))
    });
    let placed = layout
        .as_ref()
        .map(|(placement, layout)| place(keyset, layout, Some(placement)));
    let subject = placed.as_ref().map_or(Subject::Sheet, Subject::Keyboard);
    // How large it is shows only when it is drawn, which is quick at a small scale.
    let small = draw_rgba(keyset, &[subject], 0.5)?.remove(0);
    let scale = f64::from(width) / small.size_mm[0];
    Ok(draw_rgba(keyset, &[subject], scale)?.remove(0))
}

/// When one of a project's files was changed last.
fn changed(folder: &Path) -> Option<SystemTime> {
    let time = |file: &Path| fs::metadata(file).ok()?.modified().ok();
    let folders = ["kits", "layouts", "icons", "novelties", "fonts"].into_iter();
    let files = folders.flat_map(|name| fs::read_dir(folder.join(name)).into_iter().flatten());
    let files = files.filter_map(|file| time(&file.ok()?.path()));
    files.chain(time(&folder.join(KEYSET_FILE))).max()
}
