//! Composable ISO locale registry, custom locale schema, and deduplicated kit builder.

use std::collections::HashSet;
use std::path::Path;

use fusio_core::kit::iso::{
    IsoBundle, IsoChoice, IsoKitOptions, IsoLocale, IsoMods, ResolvedLocale, build_iso_kit,
};
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place_with_stand_ins;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{Homing, ProfileId, SculptRow};
use fusio_core::schema::{
    self, FileKind, KeyHoming, KeyboardCameras, KeysetFile, KitEntry, LayoutFile, LayoutRef,
    LegendOptions, LocaleFile, LocaleRef, NameMap, Placement, SeatEntry,
};

fn next_kit_y(memory: &MemoryFiles, keyset_file: &KeysetFile) -> f64 {
    let bottom = keyset_file
        .kits
        .iter()
        .map(|entry| {
            let text = memory
                .files
                .get(&format!("kits/{}.json", entry.kit))
                .expect("kit file exists");
            let mut problems = fusio_core::ValidationError::new();
            let kit: fusio_core::schema::KitFile =
                schema::read(text, "kit.json", &mut problems).expect("valid kit");
            let height = kit.keys.iter().map(|k| k.y + k.h).fold(0.0_f64, f64::max);
            entry.at[1] + height
        })
        .fold(0.0_f64, f64::max);
    ((bottom + 1.0) * 4.0).ceil() / 4.0
}

fn load_with_kit(rows: Rows, extra_id: &str, extra_kit: &fusio_core::schema::KitFile) -> Keyset {
    let mut memory = MemoryFiles::default();
    let template = ProjectTemplate::Tkl.files("ISO Test", rows).unwrap();
    let mut problems = fusio_core::ValidationError::new();
    let mut keyset_file: KeysetFile = template
        .iter()
        .find(|(f, _)| f == KEYSET_FILE)
        .and_then(|(f, text)| schema::read(text, f, &mut problems))
        .unwrap();
    for (path, text) in template {
        if path != KEYSET_FILE {
            memory.files.insert(path, text);
        }
    }
    let y = next_kit_y(&memory, &keyset_file);
    keyset_file.kits.push(KitEntry {
        kit: extra_id.to_owned(),
        at: [0.0, y],
    });
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    memory.files.insert(
        format!("kits/{extra_id}.json"),
        schema::write(extra_kit).unwrap(),
    );
    let draft = Keyset::load_draft(Path::new(""), &memory);
    assert!(
        draft.diagnostics.is_empty(),
        "unexpected diagnostics for {extra_id}: {:?}",
        draft.diagnostics
    );
    draft.keyset.expect("keyset loads")
}

#[test]
fn every_builtin_locale_and_bundle_builds_valid_zero_overlap_kits() {
    let rows_list = [
        Rows::from(ProfileId::Cherry),
        Rows::from(ProfileId::Sa),
        Rows::new(ProfileId::Sa, Some(SculptRow::R4)).unwrap(),
    ];
    for rows in rows_list {
        for &locale in IsoLocale::ALL {
            let built = build_iso_kit(IsoKitOptions {
                name: None,
                locales: vec![ResolvedLocale::builtin(locale)],
                rows,
                full: false,
                iso_mods: IsoMods::Basic,
                existing: None,
                dedupe: false,
                legends: LegendOptions::default(),
            })
            .unwrap();
            assert!(!built.kit.keys.is_empty(), "{locale} should have keys");
            let loaded = load_with_kit(rows, locale.as_str(), &built.kit);
            assert!(loaded.kit(locale.as_str()).is_some());

            // Also verify full 88-key standalone mode.
            let full = build_iso_kit(IsoKitOptions {
                name: None,
                locales: vec![ResolvedLocale::builtin(locale)],
                rows,
                full: true,
                iso_mods: IsoMods::Basic,
                existing: None,
                dedupe: false,
                legends: LegendOptions::default(),
            })
            .unwrap();
            assert_eq!(full.kit.keys.len(), 88, "{locale} full TKL ISO");
            let _ = load_with_kit(rows, &format!("{}-full", locale.as_str()), &full.kit);
        }

        for &bundle in IsoBundle::ALL {
            let locales = bundle
                .locales()
                .iter()
                .copied()
                .map(ResolvedLocale::builtin)
                .collect();
            let built = build_iso_kit(IsoKitOptions {
                name: None,
                locales,
                rows,
                full: false,
                iso_mods: IsoMods::Both,
                existing: None,
                dedupe: false,
                legends: LegendOptions::default(),
            })
            .unwrap();
            assert_eq!(built.kit.name, bundle.title());
            let _ = load_with_kit(rows, bundle.as_str(), &built.kit);
        }
    }
}

