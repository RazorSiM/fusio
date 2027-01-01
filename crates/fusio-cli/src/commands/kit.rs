//! `fusio kit`: kit authoring helpers.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use clap::{Args as ClapArgs, Subcommand};
use fusio_core::kit::iso::{
    IsoChoice, IsoKitOptions, IsoLocale, IsoMods, ResolvedLocale, build_iso_kit,
};
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset};
use fusio_core::kit::templates::KitPreset;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{KeysetFile, KitEntry, LegendEntry, LegendOptions, NameMap};
use fusio_core::{Diagnostic, FusioError, ValidationError, files, schema};
use serde_json::json;

use super::{profiles, resolve_locale_path, rows, sculpt_rows};
use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Write a ready-made kit to start from.
    Scaffold {
        /// The keyboard it covers.
        #[arg(value_parser = presets())]
        preset: KitPreset,
        /// The profile of the caps, which says the rows of the keys. That of the keyset that the kit
        /// is for.
        #[arg(long, default_value_t, value_parser = profiles())]
        profile: ProfileId,
        /// The row of the caps in front of the lower letters, if the keyset has a `bottom_row`. If left
        /// out, it is the usual one of the profile.
        #[arg(long, value_name = "ROW", ignore_case = true, value_parser = sculpt_rows())]
        bottom_row: Option<SculptRow>,
        /// The kit file to write. One that is there already is left as it is.
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Build a composable ISO or regional language kit (single locale, multi-region bundle, custom
    /// mix, or custom locale JSON file).
    Iso {
        /// One or more built-in ISO locales or bundles (`nordeuk`, `norde`, `nordic`, `euro`,
        /// `iso-addon`, `uk`, `de`, `fr`, `it`, `es`, `se-fi`, `dk`, `no`, `pt`, `ch`, `be`, …).
        #[arg(value_name = "LOCALE")]
        locales: Vec<String>,
        /// Custom ISO locale JSON file(s) (`locales/<name>.json`). Repeatable and combinable with
        /// built-in locales.
        #[arg(long = "locale-file", value_name = "FILE")]
        locale_files: Vec<PathBuf>,
        /// Add the kit directly into an existing keyset project: inherits its profile, bottom row,
        /// and legend options, deduplicates against existing kits, writes `kits/<id>.json`, and
        /// lists it in `keyset.json`.
        #[arg(
            long,
            value_name = "PROJECT",
            required_unless_present = "out",
            conflicts_with = "out"
        )]
        project: Option<PathBuf>,
        /// Write a standalone kit file to this path. One that is there already is left as it is.
        #[arg(
            short,
            long,
            value_name = "FILE",
            required_unless_present = "project",
            conflicts_with = "project"
        )]
        out: Option<PathBuf>,
        /// Kit file id when using `--project` (default: derived from the locale or bundle name).
        #[arg(long, requires = "project")]
        id: Option<String>,
        /// Display name of the generated kit (default: derived from the locales).
        #[arg(long)]
        name: Option<String>,
        /// Build a full standalone 88-key localized TKL ISO kit instead of a delta add-on kit
        /// (accepts a single locale).
        #[arg(long)]
        full: bool,
        /// Physical ISO conversion keys to include in add-on mode: `none`, `basic`, or `both`.
        #[arg(long, default_value_t, value_parser = iso_mods())]
        iso_mods: IsoMods,
        /// Keep caps that existing kits in `--project` already supply instead of deduplicating.
        #[arg(long, requires = "project")]
        no_dedupe: bool,
        /// The profile of the caps when writing a standalone file with `-o` (`cherry` if left out).
        #[arg(long, default_value_t, value_parser = profiles(), conflicts_with = "project")]
        profile: ProfileId,
        /// The row of the caps in front of the lower letters when writing a standalone file.
        #[arg(
            long,
            value_name = "ROW",
            ignore_case = true,
            value_parser = sculpt_rows(),
            conflicts_with = "project"
        )]
        bottom_row: Option<SculptRow>,
    },
}

