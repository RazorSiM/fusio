//! Fonts and SVG files on their way into the project, and the template on its way out. All of it takes
//! time, and is done beside the window's own work.

use std::path::{Path, PathBuf};

use fusio_core::files;
use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{FontFace, Glyph};
use fusio_core::surface::novelties::template;
use fusio_studio::artwork::{Added, ICONS, Kind, NOVELTIES, add_glyph, add_svg, kind_of};
use fusio_studio::edit::{Edit, EditError};
use fusio_studio::typography::{add_font, can_be_glyph, free_face};
use fusio_studio::watch::Change;
use rfd::AsyncFileDialog;

use super::{Chosen, Message, Placed, Screen};
use crate::app::{self, Studio};

/// What a file is wanted for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    Font,
    /// A novelty or an icon, whatever it is.
    Artwork,
    /// The glyph of this character or built-in icon.
    Glyph(String),
}

/// A file that is in the project now.
#[derive(Debug, Clone, PartialEq)]
pub enum Taken {
    /// With the name that it says it has.
    Font(Added<(String, FontFace)>),
    /// Its name there, and what it was called before.
    Artwork(Chosen, String),
    /// The shape of this character or built-in icon.
    Glyph(String, Added<Glyph>),
    /// A template, at this place.
    Template(PathBuf),
}

impl Wanted {
    fn dialog(&self) -> AsyncFileDialog {
        let dialog = AsyncFileDialog::new();
        match self {
            Self::Font => dialog
                .set_title("Add a font")
                .add_filter("Fonts", &["ttf", "otf"]),
            Self::Artwork => dialog
                .set_title("Add a novelty or an icon")
                .add_filter("SVG drawings", &["svg"]),
            Self::Glyph(_) => dialog
                .set_title("Choose the shape of the glyph")
                .add_filter("SVG drawings", &["svg"]),
        }
    }
}

/// Whether files can be dropped on the window: on Wayland, `winit` tells nobody of them.
pub fn can_drop() -> bool {
    let is_wayland = cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();
    !is_wayland
}

fn tell(message: Message) -> app::Message {
    app::Message::InLegends(message)
}

impl Studio {
    pub(super) fn with_files(&mut self, message: Message) {
        match message {
            Message::Dropped(file) => {
                let wanted = self.wanted_for(&file);
                self.take_file(wanted, file);
            }
            Message::Browse(wanted) => {
                let dialog = wanted.dialog();
                self.ask(
                    move || dialog.pick_file(),
                    |file| tell(Message::Take(wanted, file)),
                );
            }
            Message::Take(wanted, file) => self.take_file(wanted, file),
            Message::Took(Ok(taken)) => self.took_file(taken),
            Message::Took(Err(why)) => self.refused = Some(why),
            Message::ExportTemplate => self.export_template(),
            Message::SaveTemplate(cap, path) => self.later(move |news| {
                // The dialog has asked whether to write over one that is there.
                let saved = files::save(&path, template(&cap).as_bytes());
                let saved = saved.map(|()| Taken::Template(path));
                news(tell(Message::Took(
                    saved.map_err(|error| error.to_string()),
                )));
            }),
            _ => {}
        }
    }

