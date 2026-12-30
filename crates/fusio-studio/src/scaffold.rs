//! New projects: what they can begin with, what that comes to, and making them.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;

use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::process::quiet;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{
    self, FileKind, KeysetFile, KitEntry, KitFile, LayoutRef, LegendOptions, Placement,
};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::{Diagnostic, FusioError, ValidationError, files};

use crate::config::home;
use crate::palettes::{PALETTES, Palette};
use crate::sheet::{Lying, on_sheet};

/// What a new keyset is to have.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub profile: ProfileId,
    /// The row in front of the lower letters. `None`: the usual one of the profile.
    pub bottom_row: Option<SculptRow>,
    pub kits: BTreeSet<KitPreset>,
    pub palette: &'static Palette,
    /// How modifiers print.
    pub modifiers: ModifierForm,
    /// A second script on the letters.
    pub script: Option<Script>,
    pub keyboard: FirstKeyboard,
}

/// The keyboard that shows the caps of a new keyset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FirstKeyboard {
    /// The one that shows most of them.
    #[default]
    Best,
    None,
    /// This one, or the best one if the kits do not cover it.
    This(ExampleBoard),
}

/// Ready-made choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaffold {
    /// A tenkeyless base kit and a numpad.
    Tkl,
    /// The same in SA profile.
    Sa,
    /// A tenkeyless base, and what an Alice and a tsangan board need besides.
    Alice,
    /// A 40% board, and what a split one needs besides.
    Forty,
}

impl Scaffold {
    pub const ALL: [Self; 4] = [Self::Tkl, Self::Sa, Self::Alice, Self::Forty];

    #[must_use]
    pub fn start(self) -> Start {
        let (profile, kits): (_, &[KitPreset]) = match self {
            Self::Tkl => (ProfileId::Cherry, &[KitPreset::TklBase, KitPreset::Numpad]),
            Self::Sa => (ProfileId::Sa, &[KitPreset::TklBase, KitPreset::Numpad]),
            Self::Alice => (
                ProfileId::Cherry,
                &[KitPreset::TklBase, KitPreset::Alice, KitPreset::Tsangan],
            ),
            Self::Forty => (ProfileId::Cherry, &[KitPreset::Forty, KitPreset::Split]),
        };
        Start {
            profile,
            bottom_row: None,
            kits: kits.iter().copied().collect(),
            palette: &PALETTES[0],
            modifiers: ModifierForm::default(),
            script: None,
            keyboard: FirstKeyboard::default(),
        }
    }
}

/// What a kit is called in the files of a new project.
#[must_use]
pub fn kit_id(preset: KitPreset) -> &'static str {
    match preset {
        KitPreset::TklBase => "base",
        other => other.as_str(),
    }
}

/// What a [`Start`] comes to, for people to look at before it is made.
#[derive(Debug, Clone)]
pub struct Outlook {
    /// The keyset as it would be loaded.
    pub keyset: Arc<Keyset>,
    /// The example boards that its kits cover, those first that show most of them.
    pub keyboards: Vec<ExampleBoard>,
    /// The one that it begins with.
    pub keyboard: Option<ExampleBoard>,
}

impl Start {
    #[must_use]
    pub fn rows(&self) -> Rows {
        Rows::new(self.profile, self.bottom_row).unwrap_or_else(|_| self.profile.into())
    }

    /// The rows that caps of a profile can have in front of the lower letters.
    pub fn bottom_rows(profile: ProfileId) -> impl Iterator<Item = SculptRow> {
        let rows = [SculptRow::R3, SculptRow::R4, SculptRow::R5].into_iter();
        rows.filter(move |row| Rows::new(profile, Some(*row)).is_ok())
    }

    /// Take another profile, with its usual row at the bottom.
    pub fn set_profile(&mut self, profile: ProfileId) {
        if self.profile != profile {
            self.profile = profile;
            self.bottom_row = None;
        }
    }

    /// Take a kit, or leave it out.
    pub fn turn(&mut self, preset: KitPreset) {
        if !self.kits.remove(&preset) {
            self.kits.insert(preset);
        }
    }

    /// How many keys a kit has with these rows.
    #[must_use]
    pub fn keys_of(&self, preset: KitPreset) -> usize {
        preset.kit_of(self.rows()).keys.len()
    }

