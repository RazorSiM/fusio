//! Kits and colours: the kit sheet over the keyboard that wears it, between the keyset's lists and
//! the inspector.

use iced::widget::pane_grid::{self, PaneGrid};
use iced::widget::{Column, canvas, column, container, row, scrollable, space, stack};
use iced::{Color, Element, Length, alignment};

use super::project::{side, vertical};
use super::{compare, inspector, panels};
use crate::app::{DIVIDER, Message, Part, Shown, Studio, Tab, UNIT_MM};
use crate::attempts::Compared;
use crate::canvas::kit_canvas::KitCanvas;
use crate::canvas::overlay::Overlay;
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, Tone, badge, badge_mono, color_swatch_row, ghost, hairline, kit_list_row, label, list,
    list_row, primary, section_header_with, section_header_with_two, segments, select,
    thin_scrollbar,
};
use crate::icons::colour;
use crate::import;
use crate::panel::Panel;
use crate::theme::{
    BASE, MD, MEDIUM, MONO, SANS, SANS_MEDIUM, SANS_SEMIBOLD, TINY, Tokens, XS, line,
};

/// The part of the studio for kits and colours, below the bar at the top.
pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let right = match compared_editor(studio) {
        Some(editor) => {
            let editor = thin_scrollbar(tokens, scrollable(editor).height(Length::Fill));
            let footer = inspector::footer(studio, inspector::file(studio));
            let content = column![editor, space().height(10), footer];
            side(tokens, content.into(), panels::EDITOR)
        }
        None => side(tokens, inspector::view(studio), 304.0),
    };
    let body = row![
        side(tokens, lists(studio), 268.0),
        vertical(tokens),
        middle(studio),
        vertical(tokens),
        right,
    ];
    body.into()
}

/// An editor that is beside the colourways: over them, it would hide some of what it is there to
/// compare.
pub fn compared_editor(studio: &Studio) -> Option<Element<'_, Message>> {
    let compares = studio.tab == Tab::Kits && studio.shown == Shown::Compare;
    compares.then(|| panels::editor(studio)).flatten()
}

// -------------------------------------------------------------------------------- the lists

/// Which colourway the colours below are of, once there are several.
fn colourways(studio: &Studio) -> Option<Element<'_, Message>> {
    let tokens = studio.tokens;
    let names = studio.keyset.colourway_names();
    if names.len() < 2 {
        return None;
    }
    let title = section_header_with(
        tokens,
        "Colourway",
        names.len(),
        "+ Try Another",
        Message::TryAnother,
    );
    let names = names.into_iter();
    let names = names.map(|name| Choice::new(name.to_owned(), name));
    let choose = select(
        tokens,
        "Changes go to",
        names.collect(),
        Some(&studio.colourway),
        Message::FindColourway,
    );
    Some(column![title, choose].spacing(4).into())
}

