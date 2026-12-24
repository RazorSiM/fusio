//! QMK's repository comes as one archive, of which only the files about keyboards are kept, however
//! odd it is. It is fetched when it is not there. The curl here is a shell script.

use std::io;

use flate2::Compression;
use flate2::write::GzEncoder;
use fusio_core::qmk::archive::Archive;
use tar::{Builder, EntryType, Header};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
/// The last second of 21 December 2026.
const TIME: u64 = 1_797_897_599;
const BOARD: &str = "keyboards/maker/board/keyboard.json";
const MEGABYTE: u64 = 1_000_000;

/// An archive as GitHub makes them: gzipped, with the commit in front and all in one folder.
struct Packer(Builder<GzEncoder<Vec<u8>>>);

impl Packer {
    fn new(comment: &str, time: u64) -> Self {
        let mut packer = Self(Builder::new(GzEncoder::new(
            Vec::new(),
            Compression::fast(),
        )));
        // The number at the start counts itself.
        let field = format!(" comment={comment}\n");
        let field = format!("{}{field}", field.len() + 2);
        let mut header = header(EntryType::XGlobalHeader, field.len() as u64);
        header.set_mtime(time);
        packer.add(header, b"pax_global_header", field.as_bytes());
        packer
    }

    /// The header gets the name as it is, also if nobody should have such a name.
    fn add(&mut self, mut header: Header, name: &[u8], bytes: impl io::Read) {
        header.as_old_mut().name[..name.len()].copy_from_slice(name);
        header.set_cksum();
        self.0.append(&header, bytes).unwrap();
    }

    fn file(&mut self, path: &str, bytes: &[u8]) {
        let name = format!("qmk_firmware-master/{path}");
        let header = header(EntryType::Regular, bytes.len() as u64);
        self.add(header, name.as_bytes(), bytes);
    }

    /// A file of zeros.
    fn large_file(&mut self, path: &str, size: u64) {
        let name = format!("qmk_firmware-master/{path}");
        let header = header(EntryType::Regular, size);
        self.add(header, name.as_bytes(), io::Read::take(io::repeat(0), size));
    }

    fn finish(self) -> Vec<u8> {
        self.0.into_inner().unwrap().finish().unwrap()
    }
}

fn header(kind: EntryType, size: u64) -> Header {
    let mut header = Header::new_ustar();
    header.set_entry_type(kind);
    header.set_size(size);
    header.set_mode(0o664);
    header.set_mtime(TIME);
    header
}

/// An archive with one board.
fn small_archive(board: &[u8]) -> Vec<u8> {
    let mut packer = Packer::new(COMMIT, TIME);
    packer.file(BOARD, board);
    packer.finish()
}

fn paths(archive: &Archive) -> Vec<&str> {
    archive.paths().collect()
}

#[test]
fn only_files_about_keyboards_are_kept() {
    let mut packer = Packer::new(COMMIT, TIME);
    let folder = header(EntryType::Directory, 0);
    packer.add(folder, b"qmk_firmware-master/", io::empty());
    let kept = [
        "keyboards/board/info.json",
        "keyboards/board/keymaps/default/keymap.json",
        "keyboards/maker/board/keyboard.json",
        "keyboards/maker/board/rev1/info.json",
        "keyboards/maker/board/rev1/keymaps/default/keymap.c",
        "layouts/default/60_ansi/default_60_ansi/keymap.c",
        "layouts/default/60_ansi/info.json",
        "layouts/default/ortho_4x12/default_ortho_4x12/keymap.json",
    ];
    for path in kept.iter().rev() {
        packer.file(path, path.as_bytes());
    }
    for path in [
        "info.json",
        "keyboards/board/board.c",
        "keyboards/board/config.h",
        "keyboards/board/keymaps/default/config.h",
        "keyboards/board/keymaps/other/keymap.c",
        "keyboards/board/my-info.json",
        "layouts/default/60_ansi/layout.json",
        "layouts/default/60_ansi/other/keymap.c",
        "layouts/default/info.json",
        "lib/keyboards/board/info.json",
    ] {
        packer.file(path, b"{}");
    }
    let archive = Archive::read(&*packer.finish()).unwrap();
    assert_eq!(paths(&archive), kept);
    for path in kept {
        assert_eq!(archive.file(path), Some(path.as_bytes()));
    }
    assert_eq!(archive.file("info.json"), None);
    assert_eq!(archive.commit(), COMMIT);
    assert_eq!(archive.date(), "2026-12-21");
}

