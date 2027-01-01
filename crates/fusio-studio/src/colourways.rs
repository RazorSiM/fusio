//! Attempts at a keyset's colours: its colourways, seen and changed one at a time.
//!
//! In the file, a colourway has only what differs from the keyset's own colours, so whoever changes
//! those changes every colourway that says nothing about them. Somebody who compares attempts wants
//! the others to stay as they are. So a change here is to one of them, and the others begin to say
//! how they look where they have to. The keyset's own colours are the colourway `default`.

use std::collections::BTreeSet;

use fusio_core::colour::HexColour;
use fusio_core::files;
use fusio_core::kit::keyset::DEFAULT_COLOURWAY;
use fusio_core::material::Finish;
use fusio_core::schema::{ColourRef, Colourway, KeysetFile, NameMap, PaletteColour, Style};
use fusio_core::surface::InkChannel;

use crate::edit::{Edit, EditError, check_colour_name, check_not_empty, free_name};

/// What the keyset's own colours are called when they make room for others.
const EARLIER: &str = "earlier";

type Done = Result<(), EditError>;

fn unknown(name: &str) -> EditError {
    EditError::Unknown {
        kind: "colourway",
        name: name.to_owned(),
    }
}

// -------------------------------------------------------------------------------------- seeing

/// The colours, styles and backdrop of a keyset as one of its colourways has them.
#[derive(Debug, Clone, Copy)]
pub struct Seen<'a> {
    keyset: &'a KeysetFile,
    own: Option<&'a Colourway>,
}

impl<'a> Seen<'a> {
    /// `None` if there is no such colourway.
    #[must_use]
    pub fn of(keyset: &'a KeysetFile, colourway: &str) -> Option<Self> {
        let own = keyset.colourways.get(colourway);
        (own.is_some() || colourway == DEFAULT_COLOURWAY).then_some(Self { keyset, own })
    }

    #[must_use]
    pub fn colour(self, name: &str) -> Option<&'a PaletteColour> {
        let own = self.own.and_then(|own| own.palette.get(name));
        own.or_else(|| self.keyset.palette.get(name))
    }

    /// The names of its colours: the keyset's, and then those that only it has.
    pub fn colours(self) -> impl Iterator<Item = &'a str> {
        let more = self.own.into_iter().flat_map(|own| own.palette.names());
        let more = more.filter(move |name| !self.keyset.palette.contains(name));
        self.keyset.palette.names().chain(more)
    }

    #[must_use]
    pub fn style(self, name: &str) -> Option<&'a Style> {
        let base = self.keyset.styles.get(name)?;
        let own = self.own.and_then(|own| own.styles.get(name));
        Some(own.unwrap_or(base))
    }

    pub fn styles(self) -> impl Iterator<Item = (&'a str, &'a Style)> {
        let names = self.keyset.styles.names();
        names.filter_map(move |name| Some((name, self.style(name)?)))
    }

    #[must_use]
    pub fn backdrop(self) -> &'a ColourRef {
        let own = self.own.and_then(|own| own.backdrop.as_ref());
        own.unwrap_or(&self.keyset.backdrop)
    }

    fn hex(self, colour: &ColourRef) -> Option<HexColour> {
        match colour {
            ColourRef::Hex(hex) => Some(*hex),
            ColourRef::Name(name) => Some(self.colour(name)?.hex),
        }
    }

    /// All of it, so that nothing is left to look up in the keyset.
    fn whole(self) -> Whole {
        let palette = self.colours();
        let palette = palette.filter_map(|name| Some((name, self.colour(name)?.clone())));
        let styles = self.styles().map(|(name, style)| (name, style.clone()));
        Whole {
            palette: palette.collect(),
            styles: styles.collect(),
            backdrop: self.backdrop().clone(),
        }
    }
}

