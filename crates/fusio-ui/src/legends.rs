//! Legends and art: fonts, scripts, custom legends and novelties.
//!
//! - [`Legends`]: what this part knows besides the project, and what happens in it.
//! - [`fields`]: what is typed there.
//! - [`drawing`]: its pictures, which are drawn beside the window's own work.
//! - [`files`]: fonts and SVG files on their way into the project, and the template on its way out.

pub mod drawing;
pub mod fields;
pub mod files;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use fusio_core::kit::kit::Key;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{Art, KeysetFile, KitFile, LegendContent, LegendEntry};
use fusio_core::surface::Anchor;
use fusio_core::surface::legends::{ModifierForm, standard};
use fusio_studio::artwork::{Artwork, IconCard, NoveltyCard};
use fusio_studio::edit::{Edit, KeyChange, KeyRef, free_name};
use fusio_studio::spatial::KeyAt;
use fusio_studio::typography;
use iced::Size;
use kurbo::Vec2;

use crate::app::{Grip, Studio};
use drawing::Drawn;
use files::{Taken, Wanted};

/// A step of artwork that is dragged, in millimetres.
const STEP: f64 = 0.05;
/// Snap step when dragging a custom legend item on the full-stage canvas, in millimetres.
const ITEM_STEP: f64 = 0.25;

#[derive(Debug, Clone)]
pub enum Message {
    /// An SVG or a font was dropped on the window.
    Dropped(PathBuf),
    Show(Screen),
    ShowSide(Side),
    /// Let somebody choose a file for this.
    Browse(Wanted),
    /// These files were chosen for it.
    Take(Wanted, PathBuf),
    Took(Result<Taken, String>),
    /// Ask where a template for the cap that shows is to go.
    ExportTemplate,
    /// Save it there.
    SaveTemplate(CapSpec, PathBuf),
    /// The picture there may be so large.
    Sized(Slot, Size),

    /// See what a face is for, or close it.
    OpenFace(String),
    /// Work on another kit.
    ChooseKit(usize),
    /// Choose a modifier for a rule, or no more.
    AddRule(bool),
    /// Let this modifier print otherwise than the others.
    MakeRule(String),
    /// The name of a glyph that is about to be made. `None`: there is none.
    NameGlyph(Option<String>),

    /// See a legend of the keyset's own, and work on it.
    ChooseLegend(String),
    AddLegend,
    /// Make a legend of about this name.
    MakeLegend(String, LegendEntry),
    ChooseItem(usize),
    /// Add a text or an icon to the legend, and work on it.
    AddItem(LegendContent),
    /// Change the active custom legend item's anchor from the on-stage 3×3 dots.
    AnchorItem(Anchor),
    /// Expand or collapse advanced custom legend margins and font override controls.
    ToggleAdvanced,
    /// Filter text for the searchable key picker (Novelty / Custom Legend apply).
    SearchKey(String),
    /// Apply a custom legend to the chosen key(s) in 1 Undo step.
    PutLegendOn(String, Vec<KeyRef>),

    ChooseArt(Chosen),
    /// Place artwork on this key.
    ChooseKey(Placed),
    /// Let keys wear the novelty that is worked on, and place it there.
    PutOn(Vec<KeyRef>),
    /// Reset worn novelty anchor to Middle and offset to `[0.0, 0.0]` in 1 Undo step.
    CenterArt,
    /// Open the active project SVG file in the system default editor.
    OpenSvg,
    /// Move the artwork or custom legend item by so much from where it was when this began, in mm.
    Drag(Grip, Vec2),
    /// Leave it there.
    Drop,
}

impl Message {
    /// Whether nobody has done anything.
    pub fn is_passive(&self) -> bool {
        matches!(self, Self::Sized(..) | Self::Took(_))
    }
}

/// What the middle shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Typography,
    Custom,
    Novelties,
}

/// What the right column of the first screen is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Side {
    /// How a kit prints the standard legends.
    #[default]
    Rules,
    /// The keyset's own legends.
    Custom,
}

/// A picture of this part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Scripts,
    Forms,
    /// One cap: that of a legend, or that of artwork.
    Cap,
}

/// A piece of artwork.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chosen {
    /// By the name that keys use.
    Novelty(String),
    Icon(String),
}

/// The keys whose artwork is placed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Placed {
    /// The first that wears it.
    #[default]
    First,
    On(KeyRef),
    /// Each that wears it.
    All,
}

