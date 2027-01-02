use std::collections::BTreeSet;
use std::path::Path;

use fusio_core::ValidationError;
use fusio_core::kit::compose::{
    ComposeOptions, ComposeResult, ComposeTarget, KeyCategory, classify_category, compose_kit,
    default_style_for, default_style_for_cap,
};
use fusio_core::kit::iso::{IsoLocale, ResolvedLocale};
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{CapShape, ProfileId};
use fusio_core::schema::{self, KeysetFile, KitEntry, KitFile, LegendOptions};

fn base_keyset_file(rows: Rows) -> KeysetFile {
    let template = ProjectTemplate::Minimal.files("Compose", rows).unwrap();
    let mut problems = ValidationError::new();
    template
        .iter()
        .find(|(file, _)| file == KEYSET_FILE)
        .and_then(|(file, text)| schema::read(text, file, &mut problems))
        .expect("minimal template keyset.json")
}

fn load_kits(base: &KeysetFile, kits: &[(&str, &KitFile)]) -> Keyset {
    let mut keyset = base.clone();
    let mut y = 0.0_f64;
    keyset.kits = Vec::new();
    let mut memory = MemoryFiles::default();

    for (id, kit) in kits {
        keyset.kits.push(KitEntry {
            kit: (*id).to_owned(),
            at: [0.0, y],
        });
        let bottom = kit.keys.iter().map(|k| k.y + k.h).fold(0.0_f64, f64::max);
        y = ((y + bottom + 1.0) * 4.0).ceil() / 4.0;
        memory
            .files
            .insert(format!("kits/{id}.json"), schema::write(*kit).unwrap());
    }
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset).unwrap());

    let loaded = Keyset::load_draft(Path::new("."), &memory);
    assert!(
        loaded.diagnostics.is_empty(),
        "draft diagnostics: {:?}",
        loaded.diagnostics
    );
    loaded.keyset.expect("valid drafted keyset")
}

#[test]
fn layout_is_iso_matches_example_board_is_iso_for_all_64_boards() {
    let rows = Rows::from(ProfileId::Cherry);
    for &board in ExampleBoard::ALL {
        let layout = Layout::new(&board.layout(), board.as_str(), rows).unwrap();
        assert_eq!(
            layout.is_iso(),
            board.is_iso(),
            "is_iso mismatch for {board}"
        );
    }
}

#[test]
fn classify_category_handles_spacebars_blanks_f_row_numpad_iso_jis_and_international() {
    // Spacebars & convex caps must classify as Spacebars, never Mods.
    assert_eq!(
        classify_category("Space", CapShape::Plain),
        KeyCategory::Spacebars
    );
    assert_eq!(
        classify_category("Space", CapShape::Convex),
        KeyCategory::Spacebars
    );
    assert_eq!(
        classify_category("Blank", CapShape::Convex),
        KeyCategory::Spacebars
    );
    assert_eq!(
        classify_category("Blank", CapShape::Plain),
        KeyCategory::Mods
    );

    // Numpad
    assert_eq!(
        classify_category("Num 0", CapShape::Plain),
        KeyCategory::Numpad
    );
    assert_eq!(
        classify_category("Num Lock", CapShape::Plain),
        KeyCategory::Numpad
    );
    assert_eq!(
        classify_category("Num Enter", CapShape::Plain),
        KeyCategory::Numpad
    );

    // F-row & mods
    for legend in [
        "F1", "F12", "F13", "Esc", "Enter", "Shift", "AltGr", "Lower", "Up",
    ] {
        assert_eq!(
            classify_category(legend, CapShape::Plain),
            KeyCategory::Mods,
            "{legend}"
        );
    }

    // Alphas, digits, punctuation, ISO, JIS, dynamic specs
    for legend in [
        "A",
        "Ä",
        "1",
        "2 \" ²",
        "Q @",
        "text:Ă",
        "key:C €",
        "ISO #",
        "ISO \\",
        "JIS 2",
        ", ;",
    ] {
        assert_eq!(
            classify_category(legend, CapShape::Plain),
            KeyCategory::Alphas,
            "{legend}"
        );
    }
    assert_eq!(
        classify_category("JIS Caps", CapShape::Plain),
        KeyCategory::Mods
    );

    // Styles
    let styles = ["alpha", "mod", "accent"];
    assert_eq!(default_style_for("Space", &styles), "alpha");
    assert_eq!(
        default_style_for_cap("Blank", CapShape::Convex, &styles),
        "alpha"
    );
    assert_eq!(default_style_for("Blank", &styles), "mod");
    assert_eq!(default_style_for("Esc", &styles), "accent");
    assert_eq!(default_style_for("Enter", &styles), "accent");
    assert_eq!(default_style_for("AltGr", &styles), "mod");
    assert_eq!(default_style_for("JIS Caps", &styles), "mod");
    assert_eq!(default_style_for("JIS 2", &styles), "alpha");
    assert_eq!(default_style_for("Num 5", &styles), "alpha");
    assert_eq!(default_style_for("Num Lock", &styles), "mod");
    assert_eq!(default_style_for("Num Enter", &styles), "mod");
}

