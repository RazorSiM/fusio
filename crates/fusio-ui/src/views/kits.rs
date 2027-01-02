//! Kits and colours: the kit sheet over the keyboard that wears it, between the keyset's lists and
//! the inspector.

use fusio_core::profile::SculptRow;
use fusio_core::surface::legends::Script;
use fusio_core::surface::legends::standard::script_sample;
use fusio_studio::spatial;
use fusio_studio::typography::script_name;
use iced::widget::pane_grid::{self, PaneGrid};
use iced::widget::{
    Column, Row, button, canvas, column, container, mouse_area, opaque, row, scrollable, space,
    stack, text_input,
};
use iced::{Color, Element, Length, Shadow, Vector, alignment};

use super::project::{side, vertical};
use super::{compare, inspector, panels};
use crate::app::{
    ADD_CAP_INPUT_ID, BoardIsolation, ColourTarget, ContextSubmenu, DIVIDER, INLINE_TYPE_ID,
    Message, MoveDestination, Part, PrintChoice, SameKind, SheetMode, Shown, Studio, Tab, UNIT_MM,
};
use crate::attempts::Compared;
use crate::canvas::kit_canvas::KitCanvas;
use crate::canvas::overlay::Overlay;
use crate::canvas::picture_canvas::{KeyboardOverlay, PictureCanvas};
use crate::components::{
    Choice, KitRowArgs, Tone, badge, badge_mono, color_swatch_row, ghost, hairline, input_style,
    kit_list_row, label, link, list, list_row, note, primary, secondary, section_header_with,
    segments, select, thin_scrollbar,
};
use crate::icons::colour;
use crate::import;
use crate::panel::{AddKitTab, Panel};
use crate::theme::{
    BASE, MD, MEDIUM, MONO, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, TINY, Tokens, XS, line,
};

