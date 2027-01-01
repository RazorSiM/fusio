//! What opens over the kit sheet: the editors of a colour and a style, the list of problems, and the
//! kits that can be added.

use fusio_core::colour::HexColour;
use fusio_core::kit::keyset::DEFAULT_COLOURWAY;
use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::coverage::{SeatStatus, Totals};
use fusio_core::material::{Finish, InkProcess};
use fusio_core::schema::{PaletteColour, Style};
use fusio_core::surface::InkChannel;
use fusio_studio::colourways::Seen;
use fusio_studio::compiled::Advisory;
use fusio_studio::edit::Edit;
use fusio_studio::spatial::KeyAt;
use iced::widget::{
    Column, Row, button, canvas, column, container, opaque, responsive, row, scrollable, space,
    text,
};
use iced::{Color, Element, Length, Shadow, Vector, alignment};

use super::inspector::{process_name, profile_name};
use super::project::count;
use crate::app::{Message, Studio};
use crate::canvas::cap_canvas::CapCanvas;
use crate::components::color_picker::{colour_field, hue_line};
use crate::components::{
    Choice, Tone, badge, badge_mono, chip, danger, field, ghost, hairline, label, list, list_row,
    primary, secondary, section_header, segments, thin_scrollbar,
};
use crate::hsv::Hsv;
use crate::icons::colour;
use crate::panel::{Entry, Panel, Shelf};
use crate::theme::{
    BASE, LG, MD, MEDIUM, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM,
    SMALL, Tokens, XS, line,
};
use crate::typing::Field;

/// How wide the docked editors are.
pub const EDITOR: f32 = 420.0;

/// The editor that is open, if one is, for a column of its own.
pub fn editor(studio: &Studio) -> Option<Element<'_, Message>> {
    match studio.panel.as_ref()? {
        Panel::Colour { name, hsv } => Some(of_colour(studio, name, *hsv, None)),
        Panel::Style { name } => Some(of_style(studio, name, None)),
        Panel::Problems(_) | Panel::Presets | Panel::Iso => None,
    }
}

/// How much of the window's height is not the panel's: the bar at the top, and a little below it.
const AROUND: f32 = 56.0 + 12.0;
/// How high its title and its footer are at the most, with the lines round and between them.
const BARS: f32 = 2.0 * 47.0 + 4.0;

/// The panel that is open, where it belongs. What is between its title and its footer scrolls if the
/// window is too low for it.
pub fn view<'a>(studio: &'a Studio, panel: &'a Panel) -> Element<'a, Message> {
    responsive(move |window| placed(studio, panel, (window.height - AROUND - BARS).max(60.0)))
        .into()
}

fn placed<'a>(studio: &'a Studio, panel: &'a Panel, room: f32) -> Element<'a, Message> {
    let room = Some(room);
    let (content, width) = match panel {
        Panel::Colour { name, hsv } => (of_colour(studio, name, *hsv, room), EDITOR),
        Panel::Style { name } => (of_style(studio, name, room), EDITOR),
        Panel::Problems(shelf) => (problems(studio, *shelf, room), 480.0),
        Panel::Presets => (presets(studio, room), EDITOR),
        Panel::Iso => (super::iso::view(studio, room), 540.0),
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
        Some(Panel::Presets | Panel::Iso) => around
            .align_bottom(Length::Fill)
            .padding(iced::padding::left(276).bottom(12).top(56)),
        _ => around.padding(iced::padding::left(276).top(56).bottom(12)),
    }
    .into()
}

