//! A project that is open: its files in memory, those on disk, and keeping the two the same.
//!
//! Others work on the files at the same time: an editor, git, `fusio` or an AI agent. So
//!
//! - only files that were changed here are written, whole or not at all;
//! - what was written here is not taken for somebody else's change, by its content and not by time;
//! - what others change is a step that can be taken back, all files of one moment together;
//! - while something is dragged, neither side touches the other;
//! - of a file that cannot be read any more, the last good version stays on screen. Nothing writes
//!   that file until it is right again, as that would lose the part that cannot be read;
//! - a file that was made here goes when its making is taken back, unless somebody has changed it;
//! - if a file has changed on both sides, that on disk counts, and the change here is a step back.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::schema::{LayoutFile, LayoutRef, LocaleRef};
use fusio_core::{Diagnostic, FusioError, files};

use crate::compiled::{Compiled, compile_after};
use crate::disk::{self, Content, FileRole, OnDisk, hash, is_locale_path, kit_id, read_file};
use crate::draft::{FileRef, ProjectDraft};
use crate::edit::{Edit, EditError};
use crate::history::History;
use crate::watch::Change;

/// A project that is open.
#[derive(Debug, Clone)]
pub struct Project {
    folder: PathBuf,
    history: History,
    disk: OnDisk,
    /// Files that have changed on disk while something was dragged.
    waiting: BTreeSet<String>,
    /// Whether anything else may have changed as well meanwhile.
    is_all_waiting: bool,
    /// Files that were not there before they were written here.
    created: BTreeSet<String>,
    /// Those of them whose making was taken back.
    unmade: BTreeSet<String>,
}

/// What has changed on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reloaded {
    /// The files whose new version counts now, or that are gone.
    pub files: Vec<String>,
    /// Those of them that had a change here which was not saved yet. It is a step back now.
    pub over: Vec<String>,
    /// The files that cannot be read any more, or are right again.
    pub broken: Vec<String>,
    /// Whether icons, novelties, fonts or anything else that is no JSON of the project's may have
    /// changed: then everything has to be drawn again.
    pub assets: bool,
}

impl Reloaded {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What came of saving.
#[derive(Debug, Default)]
pub struct Saved {
    pub written: Vec<String>,
    /// What others had changed in the meantime, and was not written over.
    pub reloaded: Reloaded,
    /// What could not be written. It is still unsaved.
    pub failed: Vec<(String, FusioError)>,
}

impl Project {
    /// Open the project in a folder, or that `keyset.json` is the main file of.
    #[must_use]
    pub fn open(project: &Path) -> Self {
        let folder = match project.parent() {
            Some(folder) if project.ends_with(KEYSET_FILE) => folder,
            _ => project,
        };
        // Its files are told by their paths from there, whatever the working folder is later.
        let folder = disk::real(folder);
        let disk = disk::read(&folder);
        Self {
            history: History::new(disk.draft.clone()),
            folder,
            disk,
            waiting: BTreeSet::new(),
            is_all_waiting: false,
            created: BTreeSet::new(),
            unmade: BTreeSet::new(),
        }
    }

    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The path of a file from the project's folder, with `/` between the parts, if it is in there.
    /// Somebody may have come to it by a link.
    #[must_use]
    pub fn inside(&self, file: &Path) -> Option<String> {
        let folder = disk::real(file.parent()?);
        let file = folder.join(file.file_name()?);
        let own = file.strip_prefix(&self.folder).ok()?;
        let parts = own.iter().map(|part| part.to_str());
        Some(parts.collect::<Option<Vec<_>>>()?.join("/"))
    }

    /// Its files as they are here.
    #[must_use]
    pub fn now(&self) -> &ProjectDraft {
        self.history.now()
    }

    #[must_use]
    pub fn history(&self) -> &History {
        &self.history
    }

    /// What tells whether the project's files are the same as at another time.
    #[must_use]
    pub fn mark(&self) -> String {
        let files = self.named().into_iter().map(|path| {
            let hash = self.disk.hashes.get(&path).copied().unwrap_or_default();
            [&hash[..], path.as_bytes()].concat()
        });
        disk::hex(&hash(&files.collect::<Vec<_>>().concat()))
    }

