//! A keyset's own icons, glyphs and fonts: how they print on a cap's top, and what is wrong with
//! the ones that cannot.

use std::fs;
use std::path::Path;

use fusio_core::ValidationError;
use fusio_core::colour::HexColour;
use fusio_core::profile::ProfileId;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{KeysetFile, LegendOptions};
use fusio_core::surface::icons::BuiltinIcon;
use fusio_core::surface::legends::Script;
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::legends::model::{Content, Form, IconItem, Item, Text};
use fusio_core::surface::legends::shape::LegendArt;
use fusio_core::surface::legends::standard::{standard, usual_face, usual_script_face};
use fusio_core::surface::{Anchor, InkChannel};
use kurbo::{Rect, Size};
use serde_json::{Value, json};

/// Load a keyset with these fields and files.
fn load(fields: &Value, files: &[(&str, &str)]) -> Result<LegendContext, ValidationError> {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    load_from(folder.path(), fields)
}

fn load_from(folder: &Path, fields: &Value) -> Result<LegendContext, ValidationError> {
    let mut keyset = json!({
        "schema_version": 1, "name": "Test", "palette": {}, "styles": {}, "kits": [],
    });
    let own = fields.as_object().unwrap().clone();
    keyset.as_object_mut().unwrap().extend(own);
    let keyset: KeysetFile = serde_json::from_value(keyset).unwrap();
    LegendContext::load(folder, "keyset.json", &keyset)
}

/// The problems of such a keyset, as `file: path [code]`.
fn problems(fields: &Value, files: &[(&str, &str)]) -> Vec<String> {
    let problems = load(fields, files).unwrap_err();
    let line = |d: fusio_core::Diagnostic| format!("{}: {} [{}]", d.file, d.path, d.code);
    problems.into_iter().map(line).collect()
}

/// The printed top of a 1u cap.
fn top() -> Size {
    "cherry R2 1u".parse::<CapSpec>().unwrap().top_rect().size()
}

fn draw(item: Item, context: &LegendContext) -> LegendArt {
    Form::from(item).draw(top(), context).unwrap()
}

fn assert_box(ink: Option<Rect>, golden: [f64; 4]) {
    let ink = ink.expect("nothing is printed");
    let edges = [ink.x0, ink.y0, ink.x1, ink.y1];
    let off = edges.iter().zip(golden).map(|(a, b)| (a - b).abs());
    assert!(
        off.fold(0.0, f64::max) < 1e-3,
        "{edges:?} is not {golden:?}"
    );
}

fn svg(size: &str, view_box: &str, body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {size} viewBox="{view_box}">{body}</svg>"#)
}

const MM: &str = r#"width="6mm" height="4mm""#;

/// Ink from (1, 0.5) to (5, 3.5) mm: a square, a stroked line and a half covered ring.
fn logo() -> String {
    svg(
        MM,
        "0 0 60 40",
        r##"<title>A logo</title>
        <rect x="10" y="5" width="20" height="30" fill="#f00"/>
        <g transform="translate(30 0)"><path d="M0 10h18" stroke="blue" stroke-width="4"
            stroke-linecap="round"/></g>
        <path d="M30 20h20v15h-20zM35 25h10v5h-10z" fill-rule="evenodd" opacity="0.5"/>"##,
    )
}

