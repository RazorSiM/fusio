//! KLE gives each key its colours. A kit's keys have styles, which the keyset gives colours.

use crate::colour::HexColour;
use crate::schema::{NameMap, PaletteColour, Style};

/// The colours of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    pub cap: HexColour,
    pub legend: HexColour,
    /// Of its sublegend, if it has one.
    pub sub: Option<HexColour>,
    /// Whether it prints anything: the legend's colour of a blank key says nothing.
    pub prints: bool,
}

/// The palette and the styles that keys need.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Styles {
    /// The style of each key.
    pub of_keys: Vec<String>,
    pub palette: NameMap<PaletteColour>,
    /// The styles, the usual ones first.
    pub by_name: NameMap<Style>,
}

/// The keys that a keyset usually has in its style for modifiers.
const MODIFIERS: [&str; 16] = [
    "Tab",
    "Caps Lock",
    "Shift",
    "Ctrl",
    "Alt",
    "AltGr",
    "Win",
    "Super",
    "Option",
    "Command",
    "Menu",
    "Fn",
    "Backspace",
    "Num Lock",
    "Num +",
    "Num -",
];
/// The keys that usually have an accent.
const ACCENTS: [&str; 3] = ["Esc", "Enter", "Num Enter"];

/// Give each combination of colours a style.
///
/// They are named by their keys: `alpha` is the one of most letters (or digits, if there are no
/// letters), `mod` of most modifiers, and `accent` the only other one, or the only other one that
/// Esc or Enter has. The rest are `style-1`, `style-2` and so on, in the order of their first keys.
pub fn styles(keys: &[(Colours, &str)]) -> Styles {
    let (groups, group_of) = group(keys);
    let mut names: Vec<Option<String>> = vec![None; groups.len()];
    let legends = || keys.iter().map(|(_, legend)| *legend).zip(&group_of);
    let most_of = |is_one: &dyn Fn(&str) -> bool| {
        let mut counts = vec![0; groups.len()];
        for (_, &group) in legends().filter(|(legend, _)| is_one(legend)) {
            counts[group] += 1;
        }
        let all: usize = counts.iter().sum();
        counts.iter().position(|&count| 2 * count > all)
    };

    let letters = most_of(&|legend| matches!(legend.as_bytes(), [b'A'..=b'Z']));
    let is_digit = |legend: &str| {
        let digit = legend.strip_prefix("Num ").unwrap_or(legend);
        matches!(digit.as_bytes(), [b'0'..=b'9'])
    };
    if let Some(alpha) = letters.or_else(|| most_of(&is_digit)) {
        names[alpha] = Some("alpha".to_owned());
    }
    if let Some(modifier) = most_of(&|legend| MODIFIERS.contains(&legend)) {
        names[modifier].get_or_insert_with(|| "mod".to_owned());
    }
    if names.iter().any(Option::is_some) {
        let others = || (0..groups.len()).filter(|&group| names[group].is_none());
        let has_accent =
            |group: &usize| legends().any(|(legend, of)| of == group && ACCENTS.contains(&legend));
        let only = |mut groups: Vec<usize>| groups.pop().filter(|_| groups.is_empty());
        let accent = only(others().collect());
        if let Some(accent) = accent.or_else(|| only(others().filter(has_accent).collect())) {
            names[accent] = Some("accent".to_owned());
        }
    }
    let mut number = 0;
    let names: Vec<String> = names
        .into_iter()
        .map(|name| {
            name.unwrap_or_else(|| {
                number += 1;
                format!("style-{number}")
            })
        })
        .collect();

    let mut found = Styles {
        of_keys: group_of.iter().map(|&group| names[group].clone()).collect(),
        ..Styles::default()
    };
    let mut order: Vec<usize> = (0..groups.len()).collect();
    let usual = ["alpha", "mod", "accent"];
    let place = |name: &str| usual.iter().position(|usual| *usual == name);
    order.sort_by_key(|&group| place(&names[group]).unwrap_or(usual.len()));
    for group in order {
        let name = &names[group];
        let Colours {
            cap, legend, sub, ..
        } = groups[group];
        let mut colour = |hex, part| found.colour(hex, format!("{name}-{part}"));
        let style = Style {
            cap: colour(cap, "cap"),
            legend: colour(legend, "legend"),
            sub: sub
                .filter(|sub| *sub != legend)
                .map(|sub| colour(sub, "sub")),
            sub2: None,
            process: std::collections::BTreeMap::new(),
        };
        found.by_name.insert(name.as_str(), style);
    }
    found
}

impl Styles {
    /// The name of a colour in the palette: that of its first use.
    fn colour(&mut self, hex: HexColour, name: String) -> String {
        let known = self.palette.iter().find(|(_, colour)| colour.hex == hex);
        if let Some((known, _)) = known {
            return known.to_owned();
        }
        self.palette.insert(name.as_str(), hex.into());
        name
    }
}

/// The different combinations of colours in the order of their first keys, and which of them each
/// key has. One without a sublegend, or without any legend, has any combination that is otherwise
/// the same.
fn group(keys: &[(Colours, &str)]) -> (Vec<Colours>, Vec<usize>) {
    let fits = |group: &Colours, key: &Colours| {
        group.cap == key.cap
            && (!key.prints || group.legend == key.legend)
            && (key.sub.is_none() || group.sub == key.sub)
    };
    // Those that say most are first.
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by_key(|&key| (!keys[key].0.prints, keys[key].0.sub.is_none()));
    let mut groups: Vec<(Colours, usize)> = Vec::new();
    let mut group_of = vec![0; keys.len()];
    for key in order {
        let colours = &keys[key].0;
        let known = groups.iter().position(|(group, _)| fits(group, colours));
        group_of[key] = known.unwrap_or(groups.len());
        match known {
            Some(known) => groups[known].1 = groups[known].1.min(key),
            None => groups.push((*colours, key)),
        }
    }
    let mut by_first: Vec<usize> = (0..groups.len()).collect();
    by_first.sort_by_key(|&group| groups[group].1);
    let mut place = vec![0; groups.len()];
    for (new, &old) in by_first.iter().enumerate() {
        place[old] = new;
    }
    (
        by_first.iter().map(|&group| groups[group].0).collect(),
        group_of.into_iter().map(|group| place[group]).collect(),
    )
}

/// A colour as the editor writes it: `#rrggbb`, or shorter `#rgb`.
pub fn colour(text: &str) -> Option<HexColour> {
    let text = text.trim();
    let digits = text.strip_prefix('#')?;
    if digits.len() == 3 && digits.is_ascii() {
        let twice: String = digits.chars().flat_map(|digit| [digit, digit]).collect();
        return format!("#{twice}").parse().ok();
    }
    text.parse().ok()
}
