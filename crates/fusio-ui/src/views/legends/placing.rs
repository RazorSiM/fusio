//! What a piece of artwork prints, where it hangs, and what is wrong with it.

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::schema::{ColourRef, Inks, ResolvedInk};
use fusio_core::surface::{Anchor, InkChannel};
use fusio_core::{Diagnostic, surface};
use fusio_studio::artwork::{IconCard, NoveltyCard, State};
use fusio_studio::edit::Edit;
use fusio_studio::typography::new_legend;
use iced::widget::{Column, column, container, row, space, text};
use iced::{Color, Element, Length, alignment, border};

use super::novelties::{channel_colour, process, shown, title_of};
use super::{heading, inspected, tell, words};
use crate::app::{Message, Studio};
use crate::components::{
    Tone, anchor_grid, badge_mono, chip, danger, field, label, secondary, section_header,
};
use crate::icons::colour;
use crate::legends::drawing::Shown;
use crate::legends::fields::Field as Own;
use crate::legends::{self, Chosen, wear};
use crate::theme::{MONO, SANS, SMALL, Tokens, XS, line};
use crate::typing::Field;

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let (content, file): (Option<Element<_>>, &str) = match studio.own_art() {
        Some(Chosen::Novelty(_)) => {
            let card = studio.own_novelty();
            (card.map(|card| of_novelty(studio, card)), file_of(studio))
        }
        Some(Chosen::Icon(name)) => {
            let card = studio.artwork().and_then(|artwork| artwork.icon(&name));
            (card.map(|card| of_icon(studio, card)), KEYSET_FILE)
        }
        None => (None, KEYSET_FILE),
    };
    inspected(
        studio,
        content.unwrap_or_else(|| space().into()),
        None,
        file,
    )
}

/// The file that a change of the placing is in.
fn file_of(studio: &Studio) -> &str {
    let keys = studio.art_keys();
    let kits = &studio.keyset.kits;
    let kit = keys
        .first()
        .and_then(|key| kits.iter().find(|kit| kit.id == key.kit));
    kit.map_or(KEYSET_FILE, |kit| &kit.file)
}

/// An ink by its channel.
pub fn ink_of(inks: &Inks, channel: InkChannel) -> &ResolvedInk {
    match channel {
        InkChannel::Legend => &inks.legend,
        InkChannel::Sub => &inks.sub,
        InkChannel::Sub2 => &inks.sub2,
    }
}

fn millimetres([width, height]: [f64; 2]) -> String {
    let tidy = |side: f64| {
        format!("{side:.3}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    format!("{} × {} mm", tidy(width), tidy(height))
}

// ------------------------------------------------------------------------------------- a novelty

fn of_novelty<'a>(studio: &'a Studio, card: &'a NoveltyCard) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let tone = match &card.state {
        State::Fits => Tone::Ok,
        State::Overflows(_) => Tone::Warn,
        State::Empty => Tone::Neutral,
        State::Broken(_) => Tone::Error,
    };
    let size = card
        .size
        .map(|size| badge_mono(tokens, tone, millimetres(size)));
    let file = card.file().unwrap_or_else(|| "comes with Fusio".to_owned());
    let shown = shown(studio);
    let inks = shown.filter(|shown| shown.novelty.is_some());
    let inks = inks.map(|shown| {
        let layers = InkChannel::ALL
            .iter()
            .map(|&channel| layer(tokens, shown, channel));
        column![
            section_header(tokens, "Ink Layers", Some(card.inks.len())),
            Column::with_children(layers).spacing(6),
        ]
        .spacing(4)
    });
    let is_worn = !card.worn.is_empty();
    let off = is_worn.then(|| {
        let keys = studio.art_keys();
        let name = match keys.len() {
            1 => "Take It Off".to_owned(),
            keys => format!("Take It Off {keys} Keys"),
        };
        let change = wear(None);
        danger(
            tokens,
            name,
            Message::Edit(Edit::ChangeKeys { keys, change }),
        )
    });
    let content = column![
        heading(tokens, title_of(card), size, file),
        inks,
        placing(studio, is_worn),
        off,
        checks(studio, card),
    ];
    content.spacing(14).into()
}

