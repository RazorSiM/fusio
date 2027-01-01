//! The render studio: what there is to render, the picture that shows, and how it is taken.

use std::time::Duration;

use fusio_core::blender::{ColourCheck, ShotState, Taken};
use fusio_core::colour::HexColour;
use fusio_core::preview::kitsheet::Quality;
use fusio_core::preview::web::WebFormat;
use fusio_studio::config::Renderer;
use fusio_studio::render::{Pass, Place, Stage, colour_report};
use iced::widget::{
    Column, Row, button, canvas, column, container, progress_bar, responsive, row, scrollable,
    space, stack, text,
};
use iced::{Color, Element, Length, alignment};

use super::inspector;
use super::project::{side, vertical};
use crate::app::{Message as AppMessage, Studio};
use crate::canvas::pan::Pan;
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, Tone, badge, badge_mono, card, chip, danger, field, ghost, hairline, label, link, note,
    primary, secondary, section_header, section_header_with, segments, select, thin_scrollbar,
    toggle_row, wide_primary, wide_secondary,
};
use crate::icons::colour;
use crate::panel::{Panel, Shelf};
use crate::render::{Message, Subject, Target, Trouble};
use crate::theme::{
    BASE, FULL, MD, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, Tokens, XS, line,
};
use crate::typing::Field;

fn tell(message: Message) -> AppMessage {
    AppMessage::InRender(message)
}

pub fn view(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let body = row![
        side(tokens, queue(studio), 284.0),
        vertical(tokens),
        middle(studio),
        vertical(tokens),
        side(tokens, options(studio), 296.0),
    ];
    body.into()
}

/// Actions for Render Studio's own local toolbar (never in the global top bar).
fn actions(studio: &Studio) -> Vec<Element<'_, AppMessage>> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let mut actions = Vec::new();
    if let Some(run) = &render.run {
        let (done, all) = run.progress.count();
        let now = match run.progress.stage {
            _ if run.is_stopping => "Stopping".to_owned(),
            Stage::Exporting => "Exporting".to_owned(),
            Stage::Waiting => "Waiting for another run".to_owned(),
            Stage::Building => "Building the scene".to_owned(),
            Stage::Rendering => format!("Picture {} of {all}", (done + 1).min(all.max(1))),
        };
        actions.push(badge(tokens, Tone::Brand, now));
        actions.push(danger(tokens, "Stop", tell(Message::Stop)));
        return actions;
    }
    actions.push(secondary(tokens, "Export", tell(Message::OpenExport)));
    let outdated = render.outdated();
    let has_shots = render
        .overview
        .as_ref()
        .is_some_and(|it| !it.shots.is_empty());
    if render.overview.is_none() {
        // It is there from the start, so that it does not come up under the pointer.
        actions.push(primary(tokens, "Render Outdated", "", None));
    } else if outdated > 0 {
        let words = format!("Render Outdated ({outdated})");
        let take = render.can_take().then_some(tell(Message::Take(None)));
        actions.push(primary(tokens, words, "", take));
    } else if has_shots {
        actions.push(badge(tokens, Tone::Ok, "All up to date"));
    }
    actions
}

// --------------------------------------------------------------------------------- the queue

fn queue(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let shots = render.overview.iter().flat_map(|overview| &overview.shots);
    let of = |is_placement| {
        let shots = shots
            .clone()
            .filter(move |shot| shot.is_placement == is_placement);
        shots.collect::<Vec<_>>()
    };
    let (cameras, placements) = (of(false), of(true));
    let rows = |shots: &[&'_ ShotState]| {
        let rows = shots.iter().map(|shot| shot_row(studio, shot));
        Column::with_children(rows.collect::<Vec<_>>()).spacing(6)
    };
    let empty = |words| {
        let words = text(words).font(SANS).size(XS).color(tokens.subtle);
        container(words).padding([6, 2])
    };
    let no_board = (placements.is_empty() && render.overview.is_some())
        .then(|| empty("The keyset has no keyboard yet. Add one in Boards & Coverage."));
    let blind_section = blind_banner(studio);
    let trouble = render.overview.as_ref();
    let trouble = trouble.and_then(|overview| overview.trouble.as_ref());
    let trouble = trouble.map(|problem| note(&problem.message, tokens.warn, tokens.warn_soft));
    let lists = column![
        blind_section,
        trouble,
        section_header_with(
            tokens,
            "Kit Sheet Cameras",
            cameras.len(),
            "+ Camera",
            tell(Message::AddCamera)
        ),
        rows(&cameras),
        space().height(6),
        section_header(tokens, "Keyboards", Some(placements.len())),
        rows(&placements),
        no_board,
    ];
    let lists = container(lists.spacing(6)).padding([8, 14]);
    let lists = thin_scrollbar(tokens, scrollable(lists).height(Length::Fill));
    let about = column![
        label("Only what has changed", SANS_SEMIBOLD, SM, tokens.muted),
        text("Pictures that would come out the same are left as they are.")
            .font(SANS)
            .size(XS)
            .color(tokens.subtle),
    ];
    let about = container(about.spacing(4)).padding(12).width(Length::Fill);
    let about = about.style(|_| card(Color::TRANSPARENT, tokens.divider));
    column![lists, container(about).padding(14)].into()
}

