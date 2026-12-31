//! What a keyboard is: its placement in `keyset.json`, and its layout's angle and case.

use std::collections::BTreeSet;

use fusio_core::colour::HexColour;
use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::layout::body::Design;
use fusio_core::layout::coverage::SeatStatus;
use fusio_core::schema::{CaseEntry, KeyboardCamera, LayoutFile, LayoutRef, Placement};
use iced::widget::{Column, canvas, column, container, row, scrollable, space, text};
use iced::{Element, Length, alignment};

use super::boards::fixed;
use super::inspector::footer;
use crate::app::{self, Studio};
use crate::boards::{Message, case_options, leans_too_far, tell};
use crate::canvas::seats_canvas::{Sample, Sign};
use crate::components::{
    Choice, Tone, badge_mono, chip, danger, entry, field, hairline, label, link, list_or, note,
    secondary, section_header, segments, select, sign, tag_button, tags, thin_scrollbar,
    toggle_row,
};
use crate::icons::colour;
use crate::theme::{
    MD, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, Tokens, XS,
    line,
};
use crate::typing::Field;

pub fn view(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let (content, file) = if let Some((name, own)) = studio.own_board() {
        let file = match &own.layout {
            LayoutRef::File(path) => path,
            LayoutRef::Example(_) => KEYSET_FILE,
        };
        (of_board(studio, name, own), file)
    } else {
        let words = "What a keyboard is shows here: which kits dress it, its cameras and its case.";
        let words = text(words).font(SANS).size(SM).color(tokens.muted);
        (words.into(), KEYSET_FILE)
    };
    let content = container(content).padding(iced::padding::horizontal(16).top(14).bottom(10));
    let content = thin_scrollbar(tokens, scrollable(content).height(Length::Fill));
    column![content, footer(studio, file)].into()
}

fn of_board<'a>(
    studio: &'a Studio,
    name: &'a str,
    own: &'a Placement,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let kind = match own.layout {
        LayoutRef::Example(_) => "Built-in",
        LayoutRef::File(_) => "File",
    };
    let title = container(label(name, SANS_SEMIBOLD, MD, tokens.ink));
    let title = row![
        title.width(Length::Fill).clip(true),
        badge_mono(tokens, Tone::Brand, kind),
    ];
    let layout = studio.board_place();
    let layout = layout.and_then(|place| studio.compiled.boards.get(place)?.layout.as_deref());
    let layout = layout.filter(|layout| *layout != own.layout.to_string());
    let layout = layout
        .map(|layout| format!("{layout} · "))
        .unwrap_or_default();
    let about = format!("{layout}{}", own.layout);
    let about = text(about).font(MONO).size(MONO_SMALL).color(tokens.muted);
    let title = column![
        title.spacing(8).align_y(alignment::Vertical::Center),
        about.wrapping(text::Wrapping::WordOrGlyph),
        hairline(tokens),
    ];
    let notes = studio.boards.notes(name);
    let hide = (!notes.is_empty()).then(|| {
        let hide = link(tokens, "Hide These Notes", tell(Message::HideNotes));
        container(hide).align_right(Length::Fill)
    });
    let notes = notes.iter();
    let notes = notes.map(|words| note(words, tokens.brand, tokens.brand_soft));
    let notes = Column::with_children(notes).push(hide);
    let delete = danger(tokens, "Delete", tell(Message::Delete(name.to_owned())));
    column![
        title.spacing(7),
        notes.spacing(6),
        row![field(studio, "Name", Field::BoardName, name, ""), delete]
            .spacing(8)
            .align_y(alignment::Vertical::Bottom),
        placement(studio, own),
        layout_and_case(studio, own),
        signs(studio),
    ]
    .spacing(12)
    .into()
}

// ----------------------------------------------------------------------------------- the placement

