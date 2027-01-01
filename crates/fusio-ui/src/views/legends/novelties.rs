//! Artwork: what there is on the left, and in the middle the cap that wears it.

use fusio_core::material::InkProcess;
use fusio_core::surface::InkChannel;
use fusio_studio::artwork::{IconCard, NoveltyCard, State, farthest};
use fusio_studio::edit::KeyRef;
use fusio_studio::spatial::{self, KeyAt};
use iced::widget::{
    Column, Row, canvas, column, container, image, responsive, row, space, stack, text_input,
};
use iced::{Color, Element, Length, alignment};

use super::placing::ink_of;
use super::{EDGE, over, tell, words};
use crate::app::{Message, Studio};
use crate::canvas::guide_canvas::GuideCanvas;
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, Tone, badge_mono, card, drop_zone, ghost, input_style, label, list, list_row, primary,
    section_header,
};
use crate::icons::colour;
use crate::legends::drawing::{Cap, Shown};
use crate::legends::files::{Wanted, can_drop};
use crate::legends::{self, Chosen, Placed, Slot};
use crate::theme::{
    BASE, MEDIUM, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, Tokens, XS, line,
};

// ------------------------------------------------------------------------------------ the lists

pub fn lists(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let zone = drop_zone(
        tokens,
        if can_drop() {
            "Drop an SVG Novelty or Icon"
        } else {
            "Add an SVG Novelty or Icon"
        },
        "In mm · layers: legend, sub, sub2",
        tell(legends::Message::Browse(Wanted::Artwork)),
    );
    let Some(artwork) = studio.artwork() else {
        return over(
            tokens,
            column![space().height(4), zone].into(),
            space().into(),
        );
    };
    let chosen = studio.own_art();
    let novelty = |card| novelty(studio, card, chosen.as_ref());
    let icon = |card| icon(tokens, card, chosen.as_ref());
    let none = artwork.own.is_empty().then(|| {
        let about = "None yet. Add one above, or save a template with the button at the top and draw in it.";
        words(tokens, about)
    });
    let no_icon = artwork.icons.is_empty().then(|| {
        words(
            tokens,
            "An SVG without those layers is an icon: it prints in one ink, in legends of yours.",
        )
    });
    let upper = column![
        space().height(4),
        zone,
        section_header(tokens, "Novelties (Multi-Ink)", Some(artwork.own.len())),
        none,
        Column::with_children(artwork.own.iter().map(novelty)).spacing(5),
        section_header(tokens, "Fusio's Own", Some(artwork.fusio.len())),
        Column::with_children(artwork.fusio.iter().map(novelty)).spacing(5),
        section_header(tokens, "Single-Ink Icons", Some(artwork.icons.len())),
        no_icon,
        Column::with_children(artwork.icons.iter().map(icon)).spacing(5),
    ];
    let watching = words(
        tokens,
        "Watching novelties/ and icons/: what you save in Inkscape or Illustrator shows here at once.",
    );
    let watching = container(watching).padding(10).width(Length::Fill);
    let watching = watching.style(|_| card_style(tokens));
    let lower = container(watching).padding(iced::padding::horizontal(EDGE).bottom(EDGE));
    over(tokens, upper.spacing(6).into(), lower.into())
}

fn card_style(tokens: &Tokens) -> container::Style {
    container::Style {
        background: Some(tokens.chrome.into()),
        border: line(tokens.divider, SMALL),
        ..container::Style::default()
    }
}

/// Whether a novelty is right, at a glance.
pub fn verdict(state: &State) -> (Tone, String) {
    match state {
        State::Fits => (Tone::Ok, "OK".to_owned()),
        State::Overflows(by) => (Tone::Warn, format!("{by:.1} mm off")),
        State::Empty => (Tone::Neutral, "Empty".to_owned()),
        State::Broken(problems) => {
            let is_gone = problems
                .iter()
                .any(|problem| problem.code == "missing-file");
            let word = if is_gone { "Missing" } else { "Not right" };
            (Tone::Error, word.to_owned())
        }
    }
}

