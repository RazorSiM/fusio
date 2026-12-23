//! Reading reports every problem at its place; writing is compact and stable.

use fusio_core::ValidationError;
use fusio_core::schema::{self, KeysetFile, KitFile, LayoutFile};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// The problems of a text as (path, code) pairs.
fn problems<T: DeserializeOwned>(text: &str) -> Vec<(String, String)> {
    let mut found = ValidationError::new();
    let value = schema::read::<T>(text, "kits/base.json", &mut found);
    assert_eq!(value.is_none(), !found.is_empty());
    found
        .into_iter()
        .map(|d| {
            assert_eq!(d.file, "kits/base.json");
            (d.path, d.code.into_owned())
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|&(path, code)| (path.to_owned(), code.to_owned()))
        .collect()
}

#[test]
fn not_json_wrong_version_and_wrong_shape_are_told_apart() {
    assert_eq!(
        problems::<KitFile>("{\"name\": "),
        pairs(&[("", "not-json")])
    );
    // Another version is another format: its shape is not worth a word.
    assert_eq!(
        problems::<KitFile>(r#"{"schema_version": 2, "colour": 1}"#),
        pairs(&[("schema_version", "unsupported-version")])
    );
    assert_eq!(problems::<KitFile>("[]"), pairs(&[("", "invalid-value")]));
    assert_eq!(
        problems::<KitFile>(r#"{"name": "Base", "keys": []}"#),
        pairs(&[("", "missing-field")])
    );
}

#[test]
fn every_bad_key_is_reported_at_its_own_place() {
    let key = |row: &str| json!({"x": 0, "y": 0, "row": row, "style": "alpha", "legend": "A"});
    let mut keys: Vec<Value> = (0..12).map(|_| key("R1")).collect();
    keys[2]["row"] = "R9".into();
    keys[3]["styel"] = "alpha".into();
    keys[7]["art"] = json!({"name": "wave", "offset": [1, "2"]});
    keys[11] = json!({"x": 0, "y": 0, "row": "R1", "legend": "A"});
    let kit = json!({"schema_version": 1, "name": "Base", "profile": "flat", "keys": keys});
    assert_eq!(
        problems::<KitFile>(&kit.to_string()),
        pairs(&[
            ("keys[2].row", "invalid-value"),
            ("keys[3].styel", "unknown-field"),
            ("keys[7].art.offset[1]", "invalid-value"),
            ("keys[11]", "missing-field"),
            ("profile", "invalid-value"),
        ])
    );
}

#[test]
fn a_bad_part_hides_no_other_and_blames_none() {
    let keyset = json!({
        "schema_version": 1,
        "palette": {"Sand": "beige", "Coal": "#30343A"},
        "styles": {"alpha": {"cap": "Sand"}, "mod": {"cap": "Coal", "legend": 3}},
        "fonts": {"faces": {"Mine": {}}, "default": 4},
        "kits": "base",
        "size": [4000, "3000"],
        "colour": "red",
    });
    let mut found = problems::<KeysetFile>(&keyset.to_string());
    found.sort();
    assert_eq!(
        found,
        pairs(&[
            // The name is missing; the kits are not: they are wrong.
            ("", "missing-field"),
            ("colour", "unknown-field"),
            ("fonts.default", "invalid-value"),
            ("fonts.faces.Mine", "missing-field"),
            ("kits", "invalid-value"),
            ("palette.Sand", "invalid-value"),
            ("size[1]", "invalid-value"),
            ("styles.alpha", "missing-field"),
            ("styles.mod.legend", "invalid-value"),
        ])
    );
}

#[test]
fn a_name_there_twice_is_a_problem() {
    let text = r##"{"schema_version": 1, "name": "A", "styles": {}, "kits": [],
        "palette": {"Sand": "#E8E0CC", "Sand": "#30343A"}}"##;
    assert_eq!(
        problems::<KeysetFile>(text),
        pairs(&[("palette", "invalid-value")])
    );
    let text = r#"{"schema_version": 1, "name": "A", "name": "B", "seats": []}"#;
    assert_eq!(problems::<LayoutFile>(text).len(), 1);
}

#[test]
fn messages_name_what_would_be_right() {
    let mut found = ValidationError::new();
    let text = r#"{"schema_version": 1, "name": "A", "profile": "flat", "keys": [], "key": []}"#;
    assert!(schema::read::<KitFile>(text, "kit.json", &mut found).is_none());
    let text = found.to_string();
    assert!(text.contains("expected `cherry`"), "{text}");
    assert!(text.contains("unknown field `key`"), "{text}");
}

#[test]
fn long_values_break_and_objects_in_lists_do_not() {
    let long = "word word word word word word word word word word word word";
    let value = json!({
        "a": [1.0, 2.5, 10.05, "1.0, [\"é\"]: \\"],
        "b": {"empty": {}, "list": [long, long], "none": []},
        "c": [{"one": long, "two": long, "x": 1.0}, {"y": 0.0}],
        "d": [[long, long], 3],
    });
    let expected = r#"{
  "a": [1, 2.5, 10.05, "1.0, [\"é\"]: \\"],
  "b": {
    "empty": {},
    "list": [
      "word word word word word word word word word word word word",
      "word word word word word word word word word word word word"
    ],
    "none": []
  },
  "c": [
    {"one": "word word word word word word word word word word word word", "two": "word word word word word word word word word word word word", "x": 1},
    {"y": 0}
  ],
  "d": [
    [
      "word word word word word word word word word word word word",
      "word word word word word word word word word word word word"
    ],
    3
  ]
}
"#;
    assert_eq!(schema::write(&value).unwrap(), expected);
}

#[test]
fn a_line_is_filled_to_its_hundredth_column_and_no_further() {
    // `{"a": "...", "b": 1}` is 16 characters round the text. With 84 of them the root is a line.
    let of = |n: usize| schema::write(&json!({"a": "é".repeat(n), "b": 1})).unwrap();
    assert_eq!(of(83).lines().count(), 1);
    assert_eq!(of(83).lines().next().unwrap().chars().count(), 100);
    assert_eq!(of(84).lines().count(), 4);
}

#[test]
fn an_empty_value_is_never_broken_wherever_it_starts() {
    for length in 80..110 {
        let name = "n".repeat(length);
        let value = json!({ &name: {}, "list": [], "more": { &name: [] } });
        let expected = format!(
            "{{\n  \"list\": [],\n  \"more\": {{\n    \"{name}\": []\n  }},\n  \"{name}\": {{}}\n}}\n"
        );
        let text = schema::write(&value).unwrap();
        // The inner object is on one line while it fits.
        let text = text.replace(
            &format!("\"more\": {{\"{name}\": []}}"),
            &format!("\"more\": {{\n    \"{name}\": []\n  }}"),
        );
        assert_eq!(text, expected, "{length}");
    }
}
