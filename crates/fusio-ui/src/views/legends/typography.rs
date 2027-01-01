//! Fonts, forms of modifiers and glyphs in lists, and in pictures what comes of them.

use fusio_core::schema::{FontFace, KitFile};
use fusio_core::surface::fonts::BundledFont;
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::{Diagnostic, JsonPath};
use fusio_studio::edit::{Edit, KeyChange};
use fusio_studio::typography::{
    self as engine, FaceCard, From, Rule, Use, can_be_glyph, script_name, source_of,
};
use iced::widget::{
    Column, Row, button, canvas, column, container, responsive, row, scrollable, space,
};
use iced::{Element, Length, Padding, Size, alignment};

use super::{EDGE, over, tell, words};
use crate::app::{Message, Studio};
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, Tone, badge, badge_mono, card, cross, danger, entry, ghost, hairline, label, list_or,
    plain_entry, secondary, section_header, section_header_with, segments, thin_scrollbar,
};
use crate::icons::colour;
use crate::legends::drawing::{Made, Sheet};
use crate::legends::files::Wanted;
use crate::legends::{self, Slot, fields};
use crate::panel::{Panel, Shelf};
use crate::theme::{
    BASE, MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, TINY, Tokens, XS,
    line,
};
use crate::typing::Field;

/// How much of the middle is taken by all that is no picture, in pixels.
const BESIDES: f32 = 262.0;

/// How much wider than high the picture of the scripts is, about.
const SCRIPTS: f32 = 3.7;

// ------------------------------------------------------------------------------------ the lists

pub fn lists(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some(file) = studio.own_file() else {
        return space().into();
    };
    let cards = engine::faces(file, &studio.keyset, &studio.compiled.errors);
    let count = cards.len();
    let cards = cards.iter().map(|card| face(studio, card));
    let fonts = column![
        section_header_with(
            tokens,
            "Fusio's & Your Fonts",
            count,
            "+ .ttf/.otf",
            tell(legends::Message::Browse(Wanted::Font)),
        ),
        space().height(2),
        Column::with_children(cards).spacing(5),
    ];
    let forms = studio.own_kit().map(|(id, kit)| forms(studio, id, kit));
    let upper = column![fonts, forms].spacing(10).into();
    let lower = container(glyphs(studio)).padding(iced::padding::horizontal(EDGE).bottom(12));
    over(tokens, upper, lower.into())
}

/// What a face is for, in a word or two.
fn role(card: &FaceCard) -> String {
    let uses = card.uses.iter().map(|of| match of {
        Use::Legends => "DEFAULT".to_owned(),
        Use::Script(script) => script_name(*script).to_uppercase(),
        Use::SheetLabels => "SHEET LABELS".to_owned(),
    });
    let uses: Vec<_> = uses.collect();
    let kana = [Script::Hiragana, Script::Katakana].map(Use::Script);
    if card.uses == kana {
        return "KANA".to_owned();
    }
    match (&uses[..], &card.from) {
        ([], From::Project { .. }) => "NOT IN USE".to_owned(),
        ([], From::Fusio(BundledFont::FusioGorton)) => "SA PROFILE".to_owned(),
        ([], From::Fusio(font)) if font.is_rounded_mplus() => "KANA".to_owned(),
        ([], From::Fusio(_)) => String::new(),
        // An alphabet goes with the letters.
        ([first, ..], _) if first == "DEFAULT" => first.clone(),
        ([one], _) => one.clone(),
        ([one, others @ ..], _) => format!("{one} +{}", others.len()),
    }
}

