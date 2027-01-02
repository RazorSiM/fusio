//! Unified 3-tab "Add a Kit" panel: **From Boards | Regional ISO | Presets**.

use fusio_core::kit::compose::KeyCategory;
use fusio_core::kit::iso::IsoLocale;
use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::ExampleBoard;
use fusio_core::schema::LocaleRef;
use fusio_studio::keyboards::BoardFamily;
use iced::widget::{Column, Row, button, column, container, row, scrollable, space, text_input};
use iced::{Element, Length, alignment};

use super::inspector::profile_name;
use super::panels::{about_preset, centred, frame, title};
use crate::app::{Message, Studio};
use crate::components::{
    Choice, Tone, badge_mono, ghost, hairline, input_style, label, link, list_row, note, primary,
    segments, select, thin_scrollbar, toggle_row,
};
use crate::kit_builder::{BUILDER_KIT_NAME_ID, BUILDER_SEARCH_ID, Message as BuilderMsg, tell};
use crate::panel::AddKitTab;
use crate::theme::{
    BASE, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, TINY, Tokens, XS, line,
};

/// Render the unified 3-tab Add a Kit overlay panel.
pub fn view(studio: &Studio, tab: AddKitTab, room: Option<f32>) -> Element<'_, Message> {
    if tab == AddKitTab::RegionalIso
        && let Some(editor) = &studio.iso.custom_editor
    {
        return super::iso::custom_locale_view(studio, editor, room);
    }

    let tokens = studio.tokens;
    let tabs = segments(
        tokens,
        [
            (
                "From Boards",
                tab == AddKitTab::FromBoards,
                Some(tell(BuilderMsg::Tab(AddKitTab::FromBoards))),
            ),
            (
                "Regional ISO",
                tab == AddKitTab::RegionalIso,
                Some(tell(BuilderMsg::Tab(AddKitTab::RegionalIso))),
            ),
            (
                "Presets",
                tab == AddKitTab::Presets,
                Some(tell(BuilderMsg::Tab(AddKitTab::Presets))),
            ),
        ],
        Length::Shrink,
    );
    let head = row![
        title(tokens, "Add a Kit"),
        space::horizontal(),
        tabs,
        ghost(tokens, "Close", Some(Message::ClosePanel)),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center);

    let (body, footer) = match tab {
        AddKitTab::FromBoards => from_boards_parts(studio),
        AddKitTab::RegionalIso => super::iso::builder_parts(studio),
        AddKitTab::Presets => presets_parts(studio),
    };

    frame(tokens, centred(head, 8.0), body, footer, room)
}