/// A panel's title, what it is about, and what is below that. `room`: as high as what it is about may
/// be. `None`: something round it scrolls.
pub(super) fn frame<'a>(
    tokens: &'static Tokens,
    title: Element<'a, Message>,
    content: Element<'a, Message>,
    footer: Element<'a, Message>,
    room: Option<f32>,
) -> Element<'a, Message> {
    let bar = |content| {
        let bar = container(content).padding([10, 16]).width(Length::Fill);
        bar.style(|_| container::Style {
            background: Some(tokens.chrome.into()),
            border: line(Color::TRANSPARENT, MEDIUM),
            ..container::Style::default()
        })
    };
    let content = container(content).padding(16);
    let content: Element<_> = match room {
        Some(room) => container(thin_scrollbar(tokens, scrollable(content)))
            .max_height(room)
            .into(),
        None => thin_scrollbar(tokens, scrollable(content).height(Length::Fill)),
    };
    column![
        bar(title),
        hairline(tokens),
        content,
        hairline(tokens),
        bar(footer),
    ]
    .into()
}

pub(super) fn title<'a>(
    tokens: &Tokens,
    words: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    label(words, SANS_SEMIBOLD, MD, tokens.ink).into()
}

pub(super) fn centred(row: iced::widget::Row<'_, Message>, spacing: f32) -> Element<'_, Message> {
    row.spacing(spacing)
        .align_y(alignment::Vertical::Center)
        .into()
}

// ----------------------------------------------------------------------------------- contrast

fn relative_luminance(hex: HexColour) -> f64 {
    let [r, g, b] = hex.to_linear();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG 2.1 contrast ratio between two sRGB colours, in `[1.0, 21.0]`.
#[must_use]
pub fn contrast_ratio(a: HexColour, b: HexColour) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Highest-contrast palette colour against `against`, excluding `exclude`.
fn best_contrast_colour(
    seen: Seen<'_>,
    against: HexColour,
    exclude: &str,
) -> Option<(String, f64)> {
    seen.colours()
        .filter(|&name| name != exclude)
        .filter_map(|name| {
            let hex = seen.colour(name)?.hex;
            Some((name.to_owned(), contrast_ratio(against, hex)))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

fn contrast_row<'a>(
    tokens: &'static Tokens,
    heading: String,
    cap_hex: HexColour,
    ink_hex: HexColour,
    fix: Option<(String, Message)>,
) -> Element<'a, Message> {
    let ratio = contrast_ratio(cap_hex, ink_hex);
    let (tone, verdict) = if ratio >= 4.5 {
        (Tone::Ok, "PASS")
    } else if ratio >= 3.0 {
        (Tone::Warn, "LOW")
    } else {
        (Tone::Error, "LOW CONTRAST")
    };
    let sample = container(label("Aa", SANS_SEMIBOLD, XS, colour(ink_hex)))
        .center(22)
        .style(move |_| container::Style {
            background: Some(colour(cap_hex).into()),
            border: line(tokens.divider, 4.0),
            ..container::Style::default()
        });
    let top = row![
        sample,
        container(label(heading, SANS_MEDIUM, XS, tokens.ink))
            .width(Length::Fill)
            .clip(true),
        label(format!("{ratio:.1}:1"), MONO, MONO_SMALL, tokens.muted),
        badge_mono(tokens, tone, verdict),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);
    let fix_row = (ratio < 4.5)
        .then(|| {
            fix.map(|(best_name, msg)| {
                row![
                    label("Hard to read on this plastic", SANS, XS, tokens.muted),
                    space::horizontal(),
                    secondary(tokens, format!("Use {best_name}"), msg),
                ]
                .spacing(6)
                .align_y(alignment::Vertical::Center)
            })
        })
        .flatten();
    let edge = if ratio < 3.0 {
        tokens.error
    } else if ratio < 4.5 {
        tokens.warn
    } else {
        tokens.divider
    };
    let bg = if ratio < 3.0 {
        tokens.error_soft
    } else {
        tokens.canvas
    };
    container(column![top, fix_row].spacing(6))
        .padding([7, 9])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: line(edge, SMALL),
            ..container::Style::default()
        })
        .into()
}

/// Live contrast check for every style referencing `colour_name` as cap or legend ink.
fn colour_contrast_section<'a>(
    studio: &'a Studio,
    colour_name: &str,
) -> Option<Element<'a, Message>> {
    let seen = studio.seen()?;
    let tokens = studio.tokens;
    let mut rows = Vec::new();
    for (style_name, style) in seen.styles() {
        let Some(cap_c) = seen.colour(&style.cap) else {
            continue;
        };
        for &ink in InkChannel::ALL {
            let ink_name = style.ink(ink);
            if ink != InkChannel::Legend && ink_name == style.legend {
                continue;
            }
            if style.cap != colour_name && ink_name != colour_name {
                continue;
            }
            let Some(ink_c) = seen.colour(ink_name) else {
                continue;
            };
            let fix = best_contrast_colour(seen, cap_c.hex, &style.cap)
                .filter(|(best, _)| best != ink_name)
                .map(|(best, _)| {
                    let mut updated = style.clone();
                    match ink {
                        InkChannel::Legend => updated.legend.clone_from(&best),
                        InkChannel::Sub => updated.sub = Some(best.clone()),
                        InkChannel::Sub2 => updated.sub2 = Some(best.clone()),
                    }
                    (
                        best,
                        Message::Edit(Edit::SetStyle {
                            name: style_name.to_owned(),
                            style: updated,
                        }),
                    )
                });
            let heading = if ink == InkChannel::Legend {
                format!("{style_name} ({} / {ink_name})", style.cap)
            } else {
                format!(
                    "{style_name} · {} ({ink_name} on {})",
                    ink.as_str(),
                    style.cap
                )
            };
            rows.push(contrast_row(tokens, heading, cap_c.hex, ink_c.hex, fix));
        }
    }
    if rows.is_empty() {
        return None;
    }
    Some(
        column![
            section_header(tokens, "Legend Readability", Some(rows.len())),
            Column::with_children(rows).spacing(6),
        ]
        .spacing(6)
        .into(),
    )
}

