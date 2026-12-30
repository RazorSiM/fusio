//! Which of QMK's keyboards the kits fit: how many, of which kinds, and which caps would win the most.

use fusio_core::layout::survey::Step;
use fusio_core::qmk::archive::MEGABYTES;
use fusio_studio::audit::{Audit, family_name, percent, share, thousands};
use fusio_studio::compiled::MissingCap;
use iced::widget::{Column, column, container, row, scrollable, space, text};
use iced::{Element, Length, alignment};

use super::boards::{cap_words, invitation, switch};
use super::project::count;
use crate::app::{self, Studio};
use crate::audit::{Exported, Message, Over};
use crate::boards;
use crate::components::{
    Choice, Tone, badge, badge_mono, card, ghost, hairline, label, link, list, note, number_card,
    primary, secondary, section_header, share_bar, tag, tag_button, tags, thin_scrollbar,
};
use crate::qmk::{self, Qmk};
use crate::theme::{MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, Tokens, XS};

/// How many of the steps show at first: these win the most, and what is below them stays in view.
const FIRST_STEPS: usize = 4;

/// How many keyboards show that lack only a few caps.
const NEAREST: usize = 8;

fn tell(message: Message) -> app::Message {
    boards::tell(boards::Message::InAudit(message))
}

pub fn view(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let audit = studio.boards.counting.audit();
    let content = match audit {
        Some(audit) => counted(studio, audit),
        None => nothing_yet(studio),
    };
    let content = container(content).width(Length::Fill).height(Length::Fill);
    let content = content.style(|_| tokens.canvas.into());
    column![bar(studio), hairline(tokens), content].into()
}

fn bar(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let counting = &studio.boards.counting;
    let audit = counting.audit();
    let date =
        audit.map(|audit| badge_mono(tokens, Tone::Neutral, format!("QMK {}", audit.date())));
    let fetch = app::Message::InQmk(qmk::Message::Fetch);
    let refresh = match &studio.qmk {
        Qmk::Coming(Some(news)) => Some(badge(tokens, Tone::Brand, format!("Fetching {news}"))),
        Qmk::Coming(None) => Some(badge(tokens, Tone::Brand, "Reading QMK's keyboards")),
        Qmk::Here(_) => Some(ghost(tokens, "Refresh QMK", Some(fetch))),
        _ => None,
    };
    let old = (audit.is_some() && counting.is_old())
        .then(|| badge(tokens, Tone::Brand, "Counting again…"));
    let say = |words: String, tone| badge(tokens, tone, words);
    let export = |over| tell(Message::Export(over));
    let exported = match &counting.exported {
        None => None,
        Some(Exported::Asks) => Some(
            row![
                say("coverage.json is there already".to_owned(), Tone::Warn),
                secondary(tokens, "Replace It", export(Over::Write)),
                secondary(tokens, "Keep Both", export(Over::Beside)),
                ghost(tokens, "Cancel", Some(tell(Message::KeepOld))),
            ]
            .spacing(6),
        ),
        Some(Exported::Written(file)) => Some(row![say(format!("Written to {file}"), Tone::Ok)]),
        Some(Exported::Failed(why)) => Some(row![say(why.clone(), Tone::Error)]),
    };
    let asks = counting.exported == Some(Exported::Asks);
    let report = (audit.is_some() && !asks)
        .then(|| secondary(tokens, "Export JSON Report", export(Over::Ask)));
    let bar = row![
        switch(studio),
        space::horizontal(),
        old,
        exported,
        date,
        refresh,
        report,
    ];
    let bar = container(bar.spacing(8).align_y(alignment::Vertical::Center));
    let bar = bar.padding([8, 14]).width(Length::Fill);
    bar.style(|_| tokens.surface.into()).into()
}

/// What it says before there is a count.
fn nothing_yet(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let fetch = app::Message::InQmk(qmk::Message::Fetch);
    let title = "How many keyboards do your kits fit?";
    let (about, action) = match &studio.qmk {
        Qmk::Absent => (
            format!(
                "QMK's repository has the layouts of some 3,000 keyboards. It has to be fetched once, \
                 about {MEGABYTES} MB, and then stays on this computer."
            ),
            Some(("Fetch QMK's Keyboards", fetch)),
        ),
        Qmk::Coming(Some(news)) => (format!("Fetching {news}"), None),
        Qmk::Failed(why) => (why.clone(), Some(("Try Again", fetch))),
        Qmk::Unasked | Qmk::Coming(None) => ("Reading QMK's keyboards…".to_owned(), None),
        Qmk::Here(_) => ("Counting…".to_owned(), None),
    };
    invitation(tokens, title, about, action)
}

