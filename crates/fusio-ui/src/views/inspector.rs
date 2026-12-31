//! The inspector: whatever is selected, or else the kit that is worked on and the keyset.

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::kit::kit::{Key, Kit};
use fusio_core::material::InkProcess;
use fusio_core::profile::{CapShape, Homing, ProfileId, SculptRow};
use fusio_core::schema::{ColourRef, KeyHoming, KeysetFile};
use fusio_core::surface::legends::ModifierForm;
use fusio_core::surface::novelties::BundledNovelty;
use fusio_studio::colourways::Seen;
use fusio_studio::edit::{Edit, KeyChange};
use fusio_studio::spatial::KeyAt;
use fusio_studio::typography::takes_form;
use iced::widget::{Column, column, container, row, scrollable, space, text};
use iced::{Element, Length, alignment};

use super::compare;
use crate::app::{BoardIsolation, Message, MoveDestination, Shown, Studio};
use crate::components::{
    ALT, COMMAND, Choice, Tone, badge_mono, card, danger, field, hairline, label, note, primary,
    secondary, section_header, segments, select, thin_scrollbar, toggle_row,
};
use crate::theme::{MD, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, Tokens, XS};
use crate::typing::Field;

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let compares = studio.shown == Shown::Compare;
    let content = match studio.selected[..] {
        _ if compares => compare::inspector(studio),
        [] => of_keyset(studio),
        [only] => of_key(studio, only),
        _ => of_keys(studio),
    };
    let content = container(content).padding(iced::padding::horizontal(16).top(14).bottom(10));
    let content = thin_scrollbar(tokens, scrollable(content).height(Length::Fill));
    let deeds = if compares {
        compare::deeds(studio)
    } else {
        None
    };
    let deeds =
        deeds.map(|deeds| container(deeds).padding(iced::padding::horizontal(16).bottom(10)));
    column![content, deeds, footer(studio, file(studio))].into()
}

/// The file that is worked on among kits and colours.
pub fn file(studio: &Studio) -> &str {
    match studio.shown {
        Shown::Compare => KEYSET_FILE,
        _ => studio.kit().map_or(KEYSET_FILE, |kit| &kit.file),
    }
}

/// Whether everything is saved, and what else there is to know.
pub fn footer<'a>(studio: &'a Studio, file: &'a str) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let (state, ink) = if studio.unsaved.is_some() {
        ("● Not saved", tokens.error)
    } else if studio.project.locked().any(|locked| locked == file) {
        ("● Locked", tokens.warn)
    } else if studio.is_changed() {
        ("● Saving", tokens.warn)
    } else {
        ("● Saved", tokens.ok)
    };
    let bad = [&studio.unsaved, &studio.refused].into_iter().flatten();
    let bad = bad.map(|why| note(why, tokens.error, tokens.error_soft));
    let news = studio.news.iter();
    let news = news.map(|what| note(what, tokens.brand, tokens.brand_soft));
    let notes = Column::with_children(bad.chain(news)).spacing(6);
    let file = container(label(file, MONO, MONO_SMALL, tokens.subtle));
    let file = file.align_right(Length::Fill).clip(true);
    let footer = row![label(state, MONO, MONO_SMALL, ink), file].spacing(10);
    let footer = column![notes, hairline(tokens), footer].spacing(10);
    let footer = container(footer).padding(iced::padding::horizontal(16).bottom(14));
    footer.into()
}

fn heading<'a>(
    tokens: &'static Tokens,
    title: impl Into<String>,
    path: impl Into<String>,
    about: String,
) -> Element<'a, Message> {
    let title = container(label(title.into(), SANS_SEMIBOLD, MD, tokens.ink));
    let title = row![
        title.width(Length::Fill).clip(true),
        badge_mono(tokens, Tone::Brand, path),
    ];
    let about = label(about, MONO, XS, tokens.muted);
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    column![title, about, space().height(4), hairline(tokens)]
        .spacing(6)
        .into()
}

/// The value that all of some keys have, if it is the same.
fn common<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|other| other == first).then_some(first)
}

fn units(value: f64) -> String {
    format!("{value:.2}")
}

