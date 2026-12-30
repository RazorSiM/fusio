//! What is typed in this part, and the edit that it is.

use fusio_core::schema::{LegendContent, LegendEntry, LegendItem};
use fusio_core::surface::legends::model::DEFAULT_INSET;
use fusio_core::surface::legends::standard;
use fusio_studio::edit::Edit;
use fusio_studio::typography::{self, items, with_base, with_items};

use crate::app::Studio;
use crate::typing::number;

/// A field of this part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Of the face that is open.
    Weight,

    // Of the legend that is worked on.
    LegendName,
    Base,
    InsetX,
    InsetY,
    Spacing,
    // Of the item of it.
    Text,
    Size,
    Dx,
    Dy,

    // Of the artwork that is placed.
    ArtX,
    ArtY,
}

impl Field {
    /// Whether what is typed shows at once.
    pub fn is_live(self) -> bool {
        self != Self::LegendName
    }
}

/// A line break as it is typed.
const BREAK: &str = "\\n";

/// A text as its field shows it.
pub fn in_field(text: &str) -> String {
    text.replace('\n', BREAK)
}

fn set_legend(id: &str, legend: LegendEntry) -> Edit {
    Edit::SetLegend {
        id: id.to_owned(),
        legend,
    }
}

impl Studio {
    /// The edit that a text in a field asks for. `None` if the field cannot be that.
    pub fn typed_in_legends(&self, field: Field, text: &str) -> Option<Edit> {
        let is_empty = text.trim().is_empty();
        match field {
            Field::Weight => self.with_weight(text),
            Field::LegendName => {
                let new = text.trim().to_owned();
                Some(Edit::RenameLegend {
                    id: self.own_legend()?.0.to_owned(),
                    new: (!is_empty).then_some(new)?,
                })
            }
            Field::Base => {
                let (id, legend) = self.own_legend()?;
                let base = text.trim();
                let own = &self.own_file()?.legends;
                let is_known = own.contains(base)
                    || standard::names().iter().any(|legend| legend.name == base);
                if !is_empty && !is_known {
                    return None;
                }
                let base = (!is_empty).then(|| base.to_owned());
                Some(set_legend(id, with_base(legend, base)))
            }
            Field::InsetX => self.with_inset(0, text),
            Field::InsetY => self.with_inset(1, text),
            Field::Spacing => {
                let wanted = if is_empty { 0.0 } else { number(text)? };
                self.with_legend(|legend| {
                    if let LegendEntry::Items { spacing, .. } = legend {
                        *spacing = wanted;
                    }
                })
            }
            Field::Text => {
                let text = text.replace(BREAK, "\n");
                let content = (!is_empty).then_some(LegendContent::Text(text))?;
                self.with_item(|item| item.content = content)
            }
            // Without a number it is as usual.
            Field::Size if is_empty => self.with_item(|item| item.size = None),
            Field::Size => {
                let size = number(text).filter(|size| *size > 0.0)?;
                self.with_item(|item| item.size = Some(size))
            }
            Field::Dx => {
                let by = if is_empty { 0.0 } else { number(text)? };
                self.with_item(|item| item.dx = by)
            }
            Field::Dy => {
                let by = if is_empty { 0.0 } else { number(text)? };
                self.with_item(|item| item.dy = by)
            }
            Field::ArtX => self.with_offset(0, text),
            Field::ArtY => self.with_offset(1, text),
        }
    }

    fn with_weight(&self, text: &str) -> Option<Edit> {
        let name = self.legends.face.clone()?;
        let mut face = self.own_file()?.fonts.faces.get(&name)?.clone();
        let range = self.keyset.context.fonts().face(&name).ok()?.weights();
        face.weight = if text.trim().is_empty() {
            None
        } else {
            let weight: u16 = text.trim().parse().ok()?;
            let [least, most] = range?;
            Some((least..=most).contains(&weight).then_some(weight)?)
        };
        Some(Edit::SetFace { name, face })
    }

    fn with_inset(&self, place: usize, text: &str) -> Option<Edit> {
        let wanted = if text.trim().is_empty() {
            None
        } else {
            Some(number(text)?)
        };
        self.with_legend(|legend| {
            if let LegendEntry::Items { inset, .. } = legend {
                let usual = [DEFAULT_INSET.x, DEFAULT_INSET.y];
                let mut own = inset.unwrap_or(usual);
                own[place] = wanted.unwrap_or(usual[place]);
                let is_usual = own
                    .iter()
                    .zip(usual)
                    .all(|(own, usual)| (own - usual).abs() < 1e-9);
                *inset = (!is_usual).then_some(own);
            }
        })
    }

    fn with_offset(&self, place: usize, text: &str) -> Option<Edit> {
        let by = if text.trim().is_empty() {
            0.0
        } else {
            number(text)?
        };
        let placed = self.placed_art();
        let is_there = !placed.is_empty();
        is_there.then(|| Self::place_art(placed, |art| art.offset[place] = by))
    }

    /// The legend that is worked on with a change to it as a whole.
    pub fn with_legend(&self, change: impl FnOnce(&mut LegendEntry)) -> Option<Edit> {
        let (id, legend) = self.own_legend()?;
        let mut legend = legend.clone();
        change(&mut legend);
        Some(set_legend(id, legend))
    }

    /// The same with a change to the item that is worked on.
    pub fn with_item(&self, change: impl FnOnce(&mut LegendItem)) -> Option<Edit> {
        let (id, legend) = self.own_legend()?;
        let mut items = items(legend).to_vec();
        change(items.get_mut(self.own_item())?);
        Some(set_legend(id, with_items(legend, items)))
    }

    /// The same with another item at its end.
    pub fn with_new_item(&self, content: LegendContent) -> Option<Edit> {
        let (id, legend) = self.own_legend()?;
        let mut items = items(legend).to_vec();
        items.push(typography::new_item(content));
        Some(set_legend(id, with_items(legend, items)))
    }

    /// The same without the item that is worked on.
    pub fn without_item(&self) -> Option<Edit> {
        let (id, legend) = self.own_legend()?;
        let mut items = items(legend).to_vec();
        (items.len() > 1).then(|| items.remove(self.own_item()))?;
        Some(set_legend(id, with_items(legend, items)))
    }
}
