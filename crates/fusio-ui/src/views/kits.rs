//! Kits and colours: the kit sheet over the keyboard that wears it, between the keyset's lists and
//! the inspector.

use iced::widget::pane_grid::{self, PaneGrid};
use iced::widget::{Column, button, canvas, column, container, row, scrollable, space, stack};
use iced::{Color, Element, Length, alignment};

use super::{compare, inspector, panels};
use crate::app::{DIVIDER, Message, Part, Shown, Studio, UNIT_MM};
use crate::attempts::Compared;
use crate::canvas::kit_canvas::KitCanvas;
use crate::canvas::overlay::Overlay;
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::app_top_bar::app_top_bar;
use crate::components::{
    Choice, Tone, badge, badge_mono, color_swatch_row, ghost, hairline, kit_list_row, label, list,
    list_row, primary, section_header_with, segments, select, thin_scrollbar,
};
use crate::icons::colour;
use crate::panel::{Entry, Panel, Shelf};
use crate::theme::{BASE, MEDIUM, MONO, SANS_MEDIUM, SANS_SEMIBOLD, TINY, Tokens, XS, line};

const TABS: [(&str, bool); 4] = [
    ("Kits & Colours", true),
    ("Boards & Coverage", false),
    ("Legends & Art", false),
    ("Render Studio", false),
];

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    // Over the colourways, an editor would hide some of what it is there to compare.
    let editor = (studio.shown == Shown::Compare)
        .then(|| panels::editor(studio))
        .flatten();
    let has_editor = editor.is_some();
    let right = match editor {
        Some(editor) => {
            let editor = thin_scrollbar(tokens, scrollable(editor).height(Length::Fill));
            let content = column![editor, space().height(10), inspector::footer(studio)];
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
    let page = column![top_bar(studio), hairline(tokens), body.height(Length::Fill)];
    let page = container(page).style(|_| tokens.chrome.into());
    let panel = studio
        .panel
        .as_ref()
        .filter(|_| !has_editor)
        .map(|panel| panels::view(studio, panel));
    stack![page, panel].into()
}

fn top_bar(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keyset = &studio.keyset;
    let profile = inspector::capital(keyset.profile.as_str());
    let profile = format!("{profile} · {} bottom", keyset.bottom_row);
    let entries = Entry::all(&studio.compiled);
    let of = |shelf| {
        let entries = entries.iter().filter(|entry| entry.shelf() == shelf);
        entries.count()
    };
    let state = match (of(Shelf::Errors), of(Shelf::Hints)) {
        _ if studio.failed.is_some() => badge(tokens, Tone::Error, "Cannot draw"),
        (0, 0) => badge(tokens, Tone::Ok, "No issues"),
        (0, hints) => badge(tokens, Tone::Warn, count(hints, "hint")),
        (errors, _) => badge(tokens, Tone::Error, count(errors, "issue")),
    };
    let state = button(state)
        .padding(0)
        .on_press(match studio.panel {
            Some(Panel::Problems(_)) => Message::ClosePanel,
            _ => Message::Open(Panel::Problems(Shelf::All)),
        })
        .style(|_, _| button::Style::default());
    let actions = vec![
        ghost(
            tokens,
            "Undo",
            studio.project.history().undo_label().map(|_| Message::Undo),
        ),
        ghost(
            tokens,
            "Redo",
            studio.project.history().redo_label().map(|_| Message::Redo),
        ),
        state.into(),
        ghost(tokens, "Projects", Some(Message::Projects)),
        primary(tokens, "Render", "Ctrl R", None),
    ];
    app_top_bar(tokens, &keyset.name, profile, TABS, actions)
}

fn side<'a>(
    tokens: &'static Tokens,
    content: Element<'a, Message>,
    width: f32,
) -> Element<'a, Message> {
    let panel = container(content).width(width).height(Length::Fill);
    panel.style(|_| tokens.surface.into()).into()
}

fn vertical<'a>(tokens: &'static Tokens) -> Element<'a, Message> {
    let line = container(space().width(1).height(Length::Fill));
    line.style(|_| tokens.divider.into()).into()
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
    let kits = kits.map(|(n, kit)| kit_list_row(tokens, kit, n == studio.kit, Message::ShowKit(n)));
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
    let kits_title = section_header_with(
        tokens,
        "Kits",
        keyset.kits.len(),
        "+ Scaffold",
        Message::Open(Panel::Presets),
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
    let kit = &studio.keyset.kits[studio.kit];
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
            format!("{has}/{} covered", totals.seats),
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

/// `1 issue`, `2 issues`.
pub fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
