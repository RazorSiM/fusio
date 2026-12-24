//! `fusio import`: bring other formats in as native Fusio files.

mod qmk;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use fusio_core::kit::kle::{KitImport, Kle, LayoutImport, Note};
use fusio_core::layout::model::TYPING_ANGLES;
use fusio_core::{Diagnostic, FusioError, files, schema};
use serde::Serialize;
use serde_json::{Value, json};

use crate::output::{CommandResult, Context, Outcome};

/// A layout's typing angle if the command does not say it, in degrees.
const USUAL_ANGLE: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ImportTarget {
    /// Its caps, with legends and styles, for a keyset's `kits` folder.
    Kit,
    /// Its switch positions, for caps to be placed on.
    Layout,
}

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Convert a keyboard-layout-editor (KLE) file.
    ///
    /// The file is a download, or the text of the editor's Raw data tab. What it does not say is
    /// found out and listed in the result, and so is what is left out:
    ///
    /// - Sculpt rows are those in the profile text, such as `CHERRY R3`. Without one they go by
    ///   where the keys are: three rows of letters are R2, R3 and R4, all above them R1.
    ///
    /// - Labels become standard legends (`fusio list legends`). Those that are none stay as text.
    ///
    /// - Each combination of colours becomes a style of a kit: `alpha` is the one of most letters,
    ///   `mod` of most modifiers, `accent` the only other one or that of Esc or Enter, and the rest
    ///   are `style-1`, `style-2` and so on. The result has their `palette` and `styles` to put into
    ///   keyset.json.
    #[command(verbatim_doc_comment)]
    Kle {
        /// The KLE file.
        file: PathBuf,
        /// What to make of it.
        #[arg(long = "as", value_enum)]
        target: ImportTarget,
        /// The file to write. One that is there already is left as it is.
        #[arg(short, long)]
        out: PathBuf,
        /// How far the keyboard leans towards the typist, in degrees (6 if left out). Only for a
        /// layout: a kit has no angle, and with one it is an error.
        #[arg(long, value_parser = angle, allow_negative_numbers = true)]
        angle: Option<f64>,
    },
    /// Write a keyboard of the QMK firmware as a layout.
    ///
    /// QMK's repository has the layouts of some 3,000 keyboards, and its standard layouts. The
    /// first time, curl fetches it, about 15 MB, and Fusio keeps it. What it does not say is found
    /// out and listed in the result, and so is what is left out:
    ///
    /// - Legends are what the keys do in the board's default keymap. Its keycaps may say something
    ///   else, above all right of the spacebar, so the modifiers there accept each other.
    ///
    /// - Sculpt rows go by where the keys are.
    #[command(verbatim_doc_comment)]
    Qmk {
        /// Its folder in QMK, such as `maker/board/rev1`, or a standard layout such as
        /// `60_ansi_tsangan`.
        board: String,
        /// Which of its layouts, if it has several. A wrong name lists them.
        #[arg(long)]
        layout: Option<String>,
        /// The file to write. One that is there already is left as it is.
        #[arg(short, long)]
        out: PathBuf,
        /// How far the keyboard leans towards the typist, in degrees.
        #[arg(long, value_parser = angle, allow_negative_numbers = true, default_value_t = USUAL_ANGLE)]
        angle: f64,
        /// Fetch QMK's repository again, to have its newest boards.
        #[arg(long)]
        refresh: bool,
    },
}

fn angle(text: &str) -> Result<f64, String> {
    let angle = text.parse().ok();
    let level = |angle: &f64| TYPING_ANGLES.contains(angle);
    angle.filter(level).ok_or_else(|| {
        let (least, most) = TYPING_ANGLES.into_inner();
        format!("not an angle from {least} to {most} degrees")
    })
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    match &args.command {
        Command::Kle {
            file,
            target: ImportTarget::Kit,
            out,
            angle: None,
        } => kit(file, out),
        Command::Kle {
            target: ImportTarget::Kit,
            ..
        } => Err(Diagnostic::new(
            "",
            "",
            "angle-on-kit",
            "a kit has no typing angle: leave out --angle, or import it --as layout",
        )
        .into()),
        Command::Kle {
            file,
            target: ImportTarget::Layout,
            out,
            angle,
        } => layout(file, out, angle.unwrap_or(USUAL_ANGLE)),
        Command::Qmk {
            board,
            layout,
            out,
            angle,
            refresh,
        } => qmk::run(board, layout.as_deref(), out, *angle, *refresh),
    }
}

