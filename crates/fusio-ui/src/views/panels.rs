//! What opens over the kit sheet: the editors of a colour and a style, the list of problems, and the
//! kits that can be added.

use fusio_core::kit::templates::KitPreset;
use fusio_core::material::{Finish, InkProcess};
use fusio_core::schema::{PaletteColour, Style};
use fusio_core::surface::InkChannel;
use fusio_studio::compiled::Advisory;
use fusio_studio::edit::Edit;
use fusio_studio::spatial::KeyAt;
use iced::widget::{
    Column, button, canvas, column, container, opaque, row, scrollable, space, text,
};
use iced::{Color, Element, Length, Shadow, Vector, alignment};

use super::inspector::{capital, process_name};
use super::kits::count;
use crate::app::{Message, Studio};
use crate::canvas::cap_canvas::CapCanvas;
use crate::components::color_picker::{colour_field, hue_line};
use crate::components::{
    Choice, Tone, badge, badge_mono, danger, field, ghost, hairline, label, list, list_row,
    primary, secondary, section_header, segments, thin_scrollbar,
};
use crate::hsv::Hsv;
use crate::icons::colour;
use crate::panel::{Entry, Panel, Shelf};
use crate::theme::{
    BASE, MD, MEDIUM, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL,
    Tokens, XS, line,
};
use crate::typing::Field;

/// The panel that is open, where it belongs.
pub fn view<'a>(studio: &'a Studio, panel: &'a Panel) -> Element<'a, Message> {
    let (content, width) = match panel {
        Panel::Colour { name, hsv } => (of_colour(studio, name, *hsv), 420.0),
        Panel::Style { name } => (of_style(studio, name), 420.0),
        Panel::Problems(shelf) => (problems(studio, *shelf), 480.0),
        Panel::Presets => (presets(studio), 420.0),
    };
    let tokens = studio.tokens;
    let panel = container(content)
        .width(width)
        .padding(1)
        .style(move |_| container::Style {
            background: Some(tokens.surface.into()),
            border: line(tokens.border, MEDIUM),
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.45),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 32.0,
            },
            ..container::Style::default()
        });
    // Clicks on it are not for the sheet below.
    let panel = opaque(panel);
    let around = container(panel).width(Length::Fill).height(Length::Fill);
    match &studio.panel {
        Some(Panel::Problems(_)) => around
            .align_right(Length::Fill)
            .padding(iced::padding::top(56).right(12).bottom(12)),
        Some(Panel::Presets) => around
            .align_bottom(Length::Fill)
            .padding(iced::padding::left(276).bottom(12).top(56)),
        _ => around.padding(iced::padding::left(276).top(56).bottom(12)),
    }
    .into()
}

/// A panel's title, what it is about, and what is below that.
fn frame<'a>(
    tokens: &'static Tokens,
    title: Element<'a, Message>,
    content: Element<'a, Message>,
    footer: Element<'a, Message>,
) -> Element<'a, Message> {
    let bar = |content| {
        let bar = container(content).padding([10, 16]).width(Length::Fill);
        bar.style(|_| container::Style {
            background: Some(tokens.chrome.into()),
            border: line(Color::TRANSPARENT, MEDIUM),
            ..container::Style::default()
        })
    };
    column![
        bar(title),
        hairline(tokens),
        container(content).padding(16),
        hairline(tokens),
        bar(footer),
    ]
    .into()
}

fn chip<'a>(tokens: &'static Tokens, fill: Color, side: f32) -> Element<'a, Message> {
    let edge = if tokens.is_dark() {
        Color::WHITE
    } else {
        Color::BLACK
    };
    container(space().width(side).height(side))
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: line(edge.scale_alpha(0.18), 4.0),
            ..container::Style::default()
        })
        .into()
}

fn title<'a>(tokens: &Tokens, words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    label(words, SANS_SEMIBOLD, MD, tokens.ink).into()
}

