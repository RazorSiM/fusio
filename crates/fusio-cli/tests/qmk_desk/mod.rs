//! QMK's repository as a small archive, and a folder to run `fusio` in that has it in its cache.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use flate2::Compression;
use flate2::write::GzEncoder;
use tar::{Builder, EntryType, Header};
use tempfile::TempDir;

pub const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
/// The last second of 21 December 2026.
const TIME: u64 = 1_797_897_599;

/// An archive as GitHub makes them, of these files. Without a commit it has none in front.
pub fn archive(commit: Option<&str>, files: &[(&str, String)]) -> Vec<u8> {
    let mut packer = Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut add = |kind: EntryType, name: &str, bytes: &[u8]| {
        let mut header = Header::new_ustar();
        header.set_entry_type(kind);
        header.set_size(bytes.len() as u64);
        header.set_mode(0o664);
        header.set_mtime(TIME);
        packer.append_data(&mut header, name, bytes).unwrap();
    };
    if let Some(commit) = commit {
        // The number at the start counts itself.
        let field = format!(" comment={commit}\n");
        let field = format!("{}{field}", field.len() + 2);
        add(
            EntryType::XGlobalHeader,
            "pax_global_header",
            field.as_bytes(),
        );
    }
    for (path, text) in files {
        let name = format!("qmk_firmware-master/{path}");
        add(EntryType::Regular, &name, text.as_bytes());
    }
    packer.into_inner().unwrap().finish().unwrap()
}

/// A folder to work in, with a cache of its own and a `bin` that may have a curl.
pub struct Desk(TempDir);

impl Desk {
    pub fn new() -> Self {
        let desk = Self(tempfile::tempdir().unwrap());
        fs::create_dir(desk.path("bin")).unwrap();
        desk
    }

    /// One whose cache has this archive already.
    pub fn with(archive: &[u8]) -> Self {
        let desk = Self::new();
        // All variables for caches lead to this folder. A Mac has two more in it.
        let above = if cfg!(target_os = "macos") {
            "Library/Caches/fusio"
        } else {
            "fusio"
        };
        fs::create_dir_all(desk.path(above)).unwrap();
        let file = format!("{above}/qmk_firmware.tar.gz");
        fs::write(desk.path(&file), archive).unwrap();
        desk
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    /// `fusio` in this folder, where it finds no other cache and only the programs in `bin`.
    pub fn fusio(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fusio"));
        command.args(args).current_dir(&self.0);
        command.env("PATH", self.path("bin"));
        for variable in ["HOME", "XDG_CACHE_HOME", "LOCALAPPDATA"] {
            command.env(variable, self.0.path());
        }
        command
    }
}