    /// What the files come to.
    pub fn compile(&self) -> Result<Compiled, FusioError> {
        self.compile_after(&Compiled::default())()
    }

    /// The same, sooner, while something is dragged that was at another place `before`. It is about how
    /// everything is now, whenever and wherever it is called.
    pub fn compile_after(
        &self,
        before: &Compiled,
    ) -> impl FnOnce() -> Result<Compiled, FusioError> + Send + use<> {
        let now = self.now().files();
        // Without a version of its own here, a broken file is read from disk and tells it itself.
        let broken = self.disk.broken.iter();
        let broken = broken.filter(|(path, _)| now.contains_key(*path));
        let broken: Vec<Diagnostic> = broken.flat_map(|(_, problems)| problems.clone()).collect();
        let (folder, draft, before) = (self.folder.clone(), self.now().clone(), before.clone());
        move || compile_after(&folder, &draft, broken, &before)
    }

    // -------------------------------------------------------------------------------- changing

    /// Make a change, as one step.
    pub fn edit(&mut self, edit: &Edit) -> Result<(), EditError> {
        self.stop();
        let seen = self.check(edit)?;
        self.history.edit(edit)?;
        self.see_again(seen);
        Ok(())
    }

    /// Show a change that is not decided yet, see [`History::edit_live`].
    pub fn edit_live(&mut self, edit: &Edit) -> Result<(), EditError> {
        let seen = self.check(edit)?;
        self.history.edit_live(edit)?;
        self.see_again(seen);
        Ok(())
    }

    /// Whether an edit would change files that nothing may write. Returns those of them that are not
    /// as they are known here: they are gone, or say already what they would.
    fn check(&self, edit: &Edit) -> Result<Vec<String>, EditError> {
        let before = self.history.before();
        let mut next = before.clone();
        edit.apply(&mut next)?;
        let files = before.files();
        let mut seen = Vec::new();
        for path in next.differs_from(before) {
            if self.is_locked(&path) {
                return Err(EditError::Locked(path));
            }
            // Nobody tells of a file that the project does not name.
            let is_known = !self.is_changed(&path) && !self.disk.broken.contains_key(&path);
            if files.contains_key(&path) || is_known {
                continue;
            }
            if self.folder.join(&path).exists() && !self.says(&path, next.files().get(&path)) {
                return Err(EditError::Taken {
                    kind: "file",
                    name: path,
                });
            }
            seen.push(path);
        }
        Ok(seen)
    }

    /// Know files as they are on disk now.
    fn see_again(&mut self, files: Vec<String>) {
        for path in files {
            let role = self.role_of(&path, self.now());
            self.disk.take_in_as(&self.folder, &path, role);
        }
    }

    /// Determine a file's role from the draft's keyset references, loaded maps, and path.
    fn role_of(&self, path: &str, draft: &ProjectDraft) -> FileRole {
        if kit_id(path).is_some() {
            return FileRole::Kit;
        }
        if let Some(keyset) = draft.keyset.as_deref() {
            let plain = files::plain(path);
            let is_ref = |file: &str| file == path || files::plain(file) == plain;
            if keyset
                .placements
                .iter()
                .any(|(_, p)| matches!(&p.locale, Some(LocaleRef::File(file)) if is_ref(file)))
            {
                return FileRole::Locale;
            }
            if keyset
                .placements
                .iter()
                .any(|(_, p)| matches!(&p.layout, LayoutRef::File(file) if is_ref(file)))
            {
                return FileRole::Layout;
            }
        }
        if draft.locales.contains_key(path) || self.disk.draft.locales.contains_key(path) {
            return FileRole::Locale;
        }
        if draft.layouts.contains_key(path) || self.disk.draft.layouts.contains_key(path) {
            return FileRole::Layout;
        }
        if is_locale_path(path) {
            FileRole::Locale
        } else {
            FileRole::Layout
        }
    }

