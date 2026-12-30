//! What a keyset gives to others: how many caps of each kind it has, and files for other programs.

use fusio_studio::export::{Counts, Exported};
use iced::widget::{
    Column, Row, button, column, container, responsive, row, scrollable, space, text,
};
use iced::{Element, Length, Size, alignment};

use super::render::bytes_for_people;
use crate::app::{Message as AppMessage, Studio};
use crate::components::{
    Tone, badge_mono, card, dialog, dialog_head, ghost, hairline, label, note, room, secondary,
    section_header, thin_scrollbar,
};
use crate::render::{Export, Message, Target};
use crate::theme::{
    MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, Tokens, XL, XS,
};

/// So many kits have a column of their own in the table.
const COLUMNS: usize = 6;

/// How wide it is at the most, and how high what is in it.
const WIDEST: f32 = 1000.0;
const HIGHEST: f32 = 552.0;
/// In a window that is narrower, the files are below what there is to make.
const NARROW: f32 = 900.0;

pub fn view(studio: &Studio) -> Option<Element<'_, AppMessage>> {
    let export = Some(&studio.render.export).filter(|export| export.is_open)?;
    let page = responsive(move |window| open(studio, export, room(window, WIDEST)));
    Some(page.into())
}

fn open<'a>(studio: &'a Studio, export: &'a Export, room: Size) -> Element<'a, AppMessage> {
    let tokens = studio.tokens;
    let (counts, targets) = (counts(tokens, &export.counts), targets(studio, export));
    let scrolls = |content| {
        let content = container(content).padding(iced::padding::right(10));
        thin_scrollbar(tokens, scrollable(content).width(Length::Fill))
    };
    let content: Element<_> = if room.width < NARROW {
        scrolls(column![counts, targets].spacing(22).into())
    } else {
        // Each side scrolls by itself, so that neither takes the other out of sight.
        let sides = row![
            container(scrolls(counts)).width(Length::FillPortion(11)),
            container(scrolls(targets)).width(Length::FillPortion(10)),
        ];
        sides.spacing(12).into()
    };
    let close = AppMessage::InRender(Message::CloseExport);
    let head = dialog_head(
        tokens,
        "Export",
        "What there is to make, and files for other programs.",
        badge_mono(tokens, Tone::Brand, "fusio export"),
    );
    let footer = row![
        space::horizontal(),
        secondary(tokens, "Close", close.clone())
    ];
    let content = container(content).padding(20);
    dialog(
        tokens,
        room.width,
        head,
        content.max_height(room.height.min(HIGHEST)).into(),
        footer.into(),
        close,
    )
}

fn counts<'a>(tokens: &'static Tokens, counts: &'a Counts) -> Element<'a, AppMessage> {
    let number = |count: usize, what: &'a str| {
        let content = column![
            label(count.to_string(), SANS_SEMIBOLD, XL * 0.8, tokens.ink),
            label(what, SANS, XS, tokens.muted),
        ];
        let content = container(content.spacing(2))
            .padding([10, 12])
            .width(Length::Fill);
        content.style(|_| card(tokens.canvas, tokens.divider))
    };
    let numbers = row![
        number(counts.keys, "Caps"),
        number(counts.caps.len(), "Different caps"),
        number(counts.legends, "Different legends"),
        number(counts.plastics.len(), "Plastics"),
    ];
    let cell = |words: String, ink| {
        let cell = container(label(words, MONO, MONO_SMALL, ink));
        cell.width(Length::Fill)
            .align_x(alignment::Horizontal::Right)
            .clip(true)
    };
    let line = |first: String, cells: Vec<String>, ink| {
        let first = container(label(first, MONO, MONO_SMALL, ink));
        let cells = cells.into_iter().map(|words| cell(words, ink).into());
        let row = row![
            first.width(160).clip(true),
            Row::with_children(cells.collect::<Vec<_>>()).spacing(4),
        ];
        container(row.spacing(6)).padding([6, 12])
    };
    // With many kits only the sum is of use, and there is no room for more.
    let has_columns = counts.kits.len() <= COLUMNS;
    let named = |own: &[String]| {
        let own = own.iter().filter(|_| has_columns).cloned();
        own.chain(["All".to_owned()]).collect::<Vec<_>>()
    };
    let head = line("Cap".to_owned(), named(&counts.kits), tokens.subtle);
    let rows = counts.caps.iter().map(|(cap, kits)| {
        let some = |count: &usize| {
            if *count == 0 {
                "·".to_owned()
            } else {
                count.to_string()
            }
        };
        let own: Vec<String> = kits.iter().map(some).collect();
        let mut cells = named(&own);
        if let Some(all) = cells.last_mut() {
            *all = kits.iter().sum::<usize>().to_string();
        }
        // They are all of one profile, which the bar at the top has.
        let cap = cap.to_string();
        let cap = cap.split_once(' ').map_or(&*cap, |(_, cap)| cap).to_owned();
        line(cap, cells, tokens.ink).into()
    });
    let rows = Column::with_children(rows.collect::<Vec<_>>());
    let table = column![
        head,
        hairline(tokens),
        container(thin_scrollbar(tokens, scrollable(rows))).max_height(300),
    ];
    let table = container(table).style(|_| card(tokens.canvas, tokens.divider));
    let plastics = counts.plastics.iter().map(|plastic| {
        let mut words = plastic.name.clone();
        if let Some(swatch) = &plastic.swatch {
            words = format!("{swatch} · {words}");
        }
        if plastic.is_metallic {
            words = format!("{words} · metallic");
        }
        badge_mono(tokens, Tone::Neutral, words)
    });
    let plastics = Row::with_children(plastics.collect::<Vec<_>>()).spacing(6);
    column![
        section_header(tokens, "What there is to make", None),
        numbers.spacing(8),
        table,
        plastics.wrap(),
    ]
    .spacing(12)
    .into()
}

