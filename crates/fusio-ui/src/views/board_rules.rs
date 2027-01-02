//! What a keyboard is: its placement in `keyset.json`, and its layout's angle and case.

use std::collections::BTreeSet;

use fusio_core::colour::HexColour;
use fusio_core::kit::iso::IsoLocale;
use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::layout::body::Design;
use fusio_core::layout::coverage::SeatStatus;
use fusio_core::schema::{
    CaseEntry, ColourRef, KeyboardCamera, LayoutFile, LayoutRef, LocaleRef, Placement,
};
use iced::widget::{Column, button, canvas, column, container, row, scrollable, space, text};
use iced::{Element, Length, alignment};

use super::boards::fixed;
use super::inspector::footer;
use super::project::count;
use crate::app::{self, Studio};
use crate::boards::{
    DeltaChoice, DeltaQuestion, Message, addon_kit_title, case_options, leans_too_far, tell,
};
use crate::canvas::seats_canvas::{Sample, Sign};
use crate::components::{
    Choice, Tone, badge, badge_mono, chip, danger, entry, field, hairline, label, link, list_or,
    list_row, note, primary, secondary, section_header, segments, select, sign, tag_button, tags,
    thin_scrollbar, toggle_row, wide_primary,
};
use crate::icons::colour;
use crate::theme::{
    MD, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, Tokens, XS,
    line,
};
use crate::typing::Field;

pub fn view(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let (content, file) = if let Some((name, own)) = studio.own_board() {
        let file = match &own.layout {
            LayoutRef::File(path) => path,
            LayoutRef::Example(_) => KEYSET_FILE,
        };
        let board_report = studio
            .board_place()
            .and_then(|place| studio.compiled.boards.get(place));
        let question = studio
            .boards
            .active_question(name)
            .zip(board_report.filter(|b| !b.missing.is_empty()));
        let body = if let Some((q, report)) = question {
            delta_question(studio, name, own, q, report)
        } else {
            of_board(studio, name, own)
        };
        (body, file)
    } else {
        let words = "What a keyboard is shows here: which kits dress it, its cameras and its case.";
        let words = text(words).font(SANS).size(SM).color(tokens.muted);
        (words.into(), KEYSET_FILE)
    };
    let content = container(content).padding(iced::padding::horizontal(16).top(14).bottom(10));
    let content = thin_scrollbar(tokens, scrollable(content).height(Length::Fill));
    column![content, footer(studio, file)].into()
}

/// One-question decision card shown when a newly added (or incomplete) keyboard needs caps.
fn delta_question<'a>(
    studio: &'a Studio,
    name: &'a str,
    placement: &'a Placement,
    question: &'a DeltaQuestion,
    report: &'a fusio_studio::compiled::Board,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let total: usize = report.missing.iter().map(|c| c.count).sum();
    let reused = report.totals.seats.saturating_sub(total);
    let title = label(
        format!("{name} needs {}", count(total, "more cap")),
        SANS_SEMIBOLD,
        MD,
        tokens.ink,
    );
    let sub = text(format!(
        "{reused} caps reused from existing kits · only {} needed. Where should the new ones go?",
        count(total, "new cap")
    ))
    .font(SANS)
    .size(XS)
    .color(tokens.muted);

    let choices = delta_choices(studio, name, placement, question, total);
    let style_choices: Vec<_> = std::iter::once(Choice::new(None, "Auto-matched (alpha / mod)"))
        .chain(
            studio
                .keyset
                .styles
                .iter()
                .map(|s| Choice::new(Some(s.name.clone()), s.name.as_str())),
        )
        .collect();
    let style_picker = select(
        tokens,
        "Style of the new caps",
        style_choices,
        Some(&question.style),
        |style| tell(Message::DeltaStyle(style)),
    );

    let cap_tags: Vec<Element<'a, app::Message>> = report
        .missing
        .iter()
        .take(8)
        .map(|cap| {
            let text_label = if cap.count > 1 {
                format!(
                    "{}× {} {} {}",
                    cap.count,
                    cap.cap.row(),
                    cap.cap.size(),
                    cap.legend
                )
            } else {
                format!("{} {} {}", cap.cap.row(), cap.cap.size(), cap.legend)
            };
            badge_mono(tokens, Tone::Neutral, text_label)
        })
        .collect();
    let more_caps = report
        .missing
        .len()
        .checked_sub(8)
        .filter(|&n| n > 0)
        .map(|n| label(format!("+{n} more"), MONO, MONO_SMALL, tokens.subtle));

    let cta_label = match question.choice {
        DeltaChoice::FillOnly => "Use Fill Only".to_owned(),
        _ => format!("Add {}", count(total, "Cap")),
    };
    let apply = wide_primary(tokens, cta_label, tell(Message::ApplyDelta));
    let per_cap = container(link(
        tokens,
        "Choose for Each Cap",
        tell(Message::DismissDelta),
    ))
    .center_x(Length::Fill);

    let foot = text(format!(
        "Auto-arranged, zero overlaps, 1 Undo step. Counts as one issue, not {total}."
    ))
    .font(SANS)
    .size(XS)
    .color(tokens.subtle);

    column![
        title,
        sub,
        hairline(tokens),
        Column::with_children(choices).spacing(8),
        style_picker,
        column![
            label(
                format!("UNIQUE CAPS TO ADD ({total})"),
                SANS_MEDIUM,
                XS,
                tokens.muted
            ),
            tags(cap_tags),
            more_caps,
        ]
        .spacing(5),
        apply,
        per_cap,
        hairline(tokens),
        foot,
    ]
    .spacing(10)
    .into()
}