/// Live contrast check for the inks of one style against its cap plastic colour.
fn style_contrast_section<'a>(
    studio: &'a Studio,
    style_name: &str,
    own: &Style,
) -> Option<Element<'a, Message>> {
    let seen = studio.seen()?;
    let cap_c = seen.colour(&own.cap)?;
    let tokens = studio.tokens;
    let mut rows = Vec::new();
    for &ink in InkChannel::ALL {
        let ink_name = own.ink(ink);
        if ink != InkChannel::Legend && ink_name == own.legend {
            continue;
        }
        let Some(ink_c) = seen.colour(ink_name) else {
            continue;
        };
        let fix = best_contrast_colour(seen, cap_c.hex, &own.cap)
            .filter(|(best, _)| best != ink_name)
            .map(|(best, _)| {
                let mut updated = own.clone();
                match ink {
                    InkChannel::Legend => updated.legend.clone_from(&best),
                    InkChannel::Sub => updated.sub = Some(best.clone()),
                    InkChannel::Sub2 => updated.sub2 = Some(best.clone()),
                }
                (
                    best,
                    Message::Edit(Edit::SetStyle {
                        name: style_name.to_owned(),
                        style: updated,
                    }),
                )
            });
        let heading = format!("{} ({ink_name} on {})", ink.as_str(), own.cap);
        rows.push(contrast_row(tokens, heading, cap_c.hex, ink_c.hex, fix));
    }
    if rows.is_empty() {
        return None;
    }
    Some(
        column![
            section_header(tokens, "Legend Readability", Some(rows.len())),
            Column::with_children(rows).spacing(6),
        ]
        .spacing(6)
        .into(),
    )
}

// ----------------------------------------------------------------------------------- a colour

