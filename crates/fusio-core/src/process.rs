//! Starting other programs.

use std::ffi::OsStr;
use std::process::Command;

/// A program that works for this one and has nothing to show itself.
///
/// Windows gives every program for a terminal a window with one, unless it can have that of whoever
/// starts it. Fusio Studio has none, so such windows would come and go.
#[cfg(windows)]
#[must_use]
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    use std::os::windows::process::CommandExt as _;
    /// `CREATE_NO_WINDOW`, as Windows calls it.
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(program);
    command.creation_flags(NO_WINDOW);
    command
}

/// A program that works for this one and has nothing to show itself. Only Windows has to be told.
#[cfg(not(windows))]
#[must_use]
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    Command::new(program)
}
