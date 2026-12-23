//! `fusio cap` names the problem when an argument is not a cap.

use std::process::Command;

use serde_json::Value;

#[test]
fn a_cap_that_does_not_exist_is_invalid_input() {
    for command in [
        &["inspect"][..],
        &["mesh", "-o", "unused.glb"],
        &["template", "-o", "unused.svg"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
            .arg("cap")
            .args(command)
            .args(["cherry R3 1u stepped", "--json"])
            .output()
            .expect("fusio runs");
        assert_eq!(out.status.code(), Some(2), "{command:?}");
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["errors"][0]["code"], "cap-size-not-allowed");
    }
}