/// What this part knows besides the project.
#[derive(Debug, Default)]
pub struct Legends {
    pub screen: Screen,
    pub side: Side,
    /// The face that is open.
    pub face: Option<String>,
    pub adds_rule: bool,
    /// The name of a glyph that is about to be made.
    pub glyph: Option<String>,
    /// The legend of the keyset's own that was chosen, and the item of it.
    legend: Option<String>,
    item: usize,
    art: Option<Chosen>,
    placed: Placed,
    /// Where artwork was when somebody began to drag it.
    dragged: Option<Vec<(KeyRef, Art)>>,
    /// Active custom legend item offset captured at drag start: `(legend_id, item_idx, dx, dy)`.
    dragged_item: Option<(String, usize, f64, f64)>,
    /// Whether advanced margins and font override controls are expanded in Custom Legend inspector.
    pub advanced: bool,
    /// Search query for the inline searchable key picker.
    pub key_search: String,
    pub drawn: Drawn,
}

impl Legends {
    /// Nobody drags artwork or legend items any more.
    pub fn leave_art(&mut self) {
        self.dragged = None;
        self.dragged_item = None;
    }
}

impl Studio {
    /// Something happened in this part.
    pub fn in_legends(&mut self, message: Message) {
        let own = &mut self.legends;
        match message {
            Message::Show(screen) => {
                own.screen = screen;
                own.key_search.clear();
                own.leave_art();
                if screen == Screen::Custom {
                    own.side = Side::Custom;
                } else if screen == Screen::Typography && own.side == Side::Custom {
                    own.side = Side::Rules;
                }
            }
            Message::ShowSide(side) => {
                own.side = side;
                own.key_search.clear();
                own.leave_art();
                own.screen = match side {
                    Side::Rules => Screen::Typography,
                    Side::Custom => Screen::Custom,
                };
            }
            Message::Sized(slot, size) => own.drawn.sized(slot, size),
            Message::OpenFace(name) => {
                own.face = (own.face.as_ref() != Some(&name)).then_some(name);
            }
            // It may come from a view that is older than the last change.
            Message::ChooseKit(kit) if kit >= self.keyset.kits.len() => {}
            Message::ChooseKit(kit) => {
                self.kit = kit;
                own.adds_rule = false;
            }
            Message::AddRule(adds) => own.adds_rule = adds,
            Message::MakeRule(modifier) => self.make_rule(&modifier),
            Message::NameGlyph(name) => own.glyph = name,
            Message::ChooseLegend(id) => {
                (own.legend, own.item) = (Some(id), 0);
                (own.screen, own.side) = (Screen::Custom, Side::Custom);
                own.key_search.clear();
                own.leave_art();
            }
            Message::ChooseItem(item) => {
                own.item = item;
                own.dragged_item = None;
            }
            message => self.in_legends_action(message),
        }
    }

    fn in_legends_action(&mut self, message: Message) {
        let own = &mut self.legends;
        match message {
            Message::AddItem(content) => {
                own.item = usize::MAX;
                if let Some(edit) = self.with_new_item(content) {
                    self.edit(false, |_| edit);
                }
            }
            Message::AnchorItem(anchor) => {
                if let Some(edit) = self.with_item(|item| item.at = anchor) {
                    self.edit(false, |_| edit);
                }
            }
            Message::ToggleAdvanced => own.advanced = !own.advanced,
            Message::SearchKey(text) => own.key_search = text,
            Message::PutLegendOn(id, keys) => {
                own.key_search.clear();
                if !keys.is_empty() {
                    let change = KeyChange {
                        legend: Some(id),
                        form: Some(None),
                        art: Some(None),
                        prints: Some(None),
                        ..KeyChange::default()
                    };
                    self.edit(false, |_| Edit::ChangeKeys { keys, change });
                }
            }
            Message::AddLegend => {
                let legend = typography::new_legend(LegendContent::Text("Text".to_owned()));
                self.add_legend("My legend", legend);
            }
            Message::MakeLegend(name, legend) => self.add_legend(&name, legend),
            Message::ChooseArt(art) => {
                (own.art, own.placed) = (Some(art), Placed::First);
                own.key_search.clear();
                own.leave_art();
            }
            Message::ChooseKey(placed) => own.placed = placed,
            Message::PutOn(keys) => {
                own.key_search.clear();
                self.put_on(keys);
            }
            Message::CenterArt => self.center_art(),
            Message::OpenSvg => self.open_active_svg(),
            Message::Drag(_, by) => {
                if self.legends.screen == Screen::Custom {
                    self.drag_legend_item(by);
                } else {
                    self.drag_art(by);
                }
            }
            Message::Drop => {
                own.leave_art();
                self.keep_going_on();
            }
            Message::Dropped(_)
            | Message::Browse(_)
            | Message::Take(..)
            | Message::Took(_)
            | Message::ExportTemplate
            | Message::SaveTemplate(..) => self.with_files(message),
            _ => {}
        }
    }