pub fn capital(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

pub fn profile_name(profile: ProfileId) -> &'static str {
    match profile {
        ProfileId::Cherry => "Cherry",
        ProfileId::Sa => "SA",
    }
}

fn shape_name(shape: CapShape) -> &'static str {
    match shape {
        CapShape::Plain => "Plain",
        CapShape::Convex => "Convex",
        CapShape::Stepped => "Stepped",
        CapShape::Iso => "ISO Enter",
        CapShape::BigEnter => "Big-Ass Enter",
        CapShape::Releg => "Relegendable",
    }
}

/// The rows that a profile has.
fn rows(profile: ProfileId) -> Vec<Choice<SculptRow>> {
    let rows = SculptRow::ALL.iter().copied();
    let rows = rows.filter(|row| profile.profile().row(*row).is_some());
    rows.map(|row| Choice::new(row, row.as_str())).collect()
}

/// Another shape for keys, with the size that it has if there is only one.
fn into_shape(profile: ProfileId, shape: CapShape, was: Option<CapShape>) -> KeyChange {
    let only = |shape: CapShape| {
        profile
            .profile()
            .l_shape(shape)
            .map(fusio_core::profile::design::LShape::size)
    };
    let was_l = was.is_some_and(|was| only(was).is_some());
    let size = only(shape).map(|[w, h]| (Some(w), Some(h)));
    let (w, h) = size.unwrap_or((None, was_l.then_some(1.0)));
    KeyChange {
        shape: Some(Some(shape)),
        w,
        h,
        ..KeyChange::default()
    }
}

// ---------------------------------------------------------------------------------------- keys

/// What one key and several have alike.
struct Keys<'a> {
    studio: &'a Studio,
    keys: Vec<(KeyAt, &'a Kit, &'a Key)>,
}

impl<'a> Keys<'a> {
    fn of(studio: &'a Studio) -> Self {
        let keys = studio.selected.iter().map(|&at| {
            let (kit, key) = studio.key(at);
            (at, kit, key)
        });
        Self {
            studio,
            keys: keys.collect(),
        }
    }

    fn common<T: PartialEq>(&self, of: impl Fn(&Key) -> T) -> Option<T> {
        common(self.keys.iter().map(|(_, _, key)| of(key)))
    }

    /// The message that changes all of them.
    fn change(&self, change: KeyChange) -> Message {
        Message::Edit(Edit::ChangeKeys {
            keys: self.studio.selected_keys(),
            change,
        })
    }

