//! The first screen: the projects that were open, new ones, and what Studio works with.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use fusio_core::profile::ProfileId;
use fusio_studio::config::ThemeMode;
use fusio_studio::scaffold::Scaffold;
use iced::widget::{
    Column, Row, button, column, container, image, opaque, responsive, row, scrollable, space,
    stack, text, text_input,
};
use iced::{Color, ContentFit, Element, Length, Shadow, Vector, alignment};

use super::project::count;
use crate::components::{
    Tone, badge, badge_mono, card, ghost, hairline, input_style, label, list_row, note, primary,
    secondary, section_header, thin_scrollbar, wide_primary, wide_secondary,
};
use crate::hub::{Card, New, ago};
use crate::icons::{self, colour};
use crate::shell::{Message, Shell};
use crate::theme::{
    BASE, FULL, MD, MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, Tokens,
    XL, XS, line,
};

pub fn view(shell: &Shell) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let edge = container(space().width(1).height(Length::Fill)).style(|_| tokens.divider.into());
    let page = row![side(shell), edge, projects(shell)];
    let page = container(page).style(|_| tokens.chrome.into());
    let new = shell.hub.new.as_ref().map(|new| new_project(shell, new));
    stack![page, new].into()
}

// ---------------------------------------------------------------------------------- the side

fn side(shell: &Shell) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let logo = row![
        icons::logo(tokens),
        space::horizontal(),
        badge_mono(
            tokens,
            Tone::Neutral,
            concat!("v", env!("CARGO_PKG_VERSION"))
        ),
    ];
    let planned = |name, hint| {
        let copy = column![
            label(name, SANS_MEDIUM, BASE, tokens.muted),
            label(hint, SANS, XS, tokens.subtle),
        ];
        let line = row![
            copy.spacing(2),
            space::horizontal(),
            badge_mono(tokens, Tone::Warn, "PLANNED")
        ];
        container(line.align_y(alignment::Vertical::Center)).padding([8, 12])
    };
    let documentation = row![
        label("Fusio Documentation", SANS, BASE, tokens.muted),
        space::horizontal(),
        label("fusio.raz.wtf", MONO, XS, tokens.subtle),
    ];
    let content = column![
        logo.align_y(alignment::Vertical::Center),
        column![
            wide_primary(tokens, "New Keyset Project", Message::New(Scaffold::Tkl)),
            wide_secondary(tokens, "Open Project Folder…", Message::Browse),
        ]
        .spacing(8),
        column![
            section_header(tokens, "Import & Extend", None),
            planned("Import KLE / KLE-NG", "Convert kit or layout JSON"),
            planned("Import QMK Keyboard", "Search all of QMK's boards"),
            planned(
                "Load Open Board Manifest",
                "External case .glb + board.json"
            ),
        ]
        .spacing(4),
        column![
            section_header(tokens, "Resources", None),
            list_row(
                tokens,
                documentation,
                [8, 12],
                false,
                Message::Documentation
            ),
            list_row(
                tokens,
                label("Settings", SANS, BASE, tokens.muted),
                [8, 12],
                false,
                Message::Settings(true),
            ),
        ]
        .spacing(4),
        space::vertical(),
        toolchain(shell),
    ];
    container(content.spacing(20))
        .padding([20, 18])
        .width(288)
        .height(Length::Fill)
        .style(|_| tokens.surface.into())
        .into()
}

fn toolchain(shell: &Shell) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let tools = &shell.hub.tools;
    let line_of = |name, value: String, ink| {
        row![
            label(name, MONO, XS, tokens.muted),
            space::horizontal(),
            container(label(value, MONO, XS, ink)).clip(true),
        ]
        .spacing(8)
    };
    let (blender, ink) = match &tools.blender {
        None => ("Looking…".to_owned(), tokens.subtle),
        Some(Ok(version)) => (version.clone(), tokens.ink),
        Some(Err(why)) => (why.clone(), tokens.warn),
    };
    let qmk = match tools.qmk {
        None => "Looking…",
        Some(true) => "Fetched",
        Some(false) => "Not fetched yet",
    };
    let state = match &tools.blender {
        Some(Ok(_)) => badge(tokens, Tone::Ok, "Ready"),
        Some(Err(_)) => badge(tokens, Tone::Warn, "No Blender"),
        None => badge_mono(tokens, Tone::Neutral, "…"),
    };
    let title = row![
        label("LOCAL TOOLCHAIN", SANS_SEMIBOLD, XS, tokens.muted),
        space::horizontal(),
        state,
    ];
    let content = column![
        title.align_y(alignment::Vertical::Center),
        line_of("Blender", blender, ink),
        line_of("QMK Snapshot", qmk.to_owned(), tokens.ink),
        line_of("Format", "Git-native JSON".to_owned(), tokens.brand),
    ];
    container(content.spacing(8))
        .padding(12)
        .style(|_| card(tokens.chrome, tokens.divider))
        .into()
}

