//! Putting a new keyset together: what it has at the left, and what that looks like at the right.

use fusio_core::kit::iso::{IsoBundle, IsoLocale};
use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::ExampleBoard;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_studio::keyboards::BoardFamily;
use fusio_studio::palettes::{PALETTES, Palette};
use fusio_studio::scaffold::{
    Git, KitGrouping, SCHEMA_FILES, Start, StartMode, StartSummary, WIZARD_BOARDS, short,
};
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
    Choice, Tone, badge, badge_mono, chip, dialog, dialog_head, ghost, input_style, label, list,
    named, note, primary, room, secondary, section_header, segments, select, thin_scrollbar,
    toggle_row,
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
        let mode_tabs = segments(
            tokens,
            [
                (
                    "Pick Keyboards",
                    wizard.start.mode == StartMode::BoardFirst,
                    Some(Message::Mode(StartMode::BoardFirst)),
                ),
                (
                    "Pick Raw Kit Presets",
                    wizard.start.mode == StartMode::RawPresets,
                    Some(Message::Mode(StartMode::RawPresets)),
                ),
            ],
            Length::Shrink,
        );
        let head_right: Element<'a, Option<Message>> = if wizard.start.mode == StartMode::BoardFirst
        {
            row![
                mode_tabs.map(Some),
                badge_mono(tokens, Tone::Brand, "Zero duplicates"),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center)
            .into()
        } else {
            row![
                mode_tabs.map(Some),
                badge_mono(tokens, Tone::Brand, "schema v1"),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center)
            .into()
        };
        let subtitle = if wizard.start.mode == StartMode::BoardFirst {
            "Pick the keyboards you want your set to fit. Fusio adds each shared cap once — never duplicating alphas or modifiers."
        } else {
            "Plain files to begin with: keyset.json, its kits, and a keyboard that wears them."
        };
        let head = dialog_head(tokens, "New Keyset Project", subtitle, head_right);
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
    let refused = wizard.refused.as_ref();
    let refused = refused.map(|why| note(why, tokens.error, tokens.error_soft));
    let kitting_section: Piece = if start.mode == StartMode::BoardFirst {
        board_first_section(tokens, wizard, columns)
    } else {
        let drawn = active_drawn(wizard);
        let total_caps = drawn.map_or_else(|| start.caps(), |d| d.outlook.summary().caps);
        let chosen = if start.iso_locales.is_empty() {
            format!(
                "{} selected · {}",
                start.kits.len(),
                count(total_caps, "cap")
            )
        } else {
            format!(
                "{} selected + ISO · {}",
                start.kits.len(),
                count(total_caps, "cap")
            )
        };
        column![
            titled(tokens, "Starter Kits", chosen),
            kits(tokens, start, columns),
        ]
        .into()
    };
    column![
        refused,
        place(tokens, wizard),
        column![
            section_header(tokens, "Cap Profile", None),
            profiles(tokens, start.profile),
        ],
        kitting_section,
        iso_section(tokens, start),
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

/// Short wizard card title, pill label, and distinguishing-keys hint for a featured board.
fn wizard_board_info(board: ExampleBoard) -> (&'static str, &'static str, &'static str) {
    match board {
        ExampleBoard::TklAnsi => ("TKL (80%)", "TKL", "Alphas, F-row, nav"),
        ExampleBoard::SeventyFiveAnsi => ("75% ANSI", "75%", "F-row, 1.75u Shift, 1u mods"),
        ExampleBoard::SixtyFiveAnsi => ("65% ANSI", "65%", "1.75u Shift + nav col"),
        ExampleBoard::Hhkb7u => ("HHKB", "HHKB", "7u space, split BS, R3 Ctrl"),
        ExampleBoard::TklIso => ("TKL ISO", "ISO", "ISO Enter, short LShift, AltGr"),
        ExampleBoard::TklTsangan => ("TKL WKL / Tsangan", "WKL / 7u", "7u space, 1.5u/1u mods"),
        ExampleBoard::FullAnsi => ("Full Size", "Full", "Adds Numpad (2u 0)"),
        ExampleBoard::Compact1800 => ("1800 Compact", "1800", "Compact numpad (1u 0)"),
        ExampleBoard::Alice => ("Alice / Arisu", "Alice", "2u/2.75u spaces, extra B"),
        ExampleBoard::FortyStaggered => ("40% Staggered", "40%", "4-row staggered, 6.25u"),
        ExampleBoard::Ortho4x12 => ("40% Ortho", "Ortho", "1u grid, 2u space"),
        ExampleBoard::Split3x6 => ("Split 3x6", "Split", "Thumb 1.5u keys"),
        ExampleBoard::AliceArrowsIso => ("Alice ISO", "Alice ISO", "Turned Alice + ISO Enter"),
        _ => (board_name(board), board.as_str(), ""),
    }
}

/// The active preview snapshot, returning `None` when nothing is selected so stale counts/images
/// never show beside an empty-selection prompt.
fn active_drawn(wizard: &Wizard) -> Option<&std::sync::Arc<crate::wizard::Drawn>> {
    (!wizard.start.is_empty()).then(|| wizard.drawn()).flatten()
}

/// Board-first target keyboard picker and kit-grouping toggle.
fn board_first_section<'a>(
    tokens: &'static Tokens,
    wizard: &'a Wizard,
    columns: usize,
) -> Piece<'a> {
    let start = &wizard.start;
    let ordered = start.ordered_boards();
    let primary_board = ordered.first().copied();
    let drawn = active_drawn(wizard);
    let total_caps = drawn.map_or_else(|| start.caps(), |d| d.outlook.summary().caps);
    let deduped = drawn.map_or(0, |d| d.outlook.deduped_count);

    let right_stats = if total_caps > 0 {
        let skipped = if deduped > 0 {
            format!(" · {deduped} duplicates skipped")
        } else {
            String::new()
        };
        format!("{total_caps} unique caps{skipped}")
    } else {
        "Pick one or more boards".to_owned()
    };
    let head = row![
        label(
            "KEYBOARDS YOUR SET WILL FIT",
            SANS_SEMIBOLD,
            XS,
            tokens.muted
        ),
        label(
            format!("{} SELECTED", ordered.len()),
            MONO,
            TINY,
            tokens.subtle
        ),
        space::horizontal(),
        label(right_stats, MONO, TINY, tokens.ok),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center);

    let (filter_bar, visible_boards) = board_filter_controls(tokens, wizard);

    let board_cols = columns.max(1);
    let cards: Vec<Piece<'a>> = visible_boards
        .into_iter()
        .map(|board| board_card_choice(tokens, start, drawn, primary_board, board))
        .collect();

    let boards_area: Piece<'a> = if cards.is_empty() {
        label(
            "No curated boards match your search.",
            SANS,
            XS,
            tokens.subtle,
        )
        .into()
    } else {
        grid(cards, board_cols)
    };

    let group_row = grouping_card(tokens, start, drawn, total_caps);
    column![
        column![head, crate::components::hairline(tokens)]
            .spacing(6)
            .padding([4, 0]),
        filter_bar,
        boards_area,
        group_row,
    ]
    .spacing(8)
    .into()
}

