//! Every change that can be made to a project.
//!
//! An [`Edit`] says what to do, and [`Edit::apply`] does it to a draft or tells why it cannot. What
//! refers to a thing by its name follows when the name changes, and a thing that is still in use
//! cannot be deleted. A key whose legend has no icon any more loses the form that it had. Whether the
//! result makes sense, such as keys that lie on each other, is not for an edit to say: people have to
//! get from one good state to the next.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use fusio_core::files;
use fusio_core::kit::keyset::{DEFAULT_COLOURWAY, KEYSET_FILE};
use fusio_core::profile::{CapShape, ProfileId, SculptRow};
use fusio_core::schema::{
    Art, ColourRef, Colourway, FontFace, Glyph, KeyEntry, KeyHoming, KeyPrints, KeysetFile,
    KitEntry, KitFile, LayoutFile, LayoutRef, LegendEntry, LegendOptions, LocaleFile, LocaleRef,
    NameMap, PaletteColour, Placement, Style,
};
use fusio_core::surface::legends::{ModifierForm, Script};

use crate::colourways;
use crate::draft::{ProjectDraft, kit_path};
use crate::typography::{self, takes_form};

/// A key by its kit's id and its place in the `keys` of the kit's file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyRef {
    pub kit: String,
    pub key: usize,
}

/// A change to a project.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    // The keyset.
    SetName(String),
    /// `bottom_row`: `None` for the profile's usual one.
    SetProfile {
        profile: ProfileId,
        bottom_row: Option<SculptRow>,
    },
    SetBackdrop(ColourRef),
    /// The kit sheet's pictures.
    SetSheet {
        size: [u32; 2],
        margin: f64,
    },
    SetCameras(NameMap<Vec<String>>),
    RenameCamera {
        name: String,
        new: String,
    },

    // Colours and styles. Setting one that is not there adds it.
    SetColour {
        name: String,
        colour: PaletteColour,
    },
    RenameColour {
        name: String,
        new: String,
    },
    DeleteColour(String),
    SetStyle {
        name: String,
        style: Style,
    },
    RenameStyle {
        name: String,
        new: String,
    },
    DeleteStyle(String),
    SetColourway {
        name: String,
        colourway: Colourway,
    },
    /// A new one that looks like another one.
    AddColourway {
        name: String,
        like: String,
    },
    RenameColourway {
        name: String,
        new: String,
    },
    DeleteColourway(String),
    /// Give the keyset the colours of this one. Those that it had become a colourway.
    UseColourway(String),
    /// A change to a colour, a style or the backdrop as this colourway has them, `default` too. The
    /// others look as before, which they do not after the same change without this. Any other change
    /// is for all of them.
    InColourway {
        name: String,
        edit: Box<Edit>,
    },

    // Kits.
    /// A new kit, and where its corner lies on the sheet.
    AddKit {
        id: String,
        kit: KitFile,
        at: [f64; 2],
    },
    RenameKit {
        id: String,
        name: String,
    },
    MoveKit {
        id: String,
        at: [f64; 2],
    },
    /// Take a kit out of the keyset. Its file stays where it is.
    DeleteKit(String),
    /// Change the order of the kits in `keyset.json` (their default priority and sidebar order).
    ReorderKits(Vec<String>),
    SetKitLegends {
        id: String,
        options: LegendOptions,
    },

    // Keys.
    AddKeys {
        kit: String,
        keys: Vec<KeyEntry>,
    },
    ChangeKeys {
        keys: Vec<KeyRef>,
        change: KeyChange,
    },
    MoveKeys {
        keys: Vec<KeyRef>,
        by: [f64; 2],
    },
    /// Move keys from their current kit(s) into `to`, preserving all properties, auto-packing into
    /// `to`, and optionally closing gaps left behind in the source kit(s).
    MoveKeysToKit {
        keys: Vec<KeyRef>,
        to: String,
        tidy_source: bool,
    },
    DeleteKeys(Vec<KeyRef>),
    /// Put the keys of a kit that start at this height beside each other, from the leftmost on.
    CloseRow {
        kit: String,
        y: f64,
    },

    // Keyboards.
    SetPlacement {
        name: String,
        placement: Placement,
    },
    RenamePlacement {
        name: String,
        new: String,
    },
    DeletePlacement(String),
    SetLayout {
        path: String,
        layout: LayoutFile,
    },
    SetLocale {
        path: String,
        locale: LocaleFile,
    },

    // Legends.
    SetFace {
        name: String,
        face: FontFace,
    },
    DeleteFace(String),
    SetFonts {
        default: Option<String>,
        scripts: BTreeMap<Script, String>,
    },
    SetGlyph {
        name: String,
        glyph: Glyph,
    },
    DeleteGlyph(String),
    SetLegend {
        id: String,
        legend: LegendEntry,
    },
    /// Give a legend another name, wherever keys and other legends name it.
    RenameLegend {
        id: String,
        new: String,
    },
    DeleteLegend(String),

    /// Several changes as one, or none of them if one is not possible.
    Several(Vec<Edit>),
}

/// What to change on keys: the fields that are there. Where a field may be left out in the file,
/// `Some(None)` leaves it out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyChange {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub rotation_deg: Option<f64>,
    pub row: Option<SculptRow>,
    pub style: Option<String>,
    pub legend: Option<String>,
    pub shape: Option<Option<CapShape>>,
    pub homing: Option<Option<KeyHoming>>,
    pub window: Option<bool>,
    pub form: Option<Option<ModifierForm>>,
    pub prints: Option<Option<KeyPrints>>,
    pub art: Option<Option<Art>>,
}

