//! Legends of the keyset's own: a cap with the one that is worked on, and all that it can be.

use std::collections::HashSet;

use fusio_core::JsonPath;
use fusio_core::kit::keyset::KEYSET_FILE;
use fusio_core::schema::{LegendContent, LegendEntry, LegendItem};
use fusio_core::surface::fonts::BundledFont;
use fusio_core::surface::icons::BuiltinIcon;
use fusio_core::surface::legends::model::DEFAULT_INSET;
use fusio_core::surface::{Anchor, InkChannel};
use fusio_studio::edit::{Edit, KeyChange};
use fusio_studio::typography::{items, keys_with, problem_at};
use iced::widget::{Column, Row, button, canvas, column, container, responsive, row, space, stack};
use iced::{Color, Element, Length, alignment};

use super::novelties::key_picker;
use super::rules::named;
use super::{EDGE, inspected, over, tell, words};
use crate::app::{Message, Studio};
use crate::canvas::guide_canvas::GuideCanvas;
use crate::canvas::picture_canvas::PictureCanvas;
use crate::components::{
    Choice, Tone, anchor_grid, badge_mono, cross, danger, field, ghost, label, list, list_row,
    note, primary, secondary, section_header, section_header_with, segments, select,
};
use crate::icons::colour;
use crate::legends::drawing::{Cap, Shown};
use crate::legends::fields::{Field as Own, in_field};
use crate::legends::{self, Screen, Slot};
use crate::theme::{BASE, MEDIUM, MONO, MONO_SMALL, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, XS, line};
use crate::typing::Field;

/// Left sidebar for the full-stage Custom Legend Canvas: custom legends list + fonts reference.
pub fn lists(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some(file) = studio.own_file() else {
        return space().into();
    };
    let chosen_id = studio.own_legend().map(|(id, _)| id);
    let rows: Vec<Element<'_, Message>> = file
        .legends
        .iter()
        .map(|(id, entry)| {
            let is_on = chosen_id == Some(id);
            let item_n = items(entry).len();
            let worn_n = keys_with(id, studio.project.now()).len();
            let sub = format!(
                "{item_n} item{} · {worn_n} key{}",
                if item_n == 1 { "" } else { "s" },
                if worn_n == 1 { "" } else { "s" }
            );
            let copy = column![
                container(label(id, SANS_SEMIBOLD, BASE, tokens.ink)).clip(true),
                label(sub, MONO, MONO_SMALL, tokens.muted),
            ]
            .spacing(2)
            .width(Length::Fill);
            let row = list_row(
                tokens,
                row![copy].align_y(alignment::Vertical::Center),
                [7, 10],
                is_on,
                tell(legends::Message::ChooseLegend(id.to_owned())),
            );
            let ground = tokens.elevated;
            container(row)
                .style(move |_| container::Style {
                    background: (!is_on).then(|| ground.into()),
                    border: line(Color::TRANSPARENT, SMALL),
                    ..container::Style::default()
                })
                .into()
        })
        .collect();
    let none = rows.is_empty().then(|| {
        words(
            tokens,
            "No custom legends yet. Click + Add to design one on the full-stage cap canvas.",
        )
    });
    let upper = column![
        section_header_with(
            tokens,
            "Custom Legends",
            file.legends.len(),
            "+ Add",
            tell(legends::Message::AddLegend),
        ),
        none,
        Column::with_children(rows).spacing(5),
    ]
    .spacing(6);
    let hint = container(words(
        tokens,
        "Drag text or icons on the cap canvas (0.25 mm snap) or click any 3×3 anchor dot.",
    ))
    .padding(10)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(tokens.chrome.into()),
        border: line(tokens.divider, SMALL),
        ..container::Style::default()
    });
    let lower = container(hint).padding(iced::padding::horizontal(EDGE).bottom(EDGE));
    over(tokens, upper.into(), lower.into())
}

