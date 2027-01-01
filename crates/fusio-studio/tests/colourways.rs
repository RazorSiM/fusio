//! Attempts at the colours of a keyset: each one changes alone, and one of them is chosen.

use std::collections::BTreeMap;
use std::path::Path;

use fusio_core::schema::{ColourRef, KeysetFile, PaletteColour, Style};
use fusio_studio::colourways::{Seen, differences};
use fusio_studio::compiled::compile;
use fusio_studio::disk;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::edit::Edit;

const DEFAULT: &str = "default";

fn folder() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo")
}

/// The demo with one colourway that says all, with a colour of its own, and one that says little.
fn demo() -> ProjectDraft {
    let mut draft = disk::read(&folder()).draft;
    let night = r##"{
        "palette": {"Plaster": "#2E323B", "Ink": "#E4DFD3", "Coal": "#1B1E25"},
        "styles": {"mod": {"cap": "Coal", "legend": "Ink"}},
        "backdrop": "Coal"
    }"##;
    for (name, colourway) in [
        ("night", night),
        ("rust", r##"{"palette": {"Ember": "#A83B24"}}"##),
    ] {
        let colourway = serde_json::from_str(colourway).unwrap();
        let name = name.to_owned();
        done(&mut draft, &Edit::SetColourway { name, colourway });
    }
    draft
}

fn done(draft: &mut ProjectDraft, edit: &Edit) {
    edit.apply(draft).unwrap();
}

fn file(draft: &ProjectDraft) -> &KeysetFile {
    draft.keyset.as_ref().unwrap()
}

fn colour(name: &str, hex: &str) -> Edit {
    Edit::SetColour {
        name: name.to_owned(),
        colour: PaletteColour::from(hex.parse::<fusio_core::colour::HexColour>().unwrap()),
    }
}

fn style(name: &str, cap: &str, legend: &str) -> Edit {
    Edit::SetStyle {
        name: name.to_owned(),
        style: Style {
            cap: cap.to_owned(),
            legend: legend.to_owned(),
            sub: None,
            sub2: None,
            process: BTreeMap::new(),
        },
    }
}

/// What every key of every colourway looks like, and what is behind them. It has to be without
/// problems.
fn looks(draft: &ProjectDraft) -> BTreeMap<String, Vec<String>> {
    let compiled = compile(&folder(), draft, []).unwrap();
    assert_eq!(compiled.errors, []);
    let keyset = compiled.keyset.unwrap();
    let looks = keyset.colourway_names().into_iter().map(|name| {
        let seen = keyset.with_colourway(name).unwrap();
        let keys = seen.keys().map(|(_, key)| {
            let inks = key.inks();
            let inks = [&inks.legend, &inks.sub, &inks.sub2];
            let inks = inks.map(|ink| (ink.colour.hex, ink.process));
            format!("{:?} {inks:?}", key.style.cap.hex)
        });
        let backdrop = seen.backdrop.hex.to_string();
        (name.to_owned(), keys.chain([backdrop]).collect())
    });
    looks.collect()
}

#[test]
fn a_change_is_to_one_and_the_others_look_as_before() {
    let edits = [
        colour("Plaster", "#FFFFFF"),
        colour("Ember", "#00FF00"),
        style("mod", "Ember", "Ink"),
        style("alpha", "Putty", "Copper"),
        Edit::SetBackdrop(ColourRef::Name("Ember".to_owned())),
        Edit::SetBackdrop("#123456".parse().unwrap()),
    ];
    for name in [DEFAULT, "night", "rust"] {
        let mut draft = demo();
        for edit in &edits {
            let before = looks(&draft);
            done(&mut draft, &edit.clone().in_colourway(name));
            let after = looks(&draft);
            for (other, look) in &before {
                let is_same = after[other] == *look;
                assert_eq!(is_same, other != name, "{edit:?} in {name}: {other}");
            }
        }
    }
}