    /// Whether a file on disk is written like this already.
    fn says(&self, path: &str, file: Option<&FileRef>) -> bool {
        let text = file.and_then(|file| file.text().ok());
        let on_disk = fs::read(self.folder.join(path)).ok();
        text.is_some_and(|text| on_disk.is_some_and(|bytes| bytes == text.as_bytes()))
    }

    /// Where a new layout can go: `layouts/<name>.json`, or with a number behind the name if another
    /// file is there. One that nothing uses and that says the same is taken again.
    #[must_use]
    pub fn layout_path(&self, name: &str, layout: &LayoutFile) -> String {
        let layout = Arc::new(layout.clone());
        let is_free = |path: &String| {
            !self.now().layouts.contains_key(path)
                && (!self.folder.join(path).exists()
                    || self.says(path, Some(&FileRef::Layout(&layout))))
        };
        let more = (2..).map(|n| format!("layouts/{name}-{n}.json"));
        let mut paths = std::iter::once(format!("layouts/{name}.json")).chain(more);
        paths.find(is_free).unwrap_or_default()
    }

    /// Where a new custom ISO locale can go: `locales/<name>.json`, or with a number behind the
    /// name if another file is there.
    #[must_use]
    pub fn locale_path(&self, name: &str, locale: &fusio_core::schema::LocaleFile) -> String {
        let locale = Arc::new(locale.clone());
        let is_free = |path: &String| {
            !self.now().locales.contains_key(path)
                && (!self.folder.join(path).exists()
                    || self.says(path, Some(&FileRef::Locale(&locale))))
        };
        let more = (2..).map(|n| format!("locales/{name}-{n}.json"));
        let mut paths = std::iter::once(format!("locales/{name}.json")).chain(more);
        paths.find(is_free).unwrap_or_default()
    }

    /// Keep the change that is going on, as one step. Then files count that have changed meanwhile.
    pub fn keep(&mut self, label: impl Into<String>) -> Reloaded {
        self.history.keep(label);
        self.catch_up()
    }

    /// Forget the change that is going on.
    pub fn stop(&mut self) -> Reloaded {
        self.history.stop();
        self.catch_up()
    }

    fn catch_up(&mut self) -> Reloaded {
        let waiting = std::mem::take(&mut self.waiting);
        if std::mem::take(&mut self.is_all_waiting) {
            return self.reload_all(waiting);
        }
        self.reload(waiting)
    }

    /// Take back the last step. A file that it made goes as well, when this is saved. While a change
    /// is going on it is that one, and then files count that have changed meanwhile. `None`: there is
    /// no step.
    pub fn undo(&mut self) -> Option<Reloaded> {
        if self.history.is_live() {
            return Some(self.stop());
        }
        let before: BTreeSet<String> = self.now().files().into_keys().collect();
        if !self.history.undo() {
            return None;
        }
        let now = self.now().files();
        let gone = before.iter().filter(|path| !now.contains_key(*path));
        let gone = gone.filter(|path| self.created.contains(*path)).cloned();
        let gone: Vec<String> = gone.collect();
        self.unmade.extend(gone);
        self.remember(&before);
        Some(Reloaded::default())
    }

    /// Make the step again that was taken back last. Whether there was one.
    pub fn redo(&mut self) -> bool {
        let before: BTreeSet<String> = self.now().files().into_keys().collect();
        let is_done = self.history.redo();
        self.remember(&before);
        is_done
    }

    /// After a step, look at the files that are back: while the project did not name them, nobody
    /// told of their changes. One that is not as it was known is no longer known.
    fn remember(&mut self, before: &BTreeSet<String>) {
        let now = self.now().files().into_keys();
        let back = now.filter(|path| !before.contains(path) && self.is_changed(path));
        for path in back.collect::<Vec<_>>() {
            self.disk.forget(&path);
        }
    }

    // ---------------------------------------------------------------------------------- saving