fn board_filter_controls<'a>(
    tokens: &'static Tokens,
    wizard: &'a Wizard,
) -> (Piece<'a>, Vec<ExampleBoard>) {
    let start = &wizard.start;
    let search_input = text_input("Search all 64 boards…", &wizard.board_search)
        .on_input(Message::BoardSearch)
        .font(SANS)
        .size(SM)
        .padding([5, 8])
        .style(move |_, status| input_style(tokens, status, true));

    let default_family_label = if wizard.board_search.trim().is_empty() {
        format!("Featured ({})", WIZARD_BOARDS.len())
    } else {
        format!("All {} boards", ExampleBoard::ALL.len())
    };
    let mut family_choices = vec![Choice::new(None, default_family_label)];
    for family in BoardFamily::ALL {
        let total = family.boards().len();
        let count_sel = start
            .boards
            .iter()
            .filter(|&&b| BoardFamily::of(b) == family)
            .count();
        let text_label = if count_sel > 0 {
            format!("{} ({total}) · {count_sel} selected", family.short_label())
        } else {
            format!("{} ({total})", family.short_label())
        };
        family_choices.push(Choice::new(Some(family), text_label));
    }
    let filter_bar = row![
        container(list(
            tokens,
            family_choices,
            Some(&wizard.board_family),
            Message::BoardFamily,
        ))
        .width(185),
        search_input,
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center)
    .into();

    let visible_boards = wizard.visible_boards();

    (filter_bar, visible_boards)
}

