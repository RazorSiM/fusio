//! QMK's repository as one archive: fetched once with curl, kept as it is, and read from there.
//!
//! [`Cache::open`] does all of that. The archive is somebody else's data. It is read as a stream
//! that may only be so long, what is in it is never written to disk, and its names are never used as
//! paths there.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{self, Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use flate2::read::GzDecoder;

use crate::process::quiet;
use crate::{Diagnostic, FusioError};

/// Where GitHub makes an archive of the newest state.
const ADDRESS: &str = "https://codeload.github.com/qmk/qmk_firmware/tar.gz/refs/heads/master";
/// About how large it is, in megabytes. GitHub does not say so before it sends it.
pub const MEGABYTES: u32 = 15;
/// Its name in the cache folder.
const FILE: &str = "qmk_firmware.tar.gz";

/// The most that is fetched, more than six times what there is.
const LARGEST_DOWNLOAD: u64 = 100_000_000;
/// The most that is unpacked, more than three times what there is.
const LARGEST_ARCHIVE: u64 = 400_000_000;
/// The most that a file may have. The largest description of a keyboard has a twentieth of it.
const LARGEST_FILE: u64 = 4_000_000;

/// How many fetches this process has begun: several can run at once, and each has a file of its own.
static FETCHES: AtomicU64 = AtomicU64::new(0);

/// The files of QMK's repository that say something about keyboards, kept in memory.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Archive {
    /// The commit that it is of.
    commit: String,
    /// The day of that commit, `2026-12-21`.
    date: String,
    /// By their paths from the root of the repository, `keyboards/maker/board/info.json`.
    files: BTreeMap<String, Vec<u8>>,
}

impl Archive {
    /// One of these files, by their paths from the root of the repository.
    #[must_use]
    pub fn from_files(
        commit: &str,
        date: &str,
        files: impl IntoIterator<Item = (String, Vec<u8>)>,
    ) -> Self {
        Self {
            commit: commit.to_owned(),
            date: date.to_owned(),
            files: files.into_iter().collect(),
        }
    }

    /// Read a `.tar.gz` that GitHub has made of the repository, and keep the files that say
    /// something about keyboards.
    ///
    /// Everything else in it is passed over, and so are links, files of more than 4 MB, and names
    /// that lead somewhere else. It is an error if the archive is not whole, has more than 400 MB
    /// in it, or has no keyboards.
    pub fn read(stream: impl Read) -> io::Result<Self> {
        let mut archive = Self::default();
        let mut tar = tar::Archive::new(Limited {
            stream: GzDecoder::new(stream),
            left: LARGEST_ARCHIVE,
        });
        for entry in tar.entries()? {
            let mut entry = entry?;
            // GitHub gives everything in it the time of the commit.
            if let (true, Ok(time)) = (archive.date.is_empty(), entry.header().mtime()) {
                archive.date = day_of(time);
            }
            if entry.size() > LARGEST_FILE {
                continue;
            }
            let kind = entry.header().entry_type();
            if kind.is_pax_global_extensions() && archive.commit.is_empty() {
                archive.commit = commit_in(&mut entry)?.unwrap_or_default();
            } else if kind.is_file()
                && let Some(path) = wanted(&entry.path_bytes())
            {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                archive.files.insert(path, bytes);
            }
        }
        // What comes after the last file ends with the checksum, which tells whether all is there.
        io::copy(&mut tar.into_inner(), &mut io::sink())?;
        if archive.files.is_empty() {
            return Err(io::Error::other("there are no keyboards in it"));
        }
        Ok(archive)
    }

    /// The commit that it is of. Empty if the archive does not say.
    #[must_use]
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The day of that commit in UTC, such as `2026-12-21`.
    #[must_use]
    pub fn date(&self) -> &str {
        &self.date
    }

    /// What is in a file, `None` if there is no such file.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }

    /// The paths of all files, sorted.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }
}

/// A stream that fails when it goes on for too long.
struct Limited<R> {
    stream: R,
    left: u64,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.stream.read(buffer)?;
        let left = self.left.checked_sub(count as u64);
        self.left = left.ok_or_else(|| {
            let most = LARGEST_ARCHIVE / 1_000_000;
            io::Error::other(format!("there are more than {most} MB in it"))
        })?;
        Ok(count)
    }
}

