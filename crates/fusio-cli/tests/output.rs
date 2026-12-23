//! What happens when nobody takes what a command prints.
#![cfg(unix)]

use std::process::{Command, Stdio};

fn fusio() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fusio"));
    command.args(["list", "icons"]);
    command
}

#[test]
fn a_reader_that_stops_early_is_no_error() {
    let mut reader = Command::new("true").stdin(Stdio::piped()).spawn().unwrap();
    let pipe = reader.stdin.take().unwrap();
    reader.wait().unwrap();
    let out = fusio().stdout(pipe).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

#[test]
#[cfg(target_os = "linux")]
fn a_full_disk_is_an_error() {
    let full = std::fs::File::create("/dev/full").unwrap();
    let out = fusio().stdout(full).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(
        message.starts_with("error: could not write the result:"),
        "{message}"
    );
}
