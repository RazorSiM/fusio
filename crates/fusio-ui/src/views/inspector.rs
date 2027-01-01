//! The inspector: whatever is selected, or else the kit that is worked on and the keyset.

use std::collections::BTreeMap;

use fusio_core::colour::HexColour;
use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::kit::kit::{Key, Kit};
use fusio_core::material::InkProcess;
use fusio_core::profile::{CapShape, Homing, ProfileId, SculptRow};
use fusio_core::schema::{ColourRef, KeyHoming, KeysetFile, LegendOptions};
use fusio_core::surface::legends::standard::script_sample;
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::surface::novelties::BundledNovelty;
use fusio_studio::colourways::Seen;
use fusio_studio::edit::{Edit, KeyChange};
use fusio_studio::spatial::KeyAt;
use fusio_studio::typography::{has_small, script_name, split_graphemes, takes_form, with_script};
use iced::widget::{Column, button, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Length, alignment};

use super::compare;
use crate::app::{
    BoardIsolation, CustomPrintMode, Message, MoveDestination, PrintChoice, SheetMode, Shown,
    Studio, Tab,
};
use crate::components::{
    ALT, COMMAND, Choice, Tone, badge_mono, card, chip, danger, field, hairline, input_style,
    label, link, list_row, note, primary, secondary, section_header, segments, select,
    thin_scrollbar, toggle_row,
};
use crate::icons::colour;
use crate::theme::{
    BASE, MD, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, TINY, Tokens, XS, line,
};
use crate::typing::Field;

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let compares = studio.shown == Shown::Compare;
    let content = match studio.selected[..] {
        _ if compares => compare::inspector(studio),
        [] if studio.selected_case.is_selected() => of_case(studio),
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
        _ if studio.selected_case.is_selected() => KEYSET_FILE,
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

    /// Unified `Prints` block for selected cap(s): visual script/modifier tiles, Latin placement,
    /// `Your own` custom text (1-per-cap or same-on-all), mixed-selection breakdown, and kit sync.
    #[expect(
        clippy::too_many_lines,
        reason = "unified Prints block renders script/modifier tiles, options and custom text"
    )]
    fn prints(&self) -> Element<'a, Message> {
        let studio = self.studio;
        let tokens = studio.tokens;
        let keyset_file = studio.project.now().keyset.as_deref();

        let mut counts: BTreeMap<EffectivePrint, usize> = BTreeMap::new();
        let mut has_override = false;
        let promotable_script = studio.promotable_script_override(&studio.selected);
        let mut active_scripts: Vec<(Script, bool, bool)> = Vec::new();
        let mut mod_capable_count = 0usize;
        let mut mod_able_forms: Vec<ModifierForm> = Vec::new();
        let mut any_scriptable = false;

        for (at, kit, key) in &self.keys {
            let entry = studio.entry(*at);
            if let Some(entry) = entry {
                if entry.prints.is_some() || entry.form.is_some() || entry.art.is_some() {
                    has_override = true;
                }
                if let Some(kf) = keyset_file
                    && {
                        let mut probe = entry.clone();
                        probe.art = None;
                        probe.prints = None;
                        takes_form(kf, &probe)
                    }
                {
                    mod_capable_count += 1;
                    if entry
                        .prints
                        .as_ref()
                        .is_none_or(|p| !p.blank && p.text.is_none())
                        && entry.art.is_none()
                    {
                        mod_able_forms.push(entry.form.unwrap_or(kit.options.mods));
                    }
                }
            }
            if Script::ALL
                .iter()
                .any(|&s| script_sample(&key.legend, s).is_some())
            {
                any_scriptable = true;
            }
            let (eff, script_info) = effective_print(kit, key, entry);
            *counts.entry(eff).or_default() += 1;
            if let Some(info) = script_info {
                active_scripts.push(info);
            }
        }

        let is_mixed = counts.len() > 1;
        let any_mod_capable = mod_capable_count > 0;
        let only_mods =
            mod_capable_count == self.keys.len() && !self.keys.is_empty() && !any_scriptable;
        if only_mods {
            active_scripts.clear();
        }
        let custom_open = studio.custom_print.open;

        let sample_key = (self.keys.len() == 1).then(|| self.keys[0].2.legend.as_str());
        let mod_common = (mod_able_forms.len() == self.keys.len())
            .then(|| common(mod_able_forms.iter().copied()))
            .flatten();
        let mod_mixed = mod_common.is_none() && !mod_able_forms.is_empty();
        let tiles = if only_mods {
            let row1 = row![
                print_tile(
                    tokens,
                    "Aa",
                    "Word",
                    mod_common == Some(ModifierForm::Text),
                    mod_mixed && mod_able_forms.contains(&ModifierForm::Text),
                    Message::SetSelectedPrints(PrintChoice::Modifier(ModifierForm::Text)),
                ),
                print_tile(
                    tokens,
                    "⌘",
                    "Icon",
                    mod_common == Some(ModifierForm::Icon),
                    mod_mixed && mod_able_forms.contains(&ModifierForm::Icon),
                    Message::SetSelectedPrints(PrintChoice::Modifier(ModifierForm::Icon)),
                ),
                print_tile(
                    tokens,
                    "⌘A",
                    "Both",
                    mod_common == Some(ModifierForm::Both),
                    mod_mixed && mod_able_forms.contains(&ModifierForm::Both),
                    Message::SetSelectedPrints(PrintChoice::Modifier(ModifierForm::Both)),
                ),
            ]
            .spacing(4);
            let row2 = row![
                print_tile(
                    tokens,
                    "Abc",
                    "Your own",
                    custom_open || (!is_mixed && counts.contains_key(&EffectivePrint::Custom)),
                    is_mixed && counts.contains_key(&EffectivePrint::Custom),
                    Message::ToggleCustomPrint(!studio.custom_print.open),
                ),
                print_tile(
                    tokens,
                    "—",
                    "Blank",
                    !is_mixed && counts.contains_key(&EffectivePrint::Blank),
                    is_mixed && counts.contains_key(&EffectivePrint::Blank),
                    Message::SetSelectedPrints(PrintChoice::Blank),
                ),
            ]
            .spacing(4);
            column![row1, row2].spacing(4)
        } else {
            let tile_for =
                |eff: EffectivePrint, glyph: String, name: &'static str, msg: Message| {
                    let on = !is_mixed && counts.contains_key(&eff);
                    let partial = is_mixed && counts.contains_key(&eff);
                    print_tile(tokens, glyph, name, on, partial, msg)
                };
            let glyph_for = |script: Script, fallback: &'static str| {
                sample_key
                    .and_then(|l| script_sample(l, script))
                    .filter(|c| !c.is_ascii_punctuation())
                    .map_or_else(|| fallback.to_owned(), |c| c.to_string())
            };
            let row1 = row![
                tile_for(
                    EffectivePrint::Latin,
                    "A".to_owned(),
                    "Latin",
                    Message::SetSelectedPrints(PrintChoice::Latin),
                ),
                tile_for(
                    EffectivePrint::Script(Script::Hangul),
                    glyph_for(Script::Hangul, "한"),
                    "Hangul",
                    Message::SetSelectedPrints(PrintChoice::Script(Script::Hangul)),
                ),
                tile_for(
                    EffectivePrint::Script(Script::Hiragana),
                    glyph_for(Script::Hiragana, "あ"),
                    "Hiragana",
                    Message::SetSelectedPrints(PrintChoice::Script(Script::Hiragana)),
                ),
                tile_for(
                    EffectivePrint::Script(Script::Katakana),
                    glyph_for(Script::Katakana, "ア"),
                    "Katakana",
                    Message::SetSelectedPrints(PrintChoice::Script(Script::Katakana)),
                ),
            ]
            .spacing(4);
            let row2 = row![
                tile_for(
                    EffectivePrint::Script(Script::Cyrillic),
                    glyph_for(Script::Cyrillic, "Ф"),
                    "Cyrillic",
                    Message::SetSelectedPrints(PrintChoice::Script(Script::Cyrillic)),
                ),
                tile_for(
                    EffectivePrint::Script(Script::Greek),
                    glyph_for(Script::Greek, "Ω"),
                    "Greek",
                    Message::SetSelectedPrints(PrintChoice::Script(Script::Greek)),
                ),
                print_tile(
                    tokens,
                    "Abc",
                    "Your own",
                    custom_open || (!is_mixed && counts.contains_key(&EffectivePrint::Custom)),
                    is_mixed && counts.contains_key(&EffectivePrint::Custom),
                    Message::ToggleCustomPrint(!studio.custom_print.open),
                ),
                tile_for(
                    EffectivePrint::Blank,
                    "—".to_owned(),
                    "Blank",
                    Message::SetSelectedPrints(PrintChoice::Blank),
                ),
            ]
            .spacing(4);
            column![row1, row2].spacing(4)
        };

        let mixed_note = if only_mods {
            let mut parts: Vec<String> = Vec::new();
            let mut form_counts = [0usize; 3];
            for (at, kit, _) in &self.keys {
                if let Some(entry) = studio.entry(*at)
                    && entry.art.is_none()
                    && entry
                        .prints
                        .as_ref()
                        .is_none_or(|p| !p.blank && p.text.is_none())
                {
                    let form = entry.form.unwrap_or(kit.options.mods);
                    let idx = match form {
                        ModifierForm::Text => 0,
                        ModifierForm::Icon => 1,
                        ModifierForm::Both => 2,
                    };
                    form_counts[idx] += 1;
                }
            }
            for (label_name, n) in [
                ("Word", form_counts[0]),
                ("Icon", form_counts[1]),
                ("Both", form_counts[2]),
            ] {
                if n > 0 {
                    parts.push(format!("{label_name} · {n}"));
                }
            }
            for eff in [
                EffectivePrint::Custom,
                EffectivePrint::Blank,
                EffectivePrint::Novelty,
            ] {
                if let Some(&n) = counts.get(&eff) {
                    parts.push(format!("{} · {n}", eff.label()));
                }
            }
            (parts.len() > 1 || (mod_mixed && !parts.is_empty())).then(|| {
                label(
                    format!("Mixed: {}", parts.join(", ")),
                    MONO,
                    TINY,
                    tokens.warn,
                )
            })
        } else {
            is_mixed.then(|| {
                let parts: Vec<String> = counts
                    .iter()
                    .map(|(eff, n)| format!("{} · {n}", eff.label()))
                    .collect();
                label(
                    format!("Mixed: {}", parts.join(", ")),
                    MONO,
                    TINY,
                    tokens.warn,
                )
            })
        };

        let mod_strip = (!only_mods && any_mod_capable).then(|| {
            let own = common(mod_able_forms.iter().copied());
            let choices = form_choices().map(|(name, form)| {
                (
                    name,
                    own == Some(form),
                    Some(Message::SetSelectedPrints(PrintChoice::Modifier(form))),
                )
            });
            column![
                label("Modifiers in selection", SANS_MEDIUM, XS, tokens.muted),
                segments(tokens, choices, Length::Fill),
            ]
            .spacing(4)
        });

        let script_opts = (!active_scripts.is_empty()).then(|| {
            let script_only = common(active_scripts.iter().map(|(_, only, _)| *only));
            let latin_choices = [
                (
                    "Kept beside it",
                    script_only == Some(false),
                    Some(Message::SetSelectedPrints(PrintChoice::ScriptOnly(false))),
                ),
                (
                    "Replaced",
                    script_only == Some(true),
                    Some(Message::SetSelectedPrints(PrintChoice::ScriptOnly(true))),
                ),
            ];
            let kana_small = active_scripts
                .iter()
                .any(|(s, _, _)| has_small(*s))
                .then(|| {
                    let is_on = common(
                        active_scripts
                            .iter()
                            .filter(|(s, _, _)| has_small(*s))
                            .map(|(_, _, small)| *small),
                    ) == Some(true);
                    toggle_row(
                        tokens,
                        "Small kana",
                        "Shifted ぁぃぅぇぉ beside kana",
                        is_on,
                        Message::SetSelectedPrints(PrintChoice::SmallKana(!is_on)),
                    )
                });
            let unmapped_note = common(active_scripts.iter().map(|(s, _, _)| *s)).and_then(|s| {
                let mapped = studio.script_mapped_count(s);
                let unmapped = studio.selected.len().saturating_sub(mapped);
                (unmapped > 0).then(|| {
                    text(format!(
                        "{unmapped} selected cap{} ha{} no {} legend and stay{} Latin",
                        if unmapped == 1 { "" } else { "s" },
                        if unmapped == 1 { "s" } else { "ve" },
                        script_name(s),
                        if unmapped == 1 { "s" } else { "" },
                    ))
                    .font(SANS)
                    .size(XS)
                    .color(tokens.muted)
                })
            });
            column![
                column![
                    label("Latin letters", SANS_MEDIUM, XS, tokens.muted),
                    segments(tokens, latin_choices, Length::Fill),
                ]
                .spacing(4),
                kana_small,
                unmapped_note,
            ]
            .spacing(6)
        });

        let custom_box = custom_open.then(|| custom_print_box(studio));

        let actions = (has_override || promotable_script.is_some()).then(|| {
            let promote = promotable_script.is_some().then(|| {
                secondary(
                    tokens,
                    "Use for the Whole Kit",
                    Message::SetSelectedPrints(PrintChoice::ApplyToWholeKit),
                )
            });
            let reset = has_override.then(|| {
                link(
                    tokens,
                    "Back to Kit's",
                    Message::SetSelectedPrints(PrintChoice::ResetToKit),
                )
            });
            row![promote, space::horizontal(), reset]
                .spacing(6)
                .align_y(alignment::Vertical::Center)
        });

        column![
            section_header(tokens, "Prints", None),
            tiles,
            mixed_note,
            mod_strip,
            script_opts,
            custom_box,
            actions,
        ]
        .spacing(8)
        .into()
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
                // A novelty prints instead of the legend, in no form or print override of it.
                let has_art = art.is_some();
                KeyChange {
                    art: Some(art.map(Into::into)),
                    form: has_art.then_some(None),
                    prints: has_art.then_some(None),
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
        ("Word", ModifierForm::Text),
        ("Icon", ModifierForm::Icon),
        ("Both", ModifierForm::Both),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EffectivePrint {
    Latin,
    Script(Script),
    Custom,
    Blank,
    Novelty,
}

impl EffectivePrint {
    const fn label(self) -> &'static str {
        match self {
            Self::Latin => "Latin",
            Self::Script(s) => script_name(s),
            Self::Custom => "Your own",
            Self::Blank => "Blank",
            Self::Novelty => "Novelty",
        }
    }
}

