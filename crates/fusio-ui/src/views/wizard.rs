//! Putting a new keyset together: what it has at the left, and what that looks like at the right.

use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::ExampleBoard;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_studio::palettes::{PALETTES, Palette};
use fusio_studio::scaffold::{Git, Start, short};
use iced::widget::{
    Column, Row, button, canvas, column, container, responsive, row, scrollable, space, text,
    text_input,
};
use iced::{Element, Length, Padding, Size, alignment};

use super::inspector::capital;
use super::panels::about_preset;
use super::project::{count, thousands};
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, Tone, badge, badge_mono, chip, dialog, dialog_head, ghost, input_style, label, named,
    note, primary, room, secondary, section_header, select, thin_scrollbar, toggle_row,
};
use crate::icons::colour;
use crate::jobs::Picture;
use crate::shell::Message as Outer;
use crate::theme::{
    BASE, MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, TINY, Tokens, XS,
    line,
};
use crate::wizard::{Making, Message, Wizard};

/// How wide it is at the most, and how wide the picture's side of it.
const WIDEST: f32 = 1160.0;
const PICTURE: f32 = 460.0;
/// In a window that is narrower, there is no picture.
const NARROW: f32 = 960.0;
/// What is free at either side of the form.
const SIDE: f32 = 24.0;
/// How wide a card is at the least, for the longest name of a kit and its number of keys, and what is
/// between two.
const CARD: f32 = 184.0;
const GAP: f32 = 8.0;
/// How wide a switch of the footer is with its words, and what is between the two.
const SWITCH: f32 = 210.0;
const APART: f32 = 28.0;
/// How wide it is at the least with the switches beside the buttons: a switch, the other one with no
/// more than its words (169), the buttons (214), and what is between these, at the sides and round it.
pub const ONE_ROW: f32 = SWITCH + APART + 169.0 + APART + 214.0 + 2.0 * SIDE + 2.0;
/// How much higher the footer is with the switches above the buttons.
const HIGHER: f32 = 78.0;

/// What the field for the name is called, to begin there.
pub const NAME: &str = "new-keyset-name";

type Piece<'a> = Element<'a, Message>;

pub fn view<'a>(tokens: &'static Tokens, wizard: &'a Wizard, scale: f32) -> Element<'a, Outer> {
    let page = responsive(move |window| {
        let in_one_row = room(window, WIDEST).width >= ONE_ROW;
        let higher = if in_one_row { 0.0 } else { HIGHER };
        let room = room(Size::new(window.width, window.height - higher), WIDEST);
        let has_picture = room.width >= NARROW;
        // In a narrow window, the names on the left need the room.
        let beside = if has_picture {
            PICTURE.min(room.width * 0.38)
        } else {
            0.0
        };
        let columns = columns(room.width - beside - 2.0 * SIDE);
        let form = container(form(tokens, wizard, has_picture, columns));
        let form = form.padding(Padding::from([18.0, SIDE]));
        let form = scrollable(form).width(Length::Fill);
        let form = thin_scrollbar(tokens, form);
        let content: Piece = if has_picture {
            let line = container(space().width(1).height(Length::Fill));
            let line = line.style(|_| tokens.divider.into());
            let height = room.height.min(FORM);
            let picture = container(picture(tokens, wizard, scale)).width(beside);
            row![form, line, picture].height(height).into()
        } else {
            container(form).max_height(room.height).into()
        };
        let head = dialog_head(
            tokens,
            "New Keyset Project",
            "Plain files to begin with: keyset.json, its kits, and a keyboard that wears them.",
            badge_mono(tokens, Tone::Brand, "schema v1"),
        );
        let dialog = dialog(
            tokens,
            room.width,
            head,
            content.map(Some),
            footer(tokens, wizard, in_one_row),
            None,
        );
        dialog.map(|message: Option<Message>| message.map_or(Outer::CloseNew, Outer::InNew))
    });
    page.into()
}

/// How high all of the form is.
const FORM: f32 = 646.0;

