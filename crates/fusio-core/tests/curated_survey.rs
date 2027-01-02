//! Offline curated compatibility surveys over built-in example boards.

use std::collections::BTreeSet;

use fusio_core::kit::iso::{IsoBundle, IsoLocale, ResolvedLocale};
use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::survey::{BoardStatus, Family, Survey};
use fusio_core::profile::ProfileId;

fn project(template: ProjectTemplate) -> Keyset {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in template.files("Test", ProfileId::Cherry).unwrap() {
        let full = dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    Keyset::load(dir.path()).unwrap()
}

#[test]
fn curated_survey_checks_every_builtin_board_offline() {
    let keyset = project(ProjectTemplate::Tkl);
    let survey = Survey::curated(&keyset, None, &[]);
    assert_eq!(survey.totals.keyboards, ExampleBoard::ALL.len());
    assert_eq!(survey.totals.unchecked, 0);
    assert_eq!(survey.totals.guessed, 0);
    assert_eq!(survey.totals.unknown, 0);
    assert_eq!(survey.totals.unknown_only, 0);
    assert_eq!(survey.standard, []);

    let tkl = survey
        .keyboards
        .iter()
        .find(|r| r.name == "tkl-ansi")
        .unwrap();
    assert_eq!(tkl.family, Family::Tkl);
    assert_eq!(tkl.status, BoardStatus::AsDesigned);

    let full = survey
        .keyboards
        .iter()
        .find(|r| r.name == "full-ansi")
        .unwrap();
    assert_eq!(full.family, Family::FullSize);
    assert_eq!(full.status, BoardStatus::AsDesigned);

    let split = survey
        .keyboards
        .iter()
        .find(|r| r.name == "split-3x6")
        .unwrap();
    assert_eq!(split.family, Family::Split);
}

#[test]
fn curated_survey_filters_kits_and_localizes_iso_boards() {
    let keyset = project(ProjectTemplate::Tkl);
    let base_only = BTreeSet::from(["base".to_owned()]);
    let scoped = Survey::curated(&keyset, Some(&base_only), &[]);
    let full = scoped
        .keyboards
        .iter()
        .find(|r| r.name == "full-ansi")
        .unwrap();
    assert_eq!(full.status, BoardStatus::Missing);

    let de = vec![ResolvedLocale::builtin(IsoLocale::De)];
    let localized = Survey::curated(&keyset, None, &de);
    assert_eq!(localized.totals.keyboards, ExampleBoard::ALL.len());
    assert!(
        localized
            .keyboards
            .iter()
            .any(|r| r.name == "tkl-iso (German ISO)")
    );
    assert!(localized.keyboards.iter().any(|r| r.name == "tkl-ansi"));

    let nordeuk: Vec<ResolvedLocale> = IsoBundle::Nordeuk
        .locales()
        .iter()
        .copied()
        .map(ResolvedLocale::builtin)
        .collect();
    let multi = Survey::curated(&keyset, None, &nordeuk);
    let iso_count = ExampleBoard::ALL.iter().filter(|b| b.is_iso()).count();
    let ansi_count = ExampleBoard::ALL.len() - iso_count;
    assert_eq!(
        multi.totals.keyboards,
        ansi_count + iso_count * nordeuk.len()
    );
}