/// Summary readout shown on the right side of the Legends toolbar when in Custom Legend Canvas.
pub fn about(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some((id, legend)) = studio.own_legend() else {
        return label(
            "Create a custom legend to compose on the stage",
            MONO,
            XS,
            tokens.canvas_ink,
        )
        .into();
    };
    let item = items(legend).get(studio.own_item());
    let readout = item.map_or_else(
        || id.to_owned(),
        |it| format!("{id} · dx {:+.2} mm, dy {:+.2} mm", it.dx, it.dy),
    );
    let count = items(legend).len();
    let count_badge = if count == 1 {
        "1 item".to_owned()
    } else {
        format!("{count} items")
    };
    row![
        label(readout, MONO, XS, tokens.canvas_ink),
        badge_mono(tokens, Tone::Brand, count_badge),
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// Center full-stage Custom Legend Canvas with draggable active item and clickable 3×3 anchor dots.
pub fn stage(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some((id, legend)) = studio.own_legend() else {
        let prompt = column![
            label(
                "Custom Legend Canvas",
                SANS_SEMIBOLD,
                BASE + 2.0,
                tokens.ink
            ),
            words(
                tokens,
                "Compose multi-item legends with text, icons, 3×3 anchors, and drag positioning."
            ),
            primary(
                tokens,
                "+ New Custom Legend",
                "",
                Some(tell(legends::Message::AddLegend))
            ),
        ]
        .spacing(12)
        .align_x(alignment::Horizontal::Center);
        return container(prompt).center(Length::Fill).into();
    };
    let active_anchor = items(legend).get(studio.own_item()).map(|it| it.at);
    let id_owned = id.to_owned();
    responsive(move |area| {
        let height = (area.height - 200.0).clamp(220.0, 560.0);
        let width = (area.width - 48.0).min(560.0);
        let cap = container(stage_cap(studio, &id_owned, active_anchor, height)).width(width);
        let apply = container(stage_apply(studio, &id_owned)).width((area.width - 48.0).min(640.0));
        let content = column![cap, apply]
            .spacing(16)
            .align_x(alignment::Horizontal::Center);
        let content = container(content).padding([18, 24]).center_x(Length::Fill);
        crate::components::thin_scrollbar(
            tokens,
            iced::widget::scrollable(content).height(Length::Fill),
        )
    })
    .into()
}

fn stage_cap<'a>(
    studio: &'a Studio,
    id: &str,
    active_anchor: Option<Anchor>,
    height: f32,
) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let made = &studio.legends.drawn.cap;
    let of_this = |shown: &&Shown| matches!(&shown.of, Cap::Legend(own) if own == id);
    let shown = made.what.as_deref().filter(of_this);
    let picture = canvas(PictureCanvas {
        picture: shown.map(|shown| &shown.picture),
        scale: studio.scale,
        sized: |size| tell(legends::Message::Sized(Slot::Cap, size)),
    });
    let guide = shown.map(|shown| {
        let top = shown.cap.top_rect();
        let label = format!(
            "Drag item · click 3×3 anchor dots · {:.1} × {:.1} mm",
            top.width(),
            top.height()
        );
        let guide = GuideCanvas {
            tokens,
            shown,
            scale: studio.scale,
            label,
            is_movable: active_anchor.is_some(),
            anchor: active_anchor,
            grip: studio.grip,
        };
        canvas(guide).width(Length::Fill).height(height)
    });
    let picture = picture.width(Length::Fill).height(height);
    let backdrop = match &made.problem {
        Some(_) => tokens.elevated,
        None => colour(studio.keyset.backdrop.hex),
    };
    let edge = tokens.divider;
    let cap = container(stack![picture, guide]).padding(1).clip(true);
    let cap = cap.style(move |_| container::Style {
        background: Some(backdrop.into()),
        border: line(edge, MEDIUM),
        ..container::Style::default()
    });
    let about = match (&made.problem, shown) {
        (Some(why), _) => why.clone(),
        (None, Some(shown)) => match &shown.key {
            Some(key) => format!("Showing on {} of {}", shown.cap, key.kit),
            None => format!("Preview on {} (no key prints it yet)", shown.cap),
        },
        (None, None) => String::new(),
    };
    column![cap, words(tokens, about)].spacing(6).into()
}

fn stage_apply<'a>(studio: &'a Studio, id: &str) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let own = keys_with(id, studio.project.now());
    let id_owned = id.to_owned();
    let picker = key_picker(
        studio,
        "Apply to key… (Esc, Enter, R3)",
        |at| !own.contains(at),
        move |at| tell(legends::Message::PutLegendOn(id_owned.clone(), vec![at])),
    );
    column![
        section_header(tokens, "Apply Custom Legend to Key", Some(own.len())),
        picker,
    ]
    .spacing(6)
    .into()
}