fn effective_print(
    kit: &Kit,
    key: &Key,
    entry: Option<&fusio_core::schema::KeyEntry>,
) -> (EffectivePrint, Option<(Script, bool, bool)>) {
    if entry.is_some_and(|e| e.art.is_some()) {
        return (EffectivePrint::Novelty, None);
    }
    if let Some(prints) = entry.and_then(|e| e.prints.as_ref()) {
        if prints.blank {
            return (EffectivePrint::Blank, None);
        }
        if prints.text.is_some() {
            return (EffectivePrint::Custom, None);
        }
        if let Some(script) = prints.script {
            return (
                EffectivePrint::Script(script),
                Some((script, prints.script_only, prints.small_kana)),
            );
        }
        return (EffectivePrint::Latin, None);
    }
    if key.legend == "Blank" {
        return (EffectivePrint::Blank, None);
    }
    if let Some(script) = kit.options.script {
        return (
            EffectivePrint::Script(script),
            Some((script, kit.options.script_only, kit.options.small_kana)),
        );
    }
    (EffectivePrint::Latin, None)
}

fn print_tile<'a>(
    tokens: &'static Tokens,
    glyph: impl Into<String>,
    name: &'a str,
    is_on: bool,
    is_mixed: bool,
    press: Message,
) -> Element<'a, Message> {
    let glyph = glyph.into();
    let content = column![
        label(
            glyph,
            SANS_SEMIBOLD,
            BASE,
            if is_on { tokens.brand } else { tokens.ink }
        ),
        label(
            name,
            SANS,
            TINY,
            if is_on { tokens.brand } else { tokens.muted }
        ),
    ]
    .spacing(2)
    .align_x(alignment::Horizontal::Center);
    button(container(content).center_x(Length::Fill))
        .padding([6, 4])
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
            let edge = if is_on {
                tokens.brand
            } else if is_mixed {
                tokens.warn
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

/// `Your own` custom text box inside the `Prints` section (single cap or 1-grapheme-per-cap paste).
fn custom_print_box(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let ordered = studio.selected_in_reading_order();
    let multi = ordered.len() > 1;
    let mode_toggle = multi.then(|| {
        let choices = [
            (
                "One per Cap",
                studio.custom_print.mode == CustomPrintMode::OnePerCap,
                Some(Message::SetCustomPrintMode(CustomPrintMode::OnePerCap)),
            ),
            (
                "The Same on All",
                studio.custom_print.mode == CustomPrintMode::SameOnAll,
                Some(Message::SetCustomPrintMode(CustomPrintMode::SameOnAll)),
            ),
        ];
        segments(tokens, choices, Length::Fill)
    });
    let placeholder = if multi && studio.custom_print.mode == CustomPrintMode::OnePerCap {
        "Type or paste one character per cap…"
    } else {
        "Type what prints on the cap…"
    };
    let input = text_input(placeholder, &studio.custom_print.text)
        .on_input(Message::CustomPrintChanged)
        .on_submit(Message::CommitCustomPrint)
        .font(SANS)
        .size(BASE)
        .padding([6, 8])
        .style(move |_, status| input_style(tokens, status, studio.custom_print.warning.is_none()));
    let progress = (multi && studio.custom_print.mode == CustomPrintMode::OnePerCap).then(|| {
        let count = split_graphemes(&studio.custom_print.text)
            .len()
            .min(ordered.len());
        let next_hint = ordered
            .get(count)
            .map(|&at| format!("The next one goes on {}", studio.key(at).1.legend));
        row![
            label(
                format!("{count} of {}", ordered.len()),
                MONO,
                TINY,
                tokens.brand
            ),
            space::horizontal(),
            next_hint.map(|h| label(h, SANS, TINY, tokens.muted)),
        ]
        .align_y(alignment::Vertical::Center)
    });
    let warn = studio
        .custom_print
        .warning
        .as_deref()
        .map(|w| note(w, tokens.warn, tokens.elevated));
    let more = row![
        space::horizontal(),
        link(tokens, "Size, Place & Ink…", Message::Go(Tab::Legends)),
    ];
    container(column![mode_toggle, input, progress, warn, more].spacing(6))
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| card(tokens.canvas, tokens.divider))
        .into()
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
        section_header(tokens, "Style & Identity", None),
        keys.style(),
        field(
            studio,
            "Key identity (coverage)",
            Field::Legend,
            &key.legend,
            ""
        ),
        keys.novelty(),
    ];
    let path = format!("{}.{}", kit.id, key.path());
    let title = heading(tokens, &key.legend, path, key.cap.to_string());
    column![
        title,
        keys.prints(),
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
    let matched_group = studio
        .kit()
        .filter(|_| studio.selected.iter().all(|at| at.kit == studio.kit))
        .and_then(|kit| {
            let indices: Vec<usize> = studio.selected.iter().map(|at| at.key).collect();
            fusio_studio::kitting::matching_group(kit, &indices)
        });
    let (head_title, head_badge, head_about) = match matched_group {
        Some(group) => (
            group.label().to_owned(),
            "group",
            format!("{count} keys · changes go to all of them"),
        ),
        None => (
            format!("{count} keys"),
            "selection",
            "Changes go to all of them".into(),
        ),
    };
    let title = heading(tokens, head_title, head_badge, head_about);
    let geometry = column![
        section_header(tokens, "Cap Geometry", None),
        row![keys.row(), keys.shape()].spacing(8),
        keys.homing(),
        keys.window(),
    ];
    let look = column![
        section_header(tokens, "Style & Novelty", None),
        keys.style(),
        keys.novelty(),
    ];
    column![
        title,
        keys.prints(),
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
            .map_or(id.as_str(), |k| {
                if k.name.is_empty() {
                    id.as_str()
                } else {
                    k.name.as_str()
                }
            })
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
            let is_clean = impact.after_missing == 0
                && impact.after_wrong_row == 0
                && impact.after_filled == 0;
            let (status_text, status_color) = if is_clean {
                ("✓ 100% ok", tokens.ok)
            } else {
                ("No new gaps", tokens.muted)
            };
            row![
                label(impact.board, MONO, XS, tokens.muted),
                space::horizontal(),
                label(status_text, MONO, MONO_SMALL, status_color),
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

/// Case Inspector opened by clicking the keyboard case or Case badge in Kits & Colours.
/// Updates `Placement.case` in `keyset.json` without copying built-in layouts.
#[expect(
    clippy::too_many_lines,
    reason = "case inspector displays swatches, custom hex, backdrop and layout link together"
)]
fn of_case(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some(placement) = studio.keyset.placements.get(studio.placement) else {
        return of_keyset(studio);
    };
    let own_keyset = studio.project.now().keyset.as_deref();
    let own_case = own_keyset
        .and_then(|ks| ks.placements.get(&placement.name))
        .and_then(|p| p.case.clone());
    let usual_hex = HexColour::new(0xCF, 0xCA, 0xC0);

    let title = heading(
        tokens,
        format!("{} · Case", placement.name),
        "case",
        "Case colour on this keyboard".into(),
    );

    let usual_row = list_row(
        tokens,
        row![
            chip(tokens, colour(usual_hex), 18.0),
            label("Usual", SANS_MEDIUM, BASE, tokens.ink),
            space::horizontal(),
            label("#CFCAC0", MONO, MONO_SMALL, tokens.muted),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center),
        [6, 8],
        own_case.is_none(),
        Message::SetPlacementCase(None),
    );

    let mut palette_rows = Vec::new();
    if let Some(default_seen) =
        own_keyset.and_then(|ks| Seen::of(ks, fusio_core::kit::keyset::DEFAULT_COLOURWAY))
    {
        for name in default_seen.colours() {
            if let Some(c) = studio
                .seen()
                .and_then(|s| s.colour(name))
                .or_else(|| default_seen.colour(name))
            {
                let is_on = matches!(&own_case, Some(ColourRef::Name(n)) if n == name);
                palette_rows.push(list_row(
                    tokens,
                    row![
                        chip(tokens, colour(c.hex), 18.0),
                        label(name, SANS_MEDIUM, BASE, tokens.ink),
                        space::horizontal(),
                        label(c.hex.to_string(), MONO, MONO_SMALL, tokens.muted),
                    ]
                    .spacing(8)
                    .align_y(alignment::Vertical::Center),
                    [6, 8],
                    is_on,
                    Message::SetPlacementCase(Some(ColourRef::Name(name.to_owned()))),
                ));
            }
        }
    }
    let swatches = Column::with_children(std::iter::once(usual_row).chain(palette_rows)).spacing(3);

    let hex_val = match &own_case {
        Some(ColourRef::Hex(hex)) => hex.to_string(),
        _ => String::new(),
    };
    let custom_hex = field(
        studio,
        "Custom Hex (optional)",
        Field::PlacementCaseHex,
        hex_val,
        "",
    );

    let backdrop_select = own_keyset.map(|own| {
        let seen = studio.seen();
        let backdrops = seen.into_iter().flat_map(Seen::colours);
        let backdrops = backdrops.map(|name| Choice::new(ColourRef::Name(name.to_owned()), name));
        let backdrop = seen.map_or(&own.backdrop, Seen::backdrop);
        let hex = match backdrop {
            ColourRef::Hex(hex) => Some(Choice::new(backdrop.clone(), hex.to_string())),
            ColourRef::Name(_) => None,
        };
        select(
            tokens,
            "Backdrop",
            backdrops.chain(hex).collect(),
            Some(backdrop),
            |c| Message::Edit(Edit::SetBackdrop(c)),
        )
    });

    let more_btn = button(
        container(label("Angle, Split & Layout…", SANS_MEDIUM, XS, tokens.ink))
            .center_x(Length::Fill),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .on_press(Message::Go(Tab::Boards))
    .style(move |_, status| {
        let hot = status == button::Status::Hovered;
        button::Style {
            background: Some(if hot { tokens.hover } else { tokens.elevated }.into()),
            border: crate::theme::line(if hot { tokens.border } else { tokens.divider }, 6.0),
            text_color: tokens.ink,
            ..button::Style::default()
        }
    });

    column![
        title,
        section_header(tokens, "Case Colour", None),
        swatches,
        custom_hex,
        backdrop_select,
        more_btn,
    ]
    .spacing(10)
    .into()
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
    let hints: Vec<String> = match (studio.shown, studio.sheet_mode) {
        (Shown::Keyboard, _) => vec![
            "Click any cap on the keyboard to select it".to_owned(),
            "Click the keyboard case to change its colour".to_owned(),
            format!("{COMMAND} Z undoes"),
        ],
        (_, SheetMode::Select) => vec![
            "Drag anywhere to draw a selection box; Shift adds".to_owned(),
            "Double-click a cap to type what it prints".to_owned(),
            "Arrows step selection; switch to Arrange to move caps".to_owned(),
            format!("{COMMAND} D copies, Delete deletes, {COMMAND} Z undoes"),
        ],
        (_, SheetMode::Arrange) => vec![
            format!("Drag caps to move; {ALT} lets keys go anywhere"),
            "Wheel zooms, middle button or right-drag moves sheet".to_owned(),
            "Arrows nudge by the grid, with Shift by 1u".to_owned(),
            format!("{COMMAND} D copies, Delete deletes, {COMMAND} Z undoes"),
        ],
    };
    let hints: Vec<Element<'_, Message>> = hints
        .into_iter()
        .map(|hint| label(hint, SANS, XS, tokens.subtle).into())
        .collect();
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

#[expect(
    clippy::too_many_lines,
    reason = "kit inspector includes metadata, kit-level print tiles, modifiers and override counts"
)]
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
        let options = LegendOptions {
            mods: form,
            ..own.legends.clone()
        };
        let edit = Edit::SetKitLegends {
            id: kit.id.clone(),
            options,
        };
        (name, own.legends.mods == form, Some(Message::Edit(edit)))
    });
    let set_kit_script = |script: Option<Script>| {
        Message::Edit(Edit::SetKitLegends {
            id: kit.id.clone(),
            options: with_script(&own.legends, script),
        })
    };
    let script_tiles = column![
        row![
            print_tile(
                tokens,
                "A",
                "Latin",
                own.legends.script.is_none(),
                false,
                set_kit_script(None),
            ),
            print_tile(
                tokens,
                "한",
                "Hangul",
                own.legends.script == Some(Script::Hangul),
                false,
                set_kit_script(Some(Script::Hangul)),
            ),
            print_tile(
                tokens,
                "あ",
                "Hiragana",
                own.legends.script == Some(Script::Hiragana),
                false,
                set_kit_script(Some(Script::Hiragana)),
            ),
        ]
        .spacing(4),
        row![
            print_tile(
                tokens,
                "ア",
                "Katakana",
                own.legends.script == Some(Script::Katakana),
                false,
                set_kit_script(Some(Script::Katakana)),
            ),
            print_tile(
                tokens,
                "Ф",
                "Cyrillic",
                own.legends.script == Some(Script::Cyrillic),
                false,
                set_kit_script(Some(Script::Cyrillic)),
            ),
            print_tile(
                tokens,
                "Ω",
                "Greek",
                own.legends.script == Some(Script::Greek),
                false,
                set_kit_script(Some(Script::Greek)),
            ),
        ]
        .spacing(4),
    ]
    .spacing(4);
    let kit_script_opts = own.legends.script.map(|script| {
        let latin_choices = [
            (
                "Kept beside it",
                !own.legends.script_only,
                Some(Message::Edit(Edit::SetKitLegends {
                    id: kit.id.clone(),
                    options: LegendOptions {
                        script_only: false,
                        ..own.legends.clone()
                    },
                })),
            ),
            (
                "Replaced",
                own.legends.script_only,
                Some(Message::Edit(Edit::SetKitLegends {
                    id: kit.id.clone(),
                    options: LegendOptions {
                        script_only: true,
                        ..own.legends.clone()
                    },
                })),
            ),
        ];
        let small = has_small(script).then(|| {
            toggle_row(
                tokens,
                "Small kana",
                "Shifted ぁぃぅぇぉ beside kana",
                own.legends.small_kana,
                Message::Edit(Edit::SetKitLegends {
                    id: kit.id.clone(),
                    options: LegendOptions {
                        small_kana: !own.legends.small_kana,
                        ..own.legends.clone()
                    },
                }),
            )
        });
        column![
            column![
                label("Latin letters", SANS_MEDIUM, XS, tokens.muted),
                segments(tokens, latin_choices, Length::Fill),
            ]
            .spacing(4),
            small,
        ]
        .spacing(6)
    });
    let overridden: Vec<KeyAt> = kit
        .keys
        .iter()
        .enumerate()
        .filter(|(_, k)| {
            own.keys
                .get(k.index)
                .is_some_and(|e| e.prints.is_some() || e.form.is_some() || e.art.is_some())
        })
        .map(|(key, _)| KeyAt {
            kit: studio.kit,
            key,
        })
        .collect();
    let overridden_row = (!overridden.is_empty()).then(|| {
        let n = overridden.len();
        row![
            label(
                format!(
                    "{n} cap{} say{} otherwise",
                    if n == 1 { "" } else { "s" },
                    if n == 1 { "s" } else { "" }
                ),
                SANS,
                XS,
                tokens.muted
            ),
            space::horizontal(),
            secondary(tokens, "Select Them", Message::Select(overridden)),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center)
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
        section_header(tokens, "Prints", None),
        script_tiles,
        kit_script_opts,
        column![
            label("Modifiers print as", SANS_MEDIUM, XS, tokens.muted),
            segments(tokens, forms, Length::Fill),
        ]
        .spacing(4),
        overridden_row,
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