/// Why an edit is not possible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("keyset.json cannot be read, so it cannot be changed")]
    NoKeyset,
    #[error("{0} is not there or cannot be read, so it cannot be changed")]
    NoFile(String),
    #[error("{0} has a mistake in it that has to be corrected first: a change here would lose it")]
    Locked(String),
    #[error("there is no {kind} '{name}'")]
    Unknown { kind: &'static str, name: String },
    #[error("there is a {kind} '{name}' already")]
    Taken { kind: &'static str, name: String },
    #[error("'{name}' cannot be the name of a {kind}: {why}")]
    BadName {
        kind: &'static str,
        name: String,
        why: String,
    },
    #[error("the {kind} '{name}' is in use by {by}")]
    InUse {
        kind: &'static str,
        name: String,
        by: String,
    },
    #[error("there is no key {} in {}", .0.key, kit_path(&.0.kit))]
    NoKey(KeyRef),
    #[error("a place, a size or an angle is a number, and this is none")]
    NoNumber,
}

pub(crate) type Done = Result<(), EditError>;

fn unknown(kind: &'static str, name: &str) -> EditError {
    EditError::Unknown {
        kind,
        name: name.to_owned(),
    }
}

/// A length in units without what adding up decimals leaves.
fn tidy(units: f64) -> f64 {
    // Adding 0 takes the sign off a zero.
    (units * 1e6).round() / 1e6 + 0.0
}

impl Edit {
    /// Make the change. If it is not possible, a part of it may have been made: apply it to a copy.
    pub fn apply(&self, draft: &mut ProjectDraft) -> Done {
        self.check_numbers()?;
        match self {
            Self::Several(edits) => return edits.iter().try_for_each(|edit| edit.apply(draft)),
            Self::AddKit { .. }
            | Self::RenameKit { .. }
            | Self::MoveKit { .. }
            | Self::DeleteKit(_)
            | Self::ReorderKits(_)
            | Self::SetKitLegends { .. } => return self.apply_to_kits(draft),
            Self::AddKeys { .. }
            | Self::ChangeKeys { .. }
            | Self::MoveKeys { .. }
            | Self::MoveKeysToKit { .. }
            | Self::DeleteKeys(_)
            | Self::CloseRow { .. } => return self.apply_to_keys(draft),
            Self::SetFace { .. }
            | Self::DeleteFace(_)
            | Self::SetFonts { .. }
            | Self::SetGlyph { .. }
            | Self::DeleteGlyph(_)
            | Self::SetLegend { .. }
            | Self::RenameLegend { .. }
            | Self::DeleteLegend(_) => return self.apply_to_legends(draft),
            Self::InColourway { name, edit } => {
                return match &**edit {
                    Self::SetColour { .. } | Self::SetStyle { .. } | Self::SetBackdrop(_) => {
                        colourways::change(keyset(draft)?, name, edit)
                    }
                    Self::Several(edits) => {
                        let mut edits = edits.iter().cloned();
                        edits.try_for_each(|edit| edit.in_colourway(name).apply(draft))
                    }
                    edit => edit.apply(draft),
                };
            }
            Self::DeleteStyle(name) => check_style_is_free(draft, name)?,
            _ => {}
        }
        self.apply_to_keyset(draft)
    }

    fn apply_to_keyset(&self, draft: &mut ProjectDraft) -> Done {
        let keyset = keyset(draft)?;
        match self.clone() {
            Self::SetName(name) => keyset.name = name,
            Self::SetProfile {
                profile,
                bottom_row,
            } => {
                keyset.profile = profile;
                keyset.bottom_row = bottom_row;
                for kit in draft
                    .kits
                    .values_mut()
                    .filter(|k| k.profile.is_some_and(|p| p != profile))
                {
                    Arc::make_mut(kit).profile = None;
                }
            }
            Self::SetBackdrop(colour) => keyset.backdrop = colour,
            Self::SetSheet { size, margin } => {
                keyset.size = size;
                keyset.margin = margin;
            }
            Self::SetCameras(cameras) => keyset.cameras = cameras,
            Self::RenameCamera { name, new } => {
                check_file_name("camera", &new)?;
                rename(&mut keyset.cameras, "camera", &name, &new)?;
            }
            Self::SetColour { name, colour } => {
                check_colour_name(&name)?;
                keyset.palette.insert(name, colour);
            }
            Self::RenameColour { name, new } => rename_colour(keyset, &name, &new)?,
            Self::DeleteColour(name) => delete_colour(keyset, &name)?,
            Self::SetStyle { name, style } => {
                check_not_empty("style", &name)?;
                keyset.styles.insert(name, style);
            }
            Self::RenameStyle { name, new } => rename_style(draft, &name, &new)?,
            Self::DeleteStyle(name) => delete_style(keyset, &name)?,
            Self::SetColourway { name, colourway } => colourways::set(keyset, &name, colourway)?,
            Self::AddColourway { name, like } => colourways::add(keyset, &name, &like)?,
            Self::RenameColourway { name, new } => colourways::rename(keyset, &name, &new)?,
            Self::UseColourway(name) => colourways::choose(keyset, &name)?,
            Self::DeleteColourway(name) => {
                let gone = keyset.colourways.remove(&name);
                gone.ok_or_else(|| unknown("colourway", &name))?;
            }
            Self::SetPlacement { name, placement } => {
                check_placement(keyset, &name, &placement)?;
                keyset.placements.insert(name, placement);
                forget_layouts(draft);
            }
            Self::RenamePlacement { name, new } => rename_placement(keyset, &name, &new)?,
            Self::DeletePlacement(name) => {
                let gone = keyset.placements.remove(&name);
                gone.ok_or_else(|| unknown("keyboard", &name))?;
                forget_layouts(draft);
            }
            Self::SetLayout { path, layout } => {
                check_layout_path(&path)?;
                draft.layouts.insert(path, Arc::new(layout));
            }
            Self::SetLocale { path, locale } => {
                check_locale_path(&path)?;
                draft.locales.insert(path, Arc::new(locale));
            }
            _ => unreachable!("done above"),
        }
        Ok(())
    }

    fn apply_to_legends(&self, draft: &mut ProjectDraft) -> Done {
        let before = draft.clone();
        self.change_legends(draft)?;
        typography::drop_forms(&before, draft);
        Ok(())
    }

    fn change_legends(&self, draft: &mut ProjectDraft) -> Done {
        match self {
            Self::RenameLegend { id, new } => return typography::rename(draft, id, new),
            Self::DeleteLegend(id) => typography::check_free(draft, id)?,
            Self::DeleteFace(name) => return delete_face(draft, name),
            _ => {}
        }
        let keyset = keyset(draft)?;
        match self.clone() {
            Self::SetFace { name, face } => {
                check_not_empty("face", &name)?;
                keyset.fonts.faces.insert(name, face);
            }
            Self::SetFonts { default, scripts } => {
                keyset.fonts.default = default;
                keyset.fonts.scripts = scripts;
            }
            Self::SetGlyph { name, glyph } => {
                check_not_empty("glyph", &name)?;
                keyset.glyphs.insert(name, glyph);
            }
            Self::DeleteGlyph(name) => {
                let gone = keyset.glyphs.remove(&name);
                gone.ok_or_else(|| unknown("glyph", &name))?;
            }
            Self::SetLegend { id, legend } => {
                typography::check_name(&id)?;
                keyset.legends.insert(id, legend);
            }
            Self::DeleteLegend(id) => {
                let gone = keyset.legends.remove(&id);
                gone.ok_or_else(|| unknown("legend", &id))?;
            }
            _ => unreachable!("not about legends"),
        }
        Ok(())
    }

    fn apply_to_kits(&self, draft: &mut ProjectDraft) -> Done {
        match self {
            Self::AddKit { id, kit, at } => {
                check_file_name("kit", id)?;
                let keyset = keyset(draft)?;
                let same = |other: &KitEntry| other.kit.to_lowercase() == id.to_lowercase();
                if keyset.kits.iter().any(same) {
                    return Err(EditError::Taken {
                        kind: "kit",
                        name: id.clone(),
                    });
                }
                keyset.kits.push(KitEntry {
                    kit: id.clone(),
                    at: at.map(tidy),
                });
                draft.kits.insert(id.clone(), Arc::new(kit.clone()));
            }
            Self::RenameKit { id, name } => kit(draft, id)?.name.clone_from(name),
            Self::MoveKit { id, at } => {
                let mut kits = keyset(draft)?.kits.iter_mut();
                let found = kits.find(|kit| kit.kit == *id);
                found.ok_or_else(|| unknown("kit", id))?.at = at.map(tidy);
            }
            Self::DeleteKit(id) => delete_kit(draft, id)?,
            Self::ReorderKits(order) => reorder_kits(draft, order)?,
            Self::SetKitLegends { id, options } => kit(draft, id)?.legends = options.clone(),
            _ => unreachable!("not about kits"),
        }
        Ok(())
    }

    fn apply_to_keys(&self, draft: &mut ProjectDraft) -> Done {
        match self {
            Self::AddKeys { kit: id, keys } => kit(draft, id)?.keys.extend(keys.iter().cloned()),
            Self::ChangeKeys { keys, change } => {
                let keyset = draft.keyset.clone();
                for at in keys {
                    let key = key(draft, at)?;
                    change.apply(key);
                    if (change.legend.is_some() || change.prints.is_some())
                        && let Some(keyset) = &keyset
                        && !takes_form(keyset, key)
                    {
                        key.form = None;
                    }
                }
            }
            Self::MoveKeys { keys, by } => {
                for at in keys {
                    let key = key(draft, at)?;
                    key.x = tidy(key.x + by[0]);
                    key.y = tidy(key.y + by[1]);
                }
            }
            Self::MoveKeysToKit {
                keys,
                to,
                tidy_source,
            } => move_keys_to_kit(draft, keys, to, *tidy_source)?,
            Self::DeleteKeys(keys) => {
                let mut keys: Vec<&KeyRef> = keys.iter().collect();
                keys.sort_unstable();
                keys.dedup();
                // From the last on, so that the places of the others stay.
                for at in keys.into_iter().rev() {
                    key(draft, at)?;
                    kit(draft, &at.kit)?.keys.remove(at.key);
                }
            }
            Self::CloseRow { kit: id, y } => {
                let kit = kit(draft, id)?;
                let in_row =
                    |key: &&mut KeyEntry| (key.y - y).abs() < 0.01 && key.rotation_deg == 0.0;
                let mut row: Vec<&mut KeyEntry> = kit.keys.iter_mut().filter(in_row).collect();
                row.sort_by(|a, b| a.x.total_cmp(&b.x));
                let mut end = row.first().map_or(0.0, |key| key.x);
                for key in row {
                    key.x = tidy(end);
                    end = key.x + key.w;
                }
            }
            _ => unreachable!("not about keys"),
        }
        Ok(())
    }

    /// Whether its lengths and angles are numbers. JSON has no word for those that are none, so nothing
    /// could read the file again.
    fn check_numbers(&self) -> Done {
        let numbers = match self {
            Self::SetSheet { margin, .. } => vec![*margin],
            Self::AddKit { at, .. } | Self::MoveKit { at, .. } => at.to_vec(),
            Self::MoveKeys { by, .. } => by.to_vec(),
            Self::AddKeys { keys, .. } => {
                let numbers = keys.iter().flat_map(|key| {
                    let KeyEntry { x, y, w, h, .. } = key;
                    [*x, *y, *w, *h, key.rotation_deg]
                });
                numbers.collect()
            }
            Self::ChangeKeys { change, .. } => {
                let KeyChange { x, y, w, h, .. } = change;
                let numbers = [*x, *y, *w, *h, change.rotation_deg].into_iter();
                numbers.flatten().collect()
            }
            _ => Vec::new(),
        };
        if numbers.iter().all(|number| number.is_finite()) {
            Ok(())
        } else {
            Err(EditError::NoNumber)
        }
    }

    /// This change as somebody makes it who looks at a colourway, see [`Edit::InColourway`].
    #[must_use]
    pub fn in_colourway(self, name: &str) -> Self {
        match self {
            Self::SetColour { .. }
            | Self::SetStyle { .. }
            | Self::SetBackdrop(_)
            | Self::Several(_) => Self::InColourway {
                name: name.to_owned(),
                edit: Box::new(self),
            },
            edit => edit,
        }
    }

    /// Mean the same things after `renaming` has given one of them another name. Whoever types a name
    /// and clicks something else at once asks for a change that was made up before that.
    pub fn follow(&mut self, renaming: &Self) {
        match self {
            Self::Several(edits) => return edits.iter_mut().for_each(|edit| edit.follow(renaming)),
            Self::InColourway { edit, .. } => edit.follow(renaming),
            _ => {}
        }
        match (renaming, self) {
            (
                Self::RenameColour { name, new },
                Self::SetColour { name: own, .. }
                | Self::RenameColour { name: own, .. }
                | Self::DeleteColour(own)
                | Self::SetBackdrop(ColourRef::Name(own))
                | Self::SetPlacement {
                    placement:
                        Placement {
                            case: Some(ColourRef::Name(own)),
                            ..
                        },
                    ..
                },
            )
            | (
                Self::RenameStyle { name, new },
                Self::SetStyle { name: own, .. }
                | Self::RenameStyle { name: own, .. }
                | Self::DeleteStyle(own)
                | Self::ChangeKeys {
                    change:
                        KeyChange {
                            style: Some(own), ..
                        },
                    ..
                },
            )
            | (
                Self::RenameColourway { name, new },
                Self::SetColourway { name: own, .. }
                | Self::AddColourway { like: own, .. }
                | Self::RenameColourway { name: own, .. }
                | Self::DeleteColourway(own)
                | Self::UseColourway(own)
                | Self::InColourway { name: own, .. },
            )
            | (
                Self::RenamePlacement { name, new },
                Self::SetPlacement { name: own, .. }
                | Self::RenamePlacement { name: own, .. }
                | Self::DeletePlacement(own),
            )
            | (
                Self::RenameLegend { id: name, new },
                Self::SetLegend { id: own, .. }
                | Self::RenameLegend { id: own, .. }
                | Self::DeleteLegend(own)
                | Self::ChangeKeys {
                    change:
                        KeyChange {
                            legend: Some(own), ..
                        },
                    ..
                },
            ) => swap_name(own, name, new),
            (Self::RenameColour { name, new }, Self::SetStyle { style, .. }) => {
                colours_of(style).for_each(|own| swap_name(own, name, new));
            }
            _ => {}
        }
    }

    /// What it does, for people: what undo takes back.
    #[must_use]
    pub fn label(&self) -> String {
        let keys = |keys: usize| match keys {
            1 => "a key".to_owned(),
            keys => format!("{keys} keys"),
        };
        match self {
            Self::SetName(_) => "Name the keyset".to_owned(),
            Self::SetProfile { .. } => "Change the profile".to_owned(),
            Self::SetBackdrop(_) => "Change the backdrop".to_owned(),
            Self::SetSheet { .. } => "Change the kit sheet".to_owned(),
            Self::SetCameras(_) => "Change the cameras".to_owned(),
            Self::RenameCamera { name, new } => format!("Rename the camera {name} to {new}"),
            Self::SetColour { name, .. } => format!("Change the colour {name}"),
            Self::RenameColour { name, new } => format!("Rename the colour {name} to {new}"),
            Self::DeleteColour(name) => format!("Delete the colour {name}"),
            Self::SetStyle { name, .. } => format!("Change the style {name}"),
            Self::RenameStyle { name, new } => format!("Rename the style {name} to {new}"),
            Self::DeleteStyle(name) => format!("Delete the style {name}"),
            Self::SetColourway { name, .. } => format!("Change the colourway {name}"),
            Self::AddColourway { name, .. } => format!("Add the colourway {name}"),
            Self::RenameColourway { name, new } => format!("Rename the colourway {name} to {new}"),
            Self::DeleteColourway(name) => format!("Delete the colourway {name}"),
            Self::UseColourway(name) => format!("Use the colours of {name}"),
            Self::InColourway { name, edit } if name == DEFAULT_COLOURWAY => edit.label(),
            Self::InColourway { name, edit } => format!("{} in {name}", edit.label()),
            Self::AddKit { id, .. } => format!("Add the kit {id}"),
            Self::RenameKit { id, .. } => format!("Rename the kit {id}"),
            Self::MoveKit { id, .. } => format!("Move the kit {id}"),
            Self::DeleteKit(id) => format!("Delete the kit {id}"),
            Self::ReorderKits(_) => "Reorder kits".to_owned(),
            Self::SetKitLegends { id, .. } => format!("Change the legends of {id}"),
            Self::AddKeys { keys: added, .. } => format!("Add {}", keys(added.len())),
            Self::ChangeKeys { keys: changed, .. } => format!("Change {}", keys(changed.len())),
            Self::MoveKeys { keys: moved, .. } => format!("Move {}", keys(moved.len())),
            Self::MoveKeysToKit {
                keys: moved, to, ..
            } => format!("Move {} to {to}", keys(moved.len())),
            Self::DeleteKeys(deleted) => format!("Delete {}", keys(deleted.len())),
            Self::CloseRow { .. } => "Close a row".to_owned(),
            Self::SetPlacement { name, .. } => format!("Change the keyboard {name}"),
            Self::RenamePlacement { name, new } => format!("Rename the keyboard {name} to {new}"),
            Self::DeletePlacement(name) => format!("Delete the keyboard {name}"),
            Self::SetLayout { path, .. } => format!("Change {path}"),
            Self::SetLocale { path, .. } => format!("Save locale {path}"),
            Self::SetFace { name, .. } => format!("Change the face {name}"),
            Self::DeleteFace(name) => format!("Delete the face {name}"),
            Self::SetFonts { .. } => "Change the faces of legends".to_owned(),
            Self::SetGlyph { name, .. } => format!("Change the glyph {name}"),
            Self::DeleteGlyph(name) => format!("Delete the glyph {name}"),
            Self::SetLegend { id, .. } => format!("Change the legend {id}"),
            Self::RenameLegend { id, new } => format!("Rename the legend {id} to {new}"),
            Self::DeleteLegend(id) => format!("Delete the legend {id}"),
            Self::Several(edits) => edits.first().map_or_else(String::new, Self::label),
        }
    }
}

impl KeyChange {
    fn apply(&self, key: &mut KeyEntry) {
        fn set<T: Clone>(to: &mut T, from: Option<&T>) {
            if let Some(from) = from {
                to.clone_from(from);
            }
        }
        set(&mut key.x, self.x.map(tidy).as_ref());
        set(&mut key.y, self.y.map(tidy).as_ref());
        set(&mut key.w, self.w.map(tidy).as_ref());
        set(&mut key.h, self.h.map(tidy).as_ref());
        set(&mut key.rotation_deg, self.rotation_deg.map(tidy).as_ref());
        set(&mut key.row, self.row.as_ref());
        set(&mut key.style, self.style.as_ref());
        set(&mut key.legend, self.legend.as_ref());
        set(&mut key.shape, self.shape.as_ref());
        set(&mut key.homing, self.homing.as_ref());
        set(&mut key.window, self.window.as_ref());
        set(&mut key.form, self.form.as_ref());
        set(&mut key.prints, self.prints.as_ref());
        set(&mut key.art, self.art.as_ref());
    }
}

// ------------------------------------------------------------------------------ finding things

pub(crate) fn keyset(draft: &mut ProjectDraft) -> Result<&mut KeysetFile, EditError> {
    let keyset = draft.keyset.as_mut().ok_or(EditError::NoKeyset)?;
    Ok(Arc::make_mut(keyset))
}

fn kit<'a>(draft: &'a mut ProjectDraft, id: &str) -> Result<&'a mut KitFile, EditError> {
    let kit = draft.kits.get_mut(id);
    kit.map(Arc::make_mut)
        .ok_or_else(|| EditError::NoFile(kit_path(id)))
}

