//! How somebody looked at a project when they left it, to go on there. It is a convenience: nothing of
//! it is in the project's folder, and without it a project opens as at the first time.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fusio_core::qmk::archive::Cache;
use fusio_core::{FusioError, files};
use serde::{Deserialize, Serialize};

use crate::disk::{hash, hex};

/// A part of the studio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tab {
    #[default]
    Kits,
    Boards,
    Legends,
    Render,
}

impl Tab {
    pub const ALL: [Self; 4] = [Self::Kits, Self::Boards, Self::Legends, Self::Render];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Kits => "Kits & Colours",
            Self::Boards => "Boards & Coverage",
            Self::Legends => "Legends & Art",
            Self::Render => "Render Studio",
        }
    }
}

/// What the middle of the window shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shown {
    #[default]
    Split,
    Sheet,
    Keyboard,
    /// Every colourway beside the others.
    Compare,
}

/// All of it. Kits go by their ids, and the others by their names: one that is gone is passed over.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tab: Tab,
    pub shown: Shown,
    /// The kits that do not show on the sheet.
    pub hidden: BTreeSet<String>,
    /// The kit that was worked on.
    pub kit: Option<String>,
    pub colourway: Option<String>,
    pub board: Option<String>,
    /// How much of the window's height the sheet has beside the keyboard.
    pub split: Option<f32>,
    /// `None`: all of the sheet shows.
    pub view: Option<View>,
    pub selected: Option<Selected>,
}

/// Where the kit sheet was looked at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// In units.
    pub middle: [f64; 2],
    /// A unit in pixels of the window.
    pub zoom: f64,
}

/// The keys that were selected, by their kits and their places there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selected {
    pub keys: Vec<(String, usize)>,
    /// That of the project's files, see [`Project::mark`](crate::project::Project::mark). In others,
    /// other keys may be at these places.
    pub mark: String,
}

impl Session {
    /// How a project was left. If nothing is known of that, or it cannot be read, as at the first time.
    #[must_use]
    pub fn load(sessions: &Path, project: &Path) -> Self {
        let text = std::fs::read_to_string(file_of(sessions, project));
        let session = text.ok().and_then(|text| serde_json::from_str(&text).ok());
        session.unwrap_or_default()
    }

    pub fn save(&self, sessions: &Path, project: &Path) -> Result<(), FusioError> {
        let text = serde_json::to_string_pretty(self);
        let text = text.map_err(|error| FusioError::runtime(error.to_string()))?;
        files::save(&file_of(sessions, project), (text + "\n").as_bytes())
    }

    /// Know nothing of a project any more, such as of one that was in the folder of a new one.
    pub fn forget(sessions: &Path, project: &Path) {
        // If there is none, that is what was wanted.
        let _ = std::fs::remove_file(file_of(sessions, project));
    }
}

/// Each project's folder has a file of its own, whose name says nothing about it.
fn file_of(sessions: &Path, project: &Path) -> PathBuf {
    let name = hex(&hash(project.as_os_str().as_encoded_bytes()));
    sessions.join(format!("{}.json", &name[..32]))
}

/// The folder that they are in, among Fusio's caches.
#[must_use]
pub fn usual_folder() -> Option<PathBuf> {
    Some(Cache::of_this_system().ok()?.folder.join("sessions"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_is_found_as_it_was_left() {
        let folder = tempfile::tempdir().unwrap();
        let sessions = folder.path().join("fusio/sessions");
        let [first, second] = ["/keysets/a", "/keysets/b"].map(Path::new);
        assert_eq!(Session::load(&sessions, first), Session::default());
        let session = Session {
            tab: Tab::Render,
            shown: Shown::Compare,
            hidden: ["kana".to_owned()].into(),
            kit: Some("base".to_owned()),
            split: Some(0.25),
            view: Some(View {
                middle: [1.5, -2.0],
                zoom: 40.0,
            }),
            selected: Some(Selected {
                keys: vec![("base".to_owned(), 3)],
                mark: "abc".to_owned(),
            }),
            ..Session::default()
        };
        session.save(&sessions, first).unwrap();
        assert_eq!(Session::load(&sessions, first), session);
        assert_eq!(Session::load(&sessions, second), Session::default());

        // One of another version, and one that is broken.
        let file = file_of(&sessions, first);
        std::fs::write(&file, r#"{"tab": "boards", "of_tomorrow": 1}"#).unwrap();
        assert_eq!(Session::load(&sessions, first).tab, Tab::Boards);
        for text in ["{", r#"{"tab": "of-tomorrow"}"#] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(Session::load(&sessions, first), Session::default());
        }
        Session::forget(&sessions, first);
        assert!(!file.exists());
        Session::forget(&sessions, first);
    }
}
