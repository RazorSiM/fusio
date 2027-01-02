//! Taking in a keyboard or a kit from Keyboard Layout Editor (KLE / KLE-NG).
//!
//! What is asked for is a [`Wanted`]. Turning it into Fusio's own file and drawing it happens
//! beside the window, one after the other, producing a [`Seen`]. The project changes only when
//! somebody imports it, as one undoable step.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fusio_core::FusioError;
use fusio_core::kit::import::LayoutImport;
use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::kle::KitImport;
use fusio_core::layout::coverage::Totals;
use fusio_core::layout::model::{Layout, TYPING_ANGLES};
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::Subject;
use fusio_studio::compiled::compile;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::incoming::{self, Told};
use fusio_studio::scaffold::said;
use fusio_studio::seats::fit;
use iced::Size;
use iced::widget::text_editor;

use crate::app::{self, Shown, Studio};
use crate::components::COMMAND;
use crate::jobs::Picture;
use crate::typing::number;

/// How the names of Keyboard Layout Editor's files end.
pub const KLE_FILES: [&str; 3] = ["json", "txt", "kle"];
/// A file that is larger is no keyboard. The largest that people draw have a hundredth of it.
const LARGEST: u64 = 4_000_000;

#[derive(Debug, Clone)]
pub enum Message {
    /// Open the KLE importer.
    Open,
    /// Open with an explicit KLE target and optional file (e.g. from the Hub import picker).
    OpenWith {
        target: Target,
        file: Option<PathBuf>,
    },
    /// A layout of Keyboard Layout Editor was dropped on the window.
    Dropped(PathBuf),
    Close,

    /// Ask for a file of Keyboard Layout Editor.
    Browse,
    /// Something was done to the text of that file.
    Text(text_editor::Action),
    Target(Target),
    /// The kit is to be called this.
    KitName(String),

    /// The file that the layout goes into, and how far it leans.
    File(String),
    Angle(String),
    /// Whether a keyboard of the keyset gets the layout.
    Placed(bool),
    /// So large may the picture be.
    Sized(Size),
    Import,
    /// Something was found out beside the window.
    Came(News),
}

#[derive(Debug, Clone)]
pub enum News {
    /// The name of a file and its text, or why it cannot be read.
    Read(String, Result<String, String>),
    Seen(Box<Wanted>, Arc<Seen>),
}

/// What becomes of a file of Keyboard Layout Editor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Target {
    /// The seats of a keyboard.
    #[default]
    Layout,
    /// Caps of the keyset.
    Kit,
    /// Both: caps as a kit and seats as a keyboard from one file.
    Both,
}

/// What somebody wants to see and may take in.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    text: Arc<str>,
    name: String,
    target: Target,
    /// 0 for a kit, which does not lean.
    angle: f64,
    /// Of which time it is, see [`Import::time`].
    time: u64,
    size: Size,
    scale: f32,
}

/// What that is.
#[derive(Debug, Default)]
pub struct Seen {
    /// Fusio's own file, or everything that is wrong, in plain words.
    pub found: Option<Result<Found, Vec<String>>>,
    pub notes: Vec<Told>,
    pub picture: Option<Picture>,
    /// How the keyset's kits fit it.
    pub totals: Option<Totals>,
    /// How many of its seats have no cap in pictures.
    pub empty: usize,
}

#[derive(Debug, Clone)]
pub enum Found {
    Layout(LayoutImport),
    Kit(KitImport),
    Both(KitImport, LayoutImport),
}

/// What is asked and found, while the importer is open.
#[derive(Debug)]
pub struct Import {
    pub is_open: bool,
    pub target: Target,

    /// The text of a KLE file as it is edited, as it is read, and the name of that file.
    pub text: text_editor::Content,
    kle: Arc<str>,
    origin: Option<String>,
    /// Why a file could not be read.
    pub unread: Option<String>,

    /// What is typed. `None`: a name that is free.
    file: Option<String>,
    kit_name: Option<String>,
    pub angle: String,
    pub is_placed: bool,

    /// The free names for what is seen.
    free_file: String,
    free_kit_name: String,
    /// Counts how often the project may have changed, so stale answers are ignored.
    time: u64,
    /// The last answer, and what it is to. It stays until there is another one.
    seen: Option<(Wanted, Arc<Seen>)>,
    looking_at: Option<Wanted>,
    size: Size,
}

