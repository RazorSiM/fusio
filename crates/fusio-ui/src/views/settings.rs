//! What Studio does in every project.

use fusio_studio::config::{Renderer, ThemeMode};
use iced::widget::{column, row, space, text, text_input};
use iced::{Element, Length, alignment};

use super::hub::modal;
use crate::components::{ALT, input_style, label, primary, segments};
use crate::shell::{Message, Shell};
use crate::theme::{BASE, SANS, SANS_MEDIUM, XS};

pub fn view(shell: &Shell) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let config = &shell.config;
    let setting = |name, hint, control: Element<'static, Message>| {
        let copy = column![
            label(name, SANS_MEDIUM, BASE, tokens.ink),
            text(hint).font(SANS).size(XS).color(tokens.subtle),
        ];
        let line = row![copy.spacing(2).width(Length::Fill), control].spacing(16);
        line.align_y(alignment::Vertical::Center)
    };
    let themes = [("Dark", ThemeMode::Dark), ("Light", ThemeMode::Light)];
    let themes =
        themes.map(|(name, theme)| (name, shell.theme() == theme, Some(Message::Theme(theme))));
    let scales = [("90%", 0.9), ("100%", 1.0), ("115%", 1.15), ("130%", 1.3)];
    let scales = scales.map(|(name, scale)| {
        (
            name,
            (config.ui_scale - scale).abs() < 0.01,
            Some(Message::UiScale(scale)),
        )
    });
    let grids = [
        ("0.25u", Some(0.25)),
        ("0.125u", Some(0.125)),
        ("Off", None),
    ];
    let grids = grids.map(|(name, snap)| (name, config.snap == snap, Some(Message::Snap(snap))));
    let renderers = [
        ("Cycles", Renderer::Cycles),
        ("Cycles, no GPU", Renderer::CyclesCpu),
        ("Octane", Renderer::Octane),
    ];
    let renderers = renderers.map(|(name, renderer)| {
        (
            name,
            config.renderer == renderer,
            Some(Message::Renderer(renderer)),
        )
    });
    let found = match &shell.hub.tools.blender {
        Some(Ok(version)) => (format!("Found: Blender {version}"), tokens.ok),
        Some(Err(why)) => (why.clone(), tokens.warn),
        None => ("Looking…".to_owned(), tokens.subtle),
    };
    let blender = text_input("The one on the PATH", &shell.blender)
        .on_input(Message::Blender)
        .font(SANS)
        .size(BASE)
        .padding([6, 9])
        .style(move |_, status| input_style(tokens, status, true));
    let content = column![
        setting(
            "Theme",
            "The ground behind caps is a grey in both.".to_owned(),
            segments(tokens, themes, Length::Shrink)
        ),
        setting(
            "Size",
            "Of everything in the window.".to_owned(),
            segments(tokens, scales, Length::Shrink)
        ),
        setting(
            "Grid",
            format!("Where dragged keys stop. {ALT} lets them go anywhere."),
            segments(tokens, grids, Length::Shrink)
        ),
        column![
            row![
                label("Blender", SANS_MEDIUM, BASE, tokens.ink),
                space::horizontal(),
                label(found.0, SANS, XS, found.1),
            ],
            blender,
        ]
        .spacing(6),
        setting(
            "Renderer",
            "What takes the pictures in the Render Studio.".to_owned(),
            segments(tokens, renderers, Length::Shrink)
        ),
    ];
    let footer = row![
        space::horizontal(),
        primary(tokens, "Done", "", Some(Message::Settings(false)))
    ];
    modal(
        tokens,
        "Settings",
        content.spacing(18).into(),
        footer.into(),
        Message::Settings(false),
    )
}
