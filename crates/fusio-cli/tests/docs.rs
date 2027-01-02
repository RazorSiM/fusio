//! The documents are true: their links lead somewhere, their JSON is a valid project, `fusio` takes
//! their commands, and those of the tutorials work. They are also complete: each command, option,
//! field, example board and starter kit is in one.
//!
//! A code block that shows a file names it after its language, as in `json kits/base.json`. The
//! files of `docs/format.md` are a whole project. Those of any other document are added to it, the
//! fields to its objects and the entries to its lists.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::ExampleBoard;
use serde_json::{Value, json};

/// The document whose files the others add to.
const PROJECT: &str = "docs/format.md";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A document, taken apart.
struct Document {
    /// Its path in the repository.
    name: String,
    /// The text without code.
    text: String,
    /// Code within the text.
    code: Vec<String>,
    /// Blocks of code: what stands behind the opening fence, and the lines.
    blocks: Vec<(String, String)>,
}

impl Document {
    fn read(name: &str) -> Self {
        let file = fs::read_to_string(repository().join(name)).unwrap();
        let mut blocks: Vec<(String, String)> = Vec::new();
        let mut prose = String::new();
        let mut inside = false;
        for line in file.lines() {
            if let Some(info) = line.trim_start().strip_prefix("```") {
                inside = !inside;
                if inside {
                    blocks.push((info.trim().to_owned(), String::new()));
                }
            } else if inside {
                let (_, block) = blocks.last_mut().unwrap();
                *block += line;
                block.push('\n');
            } else {
                prose += line;
                prose.push('\n');
            }
        }
        assert!(!inside, "{name} has a code block without an end");
        let mut document = Self {
            name: name.to_owned(),
            text: String::new(),
            code: Vec::new(),
            blocks,
        };
        for (index, part) in prose.split('`').enumerate() {
            if index % 2 == 0 {
                document.text += part;
            } else {
                // A heading's code is part of its anchor.
                document.text += &part.replace(['[', ']'], "");
                let words: Vec<_> = part.split_whitespace().collect();
                document.code.push(words.join(" "));
            }
        }
        document
    }

    /// Where its links lead, as they are written.
    fn links(&self) -> impl Iterator<Item = &str> {
        let ends = self.text.split("](").skip(1);
        ends.filter_map(|rest| Some(rest.split_once(')')?.0))
    }

    /// The anchors of its headings, as GitHub makes them.
    fn anchors(&self) -> Vec<String> {
        let mut seen = BTreeMap::new();
        let headings = self.text.lines().filter(|line| line.starts_with('#'));
        let anchors = headings.map(|line| {
            let title = line.trim_start_matches('#').trim().to_lowercase();
            let kept = title
                .chars()
                .filter(|c| c.is_alphanumeric() || " -_".contains(*c));
            let anchor: String = kept.map(|c| if c == ' ' { '-' } else { c }).collect();
            let before = seen.entry(anchor.clone()).or_insert(0);
            *before += 1;
            match *before {
                1 => anchor,
                again => format!("{anchor}-{}", again - 1),
            }
        });
        anchors.collect()
    }

    /// The files that its blocks show: their languages, their paths and what is in them.
    fn files(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.blocks.iter().filter_map(|(info, block)| {
            let (language, path) = info.split_once(' ')?;
            Some((language, path, block.as_str()))
        })
    }

    /// The commands in its blocks.
    fn commands(&self) -> Vec<String> {
        let shell = self.blocks.iter().filter(|(info, _)| info == "sh");
        shell.flat_map(|(_, block)| commands(block)).collect()
    }
}

/// The commands of `fusio` in a block for a shell.
fn commands(block: &str) -> Vec<String> {
    let joined = block.replace("\\\n", " ");
    let lines = joined.lines().map(|line| line.trim().to_owned());
    lines.filter(|line| line.starts_with("fusio ")).collect()
}

fn documents() -> Vec<Document> {
    let docs = fs::read_dir(repository().join("docs")).unwrap();
    let docs = docs.map(|entry| entry.unwrap().path());
    let docs = docs.filter(|path| path.extension().is_some_and(|kind| kind == "md"));
    let mut names: Vec<_> = docs
        .map(|path| format!("docs/{}", path.file_name().unwrap().display()))
        .collect();
    names.sort();
    let others = [
        "README.md",
        "AGENTS.md",
        "backends/blender/README.md",
        "skills/fusio/SKILL.md",
    ];
    names.extend(others.map(str::to_owned));
    names.iter().map(|name| Document::read(name)).collect()
}

/// The words of a command line, up to a comment or another command.
fn words(line: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quote = None;
    for c in line.chars() {
        match (c, quote) {
            (c, Some(open)) if c == open => quote = None,
            ('"' | '\'', None) => quote = Some(c),
            (' ', None) => words.push(String::new()),
            _ => words.last_mut().unwrap().push(c),
        }
    }
    words.retain(|word| !word.is_empty());
    let end = words
        .iter()
        .position(|word| ["#", "|", ">", "&&"].contains(&word.as_str()));
    words.truncate(end.unwrap_or(words.len()));
    words
}

