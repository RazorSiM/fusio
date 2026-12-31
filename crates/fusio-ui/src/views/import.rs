//! Taking in a keyboard or a kit from elsewhere: from QMK, or from Keyboard Layout Editor.

use fusio_core::layout::body::ANGLES as CASE_ANGLES;
use fusio_core::layout::coverage::Totals;
use fusio_core::qmk::archive::MEGABYTES;
use fusio_studio::catalogue::Listed;
use fusio_studio::incoming::Told;
use iced::widget::{
    Column, canvas, column, container, responsive, row, scrollable, space, stack, text,
    text_editor, text_input,
};
use iced::{Element, Length, Padding, alignment};

use super::inspector::capital;
use super::project::{count, thousands, vertical};
use crate::app::{Message as Outer, Studio};
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, Tone, badge, badge_mono, beside_unit, dialog, dialog_head, ghost, hairline,
    input_style, label, list_or, list_row, named, note, primary, room, secondary, section_header,
    segments, thin_scrollbar, toggle_row,
};
use crate::icons::colour;
use crate::import::{Found, Message, Seen, Source, Target};
use crate::legends::files::can_drop;
use crate::qmk::{self, Qmk};
use crate::theme::{
    BASE, MEDIUM, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SM, SMALL, Tokens, XS, line,
};

/// How wide it is at the most, how wide its left side is, and how high what is in it.
const WIDEST: f32 = 1160.0;
const LEFT: f32 = 430.0;
const HIGHEST: f32 = 600.0;

/// What the field for a name is called, to begin there.
pub const SEARCH: &str = "import-search";

type Piece<'a> = Element<'a, Outer>;

fn put(message: Message) -> Outer {
    Outer::InImport(message)
}

/// Over everything else, while it is open.
pub fn view(studio: &Studio) -> Option<Piece<'_>> {
    studio.import.is_open.then(|| {
        let page = responsive(move |window| {
            let tokens = studio.tokens;
            let room = room(window, WIDEST);
            let left = match studio.import.source {
                Source::Qmk => boards(studio),
                Source::Kle => editor(studio),
            };
            // In a narrow window, both sides become narrower.
            let left = container(left).width(LEFT.min(room.width * 0.42));
            let sides = row![left, vertical(tokens), right(studio)];
            let sides = sides.height((room.height - 55.0).min(HIGHEST));
            let content = column![sources(studio), hairline(tokens), sides];
            let head = dialog_head(
                tokens,
                "Import Keyboard or Kit",
                "Boards of QMK, and layouts and kits of KLE / KLE-NG, become Fusio's own files.",
                badge_mono(tokens, Tone::Brand, "fusio import"),
            );
            dialog(
                tokens,
                room.width,
                head,
                content.into(),
                footer(studio),
                put(Message::Close),
            )
        });
        page.into()
    })
}

/// Where to take something from, and how old QMK's keyboards are.
fn sources(studio: &Studio) -> Piece<'_> {
    let tokens = studio.tokens;
    let import = &studio.import;
    let show = |source| {
        let is_on = import.source == source;
        (is_on, Some(put(Message::Show(source))))
    };
    let ((qmk, to_qmk), (kle, to_kle)) = (show(Source::Qmk), show(Source::Kle));
    let tabs = segments(
        tokens,
        [
            ("QMK Keyboards", qmk, to_qmk),
            ("KLE / KLE-NG File or Text", kle, to_kle),
        ],
        Length::Shrink,
    );
    let state = studio.catalogue.as_ref().filter(|_| qmk).map(|catalogue| {
        let known = format!(
            "{} boards of {}",
            thousands(catalogue.boards().len()),
            catalogue.date()
        );
        let failed = match &studio.qmk {
            Qmk::Failed(why) => Some(why),
            _ => None,
        };
        let failed = failed.map(|why| {
            let why = label(capital(why), SANS, XS, tokens.error);
            container(why).max_width(420).clip(true)
        });
        let fetch = match &studio.qmk {
            Qmk::Coming(Some(_)) => ghost(tokens, "Fetching…", None),
            Qmk::Coming(None) => ghost(tokens, "Reading…", None),
            _ => ghost(
                tokens,
                format!("Fetch Again ({MEGABYTES} MB)"),
                Some(Outer::InQmk(qmk::Message::Fetch)),
            ),
        };
        row![failed, fetch, badge(tokens, Tone::Ok, known)]
            .spacing(8)
            .align_y(alignment::Vertical::Center)
    });
    let bar = row![tabs, space::horizontal(), state];
    container(bar.align_y(alignment::Vertical::Center))
        .center_y(54)
        .padding([0, 24])
        .into()
}

