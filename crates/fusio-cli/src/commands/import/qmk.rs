//! `fusio import qmk`: a keyboard of the QMK firmware as a layout.

use std::fmt::Write as _;
use std::path::Path;

use fusio_core::kit::import::LayoutImport;
use fusio_core::layout::model::Layout;
use fusio_core::profile::ProfileId;
use fusio_core::qmk::archive::{Archive, Cache, Event};
use fusio_core::qmk::board::{Board, BoardLayout, Boards};
use fusio_core::qmk::import;
use fusio_core::{ValidationError, files, schema};
use serde_json::json;

use super::{coverage_hint, told};
use crate::output::{CommandResult, Outcome, say};

/// How much of a commit's name people need to find it.
const SHORT_COMMIT: usize = 12;

/// Write a layout of the board of this name. A `refresh` fetches QMK's repository again first.
pub fn run(
    board: &str,
    layout: Option<&str>,
    out: &Path,
    angle: f64,
    refresh: bool,
) -> CommandResult {
    let archive = Cache::of_this_system()?.open(refresh, &mut |event| match event {
        Event::Fetching { address, megabytes } => {
            say(&format!(
                "Fetching QMK's repository, about {megabytes} MB, from {address}"
            ));
        }
    })?;
    let board = Boards::new(&archive).find(board)?;
    let chosen = board.layout(layout)?;
    let import = import::layout(&archive, &board, chosen, angle)?;
    files::create(out, schema::write(&import.layout)?.as_bytes())?;

    let LayoutImport { layout, notes } = &import;
    let (name, seats) = (&layout.name, layout.seats.len());
    let commit = Some(archive.commit()).filter(|commit| !commit.is_empty());
    let short = commit.map(|commit| commit.get(..SHORT_COMMIT).unwrap_or(commit));
    let mut text = format!(
        "Wrote {}: the layout {name} with {seats} seats, at {angle} degrees.\n\
         It is from QMK's repository of {}{}.\n{}\n",
        out.display(),
        archive.date(),
        short.map_or_else(String::new, |commit| format!(", commit {commit}")),
        told(notes),
    );
    let mut report = json!({
        "file": out,
        "as": "layout",
        "name": name,
        "seats": seats,
        "typing_angle_deg": angle,
        "source": {
            "board": board.name,
            "layout": chosen.name,
            "commit": commit,
            "date": archive.date(),
        },
        "loads": true,
        "notes": notes,
    });
    if let Err(problems) = loaded(&import) {
        let others = others_that_load(&archive, &board, chosen);
        text += &not_loaded(&problems, &board, &others);
        report["loads"] = json!(false);
        report["layouts_that_load"] = json!(others);
    } else {
        text += &coverage_hint(out);
    }
    Outcome::new(&report, text)
}

/// Whether Fusio can use a layout. QMK does not mind if keys lie on each other, and Fusio does.
fn loaded(import: &LayoutImport) -> Result<Layout, ValidationError> {
    Layout::new(&import.layout, "", ProfileId::default())
}

/// The names of the board's other layouts that Fusio can use.
fn others_that_load<'b>(archive: &Archive, board: &'b Board, chosen: &BoardLayout) -> Vec<&'b str> {
    let others = board.layouts.iter().filter(|l| l.name != chosen.name);
    let loads = |layout: &&BoardLayout| {
        let import = import::layout(archive, board, layout, 0.0);
        import.is_ok_and(|import| loaded(&import).is_ok())
    };
    others
        .filter(loads)
        .map(|layout| layout.name.as_str())
        .collect()
}

/// What is wrong with a layout that Fusio cannot use, and what to do.
fn not_loaded(problems: &ValidationError, board: &Board, others: &[&str]) -> String {
    let mut text = "Fusio does not load this layout as it is:\n".to_owned();
    if let Some(first) = problems.diagnostics.first() {
        let _ = writeln!(text, "  {first}");
    }
    if let Some(more @ 1..) = problems.len().checked_sub(1) {
        let _ = writeln!(text, "  and {more} more like it");
    }
    let remedy = match (others, board.layouts.len()) {
        ([], 1) => "It is the board's only layout, so move or delete such seats in the file.",
        ([], _) => {
            "The board's other layouts have the same trouble, so move or delete such seats in the \
             file."
        }
        ([one], _) => &format!("The board's layout {one} loads: choose it with --layout."),
        _ => &format!(
            "These other layouts of the board load, choose one with --layout: {}.",
            others.join(", ")
        ),
    };
    text + remedy
}