/// Concise collapsed blocker cards in the 284px left queue (never dumping raw multi-line CLI walls).
fn blind_banner(studio: &Studio) -> Option<Element<'_, AppMessage>> {
    let tokens = studio.tokens;
    let blind = studio.blind()?;
    let incomplete_boards: Vec<_> = studio
        .compiled
        .boards
        .iter()
        .filter(|b| !b.missing.is_empty())
        .collect();
    let other_errors: Vec<_> = studio.compiled.mistakes().collect();

    let mut cards: Vec<Element<'_, AppMessage>> = incomplete_boards
        .iter()
        .map(|board| {
            let total: usize = board.missing.iter().map(|c| c.count).sum();
            let content = column![
                label(
                    format!(
                        "BLOCKED · {total} MISSING CAP{}",
                        if total == 1 { "" } else { "S" }
                    ),
                    MONO,
                    XS,
                    tokens.error
                ),
                text(format!(
                    "Placement {} lacks {} in its kits.",
                    board.name,
                    if total == 1 {
                        "1 cap".to_owned()
                    } else {
                        format!("{total} caps")
                    }
                ))
                .font(SANS)
                .size(XS)
                .color(tokens.ink),
                secondary(
                    tokens,
                    "Fix in Boards →",
                    AppMessage::OpenBoardQuestion(board.name.clone()),
                ),
            ]
            .spacing(6);
            container(content)
                .padding([8, 10])
                .width(Length::Fill)
                .style(move |_| card(tokens.error_soft, tokens.error.scale_alpha(0.35)))
                .into()
        })
        .collect();

    if !other_errors.is_empty() || cards.is_empty() {
        let count = other_errors.len();
        let first_line = other_errors.first().map_or_else(
            || blind.lines().next().unwrap_or(blind),
            |e| e.message.as_str(),
        );
        let heading = if count > 1 {
            format!("BLOCKED · {count} ERRORS")
        } else {
            "BLOCKED · VALIDATION ERROR".to_owned()
        };
        let content = column![
            label(heading, MONO, XS, tokens.error),
            text(first_line).font(SANS).size(XS).color(tokens.ink),
            secondary(
                tokens,
                "Show Problems →",
                AppMessage::Open(Panel::Problems(Shelf::Errors)),
            ),
        ]
        .spacing(6);
        cards.push(
            container(content)
                .padding([8, 10])
                .width(Length::Fill)
                .style(move |_| card(tokens.error_soft, tokens.error.scale_alpha(0.35)))
                .into(),
        );
    }

    Some(Column::with_children(cards).spacing(6).into())
}