    /// Close open transient UI state inside Legends & Art on Escape.
    pub fn leave_legends(&mut self) -> bool {
        let own = &mut self.legends;
        if !std::mem::take(&mut own.key_search).is_empty() {
            return true;
        }
        if own.glyph.take().is_some()
            || std::mem::take(&mut own.adds_rule)
            || own.face.take().is_some()
        {
            return true;
        }
        false
    }

    /// The keyset's file.
    pub fn own_file(&self) -> Option<&KeysetFile> {
        self.project.now().keyset.as_deref()
    }

    /// The file of the kit that is worked on, with its id.
    pub fn own_kit(&self) -> Option<(&str, &KitFile)> {
        let id = &*self.keyset.kits.get(self.kit)?.id;
        Some((id, self.project.now().kits.get(id)?))
    }

    // ------------------------------------------------------------------------------- legends

    fn make_rule(&mut self, modifier: &str) {
        self.legends.adds_rule = false;
        let Some((id, kit)) = self.own_kit() else {
            return;
        };
        // Whoever wants a rule wants something other than what the kit does.
        let form = match kit.legends.mods {
            ModifierForm::Icon => ModifierForm::Both,
            ModifierForm::Text | ModifierForm::Both => ModifierForm::Icon,
        };
        let options = typography::with_rule(&kit.legends, modifier, Some(form));
        let id = id.to_owned();
        self.edit(false, |_| Edit::SetKitLegends { id, options });
    }

    /// The legend of the keyset's own that is worked on: the one that was chosen, or the first.
    pub fn own_legend(&self) -> Option<(&str, &LegendEntry)> {
        let legends = &self.own_file()?.legends;
        let chosen = self.legends.legend.as_deref();
        let chosen = chosen.and_then(|id| legends.iter().find(|(own, _)| *own == id));
        chosen.or_else(|| legends.iter().next())
    }

    /// Which of its texts and icons is worked on.
    pub fn own_item(&self) -> usize {
        let items = self
            .own_legend()
            .map_or(0, |(_, legend)| typography::items(legend).len());
        self.legends.item.min(items.saturating_sub(1))
    }

    fn add_legend(&mut self, name: &str, legend: LegendEntry) {
        let Some(file) = self.own_file() else { return };
        let standard = standard::names();
        let taken = file.legends.names();
        let taken = taken.chain(standard.iter().map(|legend| &*legend.name));
        let id = free_name(name, " ", taken);
        let is_added = self.edited(false, |_| Edit::SetLegend {
            id: id.clone(),
            legend,
        });
        if is_added {
            self.in_legends(Message::ChooseLegend(id));
        }
    }

    /// The legend that is worked on has this name now.
    pub fn legend_is_now(&mut self, name: String) {
        self.legends.legend = Some(name);
    }

    // ------------------------------------------------------------------------------- artwork

    pub fn artwork(&self) -> Option<&Artwork> {
        self.legends.drawn.artwork.what.as_deref()
    }

    /// The artwork that is worked on: what was chosen, or else what there is.
    pub fn own_art(&self) -> Option<Chosen> {
        let artwork = self.artwork()?;
        let is_there = |chosen: &&Chosen| match chosen {
            Chosen::Novelty(name) => artwork.novelty(name).is_some(),
            Chosen::Icon(name) => artwork.icon(name).is_some(),
        };
        let first = || {
            let novelty = artwork.own.first().or_else(|| artwork.fusio.first());
            novelty.map(|card| Chosen::Novelty(card.name.clone()))
        };
        self.legends
            .art
            .as_ref()
            .filter(is_there)
            .cloned()
            .or_else(first)
    }

