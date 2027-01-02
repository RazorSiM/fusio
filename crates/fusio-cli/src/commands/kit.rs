//! `fusio kit`: kit authoring helpers.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use clap::{Args as ClapArgs, Subcommand};
use fusio_core::kit::compose::{ComposeOptions, ComposeTarget, KeyCategory, compose_kit};
use fusio_core::kit::iso::{
    IsoChoice, IsoKitOptions, IsoLocale, IsoMods, ResolvedLocale, build_iso_kit,
};
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset};
use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::model::Layout;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{
    KeyboardCameras, KeysetFile, KitEntry, LayoutRef, LegendEntry, LegendOptions, LocaleRef,
    NameMap, Placement,
};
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
    /// Compose a kit from one or more target keyboard layouts using pointwise supremum math.
    Build {
        /// Built-in curated board(s) to support (comma-separated or repeatable).
        #[arg(long = "board", value_name = "BOARD", value_delimiter = ',', value_parser = example_boards())]
        boards: Vec<ExampleBoard>,
        /// Custom layout JSON file(s) to support (repeatable).
        #[arg(long = "layout", value_name = "FILE")]
        layouts: Vec<PathBuf>,
        /// Add the composed kit directly into an existing keyset project: inherits its profile,
        /// bottom row, and legend options, deduplicates against existing kits, writes
        /// `kits/<id>.json`, and registers it in `keyset.json`.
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
        /// Kit file id when using `--project` (default: derived from the targets).
        #[arg(long, requires = "project")]
        id: Option<String>,
        /// Display name of the generated kit (default: derived from the targets).
        #[arg(long)]
        name: Option<String>,
        /// Keep caps that existing kits in `--project` already supply instead of deduplicating.
        #[arg(long, requires = "project")]
        no_dedupe: bool,
        /// Include only specific key categories: `alphas`, `mods`, `spacebars`, or `numpad`
        /// (comma-separated or repeatable).
        #[arg(long = "only", value_name = "CATEGORY", value_delimiter = ',', value_parser = key_categories())]
        only: Vec<KeyCategory>,
        /// Built-in ISO locale(s) or bundle(s) applied to physical ISO targets (comma-separated
        /// or repeatable).
        #[arg(long = "locale", value_name = "LOCALE", value_delimiter = ',')]
        locales: Vec<String>,
        /// Custom ISO locale JSON file(s) applied to physical ISO targets (repeatable).
        #[arg(long = "locale-file", value_name = "FILE")]
        locale_files: Vec<PathBuf>,
        /// Force every emitted cap to use this style instead of automatic style assignment.
        #[arg(long, value_name = "STYLE")]
        style: Option<String>,
        /// Register placements for the selected boards in `keyset.json` when using `--project`.
        #[arg(long, requires = "project")]
        place: bool,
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

fn example_boards() -> impl TypedValueParser<Value = ExampleBoard> {
    let names = ExampleBoard::ALL.iter();
    let names = names.map(|b| PossibleValue::new(b.as_str()).help(b.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<ExampleBoard>())
}

fn key_categories() -> impl TypedValueParser<Value = KeyCategory> {
    let names = KeyCategory::ALL.iter();
    let names = names.map(|c| PossibleValue::new(c.as_str()).help(c.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<KeyCategory>())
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
        Command::Build {
            boards,
            layouts,
            project,
            out,
            id,
            name,
            no_dedupe,
            only,
            locales,
            locale_files,
            style,
            place,
            profile,
            bottom_row,
        } => build(BuildArgs {
            boards,
            layouts,
            project: project.as_deref(),
            out: out.as_deref(),
            id: id.as_deref(),
            name: name.as_deref(),
            no_dedupe: *no_dedupe,
            only,
            locales,
            locale_files,
            style: style.as_deref(),
            place: *place,
            profile: *profile,
            bottom_row: *bottom_row,
        }),
    }
}

#[derive(Clone, Copy)]
struct BuildArgs<'a> {
    boards: &'a [ExampleBoard],
    layouts: &'a [PathBuf],
    project: Option<&'a Path>,
    out: Option<&'a Path>,
    id: Option<&'a str>,
    name: Option<&'a str>,
    no_dedupe: bool,
    only: &'a [KeyCategory],
    locales: &'a [String],
    locale_files: &'a [PathBuf],
    style: Option<&'a str>,
    place: bool,
    profile: ProfileId,
    bottom_row: Option<SculptRow>,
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
    /// Schema `LocaleRef` entries matching `resolved` (for `--place`).
    pub locale_refs: Vec<LocaleRef>,
    /// Original path for any `locale_refs[i]` loaded from outside `project_folder`.
    pub locale_outside_project: Vec<Option<PathBuf>>,
    /// Suggested kit filename slug.
    pub default_slug: String,
}

/// Return a portable `/`-separated project-relative path when `path` lies inside
/// `project_folder` (via canonical paths), or `None` if it is outside the project.
fn project_relative_path(path: &Path, project_folder: &Path) -> Option<String> {
    let canon_folder = project_folder.canonicalize().ok()?;
    let canon_file = path.canonicalize().ok()?;
    let rel = canon_file.strip_prefix(&canon_folder).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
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
    let mut locale_refs: Vec<LocaleRef> = Vec::new();
    let mut locale_outside_project: Vec<Option<PathBuf>> = Vec::new();
    let mut slugs: Vec<String> = Vec::new();

    for raw in locales {
        match raw.parse::<IsoChoice>() {
            Ok(choice) => {
                let mut added_any = false;
                for locale in choice.locales() {
                    if seen_builtins.insert(locale) {
                        added_any = true;
                        labels.push(locale.as_str().to_owned());
                        locale_refs.push(LocaleRef::Builtin(locale));
                        locale_outside_project.push(None);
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
        let rel = project_folder.and_then(|folder| project_relative_path(&resolved_path, folder));
        let outside = rel.is_none().then(|| resolved_path.clone());
        locale_refs.push(LocaleRef::File(
            rel.unwrap_or_else(|| resolved_path.display().to_string()),
        ));
        locale_outside_project.push(outside);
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
        locale_refs,
        locale_outside_project,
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

struct ResolvedTarget {
    target: ComposeTarget,
    layout_ref: LayoutRef,
    layout_outside_project: Option<PathBuf>,
    slug: String,
}

fn resolve_build_targets(
    boards: &[ExampleBoard],
    layouts: &[PathBuf],
    rows: Rows,
    project_folder: Option<&Path>,
) -> Result<Vec<ResolvedTarget>, FusioError> {
    let mut out = Vec::new();
    let mut seen_boards = BTreeSet::new();
    for &board in boards {
        if !seen_boards.insert(board) {
            continue;
        }
        out.push(ResolvedTarget {
            target: ComposeTarget::example(board, rows)?,
            layout_ref: LayoutRef::Example(board),
            layout_outside_project: None,
            slug: board.as_str().to_owned(),
        });
    }

    let mut seen_files = BTreeSet::new();
    for raw_path in layouts {
        let resolved_path = resolve_locale_path(raw_path, project_folder);
        let key = resolved_path
            .canonicalize()
            .unwrap_or_else(|_| resolved_path.clone());
        if !seen_files.insert(key) {
            continue;
        }
        let rel = project_folder.and_then(|folder| project_relative_path(&resolved_path, folder));
        let layout_outside_project = rel.is_none().then(|| resolved_path.clone());
        let ref_path = rel.unwrap_or_else(|| resolved_path.display().to_string());
        let layout_ref = LayoutRef::File(ref_path);
        let load_ref = LayoutRef::File(resolved_path.display().to_string());
        let layout = Layout::load(&load_ref, rows)?;
        let stem = resolved_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let slug = sanitize_slug(&stem, "layout");
        out.push(ResolvedTarget {
            target: ComposeTarget::from_layout(layout, slug.clone()),
            layout_ref,
            layout_outside_project,
            slug,
        });
    }

    if out.is_empty() {
        return Err(Diagnostic::new(
            "",
            "",
            "no-targets",
            "give at least one `--board <name>` or `--layout <file>`; \
             run `fusio list examples` to see what is built in",
        )
        .into());
    }
    Ok(out)
}

fn sanitize_slug(raw: &str, fallback: &str) -> String {
    let mut slug = String::new();
    for ch in raw.to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() || files::unfit(slug).is_some() {
        fallback.to_owned()
    } else {
        slug.to_owned()
    }
}

fn default_build_slug(targets: &[ResolvedTarget], categories: &BTreeSet<KeyCategory>) -> String {
    let base = match targets {
        [only] => only.slug.clone(),
        many if many.len() <= 3 => many
            .iter()
            .map(|t| t.slug.as_str())
            .collect::<Vec<_>>()
            .join("-"),
        _ => "custom-kit".to_owned(),
    };
    let candidate = if categories.len() == 1
        && let Some(&only) = categories.iter().next()
    {
        format!("{base}-{}", only.as_str())
    } else {
        base
    };
    sanitize_slug(&candidate, "custom-kit")
}

fn free_placement_name(base: &str, taken: &NameMap<Placement>) -> String {
    let clean = sanitize_slug(base, "board");
    if !taken.contains(&clean) {
        return clean;
    }
    for n in 2.. {
        let candidate = format!("{clean}-{n}");
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    unreachable!()
}

fn category_counts_json(
    counts: &std::collections::BTreeMap<KeyCategory, usize>,
) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for &cat in KeyCategory::ALL {
        map.insert(
            cat.as_str().to_owned(),
            json!(counts.get(&cat).copied().unwrap_or(0)),
        );
    }
    serde_json::Value::Object(map)
}

#[expect(
    clippy::too_many_lines,
    reason = "handles both --project integration (with optional --place) and standalone -o output"
)]
fn build(args: BuildArgs<'_>) -> CommandResult {
    let categories: BTreeSet<KeyCategory> = args.only.iter().copied().collect();
    let category_list: Vec<&str> = if categories.is_empty() {
        KeyCategory::ALL.iter().map(|c| c.as_str()).collect()
    } else {
        categories.iter().map(|c| c.as_str()).collect()
    };

    if let Some(project_path) = args.project {
        let keyset = Keyset::load(project_path)?;
        let folder = &keyset.folder;
        let keyset_json_path = folder.join(KEYSET_FILE);
        let raw = fs::read_to_string(&keyset_json_path)
            .map_err(|e| FusioError::io(&keyset_json_path, e))?;
        let mut problems = ValidationError::new();
        let mut keyset_file: KeysetFile =
            schema::read(&raw, KEYSET_FILE, &mut problems).ok_or(problems)?;

        let resolved_targets =
            resolve_build_targets(args.boards, args.layouts, keyset.rows(), Some(folder))?;
        let target_labels: Vec<String> = resolved_targets
            .iter()
            .map(|t| t.target.label.clone())
            .collect();

        let (locales, locale_labels, locale_refs, locale_outside_project) =
            if !args.locales.is_empty() || !args.locale_files.is_empty() {
                let inputs = resolve_iso_inputs(args.locales, args.locale_files, Some(folder))?;
                validate_custom_legends(&inputs.resolved, &keyset_file.legends)?;
                let resolved = inputs.resolved.into_iter().map(|(loc, _)| loc).collect();
                (
                    resolved,
                    inputs.labels,
                    inputs.locale_refs,
                    inputs.locale_outside_project,
                )
            } else {
                (Vec::new(), Vec::new(), Vec::new(), Vec::new())
            };

        let id = args.id.map_or_else(
            || default_build_slug(&resolved_targets, &categories),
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
        let built = compose_kit(ComposeOptions {
            name: args.name.map(str::to_owned),
            targets: resolved_targets.iter().map(|t| t.target.clone()).collect(),
            locales,
            rows: keyset.rows(),
            categories: categories.clone(),
            dedupe: !args.no_dedupe,
            existing: Some(&keyset),
            style_override: args.style.map(str::to_owned),
            legends,
        })?;

        if built.kit.keys.is_empty() {
            if built.total_before_dedupe == 0 {
                return Err(Diagnostic::new(
                    "",
                    "",
                    "empty-kit",
                    format!(
                        "the selected target(s) have no keys matching the requested categories ({})",
                        category_list.join(", ")
                    ),
                )
                .into());
            }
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

        validate_kit_name(
            &format!("kits/{id}.json"),
            &built.kit.name,
            args.name,
            &keyset,
            &keyset_file,
        )?;

        if args.place {
            let mut problems = ValidationError::new();
            for t in &resolved_targets {
                if let Some(outside) = &t.layout_outside_project {
                    problems.push(Diagnostic::new(
                        KEYSET_FILE,
                        format!("placements.{}.layout", t.slug),
                        "path-outside-project",
                        format!(
                            "layout '{}' is outside the project folder; copy it into layouts/ \
                             before using --place",
                            outside.display()
                        ),
                    ));
                }
                if !locale_refs.is_empty() && t.target.is_iso {
                    for (loc_label, outside) in locale_labels.iter().zip(&locale_outside_project) {
                        if let Some(outside) = outside {
                            problems.push(Diagnostic::new(
                                KEYSET_FILE,
                                format!("placements.{}-{loc_label}.locale", t.slug),
                                "path-outside-project",
                                format!(
                                    "locale file '{}' is outside the project folder; copy it into \
                                     locales/ before using --place",
                                    outside.display()
                                ),
                            ));
                        }
                    }
                }
            }
            if !problems.is_empty() {
                return Err(problems.into());
            }
        }

        let kit_path = folder.join("kits").join(format!("{id}.json"));
        files::create(&kit_path, schema::write(&built.kit)?.as_bytes())?;

        let next_y = next_sheet_y(&keyset);
        keyset_file.kits.push(KitEntry {
            kit: id.clone(),
            at: [0.0, next_y],
        });

        let mut placements_added: Vec<String> = Vec::new();
        if args.place {
            let all_kits: Vec<String> = keyset_file.kits.iter().map(|k| k.kit.clone()).collect();
            for t in &resolved_targets {
                if !locale_refs.is_empty() && t.target.is_iso {
                    for (loc_ref, loc_label) in locale_refs.iter().zip(&locale_labels) {
                        let base_name = format!("{}-{loc_label}", t.slug);
                        let name = free_placement_name(&base_name, &keyset_file.placements);
                        keyset_file.placements.insert(
                            name.clone(),
                            Placement {
                                layout: t.layout_ref.clone(),
                                locale: Some(loc_ref.clone()),
                                kits: all_kits.clone(),
                                fill: None,
                                swap: NameMap::default(),
                                camera: KeyboardCameras::default(),
                                case: None,
                            },
                        );
                        placements_added.push(name);
                    }
                } else {
                    let name = free_placement_name(&t.slug, &keyset_file.placements);
                    keyset_file.placements.insert(
                        name.clone(),
                        Placement {
                            layout: t.layout_ref.clone(),
                            locale: None,
                            kits: all_kits.clone(),
                            fill: None,
                            swap: NameMap::default(),
                            camera: KeyboardCameras::default(),
                            case: None,
                        },
                    );
                    placements_added.push(name);
                }
            }
        }

        files::save(&keyset_json_path, schema::write(&keyset_file)?.as_bytes())?;

        let styles = sorted_styles(&built.kit);
        let keys = built.kit.keys.len();
        let skipped = built.duplicates_skipped;
        let dedupe_note = if skipped > 0 {
            format!(" ({skipped} already in set, skipped)")
        } else {
            String::new()
        };
        let place_note = if placements_added.is_empty() {
            String::new()
        } else {
            format!(" Added placements: {}.", placements_added.join(", "))
        };
        return Outcome::new(
            &json!({
                "file": kit_path,
                "id": id,
                "name": built.kit.name,
                "targets": target_labels,
                "locales": locale_labels,
                "categories": category_list,
                "keys": keys,
                "duplicates_skipped": skipped,
                "category_counts": category_counts_json(&built.category_counts),
                "styles": styles,
                "added_to_keyset": true,
                "placements_added": placements_added,
            }),
            format!(
                "Added kit '{id}' ({}) to {}: {keys} keys{dedupe_note} in the styles {}.{place_note}",
                built.kit.name,
                keyset_json_path.display(),
                styles.join(", ")
            ),
        );
    }

    let out = args.out.expect("clap requires --out or --project");
    let rows = rows(args.profile, args.bottom_row)?;
    let resolved_targets = resolve_build_targets(args.boards, args.layouts, rows, None)?;
    let target_labels: Vec<String> = resolved_targets
        .iter()
        .map(|t| t.target.label.clone())
        .collect();
    let (locales, locale_labels) = if !args.locales.is_empty() || !args.locale_files.is_empty() {
        let inputs = resolve_iso_inputs(args.locales, args.locale_files, None)?;
        validate_custom_legends(&inputs.resolved, &NameMap::default())?;
        let resolved = inputs.resolved.into_iter().map(|(loc, _)| loc).collect();
        (resolved, inputs.labels)
    } else {
        (Vec::new(), Vec::new())
    };
    if args.name.is_some_and(|n| n.trim().is_empty()) {
        return Err(Diagnostic::new(
            out.display().to_string(),
            "name",
            "bad-name",
            "kit name cannot be empty",
        )
        .into());
    }

    let built = compose_kit(ComposeOptions {
        name: args.name.map(str::to_owned),
        targets: resolved_targets.into_iter().map(|t| t.target).collect(),
        locales,
        rows,
        categories,
        dedupe: false,
        existing: None,
        style_override: args.style.map(str::to_owned),
        legends: LegendOptions::default(),
    })?;
    if built.kit.keys.is_empty() {
        return Err(Diagnostic::new(
            "",
            "",
            "empty-kit",
            format!(
                "the selected target(s) have no keys matching the requested categories ({})",
                category_list.join(", ")
            ),
        )
        .into());
    }
    files::create(out, schema::write(&built.kit)?.as_bytes())?;

    let styles = sorted_styles(&built.kit);
    let id = out.file_stem().unwrap_or_default().to_string_lossy();
    let keys = built.kit.keys.len();
    Outcome::new(
        &json!({
            "file": out,
            "id": id,
            "name": built.kit.name,
            "targets": target_labels,
            "locales": locale_labels,
            "categories": category_list,
            "keys": keys,
            "duplicates_skipped": 0,
            "category_counts": category_counts_json(&built.category_counts),
            "styles": styles,
            "added_to_keyset": false,
            "placements_added": [],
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