/// What a novelty's file is called, or Fusio's name for its own.
pub fn title_of(card: &NoveltyCard) -> String {
    card.file()
        .map_or_else(|| card.name.clone(), |_| format!("{}.svg", card.name))
}

/// The keys that wear something, in a few words.
fn worn_by(studio: &Studio, worn: &[KeyRef]) -> String {
    match worn {
        [] => "On no key".to_owned(),
        [only] => studio.key_at(only).map_or_else(
            || "On 1 key".to_owned(),
            |(_, key)| format!("{} {} {}", key.cap.row(), key.cap.size(), key.legend),
        ),
        keys => format!("On {} keys", keys.len()),
    }
}

/// How many inks something has.
fn inks(count: usize) -> String {
    match count {
        1 => "1 ink".to_owned(),
        count => format!("{count} inks"),
    }
}

fn novelty<'a>(
    studio: &'a Studio,
    card: &'a NoveltyCard,
    chosen: Option<&Chosen>,
) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let (tone, state) = verdict(&card.state);
    let worn = worn_by(studio, &card.worn);
    let about = match card.inks.len() {
        0 => worn,
        count => format!("{worn} · {}", inks(count)),
    };
    let copy = column![
        container(label(title_of(card), SANS_SEMIBOLD, BASE, tokens.ink)).clip(true),
        container(label(about, MONO, MONO_SMALL, tokens.muted)).clip(true),
    ];
    let content = row![
        copy.spacing(2).width(Length::Fill),
        badge_mono(tokens, tone, state)
    ];
    let content = content.spacing(8).align_y(alignment::Vertical::Center);
    let art = Chosen::Novelty(card.name.clone());
    boxed_row(tokens, content.into(), chosen, art)
}

fn icon<'a>(
    tokens: &'static Tokens,
    card: &'a IconCard,
    chosen: Option<&Chosen>,
) -> Element<'a, Message> {
    let about = match (&card.problem, &card.glyph, card.size) {
        (Some(_), ..) => ("not right".to_owned(), tokens.error),
        (None, Some(glyph), _) => (format!("glyph “{glyph}”"), tokens.subtle),
        (None, None, Some([w, h])) => (format!("{w:.1} × {h:.1} mm"), tokens.subtle),
        (None, None, None) => (String::new(), tokens.subtle),
    };
    let content = row![
        container(label(
            format!("{}.svg", card.name),
            SANS_MEDIUM,
            BASE,
            tokens.ink
        ))
        .width(Length::Fill)
        .clip(true),
        label(about.0, MONO, MONO_SMALL, about.1),
    ];
    boxed_row(
        tokens,
        content.into(),
        chosen,
        Chosen::Icon(card.name.clone()),
    )
}

fn boxed_row<'a>(
    tokens: &'static Tokens,
    content: Element<'a, Message>,
    chosen: Option<&Chosen>,
    art: Chosen,
) -> Element<'a, Message> {
    let is_chosen = chosen == Some(&art);
    let content = row![content].align_y(alignment::Vertical::Center);
    let row = list_row(
        tokens,
        content,
        [8, 10],
        is_chosen,
        tell(legends::Message::ChooseArt(art)),
    );
    let ground = tokens.elevated;
    container(row)
        .style(move |_| container::Style {
            background: (!is_chosen).then(|| ground.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..container::Style::default()
        })
        .into()
}

// ------------------------------------------------------------------------------------ the middle

/// The cap of what is chosen, if it is drawn already.
pub fn shown(studio: &Studio) -> Option<&Shown> {
    let shown = studio.legends.drawn.cap.what.as_deref()?;
    let is_it = match (&shown.of, studio.own_art()?) {
        (Cap::Novelty(own, _), Chosen::Novelty(name)) | (Cap::Icon(own), Chosen::Icon(name)) => {
            *own == name
        }
        _ => false,
    };
    is_it.then_some(shown)
}

/// The cap's name and its printed top, for the bar.
pub fn about(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some(shown) = shown(studio) else {
        return space().into();
    };
    let top = shown.cap.top_rect();
    let size = format!("Printed top: {:.2} × {:.2} mm", top.width(), top.height());
    row![
        label(size, MONO, XS, tokens.canvas_ink),
        badge_mono(tokens, Tone::Brand, shown.cap.to_string()),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center)
    .into()
}

