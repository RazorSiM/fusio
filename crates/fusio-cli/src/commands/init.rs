//! `fusio init`: scaffold a new keyset project.

use std::path::{Path, PathBuf};

use clap::Args as ClapArgs;
use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use fusio_core::kit::iso::{IsoKitOptions, IsoMods, build_iso_kit};
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::layout::ExampleBoard;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{
    self, KeyboardCameras, KeysetFile, KitEntry, LayoutRef, LegendOptions, LocaleRef, NameMap,
    Placement,
};
use fusio_core::{Diagnostic, ValidationError, files};
use serde_json::json;

use super::kit::resolve_iso_inputs;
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
    /// Add an ISO / regional language kit (repeatable: `nordeuk`, `uk`, `de`, `fr`, `it`, `es`, …).
    #[arg(long = "iso", value_name = "LOCALE")]
    pub iso: Vec<String>,
}

fn templates() -> impl TypedValueParser<Value = ProjectTemplate> {
    let names = ProjectTemplate::ALL.iter();
    let names = names.map(|t| PossibleValue::new(t.as_str()).help(t.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<ProjectTemplate>())
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let name = name_of(&args.dir);
    let rows = rows(args.profile, args.bottom_row)?;
    let mut project = args.template.files(&name, rows)?;
    if !args.iso.is_empty() {
        let inputs = resolve_iso_inputs(&args.iso, &[], None)?;
        let resolved: Vec<_> = inputs.resolved.into_iter().map(|(loc, _)| loc).collect();
        let labels = inputs.labels;
        let slug = inputs.default_slug;
        let mut memory = MemoryFiles::default();
        for (file, text) in &project {
            memory.files.insert(file.clone(), text.clone());
        }
        let loaded = Keyset::load_draft(Path::new(""), &memory);
        let existing = loaded.keyset.as_ref();
        let mut built = build_iso_kit(IsoKitOptions {
            name: None,
            locales: resolved,
            rows,
            full: false,
            iso_mods: IsoMods::Basic,
            existing,
            dedupe: true,
            legends: LegendOptions::default(),
        })?;
        let mut problems = ValidationError::new();
        let mut keyset_file: KeysetFile =
            schema::read(&project[0].1, KEYSET_FILE, &mut problems).ok_or(problems)?;
        if !built.kit.keys.is_empty() {
            let taken_ids: Vec<&str> = keyset_file.kits.iter().map(|k| k.kit.as_str()).collect();
            let slug = free_name(&slug, "-", &taken_ids);
            let taken_names: Vec<&str> = existing
                .into_iter()
                .flat_map(|ks| ks.kits.iter().map(|k| k.name.as_str()))
                .collect();
            built.kit.name = free_name(&built.kit.name, " ", &taken_names);
            let y = existing.map_or(7.5, |k| {
                let bottom = k
                    .kits
                    .iter()
                    .map(|kit| kit.at.y + kit.bounds().y1)
                    .fold(0.0_f64, f64::max);
                ((bottom + 1.0) * 4.0).ceil() / 4.0
            });
            keyset_file.kits.push(KitEntry {
                kit: slug.clone(),
                at: [0.0, y],
            });
            project.push((format!("kits/{slug}.json"), schema::write(&built.kit)?));
        }
        if matches!(
            args.template,
            ProjectTemplate::Tkl | ProjectTemplate::Complete
        ) && let [only] = labels.as_slice()
            && let Ok(locale_ref) = only.parse::<LocaleRef>()
        {
            let kits = keyset_file.kits.iter().map(|k| k.kit.clone()).collect();
            keyset_file.placements.insert(
                format!("iso-{only}"),
                Placement {
                    layout: LayoutRef::Example(ExampleBoard::TklIso),
                    locale: Some(locale_ref),
                    kits,
                    fill: None,
                    swap: NameMap::default(),
                    camera: KeyboardCameras::default(),
                    case: None,
                },
            );
        }
        project[0].1 = schema::write(&keyset_file)?;
    }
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

fn free_name(base: &str, join: &str, taken: &[&str]) -> String {
    if !taken.iter().any(|name| name.eq_ignore_ascii_case(base)) {
        return base.to_owned();
    }
    for n in 2.. {
        let candidate = format!("{base}{join}{n}");
        if !taken
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
    }
    unreachable!()
}

fn is_there(path: &Path) -> Diagnostic {
    Diagnostic::new(
        path.display().to_string(),
        "",
        "file-exists",
        "it is there already and may hold your work: choose another folder",
    )
}
