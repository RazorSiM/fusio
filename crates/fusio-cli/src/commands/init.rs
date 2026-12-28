//! `fusio init`: scaffold a new keyset project.

use std::path::{Path, PathBuf};

use clap::Args as ClapArgs;
use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::{Diagnostic, ValidationError, files};
use serde_json::json;

use super::{profiles, rows, sculpt_rows};
use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The folder to create. In one that is there already, nothing is changed.
    pub dir: PathBuf,
    /// What to start from.
    #[arg(long, default_value_t, value_parser = templates())]
    pub template: ProjectTemplate,
    /// The profile of its caps.
    #[arg(long, default_value_t, value_parser = profiles())]
    pub profile: ProfileId,
    /// The row of the caps in front of the lower letters, if not the usual one of the profile: R4 for
    /// cherry and R3 for sa.
    #[arg(long, value_name = "ROW", ignore_case = true, value_parser = sculpt_rows())]
    pub bottom_row: Option<SculptRow>,
}

fn templates() -> impl TypedValueParser<Value = ProjectTemplate> {
    let names = ProjectTemplate::ALL.iter();
    let names = names.map(|t| PossibleValue::new(t.as_str()).help(t.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<ProjectTemplate>())
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let name = name_of(&args.dir);
    let project = args
        .template
        .files(&name, rows(args.profile, args.bottom_row)?)?;
    // Before anything is written, so that there is a whole project or none.
    let there = project.iter().map(|(file, _)| args.dir.join(file));
    let there = there.filter(|path| path.symlink_metadata().is_ok());
    let problems: Vec<Diagnostic> = there.map(|path| is_there(&path)).collect();
    if !problems.is_empty() {
        return Err(ValidationError {
            diagnostics: problems,
        }
        .into());
    }
    for (file, text) in &project {
        files::create(&args.dir.join(file), text.as_bytes())?;
    }

    let dir = args.dir.display();
    let written: Vec<&str> = project.iter().map(|(file, _)| file.as_str()).collect();
    Outcome::new(
        &json!({ "project": args.dir, "template": args.template, "name": name, "files": written }),
        format!(
            "Created the keyset {name} in {dir}:\n  {}\n\n\
             Next:\n  \
             change its colours in {}\n  \
             fusio validate {dir}\n  \
             fusio preview {dir} -o {}\n  \
             fusio guide format explains the files",
            written.join("\n  "),
            args.dir.join(written[0]).display(),
            args.dir.join("previews").display(),
        ),
    )
}

/// A keyset is named after its folder.
fn name_of(folder: &Path) -> String {
    let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    if name.is_empty() {
        "Keyset".to_owned()
    } else {
        name.into_owned()
    }
}

fn is_there(path: &Path) -> Diagnostic {
    Diagnostic::new(
        path.display().to_string(),
        "",
        "file-exists",
        "it is there already and may hold your work: choose another folder",
    )
}