fn board_card_choice<'a>(
    tokens: &'static Tokens,
    start: &Start,
    drawn: Option<&std::sync::Arc<crate::wizard::Drawn>>,
    primary_board: Option<ExampleBoard>,
    board: ExampleBoard,
) -> Piece<'a> {
    let is_chosen = start.boards.contains(&board);
    let (name, _, raw_hint) = wizard_board_info(board);
    let hint = if raw_hint.is_empty() {
        format!("{} keys", board.layout().seats.len())
    } else {
        raw_hint.to_owned()
    };
    let delta = drawn.and_then(|d| d.outlook.board_deltas.get(&board).copied());
    let (delta_text, delta_ink) = match (is_chosen, Some(board) == primary_board, delta) {
        (true, true, Some(n)) => (format!("{n} caps"), tokens.brand),
        (true, false, Some(0)) => ("0 extra".to_owned(), tokens.ok),
        (true, false, Some(n)) => (format!("+{n} only"), tokens.ok),
        (false, _, Some(0)) => ("already fit".to_owned(), tokens.ok),
        (false, _, Some(n)) => (format!("+{n} caps"), tokens.subtle),
        _ => (String::new(), tokens.subtle),
    };
    let title = container(label(name, SANS_SEMIBOLD, SM, tokens.ink))
        .width(Length::Fill)
        .clip(true);
    let bottom = row![
        container(label(hint, SANS, TINY, tokens.muted))
            .width(Length::Fill)
            .clip(true),
        label(delta_text, MONO, TINY, delta_ink),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);
    let content = column![title, bottom].spacing(4);
    choice(
        tokens,
        content.into(),
        Padding::from([8, 10]),
        Message::Board(board),
        is_chosen,
    )
}

fn grouping_card<'a>(
    tokens: &'static Tokens,
    start: &Start,
    drawn: Option<&std::sync::Arc<crate::wizard::Drawn>>,
    total_caps: usize,
) -> Piece<'a> {
    let addon_kits = drawn.map_or(&[][..], |d| d.outlook.addon_kits.as_slice());
    let one_base_label = if total_caps > 0 {
        format!("One Base Kit ({total_caps})")
    } else {
        "One Base Kit".to_owned()
    };
    let split_label = if addon_kits.len() > 1 {
        let base_n = addon_kits[0].2;
        let rest_n = addon_kits.len() - 1;
        format!(
            "Base ({base_n}) + {rest_n} add-on{}",
            if rest_n == 1 { "" } else { "s" }
        )
    } else {
        "Base + add-on kits".to_owned()
    };
    let group_choices = [
        (
            one_base_label,
            start.grouping == KitGrouping::OneBaseKit,
            Some(Message::Grouping(KitGrouping::OneBaseKit)),
        ),
        (
            split_label,
            start.grouping == KitGrouping::BasePlusAddons,
            Some(Message::Grouping(KitGrouping::BasePlusAddons)),
        ),
    ];
    let group_toggle = owned_segments(tokens, &group_choices);
    let detail = if start.grouping == KitGrouping::BasePlusAddons && addon_kits.len() > 1 {
        addon_kits
            .iter()
            .map(|(_, name, n)| format!("{name} ({n})"))
            .collect::<Vec<_>>()
            .join(" + ")
    } else {
        "You can drag caps between kits or split them anytime later.".to_owned()
    };
    container(
        row![
            column![
                label(
                    if total_caps > 0 {
                        format!("How to organize these {total_caps} unique caps into kits")
                    } else {
                        "How to organize unique caps into kits".to_owned()
                    },
                    SANS_MEDIUM,
                    SM,
                    tokens.ink,
                ),
                text(detail).font(SANS).size(XS).color(tokens.muted),
            ]
            .spacing(2),
            space::horizontal(),
            group_toggle,
        ]
        .spacing(10)
        .align_y(alignment::Vertical::Center),
    )
    .padding([9, 12])
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(tokens.elevated.into()),
        border: line(tokens.divider, SMALL),
        ..container::Style::default()
    })
    .into()
}