fn key<'a>(draft: &'a mut ProjectDraft, at: &KeyRef) -> Result<&'a mut KeyEntry, EditError> {
    let kit = kit(draft, &at.kit)?;
    kit.keys
        .get_mut(at.key)
        .ok_or_else(|| EditError::NoKey(at.clone()))
}

// -------------------------------------------------------------------------------------- names

pub(crate) fn bad_name(kind: &'static str, name: &str, why: impl Into<String>) -> EditError {
    EditError::BadName {
        kind,
        name: name.to_owned(),
        why: why.into(),
    }
}

pub(crate) fn check_not_empty(kind: &'static str, name: &str) -> Done {
    if name.trim().is_empty() {
        return Err(bad_name(kind, name, "it is empty"));
    }
    Ok(())
}

fn check_file_name(kind: &'static str, name: &str) -> Done {
    files::unfit(name).map_or(Ok(()), |why| Err(bad_name(kind, name, why)))
}

/// A layout is a JSON file in the project's folder, and none that is something else already.
fn check_layout_path(path: &str) -> Done {
    check_project_json_path("layout", path)
}

/// A locale is a JSON file in the project's folder, and none that is something else already.
fn check_locale_path(path: &str) -> Done {
    check_project_json_path("locale", path)
}

fn check_project_json_path(kind: &'static str, path: &str) -> Done {
    // Some systems take names in another case for the same.
    let lower = path.to_lowercase();
    let lower_parts: Vec<&str> = lower
        .split(['/', '\\'])
        .filter(|part| !matches!(*part, "" | "."))
        .collect();
    let raw_parts = path
        .split(['/', '\\'])
        .filter(|part| !matches!(*part, "" | "."));
    let why = if files::leads_outside(path) {
        "it is outside the project".to_owned()
    } else if Path::new(path).extension() != Some("json".as_ref()) {
        "it does not end with .json".to_owned()
    } else if matches!(lower_parts[..], ["kits", _] | [KEYSET_FILE]) {
        "it is that of the keyset or a kit".to_owned()
    } else if let Some(why) = raw_parts.into_iter().find_map(files::unfit) {
        why
    } else {
        return Ok(());
    };
    Err(bad_name(kind, path, why))
}

