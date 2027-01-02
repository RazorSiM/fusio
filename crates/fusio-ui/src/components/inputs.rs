//! What values are shown and changed in.

use std::cell::Cell;
use std::fmt;

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Shell, overlay};
use iced::keyboard::{self, key::Named};
use iced::widget::{
    Row, button, column, container, overlay::menu, pick_list, row, space, stack, text, text_input,
};
use iced::{
    Color, Element, Event, Length, Padding, Rectangle, Shadow, Size, Vector, alignment, mouse,
};

use super::{input_style, label};
use crate::app::{Message, Studio};
use crate::theme::{BASE, FULL, MONO, SANS, SANS_MEDIUM, SMALL, Tokens, XS, line};
use crate::typing::Field;

/// How many choices show at once before the list scrolls.
const MOST: usize = 12;

/// Something to choose from a list, with what it is called there.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice<T> {
    pub value: T,
    pub name: String,
}

impl<T> Choice<T> {
    pub fn new(value: T, name: impl Into<String>) -> Self {
        Self {
            value,
            name: name.into(),
        }
    }
}

impl<T> fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// A field with its name over it.
pub fn named<'a, M: 'a>(
    tokens: &'static Tokens,
    name: &'a str,
    field: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    column![label(name, SANS_MEDIUM, XS, tokens.muted), field.into()]
        .spacing(4)
        .into()
}

/// A field to type into, and what its value is counted in.
pub fn field<'a>(
    studio: &'a Studio,
    name: &'a str,
    of: Field,
    value: impl Into<String>,
    unit: &'a str,
) -> Element<'a, Message> {
    named(studio.tokens, name, entry(studio, of, value, unit))
}

/// What is typed into, without a name.
pub fn entry<'a>(
    studio: &'a Studio,
    of: Field,
    value: impl Into<String>,
    unit: &'a str,
) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let typing = studio.typing.as_ref().filter(|typing| typing.field == of);
    let is_good = typing.is_none_or(|typing| typing.is_good);
    let value = typing.map_or_else(|| value.into(), |typing| typing.text.clone());
    let input = text_input("", &value)
        .on_input(move |text| Message::Type(of, text))
        .on_submit(Message::Submit)
        .font(SANS)
        .size(BASE)
        .padding(beside_unit(unit))
        .style(move |_, status| input_style(tokens, status, is_good));
    if unit.is_empty() {
        return input.into();
    }
    let unit = container(label(unit, MONO, XS, tokens.subtle))
        .align_right(Length::Fill)
        .center_y(30)
        .padding([0, 9]);
    stack![input, unit].into()
}

/// How much of a field is free round what is typed, so that it does not run into its unit.
pub fn beside_unit(unit: &str) -> Padding {
    let all = iced::padding::horizontal(9).vertical(6);
    match unit.chars().count() {
        0 => all,
        // Every character of this face is 0.6 of its size wide.
        letters => all.right(9.0 + letters as f32 * XS * 0.6 + 6.0),
    }
}

/// Something to type that is no value of the project. `is_good`: whether it can be what it is for.
pub fn plain_entry<'a>(
    tokens: &'static Tokens,
    hint: &'a str,
    value: &str,
    is_good: bool,
    typed: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    text_input(hint, value)
        .on_input(typed)
        .font(SANS)
        .size(BASE)
        .padding(iced::padding::horizontal(9).vertical(6))
        .style(move |_, status| input_style(tokens, status, is_good))
        .into()
}

/// A value that is one of a few. Without a chosen one, the keys do not have the same.
pub fn select<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    name: &'a str,
    choices: Vec<Choice<T>>,
    chosen: Option<&T>,
    choose: impl Fn(T) -> M + 'a,
) -> Element<'a, M> {
    named(tokens, name, list(tokens, choices, chosen, choose))
}

/// The same without a name.
pub fn list<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    choices: Vec<Choice<T>>,
    chosen: Option<&T>,
    choose: impl Fn(T) -> M + 'a,
) -> Element<'a, M> {
    list_or(tokens, "Several", choices, chosen, choose)
}

/// The same with other words as long as nothing is chosen.
pub fn list_or<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    otherwise: &'a str,
    choices: Vec<Choice<T>>,
    chosen: Option<&T>,
    choose: impl Fn(T) -> M + 'a,
) -> Element<'a, M> {
    let chosen = chosen.map(|chosen| {
        let known = choices.iter().find(|choice| choice.value == *chosen);
        known
            .cloned()
            .unwrap_or_else(|| Choice::new(chosen.clone(), "?"))
    });
    let arrow = pick_list::Icon {
        font: MONO,
        code_point: '⌄',
        size: Some(XS.into()),
        line_height: text::LineHeight::default(),
        shaping: text::Shaping::Basic,
    };
    // As long as it is short, all of it shows.
    let height = if choices.len() > MOST {
        Length::Fixed(320.0)
    } else {
        Length::Shrink
    };
    let inner: Element<'a, M> = pick_list(choices, chosen, move |choice| choose(choice.value))
        .placeholder(otherwise)
        .menu_height(height)
        .handle(pick_list::Handle::Static(arrow))
        .font(SANS)
        .text_size(BASE)
        .width(Length::Fill)
        .padding(iced::padding::horizontal(9).vertical(6))
        .style(move |_, status| pick_list::Style {
            text_color: tokens.ink,
            placeholder_color: tokens.subtle,
            handle_color: tokens.subtle,
            background: tokens.elevated.into(),
            border: match status {
                pick_list::Status::Active => line(tokens.border, SMALL),
                _ => line(tokens.brand, SMALL),
            },
        })
        .menu_style(move |_| menu::Style {
            background: tokens.elevated.into(),
            border: line(tokens.border, SMALL),
            text_color: tokens.ink,
            selected_text_color: tokens.brand,
            selected_background: tokens.hover.into(),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.4),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            },
        })
        .into();
    Element::new(EscapablePickList { inner })
}