fn delta_radio<'a>(
    tokens: &'static Tokens,
    selected: bool,
    heading: String,
    detail: String,
    choice: DeltaChoice,
) -> Element<'a, app::Message> {
    let mark = if selected { "●" } else { "○" };
    let mark_ink = if selected {
        tokens.brand
    } else {
        tokens.subtle
    };
    let top = row![
        label(mark, SANS_SEMIBOLD, SM, mark_ink),
        text(heading).font(SANS_SEMIBOLD).size(SM).color(tokens.ink),
    ]
    .spacing(7)
    .align_y(alignment::Vertical::Top);
    let copy = column![top, text(detail).font(SANS).size(XS).color(tokens.muted)].spacing(4);
    button(copy)
        .width(Length::Fill)
        .padding([10, 12])
        .on_press(tell(Message::DeltaChoice(choice)))
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            let ground = if selected {
                tokens.brand_soft
            } else if hovered {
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

fn delta_choices<'a>(
    studio: &'a Studio,
    name: &'a str,
    placement: &'a Placement,
    question: &'a DeltaQuestion,
    total: usize,
) -> Vec<Element<'a, app::Message>> {
    let tokens = studio.tokens;
    let first_kit = studio.keyset.kits.first();
    let base_name = first_kit.map_or("Base Kit", |k| k.name.as_str());
    let base_count = first_kit.map_or(0, |k| k.keys.len());
    let kit_title = addon_kit_title(name, placement, studio.project.now());

    let mut choices = vec![delta_radio(
        tokens,
        question.choice == DeltaChoice::NewKit,
        format!("A new add-on kit, {kit_title}"),
        format!(
            "Keeps {base_name} compact. Creates a {total}-cap kit and wires {name} to wear it automatically."
        ),
        DeltaChoice::NewKit,
    )];

    if let Some(first) = first_kit {
        choices.push(delta_radio(
            tokens,
            question.choice == DeltaChoice::IntoBase,
            format!("Add directly into {base_name}"),
            format!(
                "Packs neatly below existing rows ({base_count} → {} caps, zero overlaps).",
                base_count + total
            ),
            DeltaChoice::IntoBase,
        ));
        if studio.keyset.kits.len() > 1 {
            let selected_other = match &question.choice {
                DeltaChoice::IntoKit(id) => Some(id.clone()),
                _ => studio.keyset.kits.get(1).map(|k| k.id.clone()),
            };
            if let Some(other_id) = selected_other {
                let is_other = matches!(question.choice, DeltaChoice::IntoKit(_));
                let other_name = studio
                    .keyset
                    .kits
                    .iter()
                    .find(|k| k.id == other_id)
                    .map_or(other_id.as_str(), |k| k.name.as_str());
                choices.push(delta_radio(
                    tokens,
                    is_other,
                    format!("Add to existing kit ({other_name})"),
                    format!(
                        "Appends the {total} caps neatly without touching {}.",
                        first.name
                    ),
                    DeltaChoice::IntoKit(other_id.clone()),
                ));
                if is_other {
                    let kit_choices: Vec<_> = studio
                        .keyset
                        .kits
                        .iter()
                        .skip(1)
                        .map(|k| {
                            Choice::new(k.id.clone(), format!("{} ({} caps)", k.name, k.keys.len()))
                        })
                        .collect();
                    choices.push(select(
                        tokens,
                        "Target Kit",
                        kit_choices,
                        Some(&other_id),
                        |id| tell(Message::DeltaChoice(DeltaChoice::IntoKit(id))),
                    ));
                }
            }
        }
    }

    choices.push(delta_radio(
        tokens,
        question.choice == DeltaChoice::FillOnly,
        "No kit, only in pictures (fill)".to_owned(),
        "Made up for preview pictures only; not added to any kit file.".to_owned(),
        DeltaChoice::FillOnly,
    ));
    choices
}