#[expect(
    clippy::too_many_lines,
    reason = "From Boards tab brings together search, 9-family filter, board chips, categories, dedupe, style and destination"
)]
fn from_boards_parts(studio: &Studio) -> (Element<'_, Message>, Element<'_, Message>) {
    let tokens = studio.tokens;
    let builder = &studio.kit_builder;
    let plan = builder.plan(studio);
    let refused = studio
        .refused
        .as_deref()
        .map(|why| note(why, tokens.error, tokens.error_soft));

    // 1. Search & 9-family filter strip
    let search_input = text_input("Search 64 boards (tkl, alice, split, 40…)", &builder.search)
        .id(iced::widget::Id::new(BUILDER_SEARCH_ID))
        .on_input(|s| tell(BuilderMsg::Search(s)))
        .font(SANS)
        .size(BASE)
        .padding([6, 8])
        .style(move |_, status| input_style(tokens, status, true));

    let mut family_pills: Vec<Element<'_, Message>> =
        Vec::with_capacity(BoardFamily::ALL.len() + 1);
    family_pills.push(pill_btn(
        tokens,
        format!("All ({})", ExampleBoard::ALL.len()),
        builder.family_filter.is_none(),
        tell(BuilderMsg::FamilyFilter(None)),
    ));
    for family in BoardFamily::ALL {
        let count_in_family = builder
            .boards
            .iter()
            .filter(|&&b| BoardFamily::of(b) == family)
            .count();
        let text_label = if count_in_family > 0 {
            format!("{} ({count_in_family})", family.short_label())
        } else {
            family.short_label().to_owned()
        };
        family_pills.push(pill_btn(
            tokens,
            text_label,
            builder.family_filter == Some(family),
            tell(BuilderMsg::FamilyFilter(Some(family))),
        ));
    }
    let family_row = Row::with_children(family_pills)
        .spacing(5)
        .wrap()
        .vertical_spacing(4);

    // 2. Visible boards grid (wrapped chips)
    let visible_boards = builder.visible_boards();

    let clear_link =
        (!builder.boards.is_empty()).then(|| link(tokens, "Clear", tell(BuilderMsg::ClearBoards)));
    let boards_head = row![
        label(
            format!("BOARDS ({} SELECTED)", builder.boards.len()),
            SANS_SEMIBOLD,
            XS,
            tokens.muted
        ),
        space::horizontal(),
        clear_link,
    ]
    .align_y(alignment::Vertical::Center);

    let boards_body: Element<'_, Message> = if visible_boards.is_empty() {
        label(
            "No curated boards match your search.",
            SANS,
            XS,
            tokens.subtle,
        )
        .into()
    } else {
        let chips = visible_boards.into_iter().map(|board| {
            let is_on = builder.boards.contains(&board);
            let seats = board.layout().seats.len();
            let text_label = if is_on {
                format!("✓ {} ({seats})", board.as_str())
            } else {
                format!("{} ({seats})", board.as_str())
            };
            pill_btn(
                tokens,
                text_label,
                is_on,
                tell(BuilderMsg::ToggleBoard(board)),
            )
        });
        let chips_flow = Row::with_children(chips)
            .spacing(5)
            .wrap()
            .vertical_spacing(4);
        let padded = container(chips_flow).padding(iced::padding::right(10));
        container(thin_scrollbar(tokens, scrollable(padded)))
            .max_height(200)
            .into()
    };

    // 3. Optional ISO locale selector (for physical ISO boards)
    let mut locale_choices = vec![Choice::new(None, "US-ISO (default)")];
    for &loc in IsoLocale::ALL {
        if loc != IsoLocale::Iso {
            locale_choices.push(Choice::new(
                Some(LocaleRef::Builtin(loc)),
                format!("{} — {}", loc.code(), loc.title()),
            ));
        }
    }
    for (path, file) in &studio.project.now().locales {
        let title_text = if file.name.trim().is_empty() {
            path.clone()
        } else {
            format!("{} ({path})", file.name)
        };
        locale_choices.push(Choice::new(Some(LocaleRef::File(path.clone())), title_text));
    }
    let locale_picker = select(
        tokens,
        "ISO Locale (ISO boards only)",
        locale_choices,
        Some(&builder.locale),
        |loc| tell(BuilderMsg::Locale(loc)),
    );

    // 4. Key category toggles (with live counts when boards are selected)
    let cat_counts = plan
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .map(|built| &built.category_counts);
    let cat_pills = KeyCategory::ALL.iter().copied().map(|cat| {
        let is_on = builder.categories.contains(&cat);
        let text_label = match cat_counts.and_then(|m| m.get(&cat).copied()) {
            Some(n) if is_on => format!("{} ({n})", cat.label()),
            _ => cat.label().to_owned(),
        };
        pill_btn(
            tokens,
            text_label,
            is_on,
            tell(BuilderMsg::ToggleCategory(cat)),
        )
    });
    let categories_section = column![
        label("CATEGORIES", SANS_SEMIBOLD, XS, tokens.muted),
        Row::with_children(cat_pills)
            .spacing(6)
            .wrap()
            .vertical_spacing(4),
    ]
    .spacing(4);

    // 5. Dedupe toggle, style override, destination & name
    let dedupe_toggle = segments(
        tokens,
        [
            (
                "Don't duplicate",
                builder.dedupe,
                Some(tell(BuilderMsg::Dedupe(true))),
            ),
            (
                "Duplicate",
                !builder.dedupe,
                Some(tell(BuilderMsg::Dedupe(false))),
            ),
        ],
        Length::Fill,
    );

    let mut style_choices = vec![Choice::new(None, "Auto (alpha / mod / accent)")];
    for style in &studio.keyset.styles {
        style_choices.push(Choice::new(Some(style.name.clone()), style.name.clone()));
    }
    let style_picker = select(
        tokens,
        "Style",
        style_choices,
        Some(&builder.style_override),
        |style| tell(BuilderMsg::StyleOverride(style)),
    );

    let dest_picker = destination_picker(studio);

    let default_name = plan
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .map_or_else(|| "Custom Kit".to_owned(), |p| p.kit.name.clone());
    let name_field = builder.into_kit.is_none().then(|| {
        let input = text_input(&default_name, &builder.kit_name)
            .id(iced::widget::Id::new(BUILDER_KIT_NAME_ID))
            .on_input(|s| tell(BuilderMsg::KitName(s)))
            .on_submit(tell(BuilderMsg::Commit))
            .font(SANS)
            .size(BASE)
            .padding([6, 8])
            .style(move |_, status| input_style(tokens, status, true));
        column![
            label("Kit Name (optional)", SANS_MEDIUM, XS, tokens.muted),
            input
        ]
        .spacing(4)
    });

    let placements_toggle = toggle_row(
        tokens,
        "Add board placements",
        "Also add selected boards to Boards & Coverage",
        builder.add_placements,
        tell(BuilderMsg::AddPlacements(!builder.add_placements)),
    );

    let body = column![
        refused,
        search_input,
        family_row,
        column![boards_head, boards_body].spacing(5),
        hairline(tokens),
        categories_section,
        dedupe_toggle,
        row![
            container(style_picker).width(Length::Fill),
            container(locale_picker).width(Length::Fill),
        ]
        .spacing(8),
        row![
            container(dest_picker).width(Length::Fill),
            name_field.map(|f| container(f).width(Length::Fill)),
        ]
        .spacing(8),
        placements_toggle,
    ]
    .spacing(9);

    let (summary_text, can_commit, cta_label) = match &plan {
        None if builder.boards.is_empty() => (
            "Pick one or more keyboards above.".to_owned(),
            false,
            "Build Kit".to_owned(),
        ),
        None => (
            "Enable at least one category.".to_owned(),
            false,
            "Build Kit".to_owned(),
        ),
        Some(Err(why)) => (why.clone(), false, "Cannot Build".to_owned()),
        Some(Ok(p)) if p.kit.keys.is_empty() && p.total_before_dedupe == 0 => (
            "No keys match those categories.".to_owned(),
            false,
            "Empty Kit".to_owned(),
        ),
        Some(Ok(p)) if p.kit.keys.is_empty() => (
            format!(
                "All {} caps are already in your set.",
                p.total_before_dedupe
            ),
            false,
            "Already Covered".to_owned(),
        ),
        Some(Ok(p)) => {
            let n = p.kit.keys.len();
            let skipped = if p.duplicates_skipped > 0 {
                format!(" · {} skipped", p.duplicates_skipped)
            } else {
                String::new()
            };
            let action = if builder.into_kit.is_some() {
                format!("Append {n} Caps")
            } else {
                format!("Create Kit ({n} caps)")
            };
            (format!("{n} unique caps{skipped}"), true, action)
        }
    };

    let footer = row![
        label(summary_text, MONO, MONO_SMALL, tokens.muted),
        space::horizontal(),
        primary(
            tokens,
            cta_label,
            "",
            can_commit.then(|| tell(BuilderMsg::Commit)),
        ),
    ];

    (body.into(), centred(footer, 8.0))
}