/// The part of the studio for kits and colours, below the bar at the top.
pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let right = match docked_editor(studio) {
        Some(editor) => {
            let footer = inspector::footer(studio, inspector::file(studio));
            let content = column![container(editor).height(Length::Fill), footer];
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

/// Colour and Style editors dock inside the right inspector column across all Kits & Colours views
/// so the canvas and live keyboard preview remain unobstructed while editing.
pub fn docked_editor(studio: &Studio) -> Option<Element<'_, Message>> {
    (studio.tab == Tab::Kits)
        .then(|| panels::editor(studio))
        .flatten()
}

// -------------------------------------------------------------------------------- the lists

/// Active colourway selector, always visible so colourways remain discoverable from the first keyset.
fn colourways(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let names = studio.keyset.colourway_names();
    let title = section_header_with(
        tokens,
        "Colourways",
        names.len(),
        "+ Try Another",
        Message::TryAnother,
    );
    if names.len() < 2 {
        let only = row![
            label(&studio.colourway, SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
            badge(tokens, Tone::Ok, "In Use"),
        ]
        .spacing(6)
        .align_y(alignment::Vertical::Center);
        let row_btn = list_row(
            tokens,
            only,
            [6, 8],
            studio.shown == Shown::Compare,
            Message::Show(Shown::Compare),
        );
        return column![title, row_btn].spacing(4).into();
    }
    let names = names
        .into_iter()
        .map(|name| Choice::new(name.to_owned(), name));
    let choose = select(
        tokens,
        "Changes go to",
        names.collect(),
        Some(&studio.colourway),
        Message::FindColourway,
    );
    column![title, choose].spacing(4).into()
}

#[expect(
    clippy::too_many_lines,
    reason = "sidebar lists colourways, selection-aware palette, styles and kits"
)]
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
    let colour_of: fn(&fusio_core::kit::kit::Style) -> Option<&str> = match studio.colour_target {
        ColourTarget::Caps => |style| style.cap.name.as_deref(),
        ColourTarget::Letters => |style| style.inks.legend.colour.name.as_deref(),
    };
    let (chosen_colours, chosen_styles) = (chosen(colour_of), chosen(|style| Some(&style.name)));

    let has_selection = !studio.selected.is_empty();
    let colours = keyset.palette.iter().map(|(name, of)| {
        let is_open =
            matches!(&studio.panel, Some(Panel::Colour { name: open, .. }) if open == name);
        let is_chosen = is_open || chosen_colours.contains(&name);
        let press = if has_selection {
            Message::ApplyColourToSelection(name.to_owned())
        } else {
            Message::OpenColour(name.to_owned())
        };
        let swatch = color_swatch_row(tokens, name, of, is_chosen, press);
        if has_selection {
            let row_with_edit = row![
                container(swatch).width(Length::Fill),
                link(tokens, "Edit", Message::OpenColour(name.to_owned())),
            ]
            .spacing(4)
            .align_y(alignment::Vertical::Center);
            mouse_area(row_with_edit)
                .on_enter(Message::HoverColour(Some(name.to_owned())))
                .on_exit(Message::LeaveColour(name.to_owned()))
                .into()
        } else {
            swatch
        }
    });
    let colours = Column::with_children(colours).spacing(2);
    let styles = keyset.styles.iter().map(|style| {
        let press = if has_selection {
            Message::ApplyStyleToSelection(style.name.clone())
        } else {
            Message::OpenStyle(style.name.clone())
        };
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
        let style_row = list_row(tokens, content, [6, 8], is_chosen, press);
        if has_selection {
            let row_with_edit = row![
                container(style_row).width(Length::Fill),
                link(tokens, "Edit", Message::OpenStyle(style.name.clone())),
            ]
            .spacing(4)
            .align_y(alignment::Vertical::Center);
            mouse_area(row_with_edit)
                .on_enter(Message::HoverStyle(Some(style.name.clone())))
                .on_exit(Message::LeaveStyle(style.name.clone()))
                .into()
        } else {
            style_row
        }
    });
    let styles = Column::with_children(styles).spacing(2);

    let colour_target_bar = has_selection.then(|| {
        let n = studio.selected.len();
        let choices = [
            (
                "Caps",
                studio.colour_target == ColourTarget::Caps,
                Some(Message::SetColourTarget(ColourTarget::Caps)),
            ),
            (
                "Letters",
                studio.colour_target == ColourTarget::Letters,
                Some(Message::SetColourTarget(ColourTarget::Letters)),
            ),
        ];
        row![
            label(
                format!("{n} cap{}:", if n == 1 { "" } else { "s" }),
                SANS_MEDIUM,
                XS,
                tokens.brand
            ),
            space::horizontal(),
            segments(tokens, choices, Length::Shrink),
        ]
        .spacing(6)
        .align_y(alignment::Vertical::Center)
    });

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
            colour_target_bar,
            colours
        ]
        .spacing(4),
        column![
            section_header_with(
                tokens,
                "Styles",
                keyset.styles.len(),
                "+ Style",
                Message::AddStyle
            ),
            styles
        ]
        .spacing(4),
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
                on_enter_drop: is_drop_target.then(|| Message::HoverKitDrop(Some(dest.clone()))),
                on_exit_drop: is_drop_target.then(|| Message::LeaveKitDrop(dest)),
            },
        )
    });
    let kits = Column::with_children(kits).spacing(3);
    let drop_new = has_selection.then(|| drop_new_kit_zone(studio));
    let drag_hint = has_selection.then(|| {
        let hint = match studio.sheet_mode {
            SheetMode::Select => {
                "Click a kit below to move selected caps (switch to Arrange to drag)."
            }
            SheetMode::Arrange => "Click or drag selected caps onto a kit below.",
        };
        label(hint, SANS, TINY, tokens.subtle)
    });
    // However many kits there are, palette and styles stay comfortably visible above.
    let kits = container(thin_scrollbar(
        tokens,
        scrollable(column![kits, drop_new].spacing(6)),
    ))
    .max_height(if has_selection { 210 } else { 280 });
    let kits_head = row![
        label("KITS", SANS_SEMIBOLD, XS, tokens.muted),
        label(keyset.kits.len().to_string(), MONO, TINY, tokens.subtle),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);
    let kits_actions = row![
        link(
            tokens,
            "+ Add Kit",
            crate::kit_builder::tell(crate::kit_builder::Message::Open(AddKitTab::FromBoards)),
        ),
        link(tokens, "+ ISO", crate::iso::tell(crate::iso::Message::Open)),
        link(tokens, "+ Empty", Message::AddEmptyKit),
        link(tokens, "+ Import", Message::InImport(import::Message::Open)),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center);
    let kits_title = column![kits_head, kits_actions, hairline(tokens)]
        .spacing(5)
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
        .on_exit(Message::LeaveKitDrop(MoveDestination::NewKit))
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
        show("Colourways", Shown::Compare),
    ];
    let zoom = studio.camera.map_or(0.0, |camera| camera.zoom);
    // At 100% a cap is as large as on paper, at the usual 96 pixels to an inch.
    let zoom = zoom / (UNIT_MM / 25.4 * 96.0) * 100.0;
    let snap = studio
        .snap
        .map_or_else(|| "Snap off".to_owned(), |snap| format!("Snap {snap}u"));
    let shown = segments(tokens, shown, Length::Shrink);
    let bar = match studio.shown {
        Shown::Compare => {
            let boards = (studio.compared == Compared::Keyboard).then(|| boards(studio));
            row![
                shown,
                space::horizontal(),
                boards.flatten(),
                compare::bar(studio)
            ]
        }
        Shown::Keyboard => row![shown, space::horizontal()],
        Shown::Split | Shown::Sheet => {
            let modes = [
                (
                    "Select",
                    studio.sheet_mode == SheetMode::Select,
                    Some(Message::SetSheetMode(SheetMode::Select)),
                ),
                (
                    "Arrange",
                    studio.sheet_mode == SheetMode::Arrange,
                    Some(Message::SetSheetMode(SheetMode::Arrange)),
                ),
            ];
            let snap_btn = (studio.sheet_mode == SheetMode::Arrange)
                .then(|| ghost(tokens, snap, Some(Message::Snap)));
            row![
                shown,
                segments(tokens, modes, Length::Shrink),
                snap_btn,
                space::horizontal(),
                ghost(tokens, "Fit", Some(Message::Fit)),
                badge_mono(tokens, Tone::Neutral, format!("{zoom:.0}%")),
            ]
        }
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
    let group_bar = group_chips(studio, kit);
    let isolation_bar = isolation_chips(studio);
    let floating_bar = floating_selection_bar(studio);
    let inline_popover = inline_type_popover(studio);
    let context_popover = context_menu_popover(studio);
    let add_cap_pop = add_cap_popover(studio);
    let canvases = stack![
        canvas(KitCanvas(studio))
            .width(Length::Fill)
            .height(Length::Fill),
        canvas(Overlay(studio))
            .width(Length::Fill)
            .height(Length::Fill),
        floating_bar,
        inline_popover,
        context_popover,
        add_cap_pop,
    ];
    // Without a graphics card, nothing else keeps pictures inside a canvas.
    let canvases = container(canvases).clip(true);
    let header = column![title, group_bar, isolation_bar].spacing(6);
    column![container(header).padding([8, 14]), canvases].into()
}