    /// How many caps all of it has.
    #[must_use]
    pub fn caps(&self) -> usize {
        self.kits.iter().map(|&preset| self.keys_of(preset)).sum()
    }

    /// Its kits, and the keyset without a keyboard.
    fn parts(&self, name: &str) -> Result<(KeysetFile, Vec<(KitPreset, KitFile)>), FusioError> {
        if self.kits.is_empty() {
            let message = "a keyset needs at least one kit";
            return Err(Diagnostic::new("", "", "no-kits", message).into());
        }
        let rows = self.rows();
        let template = ProjectTemplate::Minimal.files(name, rows)?;
        let mut problems = ValidationError::new();
        let keyset = template.iter().find(|(file, _)| file == KEYSET_FILE);
        let keyset = keyset.and_then(|(file, text)| schema::read(text, file, &mut problems));
        let mut keyset: KeysetFile = keyset.ok_or(problems)?;
        self.palette.dress(&mut keyset, self.script.is_some());
        let kits = self.kits.iter().map(|&preset| {
            let mut kit = preset.kit_of(rows);
            kit.legends = LegendOptions {
                mods: self.modifiers,
                script: self.script,
                ..LegendOptions::default()
            };
            (preset, kit)
        });
        let kits: Vec<_> = kits.collect();
        let lying: Vec<Lying> = kits.iter().map(|(of, kit)| lying(*of, kit)).collect();
        let places = on_sheet(&lying, keyset.size);
        let entries = kits.iter().zip(places).map(|((preset, _), at)| KitEntry {
            kit: kit_id(*preset).to_owned(),
            at,
        });
        keyset.kits = entries.collect();
        Ok((keyset, kits))
    }

    /// What it comes to. This loads the keyset and tries every example board, which takes a moment.
    pub fn outlook(&self, name: &str) -> Result<Outlook, FusioError> {
        let (file, kits) = self.parts(name)?;
        let (keyset, keyboards) = fitting(&file, &kits)?;
        let keyboard = self.chosen(&keyboards);
        let keyset = match keyboard {
            Some(board) => load(&with_keyboard(file, board), &kits)?,
            None => keyset,
        };
        Ok(Outlook {
            keyset: Arc::new(keyset),
            keyboards,
            keyboard,
        })
    }

    fn chosen(&self, fitting: &[ExampleBoard]) -> Option<ExampleBoard> {
        let best = fitting.first().copied();
        match self.keyboard {
            FirstKeyboard::None => None,
            FirstKeyboard::This(board) if fitting.contains(&board) => Some(board),
            FirstKeyboard::Best | FirstKeyboard::This(_) => best,
        }
    }

    /// The files of a project with this name, by their paths in its folder, in the order to write
    /// them. With `has_schemas`, editors know what can be in them.
    pub fn files(
        &self,
        name: &str,
        has_schemas: bool,
    ) -> Result<Vec<(String, String)>, FusioError> {
        let (mut keyset, mut kits) = self.parts(name)?;
        let (_, keyboards) = fitting(&keyset, &kits)?;
        if let Some(board) = self.chosen(&keyboards) {
            keyset = with_keyboard(keyset, board);
        }
        let mut files = Vec::new();
        if has_schemas {
            for kind in [FileKind::Keyset, FileKind::Kit, FileKind::Layout] {
                let path = format!("schema/{}", kind.schema_file());
                files.push((path, schema::write(&kind.schema())?));
            }
            keyset.schema = Some(schema_link(FileKind::Keyset));
            for (_, kit) in &mut kits {
                kit.schema = Some(schema_link(FileKind::Kit));
            }
        }
        for (preset, kit) in &kits {
            files.push((
                format!("kits/{}.json", kit_id(*preset)),
                schema::write(kit)?,
            ));
        }
        // The keyset comes last: until then, there is no project that lacks its kits.
        files.push((KEYSET_FILE.to_owned(), schema::write(&keyset)?));
        Ok(files)
    }
}

/// How a project's files name the schema of their kind, if the project has the schemas.
#[must_use]
pub fn schema_link(kind: FileKind) -> String {
    let up = if kind == FileKind::Keyset { "" } else { "../" };
    format!("{up}schema/{}", kind.schema_file())
}

