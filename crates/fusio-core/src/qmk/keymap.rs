//! What the caps of a board print, by its default keymap.
//!
//! QMK's layouts have no legends, but every board has a default keymap, and that lists what its
//! keys do in the order of one of the layouts. So a key's legend is, in this order:
//!
//! 1. what the keymap's first layer says, by the table in `codes`, and for the F row a later one,
//! 2. the key's label in the layout, if the labels there are legends,
//! 3. none. Then it depends on where the key is, which is for the import to find out.
//!
//! A keymap says what a key does and not what its cap prints. Most often that is the same.

mod codes;
mod read;

use std::collections::HashMap;
use std::iter::successors;

use super::archive::Archive;
use super::board::{Board, BoardKey, BoardLayout, loosened};
use crate::ValidationError;
use crate::kit::import::labels::{LegendIndex, Lines};
use crate::schema::LegendOptions;
use crate::surface::legends::standard::TEXT;

/// The layers of a keymap.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keymap {
    /// The name of the layout that its keys are in the order of, such as `LAYOUT_60_ansi`.
    pub layout: Option<String>,
    /// QMK's code for what each key does in the first layer when it is tapped, such as `KC_ESC`. An
    /// empty text is a key that the file says nothing sensible for.
    pub codes: Vec<String>,
    /// The same for the later layers that have as many keys.
    pub later: Vec<Vec<String>>,
}

/// What says which legend a key has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LegendSource {
    /// The board's default keymap.
    Keymap,
    /// The key's label in the layout.
    Label,
}

/// The legend of a board's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyLegend {
    /// The id of a standard legend.
    pub legend: String,
    pub source: LegendSource,
}

impl Keymap {
    /// Read a `keymap.c`. `None` if there is no layer in it that can be read.
    #[must_use]
    pub fn from_c(text: &str) -> Option<Self> {
        read::c(text)
    }

    /// Read a `keymap.json`. `None` if there is no layer in it.
    #[must_use]
    pub fn from_json(text: &[u8]) -> Option<Self> {
        read::json(text)
    }

    /// The default keymap of a board or a standard layout: the nearest one that can be read, from
    /// the board's folder upwards.
    #[must_use]
    pub fn of(archive: &Archive, board: &Board) -> Option<Self> {
        if board.standard {
            return Self::of_standard(archive, &board.name);
        }
        let name = Some(board.name.as_str());
        let mut folders = successors(name, |folder| Some(folder.rsplit_once('/')?.0));
        folders.find_map(|folder| {
            Self::in_folder(archive, &format!("keyboards/{folder}/keymaps/default"))
        })
    }

    /// The default keymap of the standard layout with this name, such as `60_ansi`.
    fn of_standard(archive: &Archive, name: &str) -> Option<Self> {
        Self::in_folder(archive, &format!("layouts/default/{name}/default_{name}"))
    }

    fn in_folder(archive: &Archive, folder: &str) -> Option<Self> {
        let file = |name| archive.file(&format!("{folder}/{name}"));
        // A keymap.json beside a keymap.c can have no layers, but other settings.
        let json = file("keymap.json").and_then(Self::from_json);
        let keymap = json.or_else(|| Self::from_c(&String::from_utf8_lossy(file("keymap.c")?)));
        keymap.filter(|keymap| !keymap.is_filler())
    }

    /// Whether its letters are only there to have something on each key: QMK's own keymaps for
    /// grids have `KC_A`, `KC_B` and so on in every row. Real ones have a letter twice at most, as
    /// some splits do.
    fn is_filler(&self) -> bool {
        const TOO_OFTEN: usize = 4;
        let mut letters = [0; 26];
        for code in &self.codes {
            if let Some([letter @ b'A'..=b'Z']) = code.strip_prefix("KC_").map(str::as_bytes) {
                letters[usize::from(letter - b'A')] += 1;
            }
        }
        letters.iter().any(|&count| count >= TOO_OFTEN)
    }

    /// The legend of each key by the first layer, in the order of the keymap. `None` where that says
    /// none.
    #[must_use]
    pub fn legends(&self) -> Vec<Option<String>> {
        self.codes.iter().map(|code| codes::legend(code)).collect()
    }

    /// The legends of the keys of a layout that it is for: those of the first layer, and F1 to F12.
    ///
    /// Some boards have keys for sound and light in the first layer, and F1 to F12 at the same place
    /// in a later one, for another system. Their caps say F1 to F12. So a key above the number row
    /// that has no legend gets that of the first later layer in which it is one of those. Anywhere
    /// else a later layer says nothing about caps: many boards without an F row have F1 on the key
    /// of the 1.
    fn legends_on(&self, layout: &BoardLayout) -> Vec<Option<String>> {
        let mut legends = self.legends();
        let Some(number_row) = number_row(layout, &legends) else {
            return legends;
        };
        for (index, (key, legend)) in layout.keys.iter().zip(&mut legends).enumerate() {
            if legend.is_none() && key.y < number_row - 0.5 {
                let mut later = self.later.iter().filter_map(|layer| layer.get(index));
                *legend = later.find_map(|code| codes::function_key(code));
            }
        }
        legends
    }

    /// Which of a board's layouts it is for: the one that it names, also by an alias, else the first
    /// with as many keys.
    #[must_use]
    pub fn layout<'b>(&self, board: &'b Board) -> Option<&'b BoardLayout> {
        let fits = |layout: &&BoardLayout| layout.keys.len() == self.codes.len();
        let name = self.layout.as_deref();
        let named = name.and_then(|name| board.layout_called(name));
        named
            .filter(fits)
            .or_else(|| board.layouts.iter().find(fits))
    }
}

