//! Tests for key-level `prints` overrides and placement-level `case` colours.

use std::path::Path;

use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::layout::coverage::{Coverage, SeatStatus};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::manifest::{Export, Target};
use fusio_core::mesh::Underside;
use fusio_core::preview::render2d::{Subject, draw};
use fusio_core::schema::{self, ColourRef, KeyPrints, KeysetFile, KitFile};
use fusio_core::surface::legends::Script;

fn demo_folder() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo")
}

fn demo_files() -> (KeysetFile, KitFile) {
    let folder = demo_folder();
    let mut problems = fusio_core::ValidationError::new();
    let keyset: KeysetFile = schema::read(
        &std::fs::read_to_string(folder.join(KEYSET_FILE)).unwrap(),
        KEYSET_FILE,
        &mut problems,
    )
    .unwrap();
    let base: KitFile = schema::read(
        &std::fs::read_to_string(folder.join("kits/base.json")).unwrap(),
        "kits/base.json",
        &mut problems,
    )
    .unwrap();
    (keyset, base)
}

#[test]
fn key_prints_overrides_artwork_without_changing_layout_coverage() {
    let folder = demo_folder();
    let (keyset_file, mut base) = demo_files();

    // Give Q custom literal text in a bundled JP font, and W a key-level Hiragana script_only.
    let q_idx = base.keys.iter().position(|k| k.legend == "Q").unwrap();
    let w_idx = base.keys.iter().position(|k| k.legend == "W").unwrap();
    base.keys[q_idx].prints = Some(KeyPrints {
        text: Some("あ".to_owned()),
        family: Some("Rounded Mplus 1c".to_owned()),
        ..KeyPrints::default()
    });
    base.keys[w_idx].prints = Some(KeyPrints {
        script: Some(Script::Hiragana),
        script_only: true,
        ..KeyPrints::default()
    });

    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    assert_eq!(
        loaded.diagnostics,
        [],
        "valid prints overrides produce no errors"
    );
    let keyset = loaded.keyset.unwrap();

    // Both keys keep their original `legend` for coverage, swap, and could-fit.
    let q_key = &keyset.kit("base").unwrap().keys[q_idx];
    let w_key = &keyset.kit("base").unwrap().keys[w_idx];
    assert_eq!(q_key.legend, "Q");
    assert_eq!(w_key.legend, "W");
    assert_eq!(q_key.form.items.len(), 1);
    assert_eq!(w_key.form.items.len(), 1);

    // Coverage on HHKB still marks Q and W as `AsDesigned` with 0 missing seats.
    let placement = &keyset.placements[0];
    let layout = Layout::for_placement(placement, keyset.rows()).unwrap();
    let placed = place(&keyset, &layout, Some(placement));
    let cov = Coverage::new(&placed);
    assert_eq!(cov.totals.missing, 0);
    for id in ["Q", "W"] {
        let seat = cov.seats.iter().find(|s| s.seat == id).unwrap();
        assert_eq!(seat.status, SeatStatus::AsDesigned, "seat {id}");
    }

    // 2D preview and manifest export both succeed and include the overridden legends.
    let svgs = draw(&keyset, &[Subject::Sheet]).unwrap();
    assert_eq!(svgs.len(), 1);
    let export = Export::new(
        &keyset,
        Target::All,
        Underside::default(),
        "test".to_owned(),
    )
    .unwrap();
    assert!(export.manifest.atlas.size_px[0] > 0);

    // Key-level empty `prints: {}` overrides a Kana kit back to plain Latin.
    let mut kana_kit: KitFile = schema::read(
        &std::fs::read_to_string(folder.join("kits/kana.json")).unwrap(),
        "kits/kana.json",
        &mut fusio_core::ValidationError::new(),
    )
    .unwrap();
    let kana_q = kana_kit.keys.iter().position(|k| k.legend == "Q").unwrap();
    kana_kit.keys[kana_q].prints = Some(KeyPrints::default());
    let mut memory2 = MemoryFiles::default();
    memory2.files.insert(
        "kits/kana.json".to_owned(),
        schema::write(&kana_kit).unwrap(),
    );
    let loaded2 = Keyset::load_draft(&folder, &memory2);
    assert_eq!(loaded2.diagnostics, []);
    let ks2 = loaded2.keyset.unwrap();
    let overridden_q = &ks2.kit("kana").unwrap().keys[kana_q];
    let untouched_w = ks2
        .kit("kana")
        .unwrap()
        .keys
        .iter()
        .find(|k| k.legend == "W")
        .unwrap();
    // Overridden Q has only 1 item (Latin Q), whereas untouched W has Latin + Kana sublegend.
    assert_eq!(overridden_q.form.items.len(), 1);
    assert!(untouched_w.form.items.len() > 1);
    let _ = keyset_file;
}