/// How a ready-made kit goes together with others on the sheet.
fn lying(preset: KitPreset, kit: &KitFile) -> Lying {
    let end = |edge: fn(&schema::KeyEntry) -> f64| kit.keys.iter().map(edge).fold(0.0, f64::max);
    let size = [end(|key| key.x + key.w), end(|key| key.y + key.h)];
    match preset {
        KitPreset::Numpad => Lying::Beside(size),
        // The digits are below a row of F keys.
        KitPreset::TklBase | KitPreset::Iso => Lying::Board { size, digits: 1.25 },
        KitPreset::SixtyFive | KitPreset::Hhkb | KitPreset::Forty | KitPreset::FortyStaggered => {
            Lying::Board { size, digits: 0.0 }
        }
        KitPreset::Tsangan | KitPreset::Alice | KitPreset::Split => Lying::Alone(size),
    }
}

/// Load a project that is not on disk.
fn load(keyset: &KeysetFile, kits: &[(KitPreset, KitFile)]) -> Result<Keyset, FusioError> {
    let mut memory = MemoryFiles::default();
    for (preset, kit) in kits {
        let path = format!("kits/{}.json", kit_id(*preset));
        memory.files.insert(path, schema::write(kit)?);
    }
    let text = schema::write(keyset)?;
    memory.files.insert(KEYSET_FILE.to_owned(), text);
    // Everything that it names is in memory.
    let loaded = Keyset::load_draft(Path::new(""), &memory);
    match loaded.keyset {
        Some(keyset) if loaded.diagnostics.is_empty() => Ok(keyset),
        _ => Err(ValidationError {
            diagnostics: loaded.diagnostics,
        }
        .into()),
    }
}

/// The keyset loaded, and the example boards that it has a cap for on every seat, in the right row:
/// those first that have their own legends everywhere, then those that take caps from most of its kits,
/// and of these the largest.
fn fitting(
    file: &KeysetFile,
    kits: &[(KitPreset, KitFile)],
) -> Result<(Keyset, Vec<ExampleBoard>), FusioError> {
    let keyset = load(file, kits)?;
    let mut found = Vec::new();
    for &board in ExampleBoard::ALL {
        let layout = Layout::load(&LayoutRef::Example(board), keyset.rows())?;
        let placed = place(&keyset, &layout, None);
        let totals = Coverage::new(&placed).totals;
        if totals.missing == 0 && totals.wrong_row == 0 {
            let kits = placed.caps.iter().filter_map(|cap| cap.from);
            let kits: BTreeSet<&str> = kits.map(|(kit, _)| &*kit.id).collect();
            found.push((
                totals.could_fit > 0,
                Reverse((kits.len(), totals.seats)),
                board,
            ));
        }
    }
    found.sort_by_key(|(has_others, size, _)| (*has_others, *size));
    let boards = found.into_iter().map(|(_, _, board)| board).collect();
    Ok((keyset, boards))
}

fn with_keyboard(mut keyset: KeysetFile, board: ExampleBoard) -> KeysetFile {
    let placement = Placement {
        layout: LayoutRef::Example(board),
        kits: keyset.kits.iter().map(|entry| entry.kit.clone()).collect(),
        fill: None,
        swap: schema::NameMap::default(),
        camera: schema::KeyboardCameras::default(),
    };
    keyset.placements.insert("desk", placement);
    keyset
}

// ---------------------------------------------------------------------------------- where it goes

/// The longest name of a project's folder, in characters. What systems allow is about 255 bytes, and
/// nobody reads that much.
const LONGEST: usize = 60;

/// The place of a new project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// The folder that will be made, or why there can be none.
    pub folder: Result<PathBuf, String>,
    pub git: Git,
}

/// Whether a new project can have a Git repository of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Git {
    Ready,
    /// The program is not there.
    Missing,
    /// This folder is one already, and the project would be in it.
    Inside(PathBuf),
}

/// Look at the place that a project of this name would have. `parent` is as somebody types it.
#[must_use]
pub fn look_at_site(name: &str, parent: &str) -> Site {
    let parent = full(parent);
    let folder = folder_for(name, &parent).map_err(|error| said(&error));
    Site {
        git: git_for(folder.as_ref().unwrap_or(&parent)),
        folder,
    }
}

