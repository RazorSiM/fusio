//! 2D comparison pictures: several colourways of a kit or keyboard in one SVG and PNG.

use std::collections::HashSet;

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::{Panel, Request, Subject, draw, draw_many};
use fusio_core::schema::LayoutRef;
use serde_json::json;

use keyset_project::{key, key_with, keyset, kit, project};
use preview_page::{Image, keys, parsed};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;
#[expect(dead_code, reason = "helpers shared with other preview tests")]
mod preview_page;

fn multi_colourway_keyset() -> Keyset {
    let keys = json!([
        key(0.0, "A"),
        key_with("Tab", json!({"x": 1, "w": 1.5, "style": "mod"})),
        key_with("Esc", json!({"x": 2.5, "row": "R1"})),
    ]);
    let more = json!({
        "backdrop": "#9FAAB0",
        "colourways": {
            "night": {
                "palette": {
                    "Charcoal": "#2B3038",
                    "Midnight": "#1D2127",
                    "Cream": "#E6E1D6",
                },
                "styles": {
                    "alpha": {"cap": "Charcoal", "legend": "Cream"},
                    "mod": {"cap": "Midnight", "legend": "Cream"},
                },
                "backdrop": "#14171B",
            },
            "forest": {
                "palette": {
                    "Linen": "#EFECE4",
                    "Pine": "#354F3E",
                },
                "styles": {
                    "alpha": {"cap": "Linen", "legend": "Pine"},
                    "mod": {"cap": "Pine", "legend": "Linen"},
                },
                "backdrop": "#B8BEB5",
            },
        },
    });
    let folder = project(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("Base", &keys)),
    ]);
    Keyset::load(folder.path()).unwrap()
}

#[test]
fn comparison_draws_all_colourways_with_unique_ids_and_used_swatches_only() {
    let base = multi_colourway_keyset();
    let night = base.with_colourway("night").unwrap();
    let forest = base.with_colourway("forest").unwrap();

    let panels = vec![
        Panel {
            label: "default",
            keyset: &base,
            subject: Subject::Kit(&base.kits[0]),
        },
        Panel {
            label: "night",
            keyset: &night,
            subject: Subject::Kit(&night.kits[0]),
        },
        Panel {
            label: "forest",
            keyset: &forest,
            subject: Subject::Kit(&forest.kits[0]),
        },
    ];
    let requests = [Request::Compare {
        name: "compare_kit_base".to_owned(),
        title: "Test: Base".to_owned(),
        panels,
    }];
    let first = draw_many(&base.context, &requests).unwrap();
    let second = draw_many(&base.context, &requests).unwrap();
    assert_eq!(first, second, "comparison output is deterministic");

    let preview = &first[0];
    assert_eq!(preview.name, "compare_kit_base");
    parsed(&preview.svg);

    // Every cap appears once per colourway (3 keys * 3 colourways).
    assert_eq!(keys(&preview.svg).len(), 9);

    // SVG stands alone (no <text>, external hrefs, or duplicate IDs).
    let doc = roxmltree::Document::parse(&preview.svg).unwrap();
    let mut ids = HashSet::new();
    for node in doc.descendants().filter(roxmltree::Node::is_element) {
        assert_ne!(node.tag_name().name(), "text");
        if let Some(id) = node.attribute("id") {
            assert!(ids.insert(id), "duplicate SVG id '{id}'");
        }
    }

    // Header swatches in `night` only show night's colours, not unused `Chalk` (#EEEEEE) or `Rust` (#B5522E).
    let night_section = preview
        .svg
        .split("<title>Colourway: night</title>")
        .nth(1)
        .unwrap()
        .split("</g>\n")
        .next()
        .unwrap();
    assert!(night_section.contains("#2B3038"), "{night_section}");
    assert!(night_section.contains("#E6E1D6"), "{night_section}");
    assert!(night_section.contains("#1D2127"), "{night_section}");
    assert!(!night_section.contains("#EEEEEE"), "{night_section}");
    assert!(!night_section.contains("#B5522E"), "{night_section}");

    // PNG decodes cleanly and matches size_px.
    let image = Image::of(preview);
    let _ = image.at(kurbo::Point::new(1.0, 1.0));
}