/// Names of more than 100 bytes stand in a header of their own.
#[test]
fn long_paths_are_whole() {
    let path = format!("keyboards/maker/{}/keyboard.json", "long".repeat(50));
    let name = format!("qmk_firmware-master/{path}");
    let mut packer = Packer::new(COMMIT, TIME);
    let field = [("path", name.as_bytes())];
    packer.0.append_pax_extensions(field).unwrap();
    packer.file("shortened", b"{}");
    let archive = Archive::read(&*packer.finish()).unwrap();
    assert_eq!(paths(&archive), [path]);
}

#[test]
fn odd_entries_are_passed_over() {
    let mut packer = Packer::new(COMMIT, TIME);
    for kind in [EntryType::Symlink, EntryType::Link] {
        let mut link = header(kind, 0);
        link.set_link_name("/etc/passwd").unwrap();
        let name = b"qmk_firmware-master/keyboards/link/info.json";
        packer.add(link, name, io::empty());
    }
    let names: [&[u8]; 7] = [
        b"qmk_firmware-master/keyboards/../../info.json",
        b"qmk_firmware-master/keyboards//info.json",
        b"qmk_firmware-master/keyboards/./info.json",
        b"qmk_firmware-master/keyboards/\x1b[2J/info.json",
        b"qmk_firmware-master/keyboards/..\\up/info.json",
        b"qmk_firmware-master/keyboards/\xff/info.json",
        b"info.json",
    ];
    for name in names {
        packer.add(header(EntryType::Regular, 2), name, &b"{}"[..]);
    }
    packer.file(BOARD, b"{}");
    let archive = Archive::read(&*packer.finish()).unwrap();
    assert_eq!(paths(&archive), [BOARD]);
}

#[test]
fn files_that_are_too_large_are_passed_over() {
    let mut packer = Packer::new(COMMIT, TIME);
    packer.large_file("keyboards/huge/info.json", 4 * MEGABYTE + 1);
    packer.large_file("keyboards/large/info.json", 4 * MEGABYTE);
    let archive = Archive::read(&*packer.finish()).unwrap();
    assert_eq!(paths(&archive), ["keyboards/large/info.json"]);
}

/// The reason why an archive is refused.
fn refusal(bytes: &[u8]) -> String {
    Archive::read(bytes).unwrap_err().to_string()
}

#[test]
fn an_archive_without_an_end_is_refused() {
    let mut packer = Packer::new(COMMIT, TIME);
    packer.file(BOARD, b"{}");
    packer.large_file("video.mp4", 400 * MEGABYTE);
    let bytes = packer.finish();
    // That much would be no trouble to download.
    assert!(bytes.len() < 4_000_000, "{} bytes", bytes.len());
    assert_eq!(refusal(&bytes), "there are more than 400 MB in it");
}

#[test]
fn an_archive_that_is_not_whole_is_refused() {
    let whole = small_archive(b"{}");
    Archive::read(&*whole).unwrap();
    // Also if only the checksum at the end is missing.
    for length in [0, 5, whole.len() / 2, whole.len() - 1] {
        assert!(Archive::read(&whole[..length]).is_err(), "{length} bytes");
    }
    let mut changed = whole.clone();
    let checksum = changed.len() - 8;
    changed[checksum] ^= 1;
    assert!(Archive::read(&*changed).is_err());
}

#[test]
fn other_files_are_refused() {
    assert_eq!(refusal(b"<!DOCTYPE html>"), "invalid gzip header");
    let mut packer = Packer::new(COMMIT, TIME);
    packer.file("readme.md", b"Something else");
    assert_eq!(refusal(&packer.finish()), "there are no keyboards in it");
}

#[test]
fn a_commit_is_a_number() {
    let mut packer = Packer::new("\x1b[2J not one", TIME);
    packer.file(BOARD, b"{}");
    let archive = Archive::read(&*packer.finish()).unwrap();
    assert_eq!(archive.commit(), "");
}

#[test]
fn the_date_is_the_day_in_utc() {
    for (time, date) in [
        (0, "1970-01-01"),
        (951_782_399, "2000-02-28"),
        (951_782_400, "2000-02-29"),
        (951_868_800, "2000-03-01"),
        (1_735_689_599, "2024-12-31"),
        (1_735_689_600, "2025-01-01"),
        (4_107_542_399, "2100-02-28"),
        (4_107_542_400, "2100-03-01"),
    ] {
        let mut packer = Packer::new(COMMIT, time);
        packer.file(BOARD, b"{}");
        let archive = Archive::read(&*packer.finish()).unwrap();
        assert_eq!(archive.date(), date);
    }
}