fn shot_row<'a>(studio: &'a Studio, shot: &ShotState) -> Element<'a, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let subject = Subject::of(shot);
    let is_chosen = render.chosen.as_ref() == Some(&subject);
    let place = render.place(shot);
    let state = match (place, shot.is) {
        (Some(Place::Now(part)), _) => {
            label(format!("{:.0}%", part * 100.0), MONO, XS, tokens.brand).into()
        }
        (Some(Place::Queued), _) => badge_mono(tokens, Tone::Neutral, "Queued"),
        (Some(Place::Done), _) | (None, Taken::Current) => badge(tokens, Tone::Ok, "Up to date"),
        (None, Taken::Outdated) => badge(tokens, Tone::Warn, "Out of date"),
        (None, Taken::Missing) if render.begun.contains(&subject) => {
            badge(tokens, Tone::Warn, "Not complete")
        }
        (None, Taken::Missing) => badge_mono(tokens, Tone::Neutral, "Not taken"),
    };
    let about = match &subject {
        Subject::Camera(_) => {
            let [width, height] = size_of(studio);
            format!("{width}×{height} · {}", depth(render.quality))
        }
        Subject::Placement(name) => angles(studio, name).join(", "),
    };
    let copy = column![
        label(shot.name.clone(), SANS_MEDIUM, BASE, tokens.ink),
        label(about, MONO, MONO_SMALL, tokens.muted),
    ];
    let copy = container(copy.spacing(2)).width(Length::Fill).clip(true);
    let mut content = column![
        row![copy, state]
            .spacing(8)
            .align_y(alignment::Vertical::Center)
    ];
    if let Some(Place::Now(part)) = place {
        content = content.push(bar(tokens, part));
    }
    button(content.spacing(8))
        .width(Length::Fill)
        .padding([9, 11])
        .on_press(tell(Message::Choose(subject)))
        .style(move |_, status| {
            let (ground, edge) = match status {
                _ if is_chosen => (tokens.brand_soft, tokens.brand_line),
                button::Status::Hovered => (tokens.hover, tokens.divider),
                _ => (tokens.elevated, tokens.divider),
            };
            button::Style {
                background: Some(ground.into()),
                border: line(edge, SMALL),
                ..button::Style::default()
            }
        })
        .into()
}

fn bar<'a>(tokens: &'static Tokens, part: f32) -> Element<'a, AppMessage> {
    progress_bar(0.0..=1.0, part)
        .girth(4)
        .style(|_| progress_bar::Style {
            background: tokens.divider.into(),
            bar: tokens.brand.into(),
            border: line(Color::TRANSPARENT, FULL),
        })
        .into()
}

/// How large the pictures of the kit sheet are.
fn size_of(studio: &Studio) -> [u32; 2] {
    let keyset = studio.project.now().keyset.as_deref();
    let size = keyset.map_or([0; 2], |keyset| keyset.size);
    match studio.render.quality {
        Quality::Preview => size.map(|side| side / 2),
        Quality::Final => size,
    }
}

fn depth(quality: Quality) -> &'static str {
    match quality {
        Quality::Preview => "8-bit",
        Quality::Final => "16-bit",
    }
}

/// From where a placement is taken.
fn angles(studio: &Studio, placement: &str) -> Vec<String> {
    let placements = studio.keyset.placements.iter();
    let mut own = placements.filter(|own| own.name == placement);
    let cameras = own
        .next()
        .map(|own| own.camera.iter().map(|one| one.to_string()));
    cameras.map(Iterator::collect).unwrap_or_default()
}

// ------------------------------------------------------------------------------- the picture

fn middle(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let inner = responsive(move |area| {
        let bar = middle_bar(studio, area.width);
        let content = column![viewer(studio), colours(studio)]
            .spacing(14)
            .padding([18, 24]);
        column![bar, hairline(tokens), content].into()
    });
    let middle = container(inner).width(Length::Fill).height(Length::Fill);
    middle.style(|_| tokens.canvas.into()).into()
}