fn face<'a>(studio: &'a Studio, card: &FaceCard) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let is_open = studio.legends.face.as_ref() == Some(&card.name);
    let about = match &card.from {
        From::Fusio(font) => {
            let (has, licence) = engine::about(*font);
            (format!("{has} · {licence}"), tokens.muted)
        }
        From::Project {
            problem: Some(why), ..
        } => (why.clone(), tokens.error),
        From::Project { face, .. } => {
            let weight = face.weight.map(|weight| format!(" · {weight}"));
            (
                format!("{}{}", face.file, weight.unwrap_or_default()),
                tokens.muted,
            )
        }
    };
    let used = !card.uses.is_empty();
    let name = label(
        card.name.clone(),
        SANS_SEMIBOLD,
        BASE,
        if used { tokens.ink } else { tokens.muted },
    );
    let title = row![
        container(name).width(Length::Fill).clip(true),
        label(
            role(card),
            MONO,
            TINY,
            if used { tokens.brand } else { tokens.subtle }
        ),
    ];
    let title = title.spacing(6).align_y(alignment::Vertical::Center);
    let about = container(label(about.0, SANS, XS, about.1)).clip(true);
    let head = button(column![title, about].spacing(1).width(Length::Fill))
        .padding([7, 10])
        .width(Length::Fill)
        .on_press(tell(legends::Message::OpenFace(card.name.clone())))
        .style(|_, _| button::Style::default());
    let more = is_open.then(|| face_choices(studio, card));
    container(column![head, more])
        .style(move |_| container::Style {
            background: Some(
                if is_open {
                    tokens.brand_soft
                } else {
                    tokens.elevated
                }
                .into(),
            ),
            border: line(
                if is_open {
                    tokens.brand_line
                } else {
                    tokens.divider
                },
                SMALL,
            ),
            ..container::Style::default()
        })
        .into()
}

/// What a face can be for, guarding against assigning a font to scripts whose glyphs it lacks.
fn face_choices<'a>(studio: &'a Studio, card: &FaceCard) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let Some(file) = studio.own_file() else {
        return space().into();
    };
    let is_default = card.uses.contains(&Use::Legends);
    let default = chip(
        tokens,
        "All legends".to_owned(),
        is_default,
        false,
        (!is_default).then(|| Message::Edit(engine::make_default(file, &card.name))),
    );
    let mut blocked_any = false;
    let mut script_chips = Vec::with_capacity(Script::ALL.len());
    for &script in Script::ALL {
        let is_on = card.uses.contains(&Use::Script(script));
        let (covered, total) = engine::script_coverage(&studio.keyset.context, &card.name, script);
        let unsupported = total > 0 && covered == 0;
        let is_chosen = file.fonts.scripts.get(&script) == Some(&card.name);
        if unsupported && !is_on {
            blocked_any = true;
            script_chips.push(chip(
                tokens,
                format!("× {} (0/{total})", script_name(script)),
                false,
                true,
                None,
            ));
            continue;
        }
        let press = !is_on || is_chosen;
        let edit = || Message::Edit(engine::turn_script(file, script, &card.name));
        let label_text = if unsupported {
            format!("{} (0/{total})", script_name(script))
        } else {
            script_name(script).to_owned()
        };
        script_chips.push(chip(tokens, label_text, is_on, false, press.then(edit)));
    }
    let chips = std::iter::once(default).chain(script_chips);
    let chips = Row::with_children(chips).spacing(4).wrap();
    let guard_note = blocked_any.then(|| {
        words(
            tokens,
            "Disabled scripts lack glyphs in this font and cannot be assigned.",
        )
    });
    let own = match &card.from {
        From::Project { face, weights, .. } => Some(own_face(
            studio,
            face,
            *weights,
            engine::take_out(studio.project.now(), &card.name),
        )),
        From::Fusio(_) => None,
    };
    let content = column![
        label("Use it for", SANS_MEDIUM, XS, tokens.muted),
        chips,
        guard_note,
        own
    ];
    container(content.spacing(6))
        .padding(iced::padding::horizontal(10).bottom(10))
        .into()
}

/// The weight of a font of the project, and the way out.
fn own_face<'a>(
    studio: &'a Studio,
    face: &FontFace,
    weights: Option<[u16; 2]>,
    take_out: Edit,
) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let weight = weights.map(|[least, most]| {
        let value = face.weight.map(|weight| weight.to_string());
        let field = Field::InLegends(fields::Field::Weight);
        let name = format!("Weight, {least} to {most}");
        row![
            label(name, SANS_MEDIUM, XS, tokens.muted),
            entry(studio, field, value.unwrap_or_default(), ""),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center)
    });
    let out = container(danger(tokens, "Take Out", Message::Edit(take_out)));
    column![weight, out.align_right(Length::Fill)]
        .spacing(6)
        .into()
}