    fn row(&self) -> Element<'a, Message> {
        let own = self.common(|key| key.cap.row());
        let keys = self.studio.selected_keys();
        select(
            self.studio.tokens,
            "Sculpt Row",
            rows(self.studio.keyset.profile),
            own.as_ref(),
            change_of(keys, |row| KeyChange {
                row: Some(row),
                ..KeyChange::default()
            }),
        )
    }

    fn shape(&self) -> Element<'a, Message> {
        let own = self.common(|key| key.cap.shape());
        let shapes = CapShape::ALL.iter().copied();
        let shapes = shapes
            .map(|shape| Choice::new(shape, shape_name(shape)))
            .collect();
        let profile = self.studio.keyset.profile;
        let keys = self.studio.selected_keys();
        let into = move |shape| into_shape(profile, shape, own);
        select(
            self.studio.tokens,
            "Shape",
            shapes,
            own.as_ref(),
            change_of(keys, into),
        )
    }

    fn style(&self) -> Element<'a, Message> {
        let name = |colour: &fusio_core::schema::ResolvedColour| {
            colour
                .name
                .clone()
                .unwrap_or_else(|| colour.hex.to_string())
        };
        let styles = self.studio.keyset.styles.iter().map(|style| {
            let colours = format!("{} / {}", name(&style.cap), name(&style.inks.legend.colour));
            Choice::new(style.name.clone(), format!("{} ({colours})", style.name))
        });
        let own = self.common(|key| key.style.name.clone());
        let keys = self.studio.selected_keys();
        select(
            self.studio.tokens,
            "Style",
            styles.collect(),
            own.as_ref(),
            change_of(keys, |style| KeyChange {
                style: Some(style),
                ..KeyChange::default()
            }),
        )
    }

    fn homing(&self) -> Element<'a, Message> {
        let entries = self.keys.iter().map(|(at, _, _)| {
            let entry = self.studio.entry(*at);
            entry.and_then(|entry| entry.homing)
        });
        // `Some(None)`: none of them says anything, and all have what is usual.
        let own: Option<Option<KeyHoming>> = common(entries);
        let usual = match self.common(|key| key.cap.homing()).flatten() {
            Some(usual) if own == Some(None) => format!("{} (default)", capital(usual.as_str())),
            _ => "None (default)".to_owned(),
        };
        let profile = self.studio.keyset.profile.profile();
        let has = |homing: &KeyHoming| match Option::<Homing>::from(*homing) {
            Some(Homing::Scoop) | None => true,
            Some(homing) => profile.bump(homing).is_some(),
        };
        let others = KeyHoming::ALL.iter().copied().filter(has);
        let others = others.map(|own| Choice::new(Some(own), capital(own.as_str())));
        let choices = std::iter::once(Choice::new(None, usual)).chain(others);
        let keys = self.studio.selected_keys();
        select(
            self.studio.tokens,
            "Homing Mark",
            choices.collect(),
            own.as_ref(),
            change_of(keys, |homing| KeyChange {
                homing: Some(homing),
                ..KeyChange::default()
            }),
        )
    }

    fn window(&self) -> Element<'a, Message> {
        let is_on = self.common(|key| key.cap.window()) == Some(true);
        let change = KeyChange {
            window: Some(!is_on),
            ..KeyChange::default()
        };
        toggle_row(
            self.studio.tokens,
            "Clear indicator window",
            "Acrylic insert on front wall",
            is_on,
            self.change(change),
        )
    }

    /// The form of those that can have one, if there are any: the others stay as they are.
    fn form(&self) -> Option<Element<'a, Message>> {
        let studio = self.studio;
        let keyset = studio.project.now().keyset.as_deref()?;
        let able = self.keys.iter().filter_map(|(at, kit, _)| {
            let entry = studio.entry(*at)?;
            let form = entry.form.unwrap_or(kit.options.mods);
            takes_form(keyset, entry).then(|| (at.in_file(&studio.keyset), form))
        });
        let (able, forms): (Vec<_>, Vec<_>) = able.unzip();
        if able.is_empty() {
            return None;
        }
        let own = common(forms.into_iter());
        let tokens = studio.tokens;
        let forms = form_choices().map(|(name, form)| {
            let change = KeyChange {
                form: Some(Some(form)),
                ..KeyChange::default()
            };
            let edit = Edit::ChangeKeys {
                keys: able.clone(),
                change,
            };
            (name, own == Some(form), Some(Message::Edit(edit)))
        });
        let form = column![
            label("Modifier Form", SANS_MEDIUM, XS, tokens.muted),
            segments(tokens, forms, Length::Fill),
        ];
        Some(form.spacing(4).into())
    }

    fn novelty(&self) -> Element<'a, Message> {
        let entries = self.keys.iter().map(|(at, _, _)| {
            let entry = self.studio.entry(*at);
            entry.and_then(|entry| Some(entry.art.as_ref()?.name.clone()))
        });
        let own: Option<Option<String>> = common(entries);
        let bundled = BundledNovelty::ALL
            .iter()
            .map(|art| art.as_str().to_owned());
        let names = self.studio.novelties.iter().cloned().chain(bundled);
        let names = names.map(|name| Choice::new(Some(name.clone()), name));
        let choices = std::iter::once(Choice::new(None, "None")).chain(names);
        let keys = self.studio.selected_keys();
        select(
            self.studio.tokens,
            "Novelty",
            choices.collect(),
            own.as_ref(),
            change_of(keys, |art: Option<String>| {
                // A novelty prints instead of the legend, in no form of it.
                let form = art.is_some().then_some(None);
                KeyChange {
                    art: Some(art.map(Into::into)),
                    form,
                    ..KeyChange::default()
                }
            }),
        )
    }
}

