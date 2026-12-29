//! How a kit prints the standard legends, and the keyset's own.

use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::schema::{KitFile, LegendOptions};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_studio::edit::Edit;
use fusio_studio::typography::{face_of, has_small, script_name, with_script};
use iced::widget::column;
use iced::{Element, Length};

use super::typography::{atlas, form_name};
use super::{custom, heading, inspected, tell, words};
use crate::app::{Message, Studio};
use crate::components::{Choice, label, section_header, segments, select, toggle_row};
use crate::legends::{self, Side};
use crate::theme::{SANS, SANS_MEDIUM, Tokens, XS};

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let show = |name, side| {
        let press = tell(legends::Message::ShowSide(side));
        (name, studio.legends.side == side, Some(press))
    };
    let sides = [
        show("Kit Rules", Side::Rules),
        show("Custom Legends", Side::Custom),
    ];
    let sides = segments(tokens, sides, Length::Fill);
    let (content, atlas, file) = match studio.legends.side {
        Side::Rules => {
            let kit = studio.keyset.kits.get(studio.kit);
            (
                rules(studio),
                atlas(studio),
                kit.map_or(KEYSET_FILE, |kit| &kit.file),
            )
        }
        Side::Custom => (custom::view(studio), None, KEYSET_FILE),
    };
    let content = column![sides, content].spacing(12).into();
    inspected(studio, content, atlas, file)
}

fn rules(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let kits = studio.keyset.kits.iter().enumerate();
    let kits = kits.map(|(n, kit)| {
        let name = if kit.name.is_empty() {
            &kit.id
        } else {
            &kit.name
        };
        Choice::new(n, name)
    });
    let kit = studio.keyset.kits.get(studio.kit);
    let path = kit.map_or(KEYSET_FILE, |kit| &kit.file);
    let choose = kit.map(|_| {
        select(tokens, "Kit", kits.collect(), Some(&studio.kit), |kit| {
            tell(legends::Message::ChooseKit(kit))
        })
    });
    let rules = match studio.own_kit() {
        Some((id, kit)) => of_kit(studio, id, kit),
        None if kit.is_none() => words(
            tokens,
            "The keyset has no kit yet. Add one in Kits & Colours, and say here how it prints.",
        ),
        None => words(
            tokens,
            "This kit's file cannot be read, so it cannot be changed here.",
        ),
    };
    let title = heading(
        tokens,
        "Kit Legend Rules",
        None,
        format!("{path} · legends"),
    );
    column![title, choose, rules].spacing(10).into()
}

fn of_kit<'a>(studio: &'a Studio, id: &'a str, kit: &'a KitFile) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let own = &kit.legends;
    let set = move |options: LegendOptions| {
        let id = id.to_owned();
        Message::Edit(Edit::SetKitLegends { id, options })
    };
    let scripts = Script::ALL
        .iter()
        .map(|&script| Choice::new(Some(script), script_name(script)));
    let scripts = std::iter::once(Choice::new(None, "None")).chain(scripts);
    let script = select(
        tokens,
        "Sublegends",
        scripts.collect(),
        Some(&own.script),
        move |script| set(with_script(own, script)),
    );
    let face = own.script.zip(studio.own_file()).map(|(script, file)| {
        let face = face_of(script, &file.fonts, file.profile);
        words(
            tokens,
            format!("Set in {face}. Another font can take its place on the left."),
        )
    });
    // Without a colour of their own, sublegends are hard to tell from the letters.
    let plain = own.script.and(letters_without_sub(studio)).map(|style| {
        words(
            tokens,
            format!("Its letters have the style {style}, which has no colour of its own for sub."),
        )
    });
    let small = own.script.is_some_and(has_small).then(|| {
        let turned = LegendOptions {
            small_kana: !own.small_kana,
            ..own.clone()
        };
        let hint = "And what a key types with Shift";
        toggle_row(tokens, "Small kana", hint, own.small_kana, set(turned))
    });
    let only = own.script.is_some().then(|| {
        let turned = LegendOptions {
            script_only: !own.script_only,
            ..own.clone()
        };
        let hint = "Instead of the Latin legends";
        toggle_row(tokens, "Script only", hint, own.script_only, set(turned))
    });
    let forms = ModifierForm::ALL.iter().map(|&mods| {
        let options = LegendOptions {
            mods,
            ..own.clone()
        };
        (form_name(mods), own.mods == mods, Some(set(options)))
    });
    let forms = column![
        section_header(tokens, "Modifiers Print As", None),
        segments(tokens, forms.collect::<Vec<_>>(), Length::Fill),
        hint(tokens, "Rules on the left change some of them."),
    ];
    column![
        section_header(tokens, "Script of This Kit", None),
        script,
        face,
        plain,
        small,
        only,
        forms.spacing(6),
    ]
    .spacing(6)
    .into()
}

/// The style of the kit's letters, if it prints sublegends in the colour of the legends.
fn letters_without_sub(studio: &Studio) -> Option<&str> {
    let kit = studio.keyset.kits.get(studio.kit)?;
    let mut letters = kit
        .keys
        .iter()
        .filter(|key| key.legend.chars().count() == 1);
    let style = &letters.next()?.style;
    let inks = &style.inks;
    (inks.sub.colour.hex == inks.legend.colour.hex).then_some(&*style.name)
}

/// A short line about something, on one line.
fn hint<'a>(tokens: &'static Tokens, words: &'a str) -> Element<'a, Message> {
    label(words, SANS, XS, tokens.subtle).into()
}

/// A name over something that is no field.
pub fn named<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    column![label(name, SANS_MEDIUM, XS, tokens.muted), content.into()]
        .spacing(4)
        .into()
}