impl Default for Import {
    fn default() -> Self {
        Self {
            is_open: false,
            target: Target::default(),
            text: text_editor::Content::new(),
            kle: "".into(),
            origin: None,
            unread: None,
            file: None,
            kit_name: None,
            angle: "6".to_owned(),
            is_placed: true,
            free_file: String::new(),
            free_kit_name: String::new(),
            time: 0,
            seen: None,
            looking_at: None,
            size: Size::ZERO,
        }
    }
}

// ------------------------------------------------------------------------------ what is asked for

impl Import {
    /// How far the keyboard leans, if that is an angle that one can have.
    pub fn angle(&self) -> Option<f64> {
        number(&self.angle).filter(|angle| TYPING_ANGLES.contains(angle))
    }

    /// The same for what is asked for. Whatever is typed there, a kit has no angle.
    fn leaning(&self) -> Option<f64> {
        match self.target {
            Target::Kit => Some(0.0),
            Target::Layout | Target::Both => self.angle(),
        }
    }

    /// The file that a layout goes into.
    pub fn file(&self) -> &str {
        self.file.as_deref().unwrap_or(&self.free_file)
    }

    /// What a kit is called.
    pub fn kit_name(&self) -> &str {
        self.kit_name.as_deref().unwrap_or(&self.free_kit_name)
    }

    /// Whether somebody has pasted or loaded KLE data.
    pub fn has_choice(&self) -> bool {
        !self.kle.is_empty()
    }

    /// What is seen, and whether it is what is asked for now. Until that is there, it is what was
    /// asked for before.
    pub fn seen(&self) -> Option<(&Seen, bool)> {
        let (wanted, seen) = self.seen.as_ref()?;
        let name = self.origin.as_deref().unwrap_or("Imported");
        let is_same = wanted.text == self.kle
            && wanted.name == name
            && wanted.target == self.target
            && self.leaning() == Some(wanted.angle)
            && wanted.time == self.time;
        Some((&**seen, is_same))
    }

    /// What was found out may be another thing now.
    fn forget(&mut self) {
        self.time += 1;
        self.seen = None;
    }

    /// The layout or the kit that would be taken in, if it can be.
    pub fn found(&self) -> Option<&Found> {
        let (seen, is_current) = self.seen()?;
        let found = seen.found.as_ref()?.as_ref().ok();
        found.filter(|_| is_current)
    }

    fn wanted(&self, scale: f32) -> Option<Wanted> {
        let has_room = self.size.width > 0.0 && self.is_open && !self.kle.is_empty();
        if !has_room {
            return None;
        }
        let name = self.origin.clone().unwrap_or_else(|| "Imported".to_owned());
        Some(Wanted {
            text: Arc::clone(&self.kle),
            name,
            target: self.target,
            angle: self.leaning()?,
            time: self.time,
            size: self.size,
            scale,
        })
    }
}

// -------------------------------------------------------------------------------- finding it out

/// All that is needed to find something out beside the window.
struct Look {
    wanted: Wanted,
    folder: PathBuf,
    draft: ProjectDraft,
    /// The keyset in the colours that show.
    keyset: Arc<Keyset>,
    colourway: String,
}

impl Look {
    fn run(&self) -> Seen {
        let mut seen = Seen::default();
        let found = self.in_text(&self.wanted.text, &self.wanted.name, self.wanted.target);
        let mut all_notes = Vec::new();
        let drawn = match &found {
            Ok(Found::Layout(import)) => {
                all_notes.extend(import.notes.iter().cloned());
                self.draw_layout(&self.keyset, import, &mut seen)
            }
            Ok(Found::Kit(import)) => {
                all_notes.extend(import.notes.iter().cloned());
                self.draw_kit(import, &mut seen).map(|_| ())
            }
            Ok(Found::Both(kit, layout)) => {
                all_notes.extend(kit.notes.iter().cloned());
                all_notes.extend(layout.notes.iter().cloned());
                match self.draw_kit(kit, &mut seen) {
                    Ok(post_kit) => {
                        let keyset = post_kit.as_ref().unwrap_or(&self.keyset);
                        self.draw_layout(keyset, layout, &mut seen)
                    }
                    Err(err) => Err(err),
                }
            }
            Err(_) => Ok(()),
        };
        let mut told = incoming::told(&all_notes);
        // What is wrong with the caps themselves goes before what was guessed.
        told.splice(0..0, std::mem::take(&mut seen.notes));
        seen.notes = told;
        seen.found = Some(match drawn {
            Ok(()) => found,
            Err(error) => Err(vec![said(&error)]),
        });
        seen
    }