/// Right inspector wrapper for `Screen::Custom`.
pub fn inspector(studio: &Studio) -> Element<'_, Message> {
    inspected(studio, view(studio), None, KEYSET_FILE)
}

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let Some(file) = studio.own_file() else {
        return space().into();
    };
    let title = section_header_with(
        tokens,
        "Legends of Your Own",
        file.legends.len(),
        "+ Add",
        tell(legends::Message::AddLegend),
    );
    let Some((id, legend)) = studio.own_legend() else {
        let about = "A word, an icon or several of them under a name of yours, for keys to print.";
        return column![title, words(tokens, about)].spacing(4).into();
    };
    let names = file.legends.names();
    let names = names
        .map(|name| Choice::new(name.to_owned(), name))
        .collect();
    let choose = list(tokens, names, Some(&id.to_owned()), |id| {
        tell(legends::Message::ChooseLegend(id))
    });
    let place = JsonPath::root().key("legends").key(id);
    let problem = problem_at(&studio.compiled.errors, &place);
    let problem = problem.map(|problem| note(&problem.message, tokens.error, tokens.error_soft));
    let base = match legend {
        LegendEntry::Extended { base, .. } => &**base,
        LegendEntry::Items { .. } => "",
    };
    let preview = (studio.legends.screen != Screen::Custom).then(|| on_cap(studio, id));
    column![
        column![title, choose].spacing(4),
        preview,
        problem,
        row![
            field(studio, "Name", Field::InLegends(Own::LegendName), id, ""),
            field(
                studio,
                "Built On (legend)",
                Field::InLegends(Own::Base),
                base,
                ""
            ),
        ]
        .spacing(8),
        chips(studio, legend),
        item(studio, legend),
        whole(studio, legend),
        keys(studio, id),
    ]
    .spacing(9)
    .into()
}

/// A cap with the legend on it.
fn on_cap<'a>(studio: &'a Studio, id: &str) -> Element<'a, Message> {
    const HEIGHT: f32 = 152.0;
    let tokens = studio.tokens;
    let made = &studio.legends.drawn.cap;
    let of_this = |shown: &&Shown| matches!(&shown.of, Cap::Legend(own) if own == id);
    let shown = made.what.as_deref().filter(of_this);
    let picture = canvas(PictureCanvas {
        picture: shown.map(|shown| &shown.picture),
        scale: studio.scale,
        sized: |size| tell(legends::Message::Sized(Slot::Cap, size)),
    });
    let guide = shown.map(|shown| {
        let guide = GuideCanvas {
            tokens,
            shown,
            scale: studio.scale,
            label: String::new(),
            is_movable: false,
            anchor: None,
            grip: studio.grip,
        };
        canvas(guide).width(Length::Fill).height(HEIGHT)
    });
    let picture = picture.width(Length::Fill).height(HEIGHT);
    let backdrop = match &made.problem {
        Some(_) => tokens.elevated,
        None => colour(studio.keyset.backdrop.hex),
    };
    let edge = tokens.divider;
    let cap = container(stack![picture, guide]).padding(1).clip(true);
    let cap = cap.style(move |_| container::Style {
        background: Some(backdrop.into()),
        border: line(edge, MEDIUM),
        ..container::Style::default()
    });
    let about = match (&made.problem, shown) {
        (Some(why), _) => why.clone(),
        (None, Some(shown)) => match &shown.key {
            Some(key) => format!("On {} of {}", shown.cap, key.kit),
            None => format!("On {}, as no key prints it yet", shown.cap),
        },
        (None, None) => String::new(),
    };
    column![cap, words(tokens, about)].spacing(5).into()
}

/// Collapsible advanced margins & font override section for the whole legend.
fn whole<'a>(studio: &'a Studio, legend: &'a LegendEntry) -> Option<Element<'a, Message>> {
    let tokens = studio.tokens;
    let LegendEntry::Items {
        inset,
        spacing,
        family,
        ..
    } = legend
    else {
        return None;
    };
    let expanded = studio.legends.advanced;
    let chevron = if expanded { "▾" } else { "▸" };
    let toggle = ghost(
        tokens,
        format!("{chevron} Advanced margins & font override"),
        Some(tell(legends::Message::ToggleAdvanced)),
    );
    if !expanded {
        return Some(toggle);
    }
    let mm = |value: f64| format!("{value:.2}");
    let [x, y] = inset.unwrap_or([DEFAULT_INSET.x, DEFAULT_INSET.y]);
    let face = faces(studio, "Font", family.as_ref(), |face| {
        studio.with_legend(|legend| {
            if let LegendEntry::Items { family, .. } = legend {
                *family = face;
            }
        })
    });
    let content = column![
        toggle,
        row![
            field(
                studio,
                "Inset X",
                Field::InLegends(Own::InsetX),
                mm(x),
                "mm"
            ),
            field(
                studio,
                "Inset Y",
                Field::InLegends(Own::InsetY),
                mm(y),
                "mm"
            ),
            field(
                studio,
                "Spacing",
                Field::InLegends(Own::Spacing),
                mm(*spacing),
                "mm"
            ),
        ]
        .spacing(6),
        face,
    ];
    Some(content.spacing(8).into())
}