/// Something that starts with `#` is a colour itself and not the name of one.
pub(crate) fn check_colour_name(name: &str) -> Done {
    check_not_empty("colour", name)?;
    if name.starts_with('#') {
        return Err(bad_name(
            "colour",
            name,
            "only colours themselves start with '#'",
        ));
    }
    Ok(())
}

/// Give an entry another name, where it is.
pub(crate) fn rename<T>(map: &mut NameMap<T>, kind: &'static str, name: &str, new: &str) -> Done {
    if !map.contains(name) {
        return Err(unknown(kind, name));
    }
    if !map.rename(name, new) {
        return Err(EditError::Taken {
            kind,
            name: new.to_owned(),
        });
    }
    Ok(())
}

/// A name that none of these has: `Colour`, `Colour 2`, `Colour 3`.
#[must_use]
pub fn free_name<'a>(
    name: &str,
    between: &str,
    taken: impl IntoIterator<Item = &'a str>,
) -> String {
    let taken: BTreeSet<String> = taken.into_iter().map(str::to_lowercase).collect();
    let more = (2..).map(|n| format!("{name}{between}{n}"));
    let mut names = std::iter::once(name.to_owned()).chain(more);
    let free = names.find(|name| !taken.contains(&name.to_lowercase()));
    free.unwrap_or_default()
}