fn centred(row: iced::widget::Row<'_, Message>, spacing: f32) -> Element<'_, Message> {
    row.spacing(spacing)
        .align_y(alignment::Vertical::Center)
        .into()
}

// ----------------------------------------------------------------------------------- a colour

fn of_colour<'a>(studio: &'a Studio, name: &'a str, hsv: Hsv) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let keyset = studio.project.now().keyset.as_deref();
    let own = keyset.and_then(|keyset| keyset.palette.get(name));
    let own = own.cloned().unwrap_or(PaletteColour::from(hsv.hex()));
    let swatch = own.swatch.clone().unwrap_or_default();
    let lab = own.hex.to_lab();
    let lab = row![
        label("CIE Lab (D65)", MONO, MONO_SMALL, tokens.muted),
        space::horizontal(),
        label(
            format!("L* {:.1}  a* {:.1}  b* {:.1}", lab.l, lab.a, lab.b),
            MONO,
            MONO_SMALL,
            tokens.ink
        ),
    ];
    let lab = container(lab).padding([8, 10]).style(|_| container::Style {
        background: Some(tokens.canvas.into()),
        border: line(tokens.divider, SMALL),
        ..container::Style::default()
    });
    let finish = |finish: Finish, name: &'a str, hint: &'a str| {
        let edit = Edit::SetColour {
            name: studio.panel_name().to_owned(),
            colour: PaletteColour {
                finish,
                ..own.clone()
            },
        };
        card(
            tokens,
            name,
            hint,
            own.finish == finish,
            Some(Message::Edit(edit)),
        )
    };
    let content = column![
        colour_field(tokens, hsv),
        hue_line(tokens, hsv),
        field(studio, "Name", Field::ColourName, name, ""),
        row![
            field(
                studio,
                "Measured Hex",
                Field::ColourHex,
                own.hex.to_string(),
                ""
            ),
            field(
                studio,
                "Physical Ref (optional)",
                Field::ColourSwatch,
                swatch,
                ""
            ),
        ]
        .spacing(8),
        lab,
        section_header(tokens, "Plastic Finish", None),
        row![
            finish(Finish::Solid, "Solid ABS", "3-scale dome grain"),
            finish(Finish::Metallic, "Metallic ABS", "Aluminium flake + swirl"),
        ]
        .spacing(8),
        row![
            card(tokens, "Matte PBT", "Planned", false, None),
            card(tokens, "Frosted PC", "Planned", false, None),
        ]
        .spacing(8),
    ];
    let (used, caps) = colour_uses(studio, name);
    let head = row![
        chip(tokens, colour(own.hex), 18.0),
        title(tokens, "Edit Colour"),
        space::horizontal(),
        badge_mono(tokens, Tone::Ok, "sRGB · D65"),
    ];
    let footer = row![
        ghost(
            tokens,
            used,
            (!caps.is_empty()).then_some(Message::Select(caps))
        ),
        space::horizontal(),
        danger(
            tokens,
            "Delete",
            Message::Edit(Edit::DeleteColour(name.to_owned()))
        ),
        primary(tokens, "Done", "", Some(Message::ClosePanel)),
    ];
    frame(
        tokens,
        centred(head, 8.0),
        content.spacing(12).into(),
        centred(footer, 8.0),
    )
}

/// How much a colour is used, and the caps that are moulded in it.
fn colour_uses(studio: &Studio, name: &str) -> (String, Vec<KeyAt>) {
    let keyset = studio.project.now().keyset.iter();
    let styles = keyset.flat_map(|keyset| keyset.styles.iter());
    let names = |style: &Style| {
        style.cap == name || InkChannel::ALL.iter().any(|ink| style.ink(*ink) == name)
    };
    let styles = styles.filter(|(_, style)| names(style)).count();
    let caps = studio.keys_like(|style| style.cap.name.as_deref() == Some(name));
    let used = format!(
        "In {}, on {}",
        count(styles, "style"),
        count(caps.len(), "cap")
    );
    (used, caps)
}