#[test]
fn qwertz_and_azerty_include_sculpt_row_alpha_swaps() {
    let rows = Rows::from(ProfileId::Cherry);
    let de = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![ResolvedLocale::builtin(IsoLocale::De)],
        rows,
        full: false,
        iso_mods: IsoMods::None,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert!(
        de.kit
            .keys
            .iter()
            .any(|k| k.row == SculptRow::R2 && k.legend == "Z")
    );
    assert!(
        de.kit
            .keys
            .iter()
            .any(|k| k.row == SculptRow::R4 && k.legend == "Y")
    );

    let fr = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![ResolvedLocale::builtin(IsoLocale::Fr)],
        rows,
        full: false,
        iso_mods: IsoMods::None,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    for (row, legend) in [
        (SculptRow::R2, "A"),
        (SculptRow::R2, "Z"),
        (SculptRow::R3, "Q"),
        (SculptRow::R3, "M"),
        (SculptRow::R4, "W"),
    ] {
        assert!(
            fr.kit
                .keys
                .iter()
                .any(|k| k.row == row && k.legend == legend),
            "French AZERTY missing {row} {legend}"
        );
    }
}

#[test]
fn nordeuk_deduplicates_shared_keys_and_existing_keyset_caps() {
    let rows = Rows::from(ProfileId::Cherry);
    let individual_sum: usize = IsoBundle::Nordeuk
        .locales()
        .iter()
        .map(|&loc| {
            build_iso_kit(IsoKitOptions {
                name: None,
                locales: vec![ResolvedLocale::builtin(loc)],
                rows,
                full: false,
                iso_mods: IsoMods::None,
                existing: None,
                dedupe: false,
                legends: LegendOptions::default(),
            })
            .unwrap()
            .kit
            .keys
            .len()
        })
        .sum();

    let combined = build_iso_kit(IsoKitOptions {
        name: None,
        locales: IsoBundle::Nordeuk
            .locales()
            .iter()
            .copied()
            .map(ResolvedLocale::builtin)
            .collect(),
        rows,
        full: false,
        iso_mods: IsoMods::Basic,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert!(
        combined.kit.keys.len() < individual_sum,
        "NorDeUK ({}) should deduplicate shared keys vs sum ({individual_sum})",
        combined.kit.keys.len()
    );

    // If a keyset already has UK ISO, building NorDeUK against it skips the UK + physical ISO caps.
    let uk = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![ResolvedLocale::builtin(IsoLocale::Uk)],
        rows,
        full: false,
        iso_mods: IsoMods::Basic,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    let existing = load_with_kit(rows, "uk", &uk.kit);
    let delta = build_iso_kit(IsoKitOptions {
        name: None,
        locales: IsoBundle::Nordeuk
            .locales()
            .iter()
            .copied()
            .map(ResolvedLocale::builtin)
            .collect(),
        rows,
        full: false,
        iso_mods: IsoMods::Basic,
        existing: Some(&existing),
        dedupe: true,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert_eq!(delta.duplicates_skipped, uk.kit.keys.len());
    assert_eq!(
        delta.kit.keys.len() + delta.duplicates_skipped,
        combined.kit.keys.len()
    );
}

#[test]
fn custom_locale_file_validates_schema_and_dynamic_key_legends() {
    let text = r#"{
        "schema_version": 1,
        "name": "Romanian",
        "base": "iso",
        "keys": {
            "[": "text:Ă",
            "]": "text:Î",
            ";": "text:Ș",
            "'": "text:Ț",
            "ISO #": "text:Â",
            "ISO \\": "< >",
            "2": "key:2 \" @"
        }
    }"#;
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    assert!(jsonschema::is_valid(&FileKind::Locale.schema(), &value));

    let mut problems = fusio_core::ValidationError::new();
    let file: LocaleFile = schema::read(text, "locales/ro.json", &mut problems).unwrap();
    assert!(problems.is_empty());

    let locale = ResolvedLocale::from_file(&file, "locales/ro.json").unwrap();
    let built = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![locale],
        rows: Rows::from(ProfileId::Cherry),
        full: false,
        iso_mods: IsoMods::Basic,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert_eq!(built.kit.name, "Romanian");
    let _ = load_with_kit(Rows::from(ProfileId::Cherry), "ro", &built.kit);

    // Unknown seat name produces a structured diagnostic.
    let bad = r#"{"schema_version": 1, "name": "Bad", "keys": {"NOPE": "A"}}"#;
    let bad_file: LocaleFile = schema::read(bad, "locales/bad.json", &mut problems).unwrap();
    let err = ResolvedLocale::from_file(&bad_file, "locales/bad.json").unwrap_err();
    assert_eq!(err.diagnostics[0].code, "unknown-iso-seat");
}

#[test]
fn iso_choice_parses_bundles_and_locales() {
    assert_eq!(
        "nordeuk".parse::<IsoChoice>().unwrap(),
        IsoChoice::Bundle(IsoBundle::Nordeuk)
    );
    assert_eq!(
        "FR".parse::<IsoChoice>().unwrap(),
        IsoChoice::Locale(IsoLocale::Fr)
    );
    assert!("martian".parse::<IsoChoice>().is_err());
}

#[test]
fn every_builtin_locale_and_bundle_achieves_100_percent_as_designed_coverage() {
    let rows_list = [
        Rows::from(ProfileId::Cherry),
        Rows::from(ProfileId::Sa),
        Rows::new(ProfileId::Sa, Some(SculptRow::R4)).unwrap(),
    ];
    for rows in rows_list {
        for &locale in IsoLocale::ALL {
            let built = build_iso_kit(IsoKitOptions {
                name: None,
                locales: vec![ResolvedLocale::builtin(locale)],
                rows,
                full: false,
                iso_mods: IsoMods::Basic,
                existing: None,
                dedupe: false,
                legends: LegendOptions::default(),
            })
            .unwrap();
            let keyset = load_with_kit(rows, locale.as_str(), &built.kit);
            let layout = Layout::load(&LayoutRef::Example(ExampleBoard::TklIso), rows)
                .unwrap()
                .with_locale(&ResolvedLocale::builtin(locale));
            let placed = place_with_stand_ins(&keyset, &layout, None);
            let cov = Coverage::new(&placed);
            assert!(
                cov.ok && cov.totals.as_designed == cov.totals.seats,
                "{rows:?} {locale}: expected 100% as-designed, got:\n{cov}"
            );
        }

        for &bundle in IsoBundle::ALL {
            let locales: Vec<ResolvedLocale> = bundle
                .locales()
                .iter()
                .copied()
                .map(ResolvedLocale::builtin)
                .collect();
            let built = build_iso_kit(IsoKitOptions {
                name: None,
                locales,
                rows,
                full: false,
                iso_mods: IsoMods::Basic,
                existing: None,
                dedupe: false,
                legends: LegendOptions::default(),
            })
            .unwrap();
            let keyset = load_with_kit(rows, bundle.as_str(), &built.kit);
            for &member in bundle.locales() {
                let layout = Layout::load(&LayoutRef::Example(ExampleBoard::TklIso), rows)
                    .unwrap()
                    .with_locale(&ResolvedLocale::builtin(member));
                let placed = place_with_stand_ins(&keyset, &layout, None);
                let cov = Coverage::new(&placed);
                assert!(
                    cov.ok && cov.totals.as_designed == cov.totals.seats,
                    "{rows:?} bundle {bundle} on {member}: expected 100% as-designed, got:\n{cov}"
                );
            }
        }
    }
}

#[test]
fn placement_with_builtin_and_custom_locale_file_covers_and_validates() {
    let rows = Rows::from(ProfileId::Cherry);
    let ro_json = r#"{
        "schema_version": 1,
        "name": "Romanian",
        "base": "iso",
        "keys": {
            "[": "text:Ă",
            "]": "text:Î",
            ";": "text:Ș",
            "'": "text:Ț",
            "ISO #": "text:Â",
            "ISO \\": "< >"
        }
    }"#;
    let mut problems = fusio_core::ValidationError::new();
    let ro_file: LocaleFile = schema::read(ro_json, "locales/ro.json", &mut problems).unwrap();
    let ro_locale = ResolvedLocale::from_file(&ro_file, "locales/ro.json").unwrap();
    let ro_kit = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![ro_locale],
        rows,
        full: false,
        iso_mods: IsoMods::Basic,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();

    let mut memory = MemoryFiles::default();
    let template = ProjectTemplate::Tkl.files("Custom Locale", rows).unwrap();
    let mut keyset_file: KeysetFile = template
        .iter()
        .find(|(f, _)| f == KEYSET_FILE)
        .and_then(|(f, text)| schema::read(text, f, &mut problems))
        .unwrap();
    for (path, text) in template {
        if path != KEYSET_FILE {
            memory.files.insert(path, text);
        }
    }
    let y = next_kit_y(&memory, &keyset_file);
    keyset_file.kits.push(KitEntry {
        kit: "ro".to_owned(),
        at: [0.0, y],
    });
    keyset_file.placements.insert(
        "desk-ro",
        Placement {
            layout: LayoutRef::Example(ExampleBoard::TklIso),
            locale: Some(LocaleRef::File("locales/ro.json".to_owned())),
            kits: vec!["base".to_owned(), "ro".to_owned()],
            fill: None,
            swap: NameMap::default(),
            camera: KeyboardCameras::default(),
            case: None,
        },
    );
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    memory.files.insert(
        "kits/ro.json".to_owned(),
        schema::write(&ro_kit.kit).unwrap(),
    );
    memory
        .files
        .insert("locales/ro.json".to_owned(), ro_json.to_owned());

    let loaded = Keyset::load_draft(Path::new(""), &memory);
    assert!(
        loaded.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        loaded.diagnostics
    );
    let keyset = loaded.keyset.unwrap();
    let placement = &keyset.placements[0];
    let layout = Layout::for_placement(placement, keyset.rows()).unwrap();
    let placed = place_with_stand_ins(&keyset, &layout, Some(placement));
    let cov = Coverage::new(&placed);
    assert!(
        cov.ok && cov.totals.as_designed == cov.totals.seats,
        "{cov}"
    );
}

/// Build an in-memory TKL keyset whose styles are `"light"` and `"dark"` (no `"alpha"`/`"mod"`/`"accent"`).
fn custom_style_tkl_memory(rows: Rows) -> (MemoryFiles, KeysetFile, Keyset) {
    let mut memory = MemoryFiles::default();
    let template = ProjectTemplate::Tkl.files("Custom Styles", rows).unwrap();
    let mut problems = fusio_core::ValidationError::new();
    let mut keyset_file: KeysetFile = template
        .iter()
        .find(|(f, _)| f == KEYSET_FILE)
        .and_then(|(f, text)| schema::read(text, f, &mut problems))
        .unwrap();

    let alpha_style = keyset_file.styles.get("alpha").unwrap().clone();
    let mod_style = keyset_file.styles.get("mod").unwrap().clone();
    keyset_file.styles = NameMap::default();
    keyset_file.styles.insert("light", alpha_style);
    keyset_file.styles.insert("dark", mod_style);

    for (path, text) in template {
        if path == KEYSET_FILE {
            continue;
        }
        let mut kit: fusio_core::schema::KitFile =
            schema::read(&text, &path, &mut problems).unwrap();
        for key in &mut kit.keys {
            key.style = if key.style == "alpha" {
                "light".to_owned()
            } else {
                "dark".to_owned()
            };
        }
        memory.files.insert(path, schema::write(&kit).unwrap());
    }
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    let draft = Keyset::load_draft(Path::new(""), &memory);
    assert!(
        draft.diagnostics.is_empty(),
        "custom-style base should load cleanly: {:?}",
        draft.diagnostics
    );
    (memory, keyset_file, draft.keyset.unwrap())
}

#[test]
fn full_mode_keeps_all_88_keys_and_remaps_custom_styles_without_dedupe() {
    let rows = Rows::from(ProfileId::Cherry);
    let (mut memory, mut keyset_file, existing) = custom_style_tkl_memory(rows);

    let full = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![ResolvedLocale::builtin(IsoLocale::De)],
        rows,
        full: true,
        iso_mods: IsoMods::Basic,
        existing: Some(&existing),
        dedupe: true,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert_eq!(
        full.kit.keys.len(),
        88,
        "--full must keep all 88 TKL ISO keys"
    );
    assert_eq!(full.duplicates_skipped, 0, "--full must never dedupe");
    assert!(
        full.kit
            .keys
            .iter()
            .all(|k| matches!(k.style.as_str(), "light" | "dark")),
        "styles should be remapped to existing custom styles"
    );

    let y = next_kit_y(&memory, &keyset_file);
    keyset_file.kits.push(KitEntry {
        kit: "tkl-de".to_owned(),
        at: [0.0, y],
    });
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    memory.files.insert(
        "kits/tkl-de.json".to_owned(),
        schema::write(&full.kit).unwrap(),
    );
    let reloaded = Keyset::load_draft(Path::new(""), &memory);
    assert!(
        reloaded.diagnostics.is_empty(),
        "full kit with remapped custom styles should validate cleanly: {:?}",
        reloaded.diagnostics
    );
}

#[test]
fn addon_mode_with_dedupe_false_keeps_all_delta_keys_and_remaps_custom_styles() {
    let rows = Rows::from(ProfileId::Cherry);
    let (mut memory, mut keyset_file, existing) = custom_style_tkl_memory(rows);

    let baseline = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![ResolvedLocale::builtin(IsoLocale::De)],
        rows,
        full: false,
        iso_mods: IsoMods::Basic,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();

    let no_dedupe = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![ResolvedLocale::builtin(IsoLocale::De)],
        rows,
        full: false,
        iso_mods: IsoMods::Basic,
        existing: Some(&existing),
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert_eq!(no_dedupe.duplicates_skipped, 0);
    assert_eq!(
        no_dedupe.kit.keys.len(),
        baseline.kit.keys.len(),
        "dedupe: false must retain all delta keys"
    );
    assert!(
        no_dedupe
            .kit
            .keys
            .iter()
            .all(|k| matches!(k.style.as_str(), "light" | "dark")),
        "styles must still remap even when dedupe is false"
    );

    let y = next_kit_y(&memory, &keyset_file);
    keyset_file.kits.push(KitEntry {
        kit: "de".to_owned(),
        at: [0.0, y],
    });
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    memory.files.insert(
        "kits/de.json".to_owned(),
        schema::write(&no_dedupe.kit).unwrap(),
    );
    let reloaded = Keyset::load_draft(Path::new(""), &memory);
    assert!(
        reloaded.diagnostics.is_empty(),
        "add-on kit with dedupe: false and custom styles should validate cleanly: {:?}",
        reloaded.diagnostics
    );
}

#[test]
fn custom_locale_rejects_invalid_and_unknown_legends_and_accepts_keyset_custom_legends() {
    let mut problems = fusio_core::ValidationError::new();

    for bad_legend in ["", "   ", "key:a b c d", "key:", "text:", "text:   "] {
        let json = serde_json::json!({
            "schema_version": 1,
            "name": "Bad",
            "keys": { "[": bad_legend }
        })
        .to_string();
        let file: LocaleFile = schema::read(&json, "locales/bad.json", &mut problems).unwrap();
        let err = ResolvedLocale::from_file(&file, "locales/bad.json").unwrap_err();
        assert_eq!(
            err.diagnostics[0].code, "invalid-legend",
            "expected invalid-legend for {bad_legend:?}, got {:?}",
            err.diagnostics
        );
    }

    // A non-empty unknown identifier passes `from_file` (it might be in `keyset.legends`),
    // then `Keyset::load_draft` flags it with `unknown-legend` when not defined in the keyset.
    let unknown_locale_json = r#"{
        "schema_version": 1,
        "name": "Typo",
        "keys": { "[": "NotALegend" }
    }"#;
    let unknown_file: LocaleFile =
        schema::read(unknown_locale_json, "locales/typo.json", &mut problems).unwrap();
    assert!(ResolvedLocale::from_file(&unknown_file, "locales/typo.json").is_ok());

    let rows = Rows::from(ProfileId::Cherry);
    let build_project = |locale_path: &str, locale_json: &str, custom_legend: Option<&str>| {
        let mut memory = MemoryFiles::default();
        let template = ProjectTemplate::Tkl
            .files("Locale Validation", rows)
            .unwrap();
        let mut p = fusio_core::ValidationError::new();
        let mut keyset_file: KeysetFile = template
            .iter()
            .find(|(f, _)| f == KEYSET_FILE)
            .and_then(|(f, text)| schema::read(text, f, &mut p))
            .unwrap();
        for (path, text) in template {
            if path != KEYSET_FILE {
                memory.files.insert(path, text);
            }
        }
        if let Some(name) = custom_legend {
            let entry: fusio_core::schema::LegendEntry =
                serde_json::from_value(serde_json::json!({"text": "STAR"})).unwrap();
            keyset_file.legends.insert(name, entry);
        }
        keyset_file.placements.insert(
            "desk",
            Placement {
                layout: LayoutRef::Example(ExampleBoard::TklIso),
                locale: Some(LocaleRef::File(locale_path.to_owned())),
                kits: vec!["base".to_owned()],
                fill: None,
                swap: NameMap::default(),
                camera: KeyboardCameras::default(),
                case: None,
            },
        );
        memory
            .files
            .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
        memory
            .files
            .insert(locale_path.to_owned(), locale_json.to_owned());
        Keyset::load_draft(Path::new(""), &memory)
    };

    let bad_draft = build_project("locales/typo.json", unknown_locale_json, None);
    assert!(
        bad_draft.diagnostics.iter().any(|d| {
            d.file == "locales/typo.json" && d.path == "keys[\"[\"]" && d.code == "unknown-legend"
        }),
        "expected unknown-legend diagnostic, got {:?}",
        bad_draft.diagnostics
    );

    // When the legend IS defined in `keyset.legends`, validation passes with zero diagnostics.
    let custom_locale_json = r#"{
        "schema_version": 1,
        "name": "Custom Star",
        "keys": { "[": "MyStar" }
    }"#;
    let good_draft = build_project("locales/star.json", custom_locale_json, Some("MyStar"));
    assert!(
        good_draft.diagnostics.is_empty(),
        "keyset-defined custom legend should be accepted: {:?}",
        good_draft.diagnostics
    );
}

