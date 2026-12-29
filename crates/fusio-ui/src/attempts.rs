//! The attempts at the keyset's colours that are compared, and their pictures.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use fusio_core::kit::keyset::Keyset;
use fusio_studio::compiled::Looks;
use iced::Size;

use crate::jobs::{Job, Picture};

/// How many pictures are drawn at once.
const AT_ONCE: usize = 4;

/// The space between two tiles, and round all of them.
pub const GAP: f32 = 14.0;

/// How high the title of a tile is.
pub const TITLE: f32 = 36.0;

/// How narrow a picture gets before the tiles scroll.
const LEAST: f32 = 240.0;

/// What the pictures show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Compared {
    #[default]
    Keyboard,
    Sheet,
}

/// One colourway of the keyset.
#[derive(Debug)]
pub struct Attempt {
    pub name: String,
    /// The keyset in its colours.
    pub keyset: Arc<Keyset>,
    /// What its picture looks like.
    look: (u64, u64),
    pub picture: Option<Arc<Picture>>,
    is_drawing: bool,
}

/// All of them, and how they show.
#[derive(Debug, Default)]
pub struct Attempts {
    pub all: Vec<Attempt>,
    /// How large a picture may be, in pixels of the window.
    size: Size,
    /// How many tiles are beside each other.
    columns: usize,
    /// Whether the chosen one has to come into view, if it is not there.
    pub is_sought: bool,
}

/// How tiles lie in a part of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub columns: usize,
    /// How high a tile is. `None`: as high as there is space for.
    pub height: Option<f32>,
}

impl Grid {
    /// The one in which the pictures are largest. `across` is how much wider than high they are.
    pub fn of(tiles: usize, area: Size, across: f32) -> Self {
        let side = |area: f32, tiles: usize| (area - GAP * (tiles + 1) as f32) / tiles as f32;
        let wide = |columns: usize| {
            let height = side(area.height, tiles.div_ceil(columns)) - TITLE;
            side(area.width, columns).min(height * across)
        };
        // Of two that are nearly the same, the one that is less of a tower.
        let columns = (1..=tiles.max(1)).rev();
        let columns = columns.reduce(|best, other| {
            let is_larger = wide(other) > wide(best) * 1.1;
            if is_larger { other } else { best }
        });
        let columns = columns.unwrap_or(1);
        if wide(columns) >= LEAST {
            return Self {
                columns,
                height: None,
            };
        }
        let columns = ((area.width - GAP) / (LEAST + GAP)).floor().max(1.0);
        let width = side(area.width, columns as usize);
        Self {
            columns: columns as usize,
            height: Some(width / across + TITLE),
        }
    }
}

impl Attempts {
    /// Take in what the keyset's colourways are now. A picture stays until there is a new one.
    pub fn follow(&mut self, keyset: &Keyset, of: Compared, placement: usize, assets: u64) {
        let mut before = std::mem::take(&mut self.all);
        let names = keyset.colourway_names().into_iter();
        let seen = names.filter_map(|name| Some((name, keyset.with_colourway(name).ok()?)));
        for (name, seen) in seen {
            let keyset = Arc::new(seen.into_owned());
            let look = (look(&keyset, of, placement), assets);
            let own = before.iter_mut().find(|own| own.name == name);
            let is_drawing = own.as_ref().is_some_and(|own| own.is_drawing);
            let picture = own.and_then(|own| own.picture.clone());
            // A new one begins with the picture of what it was made from.
            let same = before.iter().filter_map(|own| own.picture.as_ref());
            let same = same.clone().find(|picture| picture.look == look);
            self.all.push(Attempt {
                name: name.to_owned(),
                keyset,
                look,
                picture: same.cloned().or(picture),
                is_drawing,
            });
        }
    }

    /// The tiles are like this now. When they move, the chosen one may be gone from view.
    pub fn sized(&mut self, size: Size, columns: usize) {
        self.is_sought |= columns != self.columns;
        (self.size, self.columns) = (size, columns);
    }