fn placement<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let cameras = KeyboardCamera::ALL.iter().map(|&camera| {
        let is_on = own.camera.iter().any(|other| other == camera);
        let name = match camera {
            KeyboardCamera::Right => "Right",
            KeyboardCamera::Left => "Left",
            KeyboardCamera::High => "High",
            KeyboardCamera::Front => "Front",
        };
        // The last one stays, so there is nothing to click.
        let can_turn = !is_on || own.camera.has_several();
        (name, is_on, can_turn.then(|| tell(Message::Turn(camera))))
    });
    let cameras = column![
        label("Pictures From", SANS_MEDIUM, XS, tokens.muted),
        segments(tokens, cameras, Length::Fill),
    ];
    let styles = studio.keyset.styles.iter();
    let styles = styles.map(|style| Choice::new(Some(style.name.clone()), &style.name));
    let fills = std::iter::once(Choice::new(None, "Error")).chain(styles);
    let fill = select(
        tokens,
        "Seats Without a Cap",
        fills.collect(),
        Some(&own.fill),
        |style| tell(Message::Fill(style)),
    );
    let hint = match &own.fill {
        None => "A problem to solve before an export",
        Some(_) => "Fusio makes up a cap in this style",
    };
    column![
        section_header(tokens, "Placement Rules", None),
        cameras.spacing(4),
        column![fill, label(hint, SANS, XS, tokens.subtle)].spacing(4),
        kits(studio, own),
        swaps(studio, own),
    ]
    .spacing(10)
    .into()
}

/// A line in a frame with others.
fn framed<'a>(
    tokens: &'static Tokens,
    rows: impl IntoIterator<Item = Element<'a, app::Message>>,
) -> Element<'a, app::Message> {
    container(Column::with_children(rows))
        .padding([3, 0])
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

/// The kits that dress it, the first choice first, and those that do not.
fn kits<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let last = own.kits.len().saturating_sub(1);
    let rows = own.kits.iter().enumerate().map(|(n, kit)| {
        let is_there = studio.keyset.kits.iter().any(|own| own.id == *kit);
        let ink = if is_there { tokens.ink } else { tokens.error };
        let name = container(label(kit, MONO, XS, ink)).width(Length::Fill);
        let row = row![
            label((n + 1).to_string(), MONO_MEDIUM, XS, tokens.brand),
            name.clip(true),
            sign(tokens, "↑", (n > 0).then(|| tell(Message::Earlier(n)))),
            sign(tokens, "↓", (n < last).then(|| tell(Message::Later(n)))),
            sign(tokens, "×", Some(tell(Message::LeaveOut(kit.clone())))),
        ];
        let row = row.spacing(4).align_y(alignment::Vertical::Center);
        container(row)
            .padding(iced::padding::left(10).right(5).top(1).bottom(1))
            .into()
    });
    let others = studio.keyset.kits.iter();
    let others = others.filter(|kit| !own.kits.contains(&kit.id));
    let others = others.map(|kit| {
        let press = tell(Message::Use(kit.id.clone()));
        tag_button(tokens, format!("+ {}", kit.id), Some(press))
    });
    let others: Vec<_> = others.collect();
    let others = (!others.is_empty()).then(|| tags(others));
    column![
        label("Kit Priority", SANS_MEDIUM, XS, tokens.muted),
        framed(tokens, rows),
        others,
    ]
    .spacing(6)
    .into()
}

/// The legends whose caps are from another kit first.
fn swaps<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let title = label("Swap Overrides", SANS_MEDIUM, XS, tokens.muted);
    let more = match studio.boards.swap {
        None => link(tokens, "+ Swap", tell(Message::OfferSwap(true))),
        Some(_) => link(tokens, "Cancel", tell(Message::OfferSwap(false))),
    };
    let title = row![title, space::horizontal(), more];
    let rows = own.swap.iter().map(|(legend, kit)| {
        let words = container(label(format!("{legend} → {kit}"), MONO, XS, tokens.ink));
        let drop = sign(tokens, "×", Some(tell(Message::Unswap(legend.to_owned()))));
        let row = row![words.width(Length::Fill).clip(true), drop];
        let row = row.spacing(4).align_y(alignment::Vertical::Center);
        container(row)
            .padding(iced::padding::left(10).right(5).top(1).bottom(1))
            .into()
    });
    let rows = (!own.swap.is_empty()).then(|| framed(tokens, rows));
    let new = studio.boards.swap.as_ref();
    let new = new.map(|new| new_swap(studio, own, new.legend.as_deref()));
    let hint = (own.swap.is_empty() && new.is_none()).then(|| {
        label(
            "None: every cap goes by the order of the kits",
            SANS,
            XS,
            tokens.subtle,
        )
    });
    column![title, rows, new, hint].spacing(6).into()
}