/// A choice with a line about it.
fn card<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    hint: &'a str,
    is_chosen: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    let ink = if press.is_some() {
        tokens.ink
    } else {
        tokens.subtle
    };
    let copy = column![
        label(name, SANS_MEDIUM, SM, ink),
        label(hint, SANS, XS, tokens.subtle),
    ];
    button(copy.spacing(2))
        .padding([8, 10])
        .width(Length::Fill)
        .on_press_maybe(press)
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            let ground = if is_chosen || hovered {
                tokens.hover
            } else {
                tokens.elevated
            };
            button::Style {
                background: Some(ground.into()),
                border: line(
                    if is_chosen {
                        tokens.brand
                    } else {
                        tokens.divider
                    },
                    SMALL,
                ),
                ..button::Style::default()
            }
        })
        .into()
}

// ------------------------------------------------------------------------------------ a style

fn of_style<'a>(studio: &'a Studio, name: &'a str) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let keyset = studio.project.now().keyset.as_deref();
    let Some(own) = keyset.and_then(|keyset| keyset.styles.get(name)) else {
        return space().into();
    };
    let caps = studio.keys_like(|style| style.name == name);
    let set = {
        let name = name.to_owned();
        move |style: Style| {
            Message::Edit(Edit::SetStyle {
                name: name.clone(),
                style,
            })
        }
    };
    let colours = move || -> Vec<Choice<Option<String>>> {
        let names = keyset.into_iter().flat_map(|keyset| keyset.palette.names());
        names
            .map(|name| Choice::new(Some(name.to_owned()), name))
            .collect()
    };

    let preview = style_preview(studio, &caps);
    let cap = {
        let (own, set) = (own.clone(), set.clone());
        let chosen = Some(own.cap.clone());
        list(tokens, colours(), Some(&chosen), move |cap| {
            set(Style {
                cap: cap.unwrap_or_default(),
                ..own.clone()
            })
        })
    };
    let inks = InkChannel::ALL
        .iter()
        .map(|&ink| ink_row(studio, own, ink, colours(), set.clone()));
    let content = column![
        preview,
        row![
            field(studio, "Name", Field::StyleName, name, ""),
            column![
                label("Cap Palette Colour", SANS_MEDIUM, XS, tokens.muted),
                cap
            ]
            .spacing(4),
        ]
        .spacing(8),
        section_header(tokens, "Inks & Process", Some(3)),
        Column::with_children(inks).spacing(6),
    ];
    let kits: std::collections::BTreeSet<usize> = caps.iter().map(|at| at.kit).collect();
    let used = format!(
        "On {} in {}",
        count(caps.len(), "cap"),
        count(kits.len(), "kit")
    );
    let head = row![
        title(tokens, "Edit Style"),
        space::horizontal(),
        badge_mono(tokens, Tone::Brand, format!("styles.{name}"))
    ];
    let footer = row![
        ghost(
            tokens,
            used,
            (!caps.is_empty()).then_some(Message::Select(caps))
        ),
        space::horizontal(),
        danger(
            tokens,
            "Delete",
            Message::Edit(Edit::DeleteStyle(name.to_owned()))
        ),
        primary(tokens, "Done", "", Some(Message::ClosePanel)),
    ];
    frame(
        tokens,
        centred(head, 8.0),
        content.spacing(12).into(),
        centred(footer, 8.0),
    )
}