fn middle_bar(studio: &Studio, width: f32) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let passes: Vec<(String, Pass)> = match &render.chosen {
        Some(Subject::Camera(_)) => vec![
            ("Kit Sheet".to_owned(), Pass::Labelled),
            ("Raw Render".to_owned(), Pass::File(0)),
            ("Shadow".to_owned(), Pass::File(1)),
        ],
        Some(Subject::Placement(name)) => {
            let angles = angles(studio, name).into_iter().enumerate();
            angles
                .map(|(n, angle)| (inspector::capital(&angle), Pass::File(n)))
                .collect()
        }
        None => Vec::new(),
    };
    let is_camera = matches!(render.chosen, Some(Subject::Camera(_)));
    let choices = passes.iter().map(|(name, pass)| {
        let see = tell(Message::See(*pass));
        (name.clone(), render.pass == *pass, Some(see))
    });
    let choices = (!passes.is_empty()).then(|| owned_segments(tokens, choices.collect::<Vec<_>>()));
    let nearness = [
        ("Fit", !render.is_near, Some(tell(Message::Near(false)))),
        ("100%", render.is_near, Some(tell(Message::Near(true)))),
    ];
    let has_picture = render.opened.is_some();
    let edits_labels = is_camera && render.pass == Pass::Labelled && has_picture;
    let scene = render.overview.as_ref();
    let scene = scene.filter(|overview| overview.blend.is_some());
    let has_viewer_tools = has_picture || edits_labels || scene.is_some();
    let content: Element<_> = if width < 780.0 && has_viewer_tools {
        let mut top = row![choices, space::horizontal()];
        for action in actions(studio) {
            top = top.push(action);
        }
        let bottom = row![
            has_picture.then(|| segments(tokens, nearness, Length::Shrink)),
            edits_labels.then(|| ghost(tokens, "Edit Labels", Some(tell(Message::EditLabels)))),
            scene.map(|_| secondary(tokens, "Open .blend", tell(Message::ShowScene))),
            space::horizontal(),
        ];
        column![
            top.spacing(8).align_y(alignment::Vertical::Center),
            bottom.spacing(8).align_y(alignment::Vertical::Center),
        ]
        .spacing(6)
        .into()
    } else {
        let sep = has_viewer_tools
            .then(|| container(space().width(1).height(16)).style(|_| tokens.divider.into()));
        let mut bar = row![
            choices,
            space::horizontal(),
            has_picture.then(|| segments(tokens, nearness, Length::Shrink)),
            edits_labels.then(|| ghost(tokens, "Edit Labels", Some(tell(Message::EditLabels)))),
            scene.map(|_| secondary(tokens, "Open .blend", tell(Message::ShowScene))),
            sep,
        ];
        for action in actions(studio) {
            bar = bar.push(action);
        }
        container(bar.spacing(8).align_y(alignment::Vertical::Center))
            .center_y(27)
            .into()
    };
    container(content)
        .width(Length::Fill)
        .padding([8, 14])
        .clip(true)
        .style(|_| tokens.surface.into())
        .into()
}

