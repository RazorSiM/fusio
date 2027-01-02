//! Boards and coverage: the keyset's keyboards on the left, one of them large in the middle with what
//! its seats lack, and what its placement says on the right.

use fusio_core::Diagnostic;
use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Totals;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{LayoutRef, Placement};
use fusio_core::{JsonPath, kit::kit::usual_shape};
use fusio_studio::audit::share;
use fusio_studio::compiled::Board;
use fusio_studio::keyboards::{BoardFamily, search};
use iced::widget::{
    Column, button, canvas, column, container, pin, responsive, row, scrollable, space, stack,
    text, text_input,
};
use iced::{Color, Element, Length, Point, Size, alignment};

use super::project::{count, side, vertical};
use super::{audit, board_rules, seat_box};
use crate::app::{self, Studio};
use crate::boards::{CARDS, Message, SEARCH, SeatFilter, View, tell};
use crate::canvas::dots::Dots;
use crate::canvas::picture_canvas::PictureCanvas;
use crate::canvas::seats_canvas::{OnScreen, SeatsCanvas};
use crate::components::{
    BoardCard, Tone, badge, badge_mono, board_card, card, dot, hairline, input_style, label,
    list_row, primary, secondary, section_header, segments, tag_button, tags, thin_scrollbar,
};
use crate::icons::colour;
use crate::import;
use crate::jobs::Picture;
use crate::theme::{
    BASE, MD, MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, Tokens, XS,
    line,
};

pub fn view(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    if studio.boards.view == View::Audit {
        return audit::view(studio);
    }
    let body = row![
        side(tokens, left(studio), 288.0),
        vertical(tokens),
        middle(studio),
        vertical(tokens),
        side(tokens, board_rules::view(studio), 312.0),
    ];
    body.into()
}

/// The choice between the keyset's keyboards and the curated Compatibility Audit.
pub fn switch(studio: &Studio) -> Element<'_, app::Message> {
    let see = |name, view| {
        let press = tell(Message::See(view));
        (name, studio.boards.view == view, Some(press))
    };
    let views = [
        see("Board Placements", View::Placements),
        see("Compatibility Audit", View::Audit),
    ];
    segments(studio.tokens, views, Length::Shrink)
}

/// A cap as designers say it, `R3 1u PgDn`.
pub fn cap_words(cap: &CapSpec, legend: &str) -> String {
    let shape = if cap.shape() == usual_shape(legend) {
        String::new()
    } else {
        format!("{} ", cap.shape())
    };
    format!("{} {} {shape}{legend}", cap.row(), cap.size())
}

/// What a keyboard lacks in a few words, or that it lacks nothing. Empty seats go first: pictures have
/// them, and an export stops there.
fn state_of(board: &Board) -> (Tone, String) {
    let Totals {
        could_fit,
        wrong_row,
        filled,
        missing,
        ..
    } = board.fit;
    let wrong_rows = |wrong| {
        if wrong == 1 {
            "wrong row"
        } else {
            "wrong rows"
        }
    };
    // A swap can have pictures take another cap than the right one.
    let hidden = board.totals.seats - board.totals.as_designed;
    match (board.totals.missing, missing, wrong_row, filled, could_fit) {
        (0, 0, 0, 0, 0) if hidden > 0 => (Tone::Warn, format!("{hidden} not shown")),
        (0, 0, 0, 0, 0) => (Tone::Ok, "100% ok".to_owned()),
        (0, 0, 0, 0, others) if board.totals.wrong_row > 0 => (
            Tone::Warn,
            format!(
                "{others} could fit · {} {}",
                board.totals.wrong_row,
                wrong_rows(board.totals.wrong_row)
            ),
        ),
        (0, 0, 0, 0, others) => (Tone::StandIn, format!("{others} could fit")),
        (0, 0, 0, filled, _) => (Tone::Neutral, format!("{filled} made up")),
        (0, 0, wrong, ..) => {
            let wr = wrong.max(board.totals.wrong_row);
            (Tone::Warn, format!("{wr} {}", wrong_rows(wr)))
        }
        (0, missing, ..) => (Tone::Error, format!("{missing} missing")),
        (empty, ..) => (Tone::Error, format!("{empty} empty")),
    }
}

