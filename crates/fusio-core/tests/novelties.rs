//! Novelties: what is read from their files, what is refused and where, and whether ink is on a
//! cap's printed top.

use std::collections::BTreeMap;
use std::fs;

use fusio_core::ValidationError;
use fusio_core::colour::HexColour;
use fusio_core::material::Finish;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{Art, ColourRef, NameMap, PaletteColour};
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::novelties::{BundledNovelty, Ink, Novelty, printed_edge};
use fusio_core::surface::{Anchor, Edge, InkChannel};
use kurbo::{Rect, Shape as _, Size};
use resvg::{tiny_skia, usvg};
use serde_json::json;

fn palette() -> NameMap<PaletteColour> {
    serde_json::from_value(json!({
        "cream": "#E8E0CC", "ink": {"hex": "#30343A", "finish": "metallic"},
    }))
    .unwrap()
}

/// A 10 x 8 mm page with ten user units to the millimetre.
fn page(body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            xmlns:xlink="http://www.w3.org/1999/xlink" width="10mm" height="8mm" viewBox="0 0 100 80">{body}</svg>"#
    )
}

fn parse(svg: &str) -> Result<Novelty, ValidationError> {
    Novelty::parse("test", svg, &palette())
}

/// Every problem as `file: path [code]`.
fn lines(problems: ValidationError) -> Vec<String> {
    let line = |d: fusio_core::Diagnostic| format!("{}: {} [{}]", d.file, d.path, d.code);
    problems.into_iter().map(line).collect()
}

/// The problems of a page with this on it.
fn problems(body: &str) -> Vec<String> {
    lines(parse(&page(body)).unwrap_err())
}

fn cap(spec: &str) -> CapSpec {
    spec.parse().unwrap()
}

fn on_key(at: Anchor, offset: [f64; 2]) -> Art {
    Art {
        name: "test".to_owned(),
        at,
        offset,
    }
}

fn assert_box(ink: Rect, expected: [f64; 4], within: f64) {
    let edges = [ink.x0, ink.y0, ink.x1, ink.y1];
    let off = edges.iter().zip(expected).map(|(a, b)| (a - b).abs());
    assert!(
        off.fold(0.0, f64::max) < within,
        "{edges:?} is not {expected:?}"
    );
}

#[test]
fn the_novelty_that_comes_with_fusio_loads_and_fits_its_cap() {
    let pour = Novelty::load("fusio/pour", "nowhere".as_ref(), &NameMap::default()).unwrap();
    assert_eq!(pour.name(), "fusio/pour");
    assert_eq!(pour.size(), Size::new(11.415, 13.943));
    let inks: Vec<_> = pour
        .inks()
        .iter()
        .map(|ink| (ink.channel(), ink.colour().to_string()))
        .collect();
    assert_eq!(
        inks,
        [
            (InkChannel::Legend, "#E67E3C".to_owned()),
            (InkChannel::Sub, "#F6E3C0".to_owned())
        ]
    );
    // The ripples with their 0.42 mm line round them, and the stream.
    assert_box(
        pour.inks()[0].bounds(),
        [0.5975, 7.63, 10.8175, 12.17],
        1e-3,
    );
    assert_box(pour.inks()[1].bounds(), [4.515, 0.3, 6.9, 10.45], 1e-3);

    let key = Art::from("fusio/pour".to_owned());
    for spec in [
        "cherry R1 1u",
        "cherry R4 1u",
        "cherry R5 1u",
        "cherry R3 2.25u",
    ] {
        assert_eq!(pour.check(&cap(spec), &key), Ok(()), "{spec}");
    }
}

#[test]
fn every_bundled_novelty_is_good() {
    for novelty in BundledNovelty::ALL {
        let loaded = Novelty::load(novelty.as_str(), "".as_ref(), &NameMap::default());
        assert!(loaded.is_ok(), "{loaded:?}");
    }
}