/// The face of something: that of the others, or another one.
fn faces<'a>(
    studio: &'a Studio,
    name: &'a str,
    chosen: Option<&String>,
    choose: impl Fn(Option<String>) -> Option<Edit> + 'a,
) -> Element<'a, Message> {
    let own = studio.own_file();
    let own = own.into_iter().flat_map(|file| file.fonts.faces.names());
    let bundled = BundledFont::ALL.iter();
    let names = own.chain(bundled.map(|font| font.as_str()));
    let names = names.map(|name| Choice::new(Some(name.to_owned()), name));
    let names = std::iter::once(Choice::new(None, "As the others")).chain(names);
    select(
        studio.tokens,
        name,
        names.collect(),
        Some(&chosen.cloned()),
        move |face| choose(face).map_or(Message::Submit, Message::Edit),
    )
}

/// The texts and icons of a legend, to choose one, and to add more.
fn chips<'a>(studio: &'a Studio, legend: &'a LegendEntry) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let chosen = studio.own_item();
    let chips = items(legend).iter().enumerate().map(|(n, item)| {
        let name = match &item.content {
            LegendContent::Text(text) => in_field(text),
            LegendContent::Icon(icon) => format!("◇ {icon}"),
        };
        let is_chosen = n == chosen;
        let ink = if is_chosen { tokens.ink } else { tokens.muted };
        let name = container(label(name, SANS_MEDIUM, XS, ink))
            .max_width(120)
            .clip(true);
        button(name)
            .padding([4, 8])
            .on_press(tell(legends::Message::ChooseItem(n)))
            .style(move |_, status| {
                let ground = match status {
                    _ if is_chosen => Some(tokens.elevated),
                    button::Status::Hovered => Some(tokens.hover),
                    _ => None,
                };
                let edge = if is_chosen {
                    tokens.brand
                } else {
                    tokens.border
                };
                button::Style {
                    background: ground.map(Into::into),
                    border: line(edge, SMALL),
                    ..button::Style::default()
                }
            })
            .into()
    });
    let add = |name, content| ghost(tokens, name, Some(tell(legends::Message::AddItem(content))));
    let more = [
        add("+ Text", LegendContent::Text("Text".to_owned())),
        add("+ Icon", LegendContent::Icon(BuiltinIcon::Up.to_string())),
    ];
    let remove = studio.without_item();
    let remove = remove.map(|edit| cross(tokens, Message::Edit(edit)));
    let chips = Row::with_children(chips.chain(remove).chain(more)).spacing(4);
    chips.align_y(alignment::Vertical::Center).wrap().into()
}