// ----------------------------------------------------------------------------------- the left side

fn left(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let boards = &studio.boards;
    let about = format!("Search Keyboards ({} Built-in)", ExampleBoard::ALL.len());
    let field = text_input("tkl, 65-ansi, alice, split…", &boards.search)
        .id(iced::widget::Id::new(SEARCH))
        .on_input(|text| tell(Message::Search(text)))
        .font(SANS)
        .size(BASE)
        .padding(iced::padding::horizontal(9).vertical(7))
        .style(move |_, status| input_style(tokens, status, true));
    let field = column![label(about, SANS_MEDIUM, XS, tokens.muted), field].spacing(6);
    let open = app::Message::InImport(import::Message::Open);
    let looks = !boards.search.trim().is_empty();
    let list = |list| {
        let list = container(list).padding(iced::padding::horizontal(14).bottom(14));
        scrollable(list).height(Length::Fill)
    };
    // Keep `container(field)` at child index [0] in both branches so Iced's positional
    // Tree::diff preserves the TextInput state and keyboard focus across the first keystroke.
    let top = container(field).padding(iced::padding::horizontal(14).top(14).bottom(if looks {
        6
    } else {
        8
    }));
    if looks {
        let results = thin_scrollbar(tokens, list(found(studio)));
        let foot = container(secondary(tokens, "+ Import KLE", open))
            .padding(iced::padding::horizontal(14).vertical(10));
        return column![top, results, hairline(tokens), foot].into();
    }
    let import_btn = container(secondary(tokens, "+ Import KLE", open))
        .padding(iced::padding::horizontal(14).bottom(8));
    let body = column![placements(studio), builtin_picker(tokens)].spacing(16);
    let list = thin_scrollbar(tokens, list(body.into()).id(CARDS));
    column![top, import_btn, list].into()
}

fn builtin_picker<'a>(tokens: &'static Tokens) -> Element<'a, app::Message> {
    let groups = BoardFamily::ALL.into_iter().map(|family| {
        let items = family.boards().into_iter().map(|board| {
            tag_button(
                tokens,
                board.as_str(),
                Some(tell(Message::AddExample(board))),
            )
        });
        column![
            label(family.label(), SANS_MEDIUM, XS, tokens.muted),
            tags(items)
        ]
        .spacing(4)
        .into()
    });
    column![
        section_header(tokens, "Built-in Boards", Some(ExampleBoard::ALL.len())),
        Column::with_children(groups).spacing(8),
    ]
    .spacing(6)
    .into()
}

fn found(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let examples = search(&studio.boards.search);
    if examples.is_empty() {
        return text("No built-in keyboard has a name like that.")
            .font(SANS)
            .size(SM)
            .color(tokens.muted)
            .into();
    }
    let example_count = examples.len();
    let example_rows = examples.into_iter().map(|(board, keys)| {
        let press = tell(Message::AddExample(board));
        let keys = count(keys, "key");
        row_of(tokens, board.as_str(), Some("Built-in"), keys, press)
    });
    column![
        section_header(tokens, "Built-in", Some(example_count)),
        Column::with_children(example_rows).spacing(1),
    ]
    .spacing(4)
    .into()
}

fn row_of<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    kind: Option<&'a str>,
    says: String,
    press: app::Message,
) -> Element<'a, app::Message> {
    let name = text(name).font(SANS_MEDIUM).size(SM).color(tokens.ink);
    let name = name.wrapping(text::Wrapping::WordOrGlyph);
    let kind = kind.map(|kind| label(kind, SANS, XS, tokens.brand));
    let content = row![
        container(name).width(Length::Fill),
        kind,
        label(says, MONO, MONO_SMALL, tokens.subtle),
    ];
    let content = content.spacing(8).align_y(alignment::Vertical::Center);
    list_row(tokens, content, [6, 8], false, press)
}

/// The keyset's keyboards.
fn placements(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let own = studio.project.now().keyset.as_deref();
    let own = own.into_iter().flat_map(|keyset| keyset.placements.iter());
    let chosen = studio.own_board().map(|(name, _)| name);
    let cards = own.map(|(name, placement)| card_of(studio, name, placement, chosen == Some(name)));
    let cards: Vec<_> = cards.collect();
    let count = cards.len();
    let none = (count == 0).then(|| {
        text("None yet. Look for one above, or choose one in the middle.")
            .font(SANS)
            .size(SM)
            .color(tokens.muted)
    });
    let cards = Column::with_children(cards).spacing(10);
    column![
        section_header(tokens, "Active Placements", Some(count)),
        none,
        cards
    ]
    .spacing(6)
    .into()
}

