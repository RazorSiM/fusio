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
        (
            "examples",
            &[
                "hhkb-7u",
                "60-ansi",
                "60-wkl",
                "65-ansi",
                "65-wkl",
                "75-ansi",
                "75-wkl",
                "tkl-ansi",
                "tkl-iso",
                "tkl-tsangan",
                "tkl-wkl",
                "1800-ansi",
                "full-ansi",
                "ortho-4x12",
                "40-staggered",
                "alice",
                "alice-arrows",
                "alice-arrows-iso",
                "split-3x6",
            ],
        ),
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
        ("7 / {", "German and Nordic layouts: / over 7, { with AltGr"),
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