pub(crate) fn swap_name(name: &mut String, old: &str, new: &str) {
    if name == old {
        new.clone_into(name);
    }
}

// ------------------------------------------------------------------------------------ colours

/// The colours that a style names.
fn colours_of(style: &mut Style) -> impl Iterator<Item = &mut String> {
    let Style {
        cap,
        legend,
        sub,
        sub2,
        ..
    } = style;
    [Some(cap), Some(legend), sub.as_mut(), sub2.as_mut()]
        .into_iter()
        .flatten()
}

fn rename_colour(keyset: &mut KeysetFile, name: &str, new: &str) -> Done {
    check_colour_name(new)?;
    let palettes = || keyset.colourways.iter().map(|(_, of)| &of.palette);
    let has = |name: &str| palettes().any(|palette| palette.contains(name));
    if new != name && (has(new) || keyset.palette.contains(new)) {
        return Err(EditError::Taken {
            kind: "colour",
            name: new.to_owned(),
        });
    }
    // One that only colourways have has no other place.
    if keyset.palette.contains(name) || !has(name) {
        rename(&mut keyset.palette, "colour", name, new)?;
    }
    let in_backdrop = |backdrop: &mut ColourRef| {
        if let ColourRef::Name(own) = backdrop {
            swap_name(own, name, new);
        }
    };
    in_backdrop(&mut keyset.backdrop);
    for (_, placement) in keyset.placements.iter_mut() {
        if let Some(case) = &mut placement.case {
            in_backdrop(case);
        }
    }
    let mut styles: Vec<&mut Style> = keyset.styles.iter_mut().map(|(_, style)| style).collect();
    for (_, colourway) in keyset.colourways.iter_mut() {
        colourway.palette.rename(name, new);
        if let Some(backdrop) = &mut colourway.backdrop {
            in_backdrop(backdrop);
        }
        styles.extend(colourway.styles.iter_mut().map(|(_, style)| style));
    }
    for colour in styles.into_iter().flat_map(colours_of) {
        swap_name(colour, name, new);
    }
    Ok(())
}