/// The message for a choice that changes these keys.
fn change_of<T>(
    keys: Vec<fusio_studio::edit::KeyRef>,
    change: impl Fn(T) -> KeyChange,
) -> impl Fn(T) -> Message {
    move |chosen| {
        Message::Edit(Edit::ChangeKeys {
            keys: keys.clone(),
            change: change(chosen),
        })
    }
}

fn form_choices() -> [(&'static str, ModifierForm); 3] {
    [
        ("Text", ModifierForm::Text),
        ("Icon", ModifierForm::Icon),
        ("Both", ModifierForm::Both),
    ]
}

fn of_key(studio: &Studio, at: KeyAt) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let (kit, key) = studio.key(at);
    let keys = Keys::of(studio);
    let rotation = format!("{:.1}", key.rotation_deg);
    let geometry = column![
        section_header(tokens, "Cap Geometry", None),
        row![
            field(studio, "X Pos", Field::KeyX, units(key.rect.x0), "u"),
            field(studio, "Y Pos", Field::KeyY, units(key.rect.y0), "u"),
            field(studio, "Rotation", Field::Rotation, rotation, "deg"),
        ]
        .spacing(6),
        row![
            field(studio, "Width", Field::Width, units(key.cap.width()), "u"),
            field(
                studio,
                "Height",
                Field::Height,
                units(key.cap.height()),
                "u"
            ),
        ]
        .spacing(8),
        row![keys.row(), keys.shape()].spacing(8),
        keys.homing(),
        keys.window(),
    ];
    let look = column![
        section_header(tokens, "Style & Legend", None),
        keys.style(),
        field(
            studio,
            "Legend (id or text:…)",
            Field::Legend,
            &key.legend,
            ""
        ),
        keys.form(),
        keys.novelty(),
    ];
    let path = format!("{}.{}", kit.id, key.path());
    let title = heading(tokens, &key.legend, path, key.cap.to_string());
    column![
        title,
        kit_membership(studio),
        geometry.spacing(8),
        look.spacing(8),
        deeds(studio)
    ]
    .spacing(10)
    .into()
}

fn of_keys(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keys = Keys::of(studio);
    let count = keys.keys.len();
    let title = heading(
        tokens,
        format!("{count} keys"),
        "selection",
        "Changes go to all of them".into(),
    );
    let geometry = column![
        section_header(tokens, "Cap Geometry", None),
        row![keys.row(), keys.shape()].spacing(8),
        keys.homing(),
        keys.window(),
    ];
    let look = column![
        section_header(tokens, "Style & Legend", None),
        keys.style(),
        keys.form(),
        keys.novelty(),
    ];
    column![
        title,
        kit_membership(studio),
        geometry.spacing(8),
        look.spacing(8),
        deeds(studio)
    ]
    .spacing(10)
    .into()
}

/// Kit membership selector, auto-tidy switch, and live per-board coverage impact preview.
fn kit_membership(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let current_kit = common(
        studio
            .selected
            .iter()
            .map(|at| studio.key(*at).0.id.clone()),
    );
    let selected_dest = studio
        .move_target
        .clone()
        .or_else(|| current_kit.clone().map(MoveDestination::Kit));

    let mut choices: Vec<Choice<MoveDestination>> = studio
        .keyset
        .kits
        .iter()
        .map(|k| {
            let display = if k.name.is_empty() { &k.id } else { &k.name };
            Choice::new(
                MoveDestination::Kit(k.id.clone()),
                format!("{display} ({} caps)", k.keys.len()),
            )
        })
        .collect();
    choices.push(Choice::new(MoveDestination::NewKit, "+ New kit…"));

    let current_for_cb = current_kit.clone();
    let picker = select(
        tokens,
        "Belongs to Kit",
        choices,
        selected_dest.as_ref(),
        move |dest| {
            let is_same = matches!(&dest, MoveDestination::Kit(id) if current_for_cb.as_deref() == Some(id.as_str()));
            if is_same {
                Message::SetMoveTarget(None)
            } else {
                Message::SetMoveTarget(Some(dest))
            }
        },
    );

    let tidy = toggle_row(
        tokens,
        "Auto-tidy both kits",
        "Closes source gaps, packs destination",
        studio.kitting.auto_tidy_on_move,
        Message::SetAutoTidy(!studio.kitting.auto_tidy_on_move),
    );

    // Show live coverage impact when a move destination is staged OR when board isolation is active.
    let preview_dest = studio.move_target.clone().or_else(|| {
        matches!(studio.isolation, Some(BoardIsolation::BoardOnly(_)))
            .then_some(MoveDestination::NewKit)
    });
    let impact_card = preview_dest
        .filter(|_| !studio.keyset.placements.is_empty())
        .map(|dest| coverage_impact_card(studio, &dest));

    column![
        section_header(tokens, "Kit Membership", None),
        picker,
        tidy,
        impact_card,
    ]
    .spacing(8)
    .into()
}

