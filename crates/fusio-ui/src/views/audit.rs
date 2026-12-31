//! Which of QMK's keyboards the kits fit: how many, of which kinds, which caps would win the most, and
//! which would have more keys as designed.

use fusio_core::layout::survey::{BoardStatus, Step};
use fusio_core::qmk::archive::MEGABYTES;
use fusio_studio::audit::{Audit, family_name, percent, share, thousands, whole_share};
use fusio_studio::compiled::MissingCap;
use iced::widget::{Column, column, container, row, scrollable, space, text};
use iced::{Element, Length, alignment};

use super::boards::{cap_words, invitation, switch};
use super::project::count;
use crate::app::{self, Studio};
use crate::audit::{Exported, Message, Over};
use crate::boards;
use crate::components::{
    Choice, Tone, badge, badge_mono, card, dot, ghost, hairline, label, link, list, note,
    number_card, primary, secondary, section_header, section_header_beside, share_bar, tag,
    tag_button, tag_to_add, tags, thin_scrollbar,
};
use crate::qmk::{self, Qmk};
use crate::theme::{MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, Tokens, XS};

/// How many of the steps show at first: these win the most, and what is below them stays in view.
const FIRST_STEPS: usize = 3;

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
    let refused = studio.refused.as_ref();
    // It stays in view, however far somebody has scrolled to what was clicked.
    let refused = refused.map(|why| {
        let refused = note(why, tokens.error, tokens.error_soft);
        container(refused).padding(iced::padding::horizontal(24).top(14))
    });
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
    let content = thin_scrollbar(tokens, scrollable(content).height(Length::Fill));
    column![refused, content].into()
}

/// The four numbers at the top.
fn numbers<'a>(tokens: &'static Tokens, audit: &Audit) -> Element<'a, app::Message> {
    let totals = audit.survey.totals;
    let kits = match &audit.kits[..] {
        [only] => format!("With {only} alone"),
        kits @ ([_, _] | [_, _, _]) => format!("With {}", kits.join(" + ")),
        kits => format!("With all {} kits, the first ones first", kits.len()),
    };
    let (near, fitting) = (audit.near(), totals.fitting());
    let share = |part| share(part, totals.keyboards);
    let keyboards = |part| count(part, "keyboard");
    let cards = [
        number_card(
            tokens,
            "Keyboards That Fit",
            (share(fitting), tokens.ink),
            format!("{} / {}", thousands(fitting), thousands(totals.keyboards)),
            kits,
        ),
        number_card(
            tokens,
            "As Designed",
            (share(totals.as_designed), tokens.ok),
            keyboards(totals.as_designed),
            "Their own legends on every key".to_owned(),
        ),
        number_card(
            tokens,
            "Could Fit",
            (share(totals.could_fit), tokens.stand_in),
            keyboards(totals.could_fit),
            "Another cap on some keys".to_owned(),
        ),
        number_card(
            tokens,
            "Near Misses (1 to 3 Caps)",
            (thousands(near), tokens.brand),
            format!("+{} to win", share(near)),
            "So few caps are all that they lack".to_owned(),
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
        let part = |part, sign, ink| {
            let says = format!("{sign}{}", whole_share(part, own.keyboards));
            (percent(part, own.keyboards), says, ink)
        };
        let parts = [
            part(own.as_designed, "", tokens.ok),
            part(own.could_fit, "+ ", tokens.stand_in),
        ];
        share_bar(tokens, family_name(own.family), parts)
    });
    let names = [
        (tokens.ok, "As designed"),
        (tokens.stand_in, "Could fit, with other legends"),
    ];
    let names = names.map(|(ink, name)| {
        let name = row![dot(ink), label(name, SANS, XS, tokens.muted)];
        let name = name.spacing(6).align_y(alignment::Vertical::Center);
        name.into()
    });
    let standard = &audit.survey.standard;
    let fare = |is: fn(BoardStatus) -> bool| {
        let same = standard.iter().filter(|layout| is(layout.status));
        same.count()
    };
    let fitting = fare(BoardStatus::fits);
    let as_designed = fare(|status| status == BoardStatus::AsDesigned);
    let totals = audit.survey.totals;
    let unknown = totals.unknown_only;
    let unknown = (unknown > 0).then(|| {
        let unknown = thousands(unknown);
        format!("The kits fit {unknown} more but for keys whose legend nobody knows, like a knob.")
    });
    let wrong_row = totals.wrong_row;
    let wrong_row = (wrong_row > 0).then(|| {
        let (has, does) = if wrong_row == 1 {
            ("has", "does")
        } else {
            ("have", "do")
        };
        let all = count(wrong_row, "keyboard");
        format!("{all} only {has} caps of a wrong row on some keys, and {does} not count.")
    });
    let all = standard.len();
    let standard =
        (all > 0).then(|| format!(
            "The kits fit {fitting} of QMK's {all} standard layouts, {as_designed} of them as designed."
        ));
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
        section_header(tokens, "By Kind of Keyboard", Some(number)),
        iced::widget::Row::with_children(names).spacing(16),
        Column::with_children(bars),
        space().height(4),
        hairline(tokens),
        words,
    ];
    panel(tokens, content.spacing(6))
}