/// Something that is on or off, in a word.
fn chip<'a>(
    tokens: &'static Tokens,
    name: String,
    is_on: bool,
    is_blocked: bool,
    press: Option<Message>,
) -> Element<'a, Message> {
    let ink = if is_on {
        tokens.brand
    } else if is_blocked {
        tokens.subtle
    } else {
        tokens.muted
    };
    button(label(name, SANS_MEDIUM, XS, ink))
        .padding([3, 7])
        .on_press_maybe(press)
        .style(move |_, status| {
            let ground = match status {
                _ if is_on => Some(tokens.brand_soft),
                _ if is_blocked => None,
                button::Status::Hovered => Some(tokens.hover),
                _ => None,
            };
            let edge = if is_on {
                tokens.brand_line
            } else if is_blocked {
                tokens.divider
            } else {
                tokens.border
            };
            button::Style {
                background: ground.map(Into::into),
                border: line(edge, crate::theme::FULL),
                ..button::Style::default()
            }
        })
        .into()
}

// ------------------------------------------------------------------------------ forms of modifiers

fn forms<'a>(studio: &'a Studio, id: &'a str, kit: &'a KitFile) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let rules = engine::rules(id, kit);
    let free = engine::without_rule(kit);
    let count = rules.len();
    let is_adding = studio.legends.adds_rule;
    let title = if free.is_empty() {
        section_header(tokens, "Modifier Forms", Some(count))
    } else {
        let action = if is_adding { "Cancel" } else { "+ Rule" };
        let press = tell(legends::Message::AddRule(!is_adding));
        section_header_with(tokens, "Modifier Forms", count, action, press)
    };
    let set = move |options| {
        let id = id.to_owned();
        Message::Edit(Edit::SetKitLegends { id, options })
    };
    let new = (is_adding && !free.is_empty()).then(|| {
        let names = free
            .into_iter()
            .map(|legend| Choice::new(legend.clone(), legend));
        list_or(tokens, "Which modifier?", names.collect(), None, |legend| {
            tell(legends::Message::MakeRule(legend))
        })
    });
    let none = (count == 0 && !is_adding).then(|| {
        let form = form_name(kit.legends.mods).to_lowercase();
        words(
            tokens,
            format!("Every modifier of {id} prints as {form}. A rule changes one of them."),
        )
    });
    let rules = rules.into_iter().map(|rule| {
        let is_of_kit = rule.keys.is_empty();
        if is_of_kit {
            let with = |form| set(engine::with_rule(&kit.legends, &rule.legend, form));
            let forms = [ModifierForm::Icon, ModifierForm::Both];
            rule_row(tokens, &rule, &forms, |form| with(Some(form)), with(None))
        } else {
            let with = |form| {
                let change = KeyChange {
                    form: Some(form),
                    ..KeyChange::default()
                };
                let keys = rule.keys.clone();
                Message::Edit(Edit::ChangeKeys { keys, change })
            };
            rule_row(
                tokens,
                &rule,
                ModifierForm::ALL,
                |form| with(Some(form)),
                with(None),
            )
        }
    });
    let rules = Column::with_children(rules).spacing(4);
    column![title, column![new, none, rules].spacing(5)]
        .spacing(2)
        .into()
}

pub fn form_name(form: ModifierForm) -> &'static str {
    match form {
        ModifierForm::Text => "Text",
        ModifierForm::Icon => "Icon",
        ModifierForm::Both => "Both",
    }
}

