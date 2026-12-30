//! Being told when files of a project change on disk.

use std::collections::BTreeSet;
use std::path::{Component, Path};
use std::time::Duration;

use notify_debouncer_mini::notify::{self, RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};

use crate::export::{PREVIEWS, RENDERER};

/// How long files have to be left alone before they are told of: what one program writes in one go
/// comes together.
const QUIET: Duration = Duration::from_millis(50);

/// The folders that Fusio writes pictures and meshes to. They are large, and none of them is read.
const OUTPUT: [&str; 4] = ["build", "renders", RENDERER, PREVIEWS];

/// What has changed on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Files that were written, renamed or deleted within one moment. Their paths are relative to the
    /// project's folder, with `/` between the parts.
    Files(Vec<String>),
    /// It is not known what: too much happened at once.
    Anything,
}

/// Tells of changes as long as it is there.
#[derive(Debug)]
pub struct Watcher(
    #[expect(dead_code, reason = "it only has to be kept")] Debouncer<RecommendedWatcher>,
);

/// Call `changed` with what changes in a project's folder.
pub fn watch(
    folder: &Path,
    changed: impl Fn(Change) + Send + 'static,
) -> Result<Watcher, notify::Error> {
    let root = folder.to_owned();
    let handler = move |events: DebounceEventResult| {
        let Ok(DebouncedEventBatch::Events(events)) = events else {
            changed(Change::Anything);
            return;
        };
        let paths = events
            .iter()
            .filter_map(|event| in_project(&root, &event.path));
        let paths: BTreeSet<String> = paths.collect();
        if !paths.is_empty() {
            changed(Change::Files(without_folders(&paths)));
        }
    };
    let mut debouncer = new_debouncer(QUIET, handler)?;
    debouncer
        .watcher()
        .watch(folder, RecursiveMode::Recursive)?;
    Ok(Watcher(debouncer))
}

/// The paths without the folders of others among them. Windows tells of a folder too when a file in it
/// changes, and that says nothing more.
fn without_folders(paths: &BTreeSet<String>) -> Vec<String> {
    let has_others = |path: &String| {
        let inside = format!("{path}/");
        let mut after = paths.range(inside.clone()..);
        after.next().is_some_and(|next| next.starts_with(&inside))
    };
    paths
        .iter()
        .filter(|path| !has_others(path))
        .cloned()
        .collect()
}

/// The path of a file from its project's folder, if it can be one of the project's.
fn in_project(folder: &Path, file: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for part in file.strip_prefix(folder).ok()?.components() {
        let Component::Normal(part) = part else {
            return None;
        };
        let part = part.to_str()?;
        // Files on their way to their name, git's own, and what editors keep beside a file.
        let passes = part.starts_with('.')
            || part.ends_with('~')
            || Path::new(part).extension() == Some("tmp".as_ref());
        if passes || (parts.is_empty() && OUTPUT.contains(&part)) {
            return None;
        }
        parts.push(part);
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_says_nothing_beside_its_files() {
        let told =
            |paths: &[&str]| without_folders(&paths.iter().map(ToString::to_string).collect());
        assert_eq!(
            told(&["kits", "kits-old", "kits/base.json"]),
            ["kits-old", "kits/base.json"]
        );
        assert_eq!(told(&["a", "a/b", "a/b/c.svg"]), ["a/b/c.svg"]);
        assert_eq!(
            told(&["novelties"]),
            ["novelties"],
            "it may be new, with all that is in it"
        );
    }

    #[test]
    fn only_files_of_the_project_count() {
        let told = |file: &str| in_project(Path::new("/p"), &Path::new("/p").join(file));
        for file in [
            "keyset.json",
            "kits/base.json",
            "icons/a.svg",
            "my fonts/A.ttf",
        ] {
            assert_eq!(told(file).as_deref(), Some(file));
        }
        let others = [
            ".keyset.json.77.tmp",
            "kits/.base.json.swp",
            "kits/base.json~",
            ".git/index",
            "build/manifest.json",
            "renders/a.png",
            "export/caps.glb",
            "previews/night/kits.svg",
            "a.tmp",
            "",
        ];
        for file in others {
            assert_eq!(told(file), None, "{file}");
        }
        assert_eq!(
            in_project(Path::new("/p"), Path::new("/q/keyset.json")),
            None
        );
    }
}