    /// The novelty that is worked on.
    pub fn own_novelty(&self) -> Option<&NoveltyCard> {
        match self.own_art()? {
            Chosen::Novelty(name) => self.artwork()?.novelty(&name),
            Chosen::Icon(_) => None,
        }
    }

    /// The keys whose artwork is placed.
    pub fn art_keys(&self) -> Vec<KeyRef> {
        let Some(card) = self.own_novelty() else {
            return Vec::new();
        };
        let first = || card.worn.first().cloned().into_iter().collect();
        match &self.legends.placed {
            Placed::All => card.worn.clone(),
            Placed::On(key) if card.worn.contains(key) => vec![key.clone()],
            Placed::On(_) | Placed::First => first(),
        }
    }

    fn put_on(&mut self, keys: Vec<KeyRef>) {
        let Some(Chosen::Novelty(name)) = self.own_art() else {
            return;
        };
        self.legends.placed = match &keys[..] {
            [only] => Placed::On(only.clone()),
            _ => Placed::All,
        };
        let change = wear(Some(&name));
        self.edit(false, |_| Edit::ChangeKeys { keys, change });
    }

    /// The keys as they are in their files, with their artwork.
    pub fn placed_art(&self) -> Vec<(KeyRef, Art)> {
        let kits = &self.project.now().kits;
        let keys = self.art_keys().into_iter();
        let placed = keys.filter_map(|at| {
            let entry = kits.get(&at.kit)?.keys.get(at.key)?;
            Some((at, entry.art.clone()?))
        });
        placed.collect()
    }

    /// Where a key of a file is among the ones that show.
    pub fn key_at(&self, at: &KeyRef) -> Option<(KeyAt, &Key)> {
        let kit = self.keyset.kits.iter().position(|kit| kit.id == at.kit)?;
        let mut keys = self.keyset.kits[kit].keys.iter().enumerate();
        let (key, own) = keys.find(|(_, key)| key.index == at.key)?;
        Some((KeyAt { kit, key }, own))
    }

    /// Place the artwork of the chosen keys otherwise, each from where it is.
    pub fn place_art(placed: Vec<(KeyRef, Art)>, change: impl Fn(&mut Art)) -> Edit {
        let mut alike: Vec<(Vec<KeyRef>, Art)> = Vec::new();
        for (at, mut art) in placed {
            change(&mut art);
            match alike.iter_mut().find(|(_, own)| *own == art) {
                Some((keys, _)) => keys.push(at),
                None => alike.push((vec![at], art)),
            }
        }
        let edits = alike.into_iter().map(|(keys, art)| Edit::ChangeKeys {
            keys,
            change: KeyChange {
                art: Some(Some(art)),
                ..KeyChange::default()
            },
        });
        Edit::Several(edits.collect())
    }

    /// The change that hangs the artwork of the chosen keys from another place.
    pub fn anchor_edit(&self, at: Anchor) -> Edit {
        Self::place_art(self.placed_art(), |art| art.at = at)
    }

    /// Reset anchor to Middle and offset to `[0.0, 0.0]` on the active worn novelty in 1 Undo step.
    fn center_art(&mut self) {
        let placed = self.placed_art();
        if placed.is_empty() {
            return;
        }
        let edit = Self::place_art(placed, |art| {
            art.at = Anchor::Middle;
            art.offset = [0.0, 0.0];
        });
        self.edit(false, |_| edit);
    }

    /// Launch the OS default editor for the active project SVG file (non-blocking).
    fn open_active_svg(&mut self) {
        let rel = match self.own_art() {
            Some(Chosen::Novelty(name)) => self
                .artwork()
                .and_then(|a| a.novelty(&name))
                .and_then(NoveltyCard::file),
            Some(Chosen::Icon(name)) => self
                .artwork()
                .and_then(|a| a.icon(&name))
                .map(IconCard::file),
            None => None,
        };
        let Some(rel) = rel else {
            return;
        };
        let path = match safe_project_svg(self.project.folder(), &rel) {
            Ok(path) => path,
            Err(err) => {
                self.refused = Some(err);
                return;
            }
        };
        let mut cmd = if cfg!(target_os = "macos") {
            let mut c = std::process::Command::new("open");
            c.arg(&path);
            c
        } else if cfg!(target_os = "windows") {
            let mut c = fusio_core::process::quiet("explorer");
            c.arg(&path);
            c
        } else {
            let mut c = std::process::Command::new("xdg-open");
            c.arg(&path);
            c
        };
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Err(err) = cmd.spawn() {
            self.refused = Some(format!("could not open SVG: {err}"));
        }
    }