#[test]
fn builtin_iso_overrides_avoid_redundant_and_misrowed_legends() {
    let rows = Rows::from(ProfileId::Cherry);

    let is_locale = ResolvedLocale::builtin(IsoLocale::Is);
    assert_eq!(is_locale.legend_for("3"), None);
    assert_eq!(is_locale.legend_for("="), Some("-"));
    assert_eq!(is_locale.legend_for("]"), Some("key:punct:' ?"));
    let is_kit = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![is_locale],
        rows,
        full: false,
        iso_mods: IsoMods::None,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert!(
        !is_kit
            .kit
            .keys
            .iter()
            .any(|k| k.row == SculptRow::R1 && k.legend == "-"),
        "Icelandic add-on should reuse ANSI R1 `-` without duplicating it"
    );

    let be_locale = ResolvedLocale::builtin(IsoLocale::Be);
    assert_eq!(be_locale.legend_for("="), Some("-"));
    let be_kit = build_iso_kit(IsoKitOptions {
        name: None,
        locales: vec![be_locale],
        rows,
        full: false,
        iso_mods: IsoMods::None,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert!(
        !be_kit
            .kit
            .keys
            .iter()
            .any(|k| k.row == SculptRow::R1 && k.legend == "-"),
        "Belgian add-on should reuse ANSI R1 `-` without duplicating it"
    );

    let cz_locale = ResolvedLocale::builtin(IsoLocale::Cz);
    assert_eq!(cz_locale.legend_for("ISO \\"), None);

    let pt_locale = ResolvedLocale::builtin(IsoLocale::Pt);
    assert_eq!(pt_locale.legend_for("]"), Some("key:punct:´ `"));

    let nl_locale = ResolvedLocale::builtin(IsoLocale::Nl);
    assert_eq!(nl_locale.legend_for("'"), Some("key:punct:´ `"));
}

#[test]
fn layout_with_locale_preserves_secondaries_respects_size_and_row_and_avoids_id_collisions() {
    let mut grave_esc = SeatEntry::new(0.0, 0.0, SculptRow::R1, "`");
    grave_esc.accepted_legends = vec!["`".to_owned(), "Esc".to_owned()];

    let mut wide_two = SeatEntry::new(1.0, 0.0, SculptRow::R1, "2");
    wide_two.w = 2.0;

    let mut wrong_row_two = SeatEntry::new(3.0, 0.0, SculptRow::R4, "2");
    wrong_row_two.id = Some("R4Two".to_owned());

    let mut wide_backslash = SeatEntry::new(0.0, 1.0, SculptRow::R2, "ISO \\");
    wide_backslash.w = 1.5;

    let mut iso_backslash = SeatEntry::new(0.0, 2.0, SculptRow::R4, "ISO \\");
    iso_backslash.accepted_legends = vec!["ISO \\".to_owned(), "\\".to_owned()];

    let mut existing_z2 = SeatEntry::new(1.0, 2.0, SculptRow::R4, "X");
    existing_z2.id = Some("Z.2".to_owned());

    // Untouched R4 Z (not remapped in our partial custom locale) + R2 Y remapped to Z.
    let y_seat = SeatEntry::new(2.0, 1.0, SculptRow::R2, "Y");
    let z_seat = SeatEntry::new(2.0, 2.0, SculptRow::R4, "Z");

    let layout_file = LayoutFile {
        schema: None,
        schema_version: schema::SchemaVersion,
        name: "Custom 60".to_owned(),
        typing_angle_deg: 6.0,
        case: None,
        seats: vec![
            grave_esc,
            wide_two,
            wrong_row_two,
            wide_backslash,
            iso_backslash,
            existing_z2,
            y_seat,
            z_seat,
        ],
    };
    let layout = Layout::new(&layout_file, "custom60.json", ProfileId::Cherry).unwrap();

    // Baseline ISO locale makes no remaps, so title stays unchanged.
    let unchanged = layout
        .clone()
        .with_locale(&ResolvedLocale::builtin(IsoLocale::Iso));
    assert_eq!(unchanged.name, "Custom 60");

    // Partial custom locale that remaps `, ISO \, and Y -> Z (leaving Z untouched to test collisions).
    let mut problems = fusio_core::ValidationError::new();
    let partial_file: LocaleFile = schema::read(
        r#"{
            "schema_version": 1,
            "name": "Partial DE",
            "keys": {
                "`": "^ °",
                "2": "2 \" ²",
                "ISO \\": "< > |",
                "Y": "Z"
            }
        }"#,
        "locales/partial.json",
        &mut problems,
    )
    .unwrap();
    let partial = ResolvedLocale::from_file(&partial_file, "locales/partial.json").unwrap();
    let localized = layout.with_locale(&partial);

    // Secondary "Esc" preserved on 60% ["`", "Esc"] seat.
    assert_eq!(localized.seats[0].legends, vec!["^ °", "Esc"]);
    // Non-1u 2u "2" is NOT remapped.
    assert_eq!(localized.seats[1].legends, vec!["2"]);
    // Wrong-row R4 "2" is NOT remapped.
    assert_eq!(localized.seats[2].legends, vec!["2"]);
    // Non-1u 1.5u "ISO \" is NOT remapped.
    assert_eq!(localized.seats[3].legends, vec!["ISO \\"]);
    // 1u R4 "ISO \" IS remapped and drops legacy "\" fallback.
    assert_eq!(localized.seats[4].legends, vec!["< > |"]);
    // R2 Y remapped to Z; R4 Z untouched.
    assert_eq!(localized.seats[6].legends, vec!["Z"]);
    assert_eq!(localized.seats[7].legends, vec!["Z"]);

    // Every seat ID is strictly unique (existing "Z.2" + untouched "Z" -> remapped Y gets "Z.3").
    let ids: HashSet<&str> = localized.seats.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids.len(),
        localized.seats.len(),
        "duplicate seat IDs found: {:?}",
        localized.seats.iter().map(|s| &s.id).collect::<Vec<_>>()
    );
    assert_eq!(localized.seats[5].id, "Z.2");
    assert_eq!(localized.seats[7].id, "Z");
    assert_eq!(localized.seats[6].id, "Z.3");

    // Title suffix appended once and never double-appended.
    assert_eq!(localized.name, "Custom 60 (Partial DE)");
    let twice = localized.with_locale(&partial);
    assert_eq!(twice.name, "Custom 60 (Partial DE)");
}