/// The commit in the header that git puts before all files.
fn commit_in(header: &mut tar::Entry<impl Read>) -> io::Result<Option<String>> {
    let Some(fields) = header.pax_extensions()? else {
        return Ok(None);
    };
    let mut fields = fields.filter_map(Result::ok);
    let comment = fields.find(|field| field.key_bytes() == b"comment");
    let commit = comment.and_then(|field| field.value().ok().map(str::to_owned));
    // It is shown to people, so it has to be one.
    Ok(commit.filter(|commit| commit.bytes().all(|byte| byte.is_ascii_hexdigit())))
}

/// The path from the root of the repository, if it is of a file that says something about
/// keyboards. In the archive, all is in a folder with a name of GitHub's.
fn wanted(name: &[u8]) -> Option<String> {
    let (_, path) = str::from_utf8(name).ok()?.split_once('/')?;
    let parts: Vec<_> = path.split('/').collect();
    let is_wanted = match *parts.as_slice() {
        ["keyboards", .., "info.json" | "keyboard.json"]
        | [
            "keyboards",
            ..,
            "keymaps",
            "default",
            "keymap.c" | "keymap.json",
        ]
        | ["layouts", "default", _, "info.json"] => true,
        ["layouts", "default", _, keymap, "keymap.c" | "keymap.json"] => {
            keymap.starts_with("default_")
        }
        _ => false,
    };
    let is_odd = parts.iter().any(|part| ["", ".", ".."].contains(part))
        || path.contains(|c: char| c.is_control() || c == '\\');
    (is_wanted && !is_odd).then(|| path.to_owned())
}