/// A cap that has a style, if there is one.
fn style_preview<'a>(studio: &'a Studio, caps: &[KeyAt]) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let shown = caps.iter().copied().min_by_key(|&at| {
        // A 1u or 1.25u cap with something on it shows most.
        let (_, key) = studio.key(at);
        let is_odd = key.form.items.is_empty() || key.rotation_deg != 0.0 || key.cap.height() > 1.0;
        (is_odd, (key.cap.width() * 100.0) as i32, at)
    });
    let picture: Element<_> = shown.map_or_else(
        || chip(tokens, Color::TRANSPARENT, 64.0),
        |key| {
            canvas(CapCanvas { studio, key })
                .width(76)
                .height(72)
                .into()
        },
    );
    let about = column![
        label("Live Style Preview", SANS_SEMIBOLD, SM, tokens.ink),
        text("Each ink has a colour, and is moulded or printed.")
            .font(SANS)
            .size(XS)
            .color(tokens.muted),
    ];
    let preview = container(centred(row![picture, about.spacing(4)], 14.0));
    let preview = preview
        .padding(12)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(tokens.canvas.into()),
            border: line(tokens.divider, MEDIUM),
            ..container::Style::default()
        });
    preview.into()
}

fn ink_row<'a>(
    studio: &'a Studio,
    own: &'a Style,
    ink: InkChannel,
    mut colours: Vec<Choice<Option<String>>>,
    set: impl Fn(Style) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let hex = |name: &str| {
        let keyset = studio.project.now().keyset.as_deref()?;
        Some(colour(keyset.palette.get(name)?.hex))
    };
    let chosen = match ink {
        InkChannel::Legend => Some(own.legend.clone()),
        InkChannel::Sub => own.sub.clone(),
        InkChannel::Sub2 => own.sub2.clone(),
    };
    if ink != InkChannel::Legend {
        colours.insert(0, Choice::new(None, "As legend"));
    }
    let processes = InkProcess::ALL.iter().map(|&process| {
        let mut style = own.clone();
        // Say it only where it is not the usual way.
        style.process.remove(&ink);
        if style.process(ink) != process {
            style.process.insert(ink, process);
        }
        (
            process_name(process),
            own.process(ink) == process,
            Some(set(style)),
        )
    });
    let processes: Vec<_> = processes.collect();
    let choose = {
        let own = own.clone();
        move |colour: Option<String>| {
            let mut style = own.clone();
            match ink {
                InkChannel::Legend => style.legend = colour.unwrap_or_default(),
                InkChannel::Sub => style.sub = colour,
                InkChannel::Sub2 => style.sub2 = colour,
            }
            set(style)
        }
    };
    let content = row![
        chip(
            tokens,
            hex(own.ink(ink)).unwrap_or(Color::TRANSPARENT),
            14.0
        ),
        container(label(ink.as_str(), MONO_MEDIUM, XS, tokens.ink)).width(46),
        container(list(tokens, colours, Some(&chosen), choose)).width(Length::Fill),
        segments(tokens, processes, Length::Shrink),
    ];
    container(centred(content, 8.0))
        .padding([6, 8])
        .style(|_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

// ------------------------------------------------------------------------------- the problems

fn problems(studio: &Studio, shelf: Shelf) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let entries = Entry::all(&studio.compiled);
    let on = |shelf: Shelf| {
        entries
            .iter()
            .filter(|entry| entry.shelf() == shelf)
            .count()
    };
    let (errors, hints) = (on(Shelf::Errors), on(Shelf::Hints));
    let shelves = [
        (Shelf::All, "All", entries.len()),
        (Shelf::Errors, "Errors", errors),
        (Shelf::Hints, "Hints", hints),
        (Shelf::Passed, "Passed", on(Shelf::Passed)),
    ];
    let names: Vec<_> = shelves
        .iter()
        .map(|(of, name, count)| (*of, format!("{name} ({count})")))
        .collect();
    let shelves = names.into_iter().map(|(of, name)| {
        let is_on = of == shelf;
        let ink = if is_on { tokens.brand } else { tokens.muted };
        let choice = button(label(name, SANS_MEDIUM, XS, ink)).padding([4, 10]);
        let choice = choice.on_press(Message::Open(Panel::Problems(of)));
        choice
            .style(move |_, _| button::Style {
                background: is_on.then(|| tokens.brand_soft.into()),
                border: line(
                    if is_on {
                        tokens.brand_line
                    } else {
                        tokens.divider
                    },
                    999.0,
                ),
                ..button::Style::default()
            })
            .into()
    });
    let shelves = iced::widget::Row::with_children(shelves).spacing(6);
    let shown = entries
        .into_iter()
        .filter(|entry| shelf == Shelf::All || entry.shelf() == shelf);
    let shown: Vec<_> = shown.map(|entry| of_entry(studio, &entry)).collect();
    let nothing = shown
        .is_empty()
        .then(|| label("Nothing here", SANS, SM, tokens.subtle));
    let shown = container(Column::with_children(shown).spacing(8)).padding(iced::padding::right(8));
    let shown = scrollable(shown).width(Length::Fill);
    let content = column![shelves, nothing, thin_scrollbar(tokens, shown)].spacing(12);
    let content = container(content).max_height(620);

    let active = match (errors, hints) {
        (0, 0) => badge(tokens, Tone::Ok, "All right"),
        (0, hints) => badge(tokens, Tone::Warn, format!("{hints} to look at")),
        (errors, _) => badge(tokens, Tone::Error, format!("{errors} to correct")),
    };
    let head = row![
        title(tokens, "Live Validation Diagnostics"),
        active,
        space::horizontal(),
        ghost(tokens, "Close", Some(Message::ClosePanel)),
    ];
    let (code, ink) = if studio.compiled.errors.is_empty() {
        ("exit code 0", tokens.ok)
    } else {
        ("exit code 2", tokens.error)
    };
    let footer = row![
        label("fusio validate", MONO, MONO_SMALL, tokens.subtle),
        space::horizontal(),
        label(code, MONO, MONO_SMALL, ink),
    ];
    frame(tokens, centred(head, 8.0), content.into(), footer.into())
}

