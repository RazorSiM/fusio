//! What shows beside a seat: what it needs and has while the pointer is over it, and what can be done
//! about it after a click.

use fusio_core::layout::coverage::{SeatStatus, WornCap};
use fusio_core::schema::LayoutRef;
use fusio_studio::seats::SeatAt;
use iced::widget::{Column, column, container, opaque, pin, row, scrollable, space, text};
use iced::{Color, Element, Length, Point, Rectangle, Shadow, Size, Vector, alignment};

use super::boards::cap_words;
use super::inspector::capital;
use super::project::count;
use crate::app::{self, Studio};
use crate::boards::{Message, tell};
use crate::components::{
    Choice, chip, ghost, label, list, list_row, primary, sign, thin_scrollbar,
};
use crate::icons::colour;
use crate::theme::{
    BASE, MEDIUM, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, Tokens, XS,
    line,
};

/// How wide the box is.
const WIDTH: f32 = 300.0;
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
            lines.push((if seat.is_shown() { "Has" } else { "Fits" }, own));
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
        SeatStatus::AsDesigned => return None,
    };
    let needs = &seat.report.needs;
    let title = format!("{state} · {} {}", needs.row(), legend(seat));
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

/// A legend with its article, `an End`.
fn with_article(legend: &str) -> String {
    match legend {
        "Blank" => "a blank cap".to_owned(),
        // It is said by its letters.
        "Fn" => "an Fn".to_owned(),
        _ if legend.starts_with(['A', 'E', 'I', 'O', 'U']) => format!("an {legend}"),
        _ => format!("a {legend}"),
    }
}

/// Whether the layout can accept the cap that could go on a seat, so that pictures show it there.
fn can_put_there(studio: &Studio, n: usize, seat: &SeatAt) -> bool {
    let seats = studio.boards.seats.as_ref();
    let cap = seats.and_then(|seats| seats.left_over(n));
    cap.is_some_and(|cap| !seat.report.accepts.contains(&cap.legend))
}

/// What is so on a seat that a cap with another legend could fit.
fn stands_in(studio: &Studio, n: usize, seat: &SeatAt, has: &WornCap) -> String {
    let kit = has.from.as_ref().map_or("", |from| &from.kit);
    let other = with_article(&has.legend);
    let own = if seat.report.unknown {
        "Nobody knows what the board has.".to_owned()
    } else {
        format!("The board has {}.", legend(seat))
    };
    if seat.is_shown() {
        return format!("It has {other} of {kit}. {own}");
    }
    let seats = studio.boards.seats.as_ref();
    let is_left_over = seats.is_some_and(|seats| seats.left_over(n).is_some());
    let could = capital(&other);
    let could = if is_left_over {
        format!("{could} is left over in {kit} and could go here.")
    } else {
        format!("{could} of {kit} could go here, but pictures have it on another seat.")
    };
    let shown = match &seat.shown {
        None => "Pictures leave the seat empty".to_owned(),
        Some(cap) if cap.from.is_none() => format!("Pictures have a made-up {} here", cap.legend),
        Some(cap) if cap.cap.row() == seat.report.needs.row() => {
            format!("Pictures have {} here", with_article(&cap.legend))
        }
        Some(cap) => {
            let (cap, row) = (with_article(&cap.legend), cap.cap.row());
            format!("Pictures have {cap} of {row} here")
        }
    };
    if !can_put_there(studio, n, seat) {
        return format!("{could} {own} {shown}.");
    }
    let layout = studio.own_board().map(|(_, own)| &own.layout);
    let copy = match layout {
        Some(LayoutRef::Example(_)) => " To put it there makes a file of this built-in keyboard.",
        _ => "",
    };
    format!("{could} {own} {shown} until the layout accepts {other}.{copy}")
}

