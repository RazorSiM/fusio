//! Kits and colours: the kit sheet over the keyboard that wears it, between the keyset's lists and
//! the inspector.

use fusio_core::profile::CapShape;
use fusio_core::surface::legends::ModifierForm;
use fusio_studio::edit::{Edit, KeyChange};
use fusio_studio::spatial::{self, KeyAt};
use iced::widget::{Column, canvas, column, container, row, scrollable, space, stack};
use iced::{Color, Element, Length, alignment};

use crate::app::{GRID, Message, Shown, Studio, UNIT_MM};
use crate::canvas::board_canvas::BoardCanvas;
use crate::canvas::kit_canvas::KitCanvas;
use crate::canvas::overlay::Overlay;
use crate::components::app_top_bar::app_top_bar;
use crate::components::{
    Tone, badge, badge_mono, color_swatch_row, field, ghost, hairline, kit_list_row, label,
    list_row, primary, section_header, segments, select, toggle_row,
};
use crate::icons::colour;
use crate::theme::{
    BASE, FULL, MD, MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, TINY,
    Tokens, XS, line,
};

const TABS: [(&str, bool); 4] = [
    ("Kits & Colours", true),
    ("Boards & Coverage", false),
    ("Legends & Art", false),
    ("Render Studio", false),
];

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let body = row![
        panel(tokens, lists(studio), 268.0),
        vertical(tokens),
        middle(studio),
        vertical(tokens),
        panel(tokens, inspector(studio), 304.0),
    ];
    let page = column![top_bar(studio), hairline(tokens), body.height(Length::Fill)];
    container(page).style(|_| tokens.chrome.into()).into()
}

fn top_bar(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keyset = &studio.keyset;
    let profile = capital(keyset.profile.as_str());
    let profile = format!("{profile} · {} bottom", keyset.bottom_row);
    let state = match &studio.failed {
        Some(_) => badge(tokens, Tone::Error, "Cannot draw"),
        None => match (
            studio.compiled.errors.len(),
            studio.compiled.advisories.len(),
        ) {
            (0, 0) => badge(tokens, Tone::Ok, "No issues"),
            (0, n) => badge(tokens, Tone::Warn, count(n, "hint")),
            (n, _) => badge(tokens, Tone::Error, count(n, "issue")),
        },
    };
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
        state,
        ghost(tokens, "Projects", None),
        primary(tokens, "Render", "Ctrl R", None),
    ];
    app_top_bar(tokens, &keyset.name, profile, TABS, actions)
}

fn panel<'a>(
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
        let press = with_style(studio, |style| style.cap.name.as_deref() == Some(name));
        color_swatch_row(tokens, name, *of, chosen_colours.contains(&name), press)
    });
    let colours = Column::with_children(colours).spacing(2);
    let styles = keyset.styles.iter().map(|style| {
        let press = with_style(studio, |other| other.name == style.name);
        let (cap, ink) = (colour(style.cap.hex), colour(style.inks.legend.colour.hex));
        let first = style.name.chars().next().unwrap_or_default().to_uppercase();
        let chip = container(label(first.to_string(), SANS_SEMIBOLD, XS, ink));
        let chip = chip.center(22).style(move |_| container::Style {
            background: Some(cap.into()),
            border: line(Color::TRANSPARENT, 4.0),
            ..container::Style::default()
        });
        let is_chosen = chosen_styles.contains(&&*style.name);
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
        column![
            section_header(tokens, "Palette", Some(keyset.palette.len())),
            colours
        ],
        column![
            section_header(tokens, "Styles", Some(keyset.styles.len())),
            styles
        ],
    ];
    let upper = container(upper.spacing(10)).padding([8, 14]);
    let upper = scrollable(upper)
        .height(Length::Fill)
        .style(move |theme, status| {
            let usual = scrollable::default(theme, status);
            let rail = scrollable::Rail {
                background: None,
                scroller: scrollable::Scroller {
                    background: tokens.border.into(),
                    border: line(Color::TRANSPARENT, FULL),
                },
                ..usual.vertical_rail
            };
            scrollable::Style {
                vertical_rail: rail,
                ..usual
            }
        });
    let bar = scrollable::Scrollbar::new()
        .width(4)
        .scroller_width(4)
        .margin(3);
    let upper = upper.direction(scrollable::Direction::Vertical(bar));
    let lower = column![
        section_header(tokens, "Kits", Some(keyset.kits.len())),
        kits
    ];
    let lower = container(lower).padding(iced::padding::horizontal(14).bottom(12));
    column![upper, lower].into()
}

/// Select every key whose style is like this.
fn with_style(studio: &Studio, is: impl Fn(&fusio_core::kit::kit::Style) -> bool) -> Message {
    let keys = spatial::keys(&studio.keyset).filter(|(_, _, key)| is(&key.style));
    Message::Select(keys.map(|(at, _, _)| at).collect())
}

