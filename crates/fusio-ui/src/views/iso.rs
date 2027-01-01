//! Views for the composable ISO / international kit builder and Custom Locale Editor panel.

use fusio_core::kit::iso::{ISO_SEATS, IsoBundle, IsoLocale, IsoMods};
use fusio_core::profile::SculptRow;
use iced::widget::{Column, Row, button, column, container, row, space, text, text_input};
use iced::{Element, Length, alignment};

use super::panels::{centred, frame, title};
use crate::app::{Message, Studio};
use crate::components::{
    Choice, Tone, badge, badge_mono, ghost, hairline, input_style, label, link, named, note,
    primary, secondary, section_header, segments, select, toggle_row,
};
use crate::iso::{
    CUSTOM_LEGEND_ID, CUSTOM_NAME_ID, CustomLocaleEditor, KIT_NAME_ID, Message as IsoMsg,
    keyset_legends, tell,
};
use crate::theme::{
    BASE, MONO, MONO_MEDIUM, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, TINY, Tokens,
    XS, line,
};

/// Render the ISO Kit Builder or Custom Locale Editor inside the overlay panel frame.
pub fn view(studio: &Studio, room: Option<f32>) -> Element<'_, Message> {
    if let Some(editor) = &studio.iso.custom_editor {
        custom_locale_view(studio, editor, room)
    } else {
        builder_view(studio, room)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "ISO builder panel brings together bundle chips, locale grid, custom locales and kit options"
)]
fn builder_view(studio: &Studio, room: Option<f32>) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let iso = &studio.iso;
    let draft = studio.project.now();
    let plan = iso.plan(studio);
    let refused = studio
        .refused
        .as_deref()
        .map(|why| note(why, tokens.error, tokens.error_soft));

    // 1. Quick multi-region bundles
    let bundle_chips: Vec<Element<'_, Message>> = IsoBundle::ALL
        .iter()
        .copied()
        .map(|bundle| {
            let is_on = iso.has_bundle(bundle);
            pill_btn(
                tokens,
                bundle.title().to_owned(),
                is_on,
                tell(IsoMsg::Bundle(bundle)),
            )
        })
        .collect();
    let clear_link = iso
        .has_selection()
        .then(|| link(tokens, "Clear", tell(IsoMsg::ClearSelection)));
    let bundles_head = row![
        label("QUICK BUNDLES", SANS_SEMIBOLD, XS, tokens.muted),
        space::horizontal(),
        clear_link,
    ]
    .align_y(alignment::Vertical::Center);
    let bundles_row = Row::with_children(bundle_chips)
        .spacing(6)
        .wrap()
        .vertical_spacing(5);

    // 2. Built-in locales multi-select grid (3 columns)
    let mut locale_cards: Vec<Element<'_, Message>> = Vec::with_capacity(IsoLocale::ALL.len());
    for &locale in IsoLocale::ALL {
        let is_on = iso.selected.contains(&locale);
        let delta_label = if is_on {
            "Selected".to_owned()
        } else {
            let (added, shared) = iso.locale_delta(studio, locale);
            if added == 0 {
                if shared > 0 {
                    format!("{shared} shared")
                } else {
                    "covered".to_owned()
                }
            } else if shared > 0 {
                format!("+{added} · {shared} shared")
            } else {
                format!("+{added} caps")
            }
        };
        let delta_ink = if is_on { tokens.brand } else { tokens.subtle };
        let top = row![
            label(
                locale.code(),
                MONO_MEDIUM,
                XS,
                if is_on { tokens.brand } else { tokens.ink }
            ),
            space::horizontal(),
            label(delta_label, MONO, TINY, delta_ink),
        ]
        .align_y(alignment::Vertical::Center);
        let card_body = column![top, label(locale.title(), SANS, TINY, tokens.muted)].spacing(2);
        locale_cards.push(selectable_card(
            tokens,
            card_body.into(),
            is_on,
            tell(IsoMsg::ToggleLocale(locale)),
        ));
    }
    let locales_grid = card_grid(locale_cards, 3);

    // 3. Project custom locales (`locales/*.json`) + Custom Locale button
    let custom_rows: Vec<Element<'_, Message>> = draft
        .locales
        .iter()
        .map(|(path, file)| {
            let is_on = iso.custom_paths.contains(path);
            let title_text = if file.name.trim().is_empty() {
                path.clone()
            } else {
                file.name.clone()
            };
            let sub = format!(
                "{path} · base {} · {} overrides",
                file.base.code(),
                file.keys.len()
            );
            let toggle = selectable_card(
                tokens,
                column![
                    label(title_text, SANS_MEDIUM, XS, tokens.ink),
                    label(sub, MONO, TINY, tokens.subtle),
                ]
                .spacing(2)
                .into(),
                is_on,
                tell(IsoMsg::ToggleCustom(path.clone())),
            );
            row![
                container(toggle).width(Length::Fill),
                secondary(tokens, "Edit", tell(IsoMsg::OpenEditCustom(path.clone()))),
            ]
            .spacing(6)
            .align_y(alignment::Vertical::Center)
            .into()
        })
        .collect();
    let custom_head = row![
        label("CUSTOM LOCALES", SANS_SEMIBOLD, XS, tokens.muted),
        space::horizontal(),
        link(tokens, "+ Custom Locale…", tell(IsoMsg::OpenNewCustom)),
    ]
    .align_y(alignment::Vertical::Center);
    let custom_body: Element<'_, Message> = if custom_rows.is_empty() {
        label(
            "Need Romanian, Latvian, Colemak-ISO, or any other layout? Create a custom locale in locales/.",
            SANS,
            XS,
            tokens.subtle,
        )
        .into()
    } else {
        Column::with_children(custom_rows).spacing(4).into()
    };

    // 4. Mode, ISO modifiers, deduplication, destination & placements
    let can_full = iso.total_selected() == 1;
    let mode_segments = segments(
        tokens,
        [
            ("Add-on kit", !iso.full, Some(tell(IsoMsg::FullMode(false)))),
            (
                "Full ISO board (88)",
                iso.full,
                can_full.then_some(tell(IsoMsg::FullMode(true))),
            ),
        ],
        Length::Fill,
    );
    let mods_section = (!iso.full).then(|| {
        let choices = [
            (
                "None",
                iso.iso_mods == IsoMods::None,
                Some(tell(IsoMsg::Mods(IsoMods::None))),
            ),
            (
                "Basic (Enter, Shift, AltGr)",
                iso.iso_mods == IsoMods::Basic,
                Some(tell(IsoMsg::Mods(IsoMods::Basic))),
            ),
            (
                "Both (Accent + Mod Enter)",
                iso.iso_mods == IsoMods::Both,
                Some(tell(IsoMsg::Mods(IsoMods::Both))),
            ),
        ];
        column![
            label("Physical ISO Modifiers", SANS_MEDIUM, XS, tokens.muted),
            segments(tokens, choices, Length::Fill),
        ]
        .spacing(4)
    });

    let mut dest_choices = vec![Choice::new(None, "Create a new kit")];
    for kit in &studio.keyset.kits {
        dest_choices.push(Choice::new(
            Some(kit.id.clone()),
            format!("Append into {} ({} caps)", kit.name, kit.keys.len()),
        ));
    }
    let dest_picker = select(
        tokens,
        "Destination",
        dest_choices,
        Some(&iso.into_kit),
        |dest| tell(IsoMsg::Destination(dest)),
    );

    let suggested_name = plan
        .as_ref()
        .map_or_else(|| "ISO".to_owned(), |p| p.kit.name.clone());
    let name_field = iso.into_kit.is_none().then(|| {
        let input = text_input(&suggested_name, &iso.kit_name)
            .id(iced::widget::Id::new(KIT_NAME_ID))
            .on_input(|s| tell(IsoMsg::KitName(s)))
            .on_submit(tell(IsoMsg::Commit))
            .font(SANS)
            .size(BASE)
            .padding([6, 8])
            .style(move |_, status| input_style(tokens, status, true));
        named(tokens, "Kit Name (optional)", input)
    });

    let only_missing_row: Element<'_, Message> = if iso.full {
        text("Full ISO board includes all 88 keys without deduplicating against existing kits.")
            .font(SANS)
            .size(XS)
            .color(tokens.subtle)
            .into()
    } else {
        toggle_row(
            tokens,
            "Only missing caps",
            "Skip caps already supplied by your existing kits",
            iso.only_missing,
            tell(IsoMsg::OnlyMissing(!iso.only_missing)),
        )
    };
    let placements_toggle = toggle_row(
        tokens,
        "Add localized board placement(s)",
        "Adds a TKL ISO board per selected locale so coverage & previews show immediately",
        iso.add_placements,
        tell(IsoMsg::AddPlacements(!iso.add_placements)),
    );

    // 5. Summary & commit CTA
    let (summary_text, can_commit, cta_label) = match &plan {
        None => (
            "Pick one or more bundles or locales above.".to_owned(),
            false,
            "Add ISO Kit".to_owned(),
        ),
        Some(p) if p.kit.keys.is_empty() => (
            format!(
                "All {} caps are already in your set.",
                p.total_before_dedupe
            ),
            false,
            "Already Covered".to_owned(),
        ),
        Some(p) => {
            let n = p.kit.keys.len();
            let skipped = if p.duplicates_skipped > 0 {
                format!(" · {} already in set skipped", p.duplicates_skipped)
            } else {
                String::new()
            };
            let action = if iso.into_kit.is_some() {
                format!("Append {n} Caps")
            } else {
                format!("Add ISO Kit ({n} caps)")
            };
            (format!("{n} unique caps{skipped}"), true, action)
        }
    };

    let head = row![
        title(tokens, "ISO & International Kits"),
        space::horizontal(),
        ghost(tokens, "Close", Some(Message::ClosePanel)),
    ];
    let body = column![
        refused,
        column![bundles_head, bundles_row].spacing(6),
        hairline(tokens),
        section_header(
            tokens,
            "Built-in European Locales",
            Some(IsoLocale::ALL.len())
        ),
        locales_grid,
        hairline(tokens),
        column![custom_head, custom_body].spacing(6),
        hairline(tokens),
        mode_segments,
        mods_section,
        row![
            container(dest_picker).width(Length::Fill),
            name_field.map(|f| container(f).width(Length::Fill)),
        ]
        .spacing(8),
        only_missing_row,
        placements_toggle,
    ]
    .spacing(10);

    let footer = row![
        label(summary_text, MONO, MONO_SMALL, tokens.muted),
        space::horizontal(),
        primary(
            tokens,
            cta_label,
            "",
            can_commit.then(|| tell(IsoMsg::Commit)),
        ),
    ];

    frame(
        tokens,
        centred(head, 8.0),
        body.into(),
        centred(footer, 8.0),
        room,
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "custom locale editor shows name/base, R1-R4 physical seat grid, and per-seat legend editor"
)]
fn custom_locale_view<'a>(
    studio: &'a Studio,
    editor: &'a CustomLocaleEditor,
    room: Option<f32>,
) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let legends = keyset_legends(&studio.project);
    let target_path = editor.target_path_for(&studio.project);
    let invalid_seats = editor.invalid_seats(legends);
    let build_result = editor.build(&studio.project);
    let can_save = build_result.is_ok();
    let build_error = build_result.err().map(|why| error_banner(tokens, why));
    let refused = studio
        .refused
        .as_deref()
        .map(|why| note(why, tokens.error, tokens.error_soft));
    let name_valid = !editor.name.trim().is_empty()
        && (editor.editing_path.is_some()
            || fusio_core::files::unfit(&editor.file_stem()).is_none());

    let name_input = text_input("e.g. Romanian, Latvian, Colemak-ISO", &editor.name)
        .id(iced::widget::Id::new(CUSTOM_NAME_ID))
        .on_input(|s| tell(IsoMsg::CustomName(s)))
        .font(SANS)
        .size(BASE)
        .padding([6, 8])
        .style(move |_, status| input_style(tokens, status, name_valid));

    let base_choices: Vec<Choice<IsoLocale>> = IsoLocale::ALL
        .iter()
        .copied()
        .map(|loc| Choice::new(loc, format!("{} ({})", loc.title(), loc.code())))
        .collect();
    let base_picker = select(
        tokens,
        "Inherits from Base Locale",
        base_choices,
        Some(&editor.base),
        |loc| tell(IsoMsg::CustomBase(loc)),
    );

    // Group ISO_SEATS by row R1..R4
    let mut row_sections: Vec<Element<'a, Message>> = Vec::new();
    for sculpt_row in [SculptRow::R1, SculptRow::R2, SculptRow::R3, SculptRow::R4] {
        let seats: Vec<Element<'a, Message>> = ISO_SEATS
            .iter()
            .filter(|s| s.row == sculpt_row)
            .map(|seat| {
                let is_selected = editor.seat == seat.id;
                let is_overridden = editor.keys.contains_key(seat.id);
                let is_invalid = invalid_seats.contains_key(seat.id);
                let shown = editor.effective_legend(seat.id);
                let display = shown
                    .strip_prefix("key:")
                    .or_else(|| shown.strip_prefix("text:"))
                    .unwrap_or(shown);
                let ink = if is_invalid {
                    tokens.error
                } else if is_selected {
                    tokens.brand
                } else if is_overridden {
                    tokens.ok
                } else {
                    tokens.ink
                };
                button(
                    column![
                        label(seat.id, MONO, TINY, tokens.subtle),
                        label(display, SANS_MEDIUM, XS, ink),
                    ]
                    .spacing(1)
                    .align_x(alignment::Horizontal::Center),
                )
                .padding([4, 6])
                .on_press(tell(IsoMsg::CustomSeat(seat.id.to_owned())))
                .style(move |_, status| {
                    let ground = if is_invalid {
                        tokens.error_soft
                    } else if is_selected {
                        tokens.brand_soft
                    } else if status == button::Status::Hovered {
                        tokens.hover
                    } else {
                        tokens.elevated
                    };
                    let edge = if is_invalid {
                        tokens.error
                    } else if is_selected {
                        tokens.brand
                    } else if is_overridden {
                        tokens.ok
                    } else {
                        tokens.divider
                    };
                    button::Style {
                        background: Some(ground.into()),
                        border: line(edge, SMALL),
                        ..button::Style::default()
                    }
                })
                .into()
            })
            .collect();
        let row_line = row![
            container(label(sculpt_row.as_str(), MONO_MEDIUM, TINY, tokens.muted)).width(22),
            Row::with_children(seats)
                .spacing(4)
                .wrap()
                .vertical_spacing(4),
        ]
        .spacing(6)
        .align_y(alignment::Vertical::Center);
        row_sections.push(row_line.into());
    }

    let base_leg = editor.base_legend(&editor.seat);
    let is_overridden = editor.keys.contains_key(&editor.seat);
    let warning = CustomLocaleEditor::legend_warning(&editor.legend_input, legends);
    let legend_input = text_input(base_leg, &editor.legend_input)
        .id(iced::widget::Id::new(CUSTOM_LEGEND_ID))
        .on_input(|s| tell(IsoMsg::CustomLegend(s)))
        .font(MONO)
        .size(BASE)
        .padding([6, 8])
        .style(move |_, status| input_style(tokens, status, warning.is_none()));
    let reset_btn =
        is_overridden.then(|| secondary(tokens, "Reset to base", tell(IsoMsg::CustomClearSeat)));
    let warn_note = warning.map(|w| note(w, tokens.warn, tokens.warn_soft));

    let seat_editor = container(
        column![
            row![
                label(
                    format!("Seat {}", editor.seat),
                    SANS_SEMIBOLD,
                    SM,
                    tokens.ink
                ),
                badge_mono(tokens, Tone::Neutral, format!("base: {base_leg}")),
                space::horizontal(),
                reset_btn,
            ]
            .spacing(6)
            .align_y(alignment::Vertical::Center),
            named(
                tokens,
                "Legend (standard, key:base shift [altgr], or text:…)",
                legend_input
            ),
            warn_note,
            text("Examples: Ü · 2 \" @ · key:ă Ă · key:2 \" € · text:Ș")
                .font(SANS)
                .size(TINY)
                .color(tokens.subtle),
        ]
        .spacing(6),
    )
    .padding(10)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(tokens.canvas.into()),
        border: line(tokens.divider, SMALL),
        ..container::Style::default()
    });

    let head = row![
        ghost(tokens, "← Back", Some(tell(IsoMsg::CloseCustom))),
        title(tokens, "Custom ISO Locale"),
        space::horizontal(),
        badge_mono(tokens, Tone::Brand, target_path),
    ];
    let body = column![
        refused,
        row![
            container(named(tokens, "Locale Name", name_input)).width(Length::Fill),
            container(base_picker).width(Length::Fill),
        ]
        .spacing(8),
        section_header(
            tokens,
            "Physical ISO Seats (click a key to override)",
            Some(editor.keys.len())
        ),
        Column::with_children(row_sections).spacing(6),
        seat_editor,
        build_error,
    ]
    .spacing(10);

    let footer = row![
        badge(
            tokens,
            Tone::Neutral,
            format!("{} overrides", editor.keys.len())
        ),
        space::horizontal(),
        ghost(tokens, "Cancel", Some(tell(IsoMsg::CloseCustom))),
        primary(
            tokens,
            "Save Locale",
            "",
            can_save.then(|| tell(IsoMsg::SaveCustom)),
        ),
    ];

    frame(
        tokens,
        centred(head, 8.0),
        body.into(),
        centred(footer, 8.0),
        room,
    )
}

