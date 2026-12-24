//! What all commands that read QMK's repository have in common.

use fusio_core::FusioError;
use fusio_core::qmk::archive::{Archive, Cache, Event};

use crate::output::say;

/// How much of a commit's name people need to find it.
const SHORT_COMMIT: usize = 12;

/// Read QMK's repository, and fetch it first if it is not there or if a `refresh` is asked for.
pub fn open(refresh: bool) -> Result<Archive, FusioError> {
    Cache::of_this_system()?.open(refresh, &mut |event| match event {
        Event::Fetching { address, megabytes } => {
            say(&format!(
                "Fetching QMK's repository, about {megabytes} MB, from {address}"
            ));
        }
    })
}

/// The commit that an archive is of, if it says.
pub fn commit(archive: &Archive) -> Option<&str> {
    Some(archive.commit()).filter(|commit| !commit.is_empty())
}

/// Which state of the repository an archive is of, for people: `2026-12-21, commit 0123456789ab`.
pub fn state(archive: &Archive) -> String {
    let short = commit(archive).map(|commit| commit.get(..SHORT_COMMIT).unwrap_or(commit));
    let short = short.map_or_else(String::new, |commit| format!(", commit {commit}"));
    format!("{}{short}", archive.date())
}
