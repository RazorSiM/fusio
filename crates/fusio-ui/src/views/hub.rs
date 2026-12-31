//! The first screen: the projects that were open, new ones, and what Studio works with.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use fusio_core::profile::ProfileId;
use fusio_studio::config::ThemeMode;
use fusio_studio::scaffold::Scaffold;
use iced::widget::{
    Column, Row, button, column, container, image, responsive, row, scrollable, space, stack, text,
    text_input,
};
use iced::{Color, ContentFit, Element, Length, alignment};

use super::project::count;
use super::wizard;
use crate::components::{
    Tone, badge, badge_mono, card as card_style, dialog, dialog_head, ghost, input_style, label,
    list_row, note, primary, room, secondary, section_header, thin_scrollbar, toggle_row,
    wide_primary, wide_secondary,
};
use crate::hub::{Card, HubImport, HubImportMsg, ImportDest, ago};
use crate::icons::{self, colour};
use crate::import::Source;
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
    let new = shell.hub.new.as_ref();
    let new = new.map(|wizard| wizard::view(shell.tokens, wizard, shell.scale()));
    let import = shell
        .hub
        .import
        .as_ref()
        .map(|imp| hub_import_modal(shell, imp));
    stack![page, new, import].into()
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
            section_header(tokens, "Import", None),
            import_into(shell, "Import KLE / KLE-NG", Source::Kle),
            import_into(shell, "Import QMK Keyboard", Source::Qmk),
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
    ];
    // In a low window, this scrolls and the toolchain stays.
    let content = container(content.spacing(20)).padding([20, 18]);
    let content = thin_scrollbar(tokens, scrollable(content).height(Length::Fill));
    let tools = container(toolchain(shell)).padding(iced::padding::all(18).top(8).bottom(20));
    container(column![content, tools])
        .width(288)
        .height(Length::Fill)
        .style(|_| tokens.surface.into())
        .into()
}

/// Start an import from the first screen: always enabled and asks where it goes first.
fn import_into<'a>(shell: &'a Shell, name: &'a str, source: Source) -> Element<'a, Message> {
    let tokens = shell.tokens;
    let hint = match source {
        Source::Kle => "New keyset or existing project",
        Source::Qmk => "Add QMK board to new or existing set",
    };
    let copy = column![
        label(name, SANS_MEDIUM, BASE, tokens.ink),
        container(label(hint, SANS, XS, tokens.subtle)).clip(true),
    ]
    .spacing(2);
    list_row(tokens, copy, [8, 12], false, Message::ImportInto(source))
}

fn import_dest_radio<'a>(
    tokens: &'static Tokens,
    selected: bool,
    heading: String,
    detail: String,
    dest: ImportDest,
) -> Element<'a, Message> {
    let mark = if selected { "●" } else { "○" };
    let mark_ink = if selected {
        tokens.brand
    } else {
        tokens.subtle
    };
    let top = row![
        label(mark, SANS_SEMIBOLD, SM, mark_ink),
        label(heading, SANS_SEMIBOLD, SM, tokens.ink),
    ]
    .spacing(7)
    .align_y(alignment::Vertical::Center);
    let copy = column![top, text(detail).font(SANS).size(XS).color(tokens.muted)].spacing(3);
    button(copy)
        .width(Length::Fill)
        .padding([10, 12])
        .on_press(Message::InHubImport(HubImportMsg::SetDest(dest)))
        .style(move |_, status| {
            let hot = status == button::Status::Hovered;
            let ground = if selected {
                tokens.brand_soft
            } else if hot {
                tokens.hover
            } else {
                tokens.elevated
            };
            button::Style {
                background: Some(ground.into()),
                border: line(
                    if selected {
                        tokens.brand
                    } else {
                        tokens.divider
                    },
                    SMALL,
                ),
                text_color: tokens.ink,
                ..button::Style::default()
            }
        })
        .into()
}