/// The same as `segments`, for names that nobody else keeps.
fn owned_segments<'a>(
    tokens: &'static Tokens,
    choices: Vec<(String, bool, Option<AppMessage>)>,
) -> Element<'a, AppMessage> {
    let choices = choices.into_iter().map(|(name, is_on, press)| {
        let ink = if is_on { tokens.ink } else { tokens.muted };
        let choice = button(label(name, SANS_MEDIUM, XS, ink)).padding([4, 10]);
        choice
            .on_press_maybe(press)
            .style(move |_, status| {
                let ground = match status {
                    _ if is_on => Some(tokens.elevated),
                    button::Status::Hovered => Some(tokens.hover),
                    _ => None,
                };
                let edge = if is_on {
                    tokens.border
                } else {
                    Color::TRANSPARENT
                };
                button::Style {
                    background: ground.map(Into::into),
                    border: line(edge, 4.0),
                    ..button::Style::default()
                }
            })
            .into()
    });
    container(Row::with_children(choices).spacing(2))
        .padding(2)
        .style(|_| container::Style {
            background: Some(tokens.chrome.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

fn viewer(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let picture = canvas(PictureCanvas {
        picture: render.view.as_deref(),
        scale: studio.scale,
        sized: |size| tell(Message::Sized(size)),
    });
    let picture = picture.width(Length::Fill).height(Length::Fill);
    let pan = canvas(Pan {
        is_near: render.is_near,
    });
    let pan = pan.width(Length::Fill).height(Length::Fill);
    let over: Element<_> = match (&render.opened, &render.unseen) {
        (Some(opened), _) => {
            let [width, height] = opened.image.size_px;
            let name = opened.file.file_name().unwrap_or_default().display();
            let caption = format!("{name} · {width}×{height}");
            let caption = container(label(caption, MONO, MONO_SMALL, tokens.ink))
                .padding([5, 8])
                .style(|_| card(tokens.canvas.scale_alpha(0.86), Color::TRANSPARENT));
            container(caption)
                .align_right(Length::Fill)
                .align_bottom(Length::Fill)
                .padding(10)
                .into()
        }
        (None, unseen) => container(nothing(studio, unseen.as_deref()))
            .center(Length::Fill)
            .into(),
    };
    let content = container(stack![picture, pan, over]).padding(1).clip(true);
    content
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| card(Color::TRANSPARENT, tokens.canvas_grid))
        .into()
}

/// What there is to say without a picture.
fn nothing<'a>(studio: &'a Studio, unseen: Option<&'a str>) -> Element<'a, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let words = |words: &'a str| {
        let words = text(words)
            .font(SANS)
            .size(BASE)
            .color(tokens.muted)
            .center();
        container(words).max_width(420)
    };
    let Some(chosen) = &render.chosen else {
        if render.overview.is_none() && studio.blind().is_some() {
            return cannot_look(studio);
        }
        let about = if render.overview.is_some() {
            "There is nothing to render yet: the keyset needs a kit or a keyboard."
        } else {
            "Looking at what there is…"
        };
        return words(about).into();
    };
    // A run may take others than these.
    let is_taken = render
        .shot()
        .is_some_and(|shot| render.place(shot).is_some());
    if let Some(run) = render.run_here().filter(|_| is_taken) {
        let about = match run.progress.stage {
            Stage::Exporting => "Exporting the keyset",
            Stage::Waiting => "Another run is at work on this keyset. This one waits for it.",
            Stage::Building => "Blender builds the scene and measures its colours",
            Stage::Rendering => "The picture is not done yet",
        };
        return words(about).into();
    }
    if let Some(problem) = render
        .overview
        .as_ref()
        .and_then(|overview| overview.trouble.as_ref())
    {
        let why = inspector::capital(&problem.message);
        let detail = format!(
            "{}. Flat 2D previews in Kits & Export still work without Blender.",
            why.trim_end_matches('.')
        );
        return column![
            badge(tokens, Tone::Warn, "Blender not found"),
            label(
                "Connect Blender to render 3D scenes",
                SANS_SEMIBOLD,
                MD,
                tokens.ink
            ),
            container(
                text(detail)
                    .font(SANS)
                    .size(BASE)
                    .color(tokens.muted)
                    .center()
            )
            .max_width(440),
            space().height(4),
            row![
                primary(tokens, "Locate Blender…", "", Some(AppMessage::Settings)),
                secondary(tokens, "Export 2D Previews", tell(Message::OpenExport)),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
        ]
        .spacing(8)
        .align_x(alignment::Horizontal::Center)
        .into();
    }
    let take = tell(Message::Take(Some(chosen.clone())));
    let usual = match render.quality {
        Quality::Preview => {
            "Blender renders it in a minute or so. You can go on working meanwhile."
        }
        Quality::Final => "A final render takes some minutes. You can go on working meanwhile.",
    };
    let title = if unseen.is_some() {
        "It cannot be shown"
    } else {
        "Not taken yet"
    };
    column![
        label(title, SANS_SEMIBOLD, MD, tokens.ink),
        words(unseen.unwrap_or(usual)),
        space().height(2),
        primary(tokens, "Render This", "", render.can_take().then_some(take)),
    ]
    .spacing(8)
    .align_x(alignment::Horizontal::Center)
    .into()
}

/// Why nothing can be rendered, and what there is to do about it.
fn cannot_look(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    // The left side has the words of the first problem.
    let (about, name, press) = if studio.compiled.errors.is_empty() {
        let again = tell(Message::Look);
        (
            "Studio could not find out what there is.",
            "Look Again",
            again,
        )
    } else if let Some(board) = studio
        .compiled
        .boards
        .iter()
        .find(|b| !b.missing.is_empty())
        .filter(|_| studio.compiled.mistakes().next().is_none())
    {
        let total: usize = board.missing.iter().map(|c| c.count).sum();
        let about = format!(
            "{} lacks {} cap{}. Blender exports one scene for the whole keyset, so add its caps \
             or choose a preview fill style first — one click in Boards & Coverage.",
            board.name,
            total,
            if total == 1 { "" } else { "s" }
        );
        return column![
            label("Resolve missing caps first", SANS_SEMIBOLD, MD, tokens.ink),
            container(
                text(about)
                    .font(SANS)
                    .size(BASE)
                    .color(tokens.muted)
                    .center()
            )
            .max_width(440),
            space().height(2),
            row![
                primary(
                    tokens,
                    format!("Resolve {} in Boards & Coverage", board.name),
                    "",
                    Some(AppMessage::OpenBoardQuestion(board.name.clone())),
                ),
                ghost(
                    tokens,
                    "Show the Problems",
                    Some(AppMessage::Open(Panel::Problems(Shelf::Errors))),
                ),
            ]
            .spacing(8)
            .align_y(alignment::Vertical::Center),
        ]
        .spacing(8)
        .align_x(alignment::Horizontal::Center)
        .into();
    } else {
        let problems = AppMessage::Open(Panel::Problems(Shelf::Errors));
        let about = "Something in the keyset has to be solved first. Caps that a keyboard lacks can \
                     be added or made up in Boards & Coverage.";
        (about, "Show the Problems", problems)
    };
    let about = text(about).font(SANS).size(BASE).color(tokens.muted);
    column![
        label("Nothing can be rendered yet", SANS_SEMIBOLD, MD, tokens.ink),
        container(about.center()).max_width(420),
        space().height(2),
        primary(tokens, name, "", Some(press)),
    ]
    .spacing(8)
    .align_x(alignment::Horizontal::Center)
    .into()
}

/// How true the colours are: what was measured for each colour of the palette.
fn colours(studio: &Studio) -> Option<Element<'_, AppMessage>> {
    /// What the scripts take for good enough, on average and at most.
    const LIMITS: [f64; 2] = [0.6, 1.0];
    let tokens = studio.tokens;
    let check = studio.render.overview.as_ref()?.colour.as_ref()?;
    let ColourCheck { mean, max, .. } = check;
    let tone = |value: f64, limit: f64| if value <= limit { Tone::Ok } else { Tone::Warn };
    // How strong the key light had to be for that.
    let key = check.rig_scale;
    let key = key.map_or_else(String::new, |scale| format!(" · Key {scale:.2}×"));
    let title = row![
        label("Colour Check", SANS_SEMIBOLD, BASE, tokens.ink),
        badge(tokens, tone(*mean, LIMITS[0]), format!("Mean ΔE {mean:.2}")),
        badge(
            tokens,
            tone(*max, LIMITS[1]),
            format!("Largest ΔE {max:.2}")
        ),
        space::horizontal(),
        label(
            format!(
                "CIEDE2000 · build/{}{key}",
                colour_report(studio.render.renderer)
            ),
            MONO,
            MONO_SMALL,
            tokens.subtle
        ),
    ];
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    // Renders have the keyset's own colours, whichever show elsewhere.
    let own = studio.compiled.keyset.as_ref().unwrap_or(&studio.keyset);
    let palette = own.palette.iter();
    let measured = palette.filter_map(|(name, own)| Some((name, own.hex, worst(check, own.hex)?)));
    let cards = measured.map(|(name, hex, off)| {
        let ink = if off <= LIMITS[1] {
            tokens.ok
        } else {
            tokens.warn
        };
        let content = row![
            chip(tokens, colour(hex), 14.0),
            container(label(name, SANS, SM, tokens.ink))
                .width(Length::Fill)
                .clip(true),
            label(format!("ΔE {off:.2}"), MONO, MONO_SMALL, ink),
        ];
        let content = content.spacing(8).align_y(alignment::Vertical::Center);
        let content = container(content).padding([7, 10]).width(Length::Fill);
        content
            .style(|_| card(tokens.elevated, tokens.divider))
            .into()
    });
    let cards: Vec<Element<_>> = cards.collect();
    let mut rows = Column::new().spacing(8);
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let mut some = cards.by_ref().take(4).collect::<Vec<_>>();
        // The last ones are as wide as the others.
        some.resize_with(4, || space().width(Length::Fill).into());
        rows = rows.push(Row::with_children(some).spacing(8));
    }
    let content = container(column![title, rows].spacing(10)).padding([12, 14]);
    let content = content.width(Length::Fill);
    Some(
        content
            .style(|_| card(tokens.surface, tokens.divider))
            .into(),
    )
}

