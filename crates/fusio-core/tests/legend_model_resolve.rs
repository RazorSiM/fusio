//! Legends that take a form by the cap, and the entries of a keyset's file resolved to legends.

use fusio_core::ValidationError;
use fusio_core::schema::{LegendEntry, NameMap};
use fusio_core::surface::icons::BuiltinIcon;
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::legends::model::{
    Content, DEFAULT_INSET, Form, IconItem, Item, Legend, LegendSet, SpecialCap, Text,
};
use fusio_core::surface::legends::resolve::resolve;
use fusio_core::surface::{Anchor, InkChannel};
use kurbo::Vec2;
use serde_json::{Value, json};

fn word(text: &str) -> Form {
    Item::new(Text::new(text, 3.0)).into()
}

/// The texts a form prints.
fn texts(form: &Form) -> Vec<&str> {
    let texts = form.items.iter().map(|item| match &item.content {
        Content::Text(text) => text.text.as_str(),
        _ => "(icon)",
    });
    texts.collect()
}

fn on<'a>(legend: &'a Legend, cap: &str) -> Vec<&'a str> {
    texts(legend.for_cap(&cap.parse().unwrap()))
}

/// Enter as a set has it, its wide forms not given in order.
fn enter() -> Legend {
    Legend::from(word("Ent"))
        .wide(2.0, word("Enter"))
        .wide(1.5, word("Entr").inset(2.0, 0.0))
        .on(SpecialCap::Iso, word("ISO"))
        .on(SpecialCap::Tall, word("Tall"))
}

#[test]
fn a_cap_s_shape_then_its_width_choose_the_form() {
    let enter = enter();
    for (cap, printed) in [
        ("cherry R3 1u", "Ent"),
        ("cherry R3 1.25u", "Ent"),
        ("cherry R3 1.5u", "Entr"),
        ("cherry R3 1.75u", "Entr"),
        ("cherry R3 2.25u", "Enter"),
        ("cherry R4 1x2u", "Tall"),
    ] {
        assert_eq!(on(&enter, cap), [printed], "{cap}");
    }
    assert_eq!(on(&enter, "cherry R3 1.5x2u iso"), ["ISO"]);
    // Without a form of its own, a shape two rows high is a tall cap.
    assert_eq!(on(&enter, "cherry R2 2.25x2u big-enter"), ["Tall"]);
    assert_eq!(on(&enter, "cherry R3 1.75u stepped"), ["Entr"]);
}

#[test]
fn a_sublegend_joins_every_form_at_its_own_widths() {
    let sub = Legend::from(word("a")).wide(1.75, word("b"));
    let both = enter().with_sub(&sub);
    for (cap, printed) in [
        ("cherry R3 1u", ["Ent", "a"]),
        ("cherry R3 1.5u", ["Entr", "a"]),
        ("cherry R3 1.75u", ["Entr", "b"]),
        ("cherry R3 2u", ["Enter", "b"]),
        ("cherry R4 1x2u", ["Tall", "a"]),
    ] {
        assert_eq!(on(&both, cap), printed, "{cap}");
    }
    assert_eq!(both.for_width(1.75).inset, Vec2::new(2.0, 0.0));
}

#[test]
fn added_items_hang_at_the_letters_inset_in_every_form() {
    let items = [
        Item::new(Text::new("x", 2.0)),
        Item::new(Text::new("y", 2.0)).inset(5.0, 5.0),
    ];
    let legend = enter().plus(&items);
    assert_eq!(legend.forms().count(), 5);
    for form in legend.forms() {
        assert_eq!(texts(form)[1..], ["x", "y"]);
        assert_eq!(form.items[1].inset, Some(DEFAULT_INSET));
        assert_eq!(form.items[2].inset, Some(Vec2::new(5.0, 5.0)));
    }
}

fn resolved(entries: Value) -> (LegendSet, ValidationError) {
    let entries: NameMap<LegendEntry> = serde_json::from_value(entries).unwrap();
    let standard = LegendSet::from([
        ("Enter".to_owned(), enter()),
        ("F1".to_owned(), word("F1").into()),
    ]);
    resolve(
        &entries,
        &standard,
        &LegendContext::default(),
        "keyset.json",
    )
}