/// Run `fusio` where it finds no other program and no cache: a document that makes a project and
/// then renders it must not start a real Blender, and one that imports a keyboard fetches nothing.
fn run(folder: &Path, words: &[String]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fusio"));
    for variable in ["HOME", "XDG_CACHE_HOME", "LOCALAPPDATA"] {
        command.env(variable, folder);
    }
    command
        .args(words)
        .env("PATH", "")
        .current_dir(folder)
        .output()
        .unwrap()
}

#[test]
fn links_lead_somewhere() {
    let mut broken = Vec::new();
    for document in documents() {
        let folder = Path::new(&document.name).parent().unwrap();
        for link in document.links().filter(|link| !link.contains("://")) {
            let (path, anchor) = link.split_once('#').unwrap_or((link, ""));
            let target = match path {
                "" => PathBuf::from(&document.name),
                path => folder.join(path),
            };
            let there = repository().join(&target).exists();
            let has = |anchor: &str| {
                let target = Document::read(target.to_str().unwrap());
                target.anchors().iter().any(|known| known == anchor)
            };
            if !there || !(anchor.is_empty() || has(anchor)) {
                broken.push(format!("{}: {link}", document.name));
            }
        }
    }
    assert!(broken.is_empty(), "broken links: {broken:#?}");
}

/// Add the fields of an object and the entries of a list to those that are there.
fn add(to: &mut Value, more: Value) {
    match (to, more) {
        (Value::Object(to), Value::Object(more)) => {
            for (name, value) in more {
                add(to.entry(name).or_insert(Value::Null), value);
            }
        }
        (Value::Array(to), Value::Array(more)) => to.extend(more),
        (to, more) => *to = more,
    }
}

fn write(folder: &Path, path: &str, text: &str) {
    let file = folder.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

#[test]
fn json_is_a_valid_project() {
    let project = Document::read(PROJECT);
    for document in documents() {
        let parse = |block: &str| -> Value {
            serde_json::from_str(block)
                .unwrap_or_else(|error| panic!("{}: {error} in\n{block}", document.name))
        };
        for (_, block) in document.blocks.iter().filter(|(info, _)| info == "json") {
            parse(block);
        }
        let folder = tempfile::tempdir().unwrap();
        let mut json: BTreeMap<&str, Value> = BTreeMap::new();
        let base = (document.name != PROJECT).then_some(&project);
        let blocks = base.into_iter().chain([&document]);
        for (language, path, block) in blocks.flat_map(Document::files) {
            if language == "json" {
                add(json.entry(path).or_default(), parse(block));
            } else {
                write(folder.path(), path, block);
            }
        }
        for (path, value) in json {
            write(folder.path(), path, &value.to_string());
        }
        let output = run(folder.path(), &words("validate ."));
        let problems = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{}: {problems}", document.name);
    }
}

#[test]
fn fusio_takes_every_command() {
    let mut refused = Vec::new();
    for document in &documents() {
        // What a command in a block works on is seldom there, so only its arguments count.
        let folder = tempfile::tempdir().unwrap();
        for line in document.commands() {
            let output = run(folder.path(), &words(&line)[1..]);
            if String::from_utf8_lossy(&output.stderr).contains("try '--help'") {
                refused.push(format!("{}: {line}", document.name));
            }
        }
        // One in the text is often short of some.
        for line in document.code.iter().filter(|c| c.starts_with("fusio ")) {
            let mut words = words(line);
            words.push("--help".to_owned());
            if !run(folder.path(), &words[1..]).status.success() {
                refused.push(format!("{}: {line}", document.name));
            }
        }
    }
    assert!(
        refused.is_empty(),
        "commands with wrong arguments: {refused:#?}"
    );
}

/// Follow a document in an empty folder: run its commands, and change the files that it shows.
/// Return how many commands there were. Those that need Blender are left out.
fn follow(name: &str) -> usize {
    let folder = tempfile::tempdir().unwrap();
    let mut count = 0;
    for (info, block) in &Document::read(name).blocks {
        if let Some(path) = info.strip_prefix("json ") {
            let file = folder.path().join(path);
            let mut value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
            add(&mut value, serde_json::from_str(block).unwrap());
            write(folder.path(), path, &value.to_string());
        } else if info == "sh" {
            for line in commands(block) {
                let words = words(&line);
                if ["blender", "sheet", "web"].contains(&words[1].as_str()) {
                    continue;
                }
                let output = run(folder.path(), &words[1..]);
                let problems = String::from_utf8_lossy(&output.stderr);
                assert!(output.status.success(), "{name}: {line}: {problems}");
                count += 1;
            }
        }
    }
    count
}

#[test]
fn the_quick_start_works() {
    assert!(follow("README.md") > 1, "it has commands to paste");
}

#[test]
fn the_first_keyset_works() {
    assert!(follow("docs/getting-started.md") > 5, "it has commands");
}

/// The commands below one, with the text of their `--help`.
fn helps(above: &[&str]) -> Vec<(String, String)> {
    let words: Vec<_> = above
        .iter()
        .chain(&["--help"])
        .map(|w| (*w).to_owned())
        .collect();
    let help = String::from_utf8(run(Path::new("."), &words).stdout).unwrap();
    let Some((_, list)) = help.split_once("\nCommands:\n") else {
        return vec![(above.join(" "), help)];
    };
    let names = list.lines().take_while(|line| !line.is_empty());
    let names = names.filter_map(|line| line.split_whitespace().next());
    names
        .filter(|name| *name != "help")
        .flat_map(|name| helps(&[above, &[name]].concat()))
        .collect()
}

#[test]
fn the_command_line_is_described() {
    let text = fs::read_to_string(repository().join("docs/cli.md")).unwrap();
    let helps = helps(&[]);
    assert!(helps.len() > 10, "commands with help: {helps:?}");
    let mut missing = Vec::new();
    for (command, help) in helps {
        let Some((_, section)) = text.split_once(&format!("\n## `fusio {command}`\n")) else {
            missing.push(command);
            continue;
        };
        let section = section.split("\n## ").next().unwrap();
        let options = help
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('-'));
        let options =
            options.filter_map(|line| line.split_whitespace().find(|w| w.starts_with("--")));
        for option in options.filter(|option| *option != "--help") {
            if !section.contains(&format!("`{option}`")) {
                missing.push(format!("{command} {option}"));
            }
        }
    }
    assert!(missing.is_empty(), "not in docs/cli.md: {missing:#?}");
}