fn of_board<'a>(
    studio: &'a Studio,
    name: &'a str,
    own: &'a Placement,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let kind = match own.layout {
        LayoutRef::Example(_) => "Built-in",
        LayoutRef::File(_) => "File",
    };
    let title = container(label(name, SANS_SEMIBOLD, MD, tokens.ink));
    let locale_badge = own.locale.as_ref().map(|loc| {
        let (tone, tag) = locale_badge_info(studio, loc);
        badge_mono(tokens, tone, tag)
    });
    let title = row![
        title.width(Length::Fill).clip(true),
        locale_badge,
        badge_mono(tokens, Tone::Brand, kind),
    ];
    let layout = studio.board_place();
    let layout = layout.and_then(|place| studio.compiled.boards.get(place)?.layout.as_deref());
    let layout = layout.filter(|layout| *layout != own.layout.to_string());
    let layout = layout
        .map(|layout| format!("{layout} · "))
        .unwrap_or_default();
    let about = format!("{layout}{}", own.layout);
    let about = text(about).font(MONO).size(MONO_SMALL).color(tokens.muted);
    let title = column![
        title.spacing(8).align_y(alignment::Vertical::Center),
        about.wrapping(text::Wrapping::WordOrGlyph),
        hairline(tokens),
    ];
    let notes = studio.boards.notes(name);
    let hide = (!notes.is_empty()).then(|| {
        let hide = link(tokens, "Hide These Notes", tell(Message::HideNotes));
        container(hide).align_right(Length::Fill)
    });
    let notes = notes.iter();
    let notes = notes.map(|words| note(words, tokens.brand, tokens.brand_soft));
    let notes = Column::with_children(notes).push(hide);
    let missing_count: usize = studio
        .board_place()
        .and_then(|place| studio.compiled.boards.get(place))
        .map_or(0, |b| b.missing.iter().map(|c| c.count).sum());
    let resolve_banner = (missing_count > 0).then(|| {
        let row_content = row![
            badge(
                tokens,
                Tone::Error,
                format!("{} missing", count(missing_count, "cap"))
            ),
            space::horizontal(),
            primary(tokens, "Resolve All…", "", Some(tell(Message::OpenDelta))),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center);
        container(row_content)
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(tokens.elevated.into()),
                border: line(tokens.brand_line, SMALL),
                ..container::Style::default()
            })
    });
    let delete_row = row![
        label("Remove board from keyset", SANS, XS, tokens.muted),
        space::horizontal(),
        danger(tokens, "Delete", tell(Message::Delete(name.to_owned()))),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center);
    column![
        title.spacing(6),
        resolve_banner,
        notes.spacing(6),
        field(studio, "Name", Field::BoardName, name, ""),
        placement(studio, own),
        layout_and_case(studio, own),
        signs(studio),
        hairline(tokens),
        delete_row,
    ]
    .spacing(8)
    .into()
}

// ----------------------------------------------------------------------------------- the placement

fn placement<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let cameras = KeyboardCamera::ALL.iter().map(|&camera| {
        let is_on = own.camera.iter().any(|other| other == camera);
        let name = match camera {
            KeyboardCamera::Right => "Right",
            KeyboardCamera::Left => "Left",
            KeyboardCamera::High => "High",
            KeyboardCamera::Front => "Front",
        };
        // The last one stays, so there is nothing to click.
        let can_turn = !is_on || own.camera.has_several();
        (name, is_on, can_turn.then(|| tell(Message::Turn(camera))))
    });
    let cameras = column![
        label("Pictures From", SANS_MEDIUM, XS, tokens.muted),
        segments(tokens, cameras, Length::Fill),
    ];
    let locale_picker = select(
        tokens,
        "Locale / Language",
        locale_choices(studio, own),
        Some(&own.locale),
        |locale| tell(Message::Locale(locale)),
    );
    let styles = studio.keyset.styles.iter();
    let styles = styles.map(|style| Choice::new(Some(style.name.clone()), &style.name));
    let fills = std::iter::once(Choice::new(None, "Error")).chain(styles);
    let fill = select(
        tokens,
        "Seats Without a Cap",
        fills.collect(),
        Some(&own.fill),
        |style| tell(Message::Fill(style)),
    );
    let hint = match &own.fill {
        None => "A problem to solve before an export",
        Some(_) => "Fusio makes up a cap in this style",
    };
    column![
        section_header(tokens, "Placement Rules", None),
        locale_picker,
        cameras.spacing(4),
        column![fill, label(hint, SANS, XS, tokens.subtle)].spacing(4),
        kits(studio, own),
        swaps(studio, own),
    ]
    .spacing(8)
    .into()
}