    /// The files that say something else here than on disk, and can be written.
    #[must_use]
    pub fn unsaved(&self) -> Vec<String> {
        let mut files = self.now().differs_from(&self.disk.draft);
        files.retain(|path| !self.disk.broken.contains_key(path));
        files
    }

    /// The files that nothing writes until they are right again.
    pub fn locked(&self) -> impl Iterator<Item = &str> {
        let named = self.named();
        let broken = self.disk.broken.keys().map(String::as_str);
        broken.filter(move |path| named.contains(*path))
    }

    fn is_locked(&self, path: &str) -> bool {
        self.disk.broken.contains_key(path) && self.named().contains(path)
    }

    /// The paths of the project's own files, whether they are there or not. One that was broken when
    /// the keyset named it is nobody's concern any more when it does not.
    fn named(&self) -> BTreeSet<String> {
        let mut named: BTreeSet<String> = self
            .now()
            .keyset
            .iter()
            .flat_map(|keyset| ProjectDraft::named(keyset))
            .chain([KEYSET_FILE.to_owned()])
            .collect();
        named.extend(self.now().locales.keys().cloned());
        named.extend(self.disk.draft.locales.keys().cloned());
        named.extend(
            self.disk
                .broken
                .keys()
                .filter(|path| is_locale_path(path))
                .cloned(),
        );
        named
    }

    /// Write what is unsaved. While something is dragged, nothing is.
    pub fn save(&mut self) -> Saved {
        let mut saved = Saved::default();
        if self.history.is_live() {
            return saved;
        }
        let now = self.now().clone();
        let files = now.files();
        let mut changed = Vec::new();
        for path in self.unsaved() {
            let on_disk = fs::read(self.folder.join(&path)).ok();
            let on_disk = on_disk.map(|bytes| hash(&bytes));
            if on_disk != self.disk.hashes.get(&path).copied() {
                changed.push(path);
                continue;
            }
            let file = files[&path];
            let written = file.text().and_then(|text| {
                let own = hash(text.as_bytes());
                if on_disk != Some(own) {
                    files::save(&self.folder.join(&path), text.as_bytes())?;
                }
                Ok(own)
            });
            match written {
                Ok(own) => {
                    if on_disk.is_none() {
                        self.created.insert(path.clone());
                    }
                    self.disk.hashes.insert(path.clone(), own);
                    self.disk.put(&path, file);
                    saved.written.push(path);
                }
                Err(error) => saved.failed.push((path, error)),
            }
        }
        saved.reloaded = self.reload(changed);
        self.remove_unmade();
        saved
    }

    /// Delete the files whose making was taken back. One that somebody else has changed since, or that
    /// is wanted again, stays.
    fn remove_unmade(&mut self) {
        for path in std::mem::take(&mut self.unmade) {
            let is_wanted = self.now().files().contains_key(&path);
            if is_wanted || self.is_changed(&path) || !self.created.remove(&path) {
                continue;
            }
            // If it cannot be deleted, it is a file that nothing names.
            if fs::remove_file(self.folder.join(&path)).is_ok() {
                self.disk.forget(&path);
            }
        }
    }

    // ------------------------------------------------------------------------------- following

    /// Take in what the watcher tells of.
    pub fn follow(&mut self, change: Change) -> Reloaded {
        match change {
            Change::Files(files) => self.reload(files),
            Change::Anything if self.history.is_live() => {
                self.is_all_waiting = true;
                Reloaded::default()
            }
            Change::Anything => self.reload_all(BTreeSet::new()),
        }
    }

    /// Take in all of the project's files, and these.
    fn reload_all(&mut self, mut files: BTreeSet<String>) -> Reloaded {
        files.extend(self.named());
        files.extend(disk::discover_locales(&self.folder));
        Reloaded {
            assets: true,
            ..self.reload(files)
        }
    }

