//! Projects for tests, written to a folder of their own.

use std::fs;

use serde_json::{Value, json};
use tempfile::TempDir;

/// A project of these files.
pub fn project(files: &[(&str, String)]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (file, text) in files {
        let file = folder.path().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    folder
}

/// A keyset with one kit, `base`, and `more` fields.
pub fn keyset(more: Value) -> String {
    let mut keyset = json!({
        "schema_version": 1,
        "name": "Test",
        "palette": {"Chalk": "#EEEEEE", "Slate": "#333A40", "Rust": {"hex": "#B5522E", "finish": "metallic"}},
        "styles": {
            "alpha": {"cap": "Chalk", "legend": "Slate"},
            "mod": {"cap": "Slate", "legend": "Rust", "sub": "Chalk"},
        },
        "kits": [{"kit": "base", "at": [0, 0]}],
    });
    let Value::Object(more) = more else {
        panic!("fields")
    };
    keyset.as_object_mut().unwrap().extend(more);
    keyset.to_string()
}

pub fn kit(name: &str, keys: &Value) -> String {
    json!({"schema_version": 1, "name": name, "keys": keys}).to_string()
}

pub fn key(x: f64, legend: &str) -> Value {
    json!({"x": x, "y": 0, "row": "R3", "style": "alpha", "legend": legend})
}

/// A key at x = 0 with some fields changed.
pub fn key_with(legend: &str, more: Value) -> Value {
    let mut key = key(0.0, legend);
    let Value::Object(more) = more else {
        panic!("fields")
    };
    key.as_object_mut().unwrap().extend(more);
    key
}

pub fn svg(ink: &str, body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="4mm" height="4mm" viewBox="0 0 4 4">
        <g id="{ink}" {body}</g></svg>"#
    )
}

/// A project with something wrong in every file.
pub fn broken() -> Vec<(&'static str, String)> {
    let keyset = keyset(json!({
        "palette": {"Chalk": "#EEEEEE", "Slate": "#333A40", "#Rust": "#B5522E", "Fog": "#12"},
        "styles": {
            "alpha": {"cap": "Chalk", "legend": "Slate"},
            "mod": {"cap": "Slat", "legend": "Chalk"},
            "foggy": {"cap": "Fog", "legend": "Chalk"},
        },
        "fonts": {"default": "Fusio Sans", "scripts": {"hangul": "Nope"}},
        "glyphs": {"Q": {"file": "../elsewhere/q.svg"}},
        "legends": {
            "Hyper": {"base": "Supr", "add": [{"text": "x"}]},
            "Logo": {"icon": "logo"},
            "Snowman": {"text": "\u{2603}"},
        },
        "kits": [
            {"kit": "base", "at": [0, 0]},
            {"kit": "extra", "at": [3.5, 0]},
            {"kit": "bsae", "at": [0, 9]},
            {"kit": "../base", "at": [0, 9]},
        ],
        "backdrop": "Chak",
        "cameras": {"All": ["base", "extras"], "None": []},
        "placements": {"desk": {
            "layout": "/boards/mine.json", "kits": ["base", "base"], "fill": "accnt",
            "swap": {"Entr": "base"},
        }},
        "margins": 2,
    }));
    let base = kit(
        "Base",
        &json!([
            key(0.0, "A"),
            key_with("S", json!({"x": 0.5})),
            key_with("D", json!({"x": 2, "style": "alhpa"})),
            key_with("F", json!({"x": 3, "style": "foggy"})),
            key_with("Entre", json!({"x": 4})),
            key_with(
                "Enter",
                json!({"x": 5, "row": "R2", "w": 1.5, "h": 2, "shape": "iso"})
            ),
            key_with("Tab", json!({"x": 7, "w": 0.5})),
            key_with(
                "Caps Lock",
                json!({"x": 17, "w": 1.75, "shape": "stepped", "homing": "bar"})
            ),
            key_with("Delete", json!({"x": 19, "shape": "releg"})),
            key_with("Snowman", json!({"x": 20})),
            key_with("Logo", json!({"x": 21})),
            key_with("Hyper", json!({"x": 22})),
            key_with("A", json!({"x": 23, "form": "icon"})),
            key_with("Esc", json!({"x": 24, "art": "wav"})),
            key_with("Esc", json!({"x": 25, "art": "wave"})),
            key_with("Esc", json!({"x": 26, "art": "huge"})),
            key_with("Q", json!({"x": 27})),
        ]),
    );
    let extra = json!({
        "schema_version": 1, "name": "Base", "legends": {"small_kana": true},
        "keys": [key(0.0, "1"), {"x": 1, "y": 0, "row": "R9", "style": "alpha", "legend": "2"},
            key_with("3", json!({"x": 2, "style": "accent"}))],
    });
    let wave = r#"data-colour="Chlk"><rect x="1" y="1" width="2" height="2"/>"#;
    let huge = r##"fill="#112233"><rect x="-9" y="1" width="30" height="2"/>"##;
    vec![
        ("keyset.json", keyset),
        ("kits/base.json", base),
        ("kits/extra.json", extra.to_string()),
        ("icons/logo.svg", "<svg".to_owned()),
        ("novelties/wave.svg", svg("legend", wave)),
        ("novelties/huge.svg", svg("legend", huge)),
    ]
}