/// Where the back edge of the number row is, if a layout whose keys have these legends has one: 1
/// and 0 are in line there, and on a numpad they are not.
fn number_row(layout: &BoardLayout, legends: &[Option<String>]) -> Option<f64> {
    let height = |digit: &str| {
        let at = legends
            .iter()
            .position(|legend| legend.as_deref() == Some(digit))?;
        Some(layout.keys.get(at)?.y)
    };
    let (one, zero) = (height("1")?, height("0")?);
    ((one - zero).abs() < 0.5).then_some(one.min(zero))
}

/// The legends of the keys of one of a board's layouts, one entry for each key in their order.
/// `None` is a key that neither a keymap nor its label says a standard legend for.
///
/// The board's keymap is for one of its layouts. Another one has the keymap of the standard layout
/// that it is called after, whose keys it can have in another order. If it is called after none, the
/// board's keymap still says what its keys do that are the same in both layouts: those with the same
/// switch and the same size.
pub fn legends(
    archive: &Archive,
    board: &Board,
    layout: &BoardLayout,
) -> Result<Vec<Option<KeyLegend>>, ValidationError> {
    let by_keymap = by_keymap(archive, board, layout);
    let by_label = by_label(&layout.keys)?;
    let keys = by_keymap.into_iter().zip(by_label);
    let found = |source| move |legend| KeyLegend { legend, source };
    Ok(keys
        .map(|(keymap, label)| {
            let keymap = keymap.map(found(LegendSource::Keymap));
            keymap.or_else(|| label.map(found(LegendSource::Label)))
        })
        .collect())
}

/// What the keymaps say about each key of a layout.
fn by_keymap(archive: &Archive, board: &Board, layout: &BoardLayout) -> Vec<Option<String>> {
    let keymap = Keymap::of(archive, board);
    let keymap = keymap.and_then(|keymap| {
        let own = keymap.layout(board)?;
        Some((own, keymap.legends_on(own)))
    });
    let keymap = match keymap {
        Some((own, legends)) if own == layout => return legends,
        other => other,
    };
    // A layout with the name of a standard one has the same keys. Some boards list them in another
    // order, above all with the ISO Enter in the row of its back half.
    let name = loosened(&layout.name);
    if let Some(standard) = Keymap::of_standard(archive, &name)
        && standard.codes.len() == layout.keys.len()
    {
        let by_place = || -> Option<Vec<Option<String>>> {
            let drawn = BoardLayout::of_standard(archive, &name)?;
            let legends = standard.legends_on(&drawn);
            let keys = layout.keys_in(&drawn)?.into_iter();
            keys.map(|key| legends.get(key).cloned()).collect()
        };
        return by_place().unwrap_or_else(|| standard.legends_on(layout));
    }
    let mut known: HashMap<SwitchKey, Option<String>> = HashMap::new();
    for (key, legend) in keymap
        .iter()
        .flat_map(|(own, legends)| own.keys.iter().zip(legends))
    {
        if let Some(key) = SwitchKey::of(key) {
            let other = known.entry(key).or_insert_with(|| legend.clone());
            // Two keys on one switch, with two legends.
            if other != legend {
                *other = None;
            }
        }
    }
    let legend = |key: &BoardKey| known.get(&SwitchKey::of(key)?)?.clone();
    layout.keys.iter().map(legend).collect()
}

/// What two keys have in common that are the same key in two layouts of a board.
///
/// The switch alone is not enough: that of a 2u Backspace is often that of the first of the two
/// keys that another layout has there.
#[derive(PartialEq, Eq, Hash)]
struct SwitchKey {
    /// The switch's place in the matrix.
    matrix: [u32; 2],
    /// The key's width and height as bits, which a map can look up.
    size_bits: [u64; 2],
}

impl SwitchKey {
    /// `None` for a key whose switch is not known.
    fn of(key: &BoardKey) -> Option<Self> {
        Some(Self {
            matrix: key.matrix?,
            size_bits: [key.w, key.h].map(f64::to_bits),
        })
    }
}

/// What the labels of a layout's keys say, if they are legends.
///
/// Many boards label their keys with their places in the matrix or with numbers. A few of those
/// read as legends, such as the `F1` in the sixth row of `A1`, `B1` and so on. So labels only count
/// if most of a layout's read as legends.
fn by_label(keys: &[BoardKey]) -> Result<Vec<Option<String>>, ValidationError> {
    let label = |key: &BoardKey| -> Option<String> {
        let label = key.label.as_deref()?.trim();
        (1..=read::LONGEST)
            .contains(&label.len())
            .then(|| label.to_owned())
    };
    let labels: Vec<Option<String>> = keys.iter().map(label).collect();
    let labelled = labels.iter().flatten().count();
    if labelled == 0 {
        return Ok(labels);
    }
    let index = LegendIndex::new(&LegendOptions::default())?;
    let legend = |label: &Option<String>| label_legend(label.as_deref()?, &index);
    let legends: Vec<Option<String>> = labels.iter().map(legend).collect();
    let are_legends = 2 * legends.iter().flatten().count() > labelled;
    Ok(if are_legends {
        legends
    } else {
        vec![None; keys.len()]
    })
}

/// The standard legend that a label is. It can also be a code, with or without the `KC_`.
fn label_legend(label: &str, index: &LegendIndex) -> Option<String> {
    let words: Vec<&str> = label.split_whitespace().collect();
    // `! 1` is one sign over the other.
    let are_signs = words.iter().all(|word| word.chars().count() == 1);
    let lines = if are_signs {
        words.join("\n")
    } else {
        label.to_owned()
    };
    let legend = index.read(&Lines::new(&[lines])).legend;
    if legend != "Blank" && !legend.starts_with(TEXT) {
        return Some(legend);
    }
    let code = label.to_ascii_uppercase();
    codes::key(&code).or_else(|| codes::legend(&code))
}