/// The choice of a legend of this keyboard, and then of a kit that has it.
fn new_swap<'a>(
    studio: &'a Studio,
    own: &'a Placement,
    legend: Option<&str>,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let seats = studio.boards.seats.as_ref().map(|seats| &seats.0[..]);
    let legends = seats.unwrap_or_default().iter();
    let mut known = BTreeSet::new();
    let legends = legends
        .flat_map(|seat| &seat.report.accepts)
        .filter(|legend| !own.swap.contains(legend) && known.insert(legend.as_str()))
        .map(|legend| Choice::new(legend.clone(), legend));
    let chosen = legend.map(str::to_owned);
    let legends = list_or(
        tokens,
        "Legend",
        legends.collect(),
        chosen.as_ref(),
        |legend| tell(Message::SwapLegend(legend)),
    );
    let kits = studio.keyset.kits.iter();
    let has = |kit: &&fusio_core::kit::kit::Kit| {
        let mut keys = kit.keys.iter();
        legend.is_some_and(|legend| keys.any(|key| key.legend == legend))
    };
    let with: Vec<_> = kits.filter(has).collect();
    let kits = with.iter().map(|kit| Choice::new(kit.id.clone(), &kit.id));
    let words = match (legend, with.is_empty()) {
        (None, _) => Some("Which legend, and from which kit first?"),
        (Some(_), true) => Some("No kit has a key with this legend"),
        (Some(_), false) => None,
    };
    let kits = list_or(tokens, "Kit", kits.collect(), None, |kit| {
        tell(Message::SwapTo(kit))
    });
    let row = row![legends, label("→", MONO, XS, tokens.subtle), kits];
    let row = row.spacing(6).align_y(alignment::Vertical::Center);
    let words = words.map(|words| label(words, SANS, XS, tokens.subtle));
    column![row, words].spacing(4).into()
}

// ----------------------------------------------------------------------------- the layout, its case

fn layout_and_case<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let title = section_header(tokens, "Layout & Case", None);
    if let LayoutRef::Example(board) = &own.layout {
        return column![title, built_in(tokens, &board.layout())]
            .spacing(10)
            .into();
    }
    let Some((path, layout)) = studio.own_layout() else {
        let words = text(format!("{} is not there or cannot be read.", own.layout));
        let words = words.font(SANS).size(SM).color(tokens.error);
        return column![title, words].spacing(10).into();
    };
    let has_case = layout.case != Some(CaseEntry::None);
    let options = case_options(layout);
    let angle = field(
        studio,
        "Typing Angle",
        Field::TypingAngle,
        layout.typing_angle_deg.to_string(),
        "deg",
    );
    let hex = case_colour(options.colour);
    let paint = column![
        label("Case Colour", SANS_MEDIUM, XS, tokens.muted),
        row![
            field_of_colour(studio, hex),
            chip(tokens, colour(hex), 22.0)
        ]
        .spacing(6)
        .align_y(alignment::Vertical::Center),
    ];
    let paint = has_case.then(|| container(paint.spacing(4)).width(Length::Fill));
    let split = has_case.then(|| {
        toggle_row(
            tokens,
            "Split case",
            "A case round each half of a split keyboard",
            options.split,
            tell(Message::Split(!options.split)),
        )
    });
    let case = toggle_row(
        tokens,
        "Case",
        "Fusio makes it round the keys",
        has_case,
        tell(Message::Case(!has_case)),
    );
    let too_far = leans_too_far(layout).then(|| {
        note(
            "It leans too far for a case, which can have 0 to 15 degrees.",
            tokens.warn,
            tokens.warn_soft,
        )
    });
    let keyset = studio.project.now().keyset.as_deref();
    let others = keyset
        .into_iter()
        .flat_map(|keyset| keyset.placements.iter());
    let on_it = |of: &Placement| matches!(&of.layout, LayoutRef::File(file) if file == path);
    let shared = others.filter(|(_, of)| on_it(of)).count() > 1;
    let shared = shared.then(|| {
        note(
            "Another keyboard is on this layout, and changes with it.",
            tokens.brand,
            tokens.brand_soft,
        )
    });
    column![
        title,
        shared,
        row![angle, paint].spacing(8),
        too_far,
        case,
        split
    ]
    .spacing(10)
    .into()
}

