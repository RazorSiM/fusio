//! Kits and colours: the kit sheet over the keyboard that wears it, between the keyset's lists and
//! the inspector.

use iced::widget::pane_grid::{self, PaneGrid};
use iced::widget::{
    Column, Row, button, canvas, column, container, mouse_area, row, scrollable, space, stack,
};
use iced::{Color, Element, Length, Shadow, Vector, alignment};

use super::project::{side, vertical};
use super::{compare, inspector, panels};
use crate::app::{
    BoardIsolation, DIVIDER, Message, MoveDestination, Part, Shown, Studio, Tab, UNIT_MM,
};
use crate::attempts::Compared;
use crate::canvas::kit_canvas::KitCanvas;
use crate::canvas::overlay::Overlay;
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, KitRowArgs, Tone, badge, badge_mono, color_swatch_row, ghost, hairline, kit_list_row,
    label, link, list, list_row, primary, secondary, section_header_with, segments, select,
    thin_scrollbar,
};
use crate::icons::colour;
use crate::import;
use crate::panel::Panel;
use crate::theme::{
    BASE, MD, MEDIUM, MONO, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, TINY, Tokens, XS, line,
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
    column![upper, kits_sidebar(studio)].into()
}

fn kits_sidebar(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keyset = &studio.keyset;
    let has_selection = !studio.selected.is_empty();
    let kit_count = keyset.kits.len();
    let kits = keyset.kits.iter().enumerate().map(|(n, kit)| {
        let (is_chosen, is_hidden) = (n == studio.kit, !studio.shows(n));
        let in_this_kit = studio.selected.iter().filter(|at| at.kit == n).count();
        let drop_count = studio.selected.len().saturating_sub(in_this_kit);
        let is_drop_target = has_selection && drop_count > 0;
        let dest = MoveDestination::Kit(kit.id.clone());
        let is_drop_hovered = studio.hovered_kit_drop.as_ref() == Some(&dest);
        let press = if is_drop_target {
            Message::MoveSelectedTo(dest.clone())
        } else {
            Message::ShowKit(n)
        };
        let (move_up, move_down) = if kit_count > 1 && !has_selection {
            (
                (n > 0).then_some(Message::ReorderKit(n, -1)),
                (n + 1 < kit_count).then_some(Message::ReorderKit(n, 1)),
            )
        } else {
            (None, None)
        };
        kit_list_row(
            tokens,
            KitRowArgs {
                kit,
                is_chosen,
                is_hidden,
                drop_count,
                is_drop_hovered,
                leaving_count: if has_selection { in_this_kit } else { 0 },
                press,
                turn: Message::TurnKit(n),
                move_up,
                move_down,
                on_enter_drop: is_drop_target.then(|| Message::HoverKitDrop(Some(dest))),
                on_exit_drop: is_drop_target.then(|| Message::HoverKitDrop(None)),
            },
        )
    });
    let kits = Column::with_children(kits).spacing(3);
    let drop_new = has_selection.then(|| drop_new_kit_zone(studio));
    let drag_hint = has_selection.then(|| {
        label(
            "Click or drag selected caps onto a kit below.",
            SANS,
            TINY,
            tokens.subtle,
        )
    });
    // However many kits there are, some of the palette shows.
    let kits = container(thin_scrollbar(
        tokens,
        scrollable(column![kits, drop_new].spacing(6)),
    ))
    .max_height(300);
    let kits_head = row![
        label("KITS", SANS_SEMIBOLD, XS, tokens.muted),
        label(keyset.kits.len().to_string(), MONO, TINY, tokens.subtle),
        space::horizontal(),
        link(tokens, "+ Empty", Message::AddEmptyKit),
        link(tokens, "+ Scaffold", Message::Open(Panel::Presets)),
        link(tokens, "+ Import", Message::InImport(import::Message::Open)),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);
    let kits_title = column![kits_head, hairline(tokens)]
        .spacing(6)
        .padding([6, 0]);
    let lower = container(column![kits_title, drag_hint, kits].spacing(4));
    lower
        .padding(iced::padding::horizontal(14).bottom(12))
        .into()
}