fn error_banner<'a>(tokens: &'static Tokens, words: String) -> Element<'a, Message> {
    let content = text(words).font(SANS).size(XS).color(tokens.error);
    container(content)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(tokens.error_soft.into()),
            border: line(tokens.error.scale_alpha(0.35), SMALL),
            ..container::Style::default()
        })
        .into()
}

fn pill_btn<'a>(
    tokens: &'static Tokens,
    text_label: String,
    is_on: bool,
    press: Message,
) -> Element<'a, Message> {
    button(label(
        text_label,
        SANS_MEDIUM,
        XS,
        if is_on { tokens.brand } else { tokens.ink },
    ))
    .padding([4, 10])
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
}

fn selectable_card<'a>(
    tokens: &'static Tokens,
    content: Element<'a, Message>,
    is_on: bool,
    press: Message,
) -> Element<'a, Message> {
    button(content)
        .padding([6, 8])
        .width(Length::Fill)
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
                border: line(if is_on { tokens.brand } else { tokens.divider }, SMALL),
                text_color: tokens.ink,
                ..button::Style::default()
            }
        })
        .into()
}

fn card_grid<'a>(cards: Vec<Element<'a, Message>>, columns: usize) -> Element<'a, Message> {
    let mut iter = cards.into_iter().peekable();
    let mut rows = Vec::new();
    while iter.peek().is_some() {
        let mut chunk: Vec<Element<'a, Message>> = iter.by_ref().take(columns).collect();
        chunk.resize_with(columns, || space::horizontal().into());
        rows.push(Row::with_children(chunk).spacing(6).into());
    }
    Column::with_children(rows).spacing(6).into()
}