// ------------------------------------------------------------------------- the keyboards of QMK

fn boards(studio: &Studio) -> Piece<'_> {
    let tokens = studio.tokens;
    let import = &studio.import;
    if studio.catalogue.is_none() {
        return without_qmk(studio);
    }
    let search = text_input("Such as 65 ansi, or a maker and a name", &import.search)
        .id(SEARCH)
        .on_input(|text| put(Message::Search(text)))
        .font(SANS)
        .size(BASE)
        .padding(iced::padding::horizontal(9).vertical(6))
        .style(move |_, status| input_style(tokens, status, true));
    let hits = &import.hits;
    let has_words = !import.search.trim().is_empty();
    let title = match (has_words, hits.is_guess) {
        (true, true) => "Nearly Like It",
        (true, false) => "Matches",
        (false, _) => "All Keyboards",
    };
    let rows = hits.boards.iter().map(|board| {
        let is_chosen = import.board.as_ref() == Some(&board.name);
        hit(tokens, board, is_chosen)
    });
    let more = hits.count - hits.boards.len();
    let more = (more > 0).then(|| {
        let words = format!("and {} more: type more of the name", thousands(more));
        container(label(words, SANS, XS, tokens.subtle)).padding([8, 10])
    });
    let list = Column::with_children(rows).spacing(2).push(more);
    let list = scrollable(container(list).padding(iced::padding::right(10)));
    let list = thin_scrollbar(tokens, list.width(Length::Fill).height(Length::Fill));
    let list = if hits.boards.is_empty() {
        let words = "QMK has no keyboard with such a name. A board can also be there under its maker, or you draw it in Keyboard Layout Editor.";
        text(words)
            .font(SANS)
            .size(SM)
            .color(tokens.muted)
            .height(Length::Fill)
            .into()
    } else {
        list
    };
    let content = column![
        named(tokens, "Search a Keyboard or a Standard Layout", search),
        section_header(tokens, title, Some(hits.count)),
        list,
    ];
    container(content.spacing(6))
        .padding(Padding::from([16, 24]).right(16))
        .into()
}

fn hit<'a>(tokens: &'static Tokens, board: &'a Listed, is_chosen: bool) -> Piece<'a> {
    let [least, most] = board.keys();
    let keys = if least == most {
        count(most, "key")
    } else {
        format!("{least} to {most} keys")
    };
    let about = match &board.layouts[..] {
        [only] => format!("{keys} · {}", only.name),
        several => format!("{keys} · {} layouts", several.len()),
    };
    let standard = board
        .is_standard
        .then(|| badge_mono(tokens, Tone::Neutral, "standard"));
    let name = container(label(&board.name, MONO_MEDIUM, SM, tokens.ink));
    let about = container(label(about, SANS, XS, tokens.muted));
    let copy = column![
        name.width(Length::Fill).clip(true),
        about.width(Length::Fill).clip(true),
    ];
    let content = row![copy.spacing(2), standard].spacing(8);
    list_row(
        tokens,
        content.align_y(alignment::Vertical::Center),
        [6, 10],
        is_chosen,
        put(Message::Choose(board.name.clone())),
    )
}