/// The folder of a project of this name, if it can be made in this one.
fn folder_for(name: &str, parent: &Path) -> Result<PathBuf, FusioError> {
    let problem = |code, message: String| Err(Diagnostic::new("", "", code, message).into());
    if !parent.is_absolute() {
        let message = "a new project needs a whole path to go into, such as ~/keysets";
        return problem("bad-folder", message.to_owned());
    }
    let mut above = parent.ancestors().filter(|folder| folder.exists());
    if let Some(file) = above.next().filter(|above| !above.is_dir()) {
        let message = format!("{} is a file and no folder", short(file));
        return problem("bad-folder", message);
    }
    let folder = parent.join(folder_name(name)?);
    if !is_free(&folder) {
        let message = format!("{} is there already: choose another name", short(&folder));
        return problem("file-exists", message);
    }
    Ok(folder)
}

/// Whether a project can go into a folder: it is not there, or has nothing in it but a repository.
fn is_free(folder: &Path) -> bool {
    match fs::read_dir(folder) {
        Ok(files) => files.flatten().all(|file| file.file_name() == ".git"),
        Err(error) => error.kind() == ErrorKind::NotFound,
    }
}

fn git_for(folder: &Path) -> Git {
    let mut above = folder.ancestors();
    if let Some(folder) = above.find(|folder| folder.join(".git").exists()) {
        return Git::Inside(folder.to_owned());
    }
    let mut git = quiet("git");
    let answer = git.arg("--version").stdout(Stdio::null()).status();
    match answer {
        Ok(status) if status.success() => Git::Ready,
        _ => Git::Missing,
    }
}

/// The path that somebody means: `~` is their own folder.
#[must_use]
pub fn full(path: &str) -> PathBuf {
    let path = path.trim();
    let own = path.strip_prefix('~');
    let own = own.filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
    match (own, home()) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(path),
    }
}

/// A path as people write it, with `~` for their own folder.
#[must_use]
pub fn short(path: &Path) -> String {
    let own = home().and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned));
    match own {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => {
            let parts = rest.components().map(Component::as_os_str);
            let parts = parts.map(|part| part.to_string_lossy().into_owned());
            format!("~/{}", parts.collect::<Vec<_>>().join("/"))
        }
        None => path.display().to_string(),
    }
}

/// The name of a project's folder: `First Pour` is in `first-pour`.
pub(crate) fn folder_name(name: &str) -> Result<String, FusioError> {
    let bad = |message| Err(Diagnostic::new("", "", "bad-name", message).into());
    if name.trim().is_empty() {
        return bad("the keyset needs a name".to_owned());
    }
    let parts = name.split(|c: char| !(c.is_alphanumeric() || "-_.".contains(c)));
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    let folder = parts.join("-").to_lowercase();
    let folder: String = folder.chars().take(LONGEST).collect();
    let folder = folder.trim_end_matches(['-', '.']);
    match files::unfit(folder) {
        None => Ok(folder.to_owned()),
        Some(_) => bad(format!(
            "no folder can have a name like '{}': use some letters or digits",
            name.trim()
        )),
    }
}

/// A name for a new keyset that has no folder there yet: `My keyset`, or `My keyset 2`.
#[must_use]
pub fn new_name(parent: &Path) -> String {
    const NAME: &str = "My keyset";
    let more = (2..100).map(|n| format!("{NAME} {n}"));
    let mut names = std::iter::once(NAME.to_owned()).chain(more);
    let is_free = |name: &String| folder_name(name).is_ok_and(|own| is_free(&parent.join(own)));
    names.find(is_free).unwrap_or_else(|| NAME.to_owned())
}

/// What is wrong, in words for a window.
#[must_use]
pub fn said(error: &FusioError) -> String {
    match error {
        FusioError::Validation(problems) => {
            let messages = problems.diagnostics.iter().map(|problem| &*problem.message);
            messages.collect::<Vec<_>>().join(". ")
        }
        error => error.to_string(),
    }
}

// ------------------------------------------------------------------------------------- making it

