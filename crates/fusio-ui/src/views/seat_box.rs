//! What shows beside a seat: what it needs and has while the pointer is over it, and what can be done
//! about it after a click.

use fusio_core::layout::coverage::SeatStatus;
use fusio_core::schema::LayoutRef;
use fusio_core::surface::legends::standard::TEXT;
use fusio_studio::seats::SeatAt;
use iced::widget::{Column, column, container, opaque, pin, row, scrollable, space, text};
use iced::{Color, Element, Length, Point, Rectangle, Shadow, Size, Vector, alignment};

use super::boards::cap_words;
use super::project::count;
use crate::app::{self, Studio};
use crate::boards::{Message, tell};
use crate::components::{
    Choice, chip, ghost, hairline, label, list, list_row, primary, sign, thin_scrollbar,
};
use crate::icons::colour;
use crate::theme::{
    BASE, MEDIUM, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL,
    Tokens, XS, line,
};

/// How wide the box is.
const WIDTH: f32 = 316.0;
/// How far it is from its seat.
const GAP: f32 = 8.0;

/// A place for something of about this size below a seat, or above it where there is no room.
fn beside(seat: Rectangle, size: Size, area: Size) -> Point {
    let middle = seat.x + seat.width / 2.0;
    let left = (middle - size.width / 2.0).min(area.width - size.width - GAP);
    let below = seat.y + seat.height + GAP;
    let above = seat.y - GAP - size.height;
    let fits = below + size.height + GAP <= area.height;
    let top = if fits || above < GAP { below } else { above };
    let top = top.min(area.height - size.height - GAP);
    Point::new(left.max(GAP), top.max(GAP))
}

fn frame<'a>(
    tokens: &'static Tokens,
    content: impl Into<Element<'a, app::Message>>,
    edge: Color,
) -> container::Container<'a, app::Message> {
    container(content).style(move |_| container::Style {
        background: Some(tokens.surface.into()),
        border: line(edge, MEDIUM),
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.4),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    })
}

/// A seat's first legend.
fn legend(seat: &SeatAt) -> &str {
    let first = seat.report.accepts.first();
    first.map_or(&seat.report.seat, |legend| legend)
}

// ------------------------------------------------------------------------ while the pointer is there

pub fn hint<'a>(
    studio: &'a Studio,
    seat: &'a SeatAt,
    own: Rectangle,
    area: Size,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let needs = cap_words(&seat.report.needs, legend(seat));
    let (state, ink) = match seat.status() {
        SeatStatus::AsDesigned => ("As designed", tokens.ok),
        SeatStatus::CouldFit => ("Could fit", tokens.stand_in),
        SeatStatus::WrongRow => ("Wrong row", tokens.warn),
        SeatStatus::Filled => ("Made up", tokens.brand),
        SeatStatus::Missing => ("Missing", tokens.error),
    };
    let mut lines = vec![("Needs", needs)];
    if let [_, others @ ..] = &seat.report.accepts[..]
        && !others.is_empty()
    {
        lines.push(("Or", others.join(", ")));
    }
    if let Some(has) = &seat.report.has {
        let own = cap_words(&has.cap, &has.legend);
        // Most seats have just what they need, which nobody has to read twice.
        if own != lines[0].1 {
            let name = match seat.status() {
                _ if seat.is_shown() => "Has",
                status if status.fits() => "Fits",
                _ => "Only",
            };
            lines.push((name, own));
        }
        let from = has.from.as_ref().map(|from| from.kit.clone());
        lines.push(match from {
            Some(kit) => ("From", format!("{kit}, in {}", has.style)),
            None => ("In", has.style.clone()),
        });
    }
    if !seat.is_shown() {
        let shown = seat.shown.as_ref();
        let shown = shown.map(|shown| cap_words(&shown.cap, &shown.legend));
        lines.push(("Shows", shown.unwrap_or_else(|| "nothing".to_owned())));
    }
    // Every character of this face is 0.6 of its size wide.
    let long = lines.iter().map(|(_, words)| words.chars().count()).max();
    let width = (long.unwrap_or_default() as f32 * MONO_SMALL * 0.6 + 70.0).clamp(170.0, 320.0);
    let height = 44.0 + 17.0 * lines.len() as f32;
    let lines = lines.into_iter().map(|(name, words)| {
        let name = container(label(name, SANS, XS, tokens.subtle)).width(36);
        let words = container(label(words, MONO, MONO_SMALL, tokens.ink));
        let words = words.width(Length::Fill).clip(true);
        row![name, words]
            .align_y(alignment::Vertical::Center)
            .into()
    });
    let title = container(label(&seat.report.seat, SANS_SEMIBOLD, SM, tokens.ink));
    let title = row![
        title.width(Length::Fill).clip(true),
        label(state, SANS_MEDIUM, XS, ink),
    ];
    let content = column![
        title.spacing(8).align_y(alignment::Vertical::Center),
        Column::with_children(lines).spacing(3),
    ];
    let hint = frame(tokens, content.spacing(6), tokens.border);
    let hint = hint.padding([9, 11]).width(width);
    pin(hint)
        .position(beside(own, Size::new(width, height), area))
        .into()
}