fn of_entry<'a>(studio: &Studio, entry: &Entry) -> Element<'a, Message> {
    let tokens = studio.tokens;
    match entry {
        Entry::Error(error) => {
            let place = match error.path.as_str() {
                "" => error.file.clone(),
                path => format!("{} · {path}", error.file),
            };
            let show = studio
                .key_of(error)
                .map(|at| ("Show the key", Message::ShowKey(at)));
            diagnostic_item(
                tokens,
                tokens.error,
                error.code.to_string(),
                place,
                error.message.clone(),
                show,
            )
        }
        Entry::Missing(board, cap) => {
            let own = format!("{} {} {}", cap.cap.row(), cap.cap.size(), cap.legend);
            let words = match cap.count {
                1 => format!("Its kits have no {own}."),
                count => format!("Its kits lack {count} of {own}."),
            };
            let action = studio.kit_for(board).map(|kit| {
                let name = format!("+ Add {} to {kit}", cap.legend);
                let add = Message::AddMissing {
                    kit,
                    cap: (*cap).clone(),
                };
                (name, add)
            });
            item(
                tokens,
                tokens.error,
                "missing-cap".into(),
                format!("placements.{board}"),
                words,
                action,
            )
        }
        Entry::Hint(hint) => {
            let words = format!(
                "{} is {}, and this seat is {}.",
                hint.legend,
                hint.has.row(),
                hint.needs.row()
            );
            let place = format!("placements.{} · {}", hint.board, hint.seat);
            diagnostic_item(
                tokens,
                tokens.warn,
                Advisory::CODE.to_owned(),
                place,
                words,
                None,
            )
        }
        Entry::Covered(board, seats) => {
            let words = format!("Every one of its {seats} seats has the right cap.");
            diagnostic_item(
                tokens,
                tokens.ok,
                "covered".into(),
                format!("placements.{board}"),
                words,
                None,
            )
        }
        Entry::Valid => {
            let keyset = &studio.keyset;
            let caps: usize = keyset.kits.iter().map(|kit| kit.keys.len()).sum();
            let place = format!("{} kits · {caps} caps", keyset.kits.len());
            let words = "No key lies on another, and every colour, style and legend is there.";
            diagnostic_item(tokens, tokens.ok, "valid".into(), place, words.into(), None)
        }
    }
}