#[test]
fn key_prints_reports_structured_validation_errors_on_key_path() {
    let folder = demo_folder();
    let (_, mut base) = demo_files();
    base.keys[0].prints = Some(KeyPrints {
        script: Some(Script::Hiragana),
        text: Some("X".to_owned()),
        ..KeyPrints::default()
    });
    base.keys[1].prints = Some(KeyPrints {
        family: Some("Fusio Sans".to_owned()),
        ..KeyPrints::default()
    });
    base.keys[2].prints = Some(KeyPrints {
        script_only: true,
        ..KeyPrints::default()
    });
    base.keys[3].prints = Some(KeyPrints {
        small_kana: true,
        ..KeyPrints::default()
    });
    base.keys[4].prints = Some(KeyPrints {
        text: Some("   ".to_owned()),
        ..KeyPrints::default()
    });
    base.keys[5].prints = Some(KeyPrints {
        text: Some("Q".to_owned()),
        family: Some("NoSuchFont".to_owned()),
        ..KeyPrints::default()
    });

    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    let codes: Vec<(&str, &str)> = loaded
        .diagnostics
        .iter()
        .map(|d| (d.path.as_str(), &*d.code))
        .collect();
    assert!(
        codes.contains(&("keys[0].prints", "prints-conflict")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[1].prints.family", "family-without-text")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[2].prints.script_only", "script-only-without-script")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[3].prints.small_kana", "small-kana-without-kana")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[4].prints.text", "empty-text")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[5].prints.family", "unknown-font")),
        "{codes:?}"
    );
}