#[expect(
    clippy::too_many_lines,
    reason = "docked colour editor includes HSV picker, hex/swatch/Lab, contrast guard and finish"
)]
fn of_colour<'a>(
    studio: &'a Studio,
    name: &'a str,
    hsv: Hsv,
    room: Option<f32>,
) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let own = studio.seen().and_then(|seen| seen.colour(name));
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
    let revert = (studio.colourway != DEFAULT_COLOURWAY)
        .then(|| {
            let keyset = studio.project.now().keyset.as_deref()?;
            let usual = keyset.palette.get(name)?;
            (*usual != own).then(|| {
                let edit = Edit::SetColour {
                    name: name.to_owned(),
                    colour: usual.clone(),
                };
                row![
                    label(
                        format!("Overridden in {}", studio.colourway),
                        SANS,
                        XS,
                        tokens.muted
                    ),
                    space::horizontal(),
                    secondary(tokens, "↺ Revert to default", Message::Edit(edit)),
                ]
                .spacing(8)
                .align_y(alignment::Vertical::Center)
            })
        })
        .flatten();
    let (used, caps) = colour_uses(studio, name);
    let content = column![
        revert,
        colour_field(tokens, hsv, studio.grip),
        hue_line(tokens, hsv, studio.grip),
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
        colour_contrast_section(studio, name),
        section_header(tokens, "Plastic Finish", None),
        plastics(studio, &own),
        label(used, SANS, XS, tokens.muted),
    ];
    let head = row![
        ghost(tokens, "← Back", Some(Message::ClosePanel)),
        chip(tokens, colour(own.hex), 18.0),
        title(tokens, "Edit Colour"),
        space::horizontal(),
        badge_mono(tokens, Tone::Ok, "sRGB · D65"),
    ];
    let select_btn = (!caps.is_empty()).then(|| {
        secondary(
            tokens,
            format!("Select {} →", count(caps.len(), "cap")),
            Message::Select(caps),
        )
    });
    let footer = row![
        select_btn,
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
        room,
    )
}

/// What caps in a colour can be made of.
fn plastics<'a>(studio: &'a Studio, own: &PaletteColour) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let finish = |finish: Finish, name, hint| {
        let edit = Edit::SetColour {
            name: studio.panel_name().to_owned(),
            colour: PaletteColour {
                finish,
                ..own.clone()
            },
        };
        let is_chosen = own.finish == finish;
        card(tokens, name, hint, is_chosen, Message::Edit(edit))
    };
    row![
        finish(Finish::Solid, "Solid ABS", "3-scale dome grain"),
        finish(Finish::Metallic, "Metallic ABS", "Aluminium flake + swirl"),
    ]
    .spacing(8)
    .into()
}

/// How much a colour is used, and the caps that have it, as their plastic or in what they print.
fn colour_uses(studio: &Studio, name: &str) -> (String, Vec<KeyAt>) {
    let styles = studio.seen().into_iter().flat_map(Seen::styles);
    let names = |style: &Style| {
        style.cap == name || InkChannel::ALL.iter().any(|ink| style.ink(*ink) == name)
    };
    let styles = styles.filter(|(_, style)| names(style)).count();
    let caps = studio.keys_like(|style| {
        let inks = [&style.inks.legend, &style.inks.sub, &style.inks.sub2];
        let inks = inks.into_iter().map(|ink| &ink.colour);
        let mut colours = inks.chain([&style.cap]);
        colours.any(|colour| colour.name.as_deref() == Some(name))
    });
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
    press: Message,
) -> Element<'a, Message> {
    let copy = column![
        label(name, SANS_MEDIUM, SM, tokens.ink),
        label(hint, SANS, XS, tokens.subtle),
    ];
    button(copy.spacing(2))
        .padding([8, 10])
        .width(Length::Fill)
        .on_press(press)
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

fn of_style<'a>(studio: &'a Studio, name: &'a str, room: Option<f32>) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let seen = studio.seen();
    let Some(own) = seen.and_then(|seen| seen.style(name)) else {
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
        let names = seen.into_iter().flat_map(Seen::colours);
        names
            .map(|name| Choice::new(Some(name.to_owned()), name))
            .collect()
    };

    let preview = style_preview(studio, name, &caps);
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
    let kits: std::collections::BTreeSet<usize> = caps.iter().map(|at| at.kit).collect();
    let used = format!(
        "On {} in {}",
        count(caps.len(), "cap"),
        count(kits.len(), "kit")
    );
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
        style_contrast_section(studio, name, own),
        label(used, SANS, XS, tokens.muted),
    ];
    let head = row![
        ghost(tokens, "← Back", Some(Message::ClosePanel)),
        title(tokens, "Edit Style"),
        space::horizontal(),
        badge_mono(tokens, Tone::Brand, format!("styles.{name}"))
    ];
    let select_btn = (!caps.is_empty()).then(|| {
        secondary(
            tokens,
            format!("Select {} →", count(caps.len(), "cap")),
            Message::Select(caps),
        )
    });
    let footer = row![
        select_btn,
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
        room,
    )
}

