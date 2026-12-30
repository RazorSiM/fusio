//! `examples/demo` is a sound keyset that covers an example board.

use std::fs;
use std::process::Command;

use serde_json::{Value, json};

const DEMO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/demo");

/// What a command says about the demo as JSON, once it is sure that it exits with 0.
fn fusio(args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .arg("--json")
        .output()
        .expect("fusio runs");
    let told = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{args:?}: {told}");
    serde_json::from_str(&told).expect("JSON on stdout")
}

#[test]
fn it_is_valid() {
    let report = fusio(&["validate", DEMO]);
    assert_eq!(report["ok"], true);
}

#[test]
fn it_covers_the_example_board_with_caps_of_the_right_rows() {
    let report = fusio(&["coverage", DEMO, "--layout", "example:hhkb-7u"]);
    let reports = report["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 1, "one placement");
    let report = &reports[0];
    assert_eq!(
        report["totals"],
        json!({"seats": 60, "as_designed": 60, "could_fit": 0, "wrong_row": 0, "filled": 0, "missing": 0})
    );
    // Its Esc is the novelty.
    let seats = report["seats"].as_array().unwrap();
    let esc = &seats.iter().find(|seat| seat["seat"] == "Esc").unwrap()["has"];
    let kit = format!("{DEMO}/kits/{}.json", esc["kit"].as_str().unwrap());
    let kit: Value = serde_json::from_str(&fs::read_to_string(kit).unwrap()).unwrap();
    let key = esc["key"].as_u64().unwrap() as usize;
    assert_eq!(kit["keys"][key]["art"], "fusio/pour");
}