/// What is so, in a few sentences.
fn words(studio: &Studio, n: usize, seat: &SeatAt, count_of: usize) -> String {
    let cap = cap_words(&seat.report.needs, legend(seat));
    let status = seat.status();
    let first = match (status, &seat.report.has) {
        (SeatStatus::CouldFit, Some(has)) => return stands_in(studio, n, seat, has),
        (SeatStatus::WrongRow, Some(has)) => {
            let kit = has.from.as_ref().map_or("", |from| &from.kit);
            let row = has.cap.row();
            format!(
                "It wears a cap of {kit} that is sculpted for {row}, so it stands out from its \
                 neighbours and does not count."
            )
        }
        (SeatStatus::Filled, Some(has)) => {
            let style = &has.style;
            format!("None of its kits has an {cap}, so Fusio makes one up in {style}.")
        }
        _ => format!("None of its kits has an {cap}."),
    };
    let better = seat
        .shown
        .as_ref()
        .filter(|_| status == SeatStatus::Missing);
    let better = better.map(|shown| {
        let shown = with_article(&shown.legend);
        format!("Pictures have {shown} here, which fits another seat better.")
    });
    let others = seat.report.accepts.iter().skip(1);
    let others: Vec<&str> = others.map(String::as_str).collect();
    let others =
        (!others.is_empty()).then(|| format!("{} could go there too.", others.join(" or ")));
    let seats = (count_of > 1).then(|| format!("{count_of} seats need one."));
    let audit = studio.boards.counting.audit();
    let only = audit.map_or(0, |audit| audit.lack_only(&seat.report.needs, legend(seat)));
    let only = (only > 0).then(|| {
        let boards = count(only, "keyboard");
        let lack = if only == 1 { "lacks" } else { "lack" };
        format!("{boards} of QMK's {lack} nothing but this cap.")
    });
    let words = [Some(first), better, others, seats, only];
    words.into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// What is so and what can be done about it, and about how high the box is with that.
fn about<'a>(
    studio: &'a Studio,
    n: usize,
    seat: &'a SeatAt,
    count: usize,
) -> (Element<'a, app::Message>, f32) {
    /// How many letters go on a line, more or less.
    const LETTERS: usize = 44;
    let tokens = studio.tokens;
    let words = words(studio, n, seat, count);
    let lines = words.chars().count().div_ceil(LETTERS);
    let words = text(words).font(SANS).size(SM).color(tokens.muted);
    let kit = studio.kit_for_board();
    let kits = studio.own_board().map(|(_, own)| &own.kits[..]);
    let kits = kits.filter(|kits| kits.len() > 1).map(|kits| {
        let kits = kits.iter().map(|kit| Choice::new(kit.clone(), kit));
        let choose = list(tokens, kits.collect(), kit.as_ref(), |kit| {
            tell(Message::Into(kit))
        });
        row![label("Kit", SANS_MEDIUM, XS, tokens.muted), choose]
            .spacing(8)
            .align_y(alignment::Vertical::Center)
    });
    let into = kit.as_deref().unwrap_or("a kit");
    let own = legend(seat);
    let add = match (count, seat.status()) {
        (1, SeatStatus::WrongRow) => format!("+ Add {} to {into}", seat.report.needs.row()),
        (1, SeatStatus::CouldFit) => format!("+ Add {own} to {into}"),
        (count, SeatStatus::CouldFit) => format!("+ Add {count} {own} to {into}"),
        (1, _) => format!("+ Add to {into}"),
        (count, _) => format!("+ Add {count} to {into}"),
    };
    let offer = |words: &str, press| Some((words.to_owned(), press));
    let show = |key| offer("Show Its Key", app::Message::ShowKey(key));
    let second = match (seat.status(), &seat.report.has) {
        (SeatStatus::CouldFit, Some(has)) if can_put_there(studio, n, seat) => offer(
            &format!("Put the {} There", has.legend),
            tell(Message::PutThere),
        ),
        (SeatStatus::WrongRow | SeatStatus::CouldFit, _) => seat.key(&studio.keyset).and_then(show),
        (SeatStatus::Filled, _) => offer("Change Fill Style", tell(Message::OfferStyles)),
        _ => offer("Set Fill Style", tell(Message::OfferStyles)),
    };
    let letters = add.len() + second.as_ref().map_or(0, |(words, _)| words.len());
    let second = second.map(|(words, press)| ghost(tokens, words, Some(press)));
    let deeds = row![
        primary(tokens, add, "", Some(tell(Message::AddCap))),
        second
    ];
    let deeds = deeds.spacing(6).wrap().vertical_spacing(6);
    let height = 100.0
        + 16.0 * lines as f32
        + if kits.is_some() { 40.0 } else { 0.0 }
        + if letters > LETTERS - 6 { 36.0 } else { 0.0 };
    let about = column![words, kits, deeds].spacing(10);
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