/// A line in a frame with others.
fn framed<'a>(
    tokens: &'static Tokens,
    rows: impl IntoIterator<Item = Element<'a, app::Message>>,
) -> Element<'a, app::Message> {
    container(Column::with_children(rows))
        .padding([3, 0])
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

/// The kits that dress it, the first choice first, and those that do not.
fn kits<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let last = own.kits.len().saturating_sub(1);
    let rows = own.kits.iter().enumerate().map(|(n, kit)| {
        let is_there = studio.keyset.kits.iter().any(|own| own.id == *kit);
        let ink = if is_there { tokens.ink } else { tokens.error };
        let name = container(label(kit, MONO, XS, ink)).width(Length::Fill);
        let row = row![
            label((n + 1).to_string(), MONO_MEDIUM, XS, tokens.brand),
            name.clip(true),
            sign(tokens, "↑", (n > 0).then(|| tell(Message::Earlier(n)))),
            sign(tokens, "↓", (n < last).then(|| tell(Message::Later(n)))),
            sign(tokens, "×", Some(tell(Message::LeaveOut(kit.clone())))),
        ];
        let row = row.spacing(4).align_y(alignment::Vertical::Center);
        container(row)
            .padding(iced::padding::left(10).right(5).top(1).bottom(1))
            .into()
    });
    let others = studio.keyset.kits.iter();
    let others = others.filter(|kit| !own.kits.contains(&kit.id));
    let others = others.map(|kit| {
        let press = tell(Message::Use(kit.id.clone()));
        tag_button(tokens, format!("+ {}", kit.id), Some(press))
    });
    let others: Vec<_> = others.collect();
    let others = (!others.is_empty()).then(|| tags(others));
    column![
        label("Kit Priority", SANS_MEDIUM, XS, tokens.muted),
        framed(tokens, rows),
        others,
    ]
    .spacing(6)
    .into()
}

/// The legends whose caps are from another kit first.
fn swaps<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let title = label("Swap Overrides", SANS_MEDIUM, XS, tokens.muted);
    let more = match studio.boards.swap {
        None => link(tokens, "+ Swap", tell(Message::OfferSwap(true))),
        Some(_) => link(tokens, "Cancel", tell(Message::OfferSwap(false))),
    };
    let title = row![title, space::horizontal(), more];
    let rows = own.swap.iter().map(|(legend, kit)| {
        let words = container(label(format!("{legend} → {kit}"), MONO, XS, tokens.ink));
        let drop = sign(tokens, "×", Some(tell(Message::Unswap(legend.to_owned()))));
        let row = row![words.width(Length::Fill).clip(true), drop];
        let row = row.spacing(4).align_y(alignment::Vertical::Center);
        container(row)
            .padding(iced::padding::left(10).right(5).top(1).bottom(1))
            .into()
    });
    let rows = (!own.swap.is_empty()).then(|| framed(tokens, rows));
    let new = studio.boards.swap.as_ref();
    let new = new.map(|new| new_swap(studio, own, new.legend.as_deref()));
    let hint = (own.swap.is_empty() && new.is_none()).then(|| {
        label(
            "None: every cap goes by the order of the kits",
            SANS,
            XS,
            tokens.subtle,
        )
    });
    column![title, rows, new, hint].spacing(6).into()
}