fn drop_new_kit_zone(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let n = studio.selected.len();
    let hot = studio.hovered_kit_drop == Some(MoveDestination::NewKit);
    let text_label = format!(
        "+ Drop {n} cap{} here to create a new kit",
        if n == 1 { "" } else { "s" }
    );
    let btn = button(
        container(label(
            text_label,
            SANS_MEDIUM,
            XS,
            if hot { tokens.brand } else { tokens.muted },
        ))
        .center_x(Length::Fill),
    )
    .width(Length::Fill)
    .padding([8, 8])
    .on_press(Message::MoveSelectedTo(MoveDestination::NewKit))
    .style(move |_, status| {
        let active = hot || status == button::Status::Hovered;
        button::Style {
            background: Some(
                if active {
                    tokens.brand_soft
                } else {
                    tokens.canvas
                }
                .into(),
            ),
            border: line(if active { tokens.brand } else { tokens.divider }, SMALL),
            text_color: tokens.ink,
            ..button::Style::default()
        }
    });
    mouse_area(btn)
        .on_enter(Message::HoverKitDrop(Some(MoveDestination::NewKit)))
        .on_exit(Message::HoverKitDrop(None))
        .into()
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
    let isolation_bar = isolation_chips(studio);
    let floating_bar = floating_selection_bar(studio);
    let canvases = stack![
        canvas(KitCanvas(studio))
            .width(Length::Fill)
            .height(Length::Fill),
        canvas(Overlay(studio))
            .width(Length::Fill)
            .height(Length::Fill),
        floating_bar,
    ];
    // Without a graphics card, nothing else keeps pictures inside a canvas.
    let canvases = container(canvases).clip(true);
    let header: Element<'_, Message> = if let Some(iso_bar) = isolation_bar {
        column![title, iso_bar].spacing(6).into()
    } else {
        title.into()
    };
    column![container(header).padding([8, 14]), canvases].into()
}

/// Board-usage filter chips above the kit sheet (`All`, `Shared`, `<board>-only`), using cached
/// usage counts so hover/repaints perform zero layout solves.
fn isolation_chips(studio: &Studio) -> Option<Element<'_, Message>> {
    if studio.keyset.placements.len() < 2 {
        return None;
    }
    let tokens = studio.tokens;
    let total_caps: usize = studio.keyset.kits.iter().map(|k| k.keys.len()).sum();
    let chip_btn = |text_label: String, is_on: bool, press: Message| -> Element<'_, Message> {
        button(label(
            text_label,
            SANS_MEDIUM,
            TINY,
            if is_on { tokens.brand } else { tokens.muted },
        ))
        .padding([3, 8])
        .on_press(press)
        .style(move |_, status| {
            let ground = if is_on {
                tokens.brand_soft
            } else if status == button::Status::Hovered {
                tokens.hover
            } else {
                tokens.elevated
            };
            button::Style {
                background: Some(ground.into()),
                border: line(if is_on { tokens.brand } else { tokens.divider }, 999.0),
                ..button::Style::default()
            }
        })
        .into()
    };

    let mut chips: Vec<Element<'_, Message>> = vec![
        label("Isolate by board:", SANS, XS, tokens.muted).into(),
        chip_btn(
            format!("All ({total_caps})"),
            studio.isolation.is_none(),
            Message::IsolateByBoard(None),
        ),
    ];
    let shared = studio.board_usage.shared_core.len();
    if shared > 0 {
        chips.push(chip_btn(
            format!("Shared core ({shared})"),
            studio.isolation == Some(BoardIsolation::SharedCore),
            Message::IsolateByBoard(Some(BoardIsolation::SharedCore)),
        ));
    }
    for (name, only) in &studio.board_usage.board_only {
        if !only.is_empty() {
            let target = BoardIsolation::BoardOnly(name.clone());
            let is_on = studio.isolation.as_ref() == Some(&target);
            chips.push(chip_btn(
                format!("{name}-only ({})", only.len()),
                is_on,
                Message::IsolateByBoard(Some(target)),
            ));
        }
    }

    if chips.len() <= 2 {
        return None;
    }
    Some(
        Row::with_children(chips)
            .spacing(6)
            .align_y(alignment::Vertical::Center)
            .wrap()
            .vertical_spacing(4)
            .into(),
    )
}

/// Floating selection action bar anchored at the top-center of the kit sheet when caps are selected.
fn floating_selection_bar(studio: &Studio) -> Option<Element<'_, Message>> {
    if studio.selected.is_empty() {
        return None;
    }
    let tokens = studio.tokens;
    let count = studio.selected.len();
    let other_kit = studio
        .keyset
        .kits
        .iter()
        .enumerate()
        .find(|(idx, _)| studio.selected.iter().any(|at| at.kit != *idx));
    let move_other = other_kit.map(|(_, kit)| {
        let name = if kit.name.is_empty() {
            &kit.id
        } else {
            &kit.name
        };
        primary(
            tokens,
            format!("Move to {name}"),
            "",
            Some(Message::MoveSelectedTo(MoveDestination::Kit(
                kit.id.clone(),
            ))),
        )
    });
    let extract = secondary(
        tokens,
        "Extract to New Kit…",
        Message::MoveSelectedTo(MoveDestination::NewKit),
    );
    let duplicate = ghost(tokens, "Duplicate", Some(Message::Duplicate));
    let pill = row![
        badge_mono(tokens, Tone::Brand, format!("{count} selected")),
        move_other,
        extract,
        duplicate,
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center);
    let bar = container(pill)
        .padding([6, 10])
        .style(move |_| container::Style {
            background: Some(tokens.surface.into()),
            border: line(tokens.brand_line, MEDIUM),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.35),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 14.0,
            },
            ..container::Style::default()
        });
    Some(
        container(iced::widget::opaque(bar))
            .width(Length::Fill)
            .align_x(alignment::Horizontal::Center)
            .padding(iced::padding::top(8))
            .into(),
    )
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
