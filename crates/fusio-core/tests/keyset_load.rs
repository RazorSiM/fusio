//! Loading a keyset project: what every key comes to, and every problem of all its files at once.

use fusio_core::ValidationError;
use fusio_core::kit::keyset::{Keyset, PlacementLayout};
use fusio_core::kit::kit::Key;
use fusio_core::layout::ExampleBoard;
use fusio_core::material::{Finish, InkProcess};
use fusio_core::profile::{CapShape, Homing, ProfileId, SculptRow};
use fusio_core::schema::KeyboardCamera;
use fusio_core::surface::InkChannel;
use kurbo::{Point, Rect};
use serde_json::{Value, json};

use keyset_project::{PROBLEMS, broken, key, key_with, keyset, kit, project, svg};

mod keyset_project;
fn load(files: &[(&str, String)]) -> Result<Keyset, ValidationError> {
    Keyset::load(project(files).path())
}

/// The problems as `(file, path, code)`.
fn found(files: &[(&str, String)]) -> Vec<(String, String, String)> {
    let problems = load(files).expect_err("problems");
    let problems = problems.into_iter();
    problems
        .map(|p| (p.file, p.path, p.code.into_owned()))
        .collect()
}

/// The problems of a keyset with these fields, whose kit has these keys.
fn found_in(more: Value, keys: &Value) -> Vec<(String, String, String)> {
    found(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", keys)),
    ])
}

fn is(found: &[(String, String, String)], expected: &[(&str, &str, &str)]) {
    let found: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|(file, path, code)| (&**file, &**path, &**code))
        .collect();
    assert_eq!(found, expected);
}

fn message(files: &[(&str, String)]) -> String {
    let problems = load(files).expect_err("problems");
    assert_eq!(problems.diagnostics.len(), 1, "{problems}");
    problems.diagnostics[0].message.clone()
}

/// Nobody puts tall caps beside low ones.
#[test]
fn all_kits_have_the_profile_of_the_keyset() {
    let project = |keyset_profile: &str, more: Value| {
        let mut base: Value = serde_json::from_str(&kit("Base", &json!([key(0.0, "A")]))).unwrap();
        base.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        [
            ("keyset.json", keyset(json!({"profile": keyset_profile}))),
            ("kits/base.json", base.to_string()),
        ]
    };
    for (profile, other) in [("cherry", "sa"), ("sa", "cherry")] {
        assert!(load(&project(profile, json!({}))).is_ok());
        assert!(load(&project(profile, json!({"profile": profile}))).is_ok());
        let mixed = project(profile, json!({"profile": other}));
        is(
            &found(&mixed),
            &[("kits/base.json", "profile", "mixed-profiles")],
        );
        let message = message(&mixed);
        assert!(
            message.contains(&format!("caps are {other}, and the keyset's are {profile}")),
            "{message}"
        );
    }
    // What is wrong with the keyset's own profile is told there.
    let unknown = project("flat", json!({"profile": "sa"}));
    is(
        &found(&unknown),
        &[("keyset.json", "profile", "invalid-value")],
    );
}

#[test]
fn a_keyset_says_which_row_is_at_the_bottom() {
    let rows = |more: Value| {
        let kit = kit("Base", &json!([key(0.0, "A")]));
        let files = [("keyset.json", keyset(more)), ("kits/base.json", kit)];
        load(&files).map(|keyset| keyset.bottom_row)
    };
    assert_eq!(rows(json!({})), Ok(SculptRow::R4));
    assert_eq!(rows(json!({"profile": "sa"})), Ok(SculptRow::R3));
    for (profile, row) in [("sa", SculptRow::R4), ("cherry", SculptRow::R5)] {
        let more = json!({"profile": profile, "bottom_row": row});
        assert_eq!(rows(more), Ok(row), "{profile}");
    }
    let keys = json!([key(0.0, "A")]);
    // In other colours, the caps are the same.
    let more = json!({
        "profile": "sa",
        "bottom_row": "R4",
        "colourways": {"night": {"palette": {"Chalk": "#222222"}}},
    });
    let files = [
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", &keys)),
    ];
    let own = load(&files).unwrap();
    let night = own.with_colourway("night").unwrap();
    assert_eq!(night.rows(), own.rows());
    assert_eq!(night.kits[0].profile, ProfileId::Sa);
    assert_eq!(night.kits[0].keys[0].cap, own.kits[0].keys[0].cap);

    let wrong = |row: &str| found_in(json!({"profile": "sa", "bottom_row": row}), &keys);
    is(
        &wrong("R5"),
        &[("keyset.json", "bottom_row", "row-not-in-profile")],
    );
    is(
        &wrong("R9"),
        &[("keyset.json", "bottom_row", "invalid-value")],
    );
}

// ------------------------------------------------------------------------- what a key comes to