fn form<'a>(
    tokens: &'static Tokens,
    wizard: &'a Wizard,
    has_picture: bool,
    columns: usize,
) -> Piece<'a> {
    let start = &wizard.start;
    let chosen = format!(
        "{} selected · {}",
        start.kits.len(),
        count(start.caps(), "cap")
    );
    let refused = wizard.refused.as_ref();
    let refused = refused.map(|why| note(why, tokens.error, tokens.error_soft));
    column![
        refused,
        place(tokens, wizard),
        column![
            section_header(tokens, "Cap Profile", None),
            profiles(tokens, start.profile),
        ],
        column![
            titled(tokens, "Starter Kits", chosen),
            kits(tokens, start, columns),
        ],
        // Without a picture, what is beside it has its place here.
        failed(tokens, wizard).filter(|_| !has_picture),
        options(tokens, start),
        (!has_picture).then(|| without_picture(tokens, wizard)),
        column![
            section_header(tokens, "Starter Palette", None),
            palettes(tokens, start.palette, columns),
        ],
        summary(tokens, wizard),
    ]
    .spacing(10)
    .into()
}

/// The title of a part, with a few words about it.
fn titled<'a>(tokens: &'static Tokens, title: &'a str, words: String) -> Piece<'a> {
    let line = row![
        label(title.to_uppercase(), SANS_SEMIBOLD, XS, tokens.muted),
        label(words, MONO, TINY, tokens.subtle),
    ];
    let line = line.spacing(8).align_y(alignment::Vertical::Center);
    column![line, crate::components::hairline(tokens)]
        .spacing(6)
        .padding([6, 0])
        .into()
}

// --------------------------------------------------------------------------- its name and place

fn place<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Piece<'a> {
    let folder = wizard.site().map(|site| &site.folder);
    let is_good = folder.is_none_or(Result::is_ok);
    let input = |value: &str, message: fn(String) -> Message| {
        text_input("", value)
            .on_input(message)
            .on_submit(Message::Create)
            .font(SANS)
            .size(BASE)
            .padding(iced::padding::horizontal(9).vertical(6))
            .style(move |_, status| input_style(tokens, status, is_good))
    };
    let parent = row![
        input(&wizard.parent, Message::Parent),
        secondary(tokens, "Choose…", Message::Browse),
    ];
    let parent = parent.spacing(8).align_y(alignment::Vertical::Center);
    let fields = row![
        container(named(
            tokens,
            "Keyset Name",
            input(&wizard.name, Message::Name).id(NAME)
        ))
        .width(Length::FillPortion(4)),
        container(named(tokens, "Goes Into", parent)).width(Length::FillPortion(5)),
    ];
    let (words, ink) = match folder {
        Some(Ok(folder)) => (format!("Makes {}", short(folder)), tokens.muted),
        Some(Err(why)) => (capital(why), tokens.error),
        None => (String::new(), tokens.muted),
    };
    let words = container(label(words, MONO, MONO_SMALL, ink));
    column![
        fields.spacing(12),
        words.width(Length::Fill).height(16).clip(true),
    ]
    .spacing(6)
    .into()
}

// ----------------------------------------------------------------------------- what it is made of

fn profiles<'a>(tokens: &'static Tokens, chosen: ProfileId) -> Piece<'a> {
    let card = |profile: ProfileId, name, rows, hint| {
        let is_chosen = profile == chosen;
        let tone = if is_chosen {
            Tone::Brand
        } else {
            Tone::Neutral
        };
        let head = row![
            label(name, SANS_SEMIBOLD, BASE, tokens.ink),
            space::horizontal(),
            badge_mono(tokens, tone, rows)
        ];
        let content = column![
            head.align_y(alignment::Vertical::Center),
            text(hint).font(SANS).size(XS).color(tokens.muted),
        ];
        choice(
            tokens,
            content.spacing(6).into(),
            Padding::from([10, 11]),
            Message::Profile(profile),
            is_chosen,
        )
    };
    row![
        card(
            ProfileId::Cherry,
            "Cherry",
            "R0-R5",
            "Cylindrical dish, legends in the corner"
        ),
        card(
            ProfileId::Sa,
            "SA",
            "R1-R4",
            "Tall, round dish, centred legends"
        ),
    ]
    .spacing(8)
    .into()
}

/// Something that can be chosen, with an edge that shows whether it is.
fn choice<'a>(
    tokens: &'static Tokens,
    content: Piece<'a>,
    padding: Padding,
    press: Message,
    is_chosen: bool,
) -> Piece<'a> {
    button(content)
        .padding(padding)
        .width(Length::Fill)
        .on_press(press)
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            let ground = match () {
                () if is_chosen => tokens.brand_soft,
                () if hovered => tokens.hover,
                () => tokens.elevated,
            };
            let edge = if is_chosen {
                tokens.brand
            } else {
                tokens.divider
            };
            button::Style {
                background: Some(ground.into()),
                border: line(edge, SMALL),
                text_color: tokens.ink,
                ..button::Style::default()
            }
        })
        .into()
}