/// Functional group selection strip above the kit sheet (`Alphas`, `Numbers`, `Punctuation`,
/// `Modifiers`, `F row`, `Numpad`, `All`), inferred from cap legends.
fn group_chips<'a>(studio: &'a Studio, kit: &'a fusio_core::kit::kit::Kit) -> Element<'a, Message> {
    let groups = fusio_studio::kitting::kit_groups(kit);
    let tokens = studio.tokens;
    let active_indices: Vec<usize> = studio
        .selected
        .iter()
        .filter(|at| at.kit == studio.kit)
        .map(|at| at.key)
        .collect();
    let all_in_kit = studio.selected.iter().all(|at| at.kit == studio.kit);
    let matched = all_in_kit
        .then(|| fusio_studio::kitting::matching_group(kit, &active_indices))
        .flatten();
    let all_selected = all_in_kit && active_indices.len() == kit.keys.len() && !kit.keys.is_empty();

    let chip_btn = |text_label: String, is_on: bool, press: Message| -> Element<'a, Message> {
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

    let mut chips: Vec<Element<'a, Message>> =
        vec![label("Select:", SANS, XS, tokens.muted).into()];
    for (group, indices) in groups {
        chips.push(chip_btn(
            format!("{} {}", group.label(), indices.len()),
            matched == Some(group),
            Message::SelectGroup(group),
        ));
    }
    if !kit.keys.is_empty() {
        chips.push(chip_btn(
            format!("All {}", kit.keys.len()),
            all_selected,
            Message::SelectKit(studio.kit),
        ));
    }
    chips.push(chip_btn(
        "+ Cap".to_owned(),
        studio.add_cap.is_some(),
        Message::ToggleAddCap,
    ));
    Row::with_children(chips)
        .spacing(5)
        .align_y(alignment::Vertical::Center)
        .wrap()
        .vertical_spacing(4)
        .into()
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

/// Floating right-click context menu anchored at the click position on the kit sheet.
#[expect(
    clippy::too_many_lines,
    reason = "right-click context menu builds primary actions and nested submenus"
)]
fn context_menu_popover(studio: &Studio) -> Option<Element<'_, Message>> {
    let menu = studio.context_menu?;
    if studio.selected.is_empty() {
        return None;
    }
    let tokens = studio.tokens;
    let first = studio.selected[0];
    let first_key = studio.key(first).1;

    let item =
        |text_label: String, hot: bool, danger_tone: bool, msg: Message| -> Element<'_, Message> {
            let ink = if danger_tone {
                tokens.error
            } else if hot {
                tokens.brand
            } else {
                tokens.ink
            };
            button(label(text_label, SANS_MEDIUM, XS, ink))
                .width(Length::Fill)
                .padding([6, 10])
                .on_press(msg)
                .style(move |_, status| button::Style {
                    background: if hot {
                        Some(tokens.brand_soft.into())
                    } else if status == button::Status::Hovered {
                        Some(tokens.hover.into())
                    } else {
                        None
                    },
                    border: line(Color::TRANSPARENT, SMALL),
                    text_color: ink,
                    ..button::Style::default()
                })
                .into()
        };

    // Detect if selection spans multiple functional groups to offer "Keep Only the N {Group}".
    let mut group_counts: std::collections::BTreeMap<fusio_studio::kitting::KeyGroup, usize> =
        std::collections::BTreeMap::new();
    for &at in &studio.selected {
        let key = studio.key(at).1;
        let g = fusio_studio::kitting::classify_key(&key.legend, key.cap.shape());
        *group_counts.entry(g).or_default() += 1;
    }
    let keep_only = (group_counts.len() > 1).then(|| {
        let (&best_group, &count) = group_counts
            .iter()
            .max_by_key(|(_, c)| *c)
            .expect("non-empty");
        item(
            format!("Keep Only the {count} {}", best_group.label()),
            false,
            false,
            Message::KeepOnlyGroup(best_group),
        )
    });

    let mut rows: Vec<Element<'_, Message>> = vec![
        item(
            "Print ▸".to_owned(),
            menu.submenu == Some(ContextSubmenu::Print),
            false,
            Message::ContextMenuSub(Some(ContextSubmenu::Print)),
        ),
        item(
            "Style ▸".to_owned(),
            menu.submenu == Some(ContextSubmenu::Style),
            false,
            Message::ContextMenuSub(Some(ContextSubmenu::Style)),
        ),
    ];
    if let Some(keep) = keep_only {
        rows.push(keep);
    }
    rows.push(item(
        "Select the Same ▸".to_owned(),
        menu.submenu == Some(ContextSubmenu::SelectSame),
        false,
        Message::ContextMenuSub(Some(ContextSubmenu::SelectSame)),
    ));
    rows.push(item(
        "Move to Kit ▸".to_owned(),
        menu.submenu == Some(ContextSubmenu::MoveToKit),
        false,
        Message::ContextMenuSub(Some(ContextSubmenu::MoveToKit)),
    ));
    rows.push(hairline(tokens));
    rows.push(item(
        "Duplicate".to_owned(),
        false,
        false,
        Message::Duplicate,
    ));
    rows.push(item("Delete".to_owned(), false, true, Message::Delete));

    let sub_panel: Option<Element<'_, Message>> = menu.submenu.map(|sub| {
        let sub_rows: Vec<Element<'_, Message>> = match sub {
            ContextSubmenu::Print => {
                let mut list = vec![
                    item(
                        "Latin".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::Latin),
                    ),
                    item(
                        "Hangul".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::Script(Script::Hangul)),
                    ),
                    item(
                        "Hiragana".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::Script(Script::Hiragana)),
                    ),
                    item(
                        "Katakana".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::Script(Script::Katakana)),
                    ),
                    item(
                        "Cyrillic".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::Script(Script::Cyrillic)),
                    ),
                    item(
                        "Greek".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::Script(Script::Greek)),
                    ),
                    item(
                        "Your own…".to_owned(),
                        false,
                        false,
                        if studio.selected.len() == 1 {
                            Message::StartInlineType(first)
                        } else {
                            Message::ToggleCustomPrint(true)
                        },
                    ),
                    item(
                        "Blank".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::Blank),
                    ),
                    item(
                        "Back to Kit's".to_owned(),
                        false,
                        false,
                        Message::InlineTypePreset(PrintChoice::ResetToKit),
                    ),
                ];
                list.shrink_to_fit();
                list
            }
            ContextSubmenu::Style => studio
                .keyset
                .styles
                .iter()
                .map(|s| {
                    item(
                        s.name.clone(),
                        first_key.style.name == s.name,
                        false,
                        Message::ApplyStyleToSelection(s.name.clone()),
                    )
                })
                .collect(),
            ContextSubmenu::SelectSame => vec![
                item(
                    format!("Style ({})", first_key.style.name),
                    false,
                    false,
                    Message::SelectSame(SameKind::Style),
                ),
                item(
                    format!("Row ({})", first_key.cap.row()),
                    false,
                    false,
                    Message::SelectSame(SameKind::Row),
                ),
                item(
                    format!("Size ({})", first_key.cap.size()),
                    false,
                    false,
                    Message::SelectSame(SameKind::Size),
                ),
            ],
            ContextSubmenu::MoveToKit => {
                let mut dests: Vec<Element<'_, Message>> = studio
                    .keyset
                    .kits
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| studio.selected.iter().any(|at| at.kit != *idx))
                    .map(|(_, kit)| {
                        let name = if kit.name.is_empty() {
                            &kit.id
                        } else {
                            &kit.name
                        };
                        item(
                            name.to_owned(),
                            false,
                            false,
                            Message::MoveSelectedTo(MoveDestination::Kit(kit.id.clone())),
                        )
                    })
                    .collect();
                dests.push(item(
                    "+ New kit…".to_owned(),
                    false,
                    false,
                    Message::MoveSelectedTo(MoveDestination::NewKit),
                ));
                dests
            }
        };
        let sub_max_h = (studio.sheet_size.height - 24.0).max(120.0);
        container(opaque(thin_scrollbar(
            tokens,
            scrollable(Column::with_children(sub_rows).spacing(2)),
        )))
        .width(172.0)
        .max_height(sub_max_h)
        .padding(6)
        .style(move |_| container::Style {
            background: Some(tokens.surface.into()),
            border: line(tokens.border, MEDIUM),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.4),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 18.0,
            },
            ..container::Style::default()
        })
        .into()
    });

    let main_card = container(opaque(Column::with_children(rows).spacing(2)))
        .width(196.0)
        .padding(6)
        .style(move |_| container::Style {
            background: Some(tokens.surface.into()),
            border: line(tokens.border, MEDIUM),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.45),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            },
            ..container::Style::default()
        });

    let total_w = if sub_panel.is_some() { 376.0 } else { 200.0 };
    let est_h = if sub_panel.is_some() {
        310.0_f32
    } else {
        250.0_f32
    };
    let size = studio.sheet_size;
    let left = menu.at.x.clamp(8.0, (size.width - total_w - 8.0).max(8.0));
    let top = menu.at.y.clamp(8.0, (size.height - est_h - 8.0).max(8.0));

    let body = row![main_card, sub_panel].spacing(4);
    let backdrop = mouse_area(
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::padding::left(left).top(top)),
    )
    .on_press(Message::CloseContextMenu)
    .on_right_press(Message::CloseContextMenu)
    .on_middle_press(Message::CloseContextMenu);
    Some(backdrop.into())
}