/// One of the three layers of a novelty: its colour, and what says so.
fn layer<'a>(
    tokens: &'static Tokens,
    shown: &'a Shown,
    channel: InkChannel,
) -> Element<'a, Message> {
    let (letter, tint) = channel_colour(tokens, channel);
    let role = match channel {
        InkChannel::Legend => "base",
        InkChannel::Sub => "over R",
        InkChannel::Sub2 => "top",
    };
    let own = shown.novelty.as_ref();
    let own = own.and_then(|own| own.inks().iter().find(|ink| ink.channel() == channel));
    let ink = ink_of(&shown.inks, channel);
    let made = process(ink.process);
    let (about, fill) = match own.map(surface::novelties::Ink::colour) {
        Some(ColourRef::Name(name)) => (
            format!("data-colour=\"{name}\" · {made}"),
            Some(colour(ink.colour.hex)),
        ),
        Some(ColourRef::Hex(hex)) => (
            format!("{hex} in the SVG · {made}"),
            Some(colour(ink.colour.hex)),
        ),
        None => ("Nothing in this layer".to_owned(), None),
    };
    let faded = if own.is_some() { 1.0 } else { 0.55 };
    let copy = column![
        label(
            format!("#{channel} ({letter} · {role})"),
            MONO,
            XS,
            tint.scale_alpha(faded)
        ),
        container(label(about, SANS, XS, tokens.muted.scale_alpha(faded))).clip(true),
    ];
    let chip = fill.map_or_else(
        || chip(tokens, Color::TRANSPARENT, 22.0),
        |fill| chip(tokens, fill, 22.0),
    );
    let content = row![copy.spacing(3).width(Length::Fill), chip];
    let content = content.spacing(8).align_y(alignment::Vertical::Center);
    container(content)
        .padding([8, 10])
        .style(|_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

/// The value that all of some have, if it is the same.
fn common<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|other| other == first).then_some(first)
}

/// Where it hangs on the cap.
fn placing(studio: &Studio, is_worn: bool) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let title = section_header(tokens, "Anchor & Offset", None);
    if !is_worn {
        let about = "Where it hangs is said by the key that wears it. Put it on one first.";
        return column![title, words(tokens, about)].spacing(4).into();
    }
    let placed = studio.placed_art();
    let arts = || placed.iter().map(|(_, art)| art);
    let anchor = common(arts().map(|art| art.at));
    let offset = |place: usize| {
        let same = common(arts().map(|art| art.offset[place]));
        same.map_or_else(String::new, |by| format!("{by:.2}"))
    };
    let grid = anchor_grid(tokens, anchor, |at: Anchor| {
        Some(Message::Edit(studio.anchor_edit(at)))
    });
    let fields = column![
        field(
            studio,
            "Offset X",
            Field::InLegends(Own::ArtX),
            offset(0),
            "mm"
        ),
        field(
            studio,
            "Offset Y",
            Field::InLegends(Own::ArtY),
            offset(1),
            "mm"
        ),
    ];
    let about = if placed.len() > 1 {
        "For all keys that wear it. You can also drag it on the cap."
    } else {
        "You can also drag it on the cap."
    };
    column![
        title,
        row![
            container(grid).padding(iced::padding::top(18)),
            fields.spacing(6)
        ]
        .spacing(14),
        words(tokens, about),
    ]
    .spacing(6)
    .into()
}