fn assert_colemak_kit_homing(
    keys: &[fusio_core::schema::KeyEntry],
    rows: Rows,
    expected: KeyHoming,
) {
    for ch in ["T", "N"] {
        let key = keys
            .iter()
            .find(|k| k.row == SculptRow::R3 && k.legend == ch)
            .unwrap_or_else(|| panic!("{rows:?}: missing R3 {ch}"));
        assert_eq!(
            key.homing,
            Some(expected),
            "{rows:?}: R3 {ch} must carry physical home-row homing"
        );
    }
    for ch in ["F", "J"] {
        let key = keys
            .iter()
            .find(|k| k.row == SculptRow::R2 && k.legend == ch)
            .unwrap_or_else(|| panic!("{rows:?}: missing R2 {ch}"));
        assert_eq!(
            key.homing,
            Some(KeyHoming::None),
            "{rows:?}: R2 {ch} must explicitly suppress homing"
        );
    }
}

#[test]
fn colemak_iso_preserves_physical_homing_and_achieves_full_coverage() {
    let colemak_json = r#"{
        "schema_version": 1,
        "name": "Colemak ISO",
        "base": "iso",
        "keys": {
            "E": "F",
            "R": "P",
            "T": "G",
            "Y": "J",
            "U": "L",
            "I": "U",
            "O": "Y",
            "P": ";",
            "S": "R",
            "D": "S",
            "F": "T",
            "G": "D",
            "J": "N",
            "K": "E",
            "L": "I",
            ";": "O",
            "N": "K"
        }
    }"#;
    let mut problems = fusio_core::ValidationError::new();
    let file: LocaleFile =
        schema::read(colemak_json, "locales/colemak.json", &mut problems).unwrap();
    let colemak = ResolvedLocale::from_file(&file, "locales/colemak.json").unwrap();

    for (rows, expected_key_homing, expected_cap_homing) in [
        (Rows::from(ProfileId::Cherry), KeyHoming::Bar, Homing::Bar),
        (Rows::from(ProfileId::Sa), KeyHoming::Scoop, Homing::Scoop),
    ] {
        // Add-on kit mode
        let addon = build_iso_kit(IsoKitOptions {
            name: None,
            locales: vec![colemak.clone()],
            rows,
            full: false,
            iso_mods: IsoMods::Basic,
            existing: None,
            dedupe: false,
            legends: LegendOptions::default(),
        })
        .unwrap();
        assert_colemak_kit_homing(&addon.kit.keys, rows, expected_key_homing);

        let keyset = load_with_kit(rows, "colemak", &addon.kit);
        let layout = Layout::load(&LayoutRef::Example(ExampleBoard::TklIso), rows)
            .unwrap()
            .with_locale(&colemak);

        for ch in ["T", "N"] {
            let seat = layout
                .seats
                .iter()
                .find(|s| s.cap.row() == SculptRow::R3 && s.legend() == ch)
                .unwrap();
            assert_eq!(seat.cap.homing(), Some(expected_cap_homing));
        }
        for ch in ["F", "J"] {
            let seat = layout
                .seats
                .iter()
                .find(|s| s.cap.row() == SculptRow::R2 && s.legend() == ch)
                .unwrap();
            assert_eq!(seat.cap.homing(), None);
            assert_eq!(seat.cap_from(&LegendOptions::default()).homing(), None);
        }

        let placed = place_with_stand_ins(&keyset, &layout, None);
        let cov = Coverage::new(&placed);
        assert!(
            cov.ok && cov.totals.as_designed == cov.totals.seats,
            "{rows:?} Colemak add-on expected 100% as-designed, got:\n{cov}"
        );
        for worn in &placed.caps {
            if worn.seat.cap.row() == SculptRow::R3 && matches!(worn.legend, "T" | "N") {
                assert_eq!(worn.cap.homing(), Some(expected_cap_homing));
            }
            if worn.seat.cap.row() == SculptRow::R2 && matches!(worn.legend, "F" | "J") {
                assert_eq!(worn.cap.homing(), None);
            }
        }

        // Full 88-key mode
        let full = build_iso_kit(IsoKitOptions {
            name: None,
            locales: vec![colemak.clone()],
            rows,
            full: true,
            iso_mods: IsoMods::Basic,
            existing: None,
            dedupe: false,
            legends: LegendOptions::default(),
        })
        .unwrap();
        assert_eq!(full.kit.keys.len(), 88);
        assert_colemak_kit_homing(&full.kit.keys, rows, expected_key_homing);
        let _ = load_with_kit(rows, "colemak-full", &full.kit);
    }
}