#[test]
fn placement_case_colour_overrides_layout_and_follows_colourways() {
    let folder = demo_folder();
    let (mut keyset_file, _) = demo_files();
    // Palette name on placement `hhkb`, plus a second placement on the same layout with a hex case.
    let mut second = keyset_file.placements.get("hhkb").unwrap().clone();
    second.case = Some("#123456".parse::<ColourRef>().unwrap());
    keyset_file.placements.get_mut("hhkb").unwrap().case =
        Some(ColourRef::Name("Ember".to_owned()));
    keyset_file.placements.insert("hhkb-blue", second);
    // Add a colourway that overrides `Ember`.
    let mut cw = fusio_core::schema::Colourway::default();
    cw.palette.insert(
        "Ember",
        "#2266AA"
            .parse::<fusio_core::colour::HexColour>()
            .unwrap()
            .into(),
    );
    keyset_file.colourways.insert("ocean", cw);

    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    assert_eq!(loaded.diagnostics, []);
    let keyset = loaded.keyset.unwrap();

    // Default colourway resolves `Ember` -> #D9773F and hex -> #123456.
    let p0 = &keyset.placements[0];
    let p1 = &keyset.placements[1];
    assert_eq!(p0.case.as_ref().unwrap().hex.to_string(), "#D9773F");
    assert_eq!(p1.case.as_ref().unwrap().hex.to_string(), "#123456");

    // Layout::for_placement applies each placement's case colour.
    let l0 = Layout::for_placement(p0, keyset.rows()).unwrap();
    let l1 = Layout::for_placement(p1, keyset.rows()).unwrap();
    assert_eq!(l0.case.unwrap().colour.to_string(), "#D9773F");
    assert_eq!(l1.case.unwrap().colour.to_string(), "#123456");

    // Colourway `ocean` updates the palette-backed case colour on `hhkb`, leaving hex unchanged.
    let ocean = keyset.with_colourway("ocean").unwrap();
    assert_eq!(
        ocean.placements[0].case.as_ref().unwrap().hex.to_string(),
        "#2266AA"
    );
    assert_eq!(
        ocean.placements[1].case.as_ref().unwrap().hex.to_string(),
        "#123456"
    );

    // 2D SVG preview reflects the colourway's case colour.
    let l_ocean = Layout::for_placement(&ocean.placements[0], ocean.rows()).unwrap();
    let placed_ocean = place(&ocean, &l_ocean, Some(&ocean.placements[0]));
    let svg = draw(&ocean, &[Subject::Keyboard(&placed_ocean)]).unwrap();
    assert!(
        svg[0].svg.contains("#2266AA") || svg[0].svg.contains("#2266aa"),
        "preview uses colourway case"
    );

    // Export succeeds with distinct case meshes (different bytes/materials) for both placements.
    let export = Export::new(
        &keyset,
        Target::All,
        Underside::default(),
        "test".to_owned(),
    )
    .unwrap();
    assert_eq!(export.manifest.placements.len(), 2);
    let case_hhkb = export
        .files
        .iter()
        .find(|f| f.name == "case_hhkb.glb")
        .expect("case_hhkb.glb");
    let case_blue = export
        .files
        .iter()
        .find(|f| f.name == "case_hhkb-blue.glb")
        .expect("case_hhkb-blue.glb");
    assert_ne!(
        case_hhkb.bytes, case_blue.bytes,
        "case meshes with different colours must differ"
    );

    // Round-tripping back to "default" restores the palette-backed case colour.
    let back = ocean.with_colourway("default").unwrap();
    assert_eq!(
        back.placements[0].case.as_ref().unwrap().hex.to_string(),
        "#D9773F"
    );
    assert_eq!(
        back.placements[1].case.as_ref().unwrap().hex.to_string(),
        "#123456"
    );
}

#[test]
fn placement_case_unknown_palette_name_reports_structured_error() {
    let folder = demo_folder();
    let (mut keyset_file, _) = demo_files();
    keyset_file.placements.get_mut("hhkb").unwrap().case =
        Some(ColourRef::Name("NoSuchColour".to_owned()));
    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    assert!(
        loaded
            .diagnostics
            .iter()
            .any(|d| d.path == "placements.hhkb.case" && d.code == "unknown-colour"),
        "{:?}",
        loaded.diagnostics
    );
}