    fn in_text(&self, text: &str, name: &str, target: Target) -> Result<Found, Vec<String>> {
        let kle = incoming::read_kle(text)?;
        let name = kle.name().unwrap_or(name).to_owned();
        match target {
            Target::Kit => {
                let kit = kle.kit(&name).map(Found::Kit);
                kit.map_err(|problems| incoming::plain(&problems))
            }
            Target::Layout => {
                let layout = kle.layout(&name, self.wanted.angle);
                let layout = layout.map_err(|problems| incoming::plain(&problems))?;
                let usable = Layout::new(&layout.layout, "", self.keyset.rows());
                usable.map_err(|problems| incoming::unusable(&problems))?;
                Ok(Found::Layout(layout))
            }
            Target::Both => {
                let kit = kle
                    .kit(&name)
                    .map_err(|problems| incoming::plain(&problems))?;
                let layout = kle
                    .layout(&name, self.wanted.angle)
                    .map_err(|problems| incoming::plain(&problems))?;
                let usable = Layout::new(&layout.layout, "", self.keyset.rows());
                usable.map_err(|problems| incoming::unusable(&problems))?;
                Ok(Found::Both(kit, layout))
            }
        }
    }

    /// The keyboard with the given keyset's caps on it.
    fn draw_layout(
        &self,
        keyset: &Keyset,
        import: &LayoutImport,
        seen: &mut Seen,
    ) -> Result<(), FusioError> {
        let layout = Layout::new(&import.layout, "", keyset.rows())?;
        let placed = place(keyset, &layout, None);
        seen.totals = Some(fit(keyset, &placed).totals);
        seen.empty = placed.missing.len();
        seen.picture = Some(self.draw(keyset, Subject::Keyboard(&placed))?);
        Ok(())
    }

    /// The kit as it will be in the keyset, with what is wrong with it there.
    fn draw_kit(&self, import: &KitImport, seen: &mut Seen) -> Result<Option<Keyset>, FusioError> {
        let name = &import.kit.name;
        let new = incoming::add_kit(&self.draft, &self.folder, &self.keyset, import, name);
        let Some(new) = new else {
            return Err(FusioError::runtime("keyset.json cannot be read".to_owned()));
        };
        let mut draft = self.draft.clone();
        let edited = new.edit.apply(&mut draft);
        edited.map_err(|error| FusioError::runtime(error.to_string()))?;
        let compiled = compile(&self.folder, &draft, [])?;
        let file = format!("kits/{}.json", new.id);
        seen.notes = incoming::told_of_kit(&new, compiled.errors.iter().filter(|e| e.file == file));
        let keyset = compiled.keyset;
        let shown = keyset.as_deref().and_then(|keyset| {
            let shown = keyset.with_colourway(&self.colourway);
            shown.ok().map(std::borrow::Cow::into_owned)
        });
        if let Some(shown) = &shown
            && let Some(kit) = shown.kit(&new.id).filter(|kit| !kit.keys.is_empty())
        {
            seen.picture = Some(self.draw(shown, Subject::Kit(kit))?);
        }
        Ok(shown)
    }

    fn draw(&self, keyset: &Keyset, subject: Subject) -> Result<Picture, FusioError> {
        Picture::fitted(keyset, subject, self.wanted.size, self.wanted.scale)
    }
}

/// The text of a file, or why it is none.
fn read(file: &Path) -> Result<String, String> {
    let why = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => "it is not there any more".to_owned(),
        io::ErrorKind::PermissionDenied => "nobody may read it".to_owned(),
        _ => error.to_string(),
    };
    let size = std::fs::metadata(file).map_err(why)?;
    if size.len() > LARGEST {
        return Err("it is far too large to be a keyboard".to_owned());
    }
    let bytes = std::fs::read(file).map_err(why)?;
    String::from_utf8(bytes).map_err(|_| "it is no text".to_owned())
}

// ------------------------------------------------------------------------------- what is done