/// Three inks: one in the palette's colour by its layer's name, one by its id, one in its own.
fn three_inks() -> String {
    page(
        r#"<style>.own { fill: #0a8f5c }</style>
        <g id="layer1" inkscape:label="legend" data-colour="ink"><rect x="10" y="10" width="20" height="30"/></g>
        <g id="Sub" data-colour="cream"><path d="M50 20h30" stroke="black" stroke-width="4"/></g>
        <circle id="sub2" class="own" cx="60" cy="60" r="10"/>"#,
    )
}

#[test]
fn inks_are_groups_by_layer_name_or_id_and_their_colours_can_be_the_palette_s() {
    let novelty = parse(&three_inks()).unwrap();
    let [legend, sub, sub2] = novelty.inks() else {
        panic!("{novelty:?}");
    };
    assert_eq!([legend, sub, sub2].map(Ink::channel), InkChannel::ALL);
    assert_eq!(legend.colour(), &ColourRef::Name("ink".to_owned()));
    assert_eq!(sub2.colour().to_string(), "#0A8F5C");
    assert_box(legend.bounds(), [1.0, 1.0, 3.0, 4.0], 1e-5);
    assert_box(sub.bounds(), [5.0, 1.8, 8.0, 2.2], 1e-5);
    assert_box(sub2.bounds(), [5.0, 5.0, 7.0, 7.0], 1e-3);

    // The palette's colour comes with its plastic, and follows the palette.
    let ink = legend.colour_in(&palette()).unwrap();
    assert_eq!(
        (ink.hex.to_string().as_str(), ink.finish),
        ("#30343A", Finish::Metallic)
    );
    let mut other = palette();
    other.insert("cream", HexColour::new(0xFF, 0, 0).into());
    assert_eq!(sub.colour_in(&other).unwrap().hex.to_string(), "#FF0000");
    assert_eq!(
        sub2.colour_in(&other).unwrap(),
        HexColour::new(0x0A, 0x8F, 0x5C).into()
    );
    assert_eq!(sub.colour_in(&NameMap::default()), None);
}

/// What prints is what drawing programs show: SVG's 96 units to the inch where there is no view box.
#[test]
fn artwork_is_never_scaled() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="8mm">
        <g id="legend"><rect width="4mm" height="96"/></g></svg>"#;
    let novelty = parse(svg).unwrap();
    assert_box(novelty.inks()[0].bounds(), [0.0, 0.0, 4.0, 25.4], 1e-4);
    // Not even by a view box of another shape than the page.
    let svg = page(r#"<g id="legend"><rect width="10" height="10"/></g>"#)
        .replace("0 0 100 80", "-5 0 10 8");
    let novelty = parse(&svg).unwrap();
    assert_box(novelty.inks()[0].bounds(), [5.0, 0.0, 15.0, 10.0], 1e-4);
}

#[test]
fn what_does_not_print_can_be_anything() {
    let novelty = parse(&page(
        r##"<title>Waves</title><defs><linearGradient id="g"><stop/></linearGradient><text>x</text>
        <path id="wave" d="M0 0h10v10h-10z"/></defs>
        <g id="layer4" inkscape:label="guide"><text>1u</text><rect width="9" height="9" fill="url(#g)"/></g>
        <g id="sketch" style="display:none"><text>try this</text><rect width="9" height="9"/></g>
        <g id="empty"><g/></g>
        <g id="legend">
            <text style="fill:#fff; display : none">live text, kept to edit</text>
            <use xlink:href="#wave" x="20"/><rect width="5" height="5" fill="none"/>
        </g>
        <g id="sub"/>"##,
    ))
    .unwrap();
    assert_eq!(novelty.inks().len(), 1);
    assert_box(novelty.inks()[0].bounds(), [2.0, 0.0, 3.0, 1.0], 1e-5);
}