fn card_of<'a>(
    studio: &'a Studio,
    name: &'a str,
    placement: &'a Placement,
    is_chosen: bool,
) -> Element<'a, app::Message> {
    /// How high the picture is.
    const HEIGHT: f32 = 96.0;
    let mut all = studio.keyset.placements.iter();
    let place = all.position(|own| own.name == name);
    let board = place.and_then(|place| studio.compiled.boards.get(place));
    let board = board.filter(|board| board.layout.is_some());
    let angle = match &placement.layout {
        LayoutRef::Example(board) => Some(board.layout().typing_angle_deg),
        LayoutRef::File(path) => {
            let layout = studio.project.now().layouts.get(path);
            layout.map(|layout| layout.typing_angle_deg)
        }
    };
    let about = match (board, angle) {
        (Some(board), Some(angle)) => format!("{} seats · {angle}°", board.totals.seats),
        _ => placement.layout.to_string(),
    };
    let hex = studio.keyset.backdrop.hex;
    let picture: Element<_> = if board.is_some() {
        let picture = canvas(PictureCanvas {
            picture: studio.boards.picture(name),
            scale: studio.scale,
            sized: |size| tell(Message::CardSized(size)),
        });
        picture.width(Length::Fill).height(HEIGHT).into()
    } else {
        let ink = if hex.to_lab().l > 55.0 {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let words = label("Cannot be shown", SANS, XS, ink.scale_alpha(0.6));
        container(words)
            .center_x(Length::Fill)
            .center_y(HEIGHT)
            .into()
    };
    let card = BoardCard {
        picture,
        backdrop: colour(hex),
        name,
        kind: match placement.layout {
            LayoutRef::Example(_) => "Built-in",
            LayoutRef::File(_) => "File",
        },
        about,
        state: board.map_or((Tone::Error, "Problem".to_owned()), state_of),
        is_chosen,
        press: tell(Message::Choose(name.to_owned())),
    };
    board_card(studio.tokens, card)
}

// -------------------------------------------------------------------------------------- the middle

fn middle(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let board = studio.board_place();
    let board = board.and_then(|place| studio.compiled.boards.get(place));
    let board = board.filter(|board| board.layout.is_some());
    let own = studio.own_board();
    let has_question = studio
        .own_board()
        .is_some_and(|(name, _)| studio.boards.active_question(name).is_some());
    let state = match (own, board) {
        (None, _) => None,
        (Some(_), None) => Some(badge(tokens, Tone::Error, "Has a problem")),
        (Some(_), Some(_)) if has_question => Some(badge(tokens, Tone::Brand, "1 question")),
        (Some(_), Some(board)) => {
            let (tone, words) = match (board.totals.missing, state_of(board)) {
                (0, (Tone::Ok, _)) => (Tone::Ok, "All as designed".to_owned()),
                (0, state) => state,
                (empty, (tone, _)) => (tone, count(empty, "empty seat")),
            };
            Some(badge(tokens, tone, words))
        }
    };
    let audit = studio.boards.counting.audit().map(|audit| {
        let totals = audit.survey.totals;
        let share = share(totals.fitting(), totals.keyboards);
        let badge = badge_mono(tokens, Tone::Neutral, format!("{share} of built-in"));
        let badge = button(badge).padding(0);
        let badge = badge.on_press(tell(Message::See(View::Audit)));
        badge.style(|_, _| button::Style::default())
    });
    let bar = row![switch(studio), space::horizontal(), audit, state];
    let bar = container(bar.spacing(10).align_y(alignment::Vertical::Center));
    let bar = bar.padding([8, 14]).clip(true);
    let bar = bar.style(|_| tokens.surface.into());
    let content = match (own, board) {
        (None, _) => nothing_yet(tokens),
        (Some((name, own)), None) => problems(studio, name, own),
        (Some((name, _)), Some(board)) => {
            let fit = board.fit;
            let render_wrong_row = board.totals.wrong_row;
            let render_missing = board.totals.missing;
            responsive(move |area| large(studio, name, fit, render_wrong_row, render_missing, area))
                .into()
        }
    };
    let dots = canvas(Dots(tokens))
        .width(Length::Fill)
        .height(Length::Fill);
    let middle = column![bar, hairline(tokens), stack![dots, content]];
    let middle = container(middle).width(Length::Fill).height(Length::Fill);
    middle.style(|_| tokens.canvas.into()).into()
}