fn presets() -> impl TypedValueParser<Value = KitPreset> {
    let names = KitPreset::ALL.iter();
    let names = names.map(|p| PossibleValue::new(p.as_str()).help(p.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<KitPreset>())
}

fn iso_mods() -> impl TypedValueParser<Value = IsoMods> {
    let names = IsoMods::ALL.iter();
    let names = names.map(|m| PossibleValue::new(m.as_str()).help(m.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<IsoMods>())
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    match &args.command {
        Command::Scaffold {
            preset,
            profile,
            bottom_row,
            out,
        } => scaffold(*preset, rows(*profile, *bottom_row)?, out),
        Command::Iso {
            locales,
            locale_files,
            project,
            out,
            id,
            name,
            full,
            iso_mods,
            no_dedupe,
            profile,
            bottom_row,
        } => iso(IsoArgs {
            locales,
            locale_files,
            project: project.as_deref(),
            out: out.as_deref(),
            id: id.as_deref(),
            name: name.as_deref(),
            full: *full,
            iso_mods: *iso_mods,
            no_dedupe: *no_dedupe,
            profile: *profile,
            bottom_row: *bottom_row,
        }),
    }
}

#[derive(Clone, Copy)]
struct IsoArgs<'a> {
    locales: &'a [String],
    locale_files: &'a [PathBuf],
    project: Option<&'a Path>,
    out: Option<&'a Path>,
    id: Option<&'a str>,
    name: Option<&'a str>,
    full: bool,
    iso_mods: IsoMods,
    no_dedupe: bool,
    profile: ProfileId,
    bottom_row: Option<SculptRow>,
}

fn scaffold(preset: KitPreset, rows: Rows, out: &Path) -> CommandResult {
    let kit = preset.kit_of(rows);
    files::create(out, schema::write(&kit)?.as_bytes())?;
    let mut styles: Vec<&str> = kit.keys.iter().map(|key| key.style.as_str()).collect();
    styles.sort_unstable();
    styles.dedup();
    let id = out.file_stem().unwrap_or_default().to_string_lossy();
    let (file, keys) = (out.display(), kit.keys.len());
    Outcome::new(
        &json!({ "file": out, "preset": preset, "name": kit.name, "keys": keys, "styles": styles }),
        format!(
            "Wrote {file}: {keys} keys in the styles {}.\n\
             To add it to a keyset, keep it in the `kits` folder and list {{\"kit\": \"{id}\", \
             \"at\": [x, y]}} under `kits` in keyset.json.",
            styles.join(", ")
        ),
    )
}

/// Resolved ISO inputs from CLI locale/bundle names and `--locale-file` arguments.
pub(crate) struct IsoInputs {
    /// Each resolved locale, paired with its source file path if loaded from `--locale-file`.
    pub resolved: Vec<(ResolvedLocale, Option<String>)>,
    /// Display labels for the resolved locales.
    pub labels: Vec<String>,
    /// Suggested kit filename slug.
    pub default_slug: String,
}

/// Resolve CLI locale/bundle names and `--locale-file` paths into deduplicated [`ResolvedLocale`]s
/// plus a suggested kit slug and display labels.
pub(crate) fn resolve_iso_inputs(
    locales: &[String],
    locale_files: &[PathBuf],
    project_folder: Option<&Path>,
) -> Result<IsoInputs, FusioError> {
    let mut problems = ValidationError::new();
    let mut seen_builtins: BTreeSet<IsoLocale> = BTreeSet::new();
    let mut resolved: Vec<(ResolvedLocale, Option<String>)> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    let mut slugs: Vec<String> = Vec::new();

    for raw in locales {
        match raw.parse::<IsoChoice>() {
            Ok(choice) => {
                let mut added_any = false;
                for locale in choice.locales() {
                    if seen_builtins.insert(locale) {
                        added_any = true;
                        labels.push(locale.as_str().to_owned());
                        resolved.push((ResolvedLocale::builtin(locale), None));
                    }
                }
                let slug = choice.slug().to_owned();
                if added_any && !slugs.contains(&slug) {
                    slugs.push(slug);
                }
            }
            Err(message) => {
                problems.push(Diagnostic::new("", "", "unknown-locale", message));
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems.into());
    }

    for path in locale_files {
        let resolved_path = resolve_locale_path(path, project_folder);
        let locale = ResolvedLocale::load_file(&resolved_path)?;
        let stem = resolved_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if stem.is_empty() {
            labels.push(locale.name.clone());
        } else {
            if !slugs.contains(&stem) {
                slugs.push(stem.clone());
            }
            labels.push(stem);
        }
        resolved.push((locale, Some(resolved_path.display().to_string())));
    }

    if resolved.is_empty() {
        return Err(Diagnostic::new(
            "",
            "",
            "no-locales",
            "give at least one ISO locale or bundle (such as `nordeuk`, `uk`, `de`, `fr`, `it`) \
             or `--locale-file <file>`; run `fusio list locales` to see what is built in",
        )
        .into());
    }

    let default_slug = match slugs.as_slice() {
        [only] => only.clone(),
        many if many.len() <= 3 => many.join("-"),
        _ => "iso-international".to_owned(),
    };
    Ok(IsoInputs {
        resolved,
        labels,
        default_slug,
    })
}

fn validate_custom_legends(
    resolved: &[(ResolvedLocale, Option<String>)],
    known_custom: &NameMap<LegendEntry>,
) -> Result<(), ValidationError> {
    let mut problems = ValidationError::new();
    for (locale, source) in resolved {
        if let Some(path) = source {
            problems.extend(locale.validate_legends(path, known_custom));
        }
    }
    problems.into_result(())
}

fn validate_kit_name(
    kit_file: &str,
    name: &str,
    explicit_name: Option<&str>,
    keyset: &Keyset,
    keyset_file: &KeysetFile,
) -> Result<(), ValidationError> {
    let mut problems = ValidationError::new();
    if explicit_name.is_some_and(|n| n.trim().is_empty()) || name.trim().is_empty() {
        problems.push(Diagnostic::new(
            kit_file,
            "name",
            "bad-name",
            "kit name cannot be empty",
        ));
        return Err(problems);
    }
    let names_picture = keyset_file.cameras.is_empty();
    if names_picture && let Some(why) = files::unfit(name) {
        problems.push(Diagnostic::new(
            kit_file,
            "name",
            "bad-name",
            format!(
                "'{name}' cannot name a file, and this kit's picture needs it to: {why}. Change \
                 it, or give the keyset `cameras` of its own"
            ),
        ));
    }
    let lower = name.to_lowercase();
    if let Some(other) = keyset
        .kits
        .iter()
        .find(|other| other.name.to_lowercase() == lower)
    {
        problems.push(Diagnostic::new(
            kit_file,
            "name",
            "duplicate-name",
            format!("'{name}' is the name of {} as well", other.file),
        ));
    } else if lower == "overview" && names_picture && !keyset_file.kits.is_empty() {
        problems.push(Diagnostic::new(
            kit_file,
            "name",
            "duplicate-name",
            "'Overview' is the picture of all the kits: give this one another name, or the keyset \
             `cameras` of its own",
        ));
    }
    problems.into_result(())
}

#[expect(
    clippy::too_many_lines,
    reason = "handles both --project integration and standalone -o output with JSON/human formatting"
)]
fn iso(args: IsoArgs<'_>) -> CommandResult {
    if let Some(project_path) = args.project {
        let keyset = Keyset::load(project_path)?;
        let folder = &keyset.folder;
        let keyset_json_path = folder.join(KEYSET_FILE);
        let raw = fs::read_to_string(&keyset_json_path)
            .map_err(|e| FusioError::io(&keyset_json_path, e))?;
        let mut problems = ValidationError::new();
        let mut keyset_file: KeysetFile =
            schema::read(&raw, KEYSET_FILE, &mut problems).ok_or(problems)?;

        let inputs = resolve_iso_inputs(args.locales, args.locale_files, Some(folder))?;
        validate_custom_legends(&inputs.resolved, &keyset_file.legends)?;

        let id = args.id.map_or_else(
            || {
                if args.full {
                    format!("tkl-{}", inputs.default_slug)
                } else {
                    inputs.default_slug
                }
            },
            str::to_owned,
        );
        if let Some(why) = files::unfit(&id) {
            return Err(Diagnostic::new(
                KEYSET_FILE,
                "kits",
                "bad-name",
                format!("'{id}' cannot name a kit file: {why}"),
            )
            .into());
        }
        if keyset_file
            .kits
            .iter()
            .any(|entry| entry.kit.eq_ignore_ascii_case(&id))
        {
            return Err(Diagnostic::new(
                KEYSET_FILE,
                "kits",
                "duplicate-kit",
                format!("the kit '{id}' is already listed in {KEYSET_FILE}: choose another `--id`"),
            )
            .into());
        }

        let legends = keyset
            .kits
            .first()
            .map(|kit| kit.options.clone())
            .unwrap_or_default();
        let resolved: Vec<ResolvedLocale> =
            inputs.resolved.into_iter().map(|(loc, _)| loc).collect();
        let built = build_iso_kit(IsoKitOptions {
            name: args.name.map(str::to_owned),
            locales: resolved,
            rows: keyset.rows(),
            full: args.full,
            iso_mods: args.iso_mods,
            existing: Some(&keyset),
            dedupe: !args.no_dedupe,
            legends,
        })?;

        validate_kit_name(
            &format!("kits/{id}.json"),
            &built.kit.name,
            args.name,
            &keyset,
            &keyset_file,
        )?;

        if built.kit.keys.is_empty() {
            return Err(Diagnostic::new(
                "",
                "",
                "already-covered",
                format!(
                    "all {} caps for {} are already supplied by the project's existing kits \
                     (pass `--no-dedupe` to write them anyway)",
                    built.duplicates_skipped, built.kit.name
                ),
            )
            .into());
        }

        let kit_path = folder.join("kits").join(format!("{id}.json"));
        files::create(&kit_path, schema::write(&built.kit)?.as_bytes())?;

        let next_y = next_sheet_y(&keyset);
        keyset_file.kits.push(KitEntry {
            kit: id.clone(),
            at: [0.0, next_y],
        });
        files::save(&keyset_json_path, schema::write(&keyset_file)?.as_bytes())?;

        let styles = sorted_styles(&built.kit);
        let keys = built.kit.keys.len();
        let skipped = built.duplicates_skipped;
        let dedupe_note = if skipped > 0 {
            format!(" ({skipped} already in set, skipped)")
        } else {
            String::new()
        };
        return Outcome::new(
            &json!({
                "file": kit_path,
                "id": id,
                "name": built.kit.name,
                "locales": inputs.labels,
                "keys": keys,
                "duplicates_skipped": skipped,
                "full": args.full,
                "iso_mods": args.iso_mods,
                "styles": styles,
                "added_to_keyset": true,
            }),
            format!(
                "Added kit '{id}' ({}) to {}: {keys} keys{dedupe_note} in the styles {}.",
                built.kit.name,
                keyset_json_path.display(),
                styles.join(", ")
            ),
        );
    }

    let out = args.out.expect("clap requires --out or --project");
    let inputs = resolve_iso_inputs(args.locales, args.locale_files, None)?;
    validate_custom_legends(&inputs.resolved, &NameMap::default())?;
    if args.name.is_some_and(|n| n.trim().is_empty()) {
        return Err(Diagnostic::new(
            out.display().to_string(),
            "name",
            "bad-name",
            "kit name cannot be empty",
        )
        .into());
    }
    let rows = rows(args.profile, args.bottom_row)?;
    let resolved: Vec<ResolvedLocale> = inputs.resolved.into_iter().map(|(loc, _)| loc).collect();
    let built = build_iso_kit(IsoKitOptions {
        name: args.name.map(str::to_owned),
        locales: resolved,
        rows,
        full: args.full,
        iso_mods: args.iso_mods,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })?;
    files::create(out, schema::write(&built.kit)?.as_bytes())?;

    let styles = sorted_styles(&built.kit);
    let id = out.file_stem().unwrap_or_default().to_string_lossy();
    let keys = built.kit.keys.len();
    Outcome::new(
        &json!({
            "file": out,
            "id": id,
            "name": built.kit.name,
            "locales": inputs.labels,
            "keys": keys,
            "duplicates_skipped": 0,
            "full": args.full,
            "iso_mods": args.iso_mods,
            "styles": styles,
            "added_to_keyset": false,
        }),
        format!(
            "Wrote {} ({}): {keys} keys in the styles {}.\n\
             To add it to a keyset, keep it in the `kits` folder and list {{\"kit\": \"{id}\", \
             \"at\": [x, y]}} under `kits` in keyset.json.",
            out.display(),
            built.kit.name,
            styles.join(", ")
        ),
    )
}

fn sorted_styles(kit: &fusio_core::schema::KitFile) -> Vec<&str> {
    let mut styles: Vec<&str> = kit.keys.iter().map(|key| key.style.as_str()).collect();
    styles.sort_unstable();
    styles.dedup();
    styles
}

fn next_sheet_y(keyset: &Keyset) -> f64 {
    let bottom = keyset
        .kits
        .iter()
        .map(|kit| {
            if kit.keys.is_empty() {
                kit.at.y + 1.0
            } else {
                kit.at.y + kit.bounds().y1
            }
        })
        .fold(0.0_f64, f64::max);
    if keyset.kits.is_empty() {
        0.0
    } else {
        ((bottom + 1.0) * 4.0).ceil() / 4.0
    }
}