/// One text or icon of a legend.
fn item<'a>(studio: &'a Studio, legend: &'a LegendEntry) -> Option<Element<'a, Message>> {
    let tokens = studio.tokens;
    let item = items(legend).get(studio.own_item())?;
    let change = |change: &dyn Fn(&mut LegendItem)| studio.with_item(change).map(Message::Edit);
    let mm = |value: f64| format!("{value:.2}");
    let (content, unit, usual) = match &item.content {
        LegendContent::Text(text) => {
            let face = item.family.clone().map(Into::into);
            let usual = studio.keyset.context.modifier_size(face.as_ref());
            let text = field(
                studio,
                "Text, \\n for a new line",
                Field::InLegends(Own::Text),
                in_field(text),
                "",
            );
            (text, "mm", usual.unwrap_or_default())
        }
        LegendContent::Icon(icon) => (icons(studio, icon), "×", 1.0),
    };
    let size = mm(item.size.unwrap_or(usual));
    let anchors = anchor_grid(tokens, Some(item.at), |at: Anchor| {
        change(&|item| item.at = at)
    });
    let places = column![
        field(
            studio,
            "Move X",
            Field::InLegends(Own::Dx),
            mm(item.dx),
            "mm"
        ),
        field(
            studio,
            "Move Y",
            Field::InLegends(Own::Dy),
            mm(item.dy),
            "mm"
        ),
    ];
    let inks = InkChannel::ALL.iter().map(|&ink| {
        let press = change(&|item| item.ink = ink);
        (ink.as_str(), item.ink == ink, press)
    });
    let inks = segments(tokens, inks.collect::<Vec<_>>(), Length::Fill);
    let is_text = matches!(item.content, LegendContent::Text(_));
    let hangs = is_text.then(|| {
        let by = |name, centred| {
            let press = change(&|item| item.centred = centred);
            (name, item.centred == centred, press)
        };
        let hangs = segments(
            tokens,
            [by("Edge", false), by("Middle", true)],
            Length::Fill,
        );
        container(named(tokens, "Hangs By Its", hangs)).width(Length::FillPortion(4))
    });
    // The only text of a legend has the legend's.
    let has_own = items(legend).len() > 1 || matches!(legend, LegendEntry::Extended { .. });
    let face = (is_text && has_own).then(|| {
        faces(studio, "Font of This Text", item.family.as_ref(), |face| {
            studio.with_item(|item| item.family = face)
        })
    });
    let content = column![
        row![
            container(content).width(Length::FillPortion(3)),
            container(field(
                studio,
                "Size",
                Field::InLegends(Own::Size),
                size,
                unit
            ))
            .width(Length::FillPortion(2)),
        ]
        .spacing(8),
        row![anchors, places.spacing(6)].spacing(12),
        row![
            container(named(tokens, "Ink", inks)).width(Length::FillPortion(6)),
            hangs,
        ]
        .spacing(8),
        face,
    ];
    Some(content.spacing(8).into())
}

/// The names of the icons that there are, built in or of the project's own, each once.
pub fn icon_names(studio: &Studio) -> Vec<String> {
    let own = studio
        .artwork()
        .into_iter()
        .flat_map(|artwork| &artwork.icons);
    let own = own
        .filter(|icon| icon.glyph.is_none())
        .map(|icon| icon.name.clone());
    let written = studio
        .own_file()
        .into_iter()
        .flat_map(|file| file.icons.names());
    let built_in = BuiltinIcon::ALL.iter().map(ToString::to_string);
    // One may be a file and in the keyset as well, and either can stand for a built-in one.
    let mut known = HashSet::new();
    let names = own.chain(written.map(str::to_owned)).chain(built_in);
    names.filter(|name| known.insert(name.clone())).collect()
}

fn icons<'a>(studio: &'a Studio, chosen: &str) -> Element<'a, Message> {
    let names = icon_names(studio).into_iter();
    let names = names.map(|name| Choice::new(name.clone(), name)).collect();
    select(
        studio.tokens,
        "Icon",
        names,
        Some(&chosen.to_owned()),
        |icon| {
            let edit = studio.with_item(|item| item.content = LegendContent::Icon(icon));
            edit.map_or(Message::Submit, Message::Edit)
        },
    )
}

/// The keys that print it, and what can be done with all of it.
fn keys<'a>(studio: &'a Studio, id: &str) -> Element<'a, Message> {
    let tokens = studio.tokens;
    let own = keys_with(id, studio.project.now());
    let shown: Vec<_> = own
        .iter()
        .filter_map(|at| Some(studio.key_at(at)?.0))
        .collect();
    let selected = studio.selected_keys();
    let others: Vec<_> = selected
        .into_iter()
        .filter(|key| !own.contains(key))
        .collect();
    let print = (!others.is_empty()).then(|| {
        let name = match others.len() {
            1 => "Print It on the Selected Key".to_owned(),
            keys => format!("Print It on {keys} Selected Keys"),
        };
        let change = KeyChange {
            legend: Some(id.to_owned()),
            form: Some(None),
            art: Some(None),
            prints: Some(None),
            ..KeyChange::default()
        };
        secondary(
            tokens,
            name,
            Message::Edit(Edit::ChangeKeys {
                keys: others,
                change,
            }),
        )
    });
    let on = match own.len() {
        0 => "No key prints it".to_owned(),
        1 => "On 1 key".to_owned(),
        keys => format!("On {keys} keys"),
    };
    let see = (!shown.is_empty()).then_some(Message::Select(shown));
    let foot = row![
        ghost(tokens, on, see),
        space::horizontal(),
        danger(
            tokens,
            "Delete Legend",
            Message::Edit(Edit::DeleteLegend(id.to_owned()))
        ),
    ];
    let foot = foot.align_y(alignment::Vertical::Center);
    column![print, foot].spacing(8).into()
}