#[test]
fn key_prints_text_keeps_bar_homing_in_kana_kit_and_reports_unreadable_face_without_cascade() {
    let folder = demo_folder();
    let (mut keyset_file, mut base) = demo_files();

    // 1. In a Hiragana kit, setting `prints.text` on `F` keeps standard Bar homing (not Scoop).
    let mut kana_kit: KitFile = schema::read(
        &std::fs::read_to_string(folder.join("kits/kana.json")).unwrap(),
        "kits/kana.json",
        &mut fusio_core::ValidationError::new(),
    )
    .unwrap();
    let f_idx = kana_kit.keys.iter().position(|k| k.legend == "F").unwrap();
    let j_idx = kana_kit.keys.iter().position(|k| k.legend == "J").unwrap();
    kana_kit.keys[f_idx].prints = Some(KeyPrints {
        text: Some("!".to_owned()),
        ..KeyPrints::default()
    });
    let mut memory = MemoryFiles::default();
    memory.files.insert(
        "kits/kana.json".to_owned(),
        schema::write(&kana_kit).unwrap(),
    );
    let loaded = Keyset::load_draft(&folder, &memory);
    assert_eq!(loaded.diagnostics, []);
    let ks = loaded.keyset.unwrap();
    let f_key = &ks.kit("kana").unwrap().keys[f_idx];
    let j_key = &ks.kit("kana").unwrap().keys[j_idx];
    assert_eq!(
        f_key.cap.homing(),
        Some(fusio_core::profile::Homing::Bar),
        "literal prints.text uses standard Bar homing"
    );
    assert_eq!(
        j_key.cap.homing(),
        Some(fusio_core::profile::Homing::Scoop),
        "untouched Kana J keeps Scoop homing"
    );

    // 2. An unreadable face declared in fonts.faces reports font-not-found once without cascading
    //    `unknown-font` from `keys[i].prints.family`.
    keyset_file.fonts.faces.insert(
        "BrokenFace".to_owned(),
        fusio_core::schema::FontFace {
            file: "fonts/does-not-exist.ttf".to_owned(),
            weight: None,
        },
    );
    base.keys[0].prints = Some(KeyPrints {
        text: Some("A".to_owned()),
        family: Some("BrokenFace".to_owned()),
        ..KeyPrints::default()
    });
    let mut mem2 = MemoryFiles::default();
    mem2.files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    mem2.files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded2 = Keyset::load_draft(&folder, &mem2);
    assert!(
        loaded2
            .diagnostics
            .iter()
            .any(|d| d.path == "fonts.faces.BrokenFace.file"),
        "{:?}",
        loaded2.diagnostics
    );
    assert!(
        !loaded2
            .diagnostics
            .iter()
            .any(|d| d.path == "keys[0].prints.family" && d.code == "unknown-font"),
        "should not cascade unknown-font for unreadable declared face: {:?}",
        loaded2.diagnostics
    );
}

#[test]
fn key_prints_script_missing_glyph_reports_on_prints_path() {
    let folder = demo_folder();
    let (mut keyset_file, mut base) = demo_files();
    // Point Hiragana script to Fusio Sans (Latin-only) so Hiragana fails with missing-glyph.
    keyset_file
        .fonts
        .scripts
        .insert(Script::Hiragana, "Fusio Sans".to_owned());
    let q_idx = base.keys.iter().position(|k| k.legend == "Q").unwrap();
    base.keys[q_idx].prints = Some(KeyPrints {
        script: Some(Script::Hiragana),
        ..KeyPrints::default()
    });
    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    memory
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    let expected = format!("keys[{q_idx}].prints");
    assert!(
        loaded
            .diagnostics
            .iter()
            .any(|d| d.path == expected && d.code == "missing-glyph"),
        "expected missing-glyph at {expected}, got: {:?}",
        loaded.diagnostics
    );
}