#[test]
fn pointwise_supremum_multi_board_coverage_and_multiplicity() {
    let boards = [
        ExampleBoard::SixtyAnsi,
        ExampleBoard::TklAnsi,
        ExampleBoard::SixtySplit7u,
        ExampleBoard::Alice,
    ];

    for profile in [ProfileId::Cherry, ProfileId::Sa] {
        let rows = Rows::from(profile);
        let targets: Vec<_> = boards
            .iter()
            .map(|&b| ComposeTarget::example(b, rows).unwrap())
            .collect();
        let built = compose_kit(ComposeOptions {
            name: None,
            targets,
            locales: Vec::new(),
            rows,
            categories: BTreeSet::new(),
            dedupe: false,
            existing: None,
            style_override: None,
            legends: LegendOptions::default(),
        })
        .unwrap();

        // Pointwise supremum preserves per-board multiplicity while never over-duplicating shared keys.
        let count = |pred: &dyn Fn(&fusio_core::schema::KeyEntry) -> bool| {
            built.kit.keys.iter().filter(|k| pred(k)).count()
        };
        assert_eq!(count(&|k| k.legend == "A"), 1, "{profile}: single A");
        assert_eq!(count(&|k| k.legend == "B"), 2, "{profile}: alice 2x B");
        assert_eq!(
            count(&|k| k.legend == "Space" && (k.w - 3.0).abs() < 1e-6),
            2,
            "{profile}: 60-split-7u 2x 3u Space"
        );
        assert_eq!(built.duplicates_skipped, 0, "{profile}: no existing keyset");
        assert_eq!(built.total_before_dedupe, built.kit.keys.len());

        let base = base_keyset_file(rows);
        let loaded = load_kits(&base, &[("composed", &built.kit)]);
        for board in boards {
            let layout = Layout::new(&board.layout(), board.as_str(), rows).unwrap();
            let cov = Coverage::new(&place(&loaded, &layout, None));
            assert_eq!(cov.totals.missing, 0, "{profile} {board} missing");
            assert_eq!(cov.totals.wrong_row, 0, "{profile} {board} wrong row");
            assert_eq!(
                cov.totals.as_designed, cov.totals.seats,
                "{profile} {board} as_designed"
            );
        }
    }
}

fn compose_boards(
    name: &str,
    boards: &[ExampleBoard],
    rows: Rows,
    existing: Option<&Keyset>,
    dedupe: bool,
) -> ComposeResult {
    compose_kit(ComposeOptions {
        name: Some(name.to_owned()),
        targets: boards
            .iter()
            .map(|&b| ComposeTarget::example(b, rows).unwrap())
            .collect(),
        locales: Vec::new(),
        rows,
        categories: BTreeSet::new(),
        dedupe,
        existing,
        style_override: None,
        legends: LegendOptions::default(),
    })
    .unwrap()
}