/// The kits of whole keyboards first, and then what others have besides.
const KITS: [KitPreset; 10] = [
    KitPreset::TklBase,
    KitPreset::Iso,
    KitPreset::SixtyFive,
    KitPreset::Hhkb,
    KitPreset::Forty,
    KitPreset::FortyStaggered,
    KitPreset::Numpad,
    KitPreset::Tsangan,
    KitPreset::Alice,
    KitPreset::Split,
];

fn kits<'a>(tokens: &'static Tokens, start: &Start, columns: usize) -> Piece<'a> {
    let cards = KITS.map(|preset| {
        let is_chosen = start.kits.contains(&preset);
        let (name, _) = about_preset(preset);
        let ink = if is_chosen {
            tokens.brand
        } else {
            tokens.subtle
        };
        let content = row![
            label(name, SANS_MEDIUM, SM, tokens.ink),
            space::horizontal(),
            label(
                format!("{} keys", start.keys_of(preset)),
                MONO,
                MONO_SMALL,
                ink
            ),
        ];
        let content = content.align_y(alignment::Vertical::Center);
        let press = Message::Kit(preset);
        choice(
            tokens,
            content.into(),
            Padding::from([7, 10]),
            press,
            is_chosen,
        )
    });
    grid(cards, columns)
}

/// How many cards go beside each other in this width: three, or as many as keep their words.
fn columns(width: f32) -> usize {
    match width {
        width if width >= 3.0 * CARD + 2.0 * GAP => 3,
        width if width >= 2.0 * CARD + GAP => 2,
        _ => 1,
    }
}

/// So many beside each other.
fn grid<'a>(cards: impl IntoIterator<Item = Piece<'a>>, columns: usize) -> Piece<'a> {
    let mut cards = cards.into_iter().peekable();
    let mut rows = Vec::new();
    while cards.peek().is_some() {
        let mut few: Vec<Piece> = cards.by_ref().take(columns).collect();
        few.resize_with(columns, || space::horizontal().into());
        rows.push(Row::with_children(few).spacing(GAP).into());
    }
    Column::with_children(rows).spacing(GAP).into()
}

fn options<'a>(tokens: &'static Tokens, start: &Start) -> Piece<'a> {
    let usual = start.profile.profile().bottom_row;
    let rows = Start::bottom_rows(start.profile).map(|row| {
        if row == usual {
            Choice::new(None, format!("{row} (usual)"))
        } else {
            Choice::new(Some(row), row.as_str())
        }
    });
    let own: Option<SculptRow> = start.bottom_row.filter(|row| *row != usual);
    let forms = [
        (ModifierForm::Text, "Words"),
        (ModifierForm::Icon, "Icons"),
        (ModifierForm::Both, "Icons + words"),
    ];
    let forms = forms.map(|(form, name)| Choice::new(form, name));
    let scripts = Script::ALL
        .iter()
        .map(|&script| Choice::new(Some(script), script_name(script)));
    let scripts = [Choice::new(None, "None")].into_iter().chain(scripts);
    row![
        select(
            tokens,
            "Bottom Row",
            rows.collect(),
            Some(&own),
            Message::BottomRow
        ),
        select(
            tokens,
            "Modifiers",
            forms.into(),
            Some(&start.modifiers),
            Message::Modifiers
        ),
        select(
            tokens,
            "Second Script",
            scripts.collect(),
            Some(&start.script),
            Message::Script
        ),
    ]
    .spacing(8)
    .into()
}

fn script_name(script: Script) -> &'static str {
    match script {
        Script::Hiragana => "Hiragana",
        Script::Katakana => "Katakana",
        Script::Hangul => "Hangul",
        Script::Cyrillic => "Cyrillic",
        Script::Greek => "Greek, where it differs",
        Script::GreekFull => "Greek, every letter",
    }
}

