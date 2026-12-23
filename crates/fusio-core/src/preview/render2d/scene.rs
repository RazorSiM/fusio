//! What is in a picture: caps in their places, and what they lie on.

use std::fmt;
use std::sync::Arc;

use kurbo::{Point, Rect};

use super::elements::rounded;
use crate::colour::HexColour;
use crate::kit::keyset::Keyset;
use crate::kit::kit::{Key, Kit, Style};
use crate::layout::names::Names;
use crate::profile::spec::CapSpec;
use crate::schema::Inks;
use crate::surface::legends::model::Form;

/// A picture before it is drawn. Places are in millimetres, x to the right and y down.
pub struct Scene<'a> {
    pub title: String,
    pub backdrop: HexColour,
    /// What the page shows.
    pub area: Rect,
    /// SVG elements between the backdrop and the caps, placed from the page's corner.
    pub under: String,
    pub groups: Vec<Group<'a>>,
}

/// Caps that belong together.
pub struct Group<'a> {
    pub title: String,
    pub caps: Vec<Piece<'a>>,
}

/// A cap in a picture.
pub struct Piece<'a> {
    pub title: String,
    pub place: Place,
    pub cap: CapSpec,
    pub style: &'a Style,
    pub form: &'a Arc<Form>,
    pub inks: &'a Inks,
    /// The key that it is of a kit, if it is one.
    pub key: Option<(&'a Kit, &'a Key)>,
    /// Whether it has the mark of a cap that is sculpted for another row.
    pub marked: bool,
}

/// Where a cap lies: the middle of its foot's box, and how far it is turned about it.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub at: Point,
    /// In degrees clockwise.
    pub rotation_deg: f64,
}

impl fmt::Display for Place {
    /// As the transform that takes a cap there. With y down, SVG turns clockwise as well.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "translate({} {})",
            rounded(self.at.x),
            rounded(self.at.y)
        )?;
        if self.rotation_deg != 0.0 {
            write!(f, " rotate({})", self.rotation_deg)?;
        }
        Ok(())
    }
}

/// What a page shows: some things with a margin round them, to whole tenths of a millimetre and
/// never empty.
pub fn page_round(things: Rect, margin: f64) -> Rect {
    let whole = |mm: f64| ((mm * 10.0 - 1e-6).ceil() / 10.0).max(1.0);
    let area = things.inflate(margin, margin);
    Rect::from_center_size(area.center(), (whole(area.width()), whole(area.height())))
}

impl<'a> Scene<'a> {
    /// Kits as they lie on the kit sheet, with the keyset's margin round them.
    pub fn of_kits(keyset: &Keyset, kits: &[&'a Kit]) -> Self {
        let unit = keyset.profile.profile().unit;
        let boxes = kits.iter().map(|kit| kit.bounds() + kit.at.to_vec2());
        let bounds = boxes.reduce(|a, b| a.union(b)).unwrap_or_default();
        let area = page_round(bounds.scale_from_origin(unit), keyset.margin * unit);
        let mut names = Names::default();
        let groups = kits.iter().map(|&kit| {
            let caps = kit.keys.iter().map(|key| {
                let name = names.cap(Some(&kit.id), &key.legend);
                let at = (key.rect.center() + kit.at.to_vec2()).to_vec2() * unit;
                Piece {
                    title: format!("{name} ({}, {})", key.cap, key.style.name),
                    place: Place {
                        at: (at - area.origin().to_vec2()).to_point(),
                        rotation_deg: key.rotation_deg,
                    },
                    cap: key.cap,
                    style: &key.style,
                    form: &key.form,
                    inks: key.inks(),
                    key: Some((kit, key)),
                    marked: false,
                }
            });
            Group {
                title: kit.name.clone(),
                caps: caps.collect(),
            }
        });
        let groups = groups.collect();
        let names: Vec<_> = kits.iter().map(|kit| kit.name.as_str()).collect();
        Self {
            title: format!("{}: {}", keyset.name, names.join(", ")),
            backdrop: keyset.backdrop.hex,
            area,
            under: String::new(),
            groups,
        }
    }

    /// The page's width and height in millimetres.
    pub fn size(&self) -> [f64; 2] {
        [self.area.width(), self.area.height()].map(rounded)
    }

    pub fn caps(&self) -> impl Iterator<Item = &Piece<'a>> {
        self.groups.iter().flat_map(|group| &group.caps)
    }
}