    /// Take in what others have changed on disk: files by their paths in the project. While
    /// something is dragged they wait.
    pub fn reload(&mut self, paths: impl IntoIterator<Item = String>) -> Reloaded {
        if self.history.is_live() {
            self.waiting.extend(paths);
            return Reloaded::default();
        }
        let unsaved = self.unsaved();
        let mut reloaded = Reloaded::default();
        let mut paths: BTreeSet<String> = paths.into_iter().collect();
        let mut next = self.now().clone();
        if paths.remove(KEYSET_FILE) && self.is_changed(KEYSET_FILE) {
            let before = next.keyset.clone();
            self.reload_keyset(&mut next, &mut reloaded);
            if next.keyset != before {
                paths.extend(self.follow_names(&mut next));
            }
        }
        let mut named: BTreeSet<String> = next
            .keyset
            .iter()
            .flat_map(|keyset| ProjectDraft::named(keyset))
            .collect();
        named.extend(next.locales.keys().cloned());
        named.extend(self.disk.draft.locales.keys().cloned());
        named.extend(
            self.disk
                .broken
                .keys()
                .filter(|path| is_locale_path(path))
                .cloned(),
        );
        for path in paths {
            // The keyset may say `./layouts/65.json` or `./locales/ro.json` for it.
            let plain = files::plain(&path);
            let as_named = named.iter().find(|own| files::plain(own) == plain).cloned();
            let path = as_named.unwrap_or(path);
            let is_tracked = named.contains(&path) || is_locale_path(&path);
            if !is_tracked {
                // A kit that nobody names makes no difference, nor does one's `.json` elsewhere.
                reloaded.assets |= Path::new(&path).extension() != Some("json".as_ref());
            } else if self.is_changed(&path) {
                self.reload_file(&path, &mut next, &mut reloaded);
            }
        }
        let had_changes = |path: &String| unsaved.contains(path);
        reloaded.over = reloaded
            .files
            .iter()
            .filter(|path| had_changes(path))
            .cloned()
            .collect();
        let label = match &reloaded.files[..] {
            [one] => format!("Changed on disk: {one}"),
            files => format!("Changed on disk: {} files", files.len()),
        };
        self.history.replace(label, next);
        reloaded
    }

    /// Whether a file on disk is not as it was read or written last.
    fn is_changed(&self, path: &str) -> bool {
        let bytes = fs::read(self.folder.join(path)).ok();
        bytes.map(|bytes| hash(&bytes)) != self.disk.hashes.get(path).copied()
    }

    fn reload_keyset(&mut self, next: &mut ProjectDraft, reloaded: &mut Reloaded) {
        let (content, hash) = read_file(&self.folder, KEYSET_FILE);
        let was_broken = self.disk.broken.remove(KEYSET_FILE).is_some();
        self.disk.hashes.remove(KEYSET_FILE);
        self.disk
            .hashes
            .extend(hash.map(|hash| (KEYSET_FILE.to_owned(), hash)));
        match content {
            Content::Good(keyset) => {
                self.disk.draft.keyset = Some(Arc::clone(&keyset));
                next.keyset = Some(keyset);
                reloaded.files.push(KEYSET_FILE.to_owned());
            }
            Content::Broken(problems) => {
                self.disk.broken.insert(KEYSET_FILE.to_owned(), problems);
                reloaded.broken.push(KEYSET_FILE.to_owned());
                return;
            }
            // Without it there is no project. It may only be on its way from one name to another.
            Content::Missing => {
                let message = "there is no file 'keyset.json' any more";
                let problem = Diagnostic::new(KEYSET_FILE, "", "missing-file", message);
                self.disk
                    .broken
                    .insert(KEYSET_FILE.to_owned(), vec![problem]);
                reloaded.broken.push(KEYSET_FILE.to_owned());
                return;
            }
        }
        if was_broken {
            reloaded.broken.push(KEYSET_FILE.to_owned());
        }
    }

