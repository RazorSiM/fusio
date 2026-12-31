//! What shows beside a seat: what it needs and has while the pointer is over it, and what can be done
//! about it after a click.

use fusio_core::layout::coverage::{SeatStatus, WornCap};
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

/// What pictures have on a seat, if that is not what is told of it.
fn in_pictures(seat: &SeatAt) -> Option<String> {
    if seat.is_shown() {
        return None;
    }
    let Some(shown) = &seat.shown else {
        return Some("Pictures leave the seat empty".to_owned());
    };
    let legend = said(&shown.legend);
    let row = shown.cap.row();
    Some(match &shown.from {
        None => format!("Pictures have a made-up {legend} here"),
        Some(from) if row == seat.report.needs.row() => {
            format!("Pictures have {legend} from {} here", from.kit)
        }
        Some(from) => format!("Pictures have {legend} of {row} from {} here", from.kit),
    })
}

/// What is so on a seat that a cap with another legend could fit.
fn stands_in(studio: &Studio, n: usize, seat: &SeatAt, has: &WornCap) -> String {
    let kit = has.from.as_ref().map_or("", |from| &from.kit);
    let other = said(&has.legend);
    let own = if seat.report.unknown {
        "Nobody knows what the board has.".to_owned()
    } else {
        format!("The board has {}.", said(legend(seat)))
    };
    let Some(shown) = in_pictures(seat) else {
        return format!("It has {other} from {kit}. {own}");
    };
    let seats = studio.boards.seats.as_ref();
    let could = if seats.is_some_and(|seats| seats.is_left_over(n)) {
        format!("{other} is left over in {kit} and could go here.")
    } else {
        format!("{other} from {kit} could go here, but pictures have it on another seat.")
    };
    if studio.boards.to_put().is_none() {
        return format!("{could} {own} {shown}.");
    }
    let layout = studio.own_board().map(|(_, own)| &own.layout);
    let copy = match layout {
        Some(LayoutRef::Example(_)) => " To put it there makes a file of this built-in keyboard.",
        _ => "",
    };
    format!("{could} {own} {shown} until the layout accepts {other}.{copy}")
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

/// What is so, in a few sentences.
fn words(studio: &Studio, n: usize, seat: &SeatAt, count_of: usize) -> String {
    let needs = &seat.report.needs;
    let cap = cap_words(needs, said(legend(seat)));
    let from = seat.report.has.as_ref().and_then(|has| has.from.as_ref());
    let kit = from.map_or("", |from| &from.kit);
    let none = || {
        if has_its_like(studio, seat) {
            format!("Its kits have no {cap} left for it")
        } else {
            format!("None of its kits has an {cap}")
        }
    };
    let first = match (seat.status(), &seat.report.has) {
        (SeatStatus::CouldFit, Some(has)) => return stands_in(studio, n, seat, has),
        (SeatStatus::AsDesigned, _) => format!(
            "The right cap is in {kit}. Pictures fill as many seats as they can first, and then follow \
             the swaps."
        ),
        (SeatStatus::WrongRow, Some(has)) if seat.is_shown() => format!(
            "It has a cap from {kit} that is sculpted for {}, so it stands out from its neighbours and \
             does not count.",
            has.cap.row()
        ),
        (SeatStatus::WrongRow, Some(has)) => format!(
            "The {} that is left for it is sculpted for {}, and does not count.",
            said(&has.legend),
            has.cap.row()
        ),
        (SeatStatus::Filled, Some(has)) if seat.is_shown() => {
            format!("{}, so Fusio makes one up in {}.", none(), has.style)
        }
        _ => format!("{}.", none()),
    };
    let shown = in_pictures(seat).map(|shown| format!("{shown}."));
    let is_lacking = seat.status() != SeatStatus::AsDesigned;
    let others = seat.report.accepts.iter().skip(1);
    let others: Vec<&str> = others.map(|legend| said(legend)).collect();
    let others = (is_lacking && !others.is_empty())
        .then(|| format!("{} could go there too.", others.join(" or ")));
    let seats = (is_lacking && count_of > 1).then(|| format!("{count_of} seats need one."));
    let audit = studio.boards.counting.audit();
    let only = audit.map_or(0, |audit| audit.lack_only(needs, legend(seat)));
    let only = (only > 0).then(|| {
        let boards = count(only, "keyboard");
        let lack = if only == 1 { "lacks" } else { "lack" };
        format!("{boards} of QMK's {lack} nothing but this cap.")
    });
    let words = [Some(first), shown, others, seats, only];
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
    let letters = add.len() + second.as_ref().map_or(0, |(words, _)| words.len());
    let second = second.map(|(words, press)| ghost(tokens, words, Some(press)));
    // The kits have the cap already if it only is not in pictures.
    let is_lacking = seat.status() != SeatStatus::AsDesigned;
    let kits = kits.filter(|_| is_lacking);
    let add = is_lacking.then(|| primary(tokens, add, "", Some(tell(Message::AddCap))));
    let deeds = row![add, second];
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