fn diagnostic_item<'a>(
    tokens: &'static Tokens,
    ink: Color,
    code: String,
    place: String,
    words: String,
    action: Option<(&str, Message)>,
) -> Element<'a, Message> {
    let action = action.map(|(name, press)| (name.to_owned(), press));
    item(tokens, ink, code, place, words, action)
}

/// What is so, where, and what can be done.
fn item<'a>(
    tokens: &'static Tokens,
    ink: Color,
    code: String,
    place: String,
    words: String,
    action: Option<(String, Message)>,
) -> Element<'a, Message> {
    let place = container(label(place, MONO, MONO_SMALL, tokens.subtle)).clip(true);
    let head = row![
        label(code, MONO_MEDIUM, XS, ink),
        space::horizontal(),
        place
    ]
    .spacing(8);
    let action = action.map(|(name, press)| {
        let button = secondary(tokens, name, press);
        container(button).align_right(Length::Fill)
    });
    let copy = column![
        head,
        text(words).font(SANS).size(SM).color(tokens.ink),
        action
    ]
    .spacing(4);
    let card = move |ground: Color| {
        move |_: &iced::Theme| container::Style {
            background: Some(ground.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..container::Style::default()
        }
    };
    // What shows of the ground is a bar at the left.
    let copy = container(copy).padding([8, 10]).width(Length::Fill);
    container(copy.style(card(tokens.elevated)))
        .padding(iced::padding::left(3))
        .style(card(ink))
        .into()
}

// ------------------------------------------------------------------------------- kits to add

fn presets(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let about = |preset: KitPreset| match preset {
        KitPreset::TklBase => ("TKL base", "ANSI, 87 keys"),
        KitPreset::SixtyFive => ("65%", "ANSI with a gap before the arrows, 71 keys"),
        KitPreset::Hhkb => ("HHKB 60%", "With a 7u spacebar, 60 keys"),
        KitPreset::Numpad => ("Numpad", "17 keys"),
        KitPreset::Iso => ("TKL ISO", "ISO, 88 keys"),
        KitPreset::Forty => ("40% 12x4", "With a 2u spacebar, 47 keys"),
        KitPreset::FortyStaggered => ("40% staggered", "With a 6.25u spacebar, 43 keys"),
        KitPreset::Tsangan => ("Tsangan bottom row", "With a 7u spacebar, 7 keys"),
        KitPreset::Alice => ("Alice extras", "What an Alice needs besides a base kit"),
        KitPreset::Split => ("Split extras", "What a split board needs besides a 40% kit"),
    };
    let rows = KitPreset::ALL.iter().map(|&preset| {
        let (name, hint) = about(preset);
        let content = column![
            label(name, SANS_MEDIUM, BASE, tokens.ink),
            label(hint, SANS, XS, tokens.subtle),
        ];
        list_row(
            tokens,
            content.spacing(1),
            [6, 8],
            false,
            Message::AddPreset(preset),
        )
    });
    let head = row![
        title(tokens, "Add a Kit"),
        space::horizontal(),
        ghost(tokens, "Close", Some(Message::ClosePanel)),
    ];
    let words = format!(
        "They are {} caps, in the keyset's own styles.",
        capital(studio.keyset.profile.as_str())
    );
    let footer = label(words, SANS, XS, tokens.subtle);
    let rows = Column::with_children(rows).spacing(2);
    frame(tokens, centred(head, 8.0), rows.into(), footer.into())
}

/// The name of a colour or a style that may be typed right now.
impl Studio {
    fn panel_name(&self) -> &str {
        match &self.panel {
            Some(Panel::Colour { name, .. } | Panel::Style { name }) => name,
            _ => "",
        }
    }
}