fn delete_colour(keyset: &mut KeysetFile, name: &str) -> Done {
    let uses = |style: &Style| {
        let subs = [&style.sub, &style.sub2].into_iter().flatten();
        [&style.cap, &style.legend]
            .into_iter()
            .chain(subs)
            .any(|colour| colour == name)
    };
    let own = keyset.styles.iter();
    let own = own.map(|(style, of)| (format!("the style '{style}'"), of));
    let others = keyset.colourways.iter().flat_map(|(colourway, of)| {
        let styles = of.styles.iter();
        styles.map(move |(style, of)| (format!("the style '{style}' of '{colourway}'"), of))
    });
    let by = own
        .chain(others)
        .find_map(|(by, style)| uses(style).then_some(by));
    let is_it = |backdrop: &ColourRef| matches!(backdrop, ColourRef::Name(own) if own == name);
    let backdrop = || is_it(&keyset.backdrop).then(|| "the backdrop".to_owned());
    let others = || {
        let mut others = keyset.colourways.iter();
        let other = others.find(|(_, of)| of.backdrop.as_ref().is_some_and(is_it));
        other.map(|(colourway, _)| format!("the backdrop of '{colourway}'"))
    };
    let cases = || {
        let mut placements = keyset.placements.iter();
        let found = placements.find(|(_, of)| of.case.as_ref().is_some_and(is_it));
        found.map(|(placement, _)| format!("the case of '{placement}'"))
    };
    if let Some(by) = by.or_else(backdrop).or_else(others).or_else(cases) {
        return Err(EditError::InUse {
            kind: "colour",
            name: name.to_owned(),
            by,
        });
    }
    let mut is_gone = keyset.palette.remove(name).is_some();
    for (_, colourway) in keyset.colourways.iter_mut() {
        is_gone |= colourway.palette.remove(name).is_some();
    }
    is_gone.then_some(()).ok_or_else(|| unknown("colour", name))
}

// ------------------------------------------------------------------------------------- styles

fn rename_style(draft: &mut ProjectDraft, name: &str, new: &str) -> Done {
    check_not_empty("style", new)?;
    let keyset = keyset(draft)?;
    rename(&mut keyset.styles, "style", name, new)?;
    for (_, colourway) in keyset.colourways.iter_mut() {
        colourway.styles.rename(name, new);
    }
    for (_, placement) in keyset.placements.iter_mut() {
        if let Some(fill) = &mut placement.fill {
            swap_name(fill, name, new);
        }
    }
    for kit in draft.kits.values_mut() {
        if kit.keys.iter().any(|key| key.style == name) {
            for key in &mut Arc::make_mut(kit).keys {
                swap_name(&mut key.style, name, new);
            }
        }
    }
    Ok(())
}