// ------------------------------------------------------------------------------- the middle

fn middle(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let show = |name, shown| (name, studio.shown == shown, Some(Message::Show(shown)));
    let shown = [
        show("Split View", Shown::Split),
        show("Kit Sheet", Shown::Sheet),
        show("Keyboard", Shown::Keyboard),
    ];
    let zoom = studio.camera.map_or(0.0, |camera| camera.zoom);
    // At 100% a cap is as large as on paper, at the usual 96 pixels to an inch.
    let zoom = zoom / (UNIT_MM / 25.4 * 96.0) * 100.0;
    let bar = row![
        segments(tokens, shown, Length::Shrink),
        label(format!("Snap {GRID}u"), MONO, XS, tokens.subtle),
        space::horizontal(),
        ghost(tokens, "Fit", Some(Message::Fit)),
        badge_mono(tokens, Tone::Neutral, format!("{zoom:.0}%")),
    ];
    let bar = container(bar.spacing(10).align_y(alignment::Vertical::Center));
    let bar = bar.padding([8, 14]).style(|_| tokens.surface.into());
    let sheet = || sheet(studio);
    let keyboard = || keyboard(studio);
    let content: Element<_> = match studio.shown {
        Shown::Sheet => sheet(),
        Shown::Keyboard => keyboard(),
        Shown::Split => column![
            container(sheet()).height(Length::FillPortion(56)),
            hairline(tokens),
            container(keyboard()).height(Length::FillPortion(44)),
        ]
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
    column![container(title).padding([8, 14]), canvases].into()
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
    let picture = canvas(BoardCanvas(studio))
        .width(Length::Fill)
        .height(Length::Fill);
    let picture = container(picture)
        .padding(1)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: line(edge, MEDIUM),
            ..container::Style::default()
        });
    let content = column![container(title).height(22), picture].spacing(10);
    container(content)
        .padding(iced::padding::all(14).top(12))
        .into()
}

// ---------------------------------------------------------------------------- the inspector

fn inspector(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let content = match studio.selected[..] {
        [] => of_keyset(studio),
        [only] => of_key(studio, only),
        _ => of_keys(studio),
    };
    let file = &studio.keyset.kits[studio.kit].file;
    let (state, ink) = if studio.unsaved.is_some() {
        ("● Not saved", tokens.error)
    } else if studio.project.locked().any(|locked| locked == file) {
        ("● Locked", tokens.warn)
    } else if studio.is_changed() {
        ("● Saving", tokens.warn)
    } else {
        ("● Saved", tokens.ok)
    };
    let bad = [&studio.unsaved, &studio.refused].into_iter().flatten();
    let bad = bad.map(|why| note(why, tokens.error, tokens.error_soft));
    let news = studio.news.iter();
    let news = news.map(|what| note(what, tokens.brand, tokens.brand_soft));
    let notes = Column::with_children(bad.chain(news)).spacing(6);
    let footer = row![
        label(state, MONO, MONO_SMALL, ink),
        space::horizontal(),
        label(file, MONO, MONO_SMALL, tokens.subtle),
    ];
    let content = column![
        content,
        space::vertical(),
        notes,
        column![hairline(tokens), footer].spacing(10),
    ];
    container(content).padding([14, 16]).into()
}

/// A few words that matter now.
fn note(words: &str, ink: Color, ground: Color) -> Element<'_, Message> {
    let words = iced::widget::text(words).font(SANS).size(XS).color(ink);
    let note = container(words).padding([8, 10]).width(Length::Fill);
    note.style(move |_| container::Style {
        background: Some(ground.into()),
        border: line(ink.scale_alpha(0.35), SMALL),
        ..container::Style::default()
    })
    .into()
}

fn heading<'a>(
    tokens: &'static Tokens,
    title: impl Into<String>,
    path: impl Into<String>,
    about: String,
) -> Element<'a, Message> {
    let title = row![
        container(label(title.into(), SANS_SEMIBOLD, MD, tokens.ink))
            .width(Length::Fill)
            .clip(true),
        badge_mono(tokens, Tone::Brand, path),
    ];
    let about = label(about, MONO, XS, tokens.muted);
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    column![title, about, space().height(4), hairline(tokens)]
        .spacing(6)
        .into()
}