#[test]
fn a_colourway_says_no_more_than_what_differs() {
    let mut draft = demo();
    let text = |draft: &ProjectDraft| {
        let rust = file(draft).colourways.get("rust").unwrap();
        serde_json::to_string(rust).unwrap()
    };
    let before = text(&draft);
    done(&mut draft, &colour("Ink", "#000000").in_colourway("rust"));
    done(
        &mut draft,
        &style("alpha", "Ember", "Ink").in_colourway("rust"),
    );
    assert_eq!(
        text(&draft),
        r##"{"palette":{"Ember":"#A83B24","Ink":"#000000"},"styles":{"alpha":{"cap":"Ember","legend":"Ink"}}}"##
    );
    // And back, by hand.
    done(&mut draft, &colour("Ink", "#3A3340").in_colourway("rust"));
    done(
        &mut draft,
        &style("alpha", "Plaster", "Ink").in_colourway("rust"),
    );
    assert_eq!(text(&draft), before);
    assert_eq!(draft, demo());
}

#[test]
fn a_new_colour_or_style_is_there_for_all() {
    let mut draft = demo();
    done(&mut draft, &colour("Moss", "#4A5A48").in_colourway("night"));
    for name in [DEFAULT, "night", "rust"] {
        let seen = Seen::of(file(&draft), name).unwrap();
        assert_eq!(seen.colour("Moss").unwrap().hex.to_string(), "#4A5A48");
    }
    // It names a colour that only this one had.
    done(
        &mut draft,
        &style("new", "Coal", "Moss").in_colourway("night"),
    );
    looks(&draft);
    assert!(file(&draft).styles.contains("new") && file(&draft).palette.contains("Coal"));
}

#[test]
fn a_colour_of_one_alone_is_changed_named_and_let_go() {
    let mut draft = demo();
    done(&mut draft, &colour("Coal", "#000000").in_colourway("night"));
    assert!(!file(&draft).palette.contains("Coal"));
    let rename = |name: &str, new: &str| Edit::RenameColour {
        name: name.to_owned(),
        new: new.to_owned(),
    };
    done(&mut draft, &rename("Coal", "Soot"));
    let night = |draft: &ProjectDraft| file(draft).colourways.get("night").unwrap().clone();
    assert_eq!(night(&draft).styles.get("mod").unwrap().cap, "Soot");
    looks(&draft);
    let taken = rename("Ink", "Soot").apply(&mut draft).unwrap_err();
    assert_eq!(taken.to_string(), "there is a colour 'Soot' already");

    let delete = Edit::DeleteColour("Soot".to_owned());
    let in_use = delete.apply(&mut draft).unwrap_err().to_string();
    assert!(in_use.contains("'mod' of 'night'"), "{in_use}");
    done(
        &mut draft,
        &style("mod", "Ink", "Plaster").in_colourway("night"),
    );
    let in_use = delete.apply(&mut draft).unwrap_err().to_string();
    assert!(in_use.contains("backdrop of 'night'"), "{in_use}");
    // Nothing there uses it now, and a file with such a colour is a mistake.
    let black = Edit::SetBackdrop("#000000".parse().unwrap());
    done(&mut draft, &black.in_colourway("night"));
    looks(&draft);
    assert!(file(&draft).palette.contains("Soot") && !night(&draft).palette.contains("Soot"));
    done(&mut draft, &delete);
    looks(&draft);
}