impl Studio {
    /// Something happened in the KLE importer.
    pub fn in_import(&mut self, message: Message) {
        let import = &mut self.import;
        match message {
            Message::Open => self.open_import(),
            Message::OpenWith { target, file } => {
                self.open_import();
                self.import.target = target;
                if let Some(file) = file {
                    self.read_file(file);
                }
            }
            Message::Dropped(file) => {
                self.open_import();
                self.read_file(file);
            }
            Message::Close => import.is_open = false,
            Message::Browse => {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title("Import a file of Keyboard Layout Editor")
                    .add_filter("Keyboard Layout Editor", &KLE_FILES);
                self.ask(
                    move || dialog.pick_file(),
                    |file| app::Message::InImport(Message::Dropped(file)),
                );
            }
            Message::Text(action) => {
                let is_edit = action.is_edit();
                import.text.perform(action);
                if is_edit {
                    import.unread = None;
                    import.kle = import.text.text().trim().into();
                }
                if import.kle.is_empty() {
                    (import.origin, import.file, import.kit_name) = (None, None, None);
                }
            }
            Message::Target(target) => import.target = target,
            Message::KitName(name) => import.kit_name = Some(name),
            Message::File(file) => import.file = Some(file),
            Message::Angle(angle) => import.angle = angle,
            Message::Placed(is_placed) => import.is_placed = is_placed,
            Message::Sized(size) => import.size = size,
            Message::Import => self.take_in(),
            Message::Came(news) => self.import_came(news),
        }
        self.look_at_import();
    }

    fn open_import(&mut self) {
        self.panel = None;
        let import = &mut self.import;
        import.is_open = true;
        import.forget();
    }

    fn read_file(&mut self, file: PathBuf) {
        self.later(move |tell| {
            let name = file.file_stem().unwrap_or_default();
            let news = News::Read(name.to_string_lossy().into_owned(), read(&file));
            tell(app::Message::InImport(Message::Came(news)));
        });
    }

    fn import_came(&mut self, news: News) {
        let import = &mut self.import;
        match news {
            News::Read(name, Ok(text)) => {
                import.text = text_editor::Content::with_text(&text);
                import.kle = text.trim().into();
                (import.unread, import.file, import.kit_name) = (None, None, None);
                import.origin = Some(name);
            }
            News::Read(name, Err(why)) => {
                import.unread = Some(format!("{name} cannot be read: {why}."));
            }
            News::Seen(wanted, _) if import.looking_at.as_ref() != Some(&*wanted) => {}
            News::Seen(wanted, seen) => {
                import.looking_at = None;
                self.name_import(&seen);
                self.import.seen = Some((*wanted, seen));
            }
        }
    }

    /// Give what is seen names that are free.
    fn name_import(&mut self, seen: &Seen) {
        let (now, folder) = (self.project.now(), self.project.folder());
        match &seen.found {
            Some(Ok(Found::Layout(import))) => {
                let name = &import.layout.name;
                self.import.free_file = incoming::free_layout_path(now, folder, name);
            }
            Some(Ok(Found::Kit(import))) => {
                self.import.free_kit_name.clone_from(&import.kit.name);
            }
            Some(Ok(Found::Both(kit, layout))) => {
                self.import.free_kit_name.clone_from(&kit.kit.name);
                self.import.free_file =
                    incoming::free_layout_path(now, folder, &layout.layout.name);
            }
            _ => {}
        }
    }

    /// Find out what is asked for, if nobody does it yet.
    pub fn look_at_import(&mut self) {
        let Some(wanted) = self.import.wanted(self.scale) else {
            return;
        };
        let is_known = |(known, _): &(Wanted, Arc<Seen>)| *known == wanted;
        if self.import.looking_at.is_some() || self.import.seen.as_ref().is_some_and(is_known) {
            return;
        }
        self.import.looking_at = Some(wanted.clone());
        let look = Look {
            folder: self.project.folder().to_owned(),
            draft: self.project.now().clone(),
            keyset: Arc::clone(&self.keyset),
            colourway: self.colourway.clone(),
            wanted,
        };
        self.later(move |tell| {
            let seen = Arc::new(look.run());
            let news = News::Seen(Box::new(look.wanted), seen);
            tell(app::Message::InImport(Message::Came(news)));
        });
    }

    /// Somebody else has changed the project: what is seen may be another thing in it.
    pub fn look_at_import_again(&mut self) {
        self.import.forget();
        self.look_at_import();
    }