fn hub_import_dest_col<'a>(shell: &'a Shell, imp: &'a HubImport) -> Element<'a, Message> {
    let tokens = shell.tokens;
    let is_new = imp.dest == ImportDest::NewKeyset;
    let mut dest_rows: Vec<Element<'a, Message>> = vec![import_dest_radio(
        tokens,
        is_new,
        "A new keyset".to_owned(),
        format!(
            "Creates a clean new keyset folder named \"{}\".",
            imp.new_name.trim()
        ),
        ImportDest::NewKeyset,
    )];
    if is_new {
        let name_input = text_input("Keyset name", &imp.new_name)
            .on_input(|s| Message::InHubImport(HubImportMsg::NewName(s)))
            .font(SANS)
            .size(BASE)
            .padding([6, 9])
            .style(move |_, status| input_style(tokens, status, !imp.new_name.trim().is_empty()));
        dest_rows.push(
            container(name_input)
                .padding(iced::padding::left(20))
                .into(),
        );
    }
    for recent in shell.config.recent.iter().take(4) {
        let Some(Some(card)) = shell.hub.cards.get(&recent.folder) else {
            continue;
        };
        let issues = card.errors + card.missing;
        let issue_text = if issues == 0 {
            "no issues".to_owned()
        } else {
            count(issues, "issue")
        };
        let detail = format!("{} · {issue_text}", count(card.kits, "kit"));
        let selected = imp.dest == ImportDest::Existing(recent.folder.clone());
        dest_rows.push(import_dest_radio(
            tokens,
            selected,
            card.name.clone(),
            detail,
            ImportDest::Existing(recent.folder.clone()),
        ));
    }
    if let ImportDest::Existing(folder) = &imp.dest
        && !shell
            .config
            .recent
            .iter()
            .take(4)
            .any(|r| &r.folder == folder)
    {
        dest_rows.push(import_dest_radio(
            tokens,
            true,
            folder
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            folder.display().to_string(),
            ImportDest::Existing(folder.clone()),
        ));
    }
    let another = ghost(
        tokens,
        "Another Folder…",
        Some(Message::InHubImport(HubImportMsg::BrowseFolder)),
    );
    column![
        section_header(tokens, "Where It Goes", None),
        Column::with_children(dest_rows).spacing(8),
        container(another).center_x(Length::Fill),
    ]
    .spacing(10)
    .width(Length::Fill)
    .into()
}

fn hub_import_take_col<'a>(tokens: &'static Tokens, imp: &'a HubImport) -> Element<'a, Message> {
    match imp.source {
        Source::Kle => {
            let file_btn = secondary(
                tokens,
                if imp.kle_file.is_some() {
                    "Another File…"
                } else {
                    "Choose KLE File…"
                },
                Message::InHubImport(HubImportMsg::BrowseKleFile),
            );
            let file_note = imp.kle_file.as_ref().map_or_else(
                || "Optional now — you can also paste raw KLE JSON in the next step.".to_owned(),
                |p| format!("Selected: {}", p.display()),
            );
            column![
                section_header(tokens, "What to Take", None),
                toggle_row(
                    tokens,
                    "Its caps, as a kit",
                    "Imports keys, colours, and styles as a kit",
                    imp.take_kit,
                    Message::InHubImport(HubImportMsg::ToggleKit),
                ),
                toggle_row(
                    tokens,
                    "Its seats, as a keyboard",
                    "Imports the board layout for coverage & renders",
                    imp.take_layout,
                    Message::InHubImport(HubImportMsg::ToggleLayout),
                ),
                file_btn,
                text(file_note).font(SANS).size(XS).color(tokens.subtle),
            ]
            .spacing(10)
            .width(Length::Fill)
            .into()
        }
        Source::Qmk => column![
            section_header(tokens, "What to Take", None),
            text(
                "Browse 3,000+ QMK keyboards, preview your caps on any layout variant, and \
                 import it as a keyboard in one undoable step."
            )
            .font(SANS)
            .size(SM)
            .color(tokens.muted),
        ]
        .spacing(10)
        .width(Length::Fill)
        .into(),
    }
}