// ------------------------------------------------------------------------------ the projects

/// The projects, for a window of any width: on many desktops, it is half of the screen.
fn projects(shell: &Shell) -> Element<'_, Message> {
    responsive(move |size| projects_in(shell, size.width)).into()
}

fn projects_in(shell: &Shell, width: f32) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let is_narrow = width < 800.0;
    let refused = shell.hub.refused.as_ref();
    let refused = refused.filter(|_| shell.hub.new.is_none());
    let refused = refused.map(|why| note(why, tokens.error, tokens.error_soft));
    let count_shown = shell.hub.shown(&shell.config).count();
    let list = container(cards(
        shell,
        if is_narrow {
            1
        } else {
            ((width / 500.0) as usize).min(3)
        },
    ));
    let scaffolds = Scaffold::ALL.map(|scaffold| scaffold_card(tokens, scaffold));
    let scaffolds: Element<_> = if is_narrow {
        let [a, b, c, d] = scaffolds;
        column![row![a, b].spacing(12), row![c, d].spacing(12)]
            .spacing(12)
            .into()
    } else {
        Row::with_children(scaffolds).spacing(12).into()
    };
    let content = column![
        head(shell, is_narrow),
        refused,
        column![
            section_header(tokens, "Recent Keysets", Some(count_shown)),
            list.height(Length::Fill)
        ]
        .spacing(8)
        .height(Length::Fill),
        column![
            section_header(tokens, "Start from a verified scaffold", None),
            scaffolds,
        ]
        .spacing(8),
    ];
    container(content.spacing(20))
        .padding(if is_narrow { [20, 20] } else { [32, 40] })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn head(shell: &Shell, is_narrow: bool) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let words = "Every project is a plain folder of JSON + SVG files. Edit it here, in Git, or with an AI agent.";
    let intro = column![
        label("Keyset Projects", SANS_SEMIBOLD, XL, tokens.ink),
        text(words).font(SANS).size(BASE).color(tokens.muted),
    ];
    let filter = text_input("Filter keysets, profiles, folders…", &shell.hub.filter)
        .on_input(Message::Filter)
        .font(SANS)
        .size(BASE)
        .padding([6, 9])
        .style(move |_, status| input_style(tokens, status, true));
    let (name, other) = if tokens.is_dark() {
        ("Light", ThemeMode::Light)
    } else {
        ("Dark", ThemeMode::Dark)
    };
    let theme = ghost(tokens, name, Some(Message::Theme(other)));
    let intro = intro.spacing(6).width(Length::Fill);
    if is_narrow {
        let tools = row![filter.width(Length::Fill), theme].spacing(12);
        return column![intro, tools.align_y(alignment::Vertical::Center)]
            .spacing(12)
            .into();
    }
    let head = row![intro, filter.width(240), theme].spacing(12);
    head.align_y(alignment::Vertical::Center).into()
}

/// The projects that were open, so many beside each other.
fn cards(shell: &Shell, columns: usize) -> Element<'_, Message> {
    let tokens = shell.tokens;
    let shown: Vec<_> = shell.hub.shown(&shell.config).collect();
    if shown.is_empty() {
        let words = if shell.config.recent.is_empty() {
            "Nothing here yet. Open a project's folder, drop one on this window, or start from a scaffold below."
        } else {
            "No project has that in its name, profile or folder."
        };
        let words = text(words).font(SANS).size(BASE).color(tokens.subtle);
        return container(words).padding([24, 0]).into();
    }
    let rows = shown.chunks(columns.max(1)).map(|few| {
        let cards = few
            .iter()
            .map(|(folder, card)| project_card(tokens, folder, *card));
        let blanks = (few.len()..columns).map(|_| space::horizontal().into());
        Row::with_children(cards.chain(blanks)).spacing(16).into()
    });
    let rows = Column::with_children(rows)
        .spacing(16)
        .padding(iced::padding::right(10));
    let rows = scrollable(rows).width(Length::Fill).height(Length::Fill);
    thin_scrollbar(tokens, rows)
}

/// How high the picture of a project is.
const PICTURE: f32 = 170.0;