pub fn on_cap(studio: &Studio) -> Element<'_, Message> {
    responsive(move |area| {
        let tokens = studio.tokens;
        // As large as leaves room for what is below it.
        let height = (area.height - 250.0).clamp(180.0, 640.0);
        let width = (area.width - 48.0).min(600.0);
        let cap = container(cap(studio, height)).width(width);
        let below = container(column![wearers(studio), channels(studio)].spacing(14));
        let content = column![cap, below.width((area.width - 48.0).min(680.0))].spacing(18);
        let content = content.align_x(alignment::Horizontal::Center);
        let content = container(content).padding([18, 24]).center_x(Length::Fill);
        let content = iced::widget::scrollable(content);
        crate::components::thin_scrollbar(tokens, content.height(Length::Fill))
    })
    .into()
}

fn cap(studio: &Studio, height: f32) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let made = &studio.legends.drawn.cap;
    let shown = shown(studio);
    let is_novelty = matches!(studio.own_art(), Some(Chosen::Novelty(_)));
    let picture = canvas(PictureCanvas {
        picture: shown.map(|shown| &shown.picture),
        scale: studio.scale,
        sized: |size| tell(legends::Message::Sized(Slot::Cap, size)),
    });
    let guide = shown.map(|shown| {
        let top = shown.cap.top_rect();
        let verdict = match farthest(&shown.past) {
            Some(by) => format!("· {by:.2} mm off it"),
            None if shown.novelty.is_some() => "✓".to_owned(),
            // Nothing is on it that was checked.
            None => String::new(),
        };
        let label = format!(
            "Printed top · {:.1} × {:.1} mm {verdict}",
            top.width(),
            top.height()
        );
        let guide = GuideCanvas {
            tokens,
            shown,
            scale: studio.scale,
            label,
            is_movable: is_novelty && shown.key.is_some() && shown.novelty.is_some(),
            anchor: None,
            grip: studio.grip,
        };
        canvas(guide).width(Length::Fill).height(height)
    });
    let why = made.problem.as_ref().filter(|_| shown.is_none());
    let why = why.map(|why| {
        let why = label(why, SANS_MEDIUM, BASE, tokens.muted);
        container(why).center_x(Length::Fill).center_y(height)
    });
    let picture = picture.width(Length::Fill).height(height);
    let backdrop = if why.is_some() {
        tokens.surface
    } else {
        colour(studio.keyset.backdrop.hex)
    };
    let edge = tokens.divider;
    container(stack![picture, guide, why])
        .clip(true)
        .padding(1)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: line(edge, MEDIUM),
            ..container::Style::default()
        })
        .into()
}

/// What a key is called in a list.
fn name_of(studio: &Studio, at: KeyAt) -> String {
    let (kit, key) = studio.key(at);
    format!(
        "{} · {} · {} {}",
        key.legend,
        kit.id,
        key.cap.row(),
        key.cap.size()
    )
}