fn coverage_impact_card<'a>(studio: &'a Studio, dest: &MoveDestination) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let target_id = match dest {
        MoveDestination::Kit(id) => id.as_str(),
        MoveDestination::NewKit => "__new_kit__",
    };
    let dest_label = match dest {
        MoveDestination::Kit(id) => studio
            .keyset
            .kits
            .iter()
            .find(|k| k.id == *id)
            .map_or(id.as_str(), |k| k.name.as_str())
            .to_owned(),
        MoveDestination::NewKit => match &studio.isolation {
            Some(BoardIsolation::BoardOnly(board)) => format!("{} Extras", capital(board)),
            _ => "New Kit".to_owned(),
        },
    };
    let impacts = fusio_studio::kitting::move_impact(&studio.keyset, &studio.selected, target_id);
    let rows = impacts.into_iter().map(|impact| {
        if impact.regressed() {
            column![
                row![
                    label(impact.board, MONO, XS, tokens.ink),
                    space::horizontal(),
                    label(format!("+ {dest_label}"), MONO, MONO_SMALL, tokens.brand),
                ]
                .align_y(alignment::Vertical::Center),
                text(format!(
                    "{dest_label} is auto-added to this placement so renders stay complete"
                ))
                .font(SANS)
                .size(XS)
                .color(tokens.muted),
            ]
            .spacing(2)
            .into()
        } else {
            row![
                label(impact.board, MONO, XS, tokens.muted),
                space::horizontal(),
                label("✓ 100% ok", MONO, MONO_SMALL, tokens.ok),
            ]
            .align_y(alignment::Vertical::Center)
            .into()
        }
    });
    let inner = column![
        label("COVERAGE IMPACT OF MOVING", SANS_SEMIBOLD, XS, tokens.muted),
        Column::with_children(rows).spacing(5),
    ]
    .spacing(6);
    container(inner)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| card(tokens.canvas, tokens.divider))
        .into()
}

/// What can be done with keys.
fn deeds(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let move_btn = studio.move_target.clone().map(|dest| {
        let n = studio.selected.len();
        primary(
            tokens,
            format!("Move {n} Cap{}", if n == 1 { "" } else { "s" }),
            "",
            Some(Message::MoveSelectedTo(dest)),
        )
    });
    let deeds = row![
        move_btn,
        secondary(tokens, "Duplicate", Message::Duplicate),
        space::horizontal(),
        danger(tokens, "Delete", Message::Delete),
    ]
    .spacing(6);
    container(deeds).padding(iced::padding::top(4)).into()
}

// ------------------------------------------------------------------------- the kit and the keyset

fn of_keyset(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keyset = &studio.keyset;
    let caps: usize = keyset.kits.iter().map(|kit| kit.keys.len()).sum();
    let about = format!("{} kits · {caps} caps", keyset.kits.len());
    let title = heading(tokens, &keyset.name, "keyset.json", about);
    let own = studio.project.now().keyset.as_deref();
    let parts = own.map(|own| column![keyset_fields(studio, own), kit_fields(studio)].spacing(10));
    let hints = [
        "Click or draw a box to select keys".to_owned(),
        format!("Shift adds, {ALT} lets keys go anywhere"),
        "Wheel zooms, middle button moves".to_owned(),
        "Arrows move by the grid, with Shift by 1u".to_owned(),
        format!("{COMMAND} D copies, Delete deletes"),
        format!("{COMMAND} Z undoes, {COMMAND} 0 fits"),
    ];
    let hints = hints.map(|hint| label(hint, SANS, XS, tokens.subtle).into());
    column![
        title,
        parts,
        space().height(2),
        Column::with_children(hints).spacing(4)
    ]
    .spacing(10)
    .into()
}

