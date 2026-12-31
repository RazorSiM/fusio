//! The colourways beside each other, to choose one: every attempt with its picture, and what is
//! different about the one that is worked on.

use fusio_core::kit::keyset::DEFAULT_COLOURWAY;
use fusio_studio::colourways::differences;
use fusio_studio::edit::Edit;
use iced::widget::{
    Column, Row, button, canvas, column, container, responsive, row, scrollable, space, text,
};
use iced::{Element, Length, Size, alignment, border};

use crate::app::{Message, Studio};
use crate::attempts::{Attempt, Compared, GAP, Grid, TITLE};
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Tone, badge, badge_mono, colour_change, colour_strip, field, hairline, label, primary,
    section_header, segments, thin_scrollbar, wide_ghost, wide_primary,
};
use crate::icons::colour;
use crate::theme::{BASE, MD, MEDIUM, SANS, SANS_MEDIUM, SANS_SEMIBOLD, Tokens, XS, line};
use crate::typing::Field;

/// What every picture shows. Nothing to choose if there is no keyboard.
pub fn bar(studio: &Studio) -> Option<Element<'_, Message>> {
    let tokens = studio.tokens;
    if studio.keyset.placements.is_empty() {
        return None;
    }
    let show = |name, of, can: bool| {
        let press = can.then_some(Message::Compare(of));
        (name, studio.compared == of, press)
    };
    // One whose layout has problems cannot be drawn.
    let board = studio.compiled.boards.get(studio.placement);
    let has_board = board.is_some_and(|board| board.layout.is_some());
    let choices = [
        show("Keyboard", Compared::Keyboard, has_board),
        show("Kit Sheet", Compared::Sheet, true),
    ];
    let bar = row![
        label("Each shows", SANS_MEDIUM, XS, tokens.muted),
        segments(tokens, choices, Length::Shrink),
    ];
    Some(bar.spacing(10).align_y(alignment::Vertical::Center).into())
}

/// What scrolls if there are many.
pub const ATTEMPTS: &str = "attempts";

pub fn view(studio: &Studio) -> Element<'_, Message> {
    responsive(move |area| tiles(studio, area)).into()
}

fn tiles(studio: &Studio, area: Size) -> Element<'_, Message> {
    let all = &studio.attempts.all;
    if let [only] = &all[..] {
        let content = column![
            container(tile(studio, only, 1)).height(Length::FillPortion(19)),
            container(invitation(studio.tokens)).height(Length::FillPortion(10)),
        ];
        return content.spacing(GAP).padding(GAP).into();
    }
    // Kit sheets are about as wide as this, until one is drawn.
    let across = studio.attempts.size_mm().map_or(1.6, |[w, h]| w / h);
    let grid = Grid::of(all.len(), area, across as f32);
    let tile = |own| tile(studio, own, grid.columns);
    let rows = all.chunks(grid.columns).map(|tiles| {
        let free = (tiles.len()..grid.columns).map(|_| space().width(Length::Fill).into());
        let tiles = tiles
            .iter()
            .map(|own| container(tile(own)).width(Length::Fill).into());
        let row = Row::with_children(tiles.chain(free)).spacing(GAP);
        row.height(grid.height.map_or(Length::Fill, Length::Fixed))
            .into()
    });
    let rows = Column::with_children(rows).spacing(GAP).padding(GAP);
    if grid.height.is_some() {
        let rows = scrollable(rows).id(ATTEMPTS).height(Length::Fill);
        return thin_scrollbar(studio.tokens, rows);
    }
    rows.into()
}