    fn drag_legend_item(&mut self, by: Vec2) {
        let (id, idx, origin_x, origin_y) = if let Some(start) = self.legends.dragged_item.clone() {
            start
        } else {
            let Some((id, legend)) = self.own_legend() else {
                return;
            };
            let idx = self.own_item();
            let Some(item) = typography::items(legend).get(idx) else {
                return;
            };
            let start = (id.to_owned(), idx, item.dx, item.dy);
            self.legends.dragged_item = Some(start.clone());
            start
        };
        let snap = |val: f64| ((val / ITEM_STEP).round() * ITEM_STEP * 1e3).round() / 1e3 + 0.0;
        let dx = snap(origin_x + by.x);
        let dy = snap(origin_y + by.y);
        let Some(legend) = self.own_file().and_then(|f| f.legends.get(&id)).cloned() else {
            return;
        };
        let mut items = typography::items(&legend).to_vec();
        let Some(item) = items.get_mut(idx) else {
            return;
        };
        if (item.dx - dx).abs() < 1e-6 && (item.dy - dy).abs() < 1e-6 {
            return;
        }
        item.dx = dx;
        item.dy = dy;
        let updated = typography::with_items(&legend, items);
        self.edit(true, |_| Edit::SetLegend {
            id,
            legend: updated,
        });
    }

    fn drag_art(&mut self, by: Vec2) {
        let placed = match self.legends.dragged.take() {
            Some(placed) => placed,
            None => self.placed_art(),
        };
        self.legends.dragged = Some(placed.clone());
        if placed.is_empty() {
            return;
        }
        let by = [by.x, by.y];
        self.edit(true, |_| {
            Self::place_art(placed, |art| {
                for (place, by) in art.offset.iter_mut().zip(by) {
                    // Adding 0 takes the sign off a zero.
                    *place = ((*place + by) / STEP).round() * STEP;
                    *place = (*place * 1e3).round() / 1e3 + 0.0;
                }
            })
        });
    }
}

/// Resolve a project-relative SVG path, rejecting traversal and symlinks escaping `folder`.
pub(crate) fn safe_project_svg(
    folder: &std::path::Path,
    rel: &str,
) -> Result<std::path::PathBuf, String> {
    if rel.is_empty() || fusio_core::files::leads_outside(rel) {
        return Err(format!("refusing to open path outside project: {rel}"));
    }
    let path = folder.join(rel);
    if !path.is_file() {
        return Err(format!("{} is not on disk", path.display()));
    }
    let root = folder
        .canonicalize()
        .map_err(|err| format!("could not resolve project folder: {err}"))?;
    let resolved = path
        .canonicalize()
        .map_err(|err| format!("could not resolve SVG path: {err}"))?;
    if !resolved.starts_with(&root) {
        return Err(format!("refusing to open SVG outside project: {rel}"));
    }
    Ok(resolved)
}

/// What changes a key into one that wears a novelty, or none.
pub fn wear(novelty: Option<&str>) -> KeyChange {
    KeyChange {
        art: Some(novelty.map(|name| Art::from(name.to_owned()))),
        // A novelty prints instead of the legend, in no form or print override of it.
        form: novelty.map(|_| None),
        prints: novelty.map(|_| None),
        ..KeyChange::default()
    }
}

#[cfg(test)]
mod path_safety_tests {
    use super::safe_project_svg;

    #[test]
    fn safe_project_svg_rejects_traversal_and_outside_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let good = root.path().join("novelties/ok.svg");
        let bad_target = outside.path().join("secret.svg");
        std::fs::create_dir_all(good.parent().unwrap()).unwrap();
        std::fs::write(&good, "<svg/>").unwrap();
        std::fs::write(&bad_target, "<svg/>").unwrap();

        assert!(safe_project_svg(root.path(), "novelties/ok.svg").is_ok());
        assert!(safe_project_svg(root.path(), "../outside.svg").is_err());
        assert!(safe_project_svg(root.path(), "novelties/../../outside.svg").is_err());

        #[cfg(unix)]
        {
            let link = root.path().join("novelties/escape.svg");
            std::os::unix::fs::symlink(&bad_target, &link).unwrap();
            assert!(safe_project_svg(root.path(), "novelties/escape.svg").is_err());
        }
    }
}