fn rule_row<'a>(
    tokens: &'static Tokens,
    rule: &Rule,
    forms: &[ModifierForm],
    choose: impl Fn(ModifierForm) -> Message,
    take_back: Message,
) -> Element<'a, Message> {
    let name = match (&rule.width, rule.keys.len()) {
        (Some(width), 0 | 1) => format!("{} ({width})", rule.legend),
        (Some(width), keys) => format!("{keys} × {} ({width})", rule.legend),
        (None, _) => rule.legend.clone(),
    };
    let forms = forms
        .iter()
        .map(|&form| (form_name(form), form == rule.form, Some(choose(form))));
    let content = row![
        container(label(name, SANS_MEDIUM, SM, tokens.ink))
            .width(Length::Fill)
            .clip(true),
        segments(tokens, forms.collect::<Vec<_>>(), Length::Shrink),
        cross(tokens, take_back),
    ];
    let content = content.spacing(4).align_y(alignment::Vertical::Center);
    boxed(tokens, content.into(), iced::padding::all(3).left(10))
}

/// A line of a list that is no button as a whole.
fn boxed<'a>(
    tokens: &'static Tokens,
    content: Element<'a, Message>,
    padding: impl Into<Padding>,
) -> Element<'a, Message> {
    container(content)
        .padding(padding)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(tokens.elevated.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}

// ------------------------------------------------------------------------------------- glyphs

fn glyphs(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some(file) = studio.own_file() else {
        return space().into();
    };
    let own = &studio.legends;
    let is_adding = own.glyph.is_some();
    let press = tell(legends::Message::NameGlyph((!is_adding).then(String::new)));
    let action = if is_adding { "Cancel" } else { "+ SVG" };
    let title = section_header_with(
        tokens,
        "Glyphs of Your Own",
        file.glyphs.len(),
        action,
        press,
    );
    let new = own.glyph.as_ref().map(|name| {
        let is_good = can_be_glyph(name);
        let typed = |name| tell(legends::Message::NameGlyph(Some(name)));
        let choose = tell(legends::Message::Browse(Wanted::Glyph(name.clone())));
        let choose = if is_good {
            secondary(tokens, "Choose SVG…", choose)
        } else {
            ghost(tokens, "Choose SVG…", None)
        };
        let field = plain_entry(
            tokens,
            "0, or super",
            name,
            is_good || name.is_empty(),
            typed,
        );
        let hint = "A character or a built-in icon, and the SVG that prints instead.";
        column![
            row![field, choose]
                .spacing(6)
                .align_y(alignment::Vertical::Center),
            words(tokens, hint),
        ]
        .spacing(5)
    });
    let glyphs = file.glyphs.iter().map(|(name, glyph)| {
        let place = JsonPath::root().key("glyphs").key(name);
        let errors = &studio.compiled.errors;
        let of_file = |error: &&Diagnostic| error.file == source_of(glyph);
        let problem = engine::problem_at(errors, &place).or_else(|| errors.iter().find(of_file));
        let about = problem.map_or((source_of(glyph), tokens.subtle), |problem| {
            (&*problem.message, tokens.error)
        });
        let content = row![
            label(format!("“{name}”"), MONO, SM, tokens.ink),
            container(label(about.0, MONO, MONO_SMALL, about.1))
                .align_right(Length::Fill)
                .clip(true),
            cross(tokens, Message::Edit(Edit::DeleteGlyph(name.to_owned()))),
        ];
        let content = content.spacing(6).align_y(alignment::Vertical::Center);
        boxed(tokens, content.into(), iced::padding::all(4).left(10))
    });
    let glyphs = Column::with_children(glyphs).spacing(4);
    // However many there are, some of the fonts show.
    let glyphs = container(thin_scrollbar(tokens, scrollable(glyphs))).max_height(170);
    column![title, column![new, glyphs].spacing(5)]
        .spacing(2)
        .into()
}

// ------------------------------------------------------------------------------------ the pictures

