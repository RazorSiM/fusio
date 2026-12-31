//! What Studio does in every project.

use fusio_studio::config::{Renderer, ThemeMode};
use iced::widget::{column, container, responsive, row, scrollable, space, text, text_input};
use iced::{Element, Length, Size, alignment};

use crate::components::{
    ALT, dialog, ghost, input_style, label, note, primary, room, secondary, segments,
    thin_scrollbar,
};
use crate::shell::{Message, Shell};
use crate::theme::{BASE, LG, SANS, SANS_MEDIUM, SANS_SEMIBOLD, XS};

/// How wide they are at the most.
const WIDEST: f32 = 572.0;

pub fn view(shell: &Shell) -> Element<'_, Message> {
    responsive(move |window| open(shell, room(window, WIDEST))).into()
}

fn open(shell: &Shell, room: Size) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let config = &shell.config;
    let unsaved = shell.unsaved.as_ref();
    let unsaved = unsaved.map(|why| note(why, tokens.error, tokens.error_soft));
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
    let content = column![
        unsaved,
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
        blender_setting(shell),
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
    let title = container(label("Settings", SANS_SEMIBOLD, LG, tokens.ink)).padding([14, 24]);
    let content = scrollable(container(content.spacing(18)).padding([18, 24]));
    let content = container(thin_scrollbar(tokens, content));
    dialog(
        tokens,
        room.width,
        title.into(),
        content.max_height(room.height).into(),
        footer.into(),
        Message::Settings(false),
    )
}

fn blender_setting(shell: &Shell) -> Element<'_, Message> {
    let tokens = shell.tokens;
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
        .width(Length::Fill)
        .style(move |_, status| input_style(tokens, status, true));
    let has_custom_blender = !shell.blender.trim().is_empty();
    let blender_row = row![
        blender,
        secondary(tokens, "Browse…", Message::BrowseBlender),
        ghost(
            tokens,
            "Auto (PATH)",
            has_custom_blender.then_some(Message::ResetBlender),
        ),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center);
    column![
        row![
            label("Blender", SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
            label(found.0, SANS, XS, found.1),
        ],
        blender_row,
    ]
    .spacing(6)
    .into()
}
