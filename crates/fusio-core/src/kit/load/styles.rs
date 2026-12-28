//! The palette and the styles, and the inks that keys print in.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::at;
use super::names::Names;
use super::partly::Lost;
use crate::colour::HexColour;
use crate::kit::keyset::KEYSET_FILE;
use crate::kit::kit::Style;
use crate::material::{Finish, InkProcess};
use crate::schema::{
    ColourRef, Inks, KeysetFile, NameMap, PaletteColour, ResolvedColour, ResolvedInk,
};
use crate::surface::InkChannel;
use crate::surface::novelties::Novelty;
use crate::{Diagnostic, ValidationError};

pub fn colours(
    file: &KeysetFile,
    lost: &Lost,
    problems: &mut ValidationError,
) -> Names<ResolvedColour> {
    let mut colours = Names::new("unknown-colour", "colour", lost.field("palette"));
    for (name, colour) in file.palette.iter() {
        if name.is_empty() || name.starts_with('#') {
            problems.push(Diagnostic::new(
                KEYSET_FILE,
                at(&["palette", name]),
                "bad-colour-name",
                format!("'{name}' cannot name a colour: a name is not empty and has no '#' first"),
            ));
        }
        let colour = ResolvedColour::new(Some(name.to_owned()), colour.hex, colour.finish);
        colours.add(name, Some(colour));
    }
    for name in lost.names("palette") {
        colours.add(name, None);
    }
    colours
}

pub fn styles(
    file: &KeysetFile,
    lost: &Lost,
    colours: &Names<ResolvedColour>,
    problems: &mut ValidationError,
) -> Names<Arc<Style>> {
    let mut styles = Names::new("unknown-style", "style", lost.field("styles"));
    for (name, style) in file.styles.iter() {
        let mut find = |field: &str, colour: &str| {
            let path = at(&["styles", name, field]);
            colours.find(colour, KEYSET_FILE, path, problems).cloned()
        };
        let cap = find("cap", &style.cap);
        let legend = find("legend", &style.legend);
        let [sub, sub2] = [("sub", &style.sub), ("sub2", &style.sub2)].map(|(field, colour)| {
            colour
                .as_ref()
                .map_or_else(|| legend.clone(), |colour| find(field, colour))
        });
        let found = cap.zip(legend).zip(sub.zip(sub2));
        let found = found.map(|((cap, legend), (sub, sub2))| {
            let ink = |colour, channel| ink(colour, style.process(channel));
            Arc::new(Style {
                name: name.to_owned(),
                cap,
                inks: Inks {
                    legend: ink(legend, InkChannel::Legend),
                    sub: ink(sub, InkChannel::Sub),
                    sub2: ink(sub2, InkChannel::Sub2),
                },
            })
        });
        styles.add(name, found);
    }
    for name in lost.names("styles") {
        styles.add(name, None);
    }
    styles
}

/// An ink. Flakes only show in plastic: what is printed is solid.
pub(super) fn ink(mut colour: ResolvedColour, process: InkProcess) -> ResolvedInk {
    if process == InkProcess::UvPrint {
        colour.finish = Finish::Solid;
    }
    ResolvedInk { colour, process }
}

/// A colour in place of one that is unknown.
pub fn unknown_colour() -> ResolvedColour {
    ResolvedColour::new(None, HexColour::new(0, 0, 0), Finish::Solid)
}

/// A style in place of one that is unknown.
pub fn unknown_style() -> Arc<Style> {
    let ink = ink(unknown_colour(), InkProcess::Doubleshot);
    Arc::new(Style {
        name: String::new(),
        cap: unknown_colour(),
        inks: Inks {
            legend: ink.clone(),
            sub: ink.clone(),
            sub2: ink,
        },
    })
}

/// The inks of a novelty on a key of a style: the novelty's own colours, and the style's where it
/// has none. Each is made as `processes`, the style's, say. Where they say nothing it is the usual
/// way for the colours that the key does print.
pub fn novelty_inks(
    novelty: &Novelty,
    palette: &NameMap<PaletteColour>,
    style: &Style,
    processes: Option<&BTreeMap<InkChannel, InkProcess>>,
) -> Inks {
    let own = |channel| {
        let ink = novelty.inks().iter().find(|ink| ink.channel() == channel)?;
        let colour = ink.colour_in(palette)?;
        let name = match ink.colour() {
            ColourRef::Name(name) => Some(name.clone()),
            ColourRef::Hex(_) => None,
        };
        Some(ResolvedColour::new(name, colour.hex, colour.finish))
    };
    let legend = own(InkChannel::Legend);
    let plastic = legend.as_ref().unwrap_or(&style.inks.legend.colour).hex;
    let made = |channel, colour: Option<ResolvedColour>, of_style: &ResolvedInk| {
        let Some(colour) = colour else {
            return of_style.clone();
        };
        let usual = if colour.hex == plastic {
            InkProcess::Doubleshot
        } else {
            InkProcess::UvPrint
        };
        let process = processes.and_then(|processes| processes.get(&channel).copied());
        ink(colour, process.unwrap_or(usual))
    };
    let Inks {
        legend: legend_ink,
        sub,
        sub2,
    } = &style.inks;
    Inks {
        legend: made(InkChannel::Legend, legend, legend_ink),
        sub: made(InkChannel::Sub, own(InkChannel::Sub), sub),
        sub2: made(InkChannel::Sub2, own(InkChannel::Sub2), sub2),
    }
}