#[test]
fn sequential_kit_building_dedupe_vs_no_dedupe() {
    let rows = Rows::from(ProfileId::Cherry);
    let base = base_keyset_file(rows);

    let kit1_boards = [ExampleBoard::SixtyAnsi, ExampleBoard::TklAnsi];
    let kit2_boards = [
        ExampleBoard::Alice,
        ExampleBoard::FortyStaggered,
        ExampleBoard::Numpad,
    ];
    let kit3_boards = [ExampleBoard::SplitThumb76];

    let kit1 = compose_boards("Kit 1", &kit1_boards, rows, None, false);
    let ks1 = load_kits(&base, &[("kit1", &kit1.kit)]);

    let kit2_deduped = compose_boards("Kit 2", &kit2_boards, rows, Some(&ks1), true);
    assert!(kit2_deduped.duplicates_skipped > 40);

    let kit2_full = compose_boards("Kit 2 Full", &kit2_boards, rows, Some(&ks1), false);
    assert_eq!(kit2_full.duplicates_skipped, 0);
    assert_eq!(
        kit2_deduped.kit.keys.len() + kit2_deduped.duplicates_skipped,
        kit2_full.kit.keys.len()
    );

    let ks2 = load_kits(&base, &[("kit1", &kit1.kit), ("kit2", &kit2_deduped.kit)]);
    let kit3 = compose_boards("Kit 3", &kit3_boards, rows, Some(&ks2), true);

    let ks3 = load_kits(
        &base,
        &[
            ("kit1", &kit1.kit),
            ("kit2", &kit2_deduped.kit),
            ("kit3", &kit3.kit),
        ],
    );

    // Zero duplicate A across all three sequential kits.
    let a_count = ks3.keys().filter(|(_, k)| k.legend == "A").count();
    assert_eq!(
        a_count, 1,
        "alphas must not duplicate across sequential kits"
    );

    // 100% as-designed coverage on every board across all three kits.
    for board in kit1_boards
        .into_iter()
        .chain(kit2_boards)
        .chain(kit3_boards)
    {
        let layout = Layout::new(&board.layout(), board.as_str(), rows).unwrap();
        let cov = Coverage::new(&place(&ks3, &layout, None));
        assert_eq!(cov.totals.missing, 0, "{board} missing");
        assert_eq!(cov.totals.wrong_row, 0, "{board} wrong row");
        assert_eq!(cov.totals.as_designed, cov.totals.seats, "{board}");
    }
}

#[test]
fn category_toggles_filter_cleanly() {
    let rows = Rows::from(ProfileId::Cherry);
    let targets = vec![
        ComposeTarget::example(ExampleBoard::TklAnsi, rows).unwrap(),
        ComposeTarget::example(ExampleBoard::Numpad, rows).unwrap(),
    ];

    let only = |cat: KeyCategory| {
        let mut set = BTreeSet::new();
        set.insert(cat);
        compose_kit(ComposeOptions {
            name: None,
            targets: targets.clone(),
            locales: Vec::new(),
            rows,
            categories: set,
            dedupe: false,
            existing: None,
            style_override: None,
            legends: LegendOptions::default(),
        })
        .unwrap()
    };

    let alphas = only(KeyCategory::Alphas);
    assert!(alphas.kit.keys.len() > 30);
    assert!(
        alphas
            .kit
            .keys
            .iter()
            .all(|k| { classify_category(&k.legend, k.cap_shape()) == KeyCategory::Alphas })
    );

    let mods = only(KeyCategory::Mods);
    assert!(mods.kit.keys.len() > 10);
    assert!(
        mods.kit.keys.iter().all(|k| k.legend != "Space"),
        "Space must not appear in Mods"
    );

    let spacebars = only(KeyCategory::Spacebars);
    assert_eq!(spacebars.kit.keys.len(), 1);
    assert_eq!(spacebars.kit.keys[0].legend, "Space");

    let numpad = only(KeyCategory::Numpad);
    assert_eq!(numpad.kit.keys.len(), 17);
    assert!(
        numpad
            .kit
            .keys
            .iter()
            .all(|k| { classify_category(&k.legend, k.cap_shape()) == KeyCategory::Numpad })
    );
}