/// The day of a time in seconds since 1970, in UTC.
fn day_of(seconds: u64) -> String {
    // With years that begin in March, the leap day is the last one, and the months before it repeat
    // every 153 days. After 400 years, or 146,097 days, everything repeats.
    let since_year_0 = seconds / 86_400 + 719_468;
    let (cycles, day) = (since_year_0 / 146_097, since_year_0 % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let months = (5 * day + 2) / 153;
    let day = day - (153 * months + 2) / 5 + 1;
    let month = if months < 10 { months + 3 } else { months - 9 };
    let year = 400 * cycles + year + u64::from(month < 3);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Where the archive is kept, and where curl is looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cache {
    /// The folder that the archive is in, or will be.
    pub folder: PathBuf,
    /// The folders with programs, written as in the variable `PATH`.
    pub programs: OsString,
}

/// What takes time while an archive is opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The archive is being fetched, with about so many megabytes.
    Fetching {
        address: &'static str,
        megabytes: u32,
    },
}

impl Cache {
    /// Fusio's folder among the caches of this system, and the programs on the `PATH`.
    pub fn of_this_system() -> Result<Self, FusioError> {
        let folder = cache_folder(env::consts::OS, |name| env::var_os(name)).ok_or_else(|| {
            let variable = if cfg!(windows) {
                "LOCALAPPDATA"
            } else {
                "HOME"
            };
            FusioError::runtime(format!(
                "there is no folder to keep QMK's repository in: set the variable {variable}"
            ))
        })?;
        Ok(Self {
            folder,
            programs: env::var_os("PATH").unwrap_or_default(),
        })
    }

    /// The archive's file, which may not be there yet.
    #[must_use]
    pub fn file(&self) -> PathBuf {
        self.folder.join(FILE)
    }

    /// Read the archive. It is fetched first if it is not there, or if a `refresh` is asked for.
    /// When that fails, the one that was there stays.
    ///
    /// The listener hears what goes on in the meantime.
    pub fn open(
        &self,
        refresh: bool,
        listener: &mut dyn FnMut(&Event),
    ) -> Result<Archive, FusioError> {
        let file = self.file();
        if refresh || !file.is_file() {
            return self.fetch(LARGEST_DOWNLOAD, listener);
        }
        read_file(&file).map_err(|error| {
            let message = format!(
                "this is not QMK's repository as GitHub packs it ({error}): fetch it again with \
                 `--refresh`"
            );
            failure(file.display().to_string(), "bad-archive", message)
        })
    }

    /// Fetch the archive, and keep it if it can be read. It may only have so many bytes.
    fn fetch(&self, most: u64, listener: &mut dyn FnMut(&Event)) -> Result<Archive, FusioError> {
        let curl = self.find_curl()?;
        fs::create_dir_all(&self.folder).map_err(|error| FusioError::io(&self.folder, error))?;
        let number = FETCHES.fetch_add(1, Ordering::Relaxed);
        let name = format!(".{FILE}.{}.{number}.tmp", process::id());
        let beside = Unfinished(self.folder.join(name));
        listener(&Event::Fetching {
            address: ADDRESS,
            megabytes: MEGABYTES,
        });
        download(&curl, &beside.0, most)?;
        let archive = read_file(&beside.0).map_err(|error| {
            let message = format!(
                "what came from {ADDRESS} is not QMK's repository as GitHub packs it ({error})"
            );
            failure("", "bad-archive", message)
        })?;
        let file = self.file();
        fs::rename(&beside.0, &file).map_err(|error| FusioError::io(&file, error))?;
        Ok(archive)
    }

    fn find_curl(&self) -> Result<PathBuf, FusioError> {
        let name = format!("curl{}", env::consts::EXE_SUFFIX);
        let mut files = env::split_paths(&self.programs).map(|folder| folder.join(&name));
        files.find(|file| file.is_file()).ok_or_else(|| {
            let message = format!(
                "curl is not installed, or not on the PATH, and Fusio fetches QMK's repository \
                 with it: install it, or download {ADDRESS} yourself and save it as {}",
                self.file().display()
            );
            failure("", "missing-curl", message)
        })
    }
}

/// Have curl send the archive, and write it into a file. It is an error if more bytes come than
/// `most`.
///
/// curl gets that limit as well, but GitHub does not say beforehand how much it sends, and only from
/// 8.4.0 on does curl count what comes. So it is counted here.
fn download(curl: &Path, file: &Path, most: u64) -> Result<(), FusioError> {
    let failed = |reason: &str| {
        let message = format!("{ADDRESS} could not be fetched: {reason}");
        failure("", "download-failed", message)
    };
    let cannot_run = |error| FusioError::io(curl, error);
    let cannot_write = |error| FusioError::io(file, error);
    let mut kept = File::create(file).map_err(cannot_write)?;
    let (answer, output) = io::pipe().map_err(cannot_run)?;
    let (errors, error_output) = io::pipe().map_err(cannot_run)?;
    let child = quiet(curl)
        .args(["--silent", "--show-error", "--fail", "--location"])
        .args(["--proto", "=https", "--max-filesize", &most.to_string()])
        .args(["--connect-timeout", "15", "--max-time", "300", ADDRESS])
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(error_output)
        .spawn()
        .map_err(cannot_run)?;
    let mut curl = Running(child);
    // curl stands still while one of the pipes is full, so both are read at once.
    let words = thread::spawn(move || first_words(errors));
    // One byte more than there may be says that there are more.
    let size = io::copy(&mut answer.take(most + 1), &mut kept);
    let status = match size {
        Ok(size) if size <= most => Some(curl.0.wait()),
        _ => None,
    };
    // Whatever came of it, curl has ended after this, and so has what it says.
    drop(curl);
    let words = words.join().unwrap_or_default();
    size.map_err(cannot_write)?;
    let Some(status) = status else {
        let most = most / 1_000_000;
        return Err(failed(&format!(
            "more than {most} MB came, and it has about {MEGABYTES}"
        )));
    };
    let status = status.map_err(cannot_run)?;
    if status.success() {
        return Ok(());
    }
    Err(match String::from_utf8_lossy(&words).trim() {
        "" => failed(&format!("curl failed ({status})")),
        words => failed(words),
    })
}

/// What a program says at first, which is all that anybody reads. The rest is only taken off its
/// hands: it would stand still otherwise.
fn first_words(mut errors: impl Read) -> Vec<u8> {
    const MOST: u64 = 10_000;
    let mut words = Vec::new();
    let _ = errors.by_ref().take(MOST).read_to_end(&mut words);
    let _ = io::copy(&mut errors, &mut io::sink());
    words
}

/// curl while it runs. It does not outlive this.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        // Neither does anything if it has ended by itself.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A file that is only there for a while: it goes when this does, unless it has another name then.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn read_file(file: &Path) -> io::Result<Archive> {
    Archive::read(File::open(file)?)
}

