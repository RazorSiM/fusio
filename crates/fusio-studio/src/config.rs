//! What Studio remembers between two starts. Nothing of it is in a project's folder.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

use fusio_core::{FusioError, files};
use serde::{Deserialize, Serialize};

/// How many projects are remembered.
const RECENT: usize = 24;

/// Whether the window is dark or light.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// What pictures are rendered with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Renderer {
    /// Cycles, on the graphics card if there is one.
    #[default]
    Cycles,
    /// Cycles, on the processor.
    CyclesCpu,
    Octane,
}

/// A project that was open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub folder: PathBuf,
    /// When it was open last, in seconds since 1970.
    pub opened: u64,
}

/// Everything that is remembered. What a file does not say is as usual, and what this version does
/// not know is passed over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The latest first.
    pub recent: Vec<Recent>,
    pub theme: ThemeMode,
    /// How large everything is, from 1.
    pub ui_scale: f32,
    /// The grid that keys stop on, in units. `None`: they stop anywhere.
    pub snap: Option<f64>,
    /// The Blender to use. `None`: the one on the `PATH`.
    pub blender: Option<PathBuf>,
    pub renderer: Renderer,
    /// Where new projects go.
    pub projects: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            theme: ThemeMode::default(),
            ui_scale: 1.0,
            snap: Some(0.25),
            blender: None,
            renderer: Renderer::default(),
            projects: None,
        }
    }
}

impl Config {
    /// Read what is remembered in a file. If there is none, all is as usual. A file that cannot be
    /// read gets another name, so that saving does not take away what somebody wrote into it.
    #[must_use]
    pub fn load(file: &Path) -> Self {
        let text = match fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(_) => String::new(),
        };
        let mut config: Self = serde_json::from_str(&text).unwrap_or_else(|_| {
            // If even that fails, there is nothing left to try.
            let _ = files::set_aside(file);
            Self::default()
        });
        if !(0.5..=3.0).contains(&config.ui_scale) {
            config.ui_scale = 1.0;
        }
        config.snap = config.snap.filter(|snap| (0.01..=1.0).contains(snap));
        config
    }

    pub fn save(&self, file: &Path) -> Result<(), FusioError> {
        let text = serde_json::to_string_pretty(self);
        let text = text.map_err(|error| FusioError::runtime(error.to_string()))?;
        files::save(file, (text + "\n").as_bytes())
    }

    /// Remember that a project is open now.
    pub fn opened(&mut self, folder: &Path) {
        self.forget(folder);
        let recent = Recent {
            folder: folder.to_owned(),
            opened: seconds(SystemTime::now()),
        };
        self.recent.insert(0, recent);
        self.recent.truncate(RECENT);
    }

    /// Forget a project. Its folder stays.
    pub fn forget(&mut self, folder: &Path) {
        self.recent.retain(|recent| recent.folder != folder);
    }

    /// Where new projects go if nobody says it: a folder of their own in the user's.
    #[must_use]
    pub fn projects_folder(&self) -> PathBuf {
        let own = self.projects.clone();
        own.unwrap_or_else(|| home().unwrap_or_default().join("keysets"))
    }
}

/// Seconds since 1970.
#[must_use]
pub fn seconds(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH);
    since.map(|since| since.as_secs()).unwrap_or_default()
}

pub(crate) fn home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(name)
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// The file that all this is in, where the system keeps such files.
#[must_use]
pub fn usual_file() -> Option<PathBuf> {
    let set = |name: &str| {
        let folder = env::var_os(name).map(PathBuf::from);
        folder.filter(|folder| folder.is_absolute())
    };
    let folder = if cfg!(windows) {
        set("APPDATA")
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else {
        set("XDG_CONFIG_HOME").or_else(|| Some(home()?.join(".config")))
    };
    Some(folder?.join("fusio").join("studio.json"))
}

/// The folder where Fusio keeps per-user cache data (such as Studio sessions).
#[must_use]
pub fn cache_folder() -> Option<PathBuf> {
    let set = |name: &str| {
        let folder = env::var_os(name).map(PathBuf::from);
        folder.filter(|folder| folder.is_absolute())
    };
    let folder = if cfg!(windows) {
        set("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Caches"))
    } else {
        set("XDG_CACHE_HOME").or_else(|| Some(home()?.join(".cache")))
    };
    Some(folder?.join("fusio"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_remembers() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("fusio/studio.json");
        let mut config = Config::load(&file);
        assert_eq!(config, Config::default());
        for n in 0..30 {
            config.opened(Path::new(&format!("/keysets/{n}")));
        }
        config.opened(Path::new("/keysets/28"));
        config.theme = ThemeMode::Light;
        config.snap = None;
        config.save(&file).unwrap();
        let again = Config::load(&file);
        assert_eq!(again, config);
        let folders: Vec<_> = again
            .recent
            .iter()
            .take(3)
            .map(|recent| &recent.folder)
            .collect();
        assert_eq!(
            folders,
            [
                Path::new("/keysets/28"),
                Path::new("/keysets/29"),
                Path::new("/keysets/27")
            ]
        );
        assert_eq!(again.recent.len(), RECENT);
    }

    #[test]
    fn a_file_of_another_version_or_with_a_mistake_is_no_problem() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("studio.json");
        fs::write(
            &file,
            r#"{"theme": "light", "of_tomorrow": 3, "ui_scale": 40}"#,
        )
        .unwrap();
        let config = Config::load(&file);
        assert_eq!(
            (config.theme, config.ui_scale, config.snap),
            (ThemeMode::Light, 1.0, Some(0.25))
        );
        assert!(file.exists());

        fs::write(&file, r#"{"theme": "light", "#).unwrap();
        assert_eq!(Config::load(&file), Config::default());
        assert!(!file.exists() && folder.path().join("studio.edited.json").exists());
    }
}