/// What there is to do before QMK's keyboards can be searched.
fn without_qmk(studio: &Studio) -> Piece<'_> {
    let tokens = studio.tokens;
    let fetch = |words: String| secondary(tokens, words, Outer::InQmk(qmk::Message::Fetch));
    let copy = |title: &'static str, words: String| {
        column![
            label(title, SANS_MEDIUM, BASE, tokens.ink),
            text(words).font(SANS).size(SM).color(tokens.muted),
        ]
        .spacing(6)
    };
    let content = match &studio.qmk {
        Qmk::Absent => copy(
            "QMK's keyboards are not on this computer yet",
            format!(
                "QMK is the firmware of some 3,000 keyboards, and has all of their layouts. Fusio fetches them once, about {MEGABYTES} MB, and keeps them. Nothing else is sent or fetched."
            ),
        )
        .push(space().height(6))
        .push(fetch(format!("Fetch QMK's Keyboards ({MEGABYTES} MB)"))),
        Qmk::Failed(why) => copy("QMK's keyboards cannot be read", capital(why))
            .push(space().height(6))
            .push(fetch(format!("Fetch Them ({MEGABYTES} MB)"))),
        Qmk::Coming(Some(news)) => copy("Fetching QMK's keyboards…", capital(news)),
        Qmk::Unasked | Qmk::Coming(None) | Qmk::Here(_) => {
            copy("Reading QMK's keyboards…", String::new())
        }
    };
    container(content).padding([20, 24]).into()
}

// --------------------------------------------------------------------------------- a text of KLE

fn editor(studio: &Studio) -> Piece<'_> {
    let tokens = studio.tokens;
    let import = &studio.import;
    let of = |target| {
        let is_on = import.target == target;
        (is_on, Some(put(Message::Target(target))))
    };
    let ((layout, to_layout), (kit, to_kit), (both, to_both)) =
        (of(Target::Layout), of(Target::Kit), of(Target::Both));
    let targets = segments(
        tokens,
        [
            ("Its Seats, as a Keyboard", layout, to_layout),
            ("Its Caps, as a Kit", kit, to_kit),
            ("Both", both, to_both),
        ],
        Length::Shrink,
    );
    let editor = text_editor(&import.text)
        .placeholder(if can_drop() {
            "Paste the text of the tab Raw data here, or drop a .json, .txt or .kle file on this window."
        } else {
            "Paste the text of the tab Raw data here."
        })
        .on_action(|action| put(Message::Text(action)))
        .font(MONO)
        .size(XS)
        .padding(10)
        .height(Length::Fill)
        // The text of a keyboard can have no space in it at all.
        .wrapping(text::Wrapping::WordOrGlyph)
        .style(move |_, status| {
            let edge = match status {
                text_editor::Status::Focused { .. } => tokens.brand,
                _ => tokens.border,
            };
            text_editor::Style {
                background: tokens.elevated.into(),
                border: line(edge, SMALL),
                placeholder: tokens.subtle,
                value: tokens.ink,
                selection: tokens.brand_fill.scale_alpha(0.6),
            }
        });
    let unread = import.unread.as_ref();
    let unread = unread.map(|why| note(why, tokens.error, tokens.error_soft));
    let title = row![
        label(
            "File of Keyboard Layout Editor",
            SANS_MEDIUM,
            XS,
            tokens.muted
        ),
        space::horizontal(),
        secondary(tokens, "Open a File…", put(Message::Browse)),
    ];
    let content = column![
        targets,
        title.align_y(alignment::Vertical::Center),
        editor,
        unread,
    ];
    container(content.spacing(10))
        .padding(Padding::from([16, 24]).right(16))
        .into()
}

// ------------------------------------------------------------------------ what it is taken in as

fn right(studio: &Studio) -> Piece<'_> {
    let import = &studio.import;
    let seen = import.seen().map(|(seen, _)| seen);
    // Until something is chosen, there is nothing to say about it.
    let has_choice = import.has_choice();
    let fields = has_choice.then(|| match (import.source, import.target) {
        (Source::Kle, Target::Kit) => kit_fields(studio),
        (Source::Kle, Target::Both) => column![kit_fields(studio), layout_fields(studio)]
            .spacing(10)
            .into(),
        _ => layout_fields(studio),
    });
    let notes = has_choice.then(|| notes(studio, seen));
    let content = column![fields, picture(studio, seen), notes];
    container(content.spacing(12))
        .width(Length::Fill)
        .padding(Padding::from([16, 24]).left(20))
        .into()
}