thread_local! {
    /// Set when an open [`EscapablePickList`] closes itself on Escape, so modal Escape handlers
    /// ignore that same key press without blocking 1-Escape modal cancel on focused text inputs.
    static ESCAPE_CLOSED_LIST: Cell<bool> = const { Cell::new(false) };
}

/// Return whether an open pick list closed on the current Escape key, clearing the flag.
pub fn take_escape_closed_list() -> bool {
    ESCAPE_CLOSED_LIST.with(|flag| flag.replace(false))
}

#[cfg(test)]
pub fn set_escape_closed_list_for_test() {
    ESCAPE_CLOSED_LIST.with(|flag| flag.set(true));
}

/// A pick list that closes on Escape and captures that key so outer dialogs stay open.
struct EscapablePickList<'a, M> {
    inner: Element<'a, M>,
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for EscapablePickList<'_, M> {
    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.inner.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.inner)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.inner));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.inner
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.inner.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Escape),
                ..
            })
        ) {
            if !shell.is_event_captured() {
                let close = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
                self.inner.as_widget_mut().update(
                    &mut tree.children[0],
                    &close,
                    layout,
                    mouse::Cursor::Unavailable,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                );
                if shell.is_event_captured() {
                    ESCAPE_CLOSED_LIST.with(|flag| flag.set(true));
                    shell.request_redraw();
                }
            }
            return;
        }
        self.inner.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.inner.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.inner
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.inner.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// Something that is on or off.
pub fn toggle_row<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    name: &'a str,
    hint: impl text::IntoFragment<'a>,
    is_on: bool,
    turn: impl Into<Option<M>>,
) -> Element<'a, M> {
    let turn = turn.into();
    let ink = if turn.is_some() {
        tokens.ink
    } else {
        tokens.subtle
    };
    let (track, thumb) = if is_on {
        (tokens.brand_fill, tokens.on_fill)
    } else {
        (tokens.border, tokens.ink)
    };
    let filled = |colour: Color| {
        move |_: &iced::Theme| container::Style {
            background: Some(colour.into()),
            border: line(colour, FULL),
            ..container::Style::default()
        }
    };
    let thumb = container(space().width(14).height(14)).style(filled(thumb));
    let side = if is_on {
        alignment::Horizontal::Right
    } else {
        alignment::Horizontal::Left
    };
    let switch = container(thumb).width(32).height(18).padding(2);
    let copy = column![
        label(name, SANS_MEDIUM, BASE, ink),
        label(hint, SANS, XS, tokens.subtle),
    ];
    // A name in the hint can be of any length. The words give way, and the switch stays whole.
    let content = row![
        container(copy.spacing(1)).width(Length::Fill).clip(true),
        switch.align_x(side).style(filled(track)),
    ];
    let content = content.spacing(8);
    button(content.align_y(alignment::Vertical::Center))
        .padding([4, 0])
        .on_press_maybe(turn)
        .style(|_, _| button::Style::default())
        .into()
}

/// A few choices beside each other. Without a message, one only shows what is so.
pub fn segments<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    choices: impl IntoIterator<Item = (&'a str, bool, Option<M>)>,
    width: Length,
) -> Element<'a, M> {
    let choices = choices.into_iter().map(|(name, is_on, press)| {
        let ink = if is_on { tokens.ink } else { tokens.muted };
        let name = container(label(name, SANS_MEDIUM, XS, ink)).center_x(width);
        let choice = button(name)
            .padding([4, 10])
            .width(width)
            .on_press_maybe(press);
        let choice = choice.style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            let ground = if is_on {
                Some(tokens.elevated)
            } else {
                hovered.then_some(tokens.hover)
            };
            button::Style {
                background: ground.map(Into::into),
                border: line(
                    if is_on {
                        tokens.border
                    } else {
                        Color::TRANSPARENT
                    },
                    4.0,
                ),
                ..button::Style::default()
            }
        });
        choice.into()
    });
    container(Row::with_children(choices).spacing(2))
        .padding(2)
        .style(|_| container::Style {
            background: Some(tokens.chrome.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}