// ------------------------------------------------------------------------------------ after a click

pub fn view<'a>(
    studio: &'a Studio,
    n: usize,
    seat: &'a SeatAt,
    own: Rectangle,
    area: Size,
) -> Option<Element<'a, app::Message>> {
    let tokens = studio.tokens;
    let wanted = studio.boards.seats.as_ref()?.wanted(n)?;
    let (state, ink) = match seat.status() {
        SeatStatus::Missing => ("MISSING CAP", tokens.error),
        SeatStatus::WrongRow => ("WRONG ROW", tokens.warn),
        SeatStatus::CouldFit => ("COULD FIT", tokens.stand_in),
        SeatStatus::Filled => ("MADE UP", tokens.brand),
        SeatStatus::AsDesigned if !seat.is_right() => ("AS DESIGNED", tokens.ok),
        SeatStatus::AsDesigned => return None,
    };
    let needs = &seat.report.needs;
    let title = format!("{state} · {} {}", needs.row(), said(legend(seat)));
    let title = container(label(title, MONO_MEDIUM, XS, ink));
    let title = row![
        title.width(Length::Fill).clip(true),
        label(
            format!("{} {}", needs.size(), needs.shape()),
            MONO,
            MONO_SMALL,
            tokens.subtle
        ),
        sign(tokens, "×", Some(tell(Message::Dismiss))),
    ];
    let title = title.spacing(6).align_y(alignment::Vertical::Center);
    let (content, height) = if studio.boards.offers_styles {
        (styles(studio), 270.0)
    } else {
        about(studio, n, seat, wanted.count)
    };
    let content = frame(
        tokens,
        column![title, content].spacing(8),
        ink.scale_alpha(0.7),
    );
    let content = opaque(content.padding(iced::padding::all(14).top(10)).width(WIDTH));
    let place = beside(own, Size::new(WIDTH, height), area);
    Some(pin(content).position(place).into())
}

/// A legend as people say it. That of a text has a word before it in files.
fn said(legend: &str) -> &str {
    legend.strip_prefix(TEXT).unwrap_or(legend)
}

/// Whether one of the keyboard's kits has the cap that a seat was designed with, for another seat then.
fn has_its_like(studio: &Studio, seat: &SeatAt) -> bool {
    let needs = &seat.report.needs;
    let kits = studio.own_board().map(|(_, own)| &own.kits[..]);
    let kits = kits.unwrap_or_default();
    let mut kits = studio
        .keyset
        .kits
        .iter()
        .filter(|kit| kits.contains(&kit.id));
    kits.any(|kit| {
        let mut keys = kit.keys.iter().filter(|key| key.legend == legend(seat));
        keys.any(|key| key.cap.row() == needs.row() && key.cap.size() == needs.size())
    })
}