fn project_card<'a>(
    tokens: &'static Tokens,
    folder: &Path,
    card: Option<&'a Option<Arc<Card>>>,
) -> Element<'a, Message> {
    let blank = |words: &'a str, ink| {
        let words = label(words, SANS, SM, ink);
        container(words)
            .center_x(Length::Fill)
            .center_y(PICTURE)
            .into()
    };
    let (picture, title, about): (Element<_>, _, Element<_>) = match card {
        None => (blank("Looking…", tokens.subtle), "", space().into()),
        Some(None) => {
            let forget = ghost(
                tokens,
                "Forget it",
                Some(Message::Forget(folder.to_owned())),
            );
            (
                blank("There is no project any more", tokens.warn),
                "",
                forget,
            )
        }
        Some(Some(card)) => {
            let picture = card.picture.as_ref().map_or_else(
                || blank("It cannot be drawn", tokens.subtle),
                |picture| {
                    let picture = image(picture.clone()).content_fit(ContentFit::Cover);
                    picture.width(Length::Fill).height(PICTURE).into()
                },
            );
            let picture = stack![picture, container(card_badges(tokens, card)).padding(10)];
            (picture.into(), &*card.name, card_facts(tokens, card))
        }
    };
    let path = folder.display().to_string();
    let path = container(label(path, MONO, MONO_SMALL, tokens.subtle));
    let title = container(label(title, SANS_SEMIBOLD, MD, tokens.ink));
    let words = column![
        title.width(Length::Fill).clip(true),
        about,
        path.width(Length::Fill).clip(true),
    ];
    let content = column![picture, container(words.spacing(6)).padding([10, 14])];
    let is_there = !matches!(card, Some(None));
    button(content)
        .padding(1)
        .clip(true)
        .width(Length::Fill)
        .on_press_maybe(is_there.then(|| Message::Open(folder.to_owned())))
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: Some(tokens.elevated.into()),
                border: line(
                    if hovered {
                        tokens.brand
                    } else {
                        tokens.divider
                    },
                    MEDIUM,
                ),
                ..button::Style::default()
            }
        })
        .into()
}

/// A project's profile, and whether something is wrong with it. On a picture of any colour, they need
/// a ground of their own.
fn card_badges<'a>(tokens: &'static Tokens, card: &Card) -> Element<'a, Message> {
    let profile = match card.profile {
        ProfileId::Cherry => "Cherry",
        ProfileId::Sa => "SA",
    };
    let state = match card.errors {
        0 => badge(tokens, Tone::Ok, "No issues"),
        errors => badge(tokens, Tone::Error, count(errors, "issue")),
    };
    container(row![badge_mono(tokens, Tone::Brand, profile), state].spacing(6))
        .padding(3)
        .style(|_| container::Style {
            background: Some(tokens.chrome.scale_alpha(0.85).into()),
            border: line(Color::TRANSPARENT, FULL),
            ..container::Style::default()
        })
        .into()
}

/// Its first colours, how much it has, and when it was changed.
fn card_facts<'a>(tokens: &'static Tokens, card: &Card) -> Element<'a, Message> {
    let chips = card.colours.iter().map(|hex| {
        let fill = colour(*hex);
        let chip = container(space().width(13).height(13));
        chip.style(move |_| container::Style {
            background: Some(fill.into()),
            border: line(tokens.border, 3.0),
            ..container::Style::default()
        })
        .into()
    });
    let counts = format!("{} · {}", count(card.kits, "kit"), count(card.caps, "cap"));
    let changed = card.changed.map(|time| ago(time, SystemTime::now()));
    row![
        Row::with_children(chips).spacing(5),
        label(counts, MONO, XS, tokens.muted),
        space::horizontal(),
        label(changed.unwrap_or_default(), MONO, MONO_SMALL, tokens.subtle),
    ]
    .spacing(10)
    .align_y(alignment::Vertical::Center)
    .into()
}

fn about(scaffold: Scaffold) -> (&'static str, &'static str) {
    match scaffold {
        Scaffold::Tkl => ("TKL Base + Numpad", "Cherry"),
        Scaffold::Sa => ("SA Spherical Classic", "SA · R3 bottom"),
        Scaffold::Alice => ("TKL + Alice + Tsangan", "Cherry"),
        Scaffold::Forty => ("Ortho + Split 40%", "Cherry"),
    }
}