#[cfg(unix)]
mod curl {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::thread;

    use fusio_core::qmk::archive::{Cache, Event};
    use fusio_core::{Diagnostic, FusioError};
    use tempfile::TempDir;

    use super::*;

    /// Sends the file `answer` that is next to it. If there is a file `error`, it fails half-way
    /// and says what is in that. `calls` gets its arguments. If there is a file `runs`, it ends when
    /// so many have sent all, or after some seconds.
    const FAKE_CURL: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$@" >> "$here/calls"
if [ -e "$here/error" ]; then
    echo half
    cat "$here/error" >&2
    exit 22
fi
cat "$here/answer"
if [ -e "$here/runs" ]; then
    echo "$$" >> "$here/sent"
    tries=0
    while [ "$(wc -l < "$here/sent")" -lt "$(cat "$here/runs")" ] && [ $tries -lt 500 ]; do
        sleep 0.01
        tries=$((tries + 1))
    done
fi
"#;

    const ADDRESS: &str = "https://codeload.github.com/qmk/qmk_firmware/tar.gz/refs/heads/master";

    /// A cache folder that is not there yet, and a folder with a curl.
    struct Desk {
        folder: TempDir,
        cache: Cache,
    }

    impl Desk {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let programs = folder.path().join("bin");
            fs::create_dir(&programs).unwrap();
            let desk = Self {
                cache: Cache {
                    folder: folder.path().join("caches/fusio"),
                    programs: programs.into(),
                },
                folder,
            };
            // Another process does it: a program cannot be run while somebody has it open to write,
            // and what the other tests start at that moment would have it open as well.
            fs::write(desk.path("program"), FAKE_CURL).unwrap();
            let mut install = Command::new("install");
            install.args(["-m", "755"]);
            install.arg(desk.path("program")).arg(desk.path("bin/curl"));
            assert!(install.status().unwrap().success());
            desk
        }

        fn path(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        /// What curl gets from now on.
        fn answer(&self, bytes: &[u8]) {
            fs::write(self.path("bin/answer"), bytes).unwrap();
        }

        /// The arguments of curl since the last time, a line for each run.
        fn calls(&self) -> String {
            let calls = fs::read_to_string(self.path("bin/calls")).unwrap_or_default();
            let _ = fs::remove_file(self.path("bin/calls"));
            calls
        }

        /// Open the archive. Returns what is said about its board, and whether it was fetched.
        fn open(&self, refresh: bool) -> (String, bool) {
            let mut events = Vec::new();
            let archive = self
                .cache
                .open(refresh, &mut |event| events.push(event.clone()))
                .unwrap();
            assert_eq!(self.calls().lines().count(), events.len(), "{events:?}");
            for event in &events {
                let Event::Fetching { address, megabytes } = event;
                assert_eq!((*address, *megabytes), (ADDRESS, 15));
            }
            let board = archive.file(BOARD).unwrap().to_vec();
            (String::from_utf8(board).unwrap(), !events.is_empty())
        }

        fn fail(&self, refresh: bool) -> Diagnostic {
            let result = self.cache.open(refresh, &mut |_| {});
            self.calls();
            match result {
                Err(FusioError::External(diagnostic)) => diagnostic,
                other => panic!("{other:?}"),
            }
        }

        /// The names of the files in the cache folder.
        fn cached(&self) -> Vec<String> {
            let files = fs::read_dir(&self.cache.folder).unwrap();
            files
                .map(|file| file.unwrap().file_name().into_string().unwrap())
                .collect()
        }
    }

    #[test]
    fn the_archive_is_fetched_once() {
        let desk = Desk::new();
        desk.answer(&small_archive(b"old"));
        assert_eq!(desk.open(false), ("old".to_owned(), true));
        assert_eq!(desk.cached(), ["qmk_firmware.tar.gz"]);
        let kept = fs::read(desk.cache.file()).unwrap();
        assert_eq!(kept, small_archive(b"old"));

        desk.answer(&small_archive(b"new"));
        assert_eq!(desk.open(false), ("old".to_owned(), false));
        assert_eq!(desk.open(true), ("new".to_owned(), true));
        assert_eq!(desk.open(false), ("new".to_owned(), false));
        assert_eq!(desk.cached(), ["qmk_firmware.tar.gz"]);
    }

