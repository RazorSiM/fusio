//! `fusio list` names what is built in.

use std::process::Command;

use serde_json::Value;

/// The exit code and the JSON of `fusio list <registry> --json`.
fn list(registry: &str) -> (Option<i32>, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["list", registry, "--json"])
        .output()
        .expect("fusio runs");
    let json = serde_json::from_slice(&out.stdout).unwrap();
    (out.status.code(), json)
}

const EXPECTED_EXAMPLES: &[&str] = &[
    "hhkb-7u",
    "60-ansi",
    "60-iso",
    "60-iso-tsangan",
    "60-tsangan",
    "60-wkl",
    "60-ansi-split",
    "60-ansi-arrows",
    "60-2u-shift",
    "60-split-space",
    "60-split-7u",
    "65-ansi",
    "65-iso",
    "65-ansi-compact",
    "65-tsangan",
    "65-wkl",
    "65-split-bs",
    "65-xt",
    "75-ansi",
    "75-iso",
    "75-compact",
    "75-wkl",
    "tkl-ansi",
    "tkl-iso",
    "tkl-tsangan",
    "tkl-wkl",
    "tkl-f13-ansi",
    "tkl-f13-wkl",
    "tkl-f13-iso",
    "tkl-frl",
    "1800-ansi",
    "1800-iso",
    "1800-southpaw",
    "96-ansi",
    "full-ansi",
    "full-iso",
    "numpad",
    "ortho-4x12",
    "ortho-4x12-grid",
    "ortho-4x12-2x2u",
    "ortho-5x12",
    "ortho-5x12-grid",
    "ortho-5x15",
    "40-staggered",
    "40-split-space",
    "40-12u-split",
    "40-13u-3u",
    "45-13u-arrows",
    "35-10u-staggered",
    "alice",
    "alice-split-bs",
    "alice-arrows",
    "alice-75",
    "alice-arrows-iso",
    "ergo-unibody-3x6",
    "ergo-unibody-4x6",
    "split-3x6",
    "split-3x5",
    "split-4x6",
    "split-4x6-splay",
    "split-thumb-76",
    "split-ortho-4x12",
    "split-60-staggered",
    "split-65-staggered",
];

#[test]
fn every_registry_lists_names_with_descriptions() {
    for (registry, names) in [
        ("profiles", &["cherry", "sa"][..]),
        (
            "shapes",
            &["plain", "convex", "stepped", "iso", "big-enter", "releg"],
        ),
        ("homings", &["bar", "nub", "scoop"]),
        (
            "scripts",
            &[
                "hiragana",
                "katakana",
                "hangul",
                "cyrillic",
                "greek",
                "greek-full",
            ],
        ),
        ("finishes", &["solid", "metallic"]),
        ("processes", &["doubleshot", "uv-print"]),
        ("cameras", &["right", "left", "high", "front"]),
        ("examples", EXPECTED_EXAMPLES),
        ("novelties", &["fusio/pour"]),
    ] {
        let (code, json) = list(registry);
        assert_eq!(code, Some(0), "{registry}");
        assert_eq!(json["registry"], registry);
        let items = json["items"].as_array().unwrap();
        let listed: Vec<_> = items
            .iter()
            .map(|item| item["name"].as_str().unwrap())
            .collect();
        assert_eq!(listed, names);
        assert!(
            items
                .iter()
                .all(|item| !item["description"].as_str().unwrap().is_empty())
        );
    }
}

#[test]
fn an_example_says_how_a_layout_names_it() {
    let (_, json) = list("examples");
    assert_eq!(json["items"][0]["layout"], "example:hhkb-7u");
}

#[test]
fn a_list_for_people_is_a_table() {
    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["list", "finishes"])
        .output()
        .expect("fusio runs");
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.starts_with("solid     Textured ABS"), "{text}");
}

#[test]
fn icons_are_listed_by_the_names_that_legends_use() {
    let (code, json) = list("icons");
    assert_eq!(code, Some(0));
    let items = json["items"].as_array().unwrap();
    let described = |name: &str| {
        let item = items.iter().find(|item| item["name"] == name);
        item.is_some_and(|item| !item["description"].as_str().unwrap().is_empty())
    };
    assert!(["shift", "command", "caps-lock"].into_iter().all(described));
}

#[test]
fn legends_are_listed_by_the_names_that_keys_use() {
    let (code, json) = list("legends");
    assert_eq!(code, Some(0));
    assert_eq!(json["registry"], "legends");
    let items = json["items"].as_array().unwrap();
    let description = |name: &str| {
        let item = items.iter().find(|item| item["name"] == name);
        item.and_then(|item| item["description"].as_str())
    };
    for (name, says) in [
        ("A", "The letter A."),
        ("/", "Punctuation: ? over /"),
        ("7 / {", "International ISO layouts: / over 7, { with AltGr"),
        (
            "Caps Lock",
            "The word Caps over Lock, Caps Lock on wider caps, or its icon.",
        ),
        ("Num *", "Numpad: ×"),
        ("Return", "The same as Enter."),
    ] {
        assert_eq!(description(name), Some(says));
    }
    let blank = |item: &Value| item["description"].as_str().is_none_or(str::is_empty);
    assert!(!items.iter().any(blank));
}