fn read(file: &Path) -> Result<Kle, FusioError> {
    let name = file.display().to_string();
    let bytes = fs::read(file).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => {
            Diagnostic::new(name.as_str(), "", "missing-file", "there is no such file").into()
        }
        _ => FusioError::io(file, error),
    })?;
    let text = String::from_utf8(bytes)
        .map_err(|_| Diagnostic::new(name.as_str(), "", "not-json", "it is not UTF-8 text"))?;
    Ok(Kle::read(&text, &name)?)
}

/// The keyboard's name in the file, else that of the file to write.
fn name_of(kle: &Kle, out: &Path) -> String {
    let stem = || out.file_stem().unwrap_or_default().to_string_lossy();
    kle.name()
        .map_or_else(|| stem().into_owned(), str::to_owned)
}

fn kit(file: &Path, out: &Path) -> CommandResult {
    let kle = read(file)?;
    let KitImport {
        kit,
        palette,
        styles,
        notes,
    } = kle.kit(&name_of(&kle, out))?;
    files::create(out, schema::write(&kit)?.as_bytes())?;

    let mut text = format!(
        "Wrote {}: the kit {} with {} keys.\n",
        out.display(),
        kit.name,
        kit.keys.len()
    );
    text += &told(&notes);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for key in &kit.keys {
        *counts.entry(&key.style).or_default() += 1;
    }
    let of_keys = styles
        .names()
        .map(|name| format!("{name} ({})", counts[name]));
    let id = out.file_stem().unwrap_or_default().to_string_lossy();
    let _ = write!(
        text,
        "\nIts styles, with how many keys have them: {}.\n\
         To use it, keep it in the `kits` folder, list {{\"kit\": \"{id}\", \"at\": [x, y]}} under \
         `kits` in keyset.json, and add its colours there:\n\n  \"palette\": {},\n  \"styles\": {}\n",
        of_keys.collect::<Vec<_>>().join(", "),
        field(&palette)?,
        field(&styles)?,
    );
    let listed: Vec<Value> = styles
        .iter()
        .map(|(name, style)| {
            let hex = |colour: &str| palette.get(colour).map(|colour| colour.hex);
            let mut listed = json!({
                "name": name,
                "cap": hex(&style.cap),
                "legend": hex(&style.legend),
                "keys": counts[name],
            });
            if let Some(sub) = &style.sub {
                listed["sub"] = json!(hex(sub));
            }
            listed
        })
        .collect();
    Outcome::new(
        &json!({
            "file": out,
            "as": "kit",
            "name": kit.name,
            "keys": kit.keys.len(),
            "styles": listed,
            "keyset": {"palette": palette, "styles": styles},
            "notes": notes,
        }),
        text,
    )
}

fn layout(file: &Path, out: &Path, angle: f64) -> CommandResult {
    let kle = read(file)?;
    let LayoutImport { layout, notes } = kle.layout(&name_of(&kle, out), angle)?;
    files::create(out, schema::write(&layout)?.as_bytes())?;
    let (name, seats) = (&layout.name, layout.seats.len());
    Outcome::new(
        &json!({
            "file": out,
            "as": "layout",
            "name": name,
            "seats": seats,
            "typing_angle_deg": angle,
            "notes": notes,
        }),
        format!(
            "Wrote {}: the layout {name} with {seats} seats, at {angle} degrees.\n{}\n{}",
            out.display(),
            told(&notes),
            coverage_hint(out),
        ),
    )
}

/// What to do next with a layout.
fn coverage_hint(file: &Path) -> String {
    format!(
        "To see which of them a keyset has caps for:\n  fusio coverage <project> --layout {}",
        file.display()
    )
}

/// The value of a field in keyset.json, as it stands there.
fn field(value: &impl Serialize) -> Result<String, FusioError> {
    Ok(schema::write(value)?.trim_end().replace('\n', "\n  "))
}

/// The notes for people, those of a kind together and only the first of many.
fn told(notes: &[Note]) -> String {
    const MOST: usize = 5;
    let mut codes: Vec<&str> = Vec::new();
    for note in notes {
        if !codes.contains(&note.code) {
            codes.push(note.code);
        }
    }
    let mut text = String::new();
    for code in codes {
        let of_kind: Vec<&Note> = notes.iter().filter(|note| note.code == code).collect();
        for note in of_kind.iter().take(MOST) {
            let place = if note.path.is_empty() {
                String::new()
            } else {
                format!("{}: ", note.path)
            };
            let _ = writeln!(text, "  {place}{} [{code}]", note.message);
        }
        if let Some(more @ 1..) = of_kind.len().checked_sub(MOST) {
            let _ = writeln!(text, "  and {more} more [{code}] (--json has them all)");
        }
    }
    text
}