pub fn pictures(studio: &Studio) -> Element<'_, Message> {
    responsive(move |area| {
        let across = area.width - 2.0 * 24.0;
        let content = column![
            scripts(studio, Size::new(across, area.height / 2.0)),
            modifiers(
                studio,
                // Whatever the scripts leave of the height.
                Size::new(
                    across,
                    (area.height - BESIDES - across / SCRIPTS).clamp(200.0, 420.0)
                )
            ),
            state(studio, across),
        ];
        let content = container(content.spacing(16))
            .padding([18, 24])
            .center_x(Length::Fill);
        // In the middle, as long as there is room.
        let content = container(content).align_y(alignment::Vertical::Center);
        thin_scrollbar(studio.tokens, scrollable(content).height(Length::Fill))
    })
    .into()
}

fn scripts(studio: &Studio, room: Size) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let made = &studio.legends.drawn.scripts;
    let names = missing(tokens, made).unwrap_or_else(|| {
        let names = Script::ALL.iter().map(|script| script_name(*script));
        badge_mono(tokens, Tone::Brand, names.collect::<Vec<_>>().join(" · "))
    });
    let title = "Scripts Beside the Letters";
    sheet(studio, (title, names), made, Slot::Scripts, room)
}

/// Which scripts lack glyphs on these caps, if any do.
fn missing<'a>(tokens: &'static Tokens, made: &Made<Sheet>) -> Option<Element<'a, Message>> {
    let all = made.what.iter().flat_map(|sheet| &sheet.missing);
    let mut names: Vec<_> = all
        .map(|missing| missing.script.map_or("Latin", script_name))
        .collect();
    names.dedup();
    let words = format!("Glyphs are missing: {}", names.join(", "));
    (!names.is_empty()).then(|| badge(tokens, Tone::Warn, words))
}

fn modifiers(studio: &Studio, room: Size) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let made = &studio.legends.drawn.forms;
    let id = studio.keyset.kits.get(studio.kit).map(|kit| &*kit.id);
    let about = format!("below: as {} prints them", id.unwrap_or_default());
    let badge = missing(tokens, made).unwrap_or_else(|| badge_mono(tokens, Tone::Neutral, about));
    let title = "Modifiers as Text, Icon and Both";
    sheet(studio, (title, badge), made, Slot::Forms, room)
}

/// Caps beside each other, with what they are.
fn sheet<'a>(
    studio: &'a Studio,
    (title, badge): (&'a str, Element<'a, Message>),
    made: &'a Made<Sheet>,
    slot: Slot,
    room: Size,
) -> Element<'a, Message> {
    const EDGE: f32 = 16.0;
    let tokens = studio.tokens;
    let picture = made.what.as_ref().map(|sheet| &sheet.picture);
    // About as wide as this, until it is drawn.
    let shape = picture.map_or(SCRIPTS.into(), |picture| {
        picture.size_mm[0] / picture.size_mm[1]
    });
    let height = ((room.width - 2.0 * EDGE) / shape as f32).min(room.height);
    let title = container(label(title, SANS_SEMIBOLD, BASE, tokens.ink)).clip(true);
    let title = row![title, container(badge).align_right(Length::Fill).clip(true),];
    let title = title.spacing(10).align_y(alignment::Vertical::Center);
    let content: Element<_> = match &made.problem {
        Some(why) => container(words(tokens, why))
            .padding(10)
            .width(Length::Fill)
            .into(),
        None => canvas(PictureCanvas {
            picture,
            scale: studio.scale,
            sized: move |size: Size| tell(legends::Message::Sized(slot, size)),
        })
        .width(Length::Fill)
        .height(height)
        .into(),
    };
    let backdrop = match &made.problem {
        Some(_) => tokens.elevated,
        None => colour(studio.keyset.backdrop.hex),
    };
    let edge = tokens.divider;
    let content = container(content)
        .padding(5)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: line(edge, MEDIUM),
            ..container::Style::default()
        });
    container(column![title, content].spacing(12))
        .padding(EDGE)
        .width(Length::Fill)
        .style(|_| card(tokens.surface, tokens.divider))
        .into()
}

/// Whether what a problem is about shows here.
fn is_here(problem: &Diagnostic) -> bool {
    const PLACES: [&str; 4] = ["fonts", "glyphs", "icons", "legends"];
    let path = problem.path.as_str();
    let is_place = PLACES.iter().any(|place| path.starts_with(place));
    let is_file = problem.file.starts_with("icons/") || problem.file.starts_with("novelties/");
    is_place || is_file || matches!(&*problem.code, "missing-glyph" | "ink-overflow")
}