#[test]
fn keys_have_their_caps_styles_and_forms() {
    let keys = json!([
        key(0.0, "A"),
        key(1.0, "F"),
        key(2.0, "A"),
        {"x": 3, "y": 0, "row": "R4", "w": 6.25, "style": "mod", "legend": "Space"},
        {"x": 9.5, "y": 0, "row": "R4", "style": "mod", "legend": "Shift", "rotation_deg": 15},
        {"x": 11, "y": 0, "row": "R4", "style": "mod", "legend": "Shift", "form": "icon"},
        {"x": 12, "y": 0, "row": "R3", "h": 2, "w": 1.5, "shape": "iso", "style": "mod", "legend": "Enter"},
    ]);
    let keyset = load(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("Base", &keys)),
    ])
    .unwrap();
    let kit = keyset.kit("base").unwrap();
    assert_eq!(kit.file, "kits/base.json");
    assert_eq!(kit.bounds().width().round(), 14.0);
    let keys: Vec<&Key> = kit.keys.iter().collect();

    assert_eq!(keys[0].cap.to_string(), "cherry R3 1u");
    assert_eq!(keys[1].cap.homing(), Some(Homing::Bar));
    assert_eq!(keys[3].cap.shape(), CapShape::Convex);
    assert_eq!(keys[6].cap.to_string(), "cherry R3 1.5x2u iso");
    assert_eq!(keys[3].rect, Rect::new(3.0, 0.0, 9.25, 1.0));
    assert_eq!(keys[4].rotation_deg, 15.0);
    assert_eq!(keys[6].path().to_string(), "keys[6]");

    // Keys that print the same share it; a blank one prints nothing.
    assert!(std::sync::Arc::ptr_eq(&keys[0].form, &keys[2].form));
    assert_eq!(keys[3].form.items.len(), 0);
    assert_ne!(keys[4].form, keys[5].form);
    assert_eq!(keyset.forms().len(), 5);
    assert_eq!(keyset.caps().len(), 5);

    let style = &keys[4].style;
    assert_eq!(style.name, "mod");
    assert_eq!(style.cap.name.as_deref(), Some("Slate"));
    // A second colour is printed on, and flakes do not show in what is printed.
    assert_eq!(style.inks.legend.process, InkProcess::Doubleshot);
    assert_eq!(style.inks.legend.colour.finish, Finish::Metallic);
    assert_eq!(style.inks.sub.process, InkProcess::UvPrint);
    assert_eq!(style.inks.sub.colour.name.as_deref(), Some("Chalk"));
    assert_eq!(style.inks.sub2, style.inks.legend.clone());
}

#[test]
fn a_kit_prints_as_its_options_say() {
    let kana = json!({
        "schema_version": 1, "name": "Kana", "legends": {"mods": "icon", "script": "hiragana"},
        "keys": [key(0.0, "F"), key(1.0, "J"), key(2.0, "Num 5")],
    });
    let keyset = load(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kana.to_string()),
    ])
    .unwrap();
    let homing: Vec<_> = keyset.keys().map(|(_, key)| key.cap.homing()).collect();
    // A bar would run through the kana.
    let scoop = Some(Homing::Scoop);
    assert_eq!(homing, [scoop, scoop, Some(Homing::Bar)]);
    let kit = &keyset.kits[0];
    assert_eq!(kit.keys[0].form.items.len(), 2, "a letter and its kana");
    assert!(kit.legends.contains_key("Shift"));
}

#[test]
fn novelties_print_instead_of_the_legend_in_their_own_colours() {
    let drop = svg(
        "legend",
        r##"fill="#0A8F5C"><rect x="1" y="1" width="2" height="2"/>"##,
    );
    let wave = svg(
        "sub",
        r#"data-colour="Rust"><rect x="1" y="1" width="2" height="2"/>"#,
    );
    let keys = json!([
        key_with("Esc", json!({"art": "drop", "style": "mod"})),
        key_with(
            "Esc",
            json!({"x": 1, "art": {"name": "wave", "at": "bl", "offset": [1, -1]}})
        ),
        key_with("Esc", json!({"x": 2, "art": "fusio/pour", "row": "R1"})),
    ]);
    let keyset = load(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("Base", &keys)),
        ("novelties/drop.svg", drop),
        ("novelties/wave.svg", wave),
    ])
    .unwrap();
    let inks: Vec<_> = keyset.keys().map(|(_, key)| key.inks().clone()).collect();
    let keys = &keyset.kits[0].keys;
    assert_eq!(keys[0].legend, "Esc");
    assert_eq!(keys[0].art.as_ref().unwrap().novelty.name(), "drop");
    // A colour of its own has no name in the palette.
    assert_eq!(inks[0].legend.colour.hex.to_string(), "#0A8F5C");
    assert_eq!(inks[0].legend.colour.name, None);
    assert_eq!(inks[0].legend.process, InkProcess::Doubleshot);
    // What the novelty does not draw is the style's.
    assert_eq!(inks[0].sub.colour.name.as_deref(), Some("Chalk"));
    assert_eq!(inks[1].legend.colour.name.as_deref(), Some("Slate"));
    assert_eq!(inks[1].sub.colour.name.as_deref(), Some("Rust"));
    assert_eq!(inks[1].sub.process, InkProcess::UvPrint);
    assert_eq!(inks[1].sub.colour.finish, Finish::Solid);
    assert_eq!(keyset.forms().len(), 3);
}