fn palettes<'a>(tokens: &'static Tokens, chosen: &Palette, columns: usize) -> Piece<'a> {
    let cards = PALETTES.iter().map(|palette| {
        let chips = palette.chips().into_iter().zip(["A", "Fn", "Esc"]);
        let chips = chips.map(|([cap, ink], word)| {
            let (cap, ink) = (colour(cap), colour(ink));
            let word = container(label(word, SANS_SEMIBOLD, 9.0, ink));
            word.center_x(22)
                .center_y(20)
                .style(move |_| container::Style {
                    background: Some(cap.into()),
                    border: line(tokens.border, 4.0),
                    ..container::Style::default()
                })
                .into()
        });
        let content = row![
            Row::with_children(chips).spacing(2),
            label(palette.name, SANS_MEDIUM, SM, tokens.ink),
        ];
        let content = content.spacing(8).align_y(alignment::Vertical::Center);
        choice(
            tokens,
            content.into(),
            Padding::from([6, 8]),
            Message::Palette(palette),
            palette == chosen,
        )
    });
    grid(cards, columns)
}

/// What will be written, and how many keyboards the kits are for.
fn summary<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Piece<'a> {
    let kits = match wizard.start.kits.len() {
        1 => "1 kit".to_owned(),
        kits => format!("{kits} kits"),
    };
    let schemas = if wizard.has_schemas {
        " + 3 schemas"
    } else {
        ""
    };
    let words = format!("Writes keyset.json + {kits}{schemas}");
    let reach = wizard.reach().map(|(reach, is_current)| {
        let tone = if is_current { Tone::Ok } else { Tone::Neutral };
        let share = match reach.percent() {
            0 => reach.covered.to_string(),
            percent => format!("{percent}%"),
        };
        let words = format!(
            "Fits {share} of QMK's {} keyboards",
            thousands(reach.keyboards)
        );
        badge(tokens, tone, words)
    });
    let content = row![
        label(words, MONO, MONO_SMALL, tokens.subtle),
        space::horizontal(),
        reach,
    ];
    container(content.align_y(alignment::Vertical::Center))
        .center_y(38)
        .padding([0, 12])
        .style(|_| container::Style {
            background: Some(tokens.canvas.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

// --------------------------------------------------------------------------- what it looks like

/// What a board is called.
pub fn board_name(board: ExampleBoard) -> &'static str {
    match board {
        ExampleBoard::Hhkb7u => "HHKB, 7u spacebar",
        ExampleBoard::SixtyAnsi => "60%, ANSI",
        ExampleBoard::SixtyFiveAnsi => "65%, ANSI",
        ExampleBoard::SeventyFiveAnsi => "75%, ANSI",
        ExampleBoard::TklAnsi => "Tenkeyless, ANSI",
        ExampleBoard::FullAnsi => "Full size, ANSI",
        ExampleBoard::Ortho4x12 => "40%, straight 4 x 12",
        ExampleBoard::FortyStaggered => "40%, staggered",
        ExampleBoard::Alice => "Alice",
        ExampleBoard::AliceArrows => "Alice with arrows",
        ExampleBoard::AliceArrowsIso => "Alice with arrows, ISO",
        ExampleBoard::Split3x6 => "Split, 3 x 6",
    }
}

/// Why there is no picture of what was chosen.
fn failed<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Option<Piece<'a>> {
    let failed = match &wizard.failed {
        _ if wizard.start.kits.is_empty() => Some("Choose a kit to begin with."),
        Some(why) => Some(&**why),
        None => None,
    };
    failed.map(|why| note(why, tokens.warn, tokens.warn_soft))
}

/// The example boards that the kits cover, and the one that is chosen.
fn keyboards(wizard: &Wizard) -> (&[ExampleBoard], Option<ExampleBoard>) {
    wizard.drawn().map_or((&[], None), |drawn| {
        (&drawn.outlook.keyboards, drawn.outlook.keyboard)
    })
}

fn first_keyboard<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Piece<'a> {
    let (keyboards, keyboard) = keyboards(wizard);
    let choices = keyboards.iter();
    let choices = choices.map(|board| Choice::new(Some(*board), board_name(*board)));
    let choices = choices.chain([Choice::new(None, "None yet")]).collect();
    select(
        tokens,
        "First Keyboard",
        choices,
        Some(&keyboard),
        Message::Keyboard,
    )
}

/// What there is to choose beside the pictures, and none of these. That there is no room for them is
/// told as well, or they would be drawn on and on for nobody.
fn without_picture<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Piece<'a> {
    // A canvas tells its size as soon as it is there, and iced leaves out one that has none.
    let none = |sized: fn(Size) -> Message| {
        let art = PictureCanvas {
            picture: None,
            scale: 1.0,
            sized: move |_| sized(Size::ZERO),
        };
        canvas(art).width(1).height(1)
    };
    row![
        first_keyboard(tokens, wizard),
        none(Message::SheetSized),
        none(Message::BoardSized),
    ]
    .into()
}