#[test]
fn text_a_gradient_and_an_unknown_palette_colour_are_refused_where_they_are() {
    let rect = r#"<rect width="9" height="9"/>"#;
    assert_eq!(
        problems(&format!(
            r#"<g id="legend">{rect}<g><text>Hi</text></g></g>"#
        )),
        ["novelties/test.svg: legend/g[1]/text[1] [novelty-has-text]"]
    );
    let fade =
        r#"<linearGradient id="fade"><stop stop-color="red"/><stop offset="1"/></linearGradient>"#;
    assert_eq!(
        problems(&format!(
            r#"{fade}<g id="legend">{rect}<path id="sun" d="M0 0h9v9z" fill="url(#fade)"/></g>"#
        )),
        ["novelties/test.svg: legend/path#sun [unsupported-svg]"]
    );
    assert_eq!(
        problems(&format!(r#"<g id="legend" data-colour="creme">{rect}</g>"#)),
        ["novelties/test.svg: legend/@data-colour [unknown-colour]"]
    );
    let error = parse(&page(&format!(
        r#"<g id="legend" data-colour="creme">{rect}</g>"#
    )))
    .unwrap_err();
    assert_eq!(
        error.diagnostics[0].message,
        "unknown palette colour 'creme' (one of: cream, ink)"
    );
}

#[test]
fn every_problem_in_a_file_is_reported_at_once() {
    let body = r##"
        <defs><text id="words">Hi</text><linearGradient id="fade"><stop/><stop offset="1" stop-color="red"/></linearGradient>
            <pattern id="dots" width="2" height="2" patternUnits="userSpaceOnUse"><rect width="1" height="1"/></pattern>
            <clipPath id="clip"><rect width="5" height="5"/></clipPath></defs>
        <rect width="50" height="50"/>
        <g inkscape:label="Layer 5" id="layer5"><image width="5" height="5"/></g>
        <g id="legend">
            <use href="#words"/>
            <path d="M0 0h9v9z" fill="url(#fade)" stroke="url(#fade)"/>
            <path d="M0 0h9v9z" fill="url(#dots)"/>
            <path d="M0 0h9;v9z"/>
            <path d="M0 0h9v9z" clip-path="url(#clip)"/>
            <g id="masked" clip-path="url(#clip)"><path d="M0 0h9v9z"/></g>
            <image width="5" height="5"/>
        </g>
        <g id="sub" fill="#112233" data-colour="none such">
            <path d="M0 0h9v9z"/><path d="M0 0h9v9z" stroke="#FFF"/><path d="M0 0h9v9z" data-colour="ink"/>
        </g>
        <g id="sub2" style="fill:cream"><path d="M0 0h9v9z" stroke="var(--ink)"/></g>
        <g id="SUB2"/>"##;
    let svg = page(body)
        .replace(r#"width="10mm""#, r#"width="100""#)
        .replace(r#"height="8mm""#, r#"height="8 cm""#);
    let expected = [
        "@width [bad-novelty-size]",
        "@height [bad-novelty-size]",
        "rect[1] [unknown-ink-group]",
        "Layer 5 [unknown-ink-group]",
        "defs[1]/text#words [novelty-has-text]",
        "legend/path[1] [unsupported-svg]",
        "legend/path[2] [unsupported-svg]",
        "legend/path[3] [bad-path]",
        "legend/path[4] [unsupported-svg]",
        "legend/g#masked [unsupported-svg]",
        "legend/image[1] [unsupported-svg]",
        "sub/@data-colour [unknown-colour]",
        "sub/path[3] [misplaced-data-colour]",
        "sub [several-colours]",
        "sub2 [duplicate-ink-group]",
        "sub2 [bad-colour]",
        "sub2/path[1] [bad-colour]",
    ];
    assert_eq!(
        lines(parse(&svg).unwrap_err()),
        expected.map(|line| format!("novelties/test.svg: {line}"))
    );
}

#[test]
fn a_file_that_draws_nothing_in_an_ink_has_one_problem() {
    let alone = |body: &str| {
        let [line] = &problems(body)[..] else {
            panic!("{:?}", problems(body));
        };
        line.strip_prefix("novelties/test.svg: ")
            .unwrap()
            .to_owned()
    };
    let rect = r#"<rect width="9" height="9"/>"#;
    // Without ink groups, the groups that are there need no mention of their own.
    assert_eq!(
        alone(&format!(r#"<g id="Layer_1">{rect}</g>"#)),
        " [missing-ink-group]"
    );
    for nothing in [
        "",
        r#"<path d="M0 0h9" />"#,
        r#"<rect width="9" height="9" opacity="0"/>"#,
        r#"<g display="none"><rect width="9" height="9"/></g>"#,
    ] {
        assert_eq!(
            alone(&format!(r#"<g id="legend">{nothing}</g><g id="sub"/>"#)),
            " [empty-drawing]"
        );
    }
    assert_eq!(
        lines(parse("<svg").unwrap_err()),
        ["novelties/test.svg:  [bad-svg]"]
    );
    assert_eq!(
        lines(parse("<html/>").unwrap_err()),
        ["novelties/test.svg:  [bad-svg]"]
    );
}

/// Some programs put what they repeat in entities.
#[test]
fn a_file_with_entities_is_read_and_its_problems_are_found() {
    let entities = r##"<!DOCTYPE svg [<!ENTITY fill "#0A8F5C"><!ENTITY dot '<rect width="9" height="9"/>'>]>"##;
    let svg = |body| format!("{entities}{}", page(body));
    let novelty = parse(&svg(
        r#"<g id="legend" fill="&fill;">&dot;&dot;<path d="M0 0h5v5z"/></g>"#,
    ));
    let novelty = novelty.unwrap();
    assert_eq!(novelty.inks()[0].colour().to_string(), "#0A8F5C");
    assert_eq!(novelty.inks()[0].shapes().len(), 3);
    let error = parse(&svg(
        r#"<g id="legend">&dot;&dot;<g><text>no</text></g></g>"#,
    ));
    assert_eq!(
        lines(error.unwrap_err()),
        ["novelties/test.svg: legend/g[1]/text[1] [novelty-has-text]"]
    );
}

/// Colours are SVG's, however they are written.
#[test]
fn a_colour_can_be_written_in_any_of_svg_s_ways() {
    for colour in [
        "red",
        "RED",
        "#f00",
        "#FF0000",
        "rgb(255, 0, 0)",
        "rgb(100%,0%,0%)",
        "hsl(0,100%,50%)",
        "currentColor",
    ] {
        for body in [
            format!(
                r#"<g id="legend" color="red" fill="{colour}"><rect width="9" height="9"/></g>"#
            ),
            format!(
                r#"<g id="legend" color="red"><rect width="9" height="9" style="fill: {colour} !important"/></g>"#
            ),
        ] {
            let novelty = parse(&page(&body)).unwrap_or_else(|e| panic!("{colour}: {e}"));
            assert_eq!(
                novelty.inks()[0].colour().to_string(),
                "#FF0000",
                "{colour}"
            );
        }
    }
}

#[test]
fn names_stay_in_the_folder_and_one_problem_does_not_hide_another() {
    let folder = tempfile::tempdir().unwrap();
    let novelties = folder.path().join("novelties");
    fs::create_dir(&novelties).unwrap();
    fs::write(novelties.join("three.svg"), three_inks()).unwrap();
    fs::write(
        novelties.join("words.svg"),
        page(r#"<text id="legend">Hi</text>"#),
    )
    .unwrap();
    fs::write(folder.path().join("outside.svg"), three_inks()).unwrap();
    fs::create_dir(novelties.join("folder.svg")).unwrap();

    let absolute = folder.path().join("outside").display().to_string();
    let names = [
        "three",
        "../outside",
        absolute.as_str(),
        "..\\outside",
        "",
        "..",
        "three.",
        " three",
        "th*ee",
        "nul",
        "fusio/pour",
        "fusio/none",
        "fusio/../../outside",
        "words",
        "pour",
        "folder",
        "three",
    ];
    let load = |name| (name, Novelty::load(name, folder.path(), &palette()));
    let loaded: BTreeMap<&str, _> = names.into_iter().map(load).collect();
    let good: Vec<_> = loaded.iter().filter(|(_, n)| n.is_ok()).collect();
    assert_eq!(good.len(), 2);
    assert_eq!(loaded["three"].as_ref().unwrap().inks().len(), 3);
    assert!(loaded["fusio/pour"].is_ok());

    let problem = |name: &str| lines(loaded[name].clone().unwrap_err());
    let bad = ["", "..", "three.", " three", "th*ee", "nul"];
    for name in ["../outside", &absolute, "..\\outside"]
        .into_iter()
        .chain(bad)
    {
        assert_eq!(problem(name), [":  [bad-novelty-name]"], "{name}");
    }
    for name in ["fusio/none", "fusio/../../outside"] {
        assert_eq!(problem(name), [":  [unknown-novelty]"], "{name}");
    }
    assert_eq!(
        problem("words"),
        ["novelties/words.svg: legend [novelty-has-text]"]
    );
    assert_eq!(problem("pour"), ["novelties/pour.svg:  [missing-file]"]);
    assert_eq!(
        problem("folder"),
        ["novelties/folder.svg:  [unreadable-file]"]
    );
    let missing = loaded["pour"].as_ref().unwrap_err();
    assert_eq!(
        missing.diagnostics[0].message,
        "there is no file 'novelties/pour.svg' (Fusio's own is 'fusio/pour')"
    );
}

// ------------------------------------------------------------------------------------ overflow

/// A 10 x 8 mm page with ink from 2 to 4 mm across and from 3 to 6 mm down.
fn block() -> Novelty {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="8mm" viewBox="0 0 10 8">
        <g id="legend"><path d="M2.5 3.5h1v2h-1z" stroke="black" stroke-width="1"/></g></svg>"#;
    parse(svg).unwrap()
}

#[test]
fn what_is_off_the_printed_top_is_told_in_millimetres() {
    let at = |offset| block().overflow(&cap("cherry R3 1u"), &on_key(Anchor::TopLeft, offset));
    assert_eq!(at([0.0, 0.0]), []);
    let past = at([-2.5, 0.0]);
    let [(InkChannel::Legend, edges)] = &past[..] else {
        panic!("{past:?}");
    };
    let [(Edge::Left, by)] = edges[..] else {
        panic!("{edges:?}");
    };
    assert!((by - 0.5).abs() < 0.2, "{by}");
}

#[test]
fn the_edge_of_a_printed_top_is_as_large_as_its_box() {
    for spec in [
        "cherry R1 1u",
        "cherry R3 2.25u",
        "sa R2 1u",
        "cherry R3 1.5x2u iso",
    ] {
        let cap = cap(spec);
        let (edge, top) = (printed_edge(&cap), cap.top_rect());
        let edges = edge.bounding_box();
        assert_box(edges, [0.0, 0.0, top.width(), top.height()], 0.15);
        let is_l = edge.area().abs() < 0.9 * edges.area();
        assert_eq!(is_l, spec.ends_with("iso"), "{spec}");
    }
}

fn message(novelty: &Novelty, spec: &str, key: &Art) -> String {
    let error = novelty.check(&cap(spec), key).unwrap_err();
    assert_eq!(
        lines(error.clone()),
        ["novelties/test.svg: legend [ink-overflow]"]
    );
    error.diagnostics[0].message.clone()
}

#[test]
fn ink_that_reaches_off_the_top_is_told_by_how_much_and_where() {
    // The top is 11.415 x 13.931 mm. In the middle, ink starts 2.7075 mm from the left edge and
    // 5.9656 mm from the back one, and ends 6.7075 and 4.9656 mm from the others.
    let spec = "cherry R3 1u";
    let block = block();
    let middle = |x, y| on_key(Anchor::Middle, [x, y]);
    let within = [-2.707, 6.707, -5.965, 4.965];
    for [x, y] in [[within[0], within[2]], [within[1], within[3]]] {
        assert_eq!(block.check(&cap(spec), &middle(x, y)), Ok(()));
    }
    for (key, past) in [
        (middle(-3.2075, 0.0), "0.50 mm past the left edge"),
        (middle(7.0, 0.0), "0.29 mm past the right edge"),
        (middle(0.0, -7.0), "1.03 mm past the back (upper) edge"),
        (middle(0.0, 5.0), "0.03 mm past the front (lower) edge"),
        (
            middle(-3.0, 6.0),
            "0.29 mm past the left edge, 1.03 mm past the front (lower) edge",
        ),
        (
            on_key(Anchor::TopLeft, [-3.0, 0.0]),
            "1.00 mm past the left edge",
        ),
        (
            on_key(Anchor::BottomRight, [7.0, 0.0]),
            "1.00 mm past the right edge",
        ),
    ] {
        assert_eq!(
            message(&block, spec, &key),
            format!("it reaches off the printed top of cherry R3 1u (11.42 x 13.93 mm): {past}")
        );
    }
    // The page can hang over the edge: only ink counts, each on its own.
    let two = page(
        r#"<g id="legend"><rect x="30" y="30" width="9" height="9"/></g>
        <g id="sub"><rect x="80" y="30" width="9" height="9"/></g>"#,
    );
    let error = parse(&two).unwrap();
    let error = error.check(&cap(spec), &on_key(Anchor::MiddleRight, [2.0, 0.0]));
    assert_eq!(
        lines(error.unwrap_err()),
        ["novelties/test.svg: sub [ink-overflow]"]
    );
}

/// The top of an SA cap that leans is narrower at its high end than its box is.
#[test]
fn ink_beside_a_top_that_narrows_is_off_it() {
    let block = block();
    // The ink is 0.1 mm from the left side of the box, and 2.2 mm from its back or 2 from its front.
    let back = on_key(Anchor::TopLeft, [-1.9, -0.8]);
    let front = on_key(Anchor::BottomLeft, [-1.9, 0.0]);
    let message = message(&block, "sa R1 1u", &back);
    assert!(message.ends_with("mm past the left edge"), "{message}");
    assert_eq!(block.check(&cap("sa R1 1u"), &front), Ok(()));
    // One that leans the other way has it at the front, and a level one nowhere.
    assert!(block.check(&cap("sa R4 1u"), &front).is_err());
    assert_eq!(block.check(&cap("sa R4 1u"), &back), Ok(()));
    assert_eq!(block.check(&cap("sa R3 1u"), &back), Ok(()));
}

/// Each edge is named once, with all of the way back onto the top.
#[test]
fn ink_past_the_box_and_a_side_that_comes_in_is_told_once() {
    let block = block();
    let past = |left: f64| {
        let message = message(
            &block,
            "sa R1 1u",
            &on_key(Anchor::TopLeft, [left - 2.0, -0.8]),
        );
        let (_, past) = message.split_once("): ").unwrap();
        let by = past.strip_suffix(" mm past the left edge").unwrap();
        by.parse::<f64>().unwrap()
    };
    let beside = past(0.0);
    assert!((0.3..0.7).contains(&beside), "{beside}");
    assert!((past(-1.0) - beside - 1.0).abs() < 0.03, "{}", past(-1.0));
}

/// The sides of long spherical tops come in as well, and so do those of an L.
#[test]
fn ink_beside_an_l_that_narrows_is_off_it() {
    let block = block();
    let check = |spec: &str, at: Anchor, offset: [f64; 2]| -> Option<String> {
        let error = block.check(&cap(spec), &on_key(at, offset)).err()?;
        let message = &error.diagnostics[0].message;
        Some(message.split_once("): ").unwrap().1.to_owned())
    };
    // Its ink ends at the right side of the box, 2.2 mm from the back.
    let right = [6.0, -0.8];
    for spec in ["sa R3 1x2u", "sa R3 1.5x2u iso", "sa R2 2.25x2u big-enter"] {
        let past = check(spec, Anchor::TopRight, right).unwrap_or_else(|| panic!("{spec}"));
        assert!(past.ends_with("mm past the right edge"), "{spec}: {past}");
        // Half a millimetre further in, it is on the top.
        assert_eq!(check(spec, Anchor::TopRight, [5.5, -0.8]), None, "{spec}");
    }
    // The left side of the box is only there beside the wider row. The other one has its own.
    let left = |at, down| check("sa R3 1.5x2u iso", at, [-2.0, down]);
    let past = left(Anchor::TopLeft, -0.8).unwrap();
    assert!(past.ends_with("mm past the left edge"), "{past}");
    let past = left(Anchor::BottomLeft, 0.0).unwrap();
    assert!(
        past.ends_with("the L leaves out at the front (lower) left"),
        "{past}"
    );
    assert!(!past.contains("left edge"), "{past}");
}

/// What is checked is where it is drawn.
#[test]
fn a_novelty_hangs_by_its_page_on_every_anchor() {
    let block = block();
    let cap = cap("cherry R3 1u");
    let top = cap.top_rect().size();
    let context = LegendContext::default();
    let ink = |key: &Art| {
        let art = block.form(key).draw(top, &context).unwrap();
        art.bounds(InkChannel::Legend).unwrap()
    };
    for anchor in Anchor::ALL {
        let place = ink(&on_key(*anchor, [0.0; 2]));
        // Into the back left corner, into the front right one, and out of each a little.
        let back_left = [-place.x0, -place.y0];
        let front_right = [top.width - place.x1, top.height - place.y1];
        for ([x, y], out) in [(back_left, -0.02), (front_right, 0.02)] {
            let key = on_key(*anchor, [x, y]);
            assert!(top.to_rect().inflate(1e-6, 1e-6).contains_rect(ink(&key)));
            assert_eq!(block.check(&cap, &key), Ok(()), "{anchor}");
            for off in [[x + out, y], [x, y + out]] {
                assert!(block.check(&cap, &on_key(*anchor, off)).is_err());
            }
        }
    }
}

#[test]
fn ink_has_to_stay_out_of_the_corner_that_an_l_leaves_out() {
    // The front left corner of an ISO Enter's box is no part of its top: 4.7 mm across, from
    // 13.9 mm down.
    let iso = "cherry R3 1.5x2u iso";
    let at = |x, y| on_key(Anchor::TopLeft, [x, y]);
    let block = block();
    // The ink is 2 x 3 mm, from (2, 3) on its page.
    let corner = |x: f64, y: f64| at(x - 2.0, y - 3.0);
    for (x, y) in [(0.0, 0.0), (0.0, 10.6), (5.0, 25.0)] {
        assert_eq!(block.check(&cap(iso), &corner(x, y)), Ok(()));
    }
    for (x, y, past) in [
        (0.0, 12.0, "1.1"),
        (3.0, 25.0, "1.7"),
        // The shorter way out counts: up here, to the right there.
        (1.0, 13.0, "2.1"),
        (2.0, 20.0, "2.7"),
    ] {
        let message = message(&block, iso, &corner(x, y));
        let end = " mm into the corner that the L leaves out at the front (lower) left";
        let by = message
            .strip_suffix(end)
            .unwrap_or_else(|| panic!("{message}"));
        assert!(by.contains(&format!("mm): {past}")), "{message}");
    }
    let message = message(&block, "cherry R2 2.25x2u big-enter", &corner(0.0, 0.0));
    assert!(message.ends_with("at the back (upper) left"), "{message}");

    // The corner inside the L is round, and the top goes on up to there.
    let dot = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1mm" height="1mm" viewBox="0 0 10 10">
        <g id="legend"><rect width="2" height="2"/></g></svg>"#;
    let dot = parse(dot).unwrap();
    assert_eq!(dot.check(&cap(iso), &at(4.5, 13.9)), Ok(()));
    assert!(dot.check(&cap(iso), &at(3.0, 14.5)).is_err());

    // An L of ink spans the corner without a drop in it.
    let l = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="32mm" viewBox="0 0 20 32">
        <g id="legend"><path d="M1 1H19V31H6V13H1Z"/></g></svg>"#;
    assert_eq!(parse(l).unwrap().check(&cap(iso), &at(0.0, 0.0)), Ok(()));
}

/// The ink's box, computed from outlines, against the pixels that resvg paints of the same file.
#[test]
fn ink_ends_where_its_paint_does() {
    const PX_PER_MM: f32 = 40.0;
    const MARGIN: f32 = 10.0;
    let drawings = [
        // Far from its control points.
        r#"<path d="M20 40C20 -60 80 140 80 40Z"/>"#,
        r#"<path d="M20 20L50 60L25 20" fill="none" stroke="black" stroke-width="4" stroke-miterlimit="20"/>"#,
        r#"<path d="M20 20L50 60L25 20" fill="none" stroke="black" stroke-width="4" stroke-linejoin="round" stroke-linecap="round"/>"#,
        r#"<path d="M20 20L50 60" stroke="black" stroke-width="9" stroke-linecap="square"/>"#,
        r#"<path d="M10 20H80" stroke="black" stroke-width="5" stroke-dasharray="7 30"/>"#,
        r#"<g transform="translate(50 40) rotate(30) scale(2 .5)"><circle r="12" fill="none" stroke="black" stroke-width="6"/></g>"#,
        r#"<g transform="skewX(30)"><path d="M10 10h30v30h-30zM15 15h20v20h-20z" fill-rule="evenodd"/></g>"#,
        // A tight curve with a wide line.
        r#"<path d="M40 40c0 -8 4 -8 4 0" fill="none" stroke="black" stroke-width="14"/>"#,
        // Beyond the page.
        r#"<ellipse cx="0" cy="80" rx="30" ry="20"/>"#,
        r#"<text display="none">no</text><rect x="5" y="5" width="20" height="3" rx="1.5" transform="rotate(-20)"/>"#,
    ];
    for drawing in drawings {
        let svg = page(&format!(r#"<g id="legend">{drawing}</g>"#));
        let ink = parse(&svg).unwrap().inks()[0].bounds();

        let options = usvg::Options {
            dpi: 25.4,
            ..usvg::Options::default()
        };
        let tree = usvg::Tree::from_str(&svg, &options, &usvg::Resolvers::default()).unwrap();
        let size = |mm: f32| ((mm + 2.0 * MARGIN) * PX_PER_MM) as u32;
        let mut pixels = tiny_skia::Pixmap::new(size(10.0), size(8.0)).unwrap();
        let place = tiny_skia::Transform::from_translate(MARGIN, MARGIN);
        let place = place.post_scale(PX_PER_MM, PX_PER_MM);
        resvg::render(&tree, place, &mut pixels.as_mut());
        let mut painted: Option<Rect> = None;
        for (i, pixel) in pixels.pixels().iter().enumerate() {
            if pixel.alpha() >= 128 {
                let (x, y) = (i as u32 % pixels.width(), i as u32 / pixels.width());
                let pixel = Rect::from_origin_size((f64::from(x), f64::from(y)), (1.0, 1.0));
                painted = Some(painted.map_or(pixel, |p| p.union(pixel)));
            }
        }
        let painted = painted
            .unwrap()
            .scale_from_origin(1.0 / f64::from(PX_PER_MM));
        let margin = f64::from(MARGIN);
        let painted = painted - kurbo::Vec2::new(margin, margin);
        // A sharp tip covers less than half of its last pixels.
        let within = 2.5 / f64::from(PX_PER_MM);
        let painted = [painted.x0, painted.y0, painted.x1, painted.y1];
        assert_box(ink, painted, within);
    }
}