#[test]
fn cameras_and_placements_name_kits_by_where_they_are() {
    let more = json!({
        "kits": [{"kit": "base", "at": [0, 0]}, {"kit": "pad", "at": [0, 2]}],
        "backdrop": "Rust",
        "cameras": {"Detail": ["pad"], "Whole": ["base", "pad"]},
        "placements": {
            "desk": {
                "layout": "example:hhkb-7u", "kits": ["pad", "base"], "fill": "mod",
                "swap": {"A": "base"}, "camera": "left",
            },
            "mine": {"layout": "boards/mine.json", "kits": ["base"]},
        },
    });
    let layout = json!({
        "schema_version": 1, "name": "Mine", "seats": [{"x": 0, "y": 0, "row": "R3", "accepted_legends": ["A"]}],
    });
    let files = [
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", &json!([key(0.0, "A")]))),
        ("kits/pad.json", kit("Pad", &json!([key(0.0, "B")]))),
        ("boards/mine.json", layout.to_string()),
    ];
    let folder = project(&files);
    let keyset = Keyset::load(folder.path()).unwrap();
    assert_eq!(keyset.kits[1].at, Point::new(0.0, 2.0));
    assert_eq!(keyset.backdrop.name.as_deref(), Some("Rust"));
    let cameras: Vec<_> = keyset
        .cameras
        .iter()
        .map(|camera| (camera.name.as_str(), camera.kits.as_slice()))
        .collect();
    assert_eq!(cameras, [("Detail", &[1][..]), ("Whole", &[0, 1][..])]);
    let [desk, mine] = &keyset.placements[..] else {
        panic!("{:?}", keyset.placements)
    };
    assert_eq!(desk.layout, PlacementLayout::Example(ExampleBoard::Hhkb7u));
    assert_eq!(desk.kits, [1, 0]);
    assert_eq!(desk.fill.as_ref().unwrap().name, "mod");
    assert_eq!(desk.swap.get("A"), Some(&0));
    assert_eq!(desk.camera, KeyboardCamera::Left.into());
    assert_eq!(mine.camera, KeyboardCamera::Right.into());
    assert!(
        matches!(&mine.layout, PlacementLayout::File { file, layout }
        if file == "boards/mine.json" && layout.seats.len() == 1)
    );

    // Its main file names the project too.
    let by_file = Keyset::load(&folder.path().join("keyset.json")).unwrap();
    assert_eq!(by_file.folder, folder.path());
}

#[test]
fn without_cameras_each_kit_has_one_and_there_is_an_overview() {
    let kits = json!({"kits": [{"kit": "base", "at": [0, 0]}, {"kit": "pad", "at": [0, 2]}]});
    let files = |more| {
        [
            ("keyset.json", keyset(more)),
            ("kits/base.json", kit("Base", &json!([key(0.0, "A")]))),
            ("kits/pad.json", kit("Pad", &json!([key(0.0, "B")]))),
        ]
    };
    let cameras = |keyset: Keyset| -> Vec<(String, Vec<usize>)> {
        let cameras = keyset.cameras.into_iter();
        cameras.map(|camera| (camera.name, camera.kits)).collect()
    };
    let both = cameras(load(&files(kits)).unwrap());
    let named = |name: &str, kits: &[usize]| (name.to_owned(), kits.to_vec());
    assert_eq!(
        both,
        [
            named("Base", &[0]),
            named("Pad", &[1]),
            named("Overview", &[0, 1])
        ]
    );
    let one = cameras(load(&files(json!({}))).unwrap());
    assert_eq!(one, [named("Base", &[0])]);
}

// ------------------------------------------------------------------------------ every problem

#[test]
fn every_problem_of_every_file_comes_at_once() {
    let files = broken();
    is(&found(&files), PROBLEMS);
    assert_eq!(found(&files), found(&files), "always in the same order");
}

#[test]
fn a_typo_is_told_from_the_nearest_name() {
    let near = |name: &str| {
        let keys = json!([key_with("A", json!({"style": name}))]);
        message(&[
            ("keyset.json", keyset(json!({}))),
            ("kits/base.json", kit("Base", &keys)),
        ])
    };
    assert_eq!(
        near("Alpah"),
        "unknown style 'Alpah': did you mean 'alpha'?"
    );
    assert_eq!(near("gold"), "unknown style 'gold' (one of: alpha, mod)");
}