#[test]
fn ansi_and_iso_targets_with_multiple_locales() {
    let rows = Rows::from(ProfileId::Cherry);
    let base = base_keyset_file(rows);
    let de = ResolvedLocale::builtin(IsoLocale::De);
    let uk = ResolvedLocale::builtin(IsoLocale::Uk);

    // ANSI-only target ignores locales and keeps locales_applied == false.
    let ansi_only = compose_kit(ComposeOptions {
        name: None,
        targets: vec![ComposeTarget::example(ExampleBoard::TklAnsi, rows).unwrap()],
        locales: vec![de.clone()],
        rows,
        categories: BTreeSet::new(),
        dedupe: false,
        existing: None,
        style_override: None,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert!(!ansi_only.locales_applied);
    assert!(
        ansi_only.kit.keys.iter().all(|k| k.legend != "Ü"),
        "ANSI-only must not be localized"
    );

    // Mixed ANSI + ISO targets with [DE, UK] cover all three as designed.
    let mixed = compose_kit(ComposeOptions {
        name: None,
        targets: vec![
            ComposeTarget::example(ExampleBoard::TklAnsi, rows).unwrap(),
            ComposeTarget::example(ExampleBoard::TklIso, rows).unwrap(),
        ],
        locales: vec![de.clone(), uk.clone()],
        rows,
        categories: BTreeSet::new(),
        dedupe: false,
        existing: None,
        style_override: None,
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert!(mixed.locales_applied);

    let loaded = load_kits(&base, &[("mixed", &mixed.kit)]);
    let ansi_layout = Layout::new(&ExampleBoard::TklAnsi.layout(), "tkl-ansi", rows).unwrap();
    let de_layout = Layout::new(&ExampleBoard::TklIso.layout(), "tkl-iso", rows)
        .unwrap()
        .with_locale(&de);
    let uk_layout = Layout::new(&ExampleBoard::TklIso.layout(), "tkl-iso", rows)
        .unwrap()
        .with_locale(&uk);

    for (name, layout) in [("ansi", ansi_layout), ("de", de_layout), ("uk", uk_layout)] {
        let cov = Coverage::new(&place(&loaded, &layout, None));
        assert_eq!(cov.totals.missing, 0, "{name} missing");
        assert_eq!(cov.totals.wrong_row, 0, "{name} wrong row");
        assert_eq!(cov.totals.as_designed, cov.totals.seats, "{name}");
    }
}

#[test]
fn style_override_valid_and_invalid() {
    let rows = Rows::from(ProfileId::Cherry);
    let base = base_keyset_file(rows);
    let seed = KitPreset::Hhkb.kit_of(rows);
    let ks = load_kits(&base, &[("seed", &seed)]);

    let built = compose_kit(ComposeOptions {
        name: None,
        targets: vec![ComposeTarget::example(ExampleBoard::SixtyAnsi, rows).unwrap()],
        locales: Vec::new(),
        rows,
        categories: BTreeSet::new(),
        dedupe: false,
        existing: Some(&ks),
        style_override: Some("accent".to_owned()),
        legends: LegendOptions::default(),
    })
    .unwrap();
    assert!(built.kit.keys.iter().all(|k| k.style == "accent"));

    let err = compose_kit(ComposeOptions {
        name: None,
        targets: vec![ComposeTarget::example(ExampleBoard::SixtyAnsi, rows).unwrap()],
        locales: Vec::new(),
        rows,
        categories: BTreeSet::new(),
        dedupe: false,
        existing: Some(&ks),
        style_override: Some("does-not-exist".to_owned()),
        legends: LegendOptions::default(),
    })
    .unwrap_err();
    assert!(
        err.diagnostics.iter().any(|d| d.code == "unknown-style"),
        "expected unknown-style error, got {:?}",
        err.diagnostics
    );
}

#[test]
fn composing_all_64_boards_loads_without_overlap_and_covers_all_64_in_cherry_and_sa() {
    for profile in [ProfileId::Cherry, ProfileId::Sa] {
        let rows = Rows::from(profile);
        let targets: Vec<_> = ExampleBoard::ALL
            .iter()
            .map(|&b| ComposeTarget::example(b, rows).unwrap())
            .collect();
        let built = compose_kit(ComposeOptions {
            name: Some("All 64".to_owned()),
            targets,
            locales: Vec::new(),
            rows,
            categories: BTreeSet::new(),
            dedupe: false,
            existing: None,
            style_override: None,
            legends: LegendOptions::default(),
        })
        .unwrap();

        let base = base_keyset_file(rows);
        let loaded = load_kits(&base, &[("all", &built.kit)]);
        assert_eq!(
            loaded.kits[0]
                .keys
                .iter()
                .filter(|k| k.legend == "A")
                .count(),
            1,
            "{profile}: all-64 supremum must have exactly one A"
        );
        for &board in ExampleBoard::ALL {
            let layout = Layout::new(&board.layout(), board.as_str(), rows).unwrap();
            let cov = Coverage::new(&place(&loaded, &layout, None));
            assert_eq!(cov.totals.missing, 0, "{profile} {board} missing");
            assert_eq!(cov.totals.wrong_row, 0, "{profile} {board} wrong row");
            assert_eq!(
                cov.totals.as_designed, cov.totals.seats,
                "{profile} {board} as_designed"
            );
        }
    }
}