    /// After a change of the keyset, forget the files that it names no more. Returns those that it
    /// names now and did not before.
    fn follow_names(&mut self, next: &mut ProjectDraft) -> Vec<String> {
        let Some(keyset) = &next.keyset else {
            return Vec::new();
        };
        let named = ProjectDraft::named(keyset);
        let before: BTreeSet<String> = next.files().into_keys().collect();
        next.kits
            .retain(|id, _| keyset.kits.iter().any(|kit| kit.kit == *id));
        next.layouts.retain(|path, _| named.contains(path));
        let keep_locale = |path: &str| {
            named.iter().any(|own| own == path)
                || (is_locale_path(path)
                    && path == files::plain(path)
                    && !named.iter().any(|own| files::plain(own) == path))
        };
        next.locales.retain(|path, _| keep_locale(path));
        // Forget dropped locale keys (e.g. `./locales/ro.json` <-> `locales/ro.json` when
        // keyset.json adds or removes a `./` reference) from `self.disk` too so `reload` and
        // `named` do not keep stale hashes/drafts/broken entries under the old key.
        let dropped_disk_locales: Vec<String> = self
            .disk
            .draft
            .locales
            .keys()
            .chain(self.disk.broken.keys().filter(|path| is_locale_path(path)))
            .filter(|path| !keep_locale(path))
            .cloned()
            .collect();
        for path in dropped_disk_locales {
            self.disk.forget(&path);
        }
        let mut new: Vec<String> = named
            .into_iter()
            .filter(|path| !before.contains(path))
            .collect();
        for path in disk::discover_locales(&self.folder) {
            let already = next
                .locales
                .keys()
                .chain(new.iter())
                .any(|existing| existing == &path || files::plain(existing) == path);
            if !already {
                new.push(path);
            }
        }
        for path in &new {
            // Whatever was known of it is from before it was forgotten.
            self.disk.hashes.remove(path);
            self.disk.broken.remove(path);
        }
        new
    }

    fn reload_file(&mut self, path: &str, next: &mut ProjectDraft, reloaded: &mut Reloaded) {
        let was_broken = self.disk.broken.contains_key(path);
        let role = self.role_of(path, next);
        self.disk.take_in_as(&self.folder, path, role);
        let is_broken = self.disk.broken.contains_key(path);
        if was_broken || is_broken {
            reloaded.broken.push(path.to_owned());
        }
        if is_broken {
            return;
        }
        match role {
            FileRole::Kit => {
                let id = kit_id(path).unwrap_or(path);
                match self.disk.draft.kits.get(id) {
                    Some(kit) => drop(next.kits.insert(id.to_owned(), Arc::clone(kit))),
                    None => drop(next.kits.remove(id)),
                }
            }
            FileRole::Locale => {
                next.layouts.remove(path);
                match self.disk.draft.locales.get(path) {
                    Some(locale) => drop(next.locales.insert(path.to_owned(), Arc::clone(locale))),
                    None => drop(next.locales.remove(path)),
                }
            }
            FileRole::Layout => {
                next.locales.remove(path);
                match self.disk.draft.layouts.get(path) {
                    Some(layout) => drop(next.layouts.insert(path.to_owned(), Arc::clone(layout))),
                    None => drop(next.layouts.remove(path)),
                }
            }
        }
        reloaded.files.push(path.to_owned());
    }
}

impl OnDisk {
    /// Note that nothing is known of a file, or that it is gone.
    fn forget(&mut self, path: &str) {
        self.hashes.remove(path);
        self.broken.remove(path);
        if let Some(id) = kit_id(path) {
            self.draft.kits.remove(id);
        } else {
            self.draft.locales.remove(path);
            self.draft.layouts.remove(path);
        }
    }

    /// Note that a file says this now.
    fn put(&mut self, path: &str, file: FileRef) {
        match file {
            FileRef::Keyset(keyset) => self.draft.keyset = Some(Arc::clone(keyset)),
            FileRef::Kit(kit) => {
                let id = kit_id(path).unwrap_or(path);
                self.draft.kits.insert(id.to_owned(), Arc::clone(kit));
            }
            FileRef::Layout(layout) => {
                self.draft
                    .layouts
                    .insert(path.to_owned(), Arc::clone(layout));
            }
            FileRef::Locale(locale) => {
                self.draft
                    .locales
                    .insert(path.to_owned(), Arc::clone(locale));
            }
        }
    }
}