/// The names of all fields in a JSON Schema.
fn fields(schema: &Value, names: &mut BTreeSet<String>) {
    match schema {
        Value::Object(object) => {
            if let Some(Value::Object(properties)) = object.get("properties") {
                names.extend(properties.keys().cloned());
            }
            object.values().for_each(|value| fields(value, names));
        }
        Value::Array(list) => list.iter().for_each(|value| fields(value, names)),
        _ => {}
    }
}

#[test]
fn every_field_is_described() {
    let mut names = BTreeSet::new();
    for file in ["keyset", "kit", "layout", "locale"] {
        let file = repository().join(format!("schema/{file}.schema.json"));
        let schema = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
        fields(&schema, &mut names);
    }
    assert!(names.len() > 40, "fields: {names:?}");
    let documents = documents();
    let code: BTreeSet<_> = documents.iter().flat_map(|d| &d.code).collect();
    let missing: Vec<_> = names.iter().filter(|name| !code.contains(name)).collect();
    assert!(
        missing.is_empty(),
        "fields that no document names: {missing:?}"
    );
}

/// What stands in backticks.
fn quoted(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

#[test]
fn every_starter_kit_is_described() {
    let command = fs::read_to_string(repository().join("docs/cli.md")).unwrap();
    let (_, command) = command.split_once("\n## `fusio kit scaffold`\n").unwrap();
    let (command, _) = command.split_once("\n## ").unwrap();
    for preset in KitPreset::ALL {
        assert!(command.contains(&format!("`{preset}`")), "{preset}");
    }
}

#[test]
fn every_example_board_is_described_with_kits_that_cover_it() {
    let text = fs::read_to_string(repository().join("docs/layouts.md")).unwrap();
    for board in ExampleBoard::ALL {
        let seats = board.layout().seats.len();
        let row = format!("\n| `{board}` | {seats} | ");
        let (_, row) = text.split_once(&row).expect("a row of the table");
        let kits = quoted(row.split_once(" | ").unwrap().0);

        let folder = tempfile::tempdir().unwrap();
        let fusio = |line: &str| {
            let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
            run(folder.path(), &words)
        };
        fusio("init keys");
        fs::remove_dir_all(folder.path().join("keys/kits")).unwrap();
        for kit in &kits {
            let out = fusio(&format!("kit scaffold {kit} -o keys/kits/{kit}.json"));
            assert!(out.status.success(), "{board}: {kit}");
        }
        let keyset = folder.path().join("keys/keyset.json");
        let mut file: Value = serde_json::from_str(&fs::read_to_string(&keyset).unwrap()).unwrap();
        let mut y = 0.0_f64;
        let mut listed = Vec::new();
        for kit in &kits {
            let kit_path = folder.path().join(format!("keys/kits/{kit}.json"));
            let kit_json: Value =
                serde_json::from_str(&fs::read_to_string(&kit_path).unwrap()).unwrap();
            let height = kit_json["keys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|key| key["y"].as_f64().unwrap() + key["h"].as_f64().unwrap_or(1.0))
                .fold(0.0_f64, f64::max);
            listed.push(json!({"kit": kit, "at": [0.0, y]}));
            y = ((y + height + 1.0) * 4.0).ceil() / 4.0;
        }
        file["kits"] = listed.into();
        fs::write(&keyset, file.to_string()).unwrap();

        let out = fusio(&format!("coverage keys --layout example:{board} --json"));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let all = json!({
            "seats": seats, "as_designed": seats, "could_fit": 0, "wrong_row": 0, "filled": 0,
            "missing": 0,
        });
        assert_eq!(report["reports"][0]["totals"], all, "{board} with {kits:?}");
    }
}