/// Where the parts of the large view are.
struct Spots {
    card: Point,
    card_size: Size,
    canvas: Size,
}

/// How far the picture is from the edge of its card, so that the card can have round corners.
const RIM: f32 = 8.0;
/// How high the line below the keyboard is.
const LEGEND: f32 = 38.0;
/// How far that is from the keyboard.
const GAP: f32 = 18.0;

impl Spots {
    /// A picture of this size as large as it can be, with the line below it.
    fn of(size_mm: [f64; 2], area: Size) -> Self {
        let side = if area.width > 640.0 { 44.0 } else { 14.0 };
        let [wide, high] = size_mm.map(|side| side as f32);
        let room = Size::new(
            (area.width - 2.0 * (side + RIM)).max(80.0),
            (area.height - 2.0 * (20.0 + RIM) - LEGEND - GAP).max(40.0),
        );
        let scale = (room.width / wide).min(room.height / high);
        // Whole pixels, so that nothing of it is blurred.
        let canvas = Size::new((wide * scale).round(), (high * scale).round());
        let card_size = canvas + Size::new(2.0 * RIM, 2.0 * RIM);
        let above = (area.height - card_size.height - GAP - LEGEND) / 2.0;
        Self {
            card: Point::new(
                ((area.width - card_size.width) / 2.0).round(),
                above.max(8.0).round(),
            ),
            card_size,
            canvas,
        }
    }
}

/// The keyboard that is looked at, with what is beside its seats.
fn large<'a>(
    studio: &'a Studio,
    name: &'a str,
    totals: Totals,
    render_wrong_row: usize,
    render_missing: usize,
    area: Size,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    // Until the large picture is there, that of the card is.
    let picture = studio.board.as_ref().map(|board| &board.picture);
    let Some(picture) = picture.or_else(|| studio.boards.picture(name)) else {
        return container(label("Drawing…", SANS, SM, tokens.canvas_ink))
            .center(Length::Fill)
            .into();
    };
    let spots = Spots::of(picture.size_mm, area);
    let backdrop = colour(studio.keyset.backdrop.hex);
    let keyboard = container(keyboard(studio, picture))
        .padding(RIM)
        .width(spots.card_size.width)
        .height(spots.card_size.height)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: line(tokens.canvas_grid, MEDIUM),
            ..container::Style::default()
        });
    let width = spots.card_size.width.max(440.0).min(area.width - 16.0);
    let below = Point::new(
        ((area.width - width) / 2.0).max(0.0),
        spots.card.y + spots.card_size.height + GAP,
    );
    let legend = container(legend(studio, totals, render_wrong_row, render_missing))
        .width(width)
        .height(LEGEND);
    let preview_note = studio.boards.active_question(name).map(|_| {
        let note_pos = Point::new(
            ((area.width - width) / 2.0).max(0.0),
            below.y + LEGEND + 6.0,
        );
        let words = label(
            "Dashed caps are new. The keyboard shows them as they would look.",
            SANS,
            XS,
            tokens.muted,
        );
        pin(container(words).center_x(width)).position(note_pos)
    });
    let on_screen = OnScreen::of(picture, spots.canvas, studio.scale);
    let place = |seat: usize| {
        let seats = studio.boards.seats.as_ref()?;
        let seat = seats.0.get(seat)?;
        let corner = spots.card + iced::Vector::new(RIM, RIM);
        let own = on_screen.area(seat) + iced::Vector::new(corner.x, corner.y);
        Some((seat, own))
    };
    let (open, over) = (studio.boards.open, studio.boards.over);
    let hint = over.filter(|_| over != open).and_then(place);
    let hint = hint.map(|(seat, own)| seat_box::hint(studio, seat, own, area));
    let opened = open.and_then(|seat| Some((seat, place(seat)?)));
    let opened = opened.map(|(n, (seat, own))| seat_box::view(studio, n, seat, own, area));
    stack![
        space().width(Length::Fill).height(Length::Fill),
        pin(keyboard).position(spots.card),
        pin(legend).position(below),
        preview_note,
        hint,
        opened.flatten(),
    ]
    .into()
}