/// What Fusio says about the file.
fn checks<'a>(studio: &'a Studio, card: &'a NoveltyCard) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let file = card.file().unwrap_or_else(|| card.name.clone());
    let checks: Vec<Element<_>> = match &card.state {
        State::Fits => {
            let about = if card.worn.is_empty() {
                "Its shapes, its size in mm and its colours can be printed. Whether it fits shows once a key wears it."
            } else {
                "Its shapes, its size in mm and its colours can be printed, and all of it is on the printed top."
            };
            vec![check(
                tokens,
                "svg-clean",
                file,
                about.to_owned(),
                tokens.ok,
            )]
        }
        State::Empty => {
            let about = "Its layers legend, sub and sub2 are empty. Draw in them, and save it.";
            vec![check(
                tokens,
                "empty-drawing",
                file,
                about.to_owned(),
                tokens.warn,
            )]
        }
        State::Overflows(_) => {
            let errors = studio.compiled.errors.iter();
            let own = errors.filter(|error| error.file == file && error.code == "ink-overflow");
            own.map(|error| problem(tokens, error, tokens.warn))
                .collect()
        }
        State::Broken(problems) => {
            let problems = problems.iter();
            problems
                .map(|error| problem(tokens, error, tokens.error))
                .collect()
        }
    };
    column![
        section_header(tokens, "SVG Checks", None),
        Column::with_children(checks).spacing(6),
    ]
    .spacing(4)
    .into()
}

fn problem<'a>(tokens: &'static Tokens, error: &Diagnostic, ink: Color) -> Element<'a, Message> {
    let mut message = error.message.clone();
    if let Some(first) = message.get(..1).map(str::to_uppercase) {
        message.replace_range(..1, &first);
    }
    let place = error.path.as_str();
    let place = if place.is_empty() {
        error.file.clone()
    } else {
        place.to_owned()
    };
    check(tokens, &error.code, place, message, ink)
}

/// A result of a check: its code, where it is, and what it means.
fn check<'a>(
    tokens: &'static Tokens,
    code: &str,
    place: String,
    about: String,
    ink: Color,
) -> Element<'a, Message> {
    let head = row![
        label(code.to_owned(), MONO, XS, ink),
        container(label(place, MONO, XS, tokens.subtle))
            .align_right(Length::Fill)
            .clip(true),
    ];
    let about = text(about).font(SANS).size(XS).color(tokens.ink);
    let copy = column![head.spacing(8), about]
        .spacing(4)
        .width(Length::Fill);
    let copy = container(copy).padding(9).style(|_| container::Style {
        background: Some(tokens.elevated.into()),
        border: line(tokens.divider, border::right(SMALL)),
        ..container::Style::default()
    });
    // The bar at its left is what shows of what is behind it.
    container(copy)
        .padding(iced::padding::left(3))
        .style(move |_| container::Style {
            background: Some(ink.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..container::Style::default()
        })
        .into()
}

// -------------------------------------------------------------------------------------- an icon

fn of_icon<'a>(studio: &'a Studio, card: &'a IconCard) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let size = card
        .size
        .map(|size| badge_mono(tokens, Tone::Neutral, millimetres(size)));
    let used = match (&card.glyph, &card.legends[..]) {
        (Some(glyph), _) => format!("It prints instead of “{glyph}”, wherever a legend has that."),
        (None, []) => "No legend prints it yet. Every legend of yours can have it.".to_owned(),
        (None, legends) => format!("In the legends {}.", legends.join(", ")),
    };
    let legends = card.legends.iter().map(|id| {
        let see = tell(legends::Message::ChooseLegend(id.clone()));
        secondary(tokens, format!("See {id}"), see)
    });
    let is_free = card.glyph.is_none() && card.problem.is_none();
    let make = is_free.then(|| {
        let content = fusio_core::schema::LegendContent::Icon(card.name.clone());
        let press = tell(legends::Message::MakeLegend(
            card.name.clone(),
            new_legend(content),
        ));
        secondary(tokens, "Make a Legend of It", press)
    });
    let problem = card
        .problem
        .as_ref()
        .map(|error| problem(tokens, error, tokens.error));
    let problem = problem.unwrap_or_else(|| {
        let about =
            "Its shapes and its size in mm can be printed, in the ink of the legend that has it.";
        check(
            tokens,
            "svg-clean",
            card.file(),
            about.to_owned(),
            tokens.ok,
        )
    });
    column![
        heading(tokens, format!("{}.svg", card.name), size, card.file()),
        section_header(tokens, "Where It Prints", None),
        words(tokens, used),
        Column::with_children(legends).spacing(6),
        make,
        section_header(tokens, "SVG Checks", None),
        problem,
    ]
    .spacing(8)
    .into()
}