/// Floating `+ Cap` quick-add popover anchored at the top-right of the kit sheet.
#[expect(
    clippy::too_many_lines,
    reason = "quick-add cap popover shows legend input, ranked candidates, custom geometry and footer"
)]
fn add_cap_popover(studio: &Studio) -> Option<Element<'_, Message>> {
    let pop = studio.add_cap.as_ref()?;
    let tokens = studio.tokens;
    let candidates = studio.add_cap_candidates(&pop.legend);

    let legend_input = text_input("Legend (e.g. Shift, Ä, key:ă Ă, text:€)…", &pop.legend)
        .id(iced::widget::Id::new(ADD_CAP_INPUT_ID))
        .on_input(Message::AddCapLegend)
        .on_submit(Message::CommitAddCap)
        .font(SANS)
        .size(BASE)
        .padding([6, 8])
        .style(move |_, status| input_style(tokens, status, true));

    let cand_chips: Vec<Element<'_, Message>> = candidates
        .into_iter()
        .map(|cand| {
            let is_on = (pop.w - cand.w).abs() < 1e-4
                && (pop.h - cand.h).abs() < 1e-4
                && pop.row == cand.row
                && pop.shape == cand.shape;
            let size_text = if (cand.h - 1.0).abs() > 1e-4 {
                format!("{}×{}u", cand.w, cand.h)
            } else {
                format!("{}u", cand.w)
            };
            let title = match (&cand.legend, &cand.reason) {
                (Some(l), Some(r)) => format!("{l} · {size_text} {} ({r})", cand.row),
                (Some(l), None) => format!("{l} · {size_text} {}", cand.row),
                (None, _) => format!("{size_text} {}", cand.row),
            };
            button(label(
                title,
                SANS_MEDIUM,
                TINY,
                if is_on { tokens.brand } else { tokens.ink },
            ))
            .padding([4, 8])
            .on_press(Message::AddCapCandidate {
                legend: cand.legend,
                w: cand.w,
                h: cand.h,
                row: cand.row,
                shape: cand.shape,
            })
            .style(move |_, status| button::Style {
                background: Some(
                    if is_on {
                        tokens.brand_soft
                    } else if status == button::Status::Hovered {
                        tokens.hover
                    } else {
                        tokens.elevated
                    }
                    .into(),
                ),
                border: line(if is_on { tokens.brand } else { tokens.divider }, SMALL),
                ..button::Style::default()
            })
            .into()
        })
        .collect();
    let cand_row = Row::with_children(cand_chips)
        .spacing(4)
        .wrap()
        .vertical_spacing(4);

    let profile = studio.keyset.profile.profile();
    let row_choices: Vec<Choice<SculptRow>> = SculptRow::ALL
        .iter()
        .copied()
        .filter(|r| profile.row(*r).is_some())
        .map(|r| Choice::new(r, r.as_str()))
        .collect();
    let style_choices: Vec<Choice<String>> = studio
        .keyset
        .styles
        .iter()
        .map(|s| Choice::new(s.name.clone(), s.name.clone()))
        .collect();
    let valid_w = crate::typing::number(&pop.custom_w).is_some_and(|v| v > 0.0 && v <= 12.0);
    let width_input = text_input("1", &pop.custom_w)
        .on_input(Message::AddCapWidth)
        .on_submit(Message::CommitAddCap)
        .font(MONO)
        .size(XS)
        .padding([5, 7])
        .width(58)
        .style(move |_, status| input_style(tokens, status, valid_w));

    let custom_row = row![
        column![
            label("Width (u)", SANS_MEDIUM, TINY, tokens.muted),
            width_input,
        ]
        .spacing(3),
        container(select(
            tokens,
            "Row",
            row_choices,
            Some(&pop.row),
            Message::AddCapRow
        ))
        .width(86),
        container(select(
            tokens,
            "Style",
            style_choices,
            Some(&pop.style),
            Message::AddCapStyle
        ))
        .width(Length::Fill),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Bottom);

    let footer = row![
        label("Enter adds & stays ready", SANS, TINY, tokens.subtle),
        space::horizontal(),
        ghost(tokens, "Done", Some(Message::ToggleAddCap)),
        primary(
            tokens,
            "Add Cap",
            "",
            valid_w.then_some(Message::CommitAddCap),
        ),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);

    let card = container(opaque(
        column![
            row![
                label("Add a Cap", SANS_SEMIBOLD, BASE, tokens.ink),
                space::horizontal(),
                label(
                    studio.kit().map_or("", |k| k.id.as_str()),
                    MONO,
                    TINY,
                    tokens.muted
                ),
            ]
            .align_y(alignment::Vertical::Center),
            legend_input,
            cand_row,
            custom_row,
            footer,
        ]
        .spacing(8),
    ))
    .width(340.0)
    .padding(12)
    .style(move |_| container::Style {
        background: Some(tokens.surface.into()),
        border: line(tokens.brand_line, MEDIUM),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.45),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    });

    Some(
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Right)
            .padding(iced::padding::top(8).right(14))
            .into(),
    )
}