/// Fusio's folder among the caches of a system. There is none if the environment does not say where
/// those are.
fn cache_folder(system: &str, variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    // A relative path would be another folder each time.
    let folder = |name| {
        let folder = variable(name).map(PathBuf::from);
        folder.filter(|folder| folder.is_absolute())
    };
    let caches = match system {
        "windows" => folder("LOCALAPPDATA")?,
        "macos" => folder("HOME")?.join("Library/Caches"),
        _ => match folder("XDG_CACHE_HOME") {
            Some(caches) => caches,
            None => folder("HOME")?.join(".cache"),
        },
    };
    Some(caches.join("fusio"))
}

fn failure(file: impl Into<String>, code: &'static str, message: String) -> FusioError {
    FusioError::External(Diagnostic::new(file, "", code, message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_has_its_own_place_for_caches() {
        let root = env::temp_dir();
        let at = |system: &str, variables: &[(&str, &str)]| {
            let folder = cache_folder(system, |name| {
                let (_, folder) = variables.iter().find(|(known, _)| *known == name)?;
                // One that starts with a dot stays relative.
                let is_relative = folder.starts_with('.');
                Some(if is_relative {
                    folder.into()
                } else {
                    root.join(folder).into()
                })
            })?;
            Some(folder.strip_prefix(&root).unwrap().to_owned())
        };
        let all = [
            ("HOME", "me"),
            ("XDG_CACHE_HOME", "caches"),
            ("LOCALAPPDATA", "local"),
        ];
        let is = |path: &str| Some(PathBuf::from(path));
        assert_eq!(at("linux", &all), is("caches/fusio"));
        assert_eq!(at("linux", &all[..1]), is("me/.cache/fusio"));
        assert_eq!(at("macos", &all), is("me/Library/Caches/fusio"));
        assert_eq!(at("windows", &all), is("local/fusio"));

        let relative = [("HOME", "me"), ("XDG_CACHE_HOME", "./caches")];
        assert_eq!(at("linux", &relative), is("me/.cache/fusio"));
        for system in ["linux", "macos", "windows"] {
            assert_eq!(at(system, &[]), None);
        }
    }

    /// Curls that are shell scripts, and take no notice of `--max-filesize`, as old ones do if the
    /// server does not say how much it sends.
    #[cfg(unix)]
    mod curl {
        use std::process::Command;

        use tempfile::TempDir;

        use super::*;

        /// Fetch from a curl that does this. Returns what is wrong then.
        fn problem(desk: &TempDir, does: &str, most: u64) -> Diagnostic {
            let path = |name: &str| desk.path().join(name);
            let cache = Cache {
                folder: path("cache"),
                programs: path("").into(),
            };
            fs::write(path("script"), format!("#!/bin/sh\n{does}\n")).unwrap();
            // Another process makes the program: nobody can run one that somebody has open to write.
            let mut install = Command::new("install");
            install.args(["-m", "755"]);
            install.arg(path("script")).arg(path("curl"));
            assert!(install.status().unwrap().success());
            let result = cache.fetch(most, &mut |_| {});
            let left = fs::read_dir(&cache.folder).unwrap().count();
            assert_eq!(left, 0, "files are left");
            match result {
                Err(FusioError::External(problem)) => problem,
                other => panic!("{other:?}"),
            }
        }

        #[test]
        fn more_than_there_can_be_is_refused() {
            let desk = tempfile::tempdir().unwrap();
            let sends = "head -c 1000000 /dev/zero";
            // All of it has come, and it is no archive.
            assert_eq!(problem(&desk, sends, 1_000_000).code, "bad-archive");
            assert_eq!(problem(&desk, sends, 999_999).code, "download-failed");
        }

        #[test]
        fn a_curl_that_never_stops_is_stopped() {
            let desk = tempfile::tempdir().unwrap();
            let pid = desk.path().join("pid");
            let sends = format!("echo $$ > '{}'; exec yes", pid.display());
            let problem = problem(&desk, &sends, 2_000_000);
            assert_eq!(problem.code, "download-failed");
            let reason = "could not be fetched: more than 2 MB came, and it has about 15";
            assert!(problem.message.ends_with(reason), "{problem}");
            // Nothing has this number any more, not even a process that nobody has waited for.
            let mut signal = Command::new("sh");
            signal.args(["-c", "kill -0 \"$(cat \"$0\")\""]).arg(&pid);
            assert!(!signal.output().unwrap().status.success());
        }
    }
}