/// The choice of a legend of this keyboard, and then of a kit that has it.
fn new_swap<'a>(
    studio: &'a Studio,
    own: &'a Placement,
    legend: Option<&str>,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let seats = studio.boards.seats.as_ref().map(|seats| &seats.0[..]);
    let legends = seats.unwrap_or_default().iter();
    let mut known = BTreeSet::new();
    let legends = legends
        .flat_map(|seat| &seat.report.accepts)
        .filter(|legend| !own.swap.contains(legend) && known.insert(legend.as_str()))
        .map(|legend| Choice::new(legend.clone(), legend));
    let chosen = legend.map(str::to_owned);
    let legends = list_or(
        tokens,
        "Legend",
        legends.collect(),
        chosen.as_ref(),
        |legend| tell(Message::SwapLegend(legend)),
    );
    let kits = studio.keyset.kits.iter();
    let has = |kit: &&fusio_core::kit::kit::Kit| {
        let mut keys = kit.keys.iter();
        legend.is_some_and(|legend| keys.any(|key| key.legend == legend))
    };
    let with: Vec<_> = kits.filter(has).collect();
    let kits = with.iter().map(|kit| Choice::new(kit.id.clone(), &kit.id));
    let words = match (legend, with.is_empty()) {
        (None, _) => Some("Which legend, and from which kit first?"),
        (Some(_), true) => Some("No kit has a key with this legend"),
        (Some(_), false) => None,
    };
    let kits = list_or(tokens, "Kit", kits.collect(), None, |kit| {
        tell(Message::SwapTo(kit))
    });
    let row = row![legends, label("→", MONO, XS, tokens.subtle), kits];
    let row = row.spacing(6).align_y(alignment::Vertical::Center);
    let words = words.map(|words| label(words, SANS, XS, tokens.subtle));
    column![row, words].spacing(4).into()
}

// ----------------------------------------------------------------------------- the layout, its case

fn layout_and_case<'a>(studio: &'a Studio, own: &'a Placement) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let title = section_header(tokens, "Layout & Case", None);
    if let LayoutRef::Example(board) = &own.layout {
        return column![title, built_in(studio, own, &board.layout())]
            .spacing(10)
            .into();
    }
    let Some((path, layout)) = studio.own_layout() else {
        let words = text(format!("{} is not there or cannot be read.", own.layout));
        let words = words.font(SANS).size(SM).color(tokens.error);
        return column![title, words].spacing(10).into();
    };
    let has_case = layout.case != Some(CaseEntry::None);
    let can_paint_case = has_case && !leans_too_far(layout);
    let options = case_options(layout);
    let angle = field(
        studio,
        "Typing Angle",
        Field::TypingAngle,
        layout.typing_angle_deg.to_string(),
        "deg",
    );
    let hex = effective_case_hex(studio, own, options.colour);
    let swatch_btn = button(chip(tokens, colour(hex), 22.0))
        .padding(0)
        .on_press(tell(Message::ToggleCasePicker))
        .style(|_, _| button::Style::default());
    let paint = column![
        label("Case Colour", SANS_MEDIUM, XS, tokens.muted),
        row![field_of_colour(studio, hex), swatch_btn]
            .spacing(6)
            .align_y(alignment::Vertical::Center),
    ];
    let paint = can_paint_case.then(|| container(paint.spacing(4)).width(Length::Fill));
    let default_hex = case_colour(options.colour);
    let picker = (can_paint_case && studio.boards.case_picker.is_open())
        .then(|| case_swatch_picker(studio, own, default_hex));
    let split = has_case.then(|| {
        toggle_row(
            tokens,
            "Split case",
            "A case round each half of a split keyboard",
            options.split,
            tell(Message::Split(!options.split)),
        )
    });
    let case = toggle_row(
        tokens,
        "Case",
        "Fusio makes it round the keys",
        has_case,
        tell(Message::Case(!has_case)),
    );
    let too_far = leans_too_far(layout).then(|| {
        note(
            "It leans too far for a case, which can have 0 to 15 degrees.",
            tokens.warn,
            tokens.warn_soft,
        )
    });
    let keyset = studio.project.now().keyset.as_deref();
    let others = keyset
        .into_iter()
        .flat_map(|keyset| keyset.placements.iter());
    let on_it = |of: &Placement| matches!(&of.layout, LayoutRef::File(file) if file == path);
    let shared = others.filter(|(_, of)| on_it(of)).count() > 1;
    let shared = shared.then(|| {
        note(
            "Another keyboard is on this layout, and changes with it.",
            tokens.brand,
            tokens.brand_soft,
        )
    });
    column![
        title,
        shared,
        row![angle, paint].spacing(8),
        picker,
        too_far,
        case,
        split
    ]
    .spacing(10)
    .into()
}