#[test]
fn key_prints_blank_preserves_coverage_and_validates_conflicts() {
    let folder = demo_folder();
    let (_, mut base) = demo_files();
    let q_idx = base.keys.iter().position(|k| k.legend == "Q").unwrap();
    base.keys[q_idx].prints = Some(KeyPrints {
        blank: true,
        ..KeyPrints::default()
    });
    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    assert_eq!(loaded.diagnostics, []);
    let ks = loaded.keyset.unwrap();
    let q_key = &ks.kit("base").unwrap().keys[q_idx];
    assert_eq!(q_key.legend, "Q");
    assert!(q_key.form.items.is_empty(), "blank prints nothing");
    let placement = &ks.placements[0];
    let layout = Layout::for_placement(placement, ks.rows()).unwrap();
    let placed = place(&ks, &layout, Some(placement));
    let cov = Coverage::new(&placed);
    assert_eq!(
        cov.seats.iter().find(|s| s.seat == "Q").unwrap().status,
        SeatStatus::AsDesigned
    );

    // Blank in a Kana kit keeps Bar homing on F.
    let mut kana_kit: KitFile = schema::read(
        &std::fs::read_to_string(folder.join("kits/kana.json")).unwrap(),
        "kits/kana.json",
        &mut fusio_core::ValidationError::new(),
    )
    .unwrap();
    let f_idx = kana_kit.keys.iter().position(|k| k.legend == "F").unwrap();
    kana_kit.keys[f_idx].prints = Some(KeyPrints {
        blank: true,
        ..KeyPrints::default()
    });
    let mut mem_kana = MemoryFiles::default();
    mem_kana.files.insert(
        "kits/kana.json".to_owned(),
        schema::write(&kana_kit).unwrap(),
    );
    let loaded_kana = Keyset::load_draft(&folder, &mem_kana);
    assert_eq!(loaded_kana.diagnostics, []);
    assert_eq!(
        loaded_kana.keyset.unwrap().kit("kana").unwrap().keys[f_idx]
            .cap
            .homing(),
        Some(fusio_core::profile::Homing::Bar)
    );

    // Blank combined with other fields reports prints-conflict (and still checks family/form/legend).
    let mut bad = base.clone();
    bad.keys[0].legend = "NoSuchLegend".to_owned();
    bad.keys[0].form = Some(fusio_core::surface::legends::ModifierForm::Icon);
    bad.keys[0].prints = Some(KeyPrints {
        blank: true,
        text: Some(" ".to_owned()),
        family: Some("NoSuchFont".to_owned()),
        script_only: true,
        ..KeyPrints::default()
    });
    let mut mem_bad = MemoryFiles::default();
    mem_bad
        .files
        .insert("kits/base.json".to_owned(), schema::write(&bad).unwrap());
    let loaded_bad = Keyset::load_draft(&folder, &mem_bad);
    let codes: Vec<(&str, &str)> = loaded_bad
        .diagnostics
        .iter()
        .map(|d| (d.path.as_str(), &*d.code))
        .collect();
    assert!(
        codes.contains(&("keys[0].prints", "prints-conflict")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].legend", "unknown-legend")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].form", "form-with-prints")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].prints.text", "empty-text")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].prints.family", "unknown-font")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].prints.script_only", "script-only-without-script")),
        "{codes:?}"
    );
}

#[test]
fn key_prints_reports_all_problems_at_once_and_form_with_prints() {
    let folder = demo_folder();
    let (_, mut base) = demo_files();

    // form + prints.text where text is an icon-bearing word must emit form-with-prints, not no-icon-form.
    let shift_idx = base.keys.iter().position(|k| k.legend == "Shift").unwrap();
    base.keys[shift_idx].form = Some(fusio_core::surface::legends::ModifierForm::Icon);
    base.keys[shift_idx].prints = Some(KeyPrints {
        text: Some("Shift".to_owned()),
        ..KeyPrints::default()
    });

    // Empty text + unknown family + bad legend + form + art must report all independent diagnostics.
    base.keys[0].legend = "NoSuchLegend".to_owned();
    base.keys[0].form = Some(fusio_core::surface::legends::ModifierForm::Icon);
    base.keys[0].art = Some(fusio_core::schema::Art::from("fusio/pour".to_owned()));
    base.keys[0].prints = Some(KeyPrints {
        text: Some("   ".to_owned()),
        family: Some("NoSuchFont".to_owned()),
        ..KeyPrints::default()
    });

    // family-without-text + small_kana + unknown legend must all be reported together.
    base.keys[1].legend = "AlsoNoSuchLegend".to_owned();
    base.keys[1].prints = Some(KeyPrints {
        family: Some("Fusio Sans".to_owned()),
        small_kana: true,
        script_only: true,
        ..KeyPrints::default()
    });

    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    let codes: Vec<(&str, &str)> = loaded
        .diagnostics
        .iter()
        .map(|d| (d.path.as_str(), &*d.code))
        .collect();

    let shift_form = format!("keys[{shift_idx}].form");
    assert!(
        codes.contains(&(shift_form.as_str(), "form-with-prints")),
        "{codes:?}"
    );
    assert!(
        !codes.iter().any(|(_, c)| *c == "no-icon-form"),
        "{codes:?}"
    );

    assert!(
        codes.contains(&("keys[0].prints", "prints-with-art")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].legend", "unknown-legend")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].form", "form-with-art")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].prints.text", "empty-text")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[0].prints.family", "unknown-font")),
        "{codes:?}"
    );

    assert!(
        codes.contains(&("keys[1].prints.family", "family-without-text")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[1].prints.script_only", "script-only-without-script")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[1].prints.small_kana", "small-kana-without-kana")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("keys[1].legend", "unknown-legend")),
        "{codes:?}"
    );
}

