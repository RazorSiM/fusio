//! Every bundled asset is present, readable and openly licensed.

use std::path::{Path, PathBuf};

use skrifa::MetadataProvider;
use skrifa::raw::types::NameId;
use skrifa::raw::{FontRef, TableProvider};

const FONTS: [(&str, &str, &str, &str); 8] = [
    (
        "FusioSans",
        "FusioSans-Bold.otf",
        "OFL.txt",
        "SIL OPEN FONT LICENSE",
    ),
    (
        "FusioGorton",
        "FusioGorton[wght].ttf",
        "LICENSE",
        "MIT License",
    ),
    ("Jost", "Jost[wght].ttf", "OFL.txt", "SIL OPEN FONT LICENSE"),
    (
        "NotoSansJP",
        "NotoSansJP[wght].ttf",
        "OFL.txt",
        "SIL OPEN FONT LICENSE",
    ),
    (
        "NotoSansKR",
        "NotoSansKR[wght].ttf",
        "OFL.txt",
        "SIL OPEN FONT LICENSE",
    ),
    (
        "RoundedMplus1c",
        "MPLUSRounded1c-Bold.ttf",
        "OFL.txt",
        "SIL OPEN FONT LICENSE",
    ),
    (
        "RoundedMplus1c",
        "MPLUSRounded1c-Medium.ttf",
        "OFL.txt",
        "SIL OPEN FONT LICENSE",
    ),
    (
        "RoundedMplus1c",
        "MPLUSRounded1c-Regular.ttf",
        "OFL.txt",
        "SIL OPEN FONT LICENSE",
    ),
];

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
fn every_font_folder_holds_its_licence_and_a_readable_font() {
    for (folder, file, licence_file, expected_text) in FONTS {
        let dir = assets().join("fonts").join(folder);
        let licence = std::fs::read_to_string(dir.join(licence_file)).unwrap();
        assert!(licence.contains(expected_text), "{folder}");
        let data = std::fs::read(dir.join(file)).unwrap();
        let font = FontRef::new(&data).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(font.charmap().map('1').is_some(), "{file} maps no digits");
    }
}

/// The whole name table, so nothing unexpected can hide in a record nobody looks at.
#[test]
fn fusio_sans_names_its_authors_and_licence_and_nothing_else() {
    let data = std::fs::read(assets().join("fonts/FusioSans/FusioSans-Bold.otf")).unwrap();
    let font = FontRef::new(&data).unwrap();
    let expected = [
        (
            NameId::COPYRIGHT_NOTICE,
            "Copyright 2026 The Fusio Project Authors",
        ),
        (NameId::FAMILY_NAME, "Fusio Sans"),
        (NameId::SUBFAMILY_NAME, "Bold"),
        (NameId::UNIQUE_ID, "FusioSans-Bold-2.000"),
        (NameId::FULL_NAME, "Fusio Sans Bold"),
        (NameId::VERSION_STRING, "Version 2.000"),
        (NameId::POSTSCRIPT_NAME, "FusioSans-Bold"),
        (NameId::DESCRIPTION, "Bold legend face for keycaps."),
        (
            NameId::LICENSE_DESCRIPTION,
            "This Font Software is licensed under the SIL Open Font License, Version 1.1. This \
             license is available with a FAQ at: https://openfontlicense.org",
        ),
        (NameId::LICENSE_URL, "https://openfontlicense.org"),
    ];
    let name = font.name().unwrap();
    assert!(!name.name_record().is_empty());
    for record in name.name_record() {
        let id = record.name_id();
        let (_, text) = expected
            .iter()
            .find(|(known, _)| *known == id)
            .unwrap_or_else(|| panic!("unexpected name record {id:?}"));
        for string in font.localized_strings(id) {
            assert_eq!(string.to_string(), *text, "{id:?}");
        }
    }
    assert_eq!(
        font.os2().unwrap().fs_type(),
        0,
        "embedding is unrestricted"
    );
}

#[test]
fn fusio_gorton_names_its_authors_and_licence_and_nothing_else() {
    let data = std::fs::read(assets().join("fonts/FusioGorton/FusioGorton[wght].ttf")).unwrap();
    let font = FontRef::new(&data).unwrap();
    let expected = [
        (
            NameId::COPYRIGHT_NOTICE,
            "Copyright 2020 Dakota Felder (Open Gorton); Copyright 2026 The Fusio Project Authors",
        ),
        (NameId::FAMILY_NAME, "Fusio Gorton"),
        (NameId::SUBFAMILY_NAME, "Regular"),
        (NameId::UNIQUE_ID, "FusioGorton-1.000"),
        (NameId::FULL_NAME, "Fusio Gorton"),
        (NameId::VERSION_STRING, "Version 1.000"),
        (NameId::POSTSCRIPT_NAME, "FusioGorton-Regular"),
        (
            NameId::DESCRIPTION,
            "Variable monolinear rounded legend face for spherical keycaps, based on Open Gorton.",
        ),
        (
            NameId::LICENSE_DESCRIPTION,
            "Licensed under the MIT License. Based on Open Gorton by Dakota Felder.",
        ),
        (NameId::LICENSE_URL, "https://opensource.org/licenses/MIT"),
    ];
    let name = font.name().unwrap();
    assert!(!name.name_record().is_empty());
    for record in name.name_record() {
        let id = record.name_id();
        if id.to_u16() >= 256 {
            continue; // fvar / STAT axis & instance names
        }
        let (_, text) = expected
            .iter()
            .find(|(known, _)| *known == id)
            .unwrap_or_else(|| panic!("unexpected name record {id:?}"));
        for string in font.localized_strings(id) {
            assert_eq!(string.to_string(), *text, "{id:?}");
        }
    }
    assert_eq!(
        font.os2().unwrap().fs_type(),
        0,
        "embedding is unrestricted"
    );
}

#[test]
fn the_example_novelty_is_an_svg_with_two_ink_groups() {
    let text = std::fs::read_to_string(assets().join("novelties/pour.svg")).unwrap();
    let document = roxmltree::Document::parse(&text).unwrap();
    let inks: Vec<_> = document
        .root_element()
        .children()
        .filter_map(|n| n.attribute("id"))
        .collect();
    assert_eq!(inks, ["legend", "sub"]);
}