    /// How far down one of them is, from 0 for the first row to 1 for the last. Whoever scrolls that
    /// far sees all of it.
    pub fn how_far(&self, name: &str) -> Option<f32> {
        let columns = self.columns.max(1);
        let row = self.all.iter().position(|own| own.name == name)? / columns;
        let last = (self.all.len() - 1) / columns;
        Some(row as f32 / last.max(1) as f32)
    }

    /// Forget what is drawn: the pictures are of something else now.
    pub fn clear(&mut self) {
        for attempt in &mut self.all {
            attempt.picture = None;
        }
    }

    /// How large the pictures are, in millimetres, once one is drawn.
    pub fn size_mm(&self) -> Option<[f64; 2]> {
        let mut pictures = self.all.iter().filter_map(|own| own.picture.as_ref());
        pictures.next().map(|picture| picture.size_mm)
    }

    /// A picture that is not there yet, or not as it should be.
    pub fn next_job(&mut self, of: Compared, placement: usize, scale: f32) -> Option<Job> {
        let drawing = self.all.iter().filter(|own| own.is_drawing).count();
        if self.size.width <= 0.0 || drawing >= AT_ONCE {
            return None;
        }
        // How large it is shows when the first one is drawn.
        let size_mm = self.size_mm();
        let wanted = size_mm.map_or(1.0, |size| Picture::scale_for(size, self.size, scale));
        let next = self.all.iter_mut().find(|own| {
            let is_right =
                |picture: &Arc<Picture>| picture.look == own.look && picture.is_at(wanted);
            !own.is_drawing && !own.picture.as_ref().is_some_and(is_right)
        });
        let next = next?;
        next.is_drawing = true;
        let placement = (of == Compared::Keyboard).then_some(placement);
        let (name, keyset) = (next.name.clone(), Arc::clone(&next.keyset));
        Some(Job::Attempt(name, keyset, placement, wanted, next.look))
    }

    pub fn drawn(&mut self, name: &str, picture: Option<Arc<Picture>>) {
        if let Some(own) = self.all.iter_mut().find(|own| own.name == name) {
            own.is_drawing = false;
            own.picture = picture.or(own.picture.take());
        }
    }
}

/// What a picture of a keyset looks like: equal ones are the same picture.
fn look(keyset: &Keyset, of: Compared, placement: usize) -> u64 {
    let looks = Looks::of(keyset);
    let mut hasher = DefaultHasher::new();
    match of {
        Compared::Keyboard => (of, looks.boards, placement).hash(&mut hasher),
        Compared::Sheet => {
            (of, looks.keys, keyset.margin.to_bits()).hash(&mut hasher);
            keyset.backdrop.hex.to_string().hash(&mut hasher);
            for kit in &keyset.kits {
                let keys = kit.keys.iter().map(|key| key.rect.origin());
                for place in keys.chain([kit.at]) {
                    (place.x.to_bits(), place.y.to_bits()).hash(&mut hasher);
                }
            }
        }
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The middle of a window as large as usual.
    const MIDDLE: Size = Size::new(866.0, 800.0);
    const KEYBOARD: f32 = 2.4;
    const SHEET: f32 = 1.5;

    #[test]
    fn pictures_are_as_large_as_they_can_be() {
        for (tiles, across, expected) in [
            (1, KEYBOARD, 1),
            (2, KEYBOARD, 1),
            (3, KEYBOARD, 1),
            (4, KEYBOARD, 2),
            (6, KEYBOARD, 2),
            (9, KEYBOARD, 3),
            (2, SHEET, 1),
            (4, SHEET, 2),
        ] {
            let grid = Grid::of(tiles, MIDDLE, across);
            assert_eq!((grid.columns, grid.height), (expected, None), "{tiles}");
        }
    }

    #[test]
    fn many_tiles_scroll_instead_of_getting_tiny() {
        let grid = Grid::of(30, MIDDLE, KEYBOARD);
        assert_eq!(grid.columns, 3);
        assert!(grid.height.is_some_and(|height| height > 130.0));
        assert_eq!(Grid::of(8, Size::new(200.0, 300.0), SHEET).columns, 1);
    }
}