/// The largest difference of the caps in a colour. `None` if none of them was measured.
fn worst(check: &ColourCheck, hex: HexColour) -> Option<f64> {
    let own = check.probes.iter().filter(|probe| probe.wanted == hex);
    own.map(|probe| probe.delta_e).reduce(f64::max)
}

// ------------------------------------------------------------------------------- the options

fn options(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let renderers = [
        (Renderer::Cycles, "Cycles, on the graphics card"),
        (Renderer::CyclesCpu, "Cycles, on the processor"),
        (Renderer::Octane, "OctaneRender"),
    ];
    let renderers = renderers
        .map(|(renderer, name)| Choice::new(renderer, name))
        .to_vec();
    let quality = |name, quality| {
        let is_on = render.quality == quality;
        (name, is_on, Some(tell(Message::Quality(quality))))
    };
    let qualities = [
        quality("Preview · 8-bit", Quality::Preview),
        quality("Final · 16-bit", Quality::Final),
    ];
    let keyset = studio.project.now().keyset.as_deref();
    let [width, height] = keyset.map_or([0; 2], |keyset| keyset.size);
    let upper = column![
        section_header(tokens, "Renderer & Quality", None),
        select(
            tokens,
            "Renderer",
            renderers,
            Some(&render.renderer),
            |renderer| { tell(Message::Renderer(renderer)) }
        ),
        segments(tokens, qualities, Length::Fill),
        row![
            field(
                studio,
                "Sheet Width",
                Field::SheetWidth,
                width.to_string(),
                "px"
            ),
            field(
                studio,
                "Sheet Height",
                Field::SheetHeight,
                height.to_string(),
                "px"
            ),
        ]
        .spacing(8),
        toggle_row(
            tokens,
            "Hollow undersides",
            "Stems and ribs, to turn caps over in Blender",
            render.is_hollow,
            tell(Message::Hollow(!render.is_hollow))
        ),
        chosen(studio),
    ];
    let notes = notes(studio);
    let upper = container(upper.spacing(10)).padding(iced::padding::horizontal(16).top(8));
    let upper = thin_scrollbar(tokens, scrollable(upper).height(Length::Fill));
    let lower = container(column![notes, web(studio)].spacing(10));
    let lower = lower.padding(iced::padding::horizontal(16).bottom(12));
    column![upper, lower, inspector::footer(studio, "keyset.json")].into()
}