#[test]
fn entries_become_legends() {
    let (legends, problems) = resolved(json!({
        "Hyper": {"icon": "command", "at": "mc", "size": 0.5, "ink": "sub"},
        "Word": {"text": "Go", "inset": [1, 2], "spacing": 0.1, "family": "Jost"},
        "Pair": {"items": [{"text": "a", "size": 4, "dx": 1, "dy": 2, "centred": true},
                           {"icon": "up"}]},
        // Two steps up to a standard legend, the first listed before what it builds on.
        "F1 loud": {"base": "F1 mute", "add": [{"text": "!"}]},
        "F1 mute": {"base": "F1", "add": [{"text": "Mute", "at": "bl"}]},
        // Built on the standard legend that it replaces.
        "Enter": {"base": "Enter", "add": [{"icon": "enter-small"}]},
    }));
    assert!(problems.is_empty(), "{problems}");

    let form = |id: &str| legends[id].for_width(1.0);
    let hyper = &form("Hyper").items[0];
    assert_eq!((hyper.at, hyper.ink), (Anchor::Middle, InkChannel::Sub));
    let half_size = IconItem::new(BuiltinIcon::Command, 0.5);
    assert_eq!(hyper.content, Content::Icon(half_size));

    let go = form("Word");
    assert_eq!((go.inset, go.spacing), (Vec2::new(1.0, 2.0), 0.1));
    // A text without a size is as large as the modifiers' words, in its own face.
    let context = LegendContext::default();
    let face = context.face(go.face.as_ref()).unwrap();
    assert_eq!(face.family(), "Jost");
    let Content::Text(text) = &go.items[0].content else {
        panic!("{go:?}")
    };
    assert!((text.size * face.metrics().cap - 2.34).abs() < 1e-9);

    let pair = &form("Pair").items[0];
    assert_eq!((pair.offset, pair.centred), (Vec2::new(1.0, 2.0), true));
    assert_eq!(texts(form("F1 loud")), ["F1", "Mute", "!"]);
    assert_eq!(texts(form("F1 mute")), ["F1", "Mute"]);
    assert_eq!(
        on(&legends["Enter"], "cherry R3 2.25u"),
        ["Enter", "(icon)"]
    );
}

#[test]
fn every_problem_with_entries_is_reported_once() {
    let (legends, problems) = resolved(json!({
        "Fine": {"text": "ok"},
        "One": {"icon": "nope"},
        "Many": {"items": [{"text": "ok"}, {"text": "a⏻"}, {"icon": "nope"},
                           {"text": "a", "family": "Serif"}]},
        "Face": {"text": "a", "family": "Serif"},
        "Added": {"base": "F1", "add": [{"icon": "nope"}]},
        "Lost": {"base": "F99", "add": [{"text": "a"}]},
        "Itself": {"base": "Itself", "add": [{"text": "a"}]},
        "On one": {"base": "One", "add": [{"text": "a"}]},
        "Into": {"base": "A", "add": [{"text": "a"}]},
        "A": {"base": "B", "add": [{"text": "a"}]},
        "B": {"base": "A", "add": [{"text": "a"}]},
    }));
    let found: Vec<String> = problems
        .diagnostics
        .iter()
        .map(|d| format!("{} [{}]", d.path, d.code))
        .collect();
    assert_eq!(
        found,
        [
            "legends.B.base [legend-cycle]",
            "legends.Added.add[0].icon [unknown-icon]",
            "legends.Face.family [unknown-font]",
            "legends.Itself.base [unknown-base]",
            "legends.Lost.base [unknown-base]",
            "legends.Many.items[1].text [missing-glyph]",
            "legends.Many.items[2].icon [unknown-icon]",
            "legends.Many.items[3].family [unknown-font]",
            "legends.One [unknown-icon]",
        ]
    );
    let circle = &problems.diagnostics[0].message;
    assert!(circle.ends_with("A -> B -> A"), "{circle}");
    assert_eq!(legends.keys().collect::<Vec<_>>(), ["Fine"]);
}

#[test]
fn a_legend_names_what_keeps_it_from_being_drawn() {
    let context = LegendContext::default();
    assert_eq!(enter().problems(&context), []);
    let broken = enter()
        .wide(3.0, word("⏻"))
        .on(SpecialCap::Stepped, word("⏻"));
    let problems = broken.problems(&context);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].code(), "missing-glyph");
}