/// Something about a colourway that is not as in the keyset's own colours.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// `Damson`, or what of a style: `mod · legend`.
    pub what: String,
    /// `None` if only the colourway has it.
    pub before: Option<HexColour>,
    pub now: HexColour,
    /// What is different, in a word.
    pub says: String,
    /// An edit that restores this entry to the keyset's own (`default`) value, if possible.
    pub revert: Option<Edit>,
}

/// All that differs, the colours first.
#[must_use]
pub fn differences(keyset: &KeysetFile, colourway: &str) -> Vec<Difference> {
    let (Some(usual), Some(seen)) = (
        Seen::of(keyset, DEFAULT_COLOURWAY),
        Seen::of(keyset, colourway),
    ) else {
        return Vec::new();
    };
    let in_cw = |edit: Edit| edit.in_colourway(colourway);
    let colours = seen.colours().filter_map(|name| {
        let (before, now) = (usual.colour(name), seen.colour(name)?);
        if before == Some(now) {
            return None;
        }
        let says = match before {
            Some(before) if before.hex != now.hex => now.hex.to_string(),
            Some(before) if before.finish != now.finish => match now.finish {
                Finish::Solid => "Solid".to_owned(),
                Finish::Metallic => "Metallic".to_owned(),
            },
            Some(_) => now.swatch.clone().unwrap_or_else(|| "No ref".to_owned()),
            None => now.hex.to_string(),
        };
        let revert = before.map(|before| {
            let (name, colour) = (name.to_owned(), before.clone());
            in_cw(Edit::SetColour { name, colour })
        });
        Some(Difference {
            what: name.to_owned(),
            before: before.map(|before| before.hex),
            now: now.hex,
            says,
            revert,
        })
    });
    let styles = seen.styles().flat_map(|(name, now)| {
        let before = usual.style(name).unwrap_or(now);
        let hex = |seen: Seen, colour: &str| seen.colour(colour).map(|colour| colour.hex);
        let cap = (before.cap != now.cap).then(|| {
            let mut reverted = now.clone();
            reverted.cap.clone_from(&before.cap);
            ("cap", &*before.cap, &*now.cap, None, reverted)
        });
        let inks = InkChannel::ALL.iter().filter_map(|&ink| {
            let own = |style: &Style| match ink {
                InkChannel::Legend => Some(style.legend.clone()),
                InkChannel::Sub => style.sub.clone(),
                InkChannel::Sub2 => style.sub2.clone(),
            };
            let process = now.process(ink);
            let process = (before.process(ink) != process).then(|| process.as_str());
            let is_other = own(before) != own(now);
            (is_other || process.is_some()).then(|| {
                let mut reverted = now.clone();
                match ink {
                    InkChannel::Legend => reverted.legend.clone_from(&before.legend),
                    InkChannel::Sub => reverted.sub.clone_from(&before.sub),
                    InkChannel::Sub2 => reverted.sub2.clone_from(&before.sub2),
                }
                reverted.process.remove(&ink);
                if let Some(&p) = before.process.get(&ink) {
                    reverted.process.insert(ink, p);
                }
                (
                    ink.as_str(),
                    before.ink(ink),
                    now.ink(ink),
                    process,
                    reverted,
                )
            })
        });
        let parts = cap.into_iter().chain(inks).collect::<Vec<_>>().into_iter();
        parts.filter_map(move |(part, before, now, process, reverted)| {
            let says = if before == now { process? } else { now };
            Some(Difference {
                what: format!("{name} · {part}"),
                before: hex(usual, before),
                now: hex(seen, now)?,
                says: says.to_owned(),
                revert: Some(in_cw(Edit::SetStyle {
                    name: name.to_owned(),
                    style: reverted,
                })),
            })
        })
    });
    let backdrop = (usual.backdrop() != seen.backdrop()).then(|| {
        Some(Difference {
            what: "Backdrop".to_owned(),
            before: usual.hex(usual.backdrop()),
            now: seen.hex(seen.backdrop())?,
            says: seen.backdrop().to_string(),
            revert: Some(Edit::SetBackdrop(usual.backdrop().clone()).in_colourway(colourway)),
        })
    });
    let all = colours.chain(styles).chain(backdrop.flatten());
    all.collect()
}