/// The colours of a style that no cap has yet.
fn sample<'a>(studio: &Studio, name: &str) -> Element<'a, Message> {
    let own = studio.keyset.styles.iter().find(|style| style.name == name);
    let Some(own) = own else {
        return chip(studio.tokens, Color::TRANSPARENT, 64.0);
    };
    let (cap, ink) = (colour(own.cap.hex), colour(own.inks.legend.colour.hex));
    let letter = label("A", SANS_SEMIBOLD, LG, ink);
    let sample = container(letter).padding([8, 12]).width(64).height(64);
    let edge = studio.tokens.divider;
    sample
        .style(move |_| container::Style {
            background: Some(cap.into()),
            border: line(edge, SMALL),
            ..container::Style::default()
        })
        .into()
}

/// A cap that has a style, or else a sample of its colours.
fn style_preview<'a>(studio: &'a Studio, name: &str, caps: &[KeyAt]) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let shown = caps.iter().copied().min_by_key(|&at| {
        // A 1u or 1.25u cap with something on it shows most.
        let (_, key) = studio.key(at);
        let is_odd = key.form.items.is_empty() || key.rotation_deg != 0.0 || key.cap.height() > 1.0;
        (is_odd, (key.cap.width() * 100.0) as i32, at)
    });
    let picture: Element<_> = shown.map_or_else(
        || sample(studio, name),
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
    let hex = |name: &str| Some(colour(studio.seen()?.colour(name)?.hex));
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

fn problems(studio: &Studio, shelf: Shelf, room: Option<f32>) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let entries = Entry::all(&studio.compiled, studio.failed.as_deref());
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
    let shelves = Row::with_children(shelves).spacing(6);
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
    // The list scrolls below the shelves, and not with them.
    let height = room.map_or(620.0, |room| room.min(652.0) - 32.0);
    let content = container(content).max_height(height);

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
    // What cannot be drawn may be right all the same.
    let (command, code, ink) = if !studio.compiled.errors.is_empty() {
        ("fusio validate", "exit code 2", tokens.error)
    } else if studio.failed.is_some() {
        ("fusio preview", "exit code 1", tokens.error)
    } else {
        ("fusio validate", "exit code 0", tokens.ok)
    };
    let footer = row![
        label(command, MONO, MONO_SMALL, tokens.subtle),
        space::horizontal(),
        label(code, MONO, MONO_SMALL, ink),
    ];
    frame(
        tokens,
        centred(head, 8.0),
        content.into(),
        footer.into(),
        None,
    )
}