#[test]
fn a_keyset_that_is_not_json_does_not_hide_what_is_wrong_with_its_kits() {
    let keys = json!([
        key(0.0, "A"),
        key(0.0, "B"),
        key_with("C", json!({"x": 2, "row": "R7"}))
    ]);
    let found = found(&[
        ("keyset.json", "{\"name\": \"Test\",".to_owned()),
        ("kits/base.json", kit("Base", &keys)),
        ("novelties/torn.svg", "<svg".to_owned()),
    ]);
    // Its styles are unknown, not wrong.
    is(
        &found,
        &[
            ("keyset.json", "", "not-json"),
            ("kits/base.json", "keys[2].row", "invalid-value"),
            ("kits/base.json", "keys[1]", "overlapping-keys"),
            ("novelties/torn.svg", "", "bad-svg"),
        ],
    );
}

#[test]
fn one_cause_is_one_problem() {
    let keys = json!([
        key_with("Mine", json!({"style": "odd"})),
        key_with("Mine", json!({"x": 1, "style": "odd"})),
        key_with("More", json!({"x": 2})),
        key_with("Logo", json!({"x": 3})),
        key_with("Esc", json!({"x": 4, "art": "torn"})),
        key_with("Esc", json!({"x": 5, "art": "torn"})),
    ]);
    let torn = svg("legend", "><script/>");
    let more = json!({
        "styles": {"alpha": {"cap": "Chalk", "legend": "Slate"}, "odd": {"cap": 7}},
        "legends": {
            "Mine": {"text": 3},
            "More": {"base": "Mine", "add": [{"text": "+", "at": "tr"}]},
            "Logo": {"icon": "logo"},
        },
        "icons": {"logo": {"path": "nonsense", "view_box": [0, 0, 3, 3], "height_mm": 3}},
        "cameras": {"All": ["base", "gone"]},
        "kits": [{"kit": "base", "at": [0, 0]}, {"kit": "gone", "at": [0, 3]}],
    });
    let found = found(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", &keys)),
        ("novelties/torn.svg", torn),
    ]);
    is(
        &found,
        &[
            ("keyset.json", "legends.Mine.text", "invalid-value"),
            ("keyset.json", "styles.odd.cap", "invalid-value"),
            ("keyset.json", "icons.logo.path", "bad-path"),
            ("keyset.json", "kits[1].kit", "missing-file"),
            ("novelties/torn.svg", "", "empty-drawing"),
        ],
    );
}

#[test]
fn small_mistakes_are_told_where_they_are() {
    let a = || json!([key(0.0, "A")]);
    let cases = [
        (
            json!({"kits": []}),
            a(),
            "keyset.json",
            "kits",
            "empty-list",
        ),
        (json!({}), json!([]), "kits/base.json", "keys", "empty-list"),
        (
            json!({"kits": [{"kit": "base", "at": [0, 0]}, {"kit": "base", "at": [0, 3]}]}),
            a(),
            "keyset.json",
            "kits[1].kit",
            "duplicate-kit",
        ),
        (
            json!({"palette": {"": "#000000", "Chalk": "#EEEEEE", "Slate": "#333A40", "Rust": "#B5522E"}}),
            a(),
            "keyset.json",
            r#"palette[""]"#,
            "bad-colour-name",
        ),
        (
            json!({"backdrop": "Mist"}),
            a(),
            "keyset.json",
            "backdrop",
            "unknown-colour",
        ),
        (
            json!({"fonts": {"default": "Nope"}}),
            a(),
            "keyset.json",
            "fonts.default",
            "unknown-font",
        ),
        (
            json!({"fonts": {"faces": {"Own": {"file": "/fonts/own.ttf"}}, "default": "Own"}}),
            json!([key(0.0, "text:\u{2603}")]),
            "keyset.json",
            "fonts.faces.Own.file",
            "path-outside-project",
        ),
        (
            json!({"placements": {"p": {"layout": "boards/no.json", "kits": ["base"]}}}),
            a(),
            "keyset.json",
            "placements.p.layout",
            "missing-file",
        ),
        (
            json!({}),
            json!([key(0.0, "text:\u{2603}")]),
            "kits/base.json",
            "keys[0].legend",
            "missing-glyph",
        ),
        (
            json!({}),
            json!([key_with(
                "Shift",
                json!({"form": "icon", "art": "fusio/pour", "row": "R1"})
            )]),
            "kits/base.json",
            "keys[0].form",
            "form-with-art",
        ),
        (
            json!({"kits": [{"kit": "base", "at": [0, 0]}, {"kit": "Base.", "at": [0, 3]}]}),
            a(),
            "keyset.json",
            "kits[1].kit",
            "bad-kit-name",
        ),
        (
            json!({}),
            json!([key_with("Esc", json!({"art": "../logo"}))]),
            "kits/base.json",
            "keys[0].art",
            "bad-novelty-name",
        ),
        (
            json!({}),
            json!([
                key(0.0, "A"),
                key_with("B", json!({"x": 1.2, "rotation_deg": 45}))
            ]),
            "kits/base.json",
            "keys[1]",
            "overlapping-keys",
        ),
    ];
    for (more, keys, file, path, code) in cases {
        is(&found_in(more, &keys), &[(file, path, code)]);
    }
}