/// Floating inline typing popover anchored under a double-clicked cap on the kit sheet.
#[expect(
    clippy::too_many_lines,
    reason = "inline typing popover anchors below cap with input, script presets and actions"
)]
fn inline_type_popover(studio: &Studio) -> Option<Element<'_, Message>> {
    let inline = studio.inline_type.as_ref()?;
    if !spatial::has(&studio.keyset, inline.key) {
        return None;
    }
    let camera = studio.camera?;
    let tokens = studio.tokens;
    let (kit, key) = studio.key(inline.key);
    let rect = spatial::rect(kit, key);
    let size = studio.sheet_size;
    let bl = camera.to_screen(kurbo::Point::new(rect.x0, rect.y1), size);
    let tl = camera.to_screen(kurbo::Point::new(rect.x0, rect.y0), size);
    let pop_w = 276.0_f32;
    let pop_h = 224.0_f32;
    let left = bl.x.clamp(10.0, (size.width - pop_w - 10.0).max(10.0));
    let top = if bl.y + pop_h + 12.0 <= size.height {
        (bl.y + 8.0).max(10.0)
    } else {
        (tl.y - pop_h - 8.0).max(10.0)
    };

    let input = text_input("Type what this cap prints…", &inline.text)
        .id(iced::widget::Id::new(INLINE_TYPE_ID))
        .on_input(Message::InlineTypeChanged)
        .on_submit(Message::CommitInlineType { advance: false })
        .font(SANS)
        .size(BASE)
        .padding([6, 8])
        .style(move |_, status| input_style(tokens, status, inline.warning.is_none()));

    let warn = inline
        .warning
        .as_deref()
        .map(|w| note(w, tokens.warn, tokens.elevated));

    let preset_pill = |text_label: String, choice: PrintChoice| -> Element<'_, Message> {
        button(label(text_label, SANS_MEDIUM, TINY, tokens.ink))
            .padding([3, 7])
            .on_press(Message::InlineTypePreset(choice))
            .style(move |_, status| button::Style {
                background: Some(
                    if status == button::Status::Hovered {
                        tokens.brand_soft
                    } else {
                        tokens.elevated
                    }
                    .into(),
                ),
                border: line(tokens.divider, SMALL),
                ..button::Style::default()
            })
            .into()
    };
    let mut presets: Vec<Element<'_, Message>> = vec![preset_pill(
        format!("{} Latin", key.legend),
        PrintChoice::Latin,
    )];
    for &(script, fallback) in &[
        (Script::Hangul, '한'),
        (Script::Hiragana, 'あ'),
        (Script::Katakana, 'ア'),
        (Script::Cyrillic, 'Ф'),
        (Script::Greek, 'Ω'),
    ] {
        if let Some(ch) = script_sample(&key.legend, script) {
            let shown_ch = if ch.is_ascii_punctuation() {
                fallback
            } else {
                ch
            };
            presets.push(preset_pill(
                format!("{shown_ch} {}", script_name(script)),
                PrintChoice::Script(script),
            ));
        }
    }
    presets.push(preset_pill("— Blank".to_owned(), PrintChoice::Blank));
    let presets_row = Row::with_children(presets)
        .spacing(4)
        .wrap()
        .vertical_spacing(4);

    let footer = row![
        link(tokens, "Size, Place & Ink…", Message::Go(Tab::Legends)),
        space::horizontal(),
        ghost(tokens, "Cancel", Some(Message::CancelInlineType)),
        primary(
            tokens,
            "Apply",
            "",
            Some(Message::CommitInlineType { advance: false })
        ),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);

    let card_body = column![
        row![
            label(
                format!("Print on {}", key.legend),
                SANS_SEMIBOLD,
                XS,
                tokens.ink
            ),
            space::horizontal(),
            label("Tab → next cap", MONO, TINY, tokens.subtle),
        ]
        .align_y(alignment::Vertical::Center),
        input,
        warn,
        presets_row,
        footer,
    ]
    .spacing(8);

    let card = container(opaque(card_body))
        .width(pop_w)
        .padding(10)
        .style(move |_| container::Style {
            background: Some(tokens.surface.into()),
            border: line(tokens.brand_line, MEDIUM),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.45),
                offset: Vector::new(0.0, 6.0),
                blur_radius: 20.0,
            },
            ..container::Style::default()
        });

    Some(
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::padding::left(left).top(top))
            .into(),
    )
}