    #[test]
    fn curl_only_takes_so_much_and_only_over_https() {
        let desk = Desk::new();
        desk.answer(&small_archive(b"{}"));
        desk.cache.open(false, &mut |_| {}).unwrap();
        let options = "--silent --show-error --fail --location --proto =https \
                       --max-filesize 100000000 --connect-timeout 15 --max-time 300";
        assert_eq!(desk.calls(), format!("{options} {ADDRESS}\n"));
    }

    #[test]
    fn a_download_that_fails_leaves_the_old_one() {
        let desk = Desk::new();
        let words = "curl: (22) The requested URL returned error: 503";
        fs::write(desk.path("bin/error"), words).unwrap();
        let message = format!("{ADDRESS} could not be fetched: {words}");
        let failed = Diagnostic::new("", "", "download-failed", message);
        assert_eq!(desk.fail(false), failed);
        assert!(desk.cached().is_empty(), "{:?}", desk.cached());

        fs::remove_file(desk.path("bin/error")).unwrap();
        desk.answer(&small_archive(b"old"));
        desk.open(false);
        fs::write(desk.path("bin/error"), words).unwrap();
        assert_eq!(desk.fail(true), failed);
        assert_eq!(desk.open(false), ("old".to_owned(), false));
        assert_eq!(desk.cached(), ["qmk_firmware.tar.gz"]);

        // One that says nothing.
        fs::write(desk.path("bin/error"), "").unwrap();
        let problem = desk.fail(true);
        assert!(problem.message.ends_with("curl failed (exit status: 22)"));

        // One that says more than a pipe can hold, and than anybody reads: the start is enough.
        let words = "curl: (22) ".to_owned() + &"No. ".repeat(100_000);
        fs::write(desk.path("bin/error"), &words).unwrap();
        let problem = desk.fail(true);
        assert!(problem.message.ends_with(words[..10_000].trim()));
    }

    #[test]
    fn two_at_once_do_not_disturb_each_other() {
        let desk = Desk::new();
        desk.answer(&small_archive(b"{}"));
        fs::write(desk.path("bin/runs"), "2").unwrap();
        let fetch = || desk.cache.open(true, &mut |_| {}).unwrap();
        let (one, other) = thread::scope(|scope| {
            let one = scope.spawn(fetch);
            let other = fetch();
            (one.join().unwrap(), other)
        });
        assert_eq!(one, other);
        assert_eq!(desk.calls().lines().count(), 2);
        assert_eq!(desk.cached(), ["qmk_firmware.tar.gz"]);
        assert_eq!(fs::read(desk.cache.file()).unwrap(), small_archive(b"{}"));
    }

    #[test]
    fn a_wrong_answer_leaves_the_old_one() {
        let desk = Desk::new();
        desk.answer(&small_archive(b"old"));
        desk.open(false);
        desk.answer(b"<!DOCTYPE html>");
        let problem = desk.fail(true);
        assert_eq!(problem.code, "bad-archive");
        assert!(problem.message.contains(ADDRESS), "{problem}");
        assert!(problem.message.contains("invalid gzip header"), "{problem}");
        assert_eq!(desk.open(false), ("old".to_owned(), false));
        assert_eq!(desk.cached(), ["qmk_firmware.tar.gz"]);
    }

    #[test]
    fn a_bad_file_in_the_cache_is_named() {
        let desk = Desk::new();
        fs::create_dir_all(&desk.cache.folder).unwrap();
        let whole = small_archive(b"{}");
        fs::write(desk.cache.file(), &whole[..whole.len() / 2]).unwrap();
        let problem = desk.fail(false);
        assert_eq!(problem.code, "bad-archive");
        assert_eq!(problem.file, desk.cache.file().to_str().unwrap());
        assert!(problem.message.contains("--refresh"), "{problem}");
        // It may be somebody's own, so it is not replaced without a word.
        assert_eq!(fs::read(desk.cache.file()).unwrap().len(), whole.len() / 2);
        desk.answer(&whole);
        assert_eq!(desk.open(true), ("{}".to_owned(), true));
    }

    #[test]
    fn without_curl_the_file_can_be_put_there_by_hand() {
        let desk = Desk::new();
        fs::remove_file(desk.path("bin/curl")).unwrap();
        let problem = desk.fail(false);
        assert_eq!(problem.code, "missing-curl");
        let file = desk.cache.file();
        for part in [ADDRESS, file.to_str().unwrap()] {
            assert!(problem.message.contains(part), "{problem}");
        }
        fs::create_dir_all(&desk.cache.folder).unwrap();
        fs::write(file, small_archive(b"by hand")).unwrap();
        assert_eq!(desk.open(false), ("by hand".to_owned(), false));
    }
}
