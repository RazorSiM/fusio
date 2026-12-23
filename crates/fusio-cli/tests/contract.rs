//! The CLI contract every command keeps: JSON on stdout under `--json`, and exit codes 0, 1, 2.

use std::process::{Command, Output};

fn fusio(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .output()
        .expect("fusio runs")
}

#[test]
fn info_is_json_on_request() {
    let out = fusio(&["info", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["name"], "Fusio");
}

#[test]
fn bad_usage_exits_2_and_keeps_stdout_clean() {
    let out = fusio(&["cap", "mesh"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
}