fn tile<'a>(studio: &'a Studio, own: &'a Attempt, columns: usize) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let is_chosen = own.name == studio.colourway;
    let in_use = own.name == DEFAULT_COLOURWAY;
    let palette = own.keyset.palette.iter().map(|(_, colour)| colour.hex);
    let title = row![
        label(&own.name, SANS_SEMIBOLD, BASE, tokens.ink),
        in_use.then(|| badge(tokens, Tone::Ok, "In Use")),
        space::horizontal(),
        colour_strip(tokens, palette),
    ];
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    let title = container(title).center_y(TITLE).padding([0, 12]).clip(true);
    let picture = canvas(PictureCanvas {
        picture: own.picture.as_deref(),
        scale: studio.scale,
        sized: move |size| Message::AttemptSized(size, columns),
    });
    let picture = picture.width(Length::Fill).height(Length::Fill);
    let backdrop = colour(own.keyset.backdrop.hex);
    let picture = container(picture)
        .padding(6)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: border::rounded(border::bottom(MEDIUM - 2.0)),
            ..container::Style::default()
        });
    button(column![title, picture])
        // As wide as the line round the chosen one, so that nothing moves when another is chosen.
        .padding(2)
        .height(Length::Fill)
        .on_press(Message::ShowColourway(own.name.clone()))
        .style(move |_, status| {
            let edge = match status {
                _ if is_chosen => tokens.brand,
                button::Status::Hovered => tokens.border,
                _ => tokens.divider,
            };
            let mut edge = line(edge, MEDIUM);
            edge.width = if is_chosen { 2.0 } else { 1.0 };
            button::Style {
                background: Some(tokens.surface.into()),
                border: edge,
                ..button::Style::default()
            }
        })
        .into()
}

/// What is beside the keyset's own colours as long as there are no others.
fn invitation<'a>(tokens: &'static Tokens) -> Element<'a, Message> {
    let about = text(
        "You get a copy of these colours to play with. Your keyset stays as it is until you choose \
         a copy.",
    );
    let about = about.font(SANS).size(BASE).color(tokens.muted).center();
    let content = column![
        label("Try other colours", SANS_SEMIBOLD, MD, tokens.ink),
        container(about).max_width(380),
        space().height(2),
        primary(tokens, "Try Another", "", Some(Message::TryAnother)),
    ];
    let content = content.spacing(8).align_x(alignment::Horizontal::Center);
    container(content)
        .center(Length::Fill)
        .style(|_| container::Style {
            border: line(tokens.border, MEDIUM),
            ..container::Style::default()
        })
        .into()
}

// ------------------------------------------------------------------------------- the inspector

/// The colourway that is worked on.
pub fn inspector(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let name = &studio.colourway;
    let in_use = name == DEFAULT_COLOURWAY;
    let state = if in_use {
        badge(tokens, Tone::Ok, "In Use")
    } else {
        badge_mono(tokens, Tone::Neutral, "An Attempt")
    };
    let title = container(label(name, SANS_SEMIBOLD, MD, tokens.ink));
    let title = row![title.width(Length::Fill).clip(true), state];
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    let title = column![title, hairline(tokens)].spacing(12);
    let says = |words| text(words).font(SANS).size(BASE).color(tokens.muted);
    if in_use {
        let about = "These are the colours of the keyset. Exports and renders have them.";
        return column![title, says(about)].spacing(16).into();
    }
    let keyset = studio.project.now().keyset.as_deref();
    let changes = keyset.map(|keyset| differences(keyset, name));
    let changes = changes.unwrap_or_default();
    let count = changes.len();
    let none = (count == 0).then(|| {
        says("Nothing yet. Change a colour on the left: it changes here and nowhere else.")
    });
    let changes = changes.into_iter().map(|it| {
        let on_revert = it.revert.clone().map(Message::Edit);
        colour_change(tokens, it, on_revert)
    });
    let changes = column![
        section_header(tokens, "What Differs", Some(count)),
        none,
        Column::with_children(changes),
    ];
    column![
        title,
        field(studio, "Name", Field::ColourwayName, name, ""),
        changes.spacing(4),
    ]
    .spacing(16)
    .into()
}

/// What can be done with it, below all that.
pub fn deeds(studio: &Studio) -> Option<Element<'_, Message>> {
    let tokens = studio.tokens;
    let name = &studio.colourway;
    if name == DEFAULT_COLOURWAY {
        return None;
    }
    let about = "Makes these the colours of the keyset, for exports and renders too. The colours it \
                 has now stay here as an attempt.";
    let about = text(about).font(SANS).size(XS).color(tokens.muted);
    let deeds = column![
        wide_primary(
            tokens,
            "Use This One",
            Message::Edit(Edit::UseColourway(name.clone()))
        ),
        about,
        wide_ghost(
            tokens,
            "Delete This Attempt",
            Message::Edit(Edit::DeleteColourway(name.clone()))
        ),
    ];
    Some(deeds.spacing(10).into())
}