#[test]
fn icon_files_and_inline_icons_print_as_built_in_ones_do() {
    let fields = json!({"icons": {
        // The view box prints 5 mm tall; its ink is the middle 2 x 3 mm.
        "bar": {"path": "M4 1h2v3h-2z", "view_box": [0, 0, 10, 5], "height_mm": 5},
    }});
    let context = load(&fields, &[("icons/logo.svg", &logo())]).unwrap();
    let Size { width, height } = top();

    let item = |name: &str, scale| Item::new(IconItem::new(name, scale)).inset(1.0, 0.5);
    let art = draw(
        item("logo", 0.5)
            .at(Anchor::BottomRight)
            .ink(InkChannel::Sub),
        &context,
    );
    assert_eq!(art.bounds(InkChannel::Legend), None);
    // 4 x 3 mm of ink at half its size, hung by the ink.
    let (right, bottom) = (width - 1.0, height - 0.5);
    assert_box(
        art.bounds(InkChannel::Sub),
        [right - 2.0, bottom - 1.5, right, bottom],
    );
    let shapes = art.svg(InkChannel::Sub, HexColour::new(0, 0x80, 0xFF));
    assert_eq!(shapes.matches(r##"fill="#0080FF""##).count(), 3, "{shapes}");
    assert!(shapes.contains(r#"fill-rule="evenodd" fill-opacity="0.500""#));

    let art = draw(item("bar", 1.0), &context);
    assert_box(art.bounds(InkChannel::Legend), [1.0, 0.5, 3.0, 3.5]);
}

/// A diamond in place of A: capital height, 3/4 as wide with a tenth of that free on each side.
fn diamond() -> Value {
    json!({"path": "M40 0 L70 50 L40 100 L10 50 Z", "view_box": [0, 0, 80, 100]})
}

#[test]
fn a_character_s_own_shape_is_set_in_a_line_like_a_glyph() {
    let context = load(&json!({"glyphs": {"A": diamond()}}), &[]).unwrap();
    let plain = LegendContext::default();
    let face = context.face(None).unwrap();
    let size = face.type_size(5.0);
    let text = |text: &str| Item::new(Text::new(text, size)).inset(1.0, 2.0);

    // As tall as a capital, hung by its own ink.
    let art = draw(text("A"), &context);
    assert_box(art.bounds(InkChannel::Legend), [1.0, 2.0, 4.0, 7.0]);
    let art = draw(text("A").at(Anchor::TopRight), &context);
    let right = top().width - 1.0;
    assert_box(
        art.bounds(InkChannel::Legend),
        [right - 3.0, 2.0, right, 7.0],
    );

    // Its cell, 4 mm wide, and the letter spacing move what comes after it.
    let line = |text, spacing| {
        context
            .line(&face, text, size, spacing)
            .unwrap()
            .ink
            .unwrap()
    };
    let h = line("H", 0.0);
    let after = line("AH", 0.25);
    assert!((after.x0 - 0.5).abs() < 1e-9, "{after:?}");
    assert!((after.x1 - (4.25 + h.x1)).abs() < 1e-9, "{after:?}");

    // Other characters are the font's still, and other keysets' A is too.
    assert_eq!(draw(text("B"), &context), draw(text("B"), &plain));
    assert_ne!(draw(text("A"), &context), draw(text("A"), &plain));
}

#[test]
fn a_shape_from_a_file_can_give_a_font_a_character_it_lacks() {
    let power = svg("", "0 0 10 10", r#"<circle cx="5" cy="5" r="5"/>"#);
    let fields = json!({"glyphs": {"⏻": {"file": "icons/power.svg"}}});
    let context = load(&fields, &[("icons/power.svg", &power)]).unwrap();
    let size = context.face(None).unwrap().type_size(3.0);
    let item = Item::new(Text::new("⏻", size)).at(Anchor::Middle);
    let middle = top().to_rect().center();
    let art = draw(item.clone(), &context);
    assert_box(
        art.bounds(InkChannel::Legend),
        [
            middle.x - 1.5,
            middle.y - 1.5,
            middle.x + 1.5,
            middle.y + 1.5,
        ],
    );

    let form = Form::from(item);
    let error = form.draw(top(), &LegendContext::default()).unwrap_err();
    assert_eq!(error.code(), "missing-glyph");
    assert!(error.to_string().contains("U+23FB"), "{error}");
}

#[test]
fn a_built_in_icon_s_own_shape_is_as_tall_as_the_icon() {
    let context = load(&json!({"glyphs": {"shift": diamond()}}), &[]).unwrap();
    let height = BuiltinIcon::Shift.icon().size.height;
    let art = draw(Item::new(BuiltinIcon::Shift).inset(1.0, 1.0), &context);
    assert_box(
        art.bounds(InkChannel::Legend),
        [1.0, 1.0, 1.0 + 0.6 * height, 1.0 + height],
    );
    assert_eq!(
        draw(Item::new(BuiltinIcon::Caps), &context),
        draw(Item::new(BuiltinIcon::Caps), &LegendContext::default())
    );
}

#[test]
fn every_problem_with_icons_and_glyphs_is_reported() {
    let path = json!({"path": "M0 0h1v1z", "view_box": [0, 0, 1, 1], "height_mm": 3});
    let with_path = |data: &str| json!({"path": data, "view_box": [0, 0, 1, 1], "height_mm": 3});
    let glyph = |data: &str| json!({"path": data, "view_box": [0, 0, 1, 1]});
    let fields = json!({
        "icons": {
            "shift": path, "-x": path, "twice": path,
            "cut short": with_path("M0 0 L1"),
            "blank": with_path("M0 0 L1 1 Z"),
        },
        "glyphs": {
            "Hi": glyph("M0 0h1v1z"), "x": glyph("0 0 L1 1"), "y": {"file": "icons/none.svg"},
            "z": {"file": "icons/z.svg"},
        },
    });
    let body = r#"<path d="M0 0h9v9z"/>"#;
    let files = [
        ("icons/a-words.svg", svg(MM, "0 0 6 4", "<text>Hi</text>")),
        (
            "icons/b-pixels.svg",
            svg(r#"width="60" height="40""#, "0 0 6 4", body),
        ),
        ("icons/c-broken.svg", "<svg".to_owned()),
        (
            "icons/d-path.svg",
            svg(MM, "0 0 6 4", r#"<path d="M0 0h9;v9z"/>"#),
        ),
        (
            "icons/e-clip.svg",
            svg(
                MM,
                "0 0 6 4",
                r#"<clipPath id="c"><rect width="1" height="1"/></clipPath>
            <g clip-path="url(#c)"><rect width="5" height="4"/></g>"#,
            ),
        ),
        ("icons/enter.svg", svg(MM, "0 0 6 4", body)),
        ("icons/f-empty.svg", svg(MM, "0 0 6 4", "")),
        (
            "icons/g-fade.svg",
            svg(
                MM,
                "0 0 6 4",
                r#"<linearGradient id="g"><stop stop-color="red"/><stop offset="1"/></linearGradient>
            <rect width="5" height="4" fill="url(#g)"/>"#,
            ),
        ),
        ("icons/twice.svg", svg(MM, "0 0 6 4", body)),
        (
            "icons/z.svg",
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{body}</svg>"#),
        ),
    ];
    let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
    assert_eq!(
        problems(&fields, &files),
        [
            r#"keyset.json: icons["-x"] [bad-icon-name]"#,
            "keyset.json: icons.blank.path [empty-drawing]",
            r#"keyset.json: icons["cut short"].path [bad-path]"#,
            "keyset.json: icons.shift [reserved-icon-name]",
            "icons/a-words.svg:  [icon-has-text]",
            "icons/b-pixels.svg:  [bad-icon-size]",
            "icons/c-broken.svg:  [bad-svg]",
            "icons/d-path.svg:  [bad-path]",
            "icons/e-clip.svg:  [unsupported-svg]",
            "icons/enter.svg:  [reserved-icon-name]",
            "icons/f-empty.svg:  [empty-drawing]",
            "icons/g-fade.svg:  [unsupported-svg]",
            "icons/twice.svg:  [duplicate-icon]",
            "keyset.json: glyphs.Hi [unknown-glyph]",
            "keyset.json: glyphs.x.path [bad-path]",
            "keyset.json: glyphs.y.file [missing-file]",
            "icons/z.svg:  [missing-view-box]",
        ]
    );
}

#[test]
fn fonts_of_the_keyset_s_own_are_legends_faces() {
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/Jost/Jost[wght].ttf"
    );
    let fields = json!({"fonts": {
        "faces": {"Mine": {"file": font, "weight": 700}},
        "default": "Mine",
        "scripts": {"greek": "Mine"},
    }});
    let context = load(&fields, &[]).unwrap();
    let face = context.face(None).unwrap();
    assert_eq!((face.family(), face.weight()), ("Mine", Some(700)));

    let fields = json!({"fonts": {
        "faces": {
            "Heavy": {"file": font, "weight": 1000}, "Jost": {"file": font},
            "None": {"file": "none.ttf"}, "Text": {"file": "text.ttf"},
        },
        "default": "Serif",
        // The face that is there but unreadable is not reported again.
        "scripts": {"greek": "Sans", "hangul": "Text"},
    }});
    assert_eq!(
        problems(&fields, &[("text.ttf", "not a font")]),
        [
            "keyset.json: fonts.faces.Heavy.weight [font-weight-out-of-range]",
            "keyset.json: fonts.faces.Jost [duplicate-font]",
            "keyset.json: fonts.faces.None.file [missing-file]",
            "keyset.json: fonts.faces.Text.file [unreadable-font]",
            "keyset.json: fonts.default [unknown-font]",
            "keyset.json: fonts.scripts.greek [unknown-font]",
        ]
    );
}

/// The faces that the letters of Q's sublegend are set in, for caps of a profile.
fn faces_of_sub(context: &LegendContext, profile: ProfileId, script: Script) -> Vec<String> {
    let options = LegendOptions {
        script: Some(script),
        ..LegendOptions::default()
    };
    let set = standard(&options, profile, context, "").unwrap();
    let items = set["Q"].forms().next().unwrap().items.iter();
    let subs = items.filter(|item| item.ink == InkChannel::Sub);
    let faces = subs.map(|item| {
        let face = match &item.content {
            Content::Text(text) => &text.face,
            Content::CondensedGlyph(glyph) => &glyph.face,
            other => panic!("{other:?}"),
        };
        context.face(face.as_ref()).unwrap().family().to_owned()
    });
    faces.collect()
}

#[test]
fn every_script_has_its_face_and_takes_another() {
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/NotoSansJP/NotoSansJP[wght].ttf"
    );
    for &profile in ProfileId::ALL {
        for &script in Script::ALL {
            let latin = usual_face(profile).family;
            let bundled = usual_script_face(profile, script);
            let expected = bundled.map_or(latin.to_string(), |font| font.to_string());
            let keyset = json!({ "profile": profile });
            let faces = faces_of_sub(&load(&keyset, &[]).unwrap(), profile, script);
            assert!(
                !faces.is_empty() && faces.iter().all(|face| *face == expected),
                "{faces:?}"
            );

            let own = json!({"profile": profile, "fonts": {
                "faces": {"Mine": {"file": font}}, "scripts": {script.as_str(): "Mine"},
            }});
            let faces = faces_of_sub(&load(&own, &[]).unwrap(), profile, script);
            assert!(
                faces.iter().all(|face| face == "Mine"),
                "{profile} {script}: {faces:?}"
            );
        }
    }
}

/// The atlas draws legends on many threads from one context.
#[test]
fn a_context_is_shared_between_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<LegendContext>();
    shared::<LegendArt>();
}