fn of_entry<'a>(studio: &Studio, entry: &Entry) -> Element<'a, Message> {
    let tokens = studio.tokens;
    match entry {
        Entry::Failed(why) => item(
            tokens,
            tokens.error,
            "cannot-draw".into(),
            String::new(),
            (*why).to_owned(),
            vec![secondary(tokens, "Try Again", Message::DrawAgain)],
        ),
        Entry::Error(error) => {
            let place = match error.path.as_str() {
                "" => error.file.clone(),
                path => format!("{} · {path}", error.file),
            };
            let show = studio.key_of(error).map(Message::ShowKey);
            let show = show.map(|show| secondary(tokens, "Show the key", show));
            item(
                tokens,
                tokens.error,
                error.code.to_string(),
                place,
                error.message.clone(),
                show.into_iter().collect(),
            )
        }
        Entry::MissingBoard { board, missing } => missing_board_entry(tokens, board, missing),
        Entry::Hint(hint) => {
            let words = format!(
                "{} is {}, and this seat is {}.",
                hint.legend,
                hint.has.row(),
                hint.needs.row()
            );
            let place = format!("placements.{} · {}", hint.board, hint.seat);
            let see = Message::ShowSeat(hint.board.clone(), Some(hint.seat.clone()));
            item(
                tokens,
                tokens.warn,
                Advisory::CODE.to_owned(),
                place,
                words,
                vec![secondary(tokens, "Jump to Seat", see)],
            )
        }
        Entry::Fitting(board, totals) => fitting(tokens, board, *totals),
        Entry::Valid => {
            let keyset = &studio.keyset;
            let caps: usize = keyset.kits.iter().map(|kit| kit.keys.len()).sum();
            let place = format!("{} kits · {caps} caps", keyset.kits.len());
            let words = "No key lies on another, and every colour, style and legend is there.";
            item(
                tokens,
                tokens.ok,
                "valid".into(),
                place,
                words.into(),
                Vec::new(),
            )
        }
    }
}

/// A keyboard that lacks caps, summarized as one entry with direct actions.
fn missing_board_entry<'a>(
    tokens: &'static Tokens,
    board: &str,
    missing: &[fusio_studio::compiled::MissingCap],
) -> Element<'a, Message> {
    let total: usize = missing.iter().map(|c| c.count).sum();
    let preview: Vec<String> = missing
        .iter()
        .take(4)
        .map(|cap| {
            let one = format!("{} {} {}", cap.cap.row(), cap.cap.size(), cap.legend);
            if cap.count > 1 {
                format!("{}× {one}", cap.count)
            } else {
                one
            }
        })
        .collect();
    let extra = missing.len().saturating_sub(4);
    let list = if extra > 0 {
        format!("{}, and {extra} more", preview.join(", "))
    } else {
        preview.join(", ")
    };
    let words = format!("{board} needs {}: {list}.", count(total, "more cap"));
    let first_seat = missing.first().and_then(|c| c.seats.first().cloned());
    let see = ghost(
        tokens,
        "Inspect Board",
        Some(Message::ShowSeat(board.to_owned(), first_seat)),
    );
    let resolve = secondary(
        tokens,
        format!("Resolve All ({total})"),
        Message::OpenBoardQuestion(board.to_owned()),
    );
    item(
        tokens,
        tokens.error,
        if total == 1 {
            "missing-cap".into()
        } else {
            "missing-caps".into()
        },
        format!("placements.{board}"),
        words,
        vec![see, resolve],
    )
}

/// A keyboard with a cap that fits on every seat.
fn fitting<'a>(tokens: &'static Tokens, board: &str, totals: Totals) -> Element<'a, Message> {
    let Totals {
        seats,
        could_fit,
        filled,
        ..
    } = totals;
    let status = match (filled, could_fit) {
        (0, 0) => SeatStatus::AsDesigned,
        (0, _) => SeatStatus::CouldFit,
        _ => SeatStatus::Filled,
    };
    let others = (could_fit > 0)
        .then(|| format!("{could_fit} of them with another legend than the keyboard has"));
    let made_up = (filled > 0).then(|| format!("{filled} of them made up"));
    let more: Vec<String> = others.into_iter().chain(made_up).collect();
    let words = match status {
        SeatStatus::AsDesigned => format!("Every one of its {seats} seats has the right cap."),
        _ => format!(
            "Every one of its {seats} seats has a cap, {}.",
            more.join(" and ")
        ),
    };
    item(
        tokens,
        tokens.ok,
        status.to_string(),
        format!("placements.{board}"),
        words,
        Vec::new(),
    )
}