fn field_of_colour(studio: &Studio, hex: HexColour) -> Element<'_, app::Message> {
    entry(studio, Field::CaseColour, hex.to_string(), "")
}

/// The colour of a case that says nothing about it is the usual one.
fn case_colour(own: Option<HexColour>) -> HexColour {
    own.unwrap_or_else(|| Design::default().colour)
}

/// Effective case hex taking `Placement.case` override into account first.
fn effective_case_hex(
    studio: &Studio,
    own: &Placement,
    layout_hex: Option<HexColour>,
) -> HexColour {
    match &own.case {
        Some(ColourRef::Hex(hex)) => *hex,
        Some(ColourRef::Name(name)) => studio
            .seen()
            .and_then(|s| s.colour(name))
            .map_or_else(|| case_colour(layout_hex), |c| c.hex),
        None => case_colour(layout_hex),
    }
}

/// Inline palette swatch picker writing `Placement.case` in 1 Undo step (works for built-in too).
fn case_swatch_picker<'a>(
    studio: &'a Studio,
    own: &'a Placement,
    layout_default: HexColour,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let usual_row = list_row(
        tokens,
        row![
            chip(tokens, colour(layout_default), 16.0),
            label("Usual (layout default)", SANS_MEDIUM, SM, tokens.ink),
            space::horizontal(),
            label(layout_default.to_string(), MONO, MONO_SMALL, tokens.subtle),
        ]
        .spacing(6)
        .align_y(alignment::Vertical::Center),
        [5, 8],
        own.case.is_none(),
        tell(Message::SetBoardCase(None)),
    );
    let mut rows = vec![usual_row];
    if let Some(default_seen) = studio.project.now().keyset.as_deref().and_then(|ks| {
        fusio_studio::colourways::Seen::of(ks, fusio_core::kit::keyset::DEFAULT_COLOURWAY)
    }) {
        for name in default_seen.colours() {
            if let Some(c) = studio
                .seen()
                .and_then(|s| s.colour(name))
                .or_else(|| default_seen.colour(name))
            {
                let is_on = matches!(&own.case, Some(ColourRef::Name(n)) if n == name);
                rows.push(list_row(
                    tokens,
                    row![
                        chip(tokens, colour(c.hex), 16.0),
                        label(name, SANS_MEDIUM, SM, tokens.ink),
                        space::horizontal(),
                        label(c.hex.to_string(), MONO, MONO_SMALL, tokens.subtle),
                    ]
                    .spacing(6)
                    .align_y(alignment::Vertical::Center),
                    [5, 8],
                    is_on,
                    tell(Message::SetBoardCase(Some(ColourRef::Name(
                        name.to_owned(),
                    )))),
                ));
            }
        }
    }
    container(Column::with_children(rows).spacing(2))
        .padding(6)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.brand_line, SMALL),
            ..container::Style::default()
        })
        .into()
}

/// What a built-in layout says, with a clickable Case Colour swatch that sets `Placement.case`
/// directly without copying the built-in file.
fn built_in<'a>(
    studio: &'a Studio,
    own: &'a Placement,
    layout: &LayoutFile,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let options = case_options(layout);
    let angle = format!("{}°", layout.typing_angle_deg);
    let hex = effective_case_hex(studio, own, options.colour);
    let label_text = match &own.case {
        Some(ColourRef::Name(name)) => name.clone(),
        _ => hex.to_string(),
    };
    let swatch_row = row![
        chip(tokens, colour(hex), 16.0),
        container(label(label_text, MONO, MONO_SMALL, tokens.ink))
            .width(Length::Fill)
            .clip(true),
        label(
            if studio.boards.case_picker.is_open() {
                "▴"
            } else {
                "▾"
            },
            SANS,
            XS,
            tokens.muted
        ),
    ]
    .spacing(6)
    .align_y(alignment::Vertical::Center);
    let case_btn = button(swatch_row)
        .width(Length::Fill)
        .padding(iced::padding::horizontal(8).vertical(6))
        .on_press(tell(Message::ToggleCasePicker))
        .style(move |_, status| {
            let hot = status == button::Status::Hovered;
            button::Style {
                background: Some(if hot { tokens.hover } else { tokens.elevated }.into()),
                border: line(
                    if studio.boards.case_picker.is_open() {
                        tokens.brand
                    } else {
                        tokens.border
                    },
                    SMALL,
                ),
                text_color: tokens.ink,
                ..button::Style::default()
            }
        });
    let case_field = column![
        label("Case Colour", SANS_MEDIUM, XS, tokens.muted),
        case_btn,
    ]
    .spacing(4)
    .width(Length::Fill);
    let default_hex = case_colour(options.colour);
    let picker = studio
        .boards
        .case_picker
        .is_open()
        .then(|| case_swatch_picker(studio, own, default_hex));
    let case = if options.split {
        "It has a case round each half."
    } else {
        "It has one case."
    };
    let about = format!(
        "{case} Click Case Colour above to override for this placement, or copy the layout to edit \
         typing angle and split geometry."
    );
    column![
        row![fixed(tokens, "Typing Angle", angle), case_field].spacing(8),
        picker,
        text(about).font(SANS).size(XS).color(tokens.subtle),
        secondary(tokens, "Copy to layouts/", tell(Message::Copy)),
    ]
    .spacing(10)
    .into()
}