#[test]
fn script_only_goes_with_a_script() {
    let kit = json!({
        "schema_version": 1, "name": "Base", "legends": {"script_only": true, "mods": "icon"},
        "keys": [key(0.0, "A"), key(1.0, "Shift")],
    });
    let found = found(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit.to_string()),
    ]);
    is(
        &found,
        &[(
            "kits/base.json",
            "legends.script_only",
            "script-only-without-script",
        )],
    );
}

/// An ISO Enter and a Big Enter with a legend, side by side.
fn enters(legend: &str) -> Value {
    json!([
        {"x": 0, "y": 0, "row": "R3", "w": 1.5, "h": 2, "shape": "iso", "style": "mod", "legend": legend},
        {"x": 2, "y": 0, "row": "R2", "w": 2.25, "h": 2, "shape": "big-enter", "style": "mod", "legend": legend},
    ])
}

#[test]
fn a_legend_in_the_corner_that_an_l_leaves_out_is_not_on_the_cap() {
    let keyset = keyset(json!({"legends": {
        "Low": {"text": "Low", "at": "bl"},
        "High": {"text": "High", "at": "tl"},
        "Right": {"text": "Right", "at": "mr"},
        "Both": {"items": [{"text": "a", "at": "tr"}, {"text": "b", "at": "bl", "ink": "sub"}]},
    }}));
    let messages = |legend: &str| -> Vec<(String, String)> {
        let kit = kit("Base", &enters(legend));
        let files = [("keyset.json", keyset.clone()), ("kits/base.json", kit)];
        let problems = load(&files).err().into_iter().flatten();
        problems
            .inspect(|problem| assert_eq!(problem.code, "ink-overflow"))
            .map(|problem| (problem.path, problem.message))
            .collect()
    };
    // The ISO Enter lacks the corner at the front, the Big Enter the one at the back.
    for (legend, path, corner) in [
        ("Low", "keys[0].legend", "front (lower)"),
        ("Both", "keys[0].legend", "front (lower)"),
        ("High", "keys[1].legend", "back (upper)"),
    ] {
        let messages = messages(legend);
        let [(at, message)] = &messages[..] else {
            panic!("{legend}: {messages:?}");
        };
        assert_eq!(at, path, "{legend}");
        assert!(message.starts_with(&format!(
            "'{legend}' reaches off the printed top of cherry R"
        )));
        let end = format!(" mm into the corner that the L leaves out at the {corner} left");
        assert!(message.ends_with(&end), "{message}");
    }
    assert_eq!(messages("Right"), []);
}

/// The place of the standard Enter is the one for all words, so that a kit can call it something
/// else.
#[test]
fn words_are_on_l_shaped_caps_where_enter_is() {
    let left = |legend: &str| -> Vec<f64> {
        let files = [
            ("keyset.json", keyset(json!({}))),
            ("kits/base.json", kit("Base", &enters(legend))),
        ];
        let keyset = load(&files).unwrap_or_else(|problems| panic!("{legend}: {problems}"));
        let keys = keyset.keys().map(|(_, key)| {
            let art = key.form.draw(key.cap.top_rect().size(), &keyset.context);
            let ink = art.unwrap().bounds(InkChannel::Legend).unwrap();
            // Enter is a little below the middle on some caps, and other words a little above it.
            let middle = key.cap.top_rect().height() / 2.0;
            assert!((ink.center().y - middle).abs() < 1.5, "{legend}: {ink:?}");
            ink.x0
        });
        keys.collect()
    };
    let enter = left("Enter");
    for legend in [
        "text:Return",
        "text:Eingabe",
        "text:Two\nlines",
        "Backspace",
        "Shift",
        "Ctrl",
        "Tab",
        "Caps Lock",
        "Print Screen",
        "Scroll Lock",
        "Command",
        "F12",
    ] {
        let left = left(legend);
        for (left, enter) in left.iter().zip(&enter) {
            assert!((left - enter).abs() < 0.05, "{legend}: {left} and {enter}");
        }
    }
}

#[test]
fn a_folder_without_a_keyset_is_one_problem() {
    let folder = project(&[("kits/base.json", kit("Base", &json!([key(0.0, "A")])))]);
    let problems = Keyset::load(folder.path()).unwrap_err();
    assert_eq!(problems.diagnostics.len(), 1);
    assert_eq!(problems.diagnostics[0].code, "missing-file");
    assert_eq!(problems.diagnostics[0].file, "keyset.json");
}