/// First-screen import target picker modal (`A new keyset` default, recent projects, or folder).
fn hub_import_modal<'a>(shell: &'a Shell, imp: &'a HubImport) -> Element<'a, Message> {
    responsive(move |window| {
        let tokens = shell.tokens;
        let room = room(window, 780.0);
        let (title, subtitle, tag) = match imp.source {
            Source::Kle => (
                "Import KLE / KLE-NG",
                "Choose where the imported kit and/or keyboard should go.",
                "KLE",
            ),
            Source::Qmk => (
                "Import QMK Keyboard",
                "Choose whether to start a new keyset or add the board to an existing one.",
                "QMK",
            ),
        };
        let refused = imp
            .refused
            .as_ref()
            .map(|why| note(why, tokens.error, tokens.error_soft));
        let body = column![
            refused,
            row![
                hub_import_dest_col(shell, imp),
                hub_import_take_col(tokens, imp)
            ]
            .spacing(22),
        ]
        .spacing(12);
        let can_confirm = match imp.dest {
            ImportDest::NewKeyset => !imp.new_name.trim().is_empty(),
            ImportDest::Existing(_) => true,
        } && (imp.source == Source::Qmk || imp.kle_target().is_some());
        let cta = match &imp.dest {
            ImportDest::NewKeyset => "Import as a New Keyset".to_owned(),
            ImportDest::Existing(folder) => {
                let name = shell
                    .hub
                    .cards
                    .get(folder)
                    .and_then(|c| c.as_ref())
                    .map_or_else(
                        || {
                            folder
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned()
                        },
                        |c| c.name.clone(),
                    );
                format!("Continue in {name}")
            }
        };
        let head = dialog_head(
            tokens,
            title,
            subtitle,
            badge_mono(tokens, Tone::Brand, tag),
        );
        let footer = row![
            space::horizontal(),
            ghost(
                tokens,
                "Cancel",
                Some(Message::InHubImport(HubImportMsg::Cancel))
            ),
            primary(
                tokens,
                cta,
                "",
                can_confirm.then_some(Message::InHubImport(HubImportMsg::Confirm))
            ),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center);
        let body = container(thin_scrollbar(
            tokens,
            scrollable(container(body).padding(20)),
        ))
        .max_height(room.height);
        dialog(
            tokens,
            room.width,
            head,
            body.into(),
            footer.into(),
            Message::InHubImport(HubImportMsg::Cancel),
        )
    })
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
    let missing_blender = matches!(tools.blender, Some(Err(_)));
    let hint = missing_blender.then(|| {
        label(
            "Click to configure Blender in Settings →",
            SANS_MEDIUM,
            XS,
            tokens.brand,
        )
    });
    let content = column![
        title.align_y(alignment::Vertical::Center),
        line_of("Blender", blender, ink),
        line_of("QMK Snapshot", qmk.to_owned(), tokens.ink),
        line_of("Format", "Git-native JSON".to_owned(), tokens.brand),
        hint,
    ];
    button(content.spacing(8))
        .padding(12)
        .width(Length::Fill)
        .on_press(Message::Settings(true))
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: Some(if hovered { tokens.hover } else { tokens.chrome }.into()),
                border: line(
                    if hovered {
                        tokens.brand_line
                    } else {
                        tokens.divider
                    },
                    MEDIUM,
                ),
                text_color: tokens.ink,
                ..button::Style::default()
            }
        })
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
    let refused = [&shell.hub.refused, &shell.unsaved].into_iter().flatten();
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
        Column::with_children(refused).spacing(8),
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
    let clear = (!shell.hub.filter.is_empty())
        .then(|| ghost(tokens, "×", Some(Message::Filter(String::new()))));
    let filter_box = row![filter.width(Length::Fill), clear]
        .spacing(4)
        .align_y(alignment::Vertical::Center);
    let (name, other) = if tokens.is_dark() {
        ("Light", ThemeMode::Light)
    } else {
        ("Dark", ThemeMode::Dark)
    };
    let theme = ghost(tokens, name, Some(Message::Theme(other)));
    let intro = intro.spacing(6).width(Length::Fill);
    if is_narrow {
        let tools = row![filter_box.width(Length::Fill), theme].spacing(12);
        return column![intro, tools.align_y(alignment::Vertical::Center)]
            .spacing(12)
            .into();
    }
    let head = row![intro, filter_box.width(260), theme].spacing(12);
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
    let path_label = container(label(path, MONO, MONO_SMALL, tokens.subtle))
        .width(Length::Fill)
        .clip(true);
    let title = container(label(title, SANS_SEMIBOLD, MD, tokens.ink));
    let words = column![title.width(Length::Fill).clip(true), about];
    let upper = column![picture, container(words.spacing(6)).padding([10, 14])];
    let is_there = !matches!(card, Some(None));
    let open_btn = button(upper)
        .padding(0)
        .width(Length::Fill)
        .on_press_maybe(is_there.then(|| Message::Open(folder.to_owned())))
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: Some(
                    if hovered {
                        tokens.hover
                    } else {
                        tokens.elevated
                    }
                    .into(),
                ),
                border: iced::Border::default(),
                text_color: tokens.ink,
                ..button::Style::default()
            }
        });
    let actions = is_there.then(|| {
        row![
            ghost(
                tokens,
                "Open folder",
                Some(Message::OpenFolder(folder.to_owned()))
            ),
            ghost(tokens, "Forget ×", Some(Message::Forget(folder.to_owned()))),
        ]
        .spacing(4)
        .align_y(alignment::Vertical::Center)
    });
    let foot = container(
        row![path_label, actions]
            .spacing(6)
            .align_y(alignment::Vertical::Center),
    )
    .padding(iced::padding::horizontal(14).bottom(10).top(4))
    .width(Length::Fill);
    container(column![open_btn, foot])
        .padding(1)
        .clip(true)
        .width(Length::Fill)
        .style(move |_| card_style(tokens.elevated, tokens.divider))
        .into()
}

/// A project's profile, and whether something is wrong with it. On a picture of any colour, they need
/// a ground of their own.
fn card_badges<'a>(tokens: &'static Tokens, card: &Card) -> Element<'a, Message> {
    let profile = match card.profile {
        ProfileId::Cherry => "Cherry",
        ProfileId::Sa => "SA",
    };
    // As many as the project itself says when it is open.
    let state = match (card.errors, card.missing) {
        (0, 0) => badge(tokens, Tone::Ok, "No issues"),
        (0, caps) => badge(tokens, Tone::Warn, count(caps, "missing cap")),
        (errors, caps) => badge(tokens, Tone::Error, count(errors + caps, "issue")),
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
    let hint = format!("{hint} · {} caps", scaffold.start().caps());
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