fn counted<'a>(studio: &'a Studio, audit: &'a Audit) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let failed = match &studio.qmk {
        Qmk::Failed(why) => Some(column![
            note(why, tokens.error, tokens.error_soft),
            row![
                secondary(
                    tokens,
                    "Read the Last One",
                    app::Message::InQmk(qmk::Message::Read)
                ),
                secondary(
                    tokens,
                    "Try Again",
                    app::Message::InQmk(qmk::Message::Fetch)
                ),
            ]
            .spacing(8),
        ]),
        _ => None,
    };
    let content = column![
        failed.map(|failed| failed.spacing(8)),
        numbers(tokens, audit),
        row![
            container(families(tokens, audit)).width(Length::FillPortion(4)),
            container(advice(studio, audit)).width(Length::FillPortion(5)),
        ]
        .spacing(18),
        nearest(studio, audit),
    ];
    let content = container(content.spacing(18)).padding(iced::padding::all(24).top(22));
    thin_scrollbar(tokens, scrollable(content).height(Length::Fill))
}

/// The four numbers at the top.
fn numbers<'a>(tokens: &'static Tokens, audit: &Audit) -> Element<'a, app::Message> {
    let totals = audit.survey.totals;
    let kits = match &audit.kits[..] {
        [only] => format!("With {only} alone"),
        kits @ ([_, _] | [_, _, _]) => format!("With {}", kits.join(" + ")),
        kits => format!("With all {} kits, the first ones first", kits.len()),
    };
    let near = audit.near();
    let near_share = share(near, totals.keyboards);
    let fitting = totals.fitting();
    let per_cap = fitting as f64 / audit.caps.max(1) as f64;
    let ink = match percent(fitting, totals.keyboards) {
        60.0.. => tokens.ok,
        _ => tokens.warn,
    };
    let cards = [
        number_card(
            tokens,
            "Keyboards That Fit",
            (share(fitting, totals.keyboards), ink),
            format!("{} / {}", thousands(fitting), thousands(totals.keyboards)),
            kits,
        ),
        number_card(
            tokens,
            "Near Misses (1 to 3 Caps)",
            (thousands(near), tokens.brand),
            format!("+{near_share} to win"),
            "So few caps are all that they lack".to_owned(),
        ),
        number_card(
            tokens,
            "As Designed",
            (thousands(totals.as_designed), tokens.ok),
            "of these keyboards".to_owned(),
            "With their own legends on every key".to_owned(),
        ),
        number_card(
            tokens,
            "Your Kits",
            (thousands(audit.caps), tokens.ink),
            format!("caps · {}", count(audit.kits.len(), "kit")),
            format!("{per_cap:.1} keyboards for each cap"),
        ),
    ];
    iced::widget::Row::with_children(cards).spacing(14).into()
}

fn panel<'a>(
    tokens: &'static Tokens,
    content: Column<'a, app::Message>,
) -> Element<'a, app::Message> {
    container(content)
        .padding([12, 18])
        .width(Length::Fill)
        .style(|_| card(tokens.surface, tokens.divider))
        .into()
}

fn families<'a>(tokens: &'static Tokens, audit: &Audit) -> Element<'a, app::Message> {
    let mut families = audit.survey.families.clone();
    let of =
        |share: &fusio_core::layout::survey::FamilyShare| percent(share.fitting(), share.keyboards);
    families.sort_by(|a, b| of(b).total_cmp(&of(a)));
    let number = families.len();
    let bars = families.iter().map(|own| {
        let says = format!(
            "{:.0}% · {}/{}",
            of(own).floor(),
            thousands(own.fitting()),
            thousands(own.keyboards)
        );
        share_bar(tokens, family_name(own.family), of(own), says)
    });
    let standard = &audit.survey.standard;
    let fitting = standard
        .iter()
        .filter(|layout| layout.status.fits())
        .count();
    let totals = audit.survey.totals;
    let unknown = totals.unknown_only;
    let unknown = (unknown > 0).then(|| {
        let unknown = thousands(unknown);
        format!("The kits fit {unknown} more but for keys whose legend nobody knows, like a knob.")
    });
    let wrong_row = totals.wrong_row;
    let wrong_row = (wrong_row > 0).then(|| {
        let how = "only have caps of a wrong row on some keys, and do not count.";
        format!("{} {how}", count(wrong_row, "keyboard"))
    });
    let all = standard.len();
    let standard =
        (all > 0).then(|| format!("They fit {fitting} of QMK's {all} standard layouts."));
    let unchecked = totals.unchecked;
    let unchecked = (unchecked > 0).then(|| {
        format!(
            "Cannot be checked, and so not counted: {}.",
            thousands(unchecked)
        )
    });
    let first = "These are designs and not units sold, and all revisions of a keyboard are one.";
    let words = [
        Some(first.to_owned()),
        wrong_row,
        unknown,
        standard,
        unchecked,
    ];
    let words = words.into_iter().flatten().collect::<Vec<_>>().join(" ");
    let words = text(words).font(SANS).size(XS).color(tokens.subtle);
    let content = column![
        section_header(tokens, "Coverage by Kind of Keyboard", Some(number)),
        Column::with_children(bars),
        space().height(4),
        hairline(tokens),
        words,
    ];
    panel(tokens, content.spacing(6))
}

