//! The first screen: the projects that were open, and new ones.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use fusio_core::colour::HexColour;
use fusio_core::process::quiet;
use fusio_core::profile::ProfileId;
use fusio_core::qmk::archive::Cache;
use fusio_studio::config::Config;
use fusio_studio::overview::{Overview, look_at};
use fusio_studio::reach::Designs;
use iced::widget::image::Handle;

use crate::import::{Source, Target as ImportTarget};
use crate::wizard::Wizard;

/// Where a first-screen import goes: a brand-new keyset (default), or an existing project folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportDest {
    NewKeyset,
    Existing(PathBuf),
}

/// First-screen import target picker modal state.
#[derive(Debug, Clone)]
pub struct HubImport {
    pub source: Source,
    pub dest: ImportDest,
    pub new_name: String,
    pub take_kit: bool,
    pub take_layout: bool,
    pub kle_file: Option<PathBuf>,
    pub refused: Option<String>,
}

impl HubImport {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            dest: ImportDest::NewKeyset,
            new_name: "Imported Keyset".to_owned(),
            take_kit: true,
            take_layout: true,
            kle_file: None,
            refused: None,
        }
    }

    /// KLE target implied by the `take_kit` and `take_layout` toggles.
    pub fn kle_target(&self) -> Option<ImportTarget> {
        match (self.take_kit, self.take_layout) {
            (true, true) => Some(ImportTarget::Both),
            (true, false) => Some(ImportTarget::Kit),
            (false, true) => Some(ImportTarget::Layout),
            (false, false) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum HubImportMsg {
    SetDest(ImportDest),
    NewName(String),
    ToggleKit,
    ToggleLayout,
    BrowseFolder,
    BrowseKleFile,
    PickedKleFile(PathBuf),
    Confirm,
    Cancel,
}

/// How wide the picture of a project is, in pixels.
const PICTURE: u32 = 900;

/// A project at a glance, with its picture for the window.
#[derive(Debug, Clone)]
pub struct Card {
    pub name: String,
    pub profile: ProfileId,
    pub kits: usize,
    pub caps: usize,
    pub colours: Vec<HexColour>,
    pub errors: usize,
    pub missing: usize,
    pub changed: Option<SystemTime>,
    pub picture: Option<Handle>,
}

impl From<Overview> for Card {
    fn from(of: Overview) -> Self {
        let picture = of.picture.map(|bitmap| {
            let [width, height] = bitmap.size_px;
            Handle::from_rgba(width, height, bitmap.rgba)
        });
        Self {
            name: of.name,
            profile: of.profile,
            kits: of.kits,
            caps: of.caps,
            colours: of.colours,
            errors: of.errors,
            missing: of.missing,
            changed: of.changed,
            picture,
        }
    }
}

/// The programs and files that Studio works with, as far as they are there.
#[derive(Debug, Clone, Default)]
pub struct Toolchain {
    /// The Blender that this is about. `None`: the one on the `PATH`.
    pub asked: Option<PathBuf>,
    /// The version of Blender, or why there is none.
    pub blender: Option<Result<String, String>>,
    /// Whether QMK's keyboards have been fetched.
    pub qmk: Option<bool>,
}

/// What has to be found out for the first screen.
#[derive(Debug, Clone)]
pub enum Look {
    At(PathBuf),
    ForTools(Option<PathBuf>),
}

#[derive(Debug, Clone)]
pub enum Seen {
    /// `None`: there is no project any more.
    Project(PathBuf, Option<Arc<Card>>),
    Tools(Toolchain),
}

#[derive(Debug, Default)]
pub struct Hub {
    /// What is known of the projects that were open. `None`: there is none in the folder.
    pub cards: HashMap<PathBuf, Option<Arc<Card>>>,
    pub tools: Toolchain,
    /// Only projects with this in their name, folder or profile show.
    pub filter: String,
    /// A new project that is put together.
    pub new: Option<Wizard>,
    /// First-screen import target picker modal.
    pub import: Option<HubImport>,
    /// QMK's keyboards, once they were read for one. They are large, so only this screen keeps them.
    pub designs: Option<Designs>,
    /// What was not possible.
    pub refused: Option<String>,
}

impl Look {
    pub fn run(self) -> Seen {
        match self {
            Self::At(folder) => {
                let card = look_at(&folder, PICTURE).map(|seen| Arc::new(seen.into()));
                Seen::Project(folder, card)
            }
            Self::ForTools(blender) => Seen::Tools(Toolchain {
                blender: Some(version_of(blender.as_deref())),
                asked: blender,
                qmk: Some(Cache::of_this_system().is_ok_and(|cache| cache.file().exists())),
            }),
        }
    }
}

/// The version of a Blender, by asking it.
fn version_of(blender: Option<&Path>) -> Result<String, String> {
    let program = blender.unwrap_or(Path::new("blender"));
    let answer = quiet(program).arg("--version").output();
    let answer = answer.map_err(|_| "Not found".to_owned())?;
    let text = String::from_utf8_lossy(&answer.stdout);
    let mut lines = text.lines().map(str::trim);
    let version = lines.find_map(|line| line.strip_prefix("Blender "));
    version
        .map(str::to_owned)
        .ok_or_else(|| "This is no Blender".to_owned())
}

impl Hub {
    /// What to find out when this screen opens.
    pub fn looks(&mut self, config: &Config) -> Vec<Look> {
        self.refused = None;
        self.new = None;
        self.import = None;
        let projects = config
            .recent
            .iter()
            .map(|recent| Look::At(recent.folder.clone()));
        projects
            .chain([Look::ForTools(config.blender.clone())])
            .collect()
    }

    pub fn saw(&mut self, seen: Seen) {
        match seen {
            Seen::Project(folder, card) => drop(self.cards.insert(folder, card)),
            Seen::Tools(tools) => self.tools = tools,
        }
    }

    /// The projects to show, the latest first.
    pub fn shown<'a>(
        &'a self,
        config: &'a Config,
    ) -> impl Iterator<Item = (&'a Path, Option<&'a Option<Arc<Card>>>)> {
        let wanted = self.filter.trim().to_lowercase();
        let projects = config.recent.iter().map(|recent| {
            let folder = recent.folder.as_path();
            (folder, self.cards.get(folder))
        });
        projects.filter(move |(folder, card)| {
            let card = card.and_then(Option::as_ref);
            let name = card.map(|card| format!("{} {}", card.name, card.profile));
            let text = format!("{} {}", folder.display(), name.unwrap_or_default());
            text.to_lowercase().contains(&wanted)
        })
    }
}

/// How long ago something was, for people.
pub fn ago(time: SystemTime, now: SystemTime) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let seconds = now.duration_since(time).unwrap_or(Duration::ZERO).as_secs();
    let some = |count: u64, one: &str| match count {
        1 => format!("1 {one} ago"),
        count => format!("{count} {one}s ago"),
    };
    if seconds < MINUTE {
        "just now".to_owned()
    } else if seconds < HOUR {
        some(seconds / MINUTE, "minute")
    } else if seconds < DAY {
        some(seconds / HOUR, "hour")
    } else if seconds < 14 * DAY {
        some(seconds / DAY, "day")
    } else if seconds < 60 * DAY {
        some(seconds / (7 * DAY), "week")
    } else {
        some(seconds / (30 * DAY), "month")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_as_people_say_them() {
        let now = SystemTime::now();
        let cases = [
            (5, "just now"),
            (60, "1 minute ago"),
            (12 * 60 + 5, "12 minutes ago"),
            (3600 * 5, "5 hours ago"),
            (3600 * 24, "1 day ago"),
            (3600 * 24 * 20, "2 weeks ago"),
            (3600 * 24 * 70, "2 months ago"),
        ];
        for (seconds, expected) in cases {
            assert_eq!(ago(now - Duration::from_secs(seconds), now), expected);
        }
        assert_eq!(ago(now + Duration::from_secs(99), now), "just now");
    }

    #[test]
    fn a_blender_that_is_none() {
        assert_eq!(
            version_of(Some(Path::new("/no/such/blender"))),
            Err("Not found".to_owned())
        );
        assert_eq!(
            version_of(Some(Path::new("true"))),
            Err("This is no Blender".to_owned())
        );
    }
}