fn keyset_fields<'a>(studio: &'a Studio, own: &'a KeysetFile) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let profiles = ProfileId::ALL.iter().copied();
    let profiles = profiles
        .map(|profile| Choice::new(profile, profile_name(profile)))
        .collect();
    let usual = format!("{} (default)", own.profile.profile().bottom_row);
    let bottom = rows(own.profile).into_iter();
    let bottom = bottom.map(|row| Choice::new(Some(row.value), row.name));
    let bottom = std::iter::once(Choice::new(None, usual)).chain(bottom);
    let profile = own.profile;
    let seen = studio.seen();
    let backdrops = seen.into_iter().flat_map(Seen::colours);
    let backdrops = backdrops.map(|name| Choice::new(ColourRef::Name(name.to_owned()), name));
    let backdrop = seen.map_or(&own.backdrop, Seen::backdrop);
    let hex = match backdrop {
        ColourRef::Hex(hex) => Some(Choice::new(backdrop.clone(), hex.to_string())),
        ColourRef::Name(_) => None,
    };
    column![
        section_header(tokens, "Keyset", None),
        field(studio, "Name", Field::KeysetName, &own.name, ""),
        row![
            select(tokens, "Profile", profiles, Some(&own.profile), |profile| {
                // The bottom row that one profile has may be none of the other's.
                Message::Edit(Edit::SetProfile {
                    profile,
                    bottom_row: None,
                })
            }),
            select(
                tokens,
                "Bottom Row",
                bottom.collect(),
                Some(&own.bottom_row),
                move |row| {
                    Message::Edit(Edit::SetProfile {
                        profile,
                        bottom_row: row,
                    })
                }
            ),
        ]
        .spacing(8),
        row![
            select(
                tokens,
                "Backdrop",
                backdrops.chain(hex).collect(),
                Some(backdrop),
                |colour| Message::Edit(Edit::SetBackdrop(colour)),
            ),
            field(studio, "Margin", Field::Margin, units(own.margin), "u"),
        ]
        .spacing(8),
    ]
    .spacing(8)
    .into()
}

fn kit_fields(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let files = &studio.project.now().kits;
    let kit = studio
        .kit()
        .and_then(|kit| Some((kit, files.get(&kit.id)?)));
    let Some((kit, own)) = kit else {
        return space().into();
    };
    let forms = form_choices().map(|(name, form)| {
        let options = fusio_core::schema::LegendOptions {
            mods: form,
            ..own.legends.clone()
        };
        let edit = Edit::SetKitLegends {
            id: kit.id.clone(),
            options,
        };
        (name, own.legends.mods == form, Some(Message::Edit(edit)))
    });
    let title = format!("Kit · {}", kit.id);
    column![
        section_header(tokens, &title, Some(kit.keys.len())),
        field(studio, "Name", Field::KitName, &own.name, ""),
        row![
            field(studio, "X on Sheet", Field::KitX, units(kit.at.x), "u"),
            field(studio, "Y on Sheet", Field::KitY, units(kit.at.y), "u"),
        ]
        .spacing(8),
        column![
            label("Modifiers print as", SANS_MEDIUM, XS, tokens.muted),
            segments(tokens, forms, Length::Fill),
        ]
        .spacing(4),
        row![
            secondary(tokens, "Select all", Message::SelectKit(studio.kit)),
            space::horizontal(),
            danger(
                tokens,
                "Delete kit",
                Message::Edit(Edit::DeleteKit(kit.id.clone()))
            ),
        ],
    ]
    .spacing(8)
    .into()
}

/// What a process is called.
pub fn process_name(process: InkProcess) -> &'static str {
    process.as_str()
}