#[test]
fn what_pictures_are_named_after_can_name_a_file() {
    let desk = json!({"layout": "example:hhkb-7u", "kits": ["base"]});
    let views = json!({
        "cameras": {"Front/Back": ["base"], "Close up (v1.2)": ["base"], "close UP (V1.2)": ["base"]},
        "placements": {"../../Desk": desk, "Schreibtisch Büro": desk, " ": desk},
    });
    let keys = json!([key(0.0, "A")]);
    is(
        &found_in(views, &keys),
        &[
            ("keyset.json", "cameras[\"Front/Back\"]", "bad-name"),
            ("keyset.json", "cameras[\"close UP (V1.2)\"]", "bad-name"),
            ("keyset.json", "placements[\" \"]", "bad-name"),
            ("keyset.json", "placements[\"../../Desk\"]", "bad-name"),
        ],
    );

    // A kit's name matters as long as its picture has it.
    let files = |more: Value| {
        [
            ("keyset.json", keyset(more)),
            ("kits/base.json", kit("Kana / JIS", &keys)),
        ]
    };
    let own = json!({"cameras": {"Kana": ["base"]}});
    assert!(load(&files(own)).is_ok());
    is(
        &found(&files(json!({}))),
        &[("kits/base.json", "name", "bad-name")],
    );
}

#[test]
fn colourways_resolve_palette_styles_backdrop_novelties_and_fills() {
    let wave = svg(
        "sub",
        r#"data-colour="Rust"><rect x="1" y="1" width="2" height="2"/>"#,
    );
    let keys = json!([
        key(0.0, "A"),
        key_with("Tab", json!({"x": 1, "style": "mod"})),
        key_with("Esc", json!({"x": 2, "art": "wave"})),
    ]);
    let more = json!({
        "backdrop": "Slate",
        "placements": {
            "desk": {"layout": "example:hhkb-7u", "kits": ["base"], "fill": "mod"},
        },
        "colourways": {
            "night": {
                "palette": {
                    "Charcoal": "#2B3038",
                    "Midnight": "#1D2127",
                    "Cream": "#E6E1D6",
                    "Amber": {"hex": "#E8963A", "finish": "metallic"},
                },
                "styles": {
                    "alpha": {"cap": "Charcoal", "legend": "Cream"},
                    "mod": {"cap": "Midnight", "legend": "Amber"},
                },
                "backdrop": "#14171B",
            },
            "rust": {
                "palette": {
                    "Rust": "#A83B24",
                    "Slate": "#22262B",
                },
            },
        },
    });
    let keyset = load(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", &keys)),
        ("novelties/wave.svg", wave),
    ])
    .unwrap();

    assert_eq!(keyset.colourway_names(), ["default", "night", "rust"]);

    // `default` borrows the keyset without cloning.
    let base = keyset.with_colourway("default").unwrap();
    assert!(matches!(base, std::borrow::Cow::Borrowed(_)));

    // `night` replaces styles, backdrop, and placement fill; omitted `sub` on `mod` follows `legend`.
    let night = keyset.with_colourway("night").unwrap();
    assert_eq!(night.backdrop.hex.to_string(), "#14171B");
    assert_eq!(night.backdrop.name, None);
    let night_keys = &night.kits[0].keys;
    assert_eq!(night_keys[0].style.cap.hex.to_string(), "#2B3038");
    assert_eq!(
        night_keys[0].style.inks.legend.colour.hex.to_string(),
        "#E6E1D6"
    );
    assert_eq!(night_keys[1].style.cap.hex.to_string(), "#1D2127");
    assert_eq!(
        night_keys[1].style.inks.legend.colour.finish,
        Finish::Metallic
    );
    // `mod` in `night` omitted `sub`, so it defaults to `legend` (Amber) instead of leaking `Chalk`.
    assert_eq!(
        night_keys[1].style.inks.sub.colour.name.as_deref(),
        Some("Amber")
    );
    assert_eq!(night_keys[1].style.inks.sub.process, InkProcess::Doubleshot);
    // Placement fill picks up `night`'s `mod` style.
    assert_eq!(
        night.placements[0]
            .fill
            .as_ref()
            .unwrap()
            .cap
            .hex
            .to_string(),
        "#1D2127"
    );

    // `rust` overrides `Rust` (to solid) and `Slate`, which `backdrop` and `wave`'s `data-colour` follow.
    let rust = keyset.with_colourway("rust").unwrap();
    assert_eq!(rust.backdrop.hex.to_string(), "#22262B");
    assert_eq!(rust.backdrop.name.as_deref(), Some("Slate"));
    let rust_keys = &rust.kits[0].keys;
    assert_eq!(rust_keys[1].style.cap.hex.to_string(), "#22262B");
    assert_eq!(
        rust_keys[1].style.inks.legend.colour.hex.to_string(),
        "#A83B24"
    );
    assert_eq!(rust_keys[1].style.inks.legend.colour.finish, Finish::Solid);
    // Novelty `wave` bound `data-colour="Rust"` -> follows `#A83B24`.
    assert_eq!(rust_keys[2].inks().sub.colour.hex.to_string(), "#A83B24");

    // Unknown colourway gives a diagnostic with a typo hint.
    let err = keyset.with_colourway("nigt").unwrap_err();
    assert_eq!(err.code, "unknown-colourway");
    assert!(
        err.message.contains("did you mean 'night'?"),
        "{}",
        err.message
    );
}

