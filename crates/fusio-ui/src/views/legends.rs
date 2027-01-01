//! Legends and art: fonts, scripts, custom legends and novelties.

mod custom;
mod novelties;
mod placing;
mod rules;
mod typography;

#[cfg(test)]
pub use custom::icon_names;

use iced::widget::{column, container, responsive, row, scrollable, space, text};
use iced::{Element, Length, alignment};

use super::inspector::footer;
use super::project::{side, vertical};
use crate::app::{Message, Studio};
use crate::components::{ghost, hairline, label, secondary, segments, thin_scrollbar};
use crate::legends::{self, Chosen, Screen};
use crate::theme::{MD, MONO, SANS, SANS_SEMIBOLD, Tokens, XS};

/// How wide the columns at the sides are.
const LEFT: f32 = 280.0;
const RIGHT: f32 = 306.0;

/// How much of a column its content has.
const EDGE: f32 = 14.0;

fn tell(message: legends::Message) -> Message {
    Message::InLegends(message)
}

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let (left, right) = match studio.legends.screen {
        Screen::Typography => (typography::lists(studio), rules::view(studio)),
        Screen::Custom => (custom::lists(studio), custom::inspector(studio)),
        Screen::Novelties => (novelties::lists(studio), placing::view(studio)),
    };
    let middle = responsive(move |area| {
        let body = match studio.legends.screen {
            Screen::Typography => typography::pictures(studio),
            Screen::Custom => custom::stage(studio),
            Screen::Novelties => novelties::on_cap(studio),
        };
        column![bar(studio, area.width), hairline(tokens), body].into()
    });
    let middle = container(middle).width(Length::Fill).height(Length::Fill);
    row![
        side(tokens, left, LEFT),
        vertical(tokens),
        middle.style(|_| tokens.canvas.into()),
        vertical(tokens),
        side(tokens, right, RIGHT),
    ]
    .into()
}

fn bar(studio: &Studio, width: f32) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let show = |name, screen| {
        let press = tell(legends::Message::Show(screen));
        (name, studio.legends.screen == screen, Some(press))
    };
    let screens = [
        show("Typography & Scripts", Screen::Typography),
        show("Custom Legends", Screen::Custom),
        show("Novelty SVG Studio (3-Ink)", Screen::Novelties),
    ];
    let about = match studio.legends.screen {
        Screen::Typography => {
            let words = "Drawn as it prints, with your fonts and colours";
            label(words, MONO, XS, tokens.canvas_ink).into()
        }
        Screen::Custom => custom::about(studio),
        Screen::Novelties => novelties::about(studio),
    };
    let novelty_tools = (studio.legends.screen == Screen::Novelties).then(|| {
        let can_center = !studio.placed_art().is_empty();
        let center = ghost(
            tokens,
            "Center",
            can_center.then(|| tell(legends::Message::CenterArt)),
        );
        let has_project_file = match studio.own_art() {
            Some(Chosen::Novelty(name)) => studio
                .artwork()
                .and_then(|a| a.novelty(&name))
                .and_then(fusio_studio::artwork::NoveltyCard::file)
                .is_some(),
            Some(Chosen::Icon(_)) => true,
            None => false,
        };
        let open_svg = has_project_file
            .then(|| ghost(tokens, "Open SVG", Some(tell(legends::Message::OpenSvg))));
        let export = studio.template_cap().map(|_| {
            let press = tell(legends::Message::ExportTemplate);
            secondary(tokens, "Export 1:1 Template SVG", press)
        });
        row![center, open_svg, export]
            .spacing(6)
            .align_y(alignment::Vertical::Center)
    });
    let content: Element<_> = if width < 920.0 && novelty_tools.is_some() {
        let top = row![
            segments(tokens, screens, Length::Shrink),
            space::horizontal()
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center);
        let bottom = row![
            container(about).width(Length::Fill).clip(true),
            novelty_tools,
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center);
        column![top, bottom].spacing(6).into()
    } else {
        row![
            segments(tokens, screens, Length::Shrink),
            container(about).align_right(Length::Fill).clip(true),
            novelty_tools,
        ]
        .spacing(10)
        .align_y(alignment::Vertical::Center)
        .into()
    };
    container(content)
        .width(Length::Fill)
        .padding([8, 14])
        .clip(true)
        .style(|_| tokens.surface.into())
        .into()
}

/// A column at the side: something that scrolls, over something that stays.
fn over<'a>(
    tokens: &'static Tokens,
    upper: Element<'a, Message>,
    lower: Element<'a, Message>,
) -> Element<'a, Message> {
    let upper = container(upper).padding(iced::padding::horizontal(EDGE).top(8).bottom(10));
    let upper = thin_scrollbar(tokens, scrollable(upper).height(Length::Fill));
    column![upper, lower].into()
}

/// The right column: what is worked on, over a line about something and the state of its file.
fn inspected<'a>(
    studio: &'a Studio,
    content: Element<'a, Message>,
    line: Option<Element<'a, Message>>,
    file: &'a str,
) -> Element<'a, Message> {
    let content = container(content).padding(iced::padding::horizontal(16).top(14).bottom(10));
    let content = thin_scrollbar(studio.tokens, scrollable(content).height(Length::Fill));
    let line = line.map(|line| container(line).padding([10, 16]));
    column![content, line, footer(studio, file)].into()
}

/// What the right column is about.
fn heading<'a>(
    tokens: &'static Tokens,
    title: impl text::IntoFragment<'a>,
    badge: Option<Element<'a, Message>>,
    about: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    let title = container(label(title, SANS_SEMIBOLD, MD, tokens.ink));
    let title = row![title.width(Length::Fill).clip(true), badge];
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    let about = container(label(about, MONO, XS, tokens.muted)).clip(true);
    column![title, about, space().height(4), hairline(tokens)]
        .spacing(6)
        .into()
}

/// Words that take as many lines as they need.
fn words<'a>(tokens: &'static Tokens, words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(words).font(SANS).size(XS).color(tokens.subtle).into()
}