// ----------------------------------------------------------------------------- the lines round seats

/// What the lines round seats mean, of those that are on this keyboard. Nothing if there are none.
fn signs(studio: &Studio) -> Option<Element<'_, app::Message>> {
    /// How a seat fares, whether pictures show that, its name, and what it means. Where it makes no
    /// difference whether they do, they do here.
    type Meaning = (SeatStatus, bool, &'static str, &'static str);
    const ALL: [Meaning; 6] = [
        (
            SeatStatus::AsDesigned,
            true,
            "As designed",
            "Without a line. A click leads to its key.",
        ),
        (
            SeatStatus::AsDesigned,
            false,
            "As designed, not shown",
            "The kits have the right cap. Pictures have another one, or none.",
        ),
        (
            SeatStatus::CouldFit,
            true,
            "Could fit",
            "It has a cap with another legend than the keyboard.",
        ),
        (
            SeatStatus::CouldFit,
            false,
            "Could fit, not shown",
            "A cap could go there. Pictures only have it if the layout accepts its legend.",
        ),
        (
            SeatStatus::WrongRow,
            true,
            "Wrong row",
            "The right legend, sculpted for another row. It does not count.",
        ),
        (
            SeatStatus::Missing,
            true,
            "Missing",
            "No kit has a cap that could go there.",
        ),
    ];
    let tokens = studio.tokens;
    let seats = &studio.boards.seats.as_ref()?.0;
    let sign = |status, is_shown| Sign::of(tokens, status, is_shown);
    let there: BTreeSet<(SeatStatus, bool)> = seats
        .iter()
        .map(|seat| (seat.status(), seat.is_shown() || !seat.status().fits()))
        .collect();
    if !there.iter().any(|own| sign(own.0, own.1).is_some()) {
        return None;
    }
    let all = ALL.iter();
    let rows = all.filter(|(status, is_shown, ..)| there.contains(&(*status, *is_shown)));
    let rows = rows.map(|(status, is_shown, name, about)| {
        let sign = sign(*status, *is_shown);
        let sample = canvas(Sample {
            tokens,
            sign,
            has_cap: *status != SeatStatus::Missing && *is_shown,
        });
        let ink = sign.map_or(tokens.ok, |sign| sign.ink);
        let words = column![
            label(*name, SANS_SEMIBOLD, XS, ink),
            text(*about).font(SANS).size(XS).color(tokens.muted),
        ];
        row![sample.width(26).height(26), words.spacing(1)]
            .spacing(10)
            .into()
    });
    let rows = Column::with_children(rows).spacing(10);
    let title = section_header(tokens, "What the Lines Mean", None);
    Some(column![title, rows].spacing(8).into())
}

fn locale_badge_info(studio: &Studio, loc: &LocaleRef) -> (Tone, String) {
    match loc {
        LocaleRef::Builtin(iso) => (Tone::Ok, iso.code().to_owned()),
        LocaleRef::File(path) => {
            if studio.project.locked().any(|p| p == path) {
                return (Tone::Error, format!("{path} (broken)"));
            }
            match studio.project.now().locales.get(path) {
                Some(file) => {
                    let tag = if file.name.trim().is_empty() {
                        path.clone()
                    } else {
                        file.name.clone()
                    };
                    (Tone::Ok, tag)
                }
                None => (Tone::Error, format!("{path} (missing)")),
            }
        }
    }
}