#[test]
fn colourway_problems_are_all_reported_at_once() {
    let keys = json!([key(0.0, "A")]);
    let more = json!({
        "colourways": {
            "default": {"palette": {"Chalk": "#FFFFFF"}},
            "Night": {"palette": {"Chalk": "#222222"}},
            "night": {"palette": {"Chalk": "#111111"}},
            "bad/name": {"palette": {"Chalk": "#333333"}},
            "typos": {
                "palette": {
                    "#Bad": "#123456",
                    "Chlk": "#DDDDDD",
                    "Pine": "#354F3E",
                },
                "styles": {
                    "alhpa": {"cap": "Pine", "legend": "Nope"},
                    "mod": {"cap": "Slat", "legend": "Chalk"},
                },
                "backdrop": "Missing",
            },
            "broken_hex": {
                "palette": {"Chalk": "#12"},
            },
        },
    });
    is(
        &found_in(more, &keys),
        &[
            (
                "keyset.json",
                "colourways.broken_hex.palette.Chalk",
                "invalid-value",
            ),
            ("keyset.json", "colourways[\"bad/name\"]", "bad-name"),
            ("keyset.json", "colourways.default", "bad-name"),
            ("keyset.json", "colourways.night", "bad-name"),
            (
                "keyset.json",
                "colourways.typos.palette[\"#Bad\"]",
                "bad-colour-name",
            ),
            (
                "keyset.json",
                "colourways.typos.palette.Chlk",
                "unused-colour",
            ),
            (
                "keyset.json",
                "colourways.typos.styles.alhpa",
                "unknown-style",
            ),
            (
                "keyset.json",
                "colourways.typos.styles.alhpa.legend",
                "unknown-colour",
            ),
            (
                "keyset.json",
                "colourways.typos.styles.mod.cap",
                "unknown-colour",
            ),
            ("keyset.json", "colourways.typos.backdrop", "unknown-colour"),
        ],
    );
}

#[test]
fn a_colourway_has_all_of_its_problems_beside_those_of_the_base_styles() {
    let more = json!({
        "styles": {
            "alpha": {"cap": "Chalk", "legend": "Slate", "shine": 1},
            "mod": {"cap": "Slate", "legend": "Chalk"},
        },
        "colourways": {
            "night": {"styles": {"alpha": {"cap": "Nope", "legend": "Slate"}}},
        },
    });
    is(
        &found_in(more, &json!([key(0.0, "A")])),
        &[
            ("keyset.json", "styles.alpha.shine", "unknown-field"),
            (
                "keyset.json",
                "colourways.night.styles.alpha.cap",
                "unknown-colour",
            ),
        ],
    );
}

#[test]
fn a_new_colour_that_a_colourway_does_not_use_is_said_to_be_unused() {
    let of_palette = |palette: Value| {
        let more = json!({"colourways": {"night": {"palette": palette}}});
        message(&[
            ("keyset.json", keyset(more)),
            ("kits/base.json", kit("Base", &json!([key(0.0, "A")]))),
        ])
    };
    assert_eq!(
        of_palette(json!({"Chlk": "#222222"})),
        "nothing uses the colour 'Chlk': did you mean 'Chalk'?"
    );
    assert_eq!(
        of_palette(json!({"Midnight": "#222222"})),
        "nothing uses the colour 'Midnight': it is not in the keyset's palette, nor in this \
         colourway's styles or backdrop"
    );
}

