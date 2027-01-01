//! Which of QMK's keyboards the kits fit: how many, of which kinds, which caps would win the most, and
//! which would have more keys as designed.

use fusio_core::layout::survey::{BoardStatus, NeededCap, Step};
use fusio_core::qmk::archive::MEGABYTES;
use fusio_studio::audit::{Audit, family_name, percent, share, thousands, whole_share};
use fusio_studio::compiled::MissingCap;
use iced::widget::{Column, button, column, container, row, scrollable, space, text};
use iced::{Element, Length, alignment};

use super::boards::{cap_words, invitation, switch};
use super::project::count;
use crate::app::{self, Studio};
use crate::audit::{Exported, Message, Over};
use crate::boards;
use crate::components::{
    Choice, Tone, badge, badge_mono, card, dot, ghost, hairline, label, link, list, note,
    number_card, primary, secondary, section_header, section_header_beside, share_bar, sign, tag,
    tag_button, tag_to_add, tags, thin_scrollbar,
};
use crate::qmk::{self, Qmk};
use crate::theme::{
    MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, SMALL, Tokens, XS, line,
};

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
    let scope = (audit.is_some() && studio.keyset.kits.len() > 1).then(|| scope_bar(studio));
    let scope_line = scope.is_some().then(|| hairline(tokens));
    column![bar(studio), hairline(tokens), scope, scope_line, content].into()
}

/// Interactive kit-scope filter strip so designers can audit `Base only` vs any subset of kits.
fn scope_bar(studio: &Studio) -> Element<'_, app::Message> {
    let tokens = studio.tokens;
    let counting = &studio.boards.counting;
    let all_active = counting.scope.is_empty();
    let first_id = studio.keyset.kits.first().map(|k| k.id.as_str());
    let base_only = !all_active
        && counting.scope.len() == 1
        && first_id.is_some_and(|id| counting.scope.contains(id));

    let chip =
        |text_label: String, active: bool, press: app::Message| -> Element<'_, app::Message> {
            let ink = if active { tokens.ink } else { tokens.muted };
            button(label(text_label, SANS_MEDIUM, XS, ink))
                .padding([3, 9])
                .on_press(press)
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
        };

    let kit_chips = studio.keyset.kits.iter().map(|kit| {
        let on = counting.includes_kit(&kit.id);
        let title = if kit.name.is_empty() {
            kit.id.as_str()
        } else {
            kit.name.as_str()
        };
        let mark = if on { "✓ " } else { "" };
        chip(
            format!("{mark}{title} ({})", kit.keys.len()),
            on,
            tell(Message::ToggleKit(kit.id.clone())),
        )
    });
    let quick = row![
        chip(
            "Base only".to_owned(),
            base_only,
            tell(Message::ScopeBaseOnly)
        ),
        chip(
            format!("All {}", studio.keyset.kits.len()),
            all_active,
            tell(Message::ScopeAll),
        ),
    ]
    .spacing(6);
    let strip = row![
        label("AUDIT KITS:", SANS_SEMIBOLD, XS, tokens.muted),
        tags(kit_chips),
        space::horizontal(),
        quick,
    ]
    .spacing(8)
    .align_y(alignment::Vertical::Center);
    container(strip)
        .padding([6, 14])
        .width(Length::Fill)
        .style(|_| tokens.surface.into())
        .into()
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
            container(families(studio, audit)).width(Length::FillPortion(4)),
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
        kits if audit.is_subset => format!("With {} kits, the first ones first", kits.len()),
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

