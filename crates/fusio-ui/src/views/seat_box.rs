//! What shows beside a seat: what it needs and has while the pointer is over it, and what can be done
//! about it after a click.

use fusio_core::layout::coverage::SeatStatus;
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
const WIDTH: f32 = 284.0;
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
        SeatStatus::CouldFit => ("Could fit", tokens.muted),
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
            lines.push(("Has", own));
        }
        let from = has.from.as_ref().map(|from| from.kit.clone());
        lines.push(match from {
            Some(kit) => ("From", format!("{kit}, in {}", has.style)),
            None => ("In", has.style.clone()),
        });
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
        SeatStatus::Filled => ("MADE UP", tokens.brand),
        SeatStatus::AsDesigned | SeatStatus::CouldFit => return None,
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
        (about(studio, seat, wanted.count), 190.0)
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

/// What is so, in a few sentences.
fn words(studio: &Studio, seat: &SeatAt, count_of: usize) -> String {
    let cap = cap_words(&seat.report.needs, legend(seat));
    let first = match (seat.status(), &seat.report.has) {
        (SeatStatus::WrongRow, Some(has)) => {
            let kit = has.from.as_ref().map_or("", |from| &from.kit);
            let row = has.cap.row();
            format!(
                "It wears a cap of {kit} that fits and is sculpted for {row}, so it stands out from \
                 its neighbours."
            )
        }
        (SeatStatus::Filled, Some(has)) => {
            let style = &has.style;
            format!("None of its kits has an {cap}, so Fusio makes one up in {style}.")
        }
        _ => format!("None of its kits has an {cap}."),
    };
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
    let words = [Some(first), others, seats, only].into_iter().flatten();
    words.collect::<Vec<_>>().join(" ")
}

fn about<'a>(studio: &'a Studio, seat: &'a SeatAt, count: usize) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let words = text(words(studio, seat, count)).font(SANS).size(SM);
    let words = words.color(tokens.muted);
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
    let add = match (count, seat.status()) {
        (1, SeatStatus::WrongRow) => format!("+ Add {} to {into}", seat.report.needs.row()),
        (1, _) => format!("+ Add to {into}"),
        (count, _) => format!("+ Add {count} to {into}"),
    };
    let second = match (seat.status(), seat.key(&studio.keyset)) {
        (SeatStatus::WrongRow, Some(key)) => ("Show Its Key", app::Message::ShowKey(key)),
        (SeatStatus::Filled, _) => ("Change Fill Style", tell(Message::OfferStyles)),
        _ => ("Set Fill Style", tell(Message::OfferStyles)),
    };
    let deeds = row![
        primary(tokens, add, "", Some(tell(Message::AddCap))),
        ghost(tokens, second.0, Some(second.1)),
    ];
    column![words, kits, deeds.spacing(6)].spacing(10).into()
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