fn presets_parts(studio: &Studio) -> (Element<'_, Message>, Element<'_, Message>) {
    let tokens = studio.tokens;
    let only_missing = studio.kitting.preset_only_missing;
    let has_existing = !studio.keyset.kits.is_empty();
    let rows_profile = studio.keyset.rows();
    let refused = studio
        .refused
        .as_deref()
        .map(|why| note(why, tokens.error, tokens.error_soft));

    let mode_toggle = has_existing.then(|| {
        segments(
            tokens,
            [
                (
                    "Don't duplicate (only missing)",
                    only_missing,
                    Some(Message::PresetOnlyMissing(true)),
                ),
                (
                    "Duplicate (full standalone)",
                    !only_missing,
                    Some(Message::PresetOnlyMissing(false)),
                ),
            ],
            Length::Fill,
        )
    });
    let dest_picker = has_existing.then(|| destination_picker(studio));

    let legends = studio.kit_builder.legend_options(&studio.keyset);
    let rows = KitPreset::ALL.iter().map(|&preset| {
        let (name, hint) = about_preset(preset);
        let mut kit = preset.kit_of(rows_profile);
        kit.legends = legends.clone();
        let (badge_el, sub) = if only_missing && has_existing {
            let delta = fusio_studio::kitting::dedupe_preset_keys(&studio.keyset, &kit);
            let badge_el = if delta.unique.is_empty() {
                badge_mono(tokens, Tone::Neutral, "All covered")
            } else {
                badge_mono(tokens, Tone::Ok, format!("+{} new", delta.unique.len()))
            };
            let sub = if delta.duplicates > 0 {
                format!(
                    "{} already in set · {} total",
                    delta.duplicates, delta.total
                )
            } else {
                hint.to_owned()
            };
            (badge_el, sub)
        } else {
            (
                badge_mono(tokens, Tone::Neutral, format!("{} keys", kit.keys.len())),
                hint.to_owned(),
            )
        };
        let top = row![
            label(name, SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
            badge_el,
        ]
        .align_y(alignment::Vertical::Center);
        let content = column![top, label(sub, SANS, XS, tokens.subtle)].spacing(2);
        list_row(tokens, content, [6, 8], false, Message::AddPreset(preset))
    });

    let body = column![
        refused,
        mode_toggle,
        dest_picker,
        Column::with_children(rows).spacing(2),
    ]
    .spacing(8);

    let words = if only_missing && has_existing {
        format!(
            "Only unique {} caps not already in your set are added, auto-packed cleanly.",
            profile_name(studio.keyset.profile)
        )
    } else {
        format!(
            "They are {} caps, in the keyset's own styles.",
            profile_name(studio.keyset.profile)
        )
    };
    let footer = row![label(words, SANS, XS, tokens.subtle)];
    (body.into(), centred(footer, 8.0))
}

fn destination_picker(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let mut dest_choices = vec![Choice::new(None, "Create a new kit")];
    for kit in &studio.keyset.kits {
        dest_choices.push(Choice::new(
            Some(kit.id.clone()),
            format!("Append into {} ({} caps)", kit.name, kit.keys.len()),
        ));
    }
    select(
        tokens,
        "Destination",
        dest_choices,
        Some(&studio.kit_builder.into_kit),
        |dest| tell(BuilderMsg::Destination(dest)),
    )
}

fn pill_btn<'a>(
    tokens: &'static Tokens,
    text_label: String,
    active: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let ink = if active { tokens.ink } else { tokens.muted };
    button(label(text_label, SANS_MEDIUM, TINY, ink))
        .padding([4, 9])
        .on_press(on_press)
        .style(move |_, status| {
            let hot = status == button::Status::Hovered;
            let ground = if active {
                tokens.brand_soft
            } else if hot {
                tokens.hover
            } else {
                tokens.elevated
            };
            button::Style {
                background: Some(ground.into()),
                border: line(
                    if active {
                        tokens.brand_line
                    } else {
                        tokens.divider
                    },
                    SMALL,
                ),
                text_color: ink,
                ..button::Style::default()
            }
        })
        .into()
}