fn targets<'a>(studio: &'a Studio, export: &'a Export) -> Element<'a, AppMessage> {
    let tokens = studio.tokens;
    let live = |target: Target, name: &'a str, about: &'a str| {
        let is_at_work = export.at_work == Some(target);
        let done = export.done.iter().find(|(done, _)| *done == target);
        let result = done.map(|(_, done)| match done {
            Ok(exported) => said(tokens, exported),
            Err(why) => note(why, tokens.error, tokens.error_soft),
        });
        let press = AppMessage::InRender(Message::Export(target));
        let action: Element<_> = if is_at_work {
            label("Writing…", SANS_MEDIUM, SM, tokens.muted).into()
        } else if studio.render.can_write(target) {
            secondary(tokens, "Export", press)
        } else {
            ghost(tokens, "Export", None)
        };
        target_card(tokens, name, about, action, result)
    };
    let cards = column![
        live(
            Target::Renderer,
            "For another renderer",
            "manifest.json with colours, materials and cameras, caps.glb, legends.png, and each keyboard as .glb",
        ),
        live(
            Target::Previews,
            "Flat pictures",
            "Every kit and keyboard as SVG and PNG, without Blender",
        ),
        live(
            Target::Web,
            "Kit sheets for the web",
            "The final renders with their labels, as WebP and AVIF",
        ),
    ];
    column![section_header(tokens, "Files", None), cards.spacing(8),]
        .spacing(12)
        .into()
}

fn target_card<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    about: &'a str,
    action: Element<'a, AppMessage>,
    result: Option<Element<'a, AppMessage>>,
) -> Element<'a, AppMessage> {
    let copy = column![
        label(name, SANS_SEMIBOLD, SM + 1.0, tokens.ink),
        text(about).font(SANS).size(XS).color(tokens.muted),
    ];
    let line = row![copy.spacing(3).width(Length::Fill), action];
    let line = line.spacing(12).align_y(alignment::Vertical::Center);
    let content = container(column![line, result].spacing(8)).padding([11, 13]);
    let content = content.width(Length::Fill);
    content
        .style(|_| card(tokens.elevated, tokens.divider))
        .into()
}

/// What was written, and where. A click shows the folder.
fn said<'a>(tokens: &'static Tokens, exported: &'a Exported) -> Element<'a, AppMessage> {
    let folder = exported.folder.file_name().unwrap_or_default().display();
    let words = format!(
        "{} files in {folder}/ · {}",
        exported.files,
        bytes_for_people(exported.bytes)
    );
    let words = row![
        label(words, MONO, MONO_SMALL, tokens.ok),
        space::horizontal(),
        label("Show", SANS_MEDIUM, XS, tokens.brand),
    ];
    button(words)
        .padding([4, 0])
        .width(Length::Fill)
        .on_press(AppMessage::InRender(Message::Show(exported.folder.clone())))
        .style(|_, _| button::Style {
            border: crate::theme::line(iced::Color::TRANSPARENT, MEDIUM),
            ..button::Style::default()
        })
        .into()
}