fn keyboard<'a>(studio: &'a Studio, picture: &'a Picture) -> Element<'a, app::Message> {
    let own = canvas(PictureCanvas {
        picture: Some(picture),
        scale: studio.scale,
        sized: app::Message::BoardSized,
    });
    let own = own.width(Length::Fill).height(Length::Fill);
    let preview_new = studio
        .own_board()
        .is_some_and(|(name, _)| studio.boards.active_question(name).is_some());
    let seats = studio.boards.seats.as_deref().map(|seats| {
        let seats = SeatsCanvas {
            tokens: studio.tokens,
            seats,
            picture,
            scale: studio.scale,
            over: studio.boards.over,
            open: studio.boards.open,
            preview_new,
            filter: studio.boards.filter,
        };
        canvas(seats).width(Length::Fill).height(Length::Fill)
    });
    stack![own, seats].into()
}

/// Interactive coverage filter bar below the keyboard with one-click `Fix all` action.
fn legend(
    studio: &Studio,
    totals: Totals,
    render_wrong_row: usize,
    render_missing: usize,
) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let active = studio.boards.filter;
    let filter_pill = |ink: Color, number: usize, name: &'static str, filter: SeatFilter| {
        let is_on = active == Some(filter);
        let content = row![
            dot(ink),
            label(number.to_string(), SANS_SEMIBOLD, SM, tokens.ink),
            label(
                name,
                SANS_MEDIUM,
                SM,
                if is_on { tokens.ink } else { tokens.muted }
            ),
        ]
        .spacing(5)
        .align_y(alignment::Vertical::Center);
        button(content)
            .padding([4, 8])
            .on_press(tell(Message::Filter(Some(filter))))
            .style(move |_, status| {
                let hovered = status == button::Status::Hovered;
                let ground = if is_on {
                    Some(tokens.brand_soft.into())
                } else if hovered {
                    Some(tokens.hover.into())
                } else {
                    None
                };
                button::Style {
                    background: ground,
                    border: if is_on {
                        line(tokens.brand_line, SMALL)
                    } else {
                        iced::Border::default()
                    },
                    text_color: tokens.ink,
                    ..button::Style::default()
                }
            })
    };
    let made_up = (totals.filled > 0)
        .then(|| filter_pill(tokens.brand, totals.filled, "Made up", SeatFilter::Filled));
    let wrong_row = totals.wrong_row.max(render_wrong_row);
    let fix_all = if render_missing > 0 {
        let words = if render_missing == 1 {
            "Fix 1 missing…".to_owned()
        } else {
            format!("Fix {render_missing} missing…")
        };
        Some(primary(tokens, words, "", Some(tell(Message::FixAll))))
    } else {
        let problems = wrong_row + totals.could_fit;
        (problems > 0).then(|| {
            let words = if problems == 1 {
                "Fix 1 seat".to_owned()
            } else {
                format!("Fix all {problems} seats")
            };
            primary(tokens, words, "", Some(tell(Message::FixAll)))
        })
    };
    let content = row![
        filter_pill(
            tokens.ok,
            totals.as_designed,
            "As designed",
            SeatFilter::AsDesigned
        ),
        filter_pill(
            tokens.stand_in,
            totals.could_fit,
            "Could fit",
            SeatFilter::CouldFit
        ),
        filter_pill(tokens.warn, wrong_row, "Wrong row", SeatFilter::WrongRow),
        made_up,
        filter_pill(tokens.error, totals.missing, "Missing", SeatFilter::Missing),
        space::horizontal(),
        fix_all,
    ];
    container(content.spacing(6).align_y(alignment::Vertical::Center))
        .padding([0, 10])
        .center_y(Length::Fill)
        .width(Length::Fill)
        .style(|_| card(tokens.surface, tokens.divider))
        .into()
}