fn family_row<'a>(
    studio: &'a Studio,
    audit: &'a Audit,
    own: &fusio_core::layout::survey::FamilyShare,
    is_open: bool,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let part = |part, sign, ink| {
        let says = format!("{sign}{}", whole_share(part, own.keyboards));
        (percent(part, own.keyboards), says, ink)
    };
    let parts = [
        part(own.as_designed, "", tokens.ok),
        part(own.could_fit, "+ ", tokens.stand_in),
    ];
    let row_btn = button(share_bar(tokens, family_name(own.family), parts))
        .width(Length::Fill)
        .padding([3, 6])
        .on_press(tell(Message::SelectFamily(Some(own.family))))
        .style(move |_, status| {
            let hot = status == button::Status::Hovered;
            let ground = if is_open {
                Some(tokens.brand_soft.into())
            } else if hot {
                Some(tokens.hover.into())
            } else {
                None
            };
            button::Style {
                background: ground,
                border: if is_open {
                    line(tokens.brand_line, SMALL)
                } else {
                    iced::Border::default()
                },
                text_color: tokens.ink,
                ..button::Style::default()
            }
        });
    let drawer = is_open.then(|| family_drawer(studio, audit, own.family));
    column![row_btn, drawer].spacing(4).into()
}

fn families<'a>(studio: &'a Studio, audit: &'a Audit) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let mut families = audit.survey.families.clone();
    let of =
        |share: &fusio_core::layout::survey::FamilyShare| percent(share.fitting(), share.keyboards);
    families.sort_by(|a, b| of(b).total_cmp(&of(a)));
    let number = families.len();
    let selected = studio.boards.counting.selected_family;
    let bars = families
        .iter()
        .map(|own| family_row(studio, audit, own, selected == Some(own.family)));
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
    let first = "Click any family bar to inspect its top blocker and boards. These are designs and not units sold.";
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
        Column::with_children(bars).spacing(2),
        space().height(4),
        hairline(tokens),
        words,
    ];
    panel(tokens, content.spacing(6))
}

/// Inline drilldown drawer opened beneath a clicked keyboard family bar.
fn family_drawer<'a>(
    studio: &'a Studio,
    _audit: &'a Audit,
    family: fusio_core::layout::survey::Family,
) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let Some(drill) = studio.boards.counting.family_drills.get(&family) else {
        return space().into();
    };
    let taking = !studio.boards.taking.is_empty();
    let title = format!(
        "{} · {} ({} fit)",
        family_name(family).to_uppercase(),
        count(drill.total, "board"),
        drill.fitting
    );
    let header = row![
        label(title, SANS_SEMIBOLD, XS, tokens.ink),
        space::horizontal(),
        sign(tokens, "×", Some(tell(Message::SelectFamily(None)))),
    ]
    .align_y(alignment::Vertical::Center);

    let blocker = drill.top_blocker.as_ref().map(|(cap, legend, boards)| {
        let cap_text = cap_words(cap, legend);
        row![
            badge_mono(tokens, Tone::Warn, format!("Top blocker: {cap_text}")),
            label(
                format!("blocks {}", count(*boards, "board")),
                SANS,
                XS,
                tokens.muted
            ),
        ]
        .spacing(8)
        .align_y(alignment::Vertical::Center)
    });

    let near_rows: Vec<Element<'a, app::Message>> = drill
        .near_misses
        .iter()
        .map(|item| {
            let preview = cap_preview(&item.caps);
            let press = (!taking).then(|| tell(Message::Open(item.layout.clone())));
            row![
                container(label(&item.name, SANS_MEDIUM, XS, tokens.ink))
                    .width(Length::Fill)
                    .clip(true),
                label(
                    format!("−{} · {preview}", item.lacks),
                    MONO,
                    MONO_SMALL,
                    tokens.muted
                ),
                ghost(tokens, "+ Add board", press),
            ]
            .spacing(6)
            .align_y(alignment::Vertical::Center)
            .into()
        })
        .collect();
    let near_block = (!near_rows.is_empty()).then(|| {
        column![
            label("NEAR MISSES", SANS_SEMIBOLD, XS, tokens.muted),
            Column::with_children(near_rows).spacing(4),
        ]
        .spacing(4)
    });

    let passing_block = (!drill.passing.is_empty()).then(|| {
        let pills = drill.passing.iter().map(|(name, layout)| {
            let press = (!taking).then(|| tell(Message::Open(layout.clone())));
            tag_button(tokens, name.clone(), press)
        });
        column![
            label("PASSING SAMPLES", SANS_SEMIBOLD, XS, tokens.muted),
            tags(pills),
        ]
        .spacing(4)
    });

    let empty_note = (near_block.is_none() && passing_block.is_none()).then(|| {
        label(
            "Boards in this family need more than 3 additional caps.",
            SANS,
            XS,
            tokens.subtle,
        )
    });

    container(column![header, blocker, near_block, passing_block, empty_note].spacing(8))
        .padding([10, 12])
        .width(Length::Fill)
        .style(move |_| card(tokens.elevated, tokens.brand_line))
        .into()
}