fn picture<'a>(tokens: &'static Tokens, wizard: &'a Wizard, scale: f32) -> Piece<'a> {
    let drawn = wizard.drawn();
    let (keyboards, keyboard) = keyboards(wizard);
    let words = match keyboard {
        Some(_) => "It has the right cap on every key.",
        None if keyboards.is_empty() => {
            "No example board takes just these caps. You can import a keyboard later."
        }
        None => "You can add or import one later.",
    };
    let sheet = framed(
        tokens,
        wizard,
        drawn.and_then(|drawn| drawn.sheet.as_ref()),
        scale,
        Message::SheetSized,
    );
    let board = framed(
        tokens,
        wizard,
        drawn.and_then(|drawn| drawn.board.as_ref()),
        scale,
        Message::BoardSized,
    );
    let content = column![
        named(
            tokens,
            "Kit Sheet",
            column![sheet, chips(tokens, wizard)].spacing(8)
        ),
        failed(tokens, wizard),
        first_keyboard(tokens, wizard),
        board,
        label(words, SANS, XS, tokens.subtle),
    ];
    container(content.spacing(10))
        .padding(Padding::from([18, 20]))
        .into()
}

/// A picture on the keyset's own backdrop.
fn framed<'a>(
    tokens: &'static Tokens,
    wizard: &'a Wizard,
    picture: Option<&'a Picture>,
    scale: f32,
    sized: fn(Size) -> Message,
) -> Piece<'a> {
    let backdrop = wizard.drawn().map_or(tokens.canvas, |drawn| {
        colour(drawn.outlook.keyset.backdrop.hex)
    });
    let art = PictureCanvas {
        picture,
        scale,
        sized,
    };
    let art = canvas(art).width(Length::Fill).height(Length::Fill);
    container(art)
        .padding(8)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: line(tokens.canvas_grid, MEDIUM),
            ..container::Style::default()
        })
        .into()
}

/// The colours of the palette by their names.
fn chips<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Piece<'a> {
    let Some(drawn) = wizard.drawn() else {
        return space().into();
    };
    let colours = drawn.outlook.keyset.palette.iter().map(|(name, of)| {
        let name = label(name.to_owned(), SANS, XS, tokens.muted);
        row![chip(tokens, colour(of.hex), 11.0), name]
            .spacing(5)
            .align_y(alignment::Vertical::Center)
            .into()
    });
    Row::with_children(colours)
        .spacing(12)
        .wrap()
        .vertical_spacing(4)
        .into()
}

// ------------------------------------------------------------------------------------ making it

fn footer<'a>(
    tokens: &'static Tokens,
    wizard: &'a Wizard,
    in_one_row: bool,
) -> Element<'a, Option<Message>> {
    let (hint, can) = match wizard.git() {
        None => (String::new(), true),
        Some(Git::Ready) => ("Without a first commit".to_owned(), true),
        Some(Git::Missing) => ("git is not installed".to_owned(), false),
        Some(Git::Inside(folder)) => {
            let name = folder.file_name().unwrap_or_default().to_string_lossy();
            (format!("Already in that of {name}"), false)
        }
    };
    let is_on = wizard.wants_git && can;
    let git = toggle_row(
        tokens,
        "Git repository",
        hint,
        is_on,
        can.then_some(Message::Git(!is_on)),
    );
    let schemas = toggle_row(
        tokens,
        "JSON Schema links",
        "Editors complete the files",
        wizard.has_schemas,
        Message::Schemas(!wizard.has_schemas),
    );
    let create = match wizard.making {
        Making::No => "Create & Open Studio",
        Making::Asked | Making::GoesOn => "Making It…",
    };
    let create = primary(
        tokens,
        create,
        "",
        wizard.can_make().then_some(Message::Create),
    );
    let cancel = ghost(tokens, "Cancel", Some(None));
    if !in_one_row {
        let buttons = row![space::horizontal(), cancel, create.map(Some)].spacing(8);
        let switches: Piece = column![git, schemas].spacing(4).into();
        return column![switches.map(Some), buttons].spacing(8).into();
    }
    let switches = row![
        container(git).width(SWITCH),
        container(schemas).width(SWITCH),
        space::horizontal(),
    ];
    let switches: Piece = switches.spacing(APART).into();
    row![switches.map(Some), cancel, create.map(Some)]
        .spacing(8)
        .align_y(alignment::Vertical::Center)
        .into()
}