fn locale_choices(studio: &Studio, own: &Placement) -> Vec<Choice<Option<LocaleRef>>> {
    let draft = studio.project.now();
    let mut choices = vec![Choice::new(None, "Default (US / layout native)")];
    for &iso in IsoLocale::ALL {
        choices.push(Choice::new(
            Some(LocaleRef::Builtin(iso)),
            format!("{} ({})", iso.title(), iso.code()),
        ));
    }
    for (path, file) in &draft.locales {
        let display = if studio.project.locked().any(|p| p == path) {
            format!("{path} (broken)")
        } else if file.name.trim().is_empty() {
            path.clone()
        } else {
            format!("{} ({path})", file.name)
        };
        choices.push(Choice::new(Some(LocaleRef::File(path.clone())), display));
    }
    if let Some(LocaleRef::File(path)) = &own.locale
        && !draft.locales.contains_key(path)
    {
        let status = if studio.project.locked().any(|p| p == path) {
            "broken"
        } else {
            "missing"
        };
        choices.push(Choice::new(
            Some(LocaleRef::File(path.clone())),
            format!("{path} ({status})"),
        ));
    }
    choices
}

#[cfg(test)]
mod tests {
    use fusio_core::kit::iso::IsoLocale;
    use fusio_core::layout::ExampleBoard;
    use fusio_core::schema::{LocaleFile, LocaleRef, NameMap, SchemaVersion};
    use fusio_studio::edit::Edit;
    use fusio_studio::watch::Change;

    use super::*;
    use crate::app::{self, Tab};
    use crate::boards::{Message as BoardsMessage, tell};
    use crate::testing::{copy, opened_in, settle, window};
    use crate::theme::DARK;

    #[test]
    fn missing_and_broken_custom_locale_show_error_badge_and_fallback_picker_choice() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        studio.change(app::Message::Go(Tab::Boards));
        studio.change(tell(BoardsMessage::AddExample(ExampleBoard::TklIso)));
        settle(&mut studio);

        // Create and save a valid custom locale file, and assign it to the board.
        let path = "locales/ro.json".to_owned();
        let mut keys = NameMap::default();
        keys.insert("[".to_owned(), "key:ă Ă".to_owned());
        studio.change(app::Message::Edit(Edit::SetLocale {
            path: path.clone(),
            locale: LocaleFile {
                schema: None,
                schema_version: SchemaVersion,
                name: "Romanian".to_owned(),
                base: IsoLocale::Iso,
                keys,
            },
        }));
        studio.change(tell(BoardsMessage::Locale(Some(LocaleRef::File(
            path.clone(),
        )))));
        settle(&mut studio);
        assert!(studio.finish());

        // Valid custom locale renders in Tone::Ok with its display name.
        let own = studio.own_board().unwrap().1;
        let loc = own.locale.as_ref().unwrap();
        assert_eq!(
            locale_badge_info(&studio, loc),
            (Tone::Ok, "Romanian".to_owned())
        );

        // Corrupt the custom locale file on disk -> Tone::Error badge + fallback choice.
        std::fs::write(folder.path().join(&path), "{").unwrap();
        studio.change(app::Message::Follow(Change::Files(vec![path.clone()])));
        settle(&mut studio);
        let own = studio.own_board().unwrap().1;
        let loc = own.locale.as_ref().unwrap();
        assert_eq!(
            locale_badge_info(&studio, loc),
            (Tone::Error, "locales/ro.json (broken)".to_owned())
        );
        let choices = locale_choices(&studio, own);
        assert!(
            choices
                .iter()
                .any(|c| c.value == Some(LocaleRef::File(path.clone()))
                    && c.name == "locales/ro.json (broken)"),
            "broken locale must have a fallback picker choice: {choices:?}"
        );
        assert!(window(&studio).find("locales/ro.json (broken)").is_ok());

        // Delete the custom locale file on disk -> Tone::Error badge + missing fallback choice.
        std::fs::remove_file(folder.path().join(&path)).unwrap();
        studio.change(app::Message::Follow(Change::Files(vec![path.clone()])));
        settle(&mut studio);
        let own = studio.own_board().unwrap().1;
        let loc = own.locale.as_ref().unwrap();
        assert_eq!(
            locale_badge_info(&studio, loc),
            (Tone::Error, "locales/ro.json (missing)".to_owned())
        );
        let choices = locale_choices(&studio, own);
        assert!(
            choices
                .iter()
                .any(|c| c.value == Some(LocaleRef::File(path.clone()))
                    && c.name == "locales/ro.json (missing)"),
            "missing locale must have a fallback picker choice: {choices:?}"
        );
        assert!(window(&studio).find("locales/ro.json (missing)").is_ok());
    }
}