/// What the middle says as long as there is no keyboard.
fn nothing_yet<'a>(tokens: &'static Tokens) -> Element<'a, app::Message> {
    let about = text(
        "See your caps on a keyboard, and what it lacks of them. Begin with one of Fusio's own, or \
         look for any other on the left.",
    );
    let about = about.font(SANS).size(BASE).color(tokens.muted).center();
    let groups = BoardFamily::ALL.into_iter().map(|family| {
        let items = family.boards().into_iter().map(|board| {
            tag_button(
                tokens,
                board.as_str(),
                Some(tell(Message::AddExample(board))),
            )
        });
        row![
            container(label(family.short_label(), SANS_MEDIUM, XS, tokens.muted)).width(84),
            tags(items),
        ]
        .spacing(10)
        .align_y(alignment::Vertical::Center)
        .into()
    });
    let content = column![
        label("No keyboard yet", SANS_SEMIBOLD, MD, tokens.ink),
        container(about).max_width(460),
        container(Column::with_children(groups).spacing(8)).max_width(640),
    ];
    let content = content.spacing(14).align_x(alignment::Horizontal::Center);
    container(content).center(Length::Fill).into()
}

/// What is wrong with a keyboard that cannot be shown.
fn problems<'a>(studio: &'a Studio, name: &str, own: &'a Placement) -> Element<'a, app::Message> {
    /// How many of its problems show.
    const MOST: usize = 5;
    let tokens = studio.tokens;
    let path = JsonPath::root().key("placements").key(name).to_string();
    let is_about = |problem: &&Diagnostic| {
        let layout = matches!(&own.layout, LayoutRef::File(file) if *file == problem.file);
        layout || (problem.file == KEYSET_FILE && problem.path.as_str().starts_with(&path))
    };
    let mut about = studio.compiled.errors.iter().filter(is_about);
    let shown = about.by_ref().take(MOST).map(|problem| {
        let place = match problem.path.as_str() {
            "" => problem.file.clone(),
            path => format!("{} · {path}", problem.file),
        };
        let words = text(&problem.message).font(SANS).size(SM).color(tokens.ink);
        let problem = column![label(place, MONO, MONO_SMALL, tokens.error), words];
        problem.spacing(3).into()
    });
    let shown = Column::with_children(shown).spacing(10);
    let more = about.count();
    let more = (more > 0).then(|| label(format!("and {more} more"), SANS, SM, tokens.muted));
    let hint = "Correct the file, and the keyboard shows here at once.";
    let content = column![
        label(
            "This keyboard cannot be shown",
            SANS_SEMIBOLD,
            MD,
            tokens.ink
        ),
        shown,
        more,
        hairline(tokens),
        text(hint).font(SANS).size(XS).color(tokens.muted),
    ];
    let content = container(content.spacing(12)).max_width(460).padding(20);
    let content = content.style(|_| card(tokens.surface, tokens.error.scale_alpha(0.4)));
    container(content).center(Length::Fill).padding(20).into()
}

/// What is in the middle of a view that has nothing to show, with what can be done about it.
pub fn invitation<'a>(
    tokens: &'static Tokens,
    title: &'a str,
    about: String,
    action: Option<(&'a str, app::Message)>,
) -> Element<'a, app::Message> {
    let about = text(about)
        .font(SANS)
        .size(BASE)
        .color(tokens.muted)
        .center();
    let action = action.map(|(name, press)| primary(tokens, name, "", Some(press)));
    let content = column![
        label(title, SANS_SEMIBOLD, MD, tokens.ink),
        container(about).max_width(420),
        action,
    ];
    let content = content.spacing(14).align_x(alignment::Horizontal::Center);
    container(content).center(Length::Fill).into()
}

/// Words in a small frame, for what is so and cannot be changed.
pub fn fixed<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    value: String,
) -> Element<'a, app::Message> {
    let value = container(label(value, SANS, BASE, tokens.muted));
    let value = value
        .padding(iced::padding::horizontal(9).vertical(6))
        .width(Length::Fill)
        .clip(true)
        .style(|_| container::Style {
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        });
    column![label(name, SANS_MEDIUM, XS, tokens.muted), value]
        .spacing(4)
        .width(Length::Fill)
        .into()
}