fn advice<'a>(studio: &'a Studio, audit: &'a Audit) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let steps = &audit.survey.advice;
    let kit = studio.kit_for_audit();
    let kits = studio.keyset.kits.iter();
    let kits = kits
        .map(|kit| Choice::new(kit.id.clone(), &kit.id))
        .collect();
    let chosen = kit.map(str::to_owned);
    let choose = list(tokens, kits, chosen.as_ref(), |kit| {
        tell(Message::Into(kit))
    });
    let into = row![
        label("Caps go to", SANS_MEDIUM, XS, tokens.muted),
        container(choose).width(150),
    ];
    let into = into.spacing(8).align_y(alignment::Vertical::Center);
    let about = if steps.is_empty() {
        "There is nothing to add that would win another keyboard."
    } else {
        "Each step adds to those before. Keys whose legend nobody knows are left out, and the numbers in \
         all have the keyboards that fit but for these."
    };
    let about = text(about).font(SANS).size(XS).color(tokens.subtle);
    let is_old = studio.boards.counting.is_old();
    let all = audit.survey.totals.keyboards;
    let shows_all = studio.boards.counting.shows_all;
    let more = steps.len().saturating_sub(FIRST_STEPS);
    let words = if shows_all {
        "Show Fewer".to_owned()
    } else {
        format!("Show {more} More")
    };
    let more = (more > 0).then(|| link(tokens, words, tell(Message::ShowAll(!shows_all))));
    let count_shown = if shows_all { steps.len() } else { FIRST_STEPS };
    let steps_shown = steps.iter().take(count_shown).enumerate();
    let steps_shown = steps_shown.map(|(n, step)| {
        let kit = kit.filter(|_| !is_old);
        of_step(tokens, n, step, all, kit)
    });
    let content = column![
        section_header(
            tokens,
            "What to Add: the Most Keyboards for the Fewest Caps",
            Some(steps.len())
        ),
        row![container(about).width(Length::Fill), into]
            .spacing(12)
            .align_y(alignment::Vertical::Center),
        Column::with_children(steps_shown).spacing(8),
        more,
    ];
    panel(tokens, content.spacing(10))
}

fn of_step<'a>(
    tokens: &'static Tokens,
    n: usize,
    step: &'a Step,
    all: usize,
    kit: Option<&str>,
) -> Element<'a, app::Message> {
    let is_first = n == 0;
    let caps: usize = step.add.iter().map(|cap| cap.count).sum();
    let tone = if is_first { Tone::Brand } else { Tone::Neutral };
    let wins = count(step.wins.len(), "keyboard");
    let title = row![
        badge_mono(
            tokens,
            tone,
            format!("Step {} · +{}", n + 1, count(caps, "cap"))
        ),
        label(format!("Wins {wins}"), SANS_SEMIBOLD, SM, tokens.ok),
        label(
            format!("→ {} in all", share(step.fitting, all)),
            MONO,
            MONO_SMALL,
            tokens.subtle
        ),
    ];
    let title = title.spacing(8).align_y(alignment::Vertical::Center);
    let caps = step.add.iter().map(|needed| {
        let MissingCap {
            cap, legend, count, ..
        } = needed.into();
        let words = cap_words(&cap, &legend);
        tag(
            tokens,
            match count {
                1 => words,
                count => format!("{count} × {words}"),
            },
        )
    });
    let press = kit.map(|_| tell(Message::Add(n)));
    let words = kit.map_or_else(|| "Counting…".to_owned(), |kit| format!("+ Add to {kit}"));
    let add = match press {
        Some(press) if !is_first => secondary(tokens, words, press),
        None if !is_first => ghost(tokens, words, None),
        press => primary(tokens, words, "", press),
    };
    let content = row![
        column![title, tags(caps)].spacing(8).width(Length::Fill),
        add,
    ];
    let edge = if is_first {
        tokens.brand_line
    } else {
        tokens.divider
    };
    container(content.spacing(12).align_y(alignment::Vertical::Center))
        .padding([10, 14])
        .width(Length::Fill)
        .style(move |_| card(tokens.elevated, edge))
        .into()
}

/// Some keyboards that lack next to nothing.
fn nearest<'a>(studio: &'a Studio, audit: &'a Audit) -> Option<Element<'a, app::Message>> {
    let tokens = studio.tokens;
    let nearest = audit.nearest(NEAREST);
    if nearest.is_empty() {
        return None;
    }
    let taking = !studio.boards.taking.is_empty();
    let boards = nearest.into_iter().map(|(report, lacks)| {
        let press = tell(Message::Open(report.layout.clone()));
        let name = format!("{} (−{lacks})", report.name);
        tag_button(tokens, name, (!taking).then_some(press))
    });
    let title = label("TOP NEAR-MISS KEYBOARDS", SANS_SEMIBOLD, XS, tokens.muted);
    let refused = studio.refused.as_ref();
    let refused = refused.map(|why| note(why, tokens.error, tokens.error_soft));
    let hint = label(
        "Click one to have it among your keyboards",
        SANS_MEDIUM,
        XS,
        tokens.brand,
    );
    let row = row![title, tags(boards), hint];
    let row = row.spacing(14).align_y(alignment::Vertical::Center);
    let content = container(column![row, refused].spacing(8))
        .padding([12, 18])
        .width(Length::Fill)
        .style(|_| card(tokens.surface, tokens.divider));
    Some(content.into())
}