fn lists(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keyset = &studio.keyset;
    let chosen = |of: fn(&fusio_core::kit::kit::Style) -> Option<&str>| {
        let styles = studio
            .selected
            .iter()
            .map(|&at| of(&studio.key(at).1.style));
        styles.flatten().collect::<Vec<_>>()
    };
    let (chosen_colours, chosen_styles) = (
        chosen(|style| style.cap.name.as_deref()),
        chosen(|style| Some(&style.name)),
    );

    let colours = keyset.palette.iter().map(|(name, of)| {
        let is_open =
            matches!(&studio.panel, Some(Panel::Colour { name: open, .. }) if open == name);
        let is_chosen = is_open || chosen_colours.contains(&name);
        color_swatch_row(
            tokens,
            name,
            of,
            is_chosen,
            Message::OpenColour(name.to_owned()),
        )
    });
    let colours = Column::with_children(colours).spacing(2);
    let styles = keyset.styles.iter().map(|style| {
        let press = Message::OpenStyle(style.name.clone());
        let (cap, ink) = (colour(style.cap.hex), colour(style.inks.legend.colour.hex));
        let first = style.name.chars().next().unwrap_or_default().to_uppercase();
        let chip = container(label(first.to_string(), SANS_SEMIBOLD, XS, ink));
        let chip = chip.center(22).style(move |_| container::Style {
            background: Some(cap.into()),
            border: line(Color::TRANSPARENT, 4.0),
            ..container::Style::default()
        });
        let is_open = matches!(&studio.panel, Some(Panel::Style { name }) if *name == style.name);
        let is_chosen = is_open || chosen_styles.contains(&&*style.name);
        let process = style.inks.legend.process.as_str();
        let ink = if is_chosen {
            tokens.brand
        } else {
            tokens.subtle
        };
        let content = row![
            chip,
            label(&style.name, SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
            label(process, MONO, TINY, ink),
        ];
        let content = content.spacing(8).align_y(alignment::Vertical::Center);
        list_row(tokens, content, [6, 8], is_chosen, press)
    });
    let styles = Column::with_children(styles).spacing(2);
    let kits = keyset.kits.iter().enumerate();
    let kits = kits.map(|(n, kit)| {
        let (is_chosen, is_hidden) = (n == studio.kit, !studio.shows(n));
        let (press, turn) = (Message::ShowKit(n), Message::TurnKit(n));
        kit_list_row(tokens, kit, is_chosen, is_hidden, press, turn)
    });
    let kits = Column::with_children(kits).spacing(2);

    let upper = column![
        colourways(studio),
        column![
            section_header_with(
                tokens,
                "Palette",
                keyset.palette.len(),
                "+ Colour",
                Message::AddColour
            ),
            colours
        ],
        column![
            section_header_with(
                tokens,
                "Styles",
                keyset.styles.len(),
                "+ Style",
                Message::AddStyle
            ),
            styles
        ],
    ];
    let upper = container(upper.spacing(10)).padding([8, 14]);
    let upper = thin_scrollbar(tokens, scrollable(upper).height(Length::Fill));
    // However many kits there are, some of the palette shows.
    let kits = container(thin_scrollbar(tokens, scrollable(kits))).max_height(300);
    let kits_title = section_header_with_two(
        tokens,
        "Kits",
        keyset.kits.len(),
        ("+ Import", Message::InImport(import::Message::Open)),
        ("+ Scaffold", Message::Open(Panel::Presets)),
    );
    let lower = container(column![kits_title, kits]);
    let lower = lower.padding(iced::padding::horizontal(14).bottom(12));
    column![upper, lower].into()
}

// ------------------------------------------------------------------------------- the middle

fn middle(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let show = |name, shown| (name, studio.shown == shown, Some(Message::Show(shown)));
    let shown = [
        show("Split View", Shown::Split),
        show("Kit Sheet", Shown::Sheet),
        show("Keyboard", Shown::Keyboard),
        show("Compare", Shown::Compare),
    ];
    let zoom = studio.camera.map_or(0.0, |camera| camera.zoom);
    // At 100% a cap is as large as on paper, at the usual 96 pixels to an inch.
    let zoom = zoom / (UNIT_MM / 25.4 * 96.0) * 100.0;
    let snap = studio
        .snap
        .map_or_else(|| "Snap off".to_owned(), |snap| format!("Snap {snap}u"));
    let shown = segments(tokens, shown, Length::Shrink);
    let bar = if studio.shown == Shown::Compare {
        let boards = (studio.compared == Compared::Keyboard).then(|| boards(studio));
        row![
            shown,
            space::horizontal(),
            boards.flatten(),
            compare::bar(studio)
        ]
    } else {
        row![
            shown,
            ghost(tokens, snap, Some(Message::Snap)),
            space::horizontal(),
            ghost(tokens, "Fit", Some(Message::Fit)),
            badge_mono(tokens, Tone::Neutral, format!("{zoom:.0}%")),
        ]
    };
    let bar = container(bar.spacing(10).align_y(alignment::Vertical::Center));
    let bar = bar.padding([8, 14]).style(|_| tokens.surface.into());
    let sheet = || sheet(studio);
    let keyboard = || keyboard(studio);
    let content: Element<_> = match studio.shown {
        Shown::Sheet => sheet(),
        Shown::Keyboard => keyboard(),
        Shown::Compare => compare::view(studio),
        Shown::Split => PaneGrid::new(&studio.panes, |_, part, _| {
            pane_grid::Content::new(match part {
                Part::Sheet => sheet(),
                Part::Keyboard => keyboard(),
            })
        })
        .spacing(1)
        .on_resize(DIVIDER, Message::Resize)
        .style(|_| pane_grid::Style {
            hovered_region: pane_grid::Highlight {
                background: tokens.brand_soft.into(),
                border: line(tokens.brand, 0.0),
            },
            hovered_split: pane_grid::Line {
                color: tokens.brand,
                width: 2.0,
            },
            picked_split: pane_grid::Line {
                color: tokens.brand,
                width: 2.0,
            },
        })
        .into(),
    };
    let middle = column![bar, hairline(tokens), content];
    let middle = container(middle).width(Length::Fill).height(Length::Fill);
    middle.style(|_| tokens.canvas.into()).into()
}

fn sheet(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some(kit) = studio.kit() else {
        return no_kit(tokens);
    };
    let count = match studio.overlapping.len() {
        0 => badge_mono(
            tokens,
            Tone::Brand,
            format!("{} caps · 0 overlaps", kit.keys.len()),
        ),
        keys => badge_mono(tokens, Tone::Error, format!("{keys} keys overlap")),
    };
    let title = row![
        label(
            format!("KIT SHEET · {}", kit.file),
            MONO,
            XS,
            tokens.canvas_ink
        ),
        count,
    ];
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    let canvases = stack![
        canvas(KitCanvas(studio))
            .width(Length::Fill)
            .height(Length::Fill),
        canvas(Overlay(studio))
            .width(Length::Fill)
            .height(Length::Fill),
    ];
    // Without a graphics card, nothing else keeps pictures inside a canvas.
    let canvases = container(canvases).clip(true);
    column![container(title).padding([8, 14]), canvases].into()
}

/// What is there before the first kit.
fn no_kit(tokens: &'static Tokens) -> Element<'static, Message> {
    let content = column![
        label("No kit yet", SANS_SEMIBOLD, MD, tokens.ink),
        label(
            "A kit is the caps that people buy together.",
            SANS,
            BASE,
            tokens.muted
        ),
        space().height(2),
        primary(tokens, "Add a Kit", "", Some(Message::Open(Panel::Presets))),
    ];
    let content = content.spacing(8).align_x(alignment::Horizontal::Center);
    container(content).center(Length::Fill).into()
}

/// Which of the keyset's keyboards shows, if there are several.
fn boards(studio: &Studio) -> Option<Element<'_, Message>> {
    let placements = &studio.keyset.placements;
    if placements.len() < 2 {
        return None;
    }
    let names = placements.iter().enumerate();
    let names = names
        .map(|(n, placement)| Choice::new(n, &placement.name))
        .collect();
    let names = list(
        studio.tokens,
        names,
        Some(&studio.placement),
        Message::ShowBoard,
    );
    Some(container(names).width(180).into())
}

fn keyboard(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let mut title = row![label("LIVE KEYBOARD PREVIEW", MONO, XS, tokens.canvas_ink)];
    if let Some(board) = &studio.board {
        let totals = board.totals;
        let has = totals.seats - totals.missing;
        let tone = match (totals.missing, totals.wrong_row) {
            (0, 0) => Tone::Ok,
            (0, _) => Tone::Warn,
            _ => Tone::Error,
        };
        title = title.push(boards(studio));
        title = title.push(badge_mono(tokens, Tone::Neutral, &board.layout));
        title = title.push(badge(
            tokens,
            tone,
            format!("{has}/{} have a cap", totals.seats),
        ));
    }
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    let backdrop = colour(studio.keyset.backdrop.hex);
    let edge = tokens.canvas_grid;
    let picture = PictureCanvas {
        picture: studio.board.as_ref().map(|board| &board.picture),
        scale: studio.scale,
        sized: Message::BoardSized,
    };
    let picture = canvas(picture).width(Length::Fill).height(Length::Fill);
    let picture = container(picture)
        .padding(1)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: line(edge, MEDIUM),
            ..container::Style::default()
        });
    let content = column![container(title).center_y(26), picture].spacing(10);
    container(content)
        .padding(iced::padding::all(14).top(12))
        .into()
}