fn entry<'a>(
    tokens: &'static Tokens,
    value: &str,
    message: fn(String) -> Message,
    is_good: bool,
) -> text_input::TextInput<'a, Outer> {
    text_input("", value)
        .on_input(move |text| put(message(text)))
        .font(SANS)
        .size(BASE)
        .padding(iced::padding::horizontal(9).vertical(6))
        .style(move |_, status| input_style(tokens, status, is_good))
}

fn layout_fields(studio: &Studio) -> Piece<'_> {
    let tokens = studio.tokens;
    let import = &studio.import;
    let is_good = import.found().is_none() || studio.import_unfit().is_none();
    let file = entry(tokens, import.file(), Message::File, is_good);
    let has_angle = import.angle().is_some();
    let angle = entry(tokens, &import.angle, Message::Angle, has_angle).padding(beside_unit("deg"));
    let unit = container(label("deg", MONO, XS, tokens.subtle))
        .align_right(Length::Fill)
        .center_y(30)
        .padding([0, 9]);
    let variant = (import.source == Source::Qmk).then(|| {
        let (variants, chosen) = import.variants();
        let choices = variants.iter().map(|(name, keys, is_good)| {
            let keys = count(*keys, "key");
            if *is_good {
                format!("{name} ({keys})")
            } else {
                format!("{name} ({keys}, cannot be used)")
            }
        });
        let choices = variants.iter().zip(choices);
        let choices = choices.map(|((value, ..), name)| Choice::new(value.clone(), name));
        let choose = |variant| put(Message::Variant(variant));
        let list = list_or(tokens, "Looking…", choices.collect(), chosen, choose);
        named(tokens, "Layout Variant", list)
    });
    let places = toggle_row(
        tokens,
        "Add to the keyset's keyboards",
        "It wears the caps of all kits",
        import.is_placed,
        put(Message::Placed(!import.is_placed)),
    );
    let first = row![
        variant,
        container(named(tokens, "Output File", file)).width(Length::Fill),
    ];
    let second = row![
        container(places).width(Length::Fill),
        container(named(tokens, "Typing Angle", stack![angle, unit])).width(110),
    ];
    column![
        first.spacing(12),
        second.spacing(24).align_y(alignment::Vertical::Center)
    ]
    .spacing(10)
    .into()
}

fn kit_fields(studio: &Studio) -> Piece<'_> {
    let tokens = studio.tokens;
    let import = &studio.import;
    let is_good = import.found().is_none() || studio.import_unfit().is_none();
    let name = entry(tokens, import.kit_name(), Message::KitName, is_good);
    let words = "Its colours and styles come with it. What the keyset has already is used, and stays as it is.";
    let words = text(words).font(SANS).size(XS).color(tokens.muted);
    row![
        container(named(tokens, "Name of the Kit", name)).width(Length::FillPortion(2)),
        container(words).width(Length::FillPortion(3)),
    ]
    .spacing(16)
    .align_y(alignment::Vertical::Bottom)
    .into()
}