#[test]
fn comparison_of_cased_keyboards_keeps_board_shadow_ids_unique() {
    let base = multi_colourway_keyset();
    let night = base.with_colourway("night").unwrap();
    let layout = Layout::load(&LayoutRef::Example(ExampleBoard::Hhkb7u), base.profile).unwrap();
    let placed_base = place(&base, &layout, None);
    let placed_night = place(&night, &layout, None);

    let requests = [Request::Compare {
        name: "compare_layout_hhkb-7u".to_owned(),
        title: "Test: HHKB 7u".to_owned(),
        panels: vec![
            Panel {
                label: "default",
                keyset: &base,
                subject: Subject::Keyboard(&placed_base),
            },
            Panel {
                label: "night",
                keyset: &night,
                subject: Subject::Keyboard(&placed_night),
            },
        ],
    }];
    let preview = draw_many(&base.context, &requests).unwrap().remove(0);
    parsed(&preview.svg);

    let doc = roxmltree::Document::parse(&preview.svg).unwrap();
    let mut ids = HashSet::new();
    for node in doc.descendants().filter(roxmltree::Node::is_element) {
        if let Some(id) = node.attribute("id") {
            assert!(ids.insert(id), "duplicate SVG id '{id}'");
        }
    }
    // Two wide keyboards stack vertically (height > width or nearly square, not 2x wide).
    let [w, h] = preview.size_mm;
    assert!(h > w * 0.7, "expected stacked keyboards, got {w} x {h}");
}

#[test]
fn comparison_handles_unicode_colourway_names_and_narrow_panels() {
    let cap_keys = json!([key(0.0, "A")]);
    let more = json!({
        "colourways": {
            "さくら-very-long-colourway-name": {
                "palette": {"Chalk": "#F2D7D9"},
            },
        },
    });
    let folder = project(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("One", &cap_keys)),
    ]);
    let base = Keyset::load(folder.path()).unwrap();
    let sakura = base
        .with_colourway("さくら-very-long-colourway-name")
        .unwrap();
    let requests = [Request::Compare {
        name: "compare_kit_base".to_owned(),
        title: "Test: One".to_owned(),
        panels: vec![
            Panel {
                label: "default",
                keyset: &base,
                subject: Subject::Kit(&base.kits[0]),
            },
            Panel {
                label: "さくら-very-long-colourway-name",
                keyset: &sakura,
                subject: Subject::Kit(&sakura.kits[0]),
            },
        ],
    }];
    let preview = draw_many(&base.context, &requests).unwrap().remove(0);
    parsed(&preview.svg);
    assert_eq!(keys(&preview.svg).len(), 2);
}

#[test]
fn an_at_sign_in_a_colourways_name_stays_one() {
    let more = json!({"colourways": {"night@home": {"palette": {"Chalk": "#2B3038"}}}});
    let folder = project(&[
        ("keyset.json", keyset(more)),
        ("kits/base.json", kit("One", &json!([key(0.0, "A")]))),
    ]);
    let base = Keyset::load(folder.path()).unwrap();
    let night = base.with_colourway("night@home").unwrap();
    let panels = [("default", &base), ("night@home", &night)];
    let panels = panels.map(|(label, keyset)| Panel {
        label,
        keyset,
        subject: Subject::Kit(&keyset.kits[0]),
    });
    let requests = [Request::Compare {
        name: "compare_kit_base".to_owned(),
        title: "Test: One".to_owned(),
        panels: panels.to_vec(),
    }];
    let preview = draw_many(&base.context, &requests).unwrap().remove(0);
    let doc = roxmltree::Document::parse(&preview.svg).unwrap();
    let mut titles = doc.descendants().filter(|node| node.has_tag_name("title"));
    assert!(titles.any(|title| title.text() == Some("Colourway: night@home")));
}

#[test]
fn keyset_without_colourways_gives_identical_bytes_through_draw() {
    let keys = json!([
        key(0.0, "A"),
        key_with("Tab", json!({"x": 1, "w": 1.5, "style": "mod"}))
    ]);
    let folder = project(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("Base", &keys)),
    ]);
    let ks = Keyset::load(folder.path()).unwrap();
    let direct = draw(&ks, &[Subject::Kit(&ks.kits[0])]).unwrap();
    let via_many = draw_many(
        &ks.context,
        &[Request::Single {
            name: "kit_base".to_owned(),
            keyset: &ks,
            subject: Subject::Kit(&ks.kits[0]),
        }],
    )
    .unwrap();
    assert_eq!(direct, via_many);
}