// ------------------------------------------------------------------------------------ changing

/// Colours, styles and a backdrop, complete.
struct Whole {
    palette: NameMap<PaletteColour>,
    styles: NameMap<Style>,
    backdrop: ColourRef,
}

impl Whole {
    fn of(keyset: &KeysetFile) -> Self {
        Self {
            palette: keyset.palette.clone(),
            styles: keyset.styles.clone(),
            backdrop: keyset.backdrop.clone(),
        }
    }
}

/// Let a colourway look as it did, now that the keyset's own colours are others.
fn keep_look(colourway: &mut Colourway, before: &Whole, now: &Whole) {
    fn keep<T: Clone + PartialEq>(own: &mut NameMap<T>, before: &NameMap<T>, now: &NameMap<T>) {
        for (name, entry) in before.iter() {
            let is_other = now.get(name).is_some_and(|now| now != entry);
            if is_other && !own.contains(name) {
                own.insert(name, entry.clone());
            }
        }
    }
    keep(&mut colourway.palette, &before.palette, &now.palette);
    keep(&mut colourway.styles, &before.styles, &now.styles);
    if colourway.backdrop.is_none() && before.backdrop != now.backdrop {
        colourway.backdrop = Some(before.backdrop.clone());
    }
}

/// Make a change to the colours, a style or the backdrop of one colourway alone. A colour or a style
/// that is new is there for all of them.
pub(crate) fn change(keyset: &mut KeysetFile, colourway: &str, edit: &Edit) -> Done {
    if colourway == DEFAULT_COLOURWAY {
        let before = Whole::of(keyset);
        change_own(keyset, edit)?;
        let now = Whole::of(keyset);
        for (_, colourway) in keyset.colourways.iter_mut() {
            keep_look(colourway, &before, &now);
        }
        return Ok(());
    }
    let own = keyset.colourways.get_mut(colourway);
    let own = own.ok_or_else(|| unknown(colourway))?;
    match edit {
        Edit::SetColour { name, colour } => {
            check_colour_name(name)?;
            match keyset.palette.get(name) {
                Some(usual) if usual == colour => drop(own.palette.remove(name)),
                None if !own.palette.contains(name) => {
                    keyset.palette.insert(name.as_str(), colour.clone());
                }
                _ => own.palette.insert(name.as_str(), colour.clone()),
            }
        }
        Edit::SetStyle { name, style } => {
            check_not_empty("style", name)?;
            match keyset.styles.get(name) {
                Some(usual) if usual == style => drop(own.styles.remove(name)),
                Some(_) => own.styles.insert(name.as_str(), style.clone()),
                None => {
                    // All of them need its colours then.
                    for colour in named_by(style) {
                        if !keyset.palette.contains(colour)
                            && let Some(of) = own.palette.get(colour)
                        {
                            keyset.palette.insert(colour, of.clone());
                        }
                    }
                    keyset.styles.insert(name.as_str(), style.clone());
                }
            }
        }
        Edit::SetBackdrop(colour) => {
            own.backdrop = (keyset.backdrop != *colour).then(|| colour.clone());
        }
        _ => {}
    }
    share_unused(keyset);
    Ok(())
}

fn change_own(keyset: &mut KeysetFile, edit: &Edit) -> Done {
    match edit {
        Edit::SetColour { name, colour } => {
            check_colour_name(name)?;
            keyset.palette.insert(name.as_str(), colour.clone());
        }
        Edit::SetStyle { name, style } => {
            check_not_empty("style", name)?;
            keyset.styles.insert(name.as_str(), style.clone());
        }
        Edit::SetBackdrop(colour) => keyset.backdrop = colour.clone(),
        _ => {}
    }
    Ok(())
}

