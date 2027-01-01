use fusio_core::kit::kit::Kit;
use iced::widget::{button, container, mouse_area, row, space, tooltip};
use iced::{Color, Element, Length, alignment};

use super::{Tone, badge_mono, card, label, list_row, sign};
use crate::theme::{BASE, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SMALL, Tokens, XS, line};

/// Optional drag/move/reorder affordances for a kit row in the left sidebar.
pub struct KitRowArgs<'a, M> {
    pub kit: &'a Kit,
    pub is_chosen: bool,
    pub is_hidden: bool,
    /// Number of selected caps that can be moved into this kit (`> 0` turns the row into a drop target).
    pub drop_count: usize,
    /// Whether the pointer is currently hovering this row as a drop target.
    pub is_drop_hovered: bool,
    /// Number of selected caps currently belonging to this kit (shows `101 → 95` live preview).
    pub leaving_count: usize,
    pub press: M,
    pub turn: M,
    pub move_up: Option<M>,
    pub move_down: Option<M>,
    pub on_enter_drop: Option<M>,
    pub on_exit_drop: Option<M>,
}

/// A kit: whether it is on the sheet, its name, how many keys it has, reorder arrows, and drop
/// target state when caps are selected.
pub fn kit_list_row<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    args: KitRowArgs<'a, M>,
) -> Element<'a, M> {
    let KitRowArgs {
        kit,
        is_chosen,
        is_hidden,
        drop_count,
        is_drop_hovered,
        leaving_count,
        press,
        turn,
        move_up,
        move_down,
        on_enter_drop,
        on_exit_drop,
    } = args;
    let (dot, ink, words) = if is_hidden {
        (tokens.border, tokens.subtle, "Show it on the sheet")
    } else {
        (tokens.brand, tokens.ink, "Hide it on the sheet")
    };
    let square = container(space().width(8).height(8)).style(move |_| container::Style {
        background: Some(dot.into()),
        border: line(dot, 2.0),
        ..container::Style::default()
    });
    let dot = button(container(square).center(18))
        .padding(0)
        .on_press(turn)
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: hovered.then(|| tokens.hover.into()),
                border: line(Color::TRANSPARENT, 4.0),
                ..button::Style::default()
            }
        });
    let words = container(label(words, SANS, XS, tokens.muted))
        .padding([5, 8])
        .style(|_| card(tokens.elevated, tokens.border));
    let dot = tooltip(dot, words, tooltip::Position::Top).gap(4);
    // One whose file cannot be read has none.
    let name = if kit.name.is_empty() {
        &kit.id
    } else {
        &kit.name
    };
    let trailing = kit_row_trailing(tokens, kit, drop_count, leaving_count, move_up, move_down);
    let content = row![
        dot,
        container(label(name, SANS_MEDIUM, BASE, ink))
            .width(Length::Fill)
            .clip(true),
        trailing,
    ];
    let content = content.spacing(4).align_y(alignment::Vertical::Center);
    let padding = iced::padding::horizontal(8).vertical(6).left(4);

    let row_el: Element<'a, M> = if drop_count > 0 {
        button(content)
            .padding(padding)
            .width(Length::Fill)
            .on_press(press)
            .style(move |_, status| {
                let hot = is_drop_hovered || status == button::Status::Hovered;
                let ground = if hot {
                    tokens.brand_soft
                } else {
                    tokens.elevated
                };
                let edge = if hot { tokens.brand } else { tokens.brand_line };
                button::Style {
                    background: Some(ground.into()),
                    border: line(edge, SMALL),
                    text_color: tokens.ink,
                    ..button::Style::default()
                }
            })
            .into()
    } else {
        list_row(tokens, content, padding, is_chosen, press)
    };

    if let (Some(enter), Some(exit)) = (on_enter_drop, on_exit_drop) {
        mouse_area(row_el).on_enter(enter).on_exit(exit).into()
    } else {
        row_el
    }
}

fn kit_row_trailing<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    kit: &'a Kit,
    drop_count: usize,
    leaving_count: usize,
    move_up: Option<M>,
    move_down: Option<M>,
) -> Element<'a, M> {
    if drop_count > 0 {
        return badge_mono(tokens, Tone::Brand, format!("Drop +{drop_count}"));
    }
    let count_text = if leaving_count > 0 {
        format!(
            "{} → {}",
            kit.keys.len(),
            kit.keys.len().saturating_sub(leaving_count)
        )
    } else {
        format!("{} keys", kit.keys.len())
    };
    let count_ink = if leaving_count > 0 {
        tokens.brand
    } else {
        tokens.subtle
    };
    let mut r = row![label(count_text, MONO, MONO_SMALL, count_ink)]
        .spacing(2)
        .align_y(alignment::Vertical::Center);
    if move_up.is_some() || move_down.is_some() {
        r = r.push(sign(tokens, "↑", move_up));
        r = r.push(sign(tokens, "↓", move_down));
    }
    r.into()
}