/// Searchable key picker replacing flat 200+ item dropdowns. Shows up to 8 matching keys as
/// clickable rows directly beneath the search input.
pub(super) fn key_picker<'a>(
    studio: &'a Studio,
    placeholder: &'a str,
    allow: impl Fn(&KeyRef) -> bool,
    on_pick: impl Fn(KeyRef) -> Message + 'a,
) -> Element<'a, Message> {
    const MAX_MATCHES: usize = 8;
    let tokens = studio.tokens;
    let query = studio.legends.key_search.trim();
    let input = text_input(placeholder, &studio.legends.key_search)
        .on_input(|text| tell(legends::Message::SearchKey(text)))
        .font(SANS)
        .size(XS + 1.0)
        .padding(iced::padding::horizontal(9).vertical(6))
        .style(move |_, status| input_style(tokens, status, true));

    // Keep `input` at a stable position inside `column!` whether results are open or empty,
    // otherwise toggling the root widget type drops keyboard focus after the first character.
    let dropdown = (!query.is_empty()).then(|| {
        let needle = query.to_lowercase();
        let query_tokens: Vec<&str> = needle.split_whitespace().collect();
        let mut ranked: Vec<((u8, usize, usize), KeyRef, String)> = Vec::new();
        for (order, (at, _, key)) in spatial::keys(&studio.keyset).enumerate() {
            let key_ref = at.in_file(&studio.keyset);
            if !allow(&key_ref) {
                continue;
            }
            let label_text = name_of(studio, at);
            let label_lower = label_text.to_lowercase();
            if !query_tokens.iter().all(|tok| label_lower.contains(tok)) {
                continue;
            }
            let legend_lower = key.legend.to_lowercase();
            let rank = if legend_lower == needle {
                0
            } else if query_tokens.iter().any(|tok| legend_lower == *tok) {
                1
            } else if legend_lower.starts_with(&needle) {
                2
            } else if query_tokens.iter().any(|tok| legend_lower.contains(tok)) {
                3
            } else {
                4
            };
            ranked.push(((rank, legend_lower.len(), order), key_ref, label_text));
        }
        ranked.sort_by_key(|(key, _, _)| *key);
        let total = ranked.len();
        let matches: Vec<(KeyRef, String)> = ranked
            .into_iter()
            .take(MAX_MATCHES)
            .map(|(_, key_ref, label_text)| (key_ref, label_text))
            .collect();
        let body: Element<'a, Message> = if matches.is_empty() {
            container(label("No matching keys", SANS, XS, tokens.muted))
                .padding([6, 8])
                .into()
        } else {
            let rows = matches.into_iter().map(|(key_ref, text_label)| {
                list_row(
                    tokens,
                    row![label(text_label, MONO, MONO_SMALL, tokens.ink)].width(Length::Fill),
                    [5, 8],
                    false,
                    on_pick(key_ref),
                )
            });
            let more = total.checked_sub(MAX_MATCHES).filter(|&n| n > 0).map(|n| {
                container(label(
                    format!("+{n} more — keep typing to narrow"),
                    SANS,
                    XS,
                    tokens.subtle,
                ))
                .padding([3, 8])
            });
            column![Column::with_children(rows).spacing(1), more]
                .spacing(2)
                .into()
        };
        container(body)
            .padding(4)
            .width(Length::Fill)
            .style(move |_| card(tokens.surface, tokens.brand_line))
    });
    column![input, dropdown].spacing(4).into()
}

/// The keys that wear the novelty, and how to put it on others via a searchable key picker.
fn wearers(studio: &Studio) -> Option<Element<'_, Message>> {
    let tokens = studio.tokens;
    let card = studio.own_novelty()?;
    let worn: Vec<(KeyRef, KeyAt)> = card
        .worn
        .iter()
        .filter_map(|at| Some((at.clone(), studio.key_at(at)?.0)))
        .collect();
    let put = |keys| tell(legends::Message::PutOn(keys));
    let wears = |at: &KeyRef| card.worn.contains(at);
    let selected = studio.selected_keys().into_iter().filter(|at| !wears(at));
    let selected: Vec<_> = selected.collect();
    let on_selected = (!selected.is_empty()).then(|| {
        let words = if selected.len() == 1 {
            "Put It on the Selected Key"
        } else {
            "Put It on the Selected Keys"
        };
        primary(tokens, words, "", Some(put(selected)))
    });
    let which: Element<_> = match &worn[..] {
        [] => words(tokens, "No key wears it yet. A 1u cap shows it."),
        [(_, only)] => {
            let worn = format!("Worn by {}", name_of(studio, *only));
            row![
                container(label(worn, SANS_MEDIUM, XS, tokens.canvas_ink)).clip(true),
                ghost(tokens, "Show the Key", Some(Message::ShowKey(*only))),
            ]
            .spacing(6)
            .align_y(alignment::Vertical::Center)
            .into()
        }
        several => {
            let all = Choice::new(
                Placed::All,
                format!("All {} keys that wear it", several.len()),
            );
            let each = several.iter().map(|(at, key)| {
                let name = format!("Worn by {}", name_of(studio, *key));
                Choice::new(Placed::On(at.clone()), name)
            });
            let chosen = match &studio.art_keys()[..] {
                [only] => Placed::On(only.clone()),
                _ => Placed::All,
            };
            let names = each.chain([all]).collect();
            list(tokens, names, Some(&chosen), |placed| {
                tell(legends::Message::ChooseKey(placed))
            })
        }
    };
    let picker = key_picker(
        studio,
        "Search key to apply… (Esc, Enter, R3)",
        |at| !card.worn.contains(at),
        |at| tell(legends::Message::PutOn(vec![at])),
    );
    let top_row = row![container(which).width(Length::Fill), on_selected]
        .spacing(8)
        .align_y(alignment::Vertical::Center);
    Some(column![top_row, picker].spacing(6).into())
}

