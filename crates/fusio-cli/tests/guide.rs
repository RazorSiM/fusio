//! `fusio guide` has the documents, as they are in `docs/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn docs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs")
}

/// What `fusio` prints with these arguments.
fn fusio(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .output()
        .expect("fusio runs");
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// The names of the documents, from the `--help` of the command.
fn topics() -> Vec<String> {
    let help = fusio(&["guide", "--help"]);
    let names = help
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- "));
    let names = names.filter_map(|line| Some(line.split_once(':')?.0.to_owned()));
    names.collect()
}

#[test]
fn every_topic_is_the_document_of_that_name() {
    let topics = topics();
    assert!(topics.len() > 10, "{topics:?}");
    for topic in topics {
        let document = fs::read_to_string(docs().join(format!("{topic}.md"))).unwrap();
        assert_eq!(fusio(&["guide", &topic]), document, "{topic}");
        let json: Value = serde_json::from_str(&fusio(&["guide", &topic, "--json"])).unwrap();
        assert_eq!(json["topic"], *topic);
        assert_eq!(json["text"], *document);
    }
}

#[test]
fn it_begins_with_the_page_for_agents_which_names_all_others() {
    let agents = fusio(&["guide"]);
    assert_eq!(agents, fusio(&["guide", "agents"]));
    for topic in topics().iter().filter(|topic| *topic != "agents") {
        assert!(agents.contains(&format!("({topic}.md)")), "{topic}");
    }
}

#[test]
fn help_and_a_new_project_lead_to_it() {
    assert!(fusio(&["--help"]).contains("`fusio guide`"));
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("new");
    assert!(fusio(&["init", project.to_str().unwrap()]).contains("fusio guide"));
}