/// What is so, where, and what can be done.
fn item<'a>(
    tokens: &'static Tokens,
    ink: Color,
    code: String,
    place: String,
    words: String,
    actions: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let place = container(label(place, MONO, MONO_SMALL, tokens.subtle)).clip(true);
    let head = row![
        label(code, MONO_MEDIUM, XS, ink),
        space::horizontal(),
        place
    ]
    .spacing(8);
    let actions = (!actions.is_empty()).then(|| {
        let actions = Row::with_children(actions).spacing(6);
        container(actions).align_right(Length::Fill)
    });
    let copy = column![
        head,
        text(words).font(SANS).size(SM).color(tokens.ink),
        actions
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

/// What a ready-made kit is, for people.
pub fn about_preset(preset: KitPreset) -> (&'static str, &'static str) {
    match preset {
        KitPreset::TklBase => ("TKL base", "ANSI, 87 keys"),
        KitPreset::SixtyFive => ("65%", "ANSI with a gap before the arrows, 71 keys"),
        KitPreset::Hhkb => ("HHKB 60%", "With a 7u spacebar, 60 keys"),
        KitPreset::Numpad => ("Numpad", "18 keys"),
        KitPreset::Iso => ("TKL ISO", "ISO, 88 keys"),
        KitPreset::Forty => ("40% 12x4", "With a 2u spacebar, 47 keys"),
        KitPreset::FortyStaggered => ("40% staggered", "With a 6.25u spacebar, 43 keys"),
        KitPreset::Tsangan => ("Tsangan bottom row", "With a 7u spacebar, 7 keys"),
        KitPreset::Alice => ("Alice extras", "What an Alice needs besides a base kit"),
        KitPreset::Split => ("Split extras", "What a split board needs besides a 40% kit"),
    }
}

fn presets(studio: &Studio, room: Option<f32>) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let only_missing = studio.kitting.preset_only_missing;
    let has_existing = !studio.keyset.kits.is_empty();
    let rows_profile = studio.keyset.rows();
    let mode_toggle = has_existing.then(|| {
        segments(
            tokens,
            [
                (
                    "Only missing caps",
                    only_missing,
                    Some(Message::PresetOnlyMissing(true)),
                ),
                (
                    "Full standalone kit",
                    !only_missing,
                    Some(Message::PresetOnlyMissing(false)),
                ),
            ],
            Length::Fill,
        )
    });
    let rows = KitPreset::ALL.iter().map(|&preset| {
        let (name, hint) = about_preset(preset);
        let kit = preset.kit_of(rows_profile);
        let (badge_el, sub) = if only_missing && has_existing {
            let delta = fusio_studio::kitting::dedupe_preset_keys(&studio.keyset, &kit);
            let badge_el = if delta.unique.is_empty() {
                badge_mono(tokens, Tone::Neutral, "All covered")
            } else {
                badge_mono(tokens, Tone::Ok, format!("+{} new", delta.unique.len()))
            };
            let sub = if delta.duplicates > 0 {
                format!(
                    "{} already in set · {} total",
                    delta.duplicates, delta.total
                )
            } else {
                hint.to_owned()
            };
            (badge_el, sub)
        } else {
            (
                badge_mono(tokens, Tone::Neutral, format!("{} keys", kit.keys.len())),
                hint.to_owned(),
            )
        };
        let top = row![
            label(name, SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
            badge_el,
        ]
        .align_y(alignment::Vertical::Center);
        let content = column![top, label(sub, SANS, XS, tokens.subtle)].spacing(2);
        list_row(tokens, content, [6, 8], false, Message::AddPreset(preset))
    });
    let head = row![
        title(tokens, "Add a Kit"),
        space::horizontal(),
        ghost(tokens, "Close", Some(Message::ClosePanel)),
    ];
    let words = if only_missing && has_existing {
        format!(
            "Only unique {} caps not already in your set are added, auto-packed cleanly.",
            profile_name(studio.keyset.profile)
        )
    } else {
        format!(
            "They are {} caps, in the keyset's own styles.",
            profile_name(studio.keyset.profile)
        )
    };
    let footer = label(words, SANS, XS, tokens.subtle);
    let body = column![mode_toggle, Column::with_children(rows).spacing(2)].spacing(8);
    frame(tokens, centred(head, 8.0), body.into(), footer.into(), room)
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