/// The channels of the atlas in their colours, and where the novelty is in it.
fn channels(studio: &Studio) -> Option<Element<'_, Message>> {
    let tokens = studio.tokens;
    let shown = shown(studio)?;
    let atlas = studio.legends.drawn.atlas.what.as_ref();
    let part = atlas.and_then(|atlas| atlas.part.clone());
    let part = part.map(|part| {
        let edge = tokens.border;
        container(image(part).width(140).height(72))
            .padding(1)
            .style(move |_| container::Style {
                border: line(edge, 4.0),
                ..container::Style::default()
            })
    });
    let about = atlas.map(|atlas| atlas.about()).unwrap_or_default();
    let title = row![
        label(
            "3-Ink Channel Packing (legends.png)",
            SANS_SEMIBOLD,
            XS + 1.0,
            tokens.ink
        ),
        container(label(about, MONO, MONO_SMALL, tokens.subtle))
            .align_right(Length::Fill)
            .clip(true),
    ];
    let has = |channel: InkChannel| match &shown.novelty {
        Some(novelty) => novelty.inks().iter().any(|ink| ink.channel() == channel),
        None => matches!(shown.of, Cap::Icon(_)) && channel == InkChannel::Legend,
    };
    let channels = InkChannel::ALL.iter().map(|&channel| {
        let (letter, tint) = channel_colour(tokens, channel);
        let used = has(channel);
        let ink = ink_of(&shown.inks, channel);
        let name = if used {
            let own = ink.colour.name.clone();
            own.unwrap_or_else(|| ink.colour.hex.to_string())
        } else {
            "unused".to_owned()
        };
        let text = label(
            format!("{letter} → {channel} ({name})"),
            MONO,
            MONO_SMALL,
            tint,
        );
        let ground = tint.scale_alpha(if used { 0.22 } else { 0.1 });
        container(text)
            .padding([4, 7])
            .style(move |_| container::Style {
                background: Some(ground.into()),
                border: line(Color::TRANSPARENT, 4.0),
                ..container::Style::default()
            })
            .into()
    });
    let channels = Row::with_children(channels).spacing(8).wrap();
    let copy = column![title, channels].spacing(9).width(Length::Fill);
    let content = row![part, copy]
        .spacing(16)
        .align_y(alignment::Vertical::Center);
    let content = container(content).padding(14).width(Length::Fill);
    Some(
        content
            .style(|_| card(tokens.surface, tokens.divider))
            .into(),
    )
}

/// The channel of the atlas that an ink is in: its letter, and its colour in this theme.
pub fn channel_colour(tokens: &Tokens, channel: InkChannel) -> (&'static str, Color) {
    let (letter, dark, light) = match channel {
        InkChannel::Legend => ("R", 0xf8_71_71, 0xb9_1c_1c),
        InkChannel::Sub => ("G", 0x4a_de_80, 0x15_80_3d),
        InkChannel::Sub2 => ("B", 0x60_a5_fa, 0x1d_4e_d8),
    };
    let [_, r, g, b] = u32::to_be_bytes(if tokens.is_dark() { dark } else { light });
    (letter, Color::from_rgb8(r, g, b))
}

/// How an ink gets on the cap.
pub fn process(process: InkProcess) -> &'static str {
    process.as_str()
}