fn delete_style(keyset: &mut KeysetFile, name: &str) -> Done {
    for (_, colourway) in keyset.colourways.iter_mut() {
        colourway.styles.remove(name);
    }
    let gone = keyset.styles.remove(name);
    gone.ok_or_else(|| unknown("style", name))?;
    colourways::share_unused(keyset);
    Ok(())
}

fn check_style_is_free(draft: &ProjectDraft, name: &str) -> Done {
    let mut kits = draft.kits.iter();
    let kit = kits.find(|(_, kit)| kit.keys.iter().any(|key| key.style == name));
    let mut placements = draft
        .keyset
        .iter()
        .flat_map(|keyset| keyset.placements.iter());
    let placement = placements.find(|(_, placement)| placement.fill.as_deref() == Some(name));
    let by = kit.map(|(id, _)| format!("keys of the kit '{id}'"));
    let by = by.or_else(|| placement.map(|(name, _)| format!("the keyboard '{name}'")));
    by.map_or(Ok(()), |by| {
        Err(EditError::InUse {
            kind: "style",
            name: name.to_owned(),
            by,
        })
    })
}

// ------------------------------------------------------------------------- kits and the others

fn delete_kit(draft: &mut ProjectDraft, id: &str) -> Done {
    let keyset = keyset(draft)?;
    let Some(place) = keyset.kits.iter().position(|kit| kit.kit == id) else {
        return Err(unknown("kit", id));
    };
    if let [_] = keyset.kits[..] {
        return Err(EditError::InUse {
            kind: "kit",
            name: id.to_owned(),
            by: "the keyset, which has no other".to_owned(),
        });
    }
    // It may be there twice, which is a mistake, and still the only one.
    let is_only = |kits: &[String]| !kits.is_empty() && kits.iter().all(|kit| kit == id);
    let only = keyset.placements.iter().find(|(_, of)| is_only(&of.kits));
    if let Some((name, _)) = only {
        return Err(EditError::InUse {
            kind: "kit",
            name: id.to_owned(),
            by: format!("the keyboard '{name}', which has no other"),
        });
    }
    keyset.kits.remove(place);
    let cameras = std::mem::take(&mut keyset.cameras).into_iter();
    let cameras = cameras.map(|(name, mut kits)| {
        kits.retain(|kit| kit != id);
        (name, kits)
    });
    keyset.cameras = cameras.filter(|(_, kits)| !kits.is_empty()).collect();
    for (_, placement) in keyset.placements.iter_mut() {
        placement.kits.retain(|kit| kit != id);
        let swap = std::mem::take(&mut placement.swap).into_iter();
        placement.swap = swap.filter(|(_, kit)| kit != id).collect();
    }
    draft.kits.remove(id);
    Ok(())
}

fn rename_placement(keyset: &mut KeysetFile, name: &str, new: &str) -> Done {
    check_file_name("keyboard", new)?;
    check_other_case(keyset, new, Some(name))?;
    rename(&mut keyset.placements, "keyboard", name, new)
}

/// Whether a keyboard can be called this and have this layout and locale. One that it has already
/// may stay, whatever is wrong with that: people mend one thing after the other.
fn check_placement(keyset: &KeysetFile, name: &str, placement: &Placement) -> Done {
    check_file_name("keyboard", name)?;
    check_other_case(keyset, name, None)?;
    let before = keyset.placements.get(name);
    let before_layout = before.map(|own| &own.layout);
    if let LayoutRef::File(file) = &placement.layout
        && before_layout != Some(&placement.layout)
    {
        check_layout_path(file)?;
    }
    let before_locale = before.and_then(|own| own.locale.as_ref());
    if let Some(LocaleRef::File(file)) = &placement.locale
        && before_locale != placement.locale.as_ref()
    {
        check_locale_path(file)?;
    }
    Ok(())
}

/// A keyboard's pictures are files, and some systems take names in another case for the same.
/// `before`: what it is called until now.
fn check_other_case(keyset: &KeysetFile, name: &str, before: Option<&str>) -> Done {
    let is_other = |other: &&str| {
        *other != name && Some(*other) != before && other.to_lowercase() == name.to_lowercase()
    };
    match keyset.placements.names().find(is_other) {
        Some(other) => Err(EditError::Taken {
            kind: "keyboard",
            name: other.to_owned(),
        }),
        None => Ok(()),
    }
}

/// Forget the layouts that no placement names any more. Their files stay.
fn forget_layouts(draft: &mut ProjectDraft) {
    let Some(keyset) = &draft.keyset else { return };
    let named = |path: &str| {
        let mut placements = keyset.placements.iter();
        placements.any(|(_, of)| matches!(&of.layout, LayoutRef::File(file) if file == path))
    };
    draft.layouts.retain(|path, _| named(path));
}

fn reorder_kits(draft: &mut ProjectDraft, order: &[String]) -> Done {
    let keyset = keyset(draft)?;
    if order.len() != keyset.kits.len() {
        return Err(bad_name(
            "kit order",
            &order.join(", "),
            "it must list every kit once",
        ));
    }
    let mut seen = BTreeSet::new();
    let mut reordered = Vec::with_capacity(order.len());
    for id in order {
        if !seen.insert(id.as_str()) {
            return Err(EditError::Taken {
                kind: "kit",
                name: id.clone(),
            });
        }
        let Some(entry) = keyset.kits.iter().find(|k| k.kit == *id) else {
            return Err(unknown("kit", id));
        };
        reordered.push(entry.clone());
    }
    keyset.kits = reordered;
    Ok(())
}