#[test]
fn key_prints_sa_profile_form_with_script_missing_glyph_and_overflow() {
    let folder = demo_folder();
    let (mut keyset_file, mut base) = demo_files();
    keyset_file.profile = fusio_core::profile::ProfileId::Sa;
    let q_idx = base.keys.iter().position(|k| k.legend == "Q").unwrap();
    let w_idx = base.keys.iter().position(|k| k.legend == "W").unwrap();
    let e_idx = base.keys.iter().position(|k| k.legend == "E").unwrap();
    let shift_idx = base.keys.iter().position(|k| k.legend == "Shift").unwrap();

    // SA single-char literal text, multi-char literal text, and key-level script override.
    base.keys[q_idx].prints = Some(KeyPrints {
        text: Some("あ".to_owned()),
        family: Some("Rounded Mplus 1c".to_owned()),
        ..KeyPrints::default()
    });
    base.keys[w_idx].prints = Some(KeyPrints {
        text: Some("OK".to_owned()),
        ..KeyPrints::default()
    });
    base.keys[e_idx].prints = Some(KeyPrints {
        script: Some(Script::Hiragana),
        ..KeyPrints::default()
    });
    // `form` + `prints.script` is valid on modifiers.
    base.keys[shift_idx].form = Some(fusio_core::surface::legends::ModifierForm::Icon);
    base.keys[shift_idx].prints = Some(KeyPrints {
        script: Some(Script::Hiragana),
        ..KeyPrints::default()
    });

    // Drop any Cherry-only R5 rows on SA or remap kits cleanly to SA rows (base is R1-R4).
    keyset_file.kits.retain(|k| k.kit == "base");
    keyset_file.cameras = fusio_core::schema::NameMap::default();
    keyset_file.placements = fusio_core::schema::NameMap::default();

    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    memory
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    assert_eq!(
        loaded.diagnostics,
        [],
        "SA prints overrides should load cleanly"
    );
    let ks = loaded.keyset.unwrap();
    assert_eq!(ks.kit("base").unwrap().keys[q_idx].form.items.len(), 1);
    assert_eq!(ks.kit("base").unwrap().keys[w_idx].form.items.len(), 1);
    assert!(ks.kit("base").unwrap().keys[e_idx].form.items.len() > 1);

    // missing-glyph and ink-overflow on prints.text report at `keys[i].prints.text`.
    base.keys[q_idx].prints = Some(KeyPrints {
        text: Some("あ".to_owned()),
        family: Some("Fusio Sans".to_owned()),
        ..KeyPrints::default()
    });
    base.keys[w_idx].prints = Some(KeyPrints {
        text: Some("SUPERCALIFRAGILISTICEXPIALIDOCIOUS".to_owned()),
        ..KeyPrints::default()
    });
    let mut mem_err = MemoryFiles::default();
    mem_err
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    mem_err
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded_err = Keyset::load_draft(&folder, &mem_err);
    let codes: Vec<(&str, &str)> = loaded_err
        .diagnostics
        .iter()
        .map(|d| (d.path.as_str(), &*d.code))
        .collect();
    let q_path = format!("keys[{q_idx}].prints.text");
    let w_path = format!("keys[{w_idx}].prints.text");
    assert!(
        codes.contains(&(q_path.as_str(), "missing-glyph")),
        "{codes:?}"
    );
    assert!(
        codes.contains(&(w_path.as_str(), "ink-overflow")),
        "{codes:?}"
    );
}