/// A new project that somebody has asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub name: String,
    /// The folder that its own goes into.
    pub parent: PathBuf,
    pub start: Start,
    /// Whether it gets a Git repository.
    pub has_git: bool,
    /// Whether it gets the JSON Schemas, and its files name them.
    pub has_schemas: bool,
}

/// A project that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub folder: PathBuf,
    /// Why it has no Git repository, if it was to have one.
    pub without_git: Option<String>,
}

impl Order {
    /// Write the project. A repository that cannot be made is no reason to have no project.
    pub fn make(&self) -> Result<Made, FusioError> {
        let name = self.name.trim();
        let folder = folder_for(name, &self.parent)?;
        for (file, text) in self.start.files(name, self.has_schemas)? {
            files::create(&folder.join(file), text.as_bytes())?;
        }
        let without_git = self.has_git.then(|| start_git(&folder).err()).flatten();
        Ok(Made {
            folder,
            without_git,
        })
    }
}

/// What Git is to leave alone: what Fusio makes from the other files.
const IGNORED: &str = "/build/\n/renders/\n";

/// Make a folder a Git repository, without a commit: what is in the first one is for people to say.
fn start_git(folder: &Path) -> Result<(), String> {
    let git = quiet("git")
        .args(["init", "--quiet"])
        .current_dir(folder)
        .stdin(Stdio::null())
        .output();
    let git = git.map_err(|error| match error.kind() {
        ErrorKind::NotFound => "git is not installed".to_owned(),
        _ => error.to_string(),
    })?;
    if !git.status.success() {
        let words = String::from_utf8_lossy(&git.stderr);
        let first = words.lines().find(|line| !line.trim().is_empty());
        return Err(first.unwrap_or("git gives no reason").trim().to_owned());
    }
    let ignored: io::Result<()> = fs::write(folder.join(".gitignore"), IGNORED);
    ignored.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_have_names_that_every_system_takes() {
        assert_eq!(folder_name("First Pour").unwrap(), "first-pour");
        assert_eq!(folder_name(" ../a\\b:c ").unwrap(), "..-a-b-c");
        assert_eq!(folder_name("a / b").unwrap(), "a-b");
        assert_eq!(folder_name("\u{65e5}\u{672c}").unwrap(), "\u{65e5}\u{672c}");
        assert_eq!(folder_name(&"long name ".repeat(40)).unwrap().len(), 59);
        for bad in ["", "   ", "...", "NUL", "?!", "/"] {
            assert!(folder_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn paths_are_short_for_people_and_whole_for_programs() {
        let home = home().expect("tests have a home");
        assert_eq!(full("~"), home);
        assert_eq!(full(" ~/keysets "), home.join("keysets"));
        assert_eq!(full("~other/keysets"), Path::new("~other/keysets"));
        assert_eq!(full("/srv"), Path::new("/srv"));
        assert_eq!(short(&home), "~");
        assert_eq!(short(&home.join("a").join("b")), "~/a/b");
        assert_eq!(short(Path::new("/srv/a")), "/srv/a");
    }

    /// Of all kits that can be chosen together, none lies on another one.
    #[test]
    fn ready_made_kits_never_lie_on_each_other() {
        for profile in [ProfileId::Cherry, ProfileId::Sa] {
            for chosen in 1..1_u32 << KitPreset::ALL.len() {
                let presets = KitPreset::ALL.iter().enumerate();
                let presets = presets.filter(|(n, _)| chosen & (1 << n) != 0);
                let start = Start {
                    kits: presets.map(|(_, preset)| *preset).collect(),
                    profile,
                    ..Scaffold::Tkl.start()
                };
                let (keyset, kits) = start.parts("X").unwrap();
                let boxes = keyset.kits.iter().zip(&kits);
                let boxes: Vec<[f64; 4]> = boxes
                    .map(|(entry, (preset, kit))| {
                        let (Lying::Board { size, .. } | Lying::Beside(size) | Lying::Alone(size)) =
                            lying(*preset, kit);
                        let [x, y] = entry.at;
                        [x, y, x + size[0], y + size[1]]
                    })
                    .collect();
                for (n, a) in boxes.iter().enumerate() {
                    for b in &boxes[n + 1..] {
                        let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
                        assert!(apart, "{chosen:b}: {a:?} {b:?}");
                    }
                }
            }
        }
    }
}
