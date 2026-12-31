//! What is typed into fields, and the edit that it is.

use fusio_core::colour::HexColour;
use fusio_core::schema::{ColourRef, PaletteColour};
use fusio_core::surface::legends::ModifierForm;
use fusio_studio::edit::{Edit, KeyChange, KeyRef};

use crate::app::Studio;
use crate::panel::Panel;
use crate::render::Subject;

/// A field that something can be typed into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    KeysetName,
    Margin,
    KitName,
    KitX,
    KitY,
    KeyX,
    KeyY,
    Rotation,
    Width,
    Height,
    Legend,
    ColourName,
    ColourHex,
    /// What it is called on a physical swatch.
    ColourSwatch,
    StyleName,
    ColourwayName,
    SheetWidth,
    SheetHeight,
    CameraName,
    /// Of a keyboard's placement.
    BoardName,
    TypingAngle,
    CaseColour,
    PlacementCaseHex,
    InLegends(crate::legends::fields::Field),
}

impl Field {
    /// Whether what is typed shows at once. A name counts when it is finished: half of it may be the
    /// name of something else.
    pub fn is_live(self) -> bool {
        if let Self::InLegends(field) = self {
            return field.is_live();
        }
        !matches!(
            self,
            Self::ColourName
                | Self::StyleName
                | Self::ColourwayName
                | Self::CameraName
                | Self::BoardName
        )
    }
}

/// A field that is being typed into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    pub field: Field,
    pub text: String,
    /// Whether that is something the field can be.
    pub is_good: bool,
    /// The forms that keys had of their own when it began.
    pub forms: Vec<(KeyRef, ModifierForm)>,
}

/// A number as people write it, with a point or a comma.
pub fn number(text: &str) -> Option<f64> {
    let number: f64 = text.trim().replace(',', ".").parse().ok()?;
    (number.is_finite() && number.abs() < 1e4).then_some(number)
}

impl Studio {
    /// Another width or height for the pictures of the kit sheet.
    fn sheet_edit(&self, side: usize, text: &str) -> Option<Edit> {
        let keyset = self.project.now().keyset.as_ref()?;
        let mut pixels = keyset.size;
        pixels[side] = text
            .trim()
            .parse()
            .ok()
            .filter(|px| (16..=16384).contains(px))?;
        Some(Edit::SetSheet {
            size: pixels,
            margin: keyset.margin,
        })
    }

    /// Another value for the colour whose editor is open.
    fn colour_edit(&self, change: impl FnOnce(PaletteColour) -> PaletteColour) -> Option<Edit> {
        let Some(Panel::Colour { name, .. }) = &self.panel else {
            return None;
        };
        Some(Edit::SetColour {
            name: name.clone(),
            colour: change(self.seen()?.colour(name)?.clone()),
        })
    }

    /// Another value for the active placement's case hex in Kits & Colours.
    fn placement_case_edit(
        &self,
        keyset: &fusio_core::schema::KeysetFile,
        text: &str,
    ) -> Option<Edit> {
        let placement = self.keyset.placements.get(self.placement)?;
        let own = keyset.placements.get(&placement.name)?;
        let trimmed = text.trim();
        let case = if trimmed.is_empty() {
            None
        } else {
            let hex: HexColour = format!("#{}", trimmed.trim_start_matches('#'))
                .parse()
                .ok()?;
            Some(ColourRef::Hex(hex))
        };
        let mut updated = own.clone();
        updated.case = case;
        Some(Edit::SetPlacement {
            name: placement.name.clone(),
            placement: updated,
        })
    }