/// What the project's own checks say about its legends.
fn state(studio: &Studio, across: f32) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let problems = studio
        .compiled
        .errors
        .iter()
        .filter(|problem| is_here(problem));
    let problems: Vec<_> = problems.collect();
    if let [first, ..] = problems[..] {
        let count = match problems.len() {
            1 => "1 problem".to_owned(),
            count => format!("{count} problems"),
        };
        let see = Message::Open(Panel::Problems(Shelf::Errors));
        let content = row![
            container(
                iced::widget::text(first.to_string())
                    .font(SANS)
                    .size(SM)
                    .color(tokens.error)
            )
            .width(Length::Fill),
            secondary(tokens, count, see),
        ];
        return strip(content.into(), tokens.error, tokens.error_soft);
    }
    let scooped = engine::scooped(&studio.keyset, studio.project.now());
    let scooped = scooped.iter().map(|script| script_name(*script));
    let scooped = scooped.collect::<Vec<_>>().join(" and ");
    let says = if scooped.is_empty() {
        "Every legend is in its font and on its cap.".to_owned()
    } else {
        format!(
            "F and J with {scooped} have a deeper dish, so that no homing bar runs through a sublegend."
        )
    };
    let content = row![
        container(
            iced::widget::text(says)
                .font(SANS)
                .size(SM)
                .color(tokens.ok)
        )
        .width(Length::Fill),
        (across > 560.0).then(|| label("0 missing glyphs", MONO, XS, tokens.ok)),
    ];
    strip(content.into(), tokens.ok, tokens.ok_soft)
}

fn strip(
    content: Element<'_, Message>,
    ink: iced::Color,
    ground: iced::Color,
) -> Element<'_, Message> {
    container(content)
        .padding([11, 14])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(ground.into()),
            border: line(ink.scale_alpha(0.35), SMALL),
            ..container::Style::default()
        })
        .into()
}

/// The line at the end of the right column.
pub fn atlas(studio: &Studio) -> Option<Element<'_, Message>> {
    let tokens = studio.tokens;
    let atlas = studio.legends.drawn.atlas.what.as_ref()?;
    let [width, height] = atlas.size_px;
    let row = row![
        label(
            format!("Atlas: {width} × {height} px"),
            MONO,
            MONO_SMALL,
            tokens.subtle
        ),
        space::horizontal(),
        label(
            format!("{} legends", atlas.legends),
            MONO,
            MONO_SMALL,
            tokens.subtle
        ),
    ];
    let content = column![hairline(tokens), row].spacing(10);
    Some(content.into())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fusio_studio::specimen::Missing;
    use iced_test::Simulator;

    use super::*;
    use crate::jobs::Picture;
    use crate::theme::DARK;

    #[test]
    fn letters_that_are_missing_are_told_as_well() {
        let sheet = |scripts: &[Option<Script>]| {
            let mut made = Made::default();
            let missing = scripts.iter().map(|&script| Missing {
                script,
                face: "Mine".to_owned(),
                characters: "Q".to_owned(),
            });
            made.what = Some(Arc::new(Sheet {
                picture: Picture {
                    px_per_mm: 1.0,
                    look: (0, 0),
                    size_mm: [1.0; 2],
                    origin_mm: [0.0; 2],
                    strips: Vec::new(),
                    size_px: [1; 2],
                },
                missing: missing.collect(),
            }));
            made
        };
        assert!(missing(&DARK, &sheet(&[])).is_none());
        for (scripts, words) in [
            (&[None][..], "Glyphs are missing: Latin"),
            (
                &[None, Some(Script::Greek)],
                "Glyphs are missing: Latin, Greek",
            ),
        ] {
            let told = missing(&DARK, &sheet(scripts)).unwrap();
            assert!(Simulator::new(told).find(words).is_ok(), "{words}");
        }
    }
}