/// What there is to change about the camera or the keyboard that shows.
fn chosen(studio: &Studio) -> Option<Element<'_, AppMessage>> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let subject = render.chosen.as_ref()?;
    let shot = render.shot();
    let again = shot.is_some_and(|shot| shot.is == Taken::Current);
    let take = render.can_take().then(|| {
        let words = if again { "Render Again" } else { "Render This" };
        wide_secondary(tokens, words, tell(Message::Take(Some(subject.clone()))))
    });
    let about: Element<_> = match subject {
        Subject::Camera(name) => {
            let keyset = studio.project.now().keyset.as_deref()?;
            let shown = keyset.cameras.get(name);
            let kits = studio.keyset.kits.iter().map(|kit| {
                let is_on = shown.is_some_and(|kits| kits.contains(&kit.id));
                kit_toggle(
                    tokens,
                    &kit.name,
                    is_on,
                    tell(Message::Shows(kit.id.clone(), !is_on)),
                )
            });
            let kits = Row::with_children(kits.collect::<Vec<_>>())
                .spacing(6)
                .wrap();
            let own = shown.is_some().then(|| {
                column![
                    field(studio, "Name", Field::CameraName, name, ""),
                    label("Kits that it shows", SANS_MEDIUM, XS, tokens.muted),
                    kits,
                    ghost(
                        tokens,
                        "Delete Camera",
                        Some(tell(Message::DeleteCamera(name.clone())))
                    ),
                ]
                .spacing(8)
            });
            let usual = shown.is_none().then(|| {
                let words =
                    "The keyset names no cameras, so each kit has one. If there are several, Overview shows them all.";
                text(words).font(SANS).size(XS).color(tokens.subtle)
            });
            column![section_header(tokens, "This Camera", None), usual, own]
                .spacing(6)
                .into()
        }
        Subject::Placement(_) => section_header(tokens, "This Keyboard", None),
    };
    Some(column![space().height(4), about, take].spacing(8).into())
}