#[test]
fn an_attempt_begins_like_what_it_was_made_from() {
    let mut draft = demo();
    let before = looks(&draft);
    for like in [DEFAULT, "night"] {
        let (name, like) = (format!("like-{like}"), like.to_owned());
        done(&mut draft, &Edit::AddColourway { name, like });
    }
    let after = looks(&draft);
    assert_eq!(after["like-default"], before[DEFAULT]);
    assert_eq!(after["like-night"], before["night"]);

    let add = |name: &str| Edit::AddColourway {
        name: name.to_owned(),
        like: DEFAULT.to_owned(),
    };
    let rename = |name: &str, new: &str| Edit::RenameColourway {
        name: name.to_owned(),
        new: new.to_owned(),
    };
    for (edit, expected) in [
        (add("Night"), "there is a colourway 'night' already"),
        (add("Default"), "own colours are called that"),
        (add("a/b"), "cannot be the name of a colourway"),
        (rename("rust", "NIGHT"), "there is a colourway 'night'"),
        (rename("moss", "x"), "there is no colourway 'moss'"),
    ] {
        let error = edit.apply(&mut draft).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
    done(&mut draft, &rename("rust", "Rust"));
    assert_eq!(looks(&draft)["Rust"], before["rust"]);
}

#[test]
fn the_chosen_one_becomes_the_keysets_own_and_nothing_is_lost() {
    for name in ["night", "rust"] {
        let mut draft = demo();
        let before = looks(&draft);
        done(&mut draft, &Edit::UseColourway(name.to_owned()));
        let after = looks(&draft);
        assert_eq!(after[DEFAULT], before[name]);
        assert_eq!(after["earlier"], before[DEFAULT]);
        assert_eq!((after.len(), after.get(name)), (before.len(), None));
        for other in ["night", "rust"].iter().filter(|other| **other != name) {
            assert_eq!(after[*other], before[*other]);
        }
        let place = |draft: &ProjectDraft, name| {
            let mut names = file(draft).colourways.names();
            names.position(|own| own == name)
        };
        assert_eq!(place(&draft, "earlier"), place(&demo(), name));

        // The same again, back and forth.
        done(&mut draft, &Edit::UseColourway("earlier".to_owned()));
        let back = looks(&draft);
        assert_eq!(back[DEFAULT], before[DEFAULT]);
        assert_eq!(back["earlier"], before[name]);
    }
    let mut draft = demo();
    for name in ["night", "rust"] {
        done(&mut draft, &Edit::UseColourway(name.to_owned()));
    }
    let names: Vec<_> = file(&draft).colourways.names().collect();
    assert_eq!(names, ["earlier", "earlier-2"]);
}

#[test]
fn what_differs_is_told() {
    let draft = demo();
    let told = |name| {
        let all = differences(file(&draft), name).into_iter();
        let all = all.map(|it| {
            let before = it.before.map_or("-".to_owned(), |hex| hex.to_string());
            format!("{}: {before} {} {}", it.what, it.now, it.says)
        });
        all.collect::<Vec<_>>()
    };
    assert_eq!(told(DEFAULT), [""; 0]);
    assert_eq!(told("rust"), ["Ember: #D9773F #A83B24 #A83B24"]);
    assert_eq!(
        told("night"),
        [
            "Plaster: #E3DED2 #2E323B #2E323B",
            "Ink: #3A3340 #E4DFD3 #E4DFD3",
            "Coal: - #1B1E25 #1B1E25",
            "mod · cap: #5B4C5C #1B1E25 Coal",
            "mod · legend: #E3DED2 #E4DFD3 Ink",
            "Backdrop: #9C9088 #1B1E25 Coal",
        ]
    );
}

#[test]
fn difference_revert_applies_only_to_its_colourway_and_preserves_default() {
    let before = looks(&demo());
    for diff in differences(file(&demo()), "night") {
        let Some(revert) = diff.revert else {
            continue;
        };
        let mut draft = demo();
        let before_diff_default = looks(&draft)[DEFAULT].clone();
        done(&mut draft, &revert);
        let after = looks(&draft);
        assert_eq!(
            after[DEFAULT], before_diff_default,
            "reverting '{}' must not touch default",
            diff.what
        );
        assert_ne!(
            after["night"], before["night"],
            "reverting '{}' must update night",
            diff.what
        );
    }
    // Reverting only `mod · cap` keeps `mod · legend` at night's value.
    let mut draft = demo();
    let mod_cap = differences(file(&draft), "night")
        .into_iter()
        .find(|d| d.what == "mod · cap")
        .and_then(|d| d.revert)
        .unwrap();
    done(&mut draft, &mod_cap);
    let night = &file(&draft).colourways.get("night").unwrap().styles;
    let mod_style = night.get("mod").unwrap();
    assert_eq!(mod_style.cap, "Damson");
    assert_eq!(mod_style.legend, "Ink");
}