    /// What a file is for that was dropped on the window.
    fn wanted_for(&self, file: &Path) -> Wanted {
        let is_svg = file
            .extension()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("svg"));
        let glyph = self
            .legends
            .glyph
            .as_ref()
            .filter(|name| can_be_glyph(name));
        match glyph {
            _ if !is_svg => Wanted::Font,
            Some(name) if self.legends.screen == Screen::Typography => Wanted::Glyph(name.clone()),
            _ => Wanted::Artwork,
        }
    }

    /// Copy a file into the project.
    fn take_file(&mut self, wanted: Wanted, file: PathBuf) {
        // Fonts and glyphs are named in the keyset. If that cannot be, the copy would be of no use.
        let is_locked = self.project.locked().any(|own| own == KEYSET_FILE);
        if wanted != Wanted::Artwork && (is_locked || self.own_file().is_none()) {
            let why = EditError::Locked(KEYSET_FILE.to_owned());
            self.refused = Some(why.to_string());
            return;
        }
        let project = self.project.folder().to_owned();
        let palette = self.keyset.palette.clone();
        let own = self
            .own_file()
            .map(|own| own.icons.names().map(str::to_owned).collect());
        let icons: Vec<String> = own.unwrap_or_default();
        self.later(move |news| {
            let taken = match wanted {
                Wanted::Font => add_font(&project, &file).map(Taken::Font),
                Wanted::Glyph(name) => {
                    let glyph = add_glyph(&project, &file);
                    glyph.map(|glyph| Taken::Glyph(name, glyph))
                }
                Wanted::Artwork => kind_of(&file, &palette).and_then(|kind| {
                    let icons: Vec<&str> = icons.iter().map(String::as_str).collect();
                    let name = add_svg(&project, &file, kind, &icons)?;
                    let was = file.file_name().unwrap_or_default().to_string_lossy();
                    let art = match kind {
                        Kind::Novelty => Chosen::Novelty(name),
                        Kind::Icon => Chosen::Icon(name),
                    };
                    Ok(Taken::Artwork(art, was.into_owned()))
                }),
            };
            news(tell(Message::Took(
                taken.map_err(|error| error.to_string()),
            )));
        });
    }

    fn took_file(&mut self, taken: Taken) {
        let news = match taken {
            Taken::Font(Added { what, made }) => {
                let (name, face) = what;
                let own = self.own_file();
                let name = own.map_or_else(|| name.clone(), |own| free_face(own, &name));
                let copied = face.file.clone();
                let edit = Edit::SetFace {
                    name: name.clone(),
                    face,
                };
                if !self.is_named(edit, made) {
                    return;
                }
                self.legends.screen = Screen::Typography;
                self.legends.side = crate::legends::Side::Rules;
                self.legends.face = Some(name.clone());
                self.look_again(copied);
                format!("{name} is one of your fonts now. Say what it is for.")
            }
            Taken::Glyph(name, Added { what: glyph, made }) => {
                let copied = match &glyph {
                    Glyph::File(file) => Some(file.clone()),
                    Glyph::Path { .. } => None,
                };
                let edit = Edit::SetGlyph {
                    name: name.clone(),
                    glyph,
                };
                if !self.is_named(edit, made) {
                    return;
                }
                self.legends.glyph = None;
                if let Some(file) = copied {
                    self.look_again(file);
                }
                format!("“{name}” has a shape of your own now.")
            }
            Taken::Artwork(art, was) => {
                let (file, what) = match &art {
                    Chosen::Novelty(name) => (
                        format!("{NOVELTIES}/{name}.svg"),
                        "It is in your project now. Put it on a key.",
                    ),
                    Chosen::Icon(name) => (
                        format!("{ICONS}/{name}.svg"),
                        "It is an icon, as it has no layer called legend, sub or sub2.",
                    ),
                };
                self.legends.screen = Screen::Novelties;
                self.legends.side = crate::legends::Side::Rules;
                (self.legends.art, self.legends.placed) = (Some(art), Placed::First);
                self.look_again(file.clone());
                if file.ends_with(&format!("/{was}")) {
                    format!("{file}: {what}")
                } else {
                    // Somebody else's file has the name, or it is none for every system.
                    format!("{was} is {file} here. {what}")
                }
            }
            Taken::Template(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if let Some(own) = self.project.inside(&path) {
                    let novelty = own.strip_prefix(&format!("{NOVELTIES}/"));
                    let novelty = novelty.and_then(|name| name.strip_suffix(".svg"));
                    if let Some(novelty) = novelty {
                        self.legends.art = Some(Chosen::Novelty(novelty.to_owned()));
                    }
                    self.look_again(own);
                }
                format!("{name} is ready. Draw in its layers legend, sub and sub2.")
            }
        };
        self.news = Some(news);
    }

    /// Name a file in the keyset that was copied into the project, and say whether that was possible.
    /// If not, nobody has any use for the copy, and `made` is taken away again.
    fn is_named(&mut self, edit: Edit, made: Option<String>) -> bool {
        let is_named = self.edited(false, |_| edit);
        if let Some(made) = made.filter(|_| !is_named) {
            // If it cannot be deleted, it is a file that nothing names.
            let _ = std::fs::remove_file(self.project.folder().join(made));
        }
        is_named
    }

    /// Take in a file that has just come into the project, before the watcher tells of it.
    fn look_again(&mut self, file: String) {
        self.change(app::Message::Follow(Change::Files(vec![file])));
    }

    /// The cap that a template would be for.
    pub fn template_cap(&self) -> Option<CapSpec> {
        let shown = self.legends.drawn.cap.what.as_ref()?;
        (self.legends.screen == Screen::Novelties).then_some(shown.cap)
    }

    fn export_template(&mut self) {
        let Some(cap) = self.template_cap() else {
            return;
        };
        let project = self.project.folder().to_owned();
        let name: String = cap.to_string().replace(' ', "-");
        let own = project.join(NOVELTIES);
        let folder = if own.is_dir() { own } else { project };
        let dialog = AsyncFileDialog::new()
            .set_title("Save a template to draw in")
            .set_directory(folder)
            .set_file_name(format!("{name}.svg"))
            .add_filter("SVG drawings", &["svg"]);
        self.ask(
            move || dialog.save_file(),
            move |path| tell(Message::SaveTemplate(cap, path)),
        );
    }
}