fn move_keys_to_kit(
    draft: &mut ProjectDraft,
    keys: &[KeyRef],
    to: &str,
    tidy_source: bool,
) -> Done {
    // Validate destination kit and every key ref upfront before mutating.
    let _ = kit(draft, to)?;
    let mut unique: Vec<KeyRef> = keys.to_vec();
    unique.sort_unstable();
    unique.dedup();
    for at in &unique {
        let _ = key(draft, at)?;
    }
    // Filter out keys already in the destination kit.
    unique.retain(|at| at.kit != to);
    if unique.is_empty() {
        return Ok(());
    }

    // Collect entries to move, preserving visual order, and track rows touched per source kit.
    let mut moved: Vec<KeyEntry> = Vec::with_capacity(unique.len());
    let mut touched_rows: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for at in &unique {
        let entry = key(draft, at)?.clone();
        let rows = touched_rows.entry(at.kit.clone()).or_default();
        if !rows.iter().any(|y| (y - entry.y).abs() < 0.01) {
            rows.push(entry.y);
        }
        moved.push(entry);
    }

    // Remove from source kits in reverse index order so earlier indices stay valid.
    for at in unique.iter().rev() {
        kit(draft, &at.kit)?.keys.remove(at.key);
    }

    // Optionally close horizontal gaps left behind in each touched source row without colliding
    // with tall keys (e.g. ISO Enter, 2u Numpad) or rotated keys overlapping that row.
    if tidy_source {
        for (src_id, rows) in touched_rows {
            let src = kit(draft, &src_id)?;
            for y in rows {
                close_row_around_obstacles(&mut src.keys, y);
            }
        }
    }

    // Auto-pack moved keys cleanly below the existing keys of `to` (accounting for rotated bounds).
    let dest = kit(draft, to)?;
    let start_y = dest
        .keys
        .iter()
        .map(|k| crate::kitting::entry_bounds(k).y1)
        .fold(0.0_f64, f64::max);
    crate::kitting::pack_entries(&mut moved, start_y);
    dest.keys.extend(moved);
    // Shift any kits positioned below `to` downward so growing `to` never causes cross-kit overlap.
    crate::kitting::push_kits_below(draft, to);
    Ok(())
}

/// Close horizontal gaps on `row_y` among standard 1u-tall unrotated keys while treating tall keys
/// (such as ISO Enter or 2u Numpad keys) and rotated keys intersecting `row_y` as fixed obstacles.
fn close_row_around_obstacles(keys: &mut [KeyEntry], row_y: f64) {
    let mut slideable: Vec<usize> = Vec::new();
    let mut obstacles: Vec<(f64, f64)> = Vec::new();

    for (idx, entry) in keys.iter().enumerate() {
        let is_slideable =
            (entry.y - row_y).abs() < 0.01 && entry.rotation_deg == 0.0 && entry.h <= 1.01;
        if is_slideable {
            slideable.push(idx);
        } else {
            let bounds = crate::kitting::entry_bounds(entry);
            if bounds.y0 < row_y + 0.99 && bounds.y1 > row_y + 0.01 {
                obstacles.push((bounds.x0, bounds.x1));
            }
        }
    }

    if slideable.is_empty() {
        return;
    }
    slideable.sort_by(|&a, &b| keys[a].x.total_cmp(&keys[b].x));
    obstacles.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut cursor = keys[slideable[0]].x;
    for idx in slideable {
        let old_x = keys[idx].x;
        let w = keys[idx].w;
        // Never slide a key leftward past any obstacle that sits to its left.
        for &(ox0, ox1) in &obstacles {
            if ox1 <= old_x + 0.01 && ox1 > cursor {
                cursor = ox1;
            }
            if ox0 < old_x + 0.01 && cursor < ox1 && cursor + w > ox0 + 0.01 {
                cursor = ox1;
            }
        }
        let new_x = tidy(cursor.min(old_x));
        keys[idx].x = new_x;
        cursor = new_x + w;
    }
}

fn delete_face(draft: &mut ProjectDraft, name: &str) -> Done {
    let kit_using = draft.kits.iter().find_map(|(id, kit)| {
        kit.keys
            .iter()
            .any(|k| k.prints.as_ref().and_then(|p| p.family.as_deref()) == Some(name))
            .then(|| format!("keys of the kit '{id}'"))
    });
    let keyset = keyset(draft)?;
    let fonts = &mut keyset.fonts;
    let script = fonts.scripts.iter().find(|(_, face)| *face == name);
    let by = script.map(|(script, _)| format!("the script {script}"));
    let is_default = fonts.default.as_deref() == Some(name);
    let by = by.or_else(|| is_default.then(|| "all legends".to_owned()));
    let legend = keyset.legends.iter().find(|(_, legend)| {
        let items = typography::items(legend).iter();
        let is_it = |family: &Option<String>| family.as_deref() == Some(name);
        items.clone().any(|item| is_it(&item.family))
            || matches!(legend, LegendEntry::Items { family, .. } if is_it(family))
    });
    if let Some(by) = by
        .or_else(|| legend.map(|(id, _)| format!("the legend '{id}'")))
        .or(kit_using)
    {
        return Err(EditError::InUse {
            kind: "face",
            name: name.to_owned(),
            by,
        });
    }
    let gone = fonts.faces.remove(name);
    gone.map(drop).ok_or_else(|| unknown("face", name))
}