fn kit_toggle<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    is_on: bool,
    press: AppMessage,
) -> Element<'a, AppMessage> {
    let ink = if is_on { tokens.brand } else { tokens.muted };
    button(label(name, SANS_MEDIUM, XS, ink))
        .padding([4, 9])
        .on_press(press)
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            let (ground, edge) = match is_on {
                true => (tokens.brand_soft, tokens.brand_line),
                false if hovered => (tokens.hover, tokens.border),
                false => (tokens.elevated, tokens.divider),
            };
            button::Style {
                background: Some(ground.into()),
                border: line(edge, FULL),
                ..button::Style::default()
            }
        })
        .into()
}

/// How the last run ended, and what Blender had to say.
fn notes(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let trouble = render.trouble.as_ref().map(|trouble| match trouble {
        Trouble::Stopped => note(
            "Stopped. The pictures that were done are there.",
            tokens.muted,
            tokens.elevated,
        ),
        Trouble::Failed(why, more) => {
            let more = (!more.is_empty()).then(|| {
                let more = text(more).font(MONO).size(MONO_SMALL).color(tokens.muted);
                let more = scrollable(container(more).padding([4, 8]));
                container(more).max_height(120)
            });
            column![note(why, tokens.error, tokens.error_soft), more]
                .spacing(4)
                .into()
        }
    });
    let run = render.run.as_ref().map(|run| {
        let elapsed = elapsed(run.began.elapsed());
        let what = match render.run_here() {
            Some(_) => "Rendering",
            None => "Rendering with other options",
        };
        let line = row![
            label(what, SANS_MEDIUM, SM, tokens.ink),
            space::horizontal(),
            label(elapsed, MONO, MONO_SMALL, tokens.muted),
        ];
        column![line, bar(tokens, run.progress.fraction())].spacing(6)
    });
    let warnings = render.warnings().iter().take(3);
    let warnings = warnings.map(|it| note(&it.message, tokens.warn, tokens.warn_soft));
    let warnings = Column::with_children(warnings.collect::<Vec<_>>()).spacing(6);
    column![trouble, warnings, run].spacing(6).into()
}

/// `1:05`.
fn elapsed(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn web(studio: &Studio) -> Element<'_, AppMessage> {
    let tokens = studio.tokens;
    let render = &studio.render;
    let of = |format: WebFormat| {
        let files = render.web.iter().filter(move |file| file.format == format);
        let bytes: u64 = files.map(|file| file.bytes).sum();
        (bytes > 0).then(|| {
            let name = format.as_str();
            label(
                format!("{name} · {}", bytes_for_people(bytes)),
                MONO,
                MONO_SMALL,
                tokens.muted,
            )
        })
    };
    let mut there = Row::new().spacing(12);
    for &format in WebFormat::ALL {
        there = there.push(of(format));
    }
    let has_final = render.final_sheets.is_ready();
    let header = row![
        label("FOR THE WEB", SANS_SEMIBOLD, XS, tokens.muted),
        space::horizontal(),
        (!has_final).then(|| badge_mono(tokens, Tone::Neutral, "Needs Final 16-bit")),
    ]
    .align_y(alignment::Vertical::Center);
    let about_text = if has_final {
        "The final kit sheets, small enough for a page or a post."
    } else {
        "Switch quality to Final · 16-bit and render at least one kit sheet to build web packages."
    };
    let about = text(about_text).font(SANS).size(XS).color(tokens.subtle);
    let verb = if render.is_packing {
        "Writing…"
    } else {
        "Build WebP + AVIF Files"
    };
    let why = render.unpacked.as_ref();
    let why = why.map(|why| note(why, tokens.warn, tokens.warn_soft));
    let can_pack = has_final && render.can_write(Target::Web);
    let action: Element<'_, AppMessage> = if can_pack {
        wide_primary(tokens, verb, Some(tell(Message::Pack)))
    } else {
        container(ghost(tokens, verb, None))
            .width(Length::Fill)
            .into()
    };
    let switch_final = (!has_final && render.quality != Quality::Final).then(|| {
        link(
            tokens,
            "Switch to Final 16-bit →",
            tell(Message::Quality(Quality::Final)),
        )
    });
    column![header, about, there, why, action, switch_final]
        .spacing(8)
        .into()
}

/// `1.4 MB`, `420 KB`.
pub fn bytes_for_people(bytes: u64) -> String {
    let kilo = bytes as f64 / 1000.0;
    if kilo < 1000.0 {
        format!("{kilo:.0} KB")
    } else {
        format!("{:.1} MB", kilo / 1000.0)
    }
}