/// Concise preview of missing caps, e.g. `R1 1u End`, `2× R4 1u Fn`, or `R1 1u End +2`.
fn cap_preview(lacks: &[NeededCap]) -> String {
    let Some(first) = lacks.first() else {
        return String::new();
    };
    let head = cap_words(&first.cap, &first.legend);
    let head = if first.count > 1 {
        format!("{}× {head}", first.count)
    } else {
        head
    };
    let extra: usize = lacks.iter().skip(1).map(|cap| cap.count).sum();
    if extra > 0 {
        format!("{head} +{extra}")
    } else {
        head
    }
}

/// Dropdown target for `Caps go to` in QMK Audit.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TargetChoice {
    Kit(String),
    NewKit,
}

/// The caps to add, for more keyboards and for more keys as designed.
fn advice<'a>(studio: &'a Studio, audit: &'a Audit) -> Element<'a, app::Message> {
    let is_old = studio.boards.counting.is_old();
    let kit = if is_old {
        None
    } else if studio.boards.counting.new_kit_target {
        Some("new kit")
    } else {
        studio.kit_for_audit()
    };
    let own_legends = own_legends(studio.tokens, audit, kit);
    column![steps(studio, audit, kit), own_legends]
        .spacing(18)
        .into()
}

/// The steps that win the most keyboards. Without a `kit` nothing can be added now.
fn steps<'a>(studio: &'a Studio, audit: &'a Audit, kit: Option<&str>) -> Element<'a, app::Message> {
    let tokens = studio.tokens;
    let steps = &audit.survey.advice;
    let mut kits: Vec<_> = studio
        .keyset
        .kits
        .iter()
        .map(|kit| Choice::new(TargetChoice::Kit(kit.id.clone()), &kit.id))
        .collect();
    kits.push(Choice::new(TargetChoice::NewKit, "+ New kit"));
    let chosen = if studio.boards.counting.new_kit_target {
        Some(TargetChoice::NewKit)
    } else {
        studio
            .kit_for_audit()
            .map(|id| TargetChoice::Kit(id.to_owned()))
    };
    let choose = list(tokens, kits, chosen.as_ref(), |choice| match choice {
        TargetChoice::Kit(id) => tell(Message::Into(id)),
        TargetChoice::NewKit => tell(Message::TargetNewKit),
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

/// Some keyboards that lack next to nothing, showing the exact missing cap(s) on each pill.
fn nearest<'a>(studio: &'a Studio, _audit: &'a Audit) -> Option<Element<'a, app::Message>> {
    let tokens = studio.tokens;
    let nearest = &studio.boards.counting.nearest;
    if nearest.is_empty() {
        return None;
    }
    let taking = !studio.boards.taking.is_empty();
    let boards = nearest.iter().take(NEAREST).map(|item| {
        let press = (!taking).then(|| tell(Message::Open(item.layout.clone())));
        let preview = cap_preview(&item.caps);
        let content = row![
            label(
                format!("{} (−{})", item.name, item.lacks),
                SANS_MEDIUM,
                XS,
                tokens.ink
            ),
            (!preview.is_empty()).then(|| label(
                format!("· {preview}"),
                MONO,
                MONO_SMALL,
                tokens.subtle
            )),
        ]
        .spacing(5)
        .align_y(alignment::Vertical::Center);
        button(content)
            .padding([4, 9])
            .on_press_maybe(press)
            .style(move |_, status| {
                let hot = status == button::Status::Hovered;
                button::Style {
                    background: Some(if hot { tokens.hover } else { tokens.elevated }.into()),
                    border: line(
                        if hot {
                            tokens.brand_line
                        } else {
                            tokens.divider
                        },
                        SMALL,
                    ),
                    text_color: tokens.ink,
                    ..button::Style::default()
                }
            })
            .into()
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