/// Floating selection action bar anchored at the top-center of the kit sheet when caps are selected.
fn floating_selection_bar(studio: &Studio) -> Option<Element<'_, Message>> {
    if studio.selected.is_empty() || studio.add_cap.is_some() {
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
        primary(
            tokens,
            "Add a Kit",
            "",
            Some(crate::kit_builder::tell(crate::kit_builder::Message::Open(
                AddKitTab::FromBoards,
            ))),
        ),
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
        let case_label = studio
            .keyset
            .placements
            .get(studio.placement)
            .and_then(|p| {
                studio
                    .project
                    .now()
                    .keyset
                    .as_deref()?
                    .placements
                    .get(&p.name)?
                    .case
                    .as_ref()
            })
            .map_or_else(|| "Case · Usual".to_owned(), |c| format!("Case · {c}"));
        let case_btn = button(label(
            case_label,
            SANS_MEDIUM,
            TINY,
            if studio.selected_case.is_selected() {
                tokens.brand
            } else {
                tokens.muted
            },
        ))
        .padding([3, 8])
        .on_press(Message::SelectCase)
        .style(move |_, status| {
            let hot = studio.selected_case.is_selected() || status == button::Status::Hovered;
            button::Style {
                background: Some(
                    if studio.selected_case.is_selected() {
                        tokens.brand_soft
                    } else if hot {
                        tokens.hover
                    } else {
                        tokens.elevated
                    }
                    .into(),
                ),
                border: line(
                    if studio.selected_case.is_selected() {
                        tokens.brand
                    } else {
                        tokens.divider
                    },
                    999.0,
                ),
                ..button::Style::default()
            }
        });
        title = title.push(case_btn);
    }
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    let backdrop = colour(studio.keyset.backdrop.hex);
    let edge = tokens.canvas_grid;
    let picture = PictureCanvas {
        picture: studio.board.as_ref().map(|board| &board.picture),
        scale: studio.scale,
        sized: Message::BoardSized,
    };
    let picture = stack![
        canvas(picture).width(Length::Fill).height(Length::Fill),
        canvas(KeyboardOverlay(studio))
            .width(Length::Fill)
            .height(Length::Fill),
    ];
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
