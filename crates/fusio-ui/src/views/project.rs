//! A project that is open: the bar at the top, and the part of the studio that shows.

use iced::widget::{button, column, container, responsive, space, stack};
use iced::{Element, Length};

use super::{boards, export, import, inspector, kits, legends, panels, render};
use crate::app::{Message, Studio, Tab};
use crate::components::app_top_bar::app_top_bar;
use crate::components::{Tone, badge, ghost, hairline, primary};
use crate::panel::{Entry, Panel, Shelf};
use crate::theme::Tokens;

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let part = match studio.tab {
        Tab::Kits => kits::view(studio),
        Tab::Boards => boards::view(studio),
        Tab::Legends => legends::view(studio),
        Tab::Render => render::view(studio),
    };
    let part = container(part).height(Length::Fill);
    let page = column![top_bar(studio), hairline(tokens), part];
    let page = container(page).style(|_| tokens.chrome.into());
    let panel = studio.panel.as_ref();
    let panel = panel.filter(|_| kits::compared_editor(studio).is_none());
    let panel = panel.map(|panel| panels::view(studio, panel));
    stack![page, panel, export::view(studio), import::view(studio)].into()
}

/// The bar at the top. In a narrow window, or a large one at 130%, what can be done without gives way
/// to what leads somewhere: first the profile, then two words that everybody has a shortcut for.
fn top_bar(studio: &Studio) -> Element<'_, Message> {
    let bar = responsive(move |area| {
        // Two parts have more to do up here.
        let more = match studio.tab {
            Tab::Kits | Tab::Boards => 0.0,
            Tab::Legends => 170.0 * legends::actions(studio).len() as f32,
            Tab::Render => 110.0,
        };
        bar_with(studio, area.width - more)
    });
    container(bar).height(48).into()
}

/// The same for so much room.
fn bar_with(studio: &Studio, room: f32) -> Element<'_, Message> {
    let tokens = studio.tokens;
    let keyset = &studio.keyset;
    let profile = inspector::profile_name(keyset.profile);
    let profile = format!("{profile} · {} bottom", keyset.bottom_row);
    let entries = Entry::all(&studio.compiled, studio.failed.as_deref());
    let of = |shelf| {
        let entries = entries.iter().filter(|entry| entry.shelf() == shelf);
        entries.count()
    };
    let state = match (of(Shelf::Errors), of(Shelf::Hints)) {
        _ if studio.failed.is_some() => badge(tokens, Tone::Error, "Cannot draw"),
        (0, 0) => badge(tokens, Tone::Ok, "No issues"),
        (0, hints) => badge(tokens, Tone::Warn, count(hints, "hint")),
        (errors, _) => badge(tokens, Tone::Error, count(errors, "issue")),
    };
    let state = button(state)
        .padding(0)
        .on_press(match studio.panel {
            Some(Panel::Problems(_)) => Message::ClosePanel,
            _ => Message::Open(Panel::Problems(Shelf::All)),
        })
        .style(|_, _| button::Style::default());
    let history = studio.project.history();
    let mut actions = Vec::new();
    if room >= 1170.0 {
        let (undo, redo) = (history.undo_label(), history.redo_label());
        actions.push(ghost(tokens, "Undo", undo.map(|_| Message::Undo)));
        actions.push(ghost(tokens, "Redo", redo.map(|_| Message::Redo)));
    }
    actions.push(state.into());
    // What only one part of the studio has to do up here.
    actions.extend(match studio.tab {
        Tab::Kits | Tab::Render => Vec::new(),
        Tab::Boards => boards::actions(studio),
        Tab::Legends => legends::actions(studio),
    });
    actions.push(ghost(tokens, "Settings", Some(Message::Settings)));
    actions.push(ghost(tokens, "Projects", Some(Message::Projects)));
    if studio.tab == Tab::Render {
        actions.extend(render::actions(studio));
    } else {
        actions.push(primary(tokens, "Render", "Ctrl R", Some(Message::Render)));
    }
    let tabs = Tab::ALL.map(|tab| (tab.name(), tab == studio.tab, Message::Go(tab)));
    let profile = (room >= 1300.0).then_some(profile);
    app_top_bar(tokens, &keyset.name, profile, tabs, room >= 1010.0, actions)
}

/// A column of a fixed width at the side of a part.
pub fn side<'a>(
    tokens: &'static Tokens,
    content: Element<'a, Message>,
    width: f32,
) -> Element<'a, Message> {
    let panel = container(content).width(width).height(Length::Fill);
    panel.style(|_| tokens.surface.into()).into()
}

/// The line between two columns.
pub fn vertical<'a>(tokens: &'static Tokens) -> Element<'a, Message> {
    let line = container(space().width(1).height(Length::Fill));
    line.style(|_| tokens.divider.into()).into()
}

/// `1 issue`, `2 issues`.
pub fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// `3,872`
pub fn thousands(n: usize) -> String {
    if n < 1000 {
        return n.to_string();
    }
    format!("{},{:03}", n / 1000, n % 1000)
}