#[test]
fn homing_suppression_covers_r3_swaps_and_flat_layouts() {
    let colemak_json = r#"{
        "schema_version": 1,
        "name": "Colemak ISO",
        "base": "iso",
        "keys": { "E": "F", "F": "T" }
    }"#;
    let mut problems = fusio_core::ValidationError::new();
    let colemak_file: LocaleFile =
        schema::read(colemak_json, "locales/colemak.json", &mut problems).unwrap();
    let colemak = ResolvedLocale::from_file(&colemak_file, "locales/colemak.json").unwrap();

    // Verify R3-to-R3 (`G -> F`) and flat all-R3 layouts suppress inferred homing on non-index
    // seats remapped to `F`/`J` while preserving homing on physical `F`/`J`.
    let swap_json = r#"{
        "schema_version": 1,
        "name": "Home Swap",
        "base": "iso",
        "keys": {
            "F": "G",
            "G": "F"
        }
    }"#;
    let swap_file: LocaleFile =
        schema::read(swap_json, "locales/swap.json", &mut problems).unwrap();
    let swap = ResolvedLocale::from_file(&swap_file, "locales/swap.json").unwrap();
    let rows = Rows::from(ProfileId::Cherry);
    let swap_layout = Layout::load(&LayoutRef::Example(ExampleBoard::TklIso), rows)
        .unwrap()
        .with_locale(&swap);
    let g_on_index = swap_layout
        .seats
        .iter()
        .find(|s| s.cap.row() == SculptRow::R3 && s.legend() == "G")
        .unwrap();
    assert_eq!(g_on_index.cap.homing(), Some(Homing::Bar));
    assert_eq!(
        g_on_index.cap_from(&LegendOptions::default()).homing(),
        Some(Homing::Bar)
    );
    let f_on_g = swap_layout
        .seats
        .iter()
        .find(|s| s.cap.row() == SculptRow::R3 && s.legend() == "F")
        .unwrap();
    assert!(f_on_g.suppress_homing);
    assert_eq!(f_on_g.cap.homing(), None);
    assert_eq!(f_on_g.cap_from(&LegendOptions::default()).homing(), None);

    let flat_file = LayoutFile {
        schema: None,
        schema_version: schema::SchemaVersion,
        name: "Flat R3".to_owned(),
        typing_angle_deg: 0.0,
        case: None,
        seats: vec![
            SeatEntry::new(0.0, 0.0, SculptRow::R3, "Q"),
            SeatEntry::new(1.0, 0.0, SculptRow::R3, "E"),
            SeatEntry::new(2.0, 0.0, SculptRow::R3, "F"),
        ],
    };
    let flat = Layout::new(&flat_file, "flat.json", rows)
        .unwrap()
        .with_locale(&colemak);
    assert_eq!(flat.seats[1].legend(), "F");
    assert!(flat.seats[1].suppress_homing);
    assert_eq!(
        flat.seats[1].cap_from(&LegendOptions::default()).homing(),
        None
    );
    assert_eq!(flat.seats[2].legend(), "T");
    assert_eq!(flat.seats[2].cap.homing(), Some(Homing::Bar));
}