fn scaffold_card<'a>(tokens: &'static Tokens, scaffold: Scaffold) -> Element<'a, Message> {
    let (name, hint) = about(scaffold);
    let hint = format!("{hint} · {} caps", scaffold.caps());
    let copy = column![
        label(name, SANS_MEDIUM, BASE, tokens.ink),
        label(hint, MONO, XS, tokens.subtle),
    ];
    let copy = container(copy.spacing(4)).width(Length::Fill).clip(true);
    let content = row![copy, label("+", MONO, BASE, tokens.brand)];
    button(content.align_y(alignment::Vertical::Center))
        .padding([12, 14])
        .width(Length::Fill)
        .on_press(Message::New(scaffold))
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: Some(
                    if hovered {
                        tokens.hover
                    } else {
                        tokens.surface
                    }
                    .into(),
                ),
                border: line(tokens.divider, MEDIUM),
                ..button::Style::default()
            }
        })
        .into()
}

// ------------------------------------------------------------------------------- a new project

fn new_project<'a>(shell: &'a Shell, new: &'a New) -> Element<'a, Message> {
    let tokens = shell.tokens;
    let named = |name: &'static str, field: Element<'a, Message>| {
        column![label(name, SANS_MEDIUM, XS, tokens.muted), field].spacing(4)
    };
    let input = |value: &str, message: fn(String) -> Message| {
        text_input("", value)
            .on_input(message)
            .on_submit(Message::Create)
            .font(SANS)
            .size(BASE)
            .padding([6, 9])
            .style(move |_, status| input_style(tokens, status, true))
    };
    let choices = Scaffold::ALL.map(|scaffold| {
        let (name, hint) = about(scaffold);
        let copy = column![
            label(name, SANS_MEDIUM, SM, tokens.ink),
            label(
                format!("{hint} · {} caps", scaffold.caps()),
                MONO,
                MONO_SMALL,
                tokens.subtle
            ),
        ];
        let is_chosen = scaffold == new.scaffold;
        button(copy.spacing(3))
            .padding([8, 10])
            .width(Length::Fill)
            .on_press(Message::New(scaffold))
            .style(move |_, _| button::Style {
                background: Some(
                    if is_chosen {
                        tokens.hover
                    } else {
                        tokens.elevated
                    }
                    .into(),
                ),
                border: line(
                    if is_chosen {
                        tokens.brand
                    } else {
                        tokens.divider
                    },
                    SMALL,
                ),
                ..button::Style::default()
            })
            .into()
    });
    let [a, b, c, d]: [Element<_>; 4] = choices;
    let refused = shell.hub.refused.as_ref();
    let refused = refused.map(|why| note(why, tokens.error, tokens.error_soft));
    let content = column![
        named("Name", input(&new.name, Message::NewName).into()),
        named(
            "Folder that it goes into",
            row![
                input(&new.parent, Message::NewParent),
                secondary(tokens, "Browse…", Message::BrowseParent),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center)
            .into(),
        ),
        named(
            "Start with",
            column![row![a, b].spacing(8), row![c, d].spacing(8)]
                .spacing(8)
                .into()
        ),
        refused,
    ];
    let footer = row![
        space::horizontal(),
        ghost(tokens, "Cancel", Some(Message::CloseNew)),
        primary(tokens, "Create", "", Some(Message::Create)),
    ];
    modal(
        tokens,
        "New Keyset Project",
        content.spacing(14).into(),
        footer.spacing(8).into(),
        Message::CloseNew,
    )
}

/// Something that has to be done or closed before anything else.
pub fn modal<'a>(
    tokens: &'static Tokens,
    title: &'a str,
    content: Element<'a, Message>,
    footer: Element<'a, Message>,
    close: Message,
) -> Element<'a, Message> {
    let title = container(label(title, SANS_SEMIBOLD, MD, tokens.ink)).padding([14, 18]);
    let panel = column![
        title,
        hairline(tokens),
        container(content).padding(18),
        hairline(tokens),
        container(footer).padding([12, 18]),
    ];
    let panel = container(panel).width(560).style(|_| container::Style {
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.5),
            offset: Vector::new(0.0, 14.0),
            blur_radius: 40.0,
        },
        ..card(tokens.surface, tokens.border)
    });
    let shade = button(space().width(Length::Fill).height(Length::Fill))
        .padding(0)
        .on_press(close)
        .style(|_, _| button::Style {
            background: Some(Color::BLACK.scale_alpha(0.45).into()),
            ..button::Style::default()
        });
    let panel = container(opaque(panel)).center(Length::Fill);
    opaque(stack![shade, panel])
}