    /// The edit that a text in a field asks for. `None` if the field cannot be that.
    #[expect(
        clippy::too_many_lines,
        reason = "maps every editable UI Field variant to its typed Edit"
    )]
    pub fn typed_edit(&self, field: Field, text: &str) -> Option<Edit> {
        let keyset = self.project.now().keyset.as_ref()?;
        // Only some fields are about a kit, and there may be none.
        let kit = || Some(self.kit()?.id.clone());
        let positive = || number(text).filter(|number| *number > 0.0);
        let filled = || Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        let keys = |change: KeyChange| {
            Some(Edit::ChangeKeys {
                keys: self.selected_keys(),
                change,
            })
        };
        let moved_to = |place: usize| {
            let id = kit()?;
            let mut at = keyset.kits.iter().find(|entry| entry.kit == id)?.at;
            at[place] = number(text)?;
            Some(Edit::MoveKit { id, at })
        };
        let none = KeyChange::default();
        match field {
            Field::KeysetName => Some(Edit::SetName(filled()?)),
            Field::Margin => Some(Edit::SetSheet {
                size: keyset.size,
                margin: number(text).filter(|margin| *margin >= 0.0)?,
            }),
            Field::KitName => Some(Edit::RenameKit {
                id: kit()?,
                name: filled()?,
            }),
            Field::KitX => moved_to(0),
            Field::KitY => moved_to(1),
            Field::KeyX => keys(KeyChange {
                x: Some(number(text)?),
                ..none
            }),
            Field::KeyY => keys(KeyChange {
                y: Some(number(text)?),
                ..none
            }),
            Field::Rotation => keys(KeyChange {
                rotation_deg: Some(number(text)?),
                ..none
            }),
            Field::Width => keys(KeyChange {
                w: Some(positive()?),
                ..none
            }),
            Field::Height => keys(KeyChange {
                h: Some(positive()?),
                ..none
            }),
            Field::Legend => keys(KeyChange {
                legend: Some(filled()?),
                ..none
            }),
            Field::ColourName => match &self.panel {
                Some(Panel::Colour { name, .. }) => Some(Edit::RenameColour {
                    name: name.clone(),
                    new: filled()?,
                }),
                _ => None,
            },
            Field::ColourHex => {
                let hex: HexColour = format!("#{}", text.trim().trim_start_matches('#'))
                    .parse()
                    .ok()?;
                self.colour_edit(|own| PaletteColour { hex, ..own })
            }
            // Without anything in it, there is none.
            Field::ColourSwatch => self.colour_edit(|own| PaletteColour {
                swatch: filled(),
                ..own
            }),
            Field::StyleName => match &self.panel {
                Some(Panel::Style { name }) => Some(Edit::RenameStyle {
                    name: name.clone(),
                    new: filled()?,
                }),
                _ => None,
            },
            Field::SheetWidth => self.sheet_edit(0, text),
            Field::SheetHeight => self.sheet_edit(1, text),
            Field::CameraName => {
                let Some(Subject::Camera(name)) = &self.render.chosen else {
                    return None;
                };
                let new = filled()?;
                // One that is taken stays as it was, and the usual cameras have no name of their own.
                let is_free = new == *name || !keyset.cameras.contains(&new);
                let can = is_free && keyset.cameras.contains(name);
                can.then(|| Edit::RenameCamera {
                    name: name.clone(),
                    new,
                })
            }
            Field::ColourwayName => Some(Edit::RenameColourway {
                name: self.colourway.clone(),
                new: filled()?,
            }),
            Field::BoardName | Field::TypingAngle | Field::CaseColour => {
                self.typed_on_board(field, text)
            }
            Field::PlacementCaseHex => self.placement_case_edit(keyset, text),
            Field::InLegends(field) => self.typed_in_legends(field, text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_people_write_them() {
        let good = [
            ("1.75", 1.75),
            (" 2 ", 2.0),
            ("0,25", 0.25),
            ("-3", -3.0),
            ("1.", 1.0),
            (".5", 0.5),
        ];
        for (text, expected) in good {
            assert_eq!(number(text), Some(expected), "{text}");
        }
        for text in ["", "-", "1.2.3", "u", "NaN", "inf", "1e9", "1,000.5"] {
            assert_eq!(number(text), None, "{text}");
        }
    }
}