    /// Why it cannot be taken in under the name that it has, if it has one.
    pub fn import_unfit(&self) -> Option<String> {
        let (now, folder) = (self.project.now(), self.project.folder());
        match self.import.found()? {
            Found::Layout(_) => incoming::unfit_layout_path(now, folder, self.import.file()),
            Found::Kit(_) => {
                let is_empty = self.import.kit_name().trim().is_empty();
                is_empty.then(|| "the kit needs a name".to_owned())
            }
            Found::Both(..) => {
                if self.import.kit_name().trim().is_empty() {
                    return Some("the kit needs a name".to_owned());
                }
                incoming::unfit_layout_path(now, folder, self.import.file())
            }
        }
    }

    /// Change the project, as one step.
    fn take_in(&mut self) {
        if self.import_unfit().is_some() {
            return;
        }
        match self.import.found().cloned() {
            Some(Found::Layout(import)) => self.take_in_layout(&import),
            Some(Found::Kit(import)) => self.take_in_kit(&import),
            Some(Found::Both(kit, layout)) => self.take_in_both(&kit, &layout),
            None => {}
        }
    }

    fn take_in_both(&mut self, kit: &KitImport, layout: &LayoutImport) {
        let (now, folder) = (self.project.now(), self.project.folder());
        let kit_name = self.import.kit_name();
        let Some(new_kit) = incoming::add_kit(now, folder, &self.keyset, kit, kit_name) else {
            return;
        };
        let path = self.import.file().to_owned();
        let is_placed = self.import.is_placed;
        let mut after_kit = now.clone();
        if new_kit.edit.apply(&mut after_kit).is_err() {
            return;
        }
        let (layout_edit, board_name) =
            incoming::add_layout(&after_kit, &layout.layout, &path, is_placed);
        let combined = fusio_studio::edit::Edit::Several(vec![new_kit.edit, layout_edit]);
        if !self.edited(false, |_| combined) {
            return;
        }
        self.close_import();
        if let Some(name) = &board_name {
            self.show_new_board(name.clone());
        }
        if let Some(kit_idx) = self.keyset.kits.iter().position(|k| k.id == new_kit.id) {
            self.change(app::Message::ShowKit(kit_idx));
        }
        if let Some(board_idx) = self
            .keyset
            .placements
            .iter()
            .position(|b| Some(&b.name) == board_name.as_ref())
        {
            self.change(app::Message::ShowBoard(board_idx));
            if self.shown == Shown::Sheet {
                self.change(app::Message::Show(Shown::Split));
            }
        }
        self.news = Some(format!(
            "Imported kit {} and layout {path}. {COMMAND} Z takes it back",
            new_kit.kit.name
        ));
    }

    fn take_in_layout(&mut self, import: &LayoutImport) {
        let path = self.import.file().to_owned();
        let is_placed = self.import.is_placed;
        let (edit, name) =
            incoming::add_layout(self.project.now(), &import.layout, &path, is_placed);
        if !self.edited(false, |_| edit) {
            return;
        }
        self.close_import();
        if let Some(name) = &name {
            self.show_new_board(name.clone());
        }
        let mut boards = self.keyset.placements.iter();
        let place = boards.position(|board| Some(&board.name) == name.as_ref());
        if let Some(place) = place {
            self.change(app::Message::ShowBoard(place));
            if self.shown == Shown::Sheet {
                self.change(app::Message::Show(Shown::Split));
            }
        }
        self.news = Some(match name {
            Some(name) => {
                format!("The keyboard {name} is there, in {path}. {COMMAND} Z takes it back")
            }
            None => format!("{path} is there. No keyboard of the keyset has it yet"),
        });
    }

    fn take_in_kit(&mut self, import: &KitImport) {
        let (now, folder) = (self.project.now(), self.project.folder());
        let name = self.import.kit_name();
        let Some(new) = incoming::add_kit(now, folder, &self.keyset, import, name) else {
            return;
        };
        let edit = new.edit;
        if !self.edited(false, |_| edit) {
            return;
        }
        self.close_import();
        let mut kits = self.keyset.kits.iter();
        if let Some(kit) = kits.position(|kit| kit.id == new.id) {
            self.change(app::Message::ShowKit(kit));
        }
        self.news = Some(format!(
            "The kit {} is there, in kits/{}.json. {COMMAND} Z takes it back",
            new.kit.name, new.id
        ));
    }

    /// Close it, and begin with nothing when it opens again.
    fn close_import(&mut self) {
        self.import = Import {
            target: self.import.target,
            time: self.import.time + 1,
            ..Import::default()
        };
    }
}

#[cfg(test)]
mod tests;