fn of_key(studio: &Studio, at: KeyAt) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let (kit, key) = studio.key(at);
    let entry = studio.entry(at);
    let units = |value: f64| format!("{value:.2}");
    let homing = match (entry.and_then(|entry| entry.homing), key.cap.homing()) {
        (Some(own), _) => capital(own.as_str()),
        (None, Some(usual)) => format!("{} (default)", capital(usual.as_str())),
        (None, None) => "None (default)".to_owned(),
    };
    let shape = match key.cap.shape() {
        CapShape::BigEnter => "Big-Ass Enter".to_owned(),
        shape => capital(shape.as_str()),
    };
    let style = &key.style;
    let name = |colour: &fusio_core::schema::ResolvedColour| {
        colour
            .name
            .clone()
            .unwrap_or_else(|| colour.hex.to_string())
    };
    let colours = format!("{} / {}", name(&style.cap), name(&style.inks.legend.colour));
    let form = entry
        .and_then(|entry| entry.form)
        .unwrap_or(kit.options.mods);
    let form = [
        ("Text", ModifierForm::Text),
        ("Icon", ModifierForm::Icon),
        ("Both", ModifierForm::Both),
    ]
    .map(|(name, of)| {
        let change = KeyChange {
            form: Some(Some(of)),
            ..KeyChange::default()
        };
        let keys = vec![at.in_file(&studio.keyset)];
        let edit = Edit::ChangeKeys { keys, change };
        (name, form == of, Some(Message::Edit(edit)))
    });
    let art = entry.and_then(|entry| entry.art.as_ref());
    let art = art.map_or_else(|| "None".to_owned(), |art| art.name.clone());

    let geometry = column![
        section_header(tokens, "Cap Geometry", None),
        row![
            field(tokens, "X Pos", units(key.rect.x0), "u"),
            field(tokens, "Y Pos", units(key.rect.y0), "u"),
            field(
                tokens,
                "Rotation",
                format!("{:.1}", key.rotation_deg),
                "deg"
            ),
        ]
        .spacing(6),
        row![
            field(tokens, "Width", units(key.cap.width()), "u"),
            field(tokens, "Height", units(key.cap.height()), "u"),
        ]
        .spacing(8),
        row![
            select(tokens, "Sculpt Row", key.cap.row().as_str()),
            select(tokens, "Shape", shape),
        ]
        .spacing(8),
        select(tokens, "Homing Mark", homing),
        toggle_row(
            tokens,
            "Clear indicator window",
            "Acrylic insert on front wall",
            key.cap.window(),
        ),
    ];
    let look = column![
        section_header(tokens, "Style & Legend", None),
        select(tokens, "Style", format!("{} ({colours})", style.name)),
        field(tokens, "Legend (id or text:…)", &key.legend, ""),
        column![
            label("Modifier Form", SANS_MEDIUM, XS, tokens.muted),
            segments(tokens, form, Length::Fill),
        ]
        .spacing(4),
        field(tokens, "Novelty", art, ""),
    ];
    let path = format!("{}.{}", kit.id, key.path());
    let title = heading(tokens, &key.legend, path, key.cap.to_string());
    column![title, geometry.spacing(8), look.spacing(8)]
        .spacing(10)
        .into()
}

fn of_keys(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let mut styles: Vec<(&str, usize)> = Vec::new();
    for &at in &studio.selected {
        let name = &*studio.key(at).1.style.name;
        match styles.iter_mut().find(|(known, _)| *known == name) {
            Some((_, count)) => *count += 1,
            None => styles.push((name, 1)),
        }
    }
    let rows = styles.into_iter().map(|(name, count)| {
        let content = row![
            label(name, SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
            label(format!("{count} keys"), MONO, MONO_SMALL, tokens.subtle),
        ];
        content.padding([6, 0]).into()
    });
    let count = studio.selected.len();
    let title = heading(
        tokens,
        format!("{count} keys"),
        "selection",
        "Drag one to move all".into(),
    );
    let styles = column![
        section_header(tokens, "Styles", None),
        Column::with_children(rows),
    ];
    column![title, styles].spacing(10).into()
}

fn of_keyset(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keyset = &studio.keyset;
    let caps: usize = keyset.kits.iter().map(|kit| kit.keys.len()).sum();
    let about = format!("{} kits · {caps} caps", keyset.kits.len());
    let backdrop = &keyset.backdrop;
    let backdrop = backdrop
        .name
        .clone()
        .unwrap_or_else(|| backdrop.hex.to_string());
    let content = column![
        section_header(tokens, "Keyset", None),
        select(tokens, "Profile", capital(keyset.profile.as_str())),
        select(tokens, "Bottom Row", keyset.bottom_row.as_str()),
        select(tokens, "Backdrop", backdrop),
        field(tokens, "Margin", format!("{:.2}", keyset.margin), "u"),
    ];
    let hints = [
        "Click or draw a box to select keys",
        "Shift adds, Alt lets keys go anywhere",
        "Wheel zooms, middle button moves",
        "Arrows move by the grid, with Shift by 1u",
        "Ctrl D copies, Delete deletes",
        "Ctrl Z undoes, Ctrl 0 fits",
    ];
    let hints = hints.map(|hint| label(hint, SANS, XS, tokens.subtle).into());
    let title = heading(tokens, &keyset.name, "keyset.json", about);
    column![
        title,
        content.spacing(8),
        space().height(6),
        Column::with_children(hints).spacing(4)
    ]
    .spacing(10)
    .into()
}

/// `1 issue`, `2 issues`.
fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn capital(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