/// What is wrong with it, as `(file, path, code)`.
pub const PROBLEMS: &[(&str, &str, &str)] = &[
    ("keyset.json", "margins", "unknown-field"),
    ("keyset.json", "palette.Fog", "invalid-value"),
    ("keyset.json", "palette[\"#Rust\"]", "bad-colour-name"),
    ("keyset.json", "styles.mod.cap", "unknown-colour"),
    ("keyset.json", "glyphs.Q.file", "path-outside-project"),
    ("keyset.json", "fonts.scripts.hangul", "unknown-font"),
    ("keyset.json", "legends.Hyper.base", "unknown-base"),
    ("keyset.json", "legends.Snowman", "missing-glyph"),
    ("keyset.json", "kits[2].kit", "missing-file"),
    ("keyset.json", "kits[3].kit", "bad-kit-name"),
    ("keyset.json", "kits[1].at", "overlapping-kits"),
    ("keyset.json", "backdrop", "unknown-colour"),
    ("keyset.json", "cameras.All[1]", "unknown-kit"),
    ("keyset.json", "cameras.None", "empty-list"),
    (
        "keyset.json",
        "placements.desk.layout",
        "path-outside-project",
    ),
    ("keyset.json", "placements.desk.kits[1]", "duplicate-kit"),
    ("keyset.json", "placements.desk.fill", "unknown-style"),
    ("keyset.json", "placements.desk.swap.Entr", "unknown-legend"),
    ("icons/logo.svg", "", "bad-svg"),
    ("kits/base.json", "keys[2].style", "unknown-style"),
    ("kits/base.json", "keys[4].legend", "unknown-legend"),
    ("kits/base.json", "keys[5].row", "wrong-cap-row"),
    ("kits/base.json", "keys[6]", "cap-size-not-allowed"),
    ("kits/base.json", "keys[7].homing", "homing-not-allowed"),
    ("kits/base.json", "keys[8].legend", "ink-overflow"),
    ("kits/base.json", "keys[12].form", "no-icon-form"),
    ("kits/base.json", "keys[13].art", "missing-file"),
    ("kits/base.json", "keys[1]", "overlapping-keys"),
    (
        "novelties/wave.svg",
        "legend/@data-colour",
        "unknown-colour",
    ),
    ("novelties/huge.svg", "legend", "ink-overflow"),
    ("kits/extra.json", "keys[1].row", "invalid-value"),
    (
        "kits/extra.json",
        "legends.small_kana",
        "small-kana-without-kana",
    ),
    ("kits/extra.json", "keys[2].style", "unknown-style"),
    ("kits/extra.json", "name", "duplicate-name"),
];