/// What it looks like, with the keyset's caps on it.
fn picture<'a>(studio: &'a Studio, seen: Option<&'a Seen>) -> Piece<'a> {
    let tokens = studio.tokens;
    let import = &studio.import;
    let picture = seen.and_then(|seen| seen.picture.as_ref());
    let backdrop = if picture.is_some() {
        colour(studio.keyset.backdrop.hex)
    } else {
        tokens.canvas
    };
    let art = PictureCanvas {
        picture,
        scale: studio.scale,
        sized: |size| put(Message::Sized(size)),
    };
    let art = canvas(art).width(Length::Fill).height(Length::Fill);
    let problems = seen.and_then(|seen| seen.found.as_ref()?.as_ref().err());
    let words: Option<Piece> = if let Some(problems) = problems {
        Some(trouble(tokens, problems))
    } else if picture.is_none() {
        let words = match import.source {
            _ if import.has_choice() => "Drawing it…",
            Source::Qmk => "Choose a keyboard to see it here",
            Source::Kle => "What it looks like shows here",
        };
        let words = label(words, SANS, SM, tokens.canvas_ink);
        Some(container(words).center(Length::Fill).into())
    } else {
        None
    };
    container(stack![container(art).padding(10), words])
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: line(tokens.canvas_grid, MEDIUM),
            ..container::Style::default()
        })
        .into()
}

/// Everything that is wrong, over the place of the picture.
fn trouble<'a>(tokens: &'static Tokens, problems: &'a [String]) -> Piece<'a> {
    /// Whoever corrects these sees the rest.
    const MOST: usize = 6;
    let lines = problems.iter().take(MOST);
    let lines = lines.map(|problem| {
        let words = text(problem).font(SANS).size(SM).color(tokens.error);
        words.into()
    });
    let more = problems.len().saturating_sub(MOST);
    let more = (more > 0).then(|| label(format!("and {more} more"), SANS, SM, tokens.error));
    let lines = Column::with_children(lines).push(more).spacing(6);
    let lines = container(lines).max_width(520);
    container(lines).center(Length::Fill).padding(24).into()
}

fn notes<'a>(studio: &'a Studio, seen: Option<&'a Seen>) -> Piece<'a> {
    let tokens = studio.tokens;
    let notes = seen.map(|seen| &seen.notes[..]).unwrap_or_default();
    let found = seen.and_then(|seen| seen.found.as_ref()?.as_ref().ok());
    let Some(found) = found else {
        return space().height(NOTES).into();
    };
    let mut lines: Vec<Piece> = Vec::new();
    lines.extend(same(studio, found).map(|same| line_of(tokens, "twice", Tone::Warn, same)));
    if let Some((totals, empty)) = seen.and_then(|seen| Some((seen.totals?, seen.empty))) {
        let (code, tone, words) = fitting(totals, empty, studio.import.is_placed);
        lines.push(line_of(tokens, code, tone, words));
    }
    lines.extend(notes.iter().map(|told| of_note(tokens, told)));
    if let (Found::Layout(_) | Found::Both(..), Some(angle)) = (found, studio.import.angle())
        && !CASE_ANGLES.contains(&angle)
    {
        let words = "It has no case: one can lean by 0 to 15 degrees.".to_owned();
        lines.push(line_of(tokens, "no-case", Tone::Warn, words));
    }
    let title = section_header(tokens, "Notes", Some(lines.len()));
    if lines.is_empty() {
        let words = "Nothing had to be guessed or left out.".to_owned();
        lines.push(line_of(tokens, "clean", Tone::Ok, words));
    }
    let lines = Column::with_children(lines).spacing(5);
    let lines = scrollable(container(lines).padding(iced::padding::right(10)));
    let lines = thin_scrollbar(tokens, lines.width(Length::Fill).height(Length::Fill));
    column![title, lines].height(NOTES).into()
}

/// How high the notes are.
const NOTES: f32 = 138.0;