fn field_of_colour(studio: &Studio, hex: HexColour) -> Element<'_, app::Message> {
    entry(studio, Field::CaseColour, hex.to_string(), "")
}

/// The colour of a case that says nothing about it is the usual one.
fn case_colour(own: Option<HexColour>) -> HexColour {
    own.unwrap_or_else(|| Design::default().colour)
}

/// What a built-in layout says, which nobody can change, and how to have one's own.
fn built_in<'a>(tokens: &'static Tokens, layout: &LayoutFile) -> Element<'a, app::Message> {
    let options = case_options(layout);
    let angle = format!("{}°", layout.typing_angle_deg);
    let case = if options.split {
        "It has a case round each half."
    } else {
        "It has one case."
    };
    let about = format!(
        "{case} A built-in keyboard is always the same. Copy it to have its angle and its case as \
         you like."
    );
    column![
        row![
            fixed(tokens, "Typing Angle", angle),
            fixed(
                tokens,
                "Case Colour",
                case_colour(options.colour).to_string()
            ),
        ]
        .spacing(8),
        text(about).font(SANS).size(XS).color(tokens.subtle),
        secondary(tokens, "Copy to layouts/", tell(Message::Copy)),
    ]
    .spacing(10)
    .into()
}

// ----------------------------------------------------------------------------- the lines round seats

/// What the lines round seats mean, of those that are on this keyboard. Nothing if there are none.
fn signs(studio: &Studio) -> Option<Element<'_, app::Message>> {
    /// How a seat fares, whether pictures show that, its name, and what it means. Where it makes no
    /// difference whether they do, they do here.
    type Meaning = (SeatStatus, bool, &'static str, &'static str);
    const ALL: [Meaning; 6] = [
        (
            SeatStatus::AsDesigned,
            true,
            "As designed",
            "Without a line. A click leads to its key.",
        ),
        (
            SeatStatus::AsDesigned,
            false,
            "As designed, not shown",
            "The kits have the right cap. Pictures have another one, or none.",
        ),
        (
            SeatStatus::CouldFit,
            true,
            "Could fit",
            "It has a cap with another legend than the keyboard.",
        ),
        (
            SeatStatus::CouldFit,
            false,
            "Could fit, not shown",
            "A cap could go there. Pictures only have it if the layout accepts its legend.",
        ),
        (
            SeatStatus::WrongRow,
            true,
            "Wrong row",
            "The right legend, sculpted for another row. It does not count.",
        ),
        (
            SeatStatus::Missing,
            true,
            "Missing",
            "No kit has a cap that could go there.",
        ),
    ];
    let tokens = studio.tokens;
    let seats = &studio.boards.seats.as_ref()?.0;
    let sign = |status, is_shown| Sign::of(tokens, status, is_shown);
    let there: BTreeSet<(SeatStatus, bool)> = seats
        .iter()
        .map(|seat| (seat.status(), seat.is_shown() || !seat.status().fits()))
        .collect();
    if !there.iter().any(|own| sign(own.0, own.1).is_some()) {
        return None;
    }
    let all = ALL.iter();
    let rows = all.filter(|(status, is_shown, ..)| there.contains(&(*status, *is_shown)));
    let rows = rows.map(|(status, is_shown, name, about)| {
        let sign = sign(*status, *is_shown);
        let sample = canvas(Sample {
            tokens,
            sign,
            has_cap: *status != SeatStatus::Missing && *is_shown,
        });
        let ink = sign.map_or(tokens.ok, |sign| sign.ink);
        let words = column![
            label(*name, SANS_SEMIBOLD, XS, ink),
            text(*about).font(SANS).size(XS).color(tokens.muted),
        ];
        row![sample.width(26).height(26), words.spacing(1)]
            .spacing(10)
            .into()
    });
    let rows = Column::with_children(rows).spacing(10);
    let title = section_header(tokens, "What the Lines Mean", None);
    Some(column![title, rows].spacing(8).into())
}