fn owned_segments<'a>(
    tokens: &'static Tokens,
    choices: &[(String, bool, Option<Message>)],
) -> Piece<'a> {
    let items = choices.iter().map(|(name, is_on, press)| {
        let is_on = *is_on;
        let ink = if is_on { tokens.ink } else { tokens.muted };
        button(label(name.clone(), SANS_MEDIUM, XS, ink))
            .padding([4, 10])
            .on_press_maybe(press.clone())
            .style(move |_, status| {
                let ground = match status {
                    _ if is_on => Some(tokens.elevated),
                    button::Status::Hovered => Some(tokens.hover),
                    _ => None,
                };
                let edge = if is_on {
                    tokens.brand
                } else {
                    iced::Color::TRANSPARENT
                };
                button::Style {
                    background: ground.map(Into::into),
                    border: line(edge, 4.0),
                    ..button::Style::default()
                }
            })
            .into()
    });
    container(Row::with_children(items).spacing(2))
        .padding(2)
        .style(move |_| container::Style {
            background: Some(tokens.chrome.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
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
const KITS: [KitPreset; 8] = [
    KitPreset::Base,
    KitPreset::Hhkb,
    KitPreset::Numpad,
    KitPreset::Iso,
    KitPreset::Spacebars,
    KitPreset::Forty,
    KitPreset::Ergo,
    KitPreset::Extensions,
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

/// Compact ISO & International language picker in the New Keyset wizard.
fn iso_section<'a>(tokens: &'static Tokens, start: &Start) -> Piece<'a> {
    let status = if start.iso_locales.is_empty() {
        "Optional — adds a deduplicated ISO add-on kit + localized preview".to_owned()
    } else {
        format!(
            "{} locale{} selected",
            start.iso_locales.len(),
            if start.iso_locales.len() == 1 {
                ""
            } else {
                "s"
            }
        )
    };
    let pill = |text_label: String, is_on: bool, press: Message| -> Piece<'a> {
        button(label(
            text_label,
            SANS_MEDIUM,
            TINY,
            if is_on { tokens.brand } else { tokens.ink },
        ))
        .padding([4, 9])
        .on_press(press)
        .style(move |_, status| {
            let ground = if is_on {
                tokens.brand_soft
            } else if status == button::Status::Hovered {
                tokens.hover
            } else {
                tokens.elevated
            };
            button::Style {
                background: Some(ground.into()),
                border: line(if is_on { tokens.brand } else { tokens.divider }, 999.0),
                ..button::Style::default()
            }
        })
        .into()
    };
    let bundles: Vec<Piece<'a>> = IsoBundle::ALL
        .iter()
        .copied()
        .map(|bundle| {
            let is_on = bundle
                .locales()
                .iter()
                .all(|l| start.iso_locales.contains(l));
            pill(bundle.title().to_owned(), is_on, Message::IsoBundle(bundle))
        })
        .collect();
    let locales: Vec<Piece<'a>> = IsoLocale::ALL
        .iter()
        .copied()
        .filter(|&l| l != IsoLocale::Iso)
        .map(|locale| {
            let is_on = start.iso_locales.contains(&locale);
            pill(locale.code().to_owned(), is_on, Message::IsoLocale(locale))
        })
        .collect();
    column![
        titled(tokens, "ISO / Languages", status),
        Row::with_children(bundles)
            .spacing(5)
            .wrap()
            .vertical_spacing(4),
        Row::with_children(locales)
            .spacing(4)
            .wrap()
            .vertical_spacing(4),
    ]
    .spacing(6)
    .into()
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
    let latin_toggle = start.script.is_some().then(|| {
        let choices = [
            (
                "Beside".to_owned(),
                !start.script_only,
                Some(Message::ScriptOnly(false)),
            ),
            (
                "Replaced".to_owned(),
                start.script_only,
                Some(Message::ScriptOnly(true)),
            ),
        ];
        column![
            label("Latin", SANS_MEDIUM, XS, tokens.muted),
            owned_segments(tokens, &choices),
        ]
        .spacing(4)
    });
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
        latin_toggle,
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

fn wizard_summary(wizard: &Wizard) -> Option<StartSummary> {
    if wizard.start.is_empty() {
        return None;
    }
    active_drawn(wizard)
        .map(|d| d.outlook.summary())
        .or_else(|| wizard.start.summary().ok())
}

fn summary_text(wizard: &Wizard) -> String {
    let summary = wizard_summary(wizard);
    let schema_count = summary.as_ref().map_or(SCHEMA_FILES.len(), |s| s.schemas);
    let schemas = if wizard.has_schemas {
        format!(" + {}", count(schema_count, "schema"))
    } else {
        String::new()
    };
    if wizard.start.mode == StartMode::BoardFirst {
        let kit_count = summary.as_ref().map_or(0, |s| s.kits);
        let cap_count = summary.as_ref().map_or(0, |s| s.caps);
        let placements = summary.as_ref().map_or(0, |s| s.placements);
        let kits_part = if kit_count == 1 {
            "kits/base.json".to_owned()
        } else {
            count(kit_count, "kit")
        };
        format!(
            "Writes keyset.json + {kits_part}{schemas} ({cap_count} unique caps · {})",
            count(placements, "placement")
        )
    } else {
        let kit_count = summary.as_ref().map_or(wizard.start.kits.len(), |s| s.kits);
        let cap_count = summary
            .as_ref()
            .map_or_else(|| wizard.start.caps(), |s| s.caps);
        let placements = summary.as_ref().map_or(0, |s| s.placements);
        let kits_part = count(kit_count, "kit");
        if cap_count > 0 && placements > 0 {
            format!(
                "Writes keyset.json + {kits_part}{schemas} ({} · {})",
                count(cap_count, "cap"),
                count(placements, "placement")
            )
        } else if cap_count > 0 {
            format!(
                "Writes keyset.json + {kits_part}{schemas} ({})",
                count(cap_count, "cap")
            )
        } else {
            format!("Writes keyset.json + {kits_part}{schemas}")
        }
    }
}

/// What will be written, and how many keyboards the kits are for.
fn summary<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Piece<'a> {
    let words = summary_text(wizard);
    let reach = wizard.reach().map(|(reach, is_current)| {
        let tone = if is_current { Tone::Ok } else { Tone::Neutral };
        let share = match reach.percent() {
            0 => reach.fitting.to_string(),
            percent => format!("{percent}%"),
        };
        let words = format!(
            "Fits {share} of {} built-in boards",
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
        ExampleBoard::SixtyIso => "60%, ISO",
        ExampleBoard::SixtyIsoTsangan => "60%, ISO Tsangan 7u",
        ExampleBoard::SixtyTsangan => "60%, Tsangan 7u",
        ExampleBoard::SixtyWkl => "60%, Winkeyless",
        ExampleBoard::SixtyAnsiSplit => "60%, Split BS / RShift",
        ExampleBoard::SixtyAnsiArrows => "60%, Arrows",
        ExampleBoard::Sixty2uShift => "60%, 2u LShift & arrows",
        ExampleBoard::SixtySplitSpace => "60%, Split spacebars",
        ExampleBoard::SixtySplit7u => "60%, Split 7u (3u/1u/3u)",
        ExampleBoard::SixtyFiveAnsi => "65%, ANSI",
        ExampleBoard::SixtyFiveIso => "65%, ISO",
        ExampleBoard::SixtyFiveAnsiCompact => "65%, Compact ANSI",
        ExampleBoard::SixtyFiveTsangan => "65%, Tsangan 7u",
        ExampleBoard::SixtyFiveWkl => "65%, Winkeyless",
        ExampleBoard::SixtyFiveSplitBs => "65%, Split BS & stepped Caps",
        ExampleBoard::SixtyFiveXt => "65%, XT left column",
        ExampleBoard::SeventyFiveAnsi => "75%, ANSI",
        ExampleBoard::SeventyFiveIso => "75%, ISO",
        ExampleBoard::SeventyFiveCompact => "75%, Compact ANSI",
        ExampleBoard::SeventyFiveWkl => "75%, Winkeyless",
        ExampleBoard::TklAnsi => "Tenkeyless, ANSI",
        ExampleBoard::TklIso => "Tenkeyless, ISO",
        ExampleBoard::TklTsangan => "Tenkeyless, WKL / Tsangan 7u",
        ExampleBoard::TklWkl => "Tenkeyless, Winkeyless",
        ExampleBoard::TklF13Ansi => "Tenkeyless F13, ANSI",
        ExampleBoard::TklF13Wkl => "Tenkeyless F13, Winkeyless",
        ExampleBoard::TklF13Iso => "Tenkeyless F13, ISO",
        ExampleBoard::TklFrl => "Tenkeyless, F-rowless",
        ExampleBoard::Compact1800 => "1800 compact, ANSI",
        ExampleBoard::Compact1800Iso => "1800 compact, ISO",
        ExampleBoard::Compact1800Southpaw => "1800 compact, Southpaw",
        ExampleBoard::NinetySixAnsi => "96% compact, ANSI",
        ExampleBoard::FullAnsi => "Full size, ANSI",
        ExampleBoard::FullIso => "Full size, ISO",
        ExampleBoard::Numpad => "Numpad (17-key)",
        ExampleBoard::Ortho4x12 => "40%, straight 4 x 12",
        ExampleBoard::Ortho4x12Grid => "40%, grid 4 x 12",
        ExampleBoard::Ortho4x122x2u => "40%, straight 4 x 12 (2x 2u)",
        ExampleBoard::Ortho5x12 => "50%, straight 5 x 12",
        ExampleBoard::Ortho5x12Grid => "50%, grid 5 x 12",
        ExampleBoard::Ortho5x15 => "60%, straight 5 x 15",
        ExampleBoard::FortyStaggered => "40%, staggered",
        ExampleBoard::FortySplitSpace => "40%, split spacebars",
        ExampleBoard::Forty12uSplit => "40%, 12u split + arrows",
        ExampleBoard::Forty13u3u => "40%, 13u with 3u bar",
        ExampleBoard::FortyFive13uArrows => "45%, 13.75u arrows",
        ExampleBoard::ThirtyFive10uStaggered => "35%, 10u staggered",
        ExampleBoard::Alice => "Alice",
        ExampleBoard::AliceSplitBs => "Alice, split BS",
        ExampleBoard::AliceArrows => "Alice with arrows",
        ExampleBoard::Alice75 => "Alice 75% with F-row",
        ExampleBoard::AliceArrowsIso => "Alice with arrows, ISO",
        ExampleBoard::ErgoUnibody3x6 => "Ergo unibody, 3 x 6",
        ExampleBoard::ErgoUnibody4x6 => "Ergo unibody, 4 x 6",
        ExampleBoard::Split3x6 => "Split, 3 x 6",
        ExampleBoard::Split3x5 => "Split, 3 x 5",
        ExampleBoard::Split4x6 => "Split, 4 x 6",
        ExampleBoard::Split4x6Splay => "Split, 4 x 6 splayed",
        ExampleBoard::SplitThumb76 => "Split thumb, 76-key",
        ExampleBoard::SplitOrtho4x12 => "Split ortho, 4 x 12",
        ExampleBoard::Split60Staggered => "Split 60%, staggered",
        ExampleBoard::Split65Staggered => "Split 65%, staggered",
    }
}

/// Why there is no picture of what was chosen.
fn failed<'a>(tokens: &'static Tokens, wizard: &'a Wizard) -> Option<Piece<'a>> {
    let failed = match &wizard.failed {
        _ if wizard.start.is_empty() => Some(if wizard.start.mode == StartMode::BoardFirst {
            "Choose a keyboard to begin with."
        } else {
            "Choose a kit to begin with."
        }),
        Some(why) => Some(&**why),
        None => None,
    };
    failed.map(|why| note(why, tokens.warn, tokens.warn_soft))
}

/// The example boards that the kits cover, and the one that is chosen.
fn keyboards(wizard: &Wizard) -> (&[ExampleBoard], Option<ExampleBoard>) {
    active_drawn(wizard).map_or((&[], None), |drawn| {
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
    let first =
        (wizard.start.mode == StartMode::RawPresets).then(|| first_keyboard(tokens, wizard));
    row![first, none(Message::SheetSized), none(Message::BoardSized)].into()
}

fn picture<'a>(tokens: &'static Tokens, wizard: &'a Wizard, scale: f32) -> Piece<'a> {
    let drawn = active_drawn(wizard);
    let (keyboards, keyboard) = keyboards(wizard);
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

    if wizard.start.mode == StartMode::BoardFirst {
        return board_first_picture(tokens, wizard, sheet, board);
    }

    let words = match keyboard {
        Some(_) => "It has the right cap on every key.",
        None if keyboards.is_empty() => {
            "No example board takes just these caps. You can import a keyboard later."
        }
        None => "You can add or import one later.",
    };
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

fn board_first_picture<'a>(
    tokens: &'static Tokens,
    wizard: &'a Wizard,
    sheet: Piece<'a>,
    board: Piece<'a>,
) -> Piece<'a> {
    let drawn = active_drawn(wizard);
    let (keyboards, keyboard) = keyboards(wizard);
    let total_caps = drawn.map_or_else(|| wizard.start.caps(), |d| d.outlook.summary().caps);
    let deduped = drawn.map_or(0, |d| d.outlook.deduped_count);
    let addon_kits = drawn.map_or(&[][..], |d| d.outlook.addon_kits.as_slice());
    let base_caps = addon_kits.first().map_or(total_caps, |k| k.2);
    let delta_caps = total_caps.saturating_sub(base_caps);

    let sheet_head = row![
        label(
            format!("DEDUPLICATED KIT SHEET ({total_caps} CAPS)"),
            SANS_SEMIBOLD,
            XS,
            tokens.muted,
        ),
        space::horizontal(),
        badge_mono(tokens, Tone::Ok, "0 duplicate alphas"),
    ]
    .align_y(alignment::Vertical::Center);

    let stats = (total_caps > 0).then(|| dedup_stats_card(tokens, base_caps, delta_caps, deduped));

    let pills = keyboards.iter().map(|&b| {
        let (_, short_name, _) = wizard_board_info(b);
        let is_on = keyboard == Some(b);
        button(label(
            short_name,
            SANS_MEDIUM,
            TINY,
            if is_on { tokens.brand } else { tokens.muted },
        ))
        .padding([3, 8])
        .on_press(Message::Keyboard(Some(b)))
        .style(move |_, status| {
            let ground = if is_on {
                tokens.brand_soft
            } else if status == button::Status::Hovered {
                tokens.hover
            } else {
                tokens.elevated
            };
            button::Style {
                background: Some(ground.into()),
                border: line(if is_on { tokens.brand } else { tokens.divider }, 999.0),
                ..button::Style::default()
            }
        })
        .into()
    });
    let board_head = column![
        label(
            "PREVIEW ON SELECTED BOARDS",
            SANS_SEMIBOLD,
            XS,
            tokens.muted
        ),
        Row::with_children(pills)
            .spacing(4)
            .wrap()
            .vertical_spacing(4),
    ]
    .spacing(5);

    let content = column![
        sheet_head,
        sheet,
        chips(tokens, wizard),
        stats,
        failed(tokens, wizard),
        board_head,
        board,
    ];
    container(content.spacing(8))
        .padding(Padding::from([16, 20]))
        .into()
}

fn dedup_stats_card<'a>(
    tokens: &'static Tokens,
    base_caps: usize,
    delta_caps: usize,
    deduped: usize,
) -> Piece<'a> {
    let line_row = |left: String, right: String, ink: iced::Color| {
        row![
            label(left, SANS, XS, tokens.muted),
            space::horizontal(),
            label(right, MONO, XS, ink),
        ]
        .align_y(alignment::Vertical::Center)
    };
    let mut rows = column![line_row(
        "Shared core".to_owned(),
        format!("{base_caps} caps"),
        tokens.ink
    )]
    .spacing(4);
    if delta_caps > 0 {
        rows = rows.push(line_row(
            "Unique delta caps".to_owned(),
            format!("+{delta_caps} unique caps"),
            tokens.ok,
        ));
    }
    if deduped > 0 {
        rows = rows.push(line_row(
            "Redundant alphas/mods avoided".to_owned(),
            format!("-{deduped} caps saved"),
            tokens.subtle,
        ));
    }
    container(rows)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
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
    let backdrop = active_drawn(wizard).map_or(tokens.canvas, |drawn| {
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
    let Some(drawn) = active_drawn(wizard) else {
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use fusio_core::kit::iso::{IsoBundle, IsoLocale};
    use fusio_studio::scaffold::{KitGrouping, Start, StartMode};

    use super::*;
    use crate::wizard::{Message as WizardMessage, Wizard};

    #[test]
    fn summary_text_matches_iso_counts_and_four_schemas() {
        let mut wizard = Wizard::new(Start::board_first(), Path::new("."));
        assert!(wizard.has_schemas);
        let base_text = summary_text(&wizard);
        assert!(
            base_text.contains("+ 4 schemas"),
            "expected 4 schemas in board-first summary: {base_text}"
        );
        assert!(
            base_text.contains("1 placement"),
            "expected 1 placement for ANSI TKL only: {base_text}"
        );

        // Selecting German ISO adds an ISO placement and increases unique cap count.
        wizard.change(WizardMessage::IsoLocale(IsoLocale::De));
        let expected = wizard.start.summary().unwrap();
        assert_eq!(expected.schemas, 4);
        assert_eq!(expected.placements, 2);
        let iso_one_base = summary_text(&wizard);
        assert!(
            iso_one_base.contains("kits/base.json + 4 schemas"),
            "unexpected OneBaseKit ISO summary: {iso_one_base}"
        );
        assert!(
            iso_one_base.contains(&format!("{} unique caps", expected.caps)),
            "expected ISO-inclusive cap count {} in {iso_one_base}",
            expected.caps
        );
        assert!(
            iso_one_base.contains("2 placements"),
            "expected auto-added ISO placement in {iso_one_base}"
        );

        // Switching to Base + add-ons splits out the ISO add-on kit (2 kits total).
        wizard.change(WizardMessage::Grouping(KitGrouping::BasePlusAddons));
        let iso_split = summary_text(&wizard);
        assert!(
            iso_split.contains("2 kits + 4 schemas"),
            "expected 2 kits in split summary: {iso_split}"
        );

        // Raw presets mode also reports ISO add-on kit count, ISO-inclusive caps, and 4 schemas.
        wizard.change(WizardMessage::Mode(StartMode::RawPresets));
        let raw_expected = wizard.start.summary().unwrap();
        let raw_text = summary_text(&wizard);
        assert!(
            raw_text.contains(&format!("{} kits + 4 schemas", raw_expected.kits)),
            "expected ISO-inclusive kit count {} and 4 schemas in raw summary: {raw_text}",
            raw_expected.kits
        );
        assert!(
            raw_text.contains(&format!("{} caps", raw_expected.caps)),
            "expected ISO-inclusive cap count {} in raw summary: {raw_text}",
            raw_expected.caps
        );
        assert!(!raw_text.contains("3 schemas"));

        // Turning schemas off omits schema text cleanly.
        wizard.change(WizardMessage::Schemas(false));
        assert!(!summary_text(&wizard).contains("schema"));
    }

    #[test]
    fn iso_bundle_highlight_uses_subset_semantics() {
        let mut wizard = Wizard::new(Start::board_first(), Path::new("."));
        wizard.change(WizardMessage::IsoBundle(IsoBundle::Nordeuk));
        wizard.change(WizardMessage::IsoLocale(IsoLocale::Fr));

        let is_highlighted = |w: &Wizard, bundle: IsoBundle| {
            bundle
                .locales()
                .iter()
                .all(|l| w.start.iso_locales.contains(l))
        };
        assert!(
            is_highlighted(&wizard, IsoBundle::Nordeuk),
            "NorDeUK must remain highlighted when FR is also selected"
        );
        assert!(!is_highlighted(&wizard, IsoBundle::Euro));

        // Toggling NorDeUK off removes only its members and preserves FR.
        wizard.change(WizardMessage::IsoBundle(IsoBundle::Nordeuk));
        assert!(!is_highlighted(&wizard, IsoBundle::Nordeuk));
        assert!(wizard.start.iso_locales.contains(&IsoLocale::Fr));
    }
}