#[test]
fn placement_swap_accepts_hangul_legends_added_via_prints_script() {
    let folder = demo_folder();
    let (mut keyset_file, mut base) = demo_files();
    let mut hanja = fusio_core::schema::KeyEntry::new(
        0.0,
        10.0,
        fusio_core::profile::SculptRow::R4,
        "mod",
        "Hanja",
    );
    hanja.prints = Some(KeyPrints {
        script: Some(Script::Hangul),
        ..KeyPrints::default()
    });
    let mut han_yeong = fusio_core::schema::KeyEntry::new(
        1.5,
        10.0,
        fusio_core::profile::SculptRow::R4,
        "mod",
        "Han/Yeong",
    );
    han_yeong.prints = Some(KeyPrints {
        script: Some(Script::Hangul),
        ..KeyPrints::default()
    });
    base.keys.push(hanja);
    base.keys.push(han_yeong);

    keyset_file.kits.retain(|k| k.kit == "base");
    keyset_file.cameras = fusio_core::schema::NameMap::default();
    let hhkb = keyset_file.placements.get_mut("hhkb").unwrap();
    hhkb.kits = vec!["base".to_owned()];
    hhkb.swap = fusio_core::schema::NameMap::default();
    hhkb.swap.insert("Hanja", "base".to_owned());
    hhkb.swap.insert("Han/Yeong", "base".to_owned());

    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset_file).unwrap());
    memory
        .files
        .insert("kits/base.json".to_owned(), schema::write(&base).unwrap());
    let loaded = Keyset::load_draft(&folder, &memory);
    assert_eq!(
        loaded.diagnostics,
        [],
        "swap should accept Hanja/Han-Yeong provided via per-key prints.script"
    );
}

#[test]
fn script_sample_and_font_chars_include_shifted_and_exclude_icon_marks() {
    use fusio_core::surface::legends::standard::{script_font_chars, script_sample};

    assert_eq!(script_sample("3", Script::Cyrillic), Some('№'));
    assert_eq!(script_sample("2", Script::Cyrillic), Some('"'));
    assert_eq!(script_sample("\\", Script::Cyrillic), Some('/'));
    assert_eq!(script_sample("ISO \\", Script::Cyrillic), Some('/'));
    assert_eq!(script_sample("ISO #", Script::Cyrillic), Some('/'));
    assert_eq!(script_sample("\\", Script::Hangul), Some('₩'));
    assert_eq!(script_sample("Han/Yeong", Script::Hangul), Some('한'));
    assert_eq!(script_sample("Hanja", Script::Hangul), Some('한'));
    assert_eq!(script_sample("Zenkaku", Script::Katakana), Some('半'));
    assert_eq!(script_sample("Zenkaku", Script::Hiragana), None);

    let hira = script_font_chars(Script::Hiragana);
    assert!(!hira.contains(&'゛'));
    assert!(!hira.contains(&'゜'));
    let kata = script_font_chars(Script::Katakana);
    assert!(!kata.contains(&'゛'));
    assert!(!kata.contains(&'゜'));
    assert!(kata.contains(&'半') && kata.contains(&'/') && kata.contains(&'全'));
    let cyr = script_font_chars(Script::Cyrillic);
    assert!(cyr.contains(&'№'));
    let hangul = script_font_chars(Script::Hangul);
    for ch in ['ㅃ', 'ㅉ', 'ㄸ', 'ㄲ', 'ㅆ', '한', '영', '자'] {
        assert!(hangul.contains(&ch), "missing hangul font char {ch}");
    }
}