/// The caps to add, for more keyboards and for more keys as designed.
fn advice<'a>(studio: &'a Studio, audit: &'a Audit) -> Element<'a, app::Message> {
    let is_old = studio.boards.counting.is_old();
    let kit = studio.kit_for_audit().filter(|_| !is_old);
    let own_legends = own_legends(studio.tokens, audit, kit);
    column![steps(studio, audit, kit), own_legends]
        .spacing(18)
        .into()
}

/// The steps that win the most keyboards. Without a `kit` nothing can be added now.
fn steps<'a>(studio: &'a Studio, audit: &'a Audit, kit: Option<&str>) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let steps = &audit.survey.advice;
    let kits = studio.keyset.kits.iter();
    let kits = kits
        .map(|kit| Choice::new(kit.id.clone(), &kit.id))
        .collect();
    let chosen = studio.kit_for_audit().map(str::to_owned);
    let choose = list(tokens, kits, chosen.as_ref(), |kit| {
        tell(Message::Into(kit))
    });
    let into = row![
        label("Caps go to", SANS_MEDIUM, XS, tokens.muted),
        container(choose).width(150),
    ];
    let into = into.spacing(8).align_y(alignment::Vertical::Center);
    let totals = audit.survey.totals;
    let all = totals.keyboards;
    let about = match (steps.is_empty(), totals.unknown_only) {
        (true, unknown) if totals.fitting() + unknown == all => {
            let but = if unknown > 0 {
                " but for keys whose legend nobody knows"
            } else {
                ""
            };
            format!("There is nothing to add: all keyboards fit{but}.")
        }
        (true, _) => "No small set of caps would win another keyboard.".to_owned(),
        (false, 0) => "Each step adds to those before.".to_owned(),
        (false, unknown) => format!(
            "Each step adds to those before. The totals include the {} that fit but for keys whose \
             legend nobody knows.",
            thousands(unknown)
        ),
    };
    let about = text(about).font(SANS).size(XS).color(tokens.subtle);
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
    let steps_shown = steps_shown.map(|(n, step)| of_step(tokens, n, step, all, kit));
    let title = "For More Keyboards to Fit";
    let content = column![
        section_header_beside(tokens, title, steps.len(), into),
        about,
        Column::with_children(steps_shown).spacing(8),
        more,
    ];
    panel(tokens, content.spacing(10))
}

/// The legends that other caps stand in for the most often, on keyboards that fit already.
fn own_legends<'a>(
    tokens: &'static Tokens,
    audit: &'a Audit,
    kit: Option<&str>,
) -> Option<Element<'a, app::Message>> {
    let own = &audit.survey.own_legends;
    if own.is_empty() {
        return None;
    }
    let caps = own.iter().enumerate().map(|(n, own)| {
        let words = cap_words(&own.cap, &own.legend);
        let number = (thousands(own.keyboards.len()), tokens.stand_in);
        let press = kit.map(|_| tell(Message::AddOwn(n)));
        tag_to_add(tokens, words, number, press)
    });
    let about = "Each number is how many of the keyboards that fit have another cap in its place.";
    let adds = kit.map(|kit| format!(" A click adds the cap to {kit}."));
    let about = format!("{about}{}", adds.unwrap_or_default());
    let content = column![
        section_header(tokens, "For More Keys as Designed", Some(own.len())),
        text(about).font(SANS).size(XS).color(tokens.subtle),
        tags(caps),
    ];
    Some(panel(tokens, content.spacing(10)))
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
    let hint = label(
        "Click one to have it among your keyboards",
        SANS_MEDIUM,
        XS,
        tokens.brand,
    );
    let row = row![title, tags(boards), hint];
    let row = row.spacing(14).align_y(alignment::Vertical::Center);
    let content = container(row)
        .padding([12, 18])
        .width(Length::Fill)
        .style(|_| card(tokens.surface, tokens.divider));
    Some(content.into())
}