/// The colours that a style names.
fn named_by(style: &Style) -> impl Iterator<Item = &str> {
    let subs = [&style.sub, &style.sub2].into_iter().flatten();
    [&style.cap, &style.legend]
        .into_iter()
        .chain(subs)
        .map(String::as_str)
}

/// Give the keyset the colours that only a colourway has and that nothing there uses any more:
/// nobody could see them in the file as anything but a mistake.
pub(crate) fn share_unused(keyset: &mut KeysetFile) {
    for (_, own) in keyset.colourways.iter_mut() {
        let styles = own.styles.iter().flat_map(|(_, style)| named_by(style));
        let mut used: BTreeSet<&str> = styles.collect();
        if let Some(ColourRef::Name(name)) = &own.backdrop {
            used.insert(name);
        }
        let unused = own.palette.names();
        let unused = unused.filter(|name| !keyset.palette.contains(name) && !used.contains(name));
        let unused: Vec<String> = unused.map(str::to_owned).collect();
        for name in unused {
            if let Some(colour) = own.palette.remove(&name) {
                keyset.palette.insert(name, colour);
            }
        }
    }
}

fn check_name(keyset: &KeysetFile, name: &str, but: Option<&str>) -> Done {
    let bad = |why: &str| EditError::BadName {
        kind: "colourway",
        name: name.to_owned(),
        why: why.to_owned(),
    };
    if name.eq_ignore_ascii_case(DEFAULT_COLOURWAY) {
        return Err(bad("the keyset's own colours are called that"));
    }
    if let Some(why) = files::unfit(name) {
        return Err(bad(&why));
    }
    let others = keyset
        .colourways
        .names()
        .filter(|other| Some(*other) != but);
    let mut same = others.filter(|other| other.to_lowercase() == name.to_lowercase());
    same.next().map_or(Ok(()), |same| {
        Err(EditError::Taken {
            kind: "colourway",
            name: same.to_owned(),
        })
    })
}

/// Add a colourway that looks like another one.
pub(crate) fn add(keyset: &mut KeysetFile, name: &str, like: &str) -> Done {
    check_name(keyset, name, None)?;
    let own = match keyset.colourways.get(like) {
        Some(own) => own.clone(),
        None if like == DEFAULT_COLOURWAY => Colourway::default(),
        None => return Err(unknown(like)),
    };
    keyset.colourways.insert(name, own);
    Ok(())
}

pub(crate) fn set(keyset: &mut KeysetFile, name: &str, colourway: Colourway) -> Done {
    check_name(keyset, name, Some(name))?;
    keyset.colourways.insert(name, colourway);
    Ok(())
}

pub(crate) fn rename(keyset: &mut KeysetFile, name: &str, new: &str) -> Done {
    if !keyset.colourways.contains(name) {
        return Err(unknown(name));
    }
    check_name(keyset, new, Some(name))?;
    keyset.colourways.rename(name, new);
    Ok(())
}

/// Give the keyset the colours of a colourway. Those that it had stay in its place, and the others
/// look as before.
pub(crate) fn choose(keyset: &mut KeysetFile, name: &str) -> Done {
    if name == DEFAULT_COLOURWAY {
        return Ok(());
    }
    let seen = Seen::of(keyset, name).ok_or_else(|| unknown(name))?;
    let (before, now) = (Whole::of(keyset), seen.whole());
    for (own, colourway) in keyset.colourways.iter_mut() {
        if own == name {
            *colourway = Colourway::default();
        }
        keep_look(colourway, &before, &now);
    }
    let others = keyset.colourways.names().filter(|other| *other != name);
    let earlier = free_name(EARLIER, "-", others);
    keyset.colourways.rename(name, earlier);
    Whole {
        palette: keyset.palette,
        styles: keyset.styles,
        backdrop: keyset.backdrop,
    } = now;
    Ok(())
}