/// Three crisp diff rows summarizing what the seat needs, what the kits have, and what renders.
fn diff_rows(studio: &Studio, n: usize, seat: &SeatAt) -> [(&'static str, String, Color); 3] {
    let tokens = studio.tokens;
    let needs = &seat.report.needs;
    let wanted = cap_words(needs, said(legend(seat)));

    let (second_label, second_val, second_ink) = match (seat.status(), &seat.report.has) {
        (SeatStatus::CouldFit, Some(has)) => {
            let kit = has.from.as_ref().map_or("active kits", |f| f.kit.as_str());
            let cap = cap_words(&has.cap, said(&has.legend));
            let suffix = if seat.is_shown()
                || studio
                    .boards
                    .seats
                    .as_ref()
                    .is_some_and(|s| s.is_left_over(n))
            {
                format!("{cap} in {kit}")
            } else {
                format!("{cap} in {kit} (used elsewhere)")
            };
            ("Stand-in", suffix, tokens.stand_in)
        }
        (SeatStatus::WrongRow, Some(has)) => {
            let kit = has.from.as_ref().map_or("kits", |f| f.kit.as_str());
            let cap = cap_words(&has.cap, said(&has.legend));
            ("In kits", format!("{cap} in {kit}"), tokens.warn)
        }
        (SeatStatus::AsDesigned, Some(has)) => {
            let kit = has.from.as_ref().map_or("kits", |f| f.kit.as_str());
            ("In kits", format!("{wanted} in {kit}"), tokens.ok)
        }
        (SeatStatus::Filled, Some(has)) => {
            ("In kits", format!("Made up in {}", has.style), tokens.brand)
        }
        _ => {
            let msg = if has_its_like(studio, seat) {
                "All copies used on other seats".to_owned()
            } else {
                "None in active kits".to_owned()
            };
            ("In kits", msg, tokens.error)
        }
    };

    let (render_val, render_ink) = match &seat.shown {
        None => ("Empty seat".to_owned(), tokens.error),
        Some(shown) if seat.is_shown() => {
            let cap = cap_words(&shown.cap, said(&shown.legend));
            let ink = match seat.status() {
                SeatStatus::WrongRow => tokens.warn,
                SeatStatus::CouldFit => tokens.stand_in,
                SeatStatus::Filled => tokens.brand,
                _ => tokens.ok,
            };
            (cap, ink)
        }
        Some(shown) => {
            let cap = cap_words(&shown.cap, said(&shown.legend));
            let row_note = if shown.cap.row() == needs.row() {
                String::new()
            } else {
                " (wrong row)".to_owned()
            };
            let from = shown
                .from
                .as_ref()
                .map(|f| format!(" · {}", f.kit))
                .unwrap_or_default();
            (format!("{cap}{row_note}{from}"), tokens.warn)
        }
    };

    [
        ("Seat needs", wanted, tokens.ink),
        (second_label, second_val, second_ink),
        ("In render", render_val, render_ink),
    ]
}

/// Concise secondary metadata notes under the 3-row Seat Diff table.
fn extra_notes(studio: &Studio, seat: &SeatAt, count_of: usize) -> Vec<String> {
    let mut notes = Vec::new();
    let is_lacking = seat.status() != SeatStatus::AsDesigned;
    if is_lacking {
        let others: Vec<&str> = seat
            .report
            .accepts
            .iter()
            .skip(1)
            .map(|l| said(l))
            .collect();
        if !others.is_empty() {
            notes.push(format!("Also accepts: {}", others.join(", ")));
        }
        if count_of > 1 {
            notes.push(format!("{count_of} seats need this cap"));
        }
        let audit = studio.boards.counting.audit();
        let only = audit.map_or(0, |a| a.lack_only(&seat.report.needs, legend(seat)));
        if only > 0 {
            notes.push(format!(
                "{} lack only this cap",
                count(only, "built-in board")
            ));
        }
    } else if !seat.is_shown() {
        notes.push("Swap override replaces the designed cap in render.".to_owned());
    }
    notes
}

fn diff_card<'a>(studio: &'a Studio, n: usize, seat: &'a SeatAt) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let table_rows = diff_rows(studio, n, seat)
        .into_iter()
        .map(|(heading, value, ink)| {
            let heading = container(label(heading, SANS_MEDIUM, XS, tokens.muted)).width(74);
            let value = container(
                text(value)
                    .font(MONO)
                    .size(MONO_SMALL)
                    .color(ink)
                    .wrapping(text::Wrapping::WordOrGlyph),
            )
            .width(Length::Fill);
            row![heading, value]
                .spacing(8)
                .align_y(alignment::Vertical::Center)
                .into()
        });
    container(Column::with_children(table_rows).spacing(5))
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

/// Scannable 3-row Seat Diff card and direct actions, with estimated height for positioning.
fn about<'a>(
    studio: &'a Studio,
    n: usize,
    seat: &'a SeatAt,
    count: usize,
) -> (Element<'a, app::Message>, f32) {
    let tokens = studio.tokens;
    let diff_card = diff_card(studio, n, seat);

    let notes = extra_notes(studio, seat, count);
    let note_count = notes.len();
    let notes_col = (!notes.is_empty()).then(|| {
        let items = notes
            .into_iter()
            .map(|line| label(line, SANS, XS, tokens.subtle).into());
        Column::with_children(items).spacing(2)
    });

    let kit = studio.kit_for_board();
    let kits = studio.own_board().map(|(_, own)| &own.kits[..]);
    let kits = kits.filter(|kits| kits.len() > 1).map(|kits| {
        let kits = kits.iter().map(|kit| Choice::new(kit.clone(), kit));
        let choose = list(tokens, kits.collect(), kit.as_ref(), |kit| {
            tell(Message::Into(kit))
        });
        row![label("Target kit", SANS_MEDIUM, XS, tokens.muted), choose]
            .spacing(8)
            .align_y(alignment::Vertical::Center)
    });
    let into = kit.as_deref().unwrap_or("a kit");
    let own = said(legend(seat));
    let add = match (count, seat.status()) {
        (1, SeatStatus::WrongRow) => format!("+ Add {} to {into}", seat.report.needs.row()),
        (1, SeatStatus::CouldFit) => format!("+ Add {own} to {into}"),
        (count, SeatStatus::CouldFit) => format!("+ Add {count} {own} to {into}"),
        (1, _) => format!("+ Add to {into}"),
        (count, _) => format!("+ Add {count} to {into}"),
    };
    let offer = |words: String, press| Some((words, press));
    let show = |key| offer("Show Its Key".to_owned(), app::Message::ShowKey(key));
    let styles = |words: &str| offer(words.to_owned(), tell(Message::OfferStyles));
    let to_put = studio.boards.to_put();
    let second = match seat.status() {
        SeatStatus::Filled => styles("Change Fill Style"),
        SeatStatus::Missing => styles("Set Fill Style"),
        _ => match to_put {
            Some(cap) => {
                let words = format!("Put the {} There", said(&cap.legend));
                offer(words, tell(Message::PutThere))
            }
            None => seat.key(&studio.keyset).and_then(show),
        },
    };
    let copy_caption = to_put.and_then(|_| {
        let (_, own) = studio.own_board()?;
        let LayoutRef::Example(board) = own.layout else {
            return None;
        };
        let path = studio.project.layout_path(board.as_str(), &board.layout());
        Some(label(
            format!("Saves a local copy in {path}"),
            SANS,
            XS,
            tokens.subtle,
        ))
    });
    let letters = add.len() + second.as_ref().map_or(0, |(words, _)| words.len());
    let second = second.map(|(words, press)| ghost(tokens, words, Some(press)));
    let is_lacking = seat.status() != SeatStatus::AsDesigned;
    let kits = kits.filter(|_| is_lacking);
    let add = is_lacking.then(|| {
        primary(
            tokens,
            add,
            "",
            kit.is_some().then_some(tell(Message::AddCap)),
        )
    });
    let deeds = row![add, second];
    let deeds = deeds.spacing(6).wrap().vertical_spacing(6);
    let height = 165.0
        + 16.0 * note_count as f32
        + if kits.is_some() { 38.0 } else { 0.0 }
        + if copy_caption.is_some() { 20.0 } else { 0.0 }
        + if letters > 36 { 36.0 } else { 0.0 };
    let about = column![
        diff_card,
        notes_col,
        hairline(tokens),
        kits,
        deeds,
        copy_caption,
    ]
    .spacing(8);
    (about.into(), height)
}

/// The styles that all caps can have that no kit has.
fn styles(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let own = studio.own_board().and_then(|(_, own)| own.fill.as_deref());
    let styles = studio.keyset.styles.iter().map(|style| {
        let press = tell(Message::Fill(Some(style.name.clone())));
        let content = row![
            chip(tokens, colour(style.cap.hex), 16.0),
            chip(tokens, colour(style.inks.legend.colour.hex), 16.0),
            label(&style.name, SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
        ];
        let content = content.spacing(6).align_y(alignment::Vertical::Center);
        list_row(tokens, content, [5, 7], own == Some(&style.name), press)
    });
    let styles = Column::with_children(styles).spacing(1);
    let words = text("Fusio makes up every cap that no kit has, in this style:");
    let words = words.font(SANS).size(SM).color(tokens.muted);
    let styles = container(thin_scrollbar(tokens, scrollable(styles))).max_height(180);
    column![words, styles].spacing(8).into()
}