#[test]
fn default_brings_a_keyset_back_from_another_colourway() {
    let wave = svg(
        "sub",
        r#"data-colour="Rust"><rect x="1" y="1" width="2" height="2"/>"#,
    );
    let keys = json!([
        key(0.0, "A"),
        key_with("Tab", json!({"x": 1, "style": "mod"})),
        key_with("Esc", json!({"x": 2, "art": "wave"})),
    ]);
    let more = json!({
        "backdrop": "Slate",
        "styles": {
            "alpha": {"cap": "Chalk", "legend": "Slate", "process": {"sub": "doubleshot"}},
            "mod": {"cap": "Slate", "legend": "Rust", "sub": "Chalk"},
        },
        "placements": {
            "desk": {"layout": "example:hhkb-7u", "kits": ["base"], "fill": "mod"},
        },
        "colourways": {
            "night": {
                "palette": {"Chalk": "#2B3038", "Slate": "#E6E1D6", "Rust": "#E8963A"},
                "styles": {"alpha": {"cap": "Chalk", "legend": "Slate"}},
                "backdrop": "#14171B",
            },
            "rust": {"palette": {"Rust": "#A83B24"}},
        },
    });
    let keyset = load(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", &keys)),
        ("novelties/wave.svg", wave),
    ])
    .unwrap();
    let colours = |keyset: &Keyset| {
        let keys = keyset.keys();
        let keys: Vec<_> = keys
            .map(|(_, key)| (key.style.clone(), key.inks().clone()))
            .collect();
        let palette: Vec<_> = keyset.palette.iter().map(|(_, c)| c.hex).collect();
        let (styles, backdrop) = (keyset.styles.clone(), keyset.backdrop.clone());
        let placements = keyset.placements.clone();
        (keys, palette, styles, backdrop, placements)
    };
    let night = keyset.with_colourway("night").unwrap();
    assert_ne!(colours(&night), colours(&keyset));
    // Whichever way it went.
    let rust = night.with_colourway("rust").unwrap();
    assert_eq!(
        colours(&rust),
        colours(&keyset.with_colourway("rust").unwrap())
    );
    for elsewhere in [&night, &rust] {
        let back = elsewhere.with_colourway("default").unwrap();
        assert_eq!(colours(&back), colours(&keyset));
        let again = back.with_colourway("default").unwrap();
        assert!(matches!(again, std::borrow::Cow::Borrowed(_)));
    }
}

#[test]
fn a_keyboard_can_have_several_cameras() {
    let desk = |camera: Value| json!({"layout": "example:hhkb-7u", "kits": ["base"], "fill": "mod", "camera": camera});
    let with = |placements: Value| {
        let keys = json!([key(0.0, "A")]);
        [
            ("keyset.json", keyset(json!({"placements": placements}))),
            ("kits/base.json", kit("Base", &keys)),
        ]
    };
    let one = load(&with(json!({"desk": desk(json!(["front"]))}))).unwrap();
    assert_eq!(one.placements[0].camera, KeyboardCamera::Front.into());
    let several = load(&with(
        json!({"desk": desk(json!(["front", "left"])), "other": desk(json!("high"))}),
    ))
    .unwrap();
    let pictures = |n: usize| -> Vec<String> {
        let placement = &several.placements[n];
        placement.camera.pictures_of(&placement.name).collect()
    };
    assert_eq!(pictures(0), ["desk_front", "desk_left"]);
    assert_eq!(pictures(1), ["other"]);

    for (camera, path) in [
        (json!([]), "placements.desk.camera"),
        (json!(["front", "front"]), "placements.desk.camera"),
        (json!(["front", "back"]), "placements.desk.camera[1]"),
        (json!("back"), "placements.desk.camera"),
    ] {
        let found = found(&with(json!({"desk": desk(camera)})));
        is(&found, &[("keyset.json", path, "invalid-value")]);
    }
    // Two pictures cannot have one name.
    let both = json!({"desk": desk(json!(["front", "left"])), "desk_Left": desk(json!("right"))});
    is(
        &found(&with(both)),
        &[("keyset.json", "placements.desk_Left", "bad-name")],
    );
}

/// A file says no more than it has to.
#[test]
fn a_colour_can_name_its_swatch() {
    let palette = |colour: Value| -> Value {
        let files = [
            (
                "keyset.json",
                keyset(
                    json!({"palette": {"Chalk": colour, "Slate": "#333A40", "Rust": "#B5522E"}}),
                ),
            ),
            ("kits/base.json", kit("Base", &json!([key(0.0, "A")]))),
        ];
        let folder = project(&files);
        let keyset = Keyset::load(folder.path()).unwrap();
        serde_json::to_value(keyset.palette.get("Chalk").unwrap()).unwrap()
    };
    for written in [
        json!("#EEEEEE"),
        json!({"hex": "#EEEEEE", "finish": "metallic"}),
        json!({"hex": "#EEEEEE", "ref": "RAL 9001"}),
        json!({"hex": "#EEEEEE", "finish": "metallic", "ref": "RAL 9006"}),
    ] {
        assert_eq!(palette(written.clone()), written);
    }
    assert_eq!(
        palette(json!({"hex": "#EEEEEE", "finish": "solid"})),
        json!("#EEEEEE")
    );

    let colours = json!({
        "Chalk": {"hex": "#EEEEEE", "ref": " "}, "Slate": "#333A40", "Rust": "#B5522E",
    });
    let files = [
        ("keyset.json", keyset(json!({"palette": colours}))),
        ("kits/base.json", kit("Base", &json!([key(0.0, "A")]))),
    ];
    is(
        &found(&files),
        &[("keyset.json", "palette.Chalk.ref", "invalid-value")],
    );
}
