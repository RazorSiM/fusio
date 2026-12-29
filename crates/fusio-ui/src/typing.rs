//! What is typed into fields, and the edit that it is.

use fusio_core::colour::HexColour;
use fusio_core::schema::PaletteColour;
use fusio_studio::edit::{Edit, KeyChange};

use crate::app::Studio;
use crate::panel::Panel;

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
}

impl Field {
    /// Whether what is typed shows at once. A name counts when it is finished: half of it may be the
    /// name of something else.
    pub fn is_live(self) -> bool {
        !matches!(self, Self::ColourName | Self::StyleName)
    }
}

/// A field that is being typed into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    pub field: Field,
    pub text: String,
    /// Whether that is something the field can be.
    pub is_good: bool,
}

/// A number as people write it, with a point or a comma.
pub fn number(text: &str) -> Option<f64> {
    let number: f64 = text.trim().replace(',', ".").parse().ok()?;
    (number.is_finite() && number.abs() < 1e4).then_some(number)
}

impl Studio {
    /// The edit that a text in a field asks for. `None` if the field cannot be that.
    pub fn typed_edit(&self, field: Field, text: &str) -> Option<Edit> {
        let keyset = self.project.now().keyset.as_ref()?;
        let kit = &self.keyset.kits.get(self.kit)?.id;
        let positive = || number(text).filter(|number| *number > 0.0);
        let filled = || Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        let keys = |change: KeyChange| {
            Some(Edit::ChangeKeys {
                keys: self.selected_keys(),
                change,
            })
        };
        let moved_to = |place: usize| {
            let mut at = keyset.kits.iter().find(|entry| entry.kit == *kit)?.at;
            at[place] = number(text)?;
            Some(Edit::MoveKit {
                id: kit.clone(),
                at,
            })
        };
        let none = KeyChange::default();
        match field {
            Field::KeysetName => Some(Edit::SetName(filled()?)),
            Field::Margin => Some(Edit::SetSheet {
                size: keyset.size,
                margin: number(text).filter(|margin| *margin >= 0.0)?,
            }),
            Field::KitName => Some(Edit::RenameKit {
                id: kit.clone(),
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
                let Some(Panel::Colour { name, .. }) = &self.panel else {
                    return None;
                };
                let hex: HexColour = format!("#{}", text.trim().trim_start_matches('#'))
                    .parse()
                    .ok()?;
                let own = keyset.palette.get(name)?.clone();
                let colour = PaletteColour { hex, ..own };
                Some(Edit::SetColour {
                    name: name.clone(),
                    colour,
                })
            }
            Field::ColourSwatch => {
                let Some(Panel::Colour { name, .. }) = &self.panel else {
                    return None;
                };
                let own = keyset.palette.get(name)?.clone();
                // Without anything in it, there is none.
                let colour = PaletteColour {
                    swatch: filled(),
                    ..own
                };
                Some(Edit::SetColour {
                    name: name.clone(),
                    colour,
                })
            }
            Field::StyleName => match &self.panel {
                Some(Panel::Style { name }) => Some(Edit::RenameStyle {
                    name: name.clone(),
                    new: filled()?,
                }),
                _ => None,
            },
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