/// Whether the keyset's kits have the caps for it, and how many seats are empty in pictures.
fn fitting(totals: Totals, empty: usize, is_placed: bool) -> (&'static str, Tone, String) {
    let Totals {
        seats,
        could_fit,
        missing,
        wrong_row,
        ..
    } = totals;
    let (code, tone, words) = match (missing, wrong_row, could_fit) {
        (0, 0, 0) => (
            "as-designed",
            Tone::Ok,
            format!("The kits have the right cap for each of its {seats} keys."),
        ),
        (0, 0, others) => (
            "could-fit",
            Tone::StandIn,
            format!(
                "The kits have a cap that fits each of its {seats} keys, {others} of them with another \
                 legend than the keyboard has."
            ),
        ),
        (0, wrong, _) => {
            let is = if wrong == 1 { "is" } else { "are" };
            let words = format!(
                "The kits have a cap for each of its {seats} keys, but {wrong} of these {is} made for \
                 another row."
            );
            ("wrong-row", Tone::Warn, words)
        }
        (missing, ..) => (
            "missing-cap",
            Tone::Warn,
            format!("The kits do not have {missing} of its {seats} caps."),
        ),
    };
    if empty == 0 {
        return (code, tone, words);
    }
    let problem = match (is_placed, empty) {
        (false, _) => "",
        (true, 1) => ", which is on the list of problems until it has a cap",
        (true, _) => ", which is on the list of problems until they have a cap",
    };
    let words = format!("{words} Pictures leave {empty} of its seats empty{problem}.");
    (code, tone, words)
}

/// Whether the project has it already.
fn same(studio: &Studio, found: &Found) -> Option<String> {
    use fusio_studio::incoming::{same_kit, same_layout};
    let now = studio.project.now();
    match found {
        Found::Layout(import) => {
            let path = same_layout(now, &import.layout)?;
            Some(format!("The project has the same keyboard in {path}."))
        }
        Found::Kit(import) => {
            let id = same_kit(now, import)?;
            Some(format!("The keyset has a kit with the same keys, {id}."))
        }
        Found::Both(kit, layout) => same_kit(now, kit)
            .map(|id| format!("The keyset has a kit with the same keys, {id}."))
            .or_else(|| {
                same_layout(now, &layout.layout)
                    .map(|path| format!("The project has the same keyboard in {path}."))
            }),
    }
}

fn of_note<'a>(tokens: &'static Tokens, told: &'a Told) -> Piece<'a> {
    let tone = if told.is_warning {
        Tone::Warn
    } else {
        Tone::Neutral
    };
    line_of(tokens, told.code, tone, told.words.clone())
}

fn line_of<'a>(tokens: &'static Tokens, code: &'a str, tone: Tone, words: String) -> Piece<'a> {
    let words = text(words).font(SANS).size(SM).color(tokens.muted);
    let content = row![
        badge_mono(tokens, tone, code),
        container(words).padding(iced::padding::top(3))
    ];
    content.spacing(10).into()
}

// ------------------------------------------------------------------------------------ taking it in

fn footer(studio: &Studio) -> Piece<'_> {
    let tokens = studio.tokens;
    let import = &studio.import;
    let unfit = studio.import_unfit();
    let refused = studio.refused.as_ref();
    let (words, ink) = match (import.found(), refused.or(unfit.as_ref())) {
        (_, Some(why)) => (format!("{}.", capital(why)), tokens.error),
        (Some(Found::Layout(_)), _) if import.is_placed => (
            format!("Writes {} · updates keyset.json", import.file()),
            tokens.subtle,
        ),
        (Some(Found::Layout(_)), _) => (format!("Writes {}", import.file()), tokens.subtle),
        (Some(Found::Kit(_)), _) => (
            "Writes a file in kits/ · updates keyset.json".to_owned(),
            tokens.subtle,
        ),
        (Some(Found::Both(..)), _) => (
            format!("Writes kit + {} · updates keyset.json", import.file()),
            tokens.subtle,
        ),
        (None, _) => (String::new(), tokens.subtle),
    };
    let can = import.found().is_some() && unfit.is_none();
    let name = match (import.source, import.target) {
        (Source::Kle, Target::Kit) => "Import Kit",
        (Source::Kle, Target::Both) => "Import Kit & Keyboard",
        _ => "Import Keyboard",
    };
    row![
        container(label(words, MONO, MONO_SMALL, ink))
            .width(Length::Fill)
            .clip(true),
        ghost(tokens, "Cancel", Some(put(Message::Close))),
        primary(tokens, name, "", can.then(|| put(Message::Import))),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center)
    .into()
}
