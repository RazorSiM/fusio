//! `Ctrl+K` command palette modal overlay.

use iced::widget::{
    Column, Row, button, column, container, opaque, row, scrollable, space, text_input,
};
use iced::{Color, Element, Length, Shadow, Vector, alignment};

use crate::app::{Message, Studio};
use crate::components::{Tone, badge, hairline, input_style, label, thin_scrollbar};
use crate::palette::{LIST_ID, PaletteGroup, PaletteItem, SEARCH_ID, items_for};
use crate::theme::{
    BASE, MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SM, SMALL, Tokens, XS, line,
};

const WIDTH: f32 = 640.0;

pub fn view(studio: &Studio) -> Option<Element<'_, Message>> {
    if !studio.palette.open {
        return None;
    }
    let tokens = studio.tokens;
    let items = items_for(studio, &studio.palette.query);
    let cursor = studio.palette.cursor.min(items.len().saturating_sub(1));

    let search = text_input(
        "Search actions, scripts, colours, keyboards, docs…",
        &studio.palette.query,
    )
    .id(SEARCH_ID)
    .on_input(Message::PaletteQuery)
    .font(SANS)
    .size(BASE + 1.0)
    .padding([10, 12])
    .style(move |_, status| input_style(tokens, status, true));

    let sel_badge = (!studio.selected.is_empty()).then(|| {
        let n = studio.selected.len();
        badge(
            tokens,
            Tone::Brand,
            format!("{n} cap{} selected", if n == 1 { "" } else { "s" }),
        )
    });
    let top = row![container(search).width(Length::Fill), sel_badge]
        .spacing(10)
        .align_y(alignment::Vertical::Center);

    let list_body: Element<'_, Message> = if items.is_empty() {
        container(label(
            "No matching action, place, or topic.",
            SANS,
            SM,
            tokens.muted,
        ))
        .padding([18, 14])
        .into()
    } else {
        grouped_list(tokens, &items, cursor)
    };
    let list_scroll = container(thin_scrollbar(
        tokens,
        scrollable(container(list_body).padding([6, 8]))
            .id(LIST_ID)
            .height(Length::Shrink),
    ))
    .max_height(380.0);

    let box_card = container(column![
        container(top).padding([10, 12]),
        hairline(tokens),
        list_scroll,
        hairline(tokens),
        palette_footer(tokens),
    ])
    .width(WIDTH)
    .style(move |_| container::Style {
        background: Some(tokens.surface.into()),
        border: line(tokens.border, MEDIUM),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.5),
            offset: Vector::new(0.0, 16.0),
            blur_radius: 40.0,
        },
        ..container::Style::default()
    });

    let backdrop = button(space().width(Length::Fill).height(Length::Fill))
        .padding(0)
        .on_press(Message::ClosePalette)
        .style(|_, _| button::Style {
            background: Some(Color::BLACK.scale_alpha(0.45).into()),
            ..button::Style::default()
        });

    let centered = container(opaque(box_card))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(alignment::Horizontal::Center)
        .padding(iced::padding::top(88));

    Some(crate::components::modal_barrier(opaque(
        iced::widget::stack![backdrop, centered],
    )))
}

fn palette_footer<'a>(tokens: &'static Tokens) -> Element<'a, Message> {
    let suggestions = ["case colour", "add alice", "export pictures", "hangul"];
    let chips = suggestions.into_iter().map(|word| {
        button(label(word, SANS_MEDIUM, XS, tokens.muted))
            .padding([3, 7])
            .on_press(Message::PaletteChip(word.to_owned()))
            .style(move |_, status| {
                let hot = status == button::Status::Hovered;
                button::Style {
                    background: Some(if hot { tokens.hover } else { tokens.elevated }.into()),
                    border: line(tokens.divider, SMALL),
                    text_color: tokens.ink,
                    ..button::Style::default()
                }
            })
            .into()
    });
    container(
        row![
            label("Also try", SANS, XS, tokens.subtle),
            Row::with_children(chips).spacing(6),
            space::horizontal(),
            label(
                "↑↓ move · Enter run · Esc close",
                MONO,
                MONO_SMALL,
                tokens.subtle
            ),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center),
    )
    .padding([8, 12])
    .into()
}

fn grouped_list<'a>(
    tokens: &'static Tokens,
    items: &[PaletteItem],
    cursor: usize,
) -> Element<'a, Message> {
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    let mut current_group: Option<PaletteGroup> = None;
    for (idx, item) in items.iter().enumerate() {
        if current_group != Some(item.group) {
            current_group = Some(item.group);
            rows.push(
                container(label(item.group.title(), SANS_MEDIUM, XS, tokens.subtle))
                    .padding(iced::padding::horizontal(10).top(8).bottom(3))
                    .into(),
            );
        }
        let is_selected = idx == cursor;
        let meta = if is_selected {
            "Enter".to_owned()
        } else {
            item.meta.clone()
        };
        let content = row![
            container(label(item.title.clone(), SANS_MEDIUM, SM, tokens.ink))
                .width(Length::Fill)
                .clip(true),
            label(
                meta,
                MONO,
                MONO_SMALL,
                if is_selected {
                    tokens.brand
                } else {
                    tokens.subtle
                }
            ),
        ]
        .spacing(10)
        .align_y(alignment::Vertical::Center);
        let btn = button(content)
            .width(Length::Fill)
            .padding([8, 10])
            .on_press(Message::PaletteRun(idx))
            .style(move |_, status| {
                let hot = status == button::Status::Hovered;
                let ground = if is_selected {
                    Some(tokens.brand_soft.into())
                } else if hot {
                    Some(tokens.hover.into())
                } else {
                    None
                };
                button::Style {
                    background: ground,
                    border: if is_selected {
                        line(tokens.brand_line, SMALL)
                    } else {
                        iced::Border::default()
                    },
                    text_color: tokens.ink,
                    ..button::Style::default()
                }
            });
        rows.push(btn.into());
    }
    Column::with_children(rows).spacing(2).into()
}
