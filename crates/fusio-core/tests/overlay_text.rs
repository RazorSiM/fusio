//! An overlay's text is drawn with Fusio's own fonts, also after an editor has been at it.

use fusio_core::FusioError;
use fusio_core::preview::overlay::rasterise;
use fusio_core::surface::fonts::{BundledFont, FontLibrary};
use resvg::tiny_skia::Pixmap;

const SIZE: [u32; 2] = [240, 120];

fn draw(body: &str) -> Result<Pixmap, FusioError> {
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:e="urn:editor" width="240" height="120"
            viewBox="0 0 240 120"><g font-family="Jost" fill="#102030">{body}</g></svg>"##
    );
    rasterise(&svg, "overlay.svg", SIZE)
}

/// Whether two overlays are the same picture.
fn alike(one: &str, other: &str) -> bool {
    draw(one).unwrap() == draw(other).unwrap()
}

/// `R4` as Fusio writes it.
const PLAIN: &str =
    r#"<text x="200" y="80" font-size="50" font-weight="500" text-anchor="end">R4</text>"#;

#[test]
fn text_is_the_outline_of_its_glyphs() {
    let jost = FontLibrary::new().bundled(BundledFont::Jost).clone();
    let jost = jost.at_weight(500).unwrap();
    let left = 200.0 - jost.advance("R4", 50.0, 0.0).unwrap();
    let outline = jost.outline("R4", (left, 80.0), 50.0, 0.0).unwrap();
    let path = format!(r#"<path d="{}"/>"#, outline.to_svg());
    let picture = draw(PLAIN).unwrap();
    assert!(alike(PLAIN, &path));
    let solid = picture.pixels().iter().find(|p| p.is_opaque()).unwrap();
    assert_eq!(
        [solid.red(), solid.green(), solid.blue()],
        [0x10, 0x20, 0x30]
    );
}

#[test]
fn what_editors_make_of_it_is_drawn_the_same() {
    for (editor, body) in [
        (
            "a style instead of attributes",
            r#"<text style="font-size:50px;font-family:'Jost', sans-serif;font-weight:500;font-style:normal;text-anchor:end;letter-spacing:0px" x="200" y="80">R4</text>"#,
        ),
        (
            "a line of its own, with the editor's attributes",
            r#"<text xml:space="preserve" x="0" y="0" font-size="12" e:role="text"><tspan e:role="line" x="200" y="80" style="font-size:50px;font-weight:500;text-anchor:end">R4</tspan></text>"#,
        ),
        (
            "white space round the lines",
            "<text font-size='50' font-weight='500' text-anchor='end'>\n    <tspan x='200' y='80'>\n  R4 </tspan>\n </text>",
        ),
        (
            "moved, and sized by its group",
            r#"<g transform="translate(150 70)" font-size="25" font-weight="500"><text transform="translate(50 10)" font-size="2em" text-anchor="end">R4</text></g>"#,
        ),
        (
            "in points",
            r#"<text x="200" y="80" font-size="37.5pt" font-weight="500" text-anchor="end">R4</text>"#,
        ),
        (
            "an entity",
            r#"<text x="200" y="80" font-size="50" font-weight="500" text-anchor="end">&#82;4<title>Row</title></text>"#,
        ),
    ] {
        assert!(alike(body, PLAIN), "{editor}");
    }
}

#[test]
fn runs_follow_each_other() {
    let together = r#"<text x="20" y="80" font-size="40" font-weight="400">ISO big</text>"#;
    let apart =
        r#"<text x="20" y="80" font-size="40" font-weight="400">ISO <tspan>big</tspan></text>"#;
    assert!(alike(together, apart));

    // The middle of what is anchored together, moved by the second part's own shift.
    let jost = FontLibrary::new().bundled(BundledFont::Jost).clone();
    let jost = jost.at_weight(400).unwrap();
    let width = |text| jost.advance(text, 40.0, 3.0).unwrap();
    let left = 120.0 - (width("A") + 10.0 + width("B")) / 2.0;
    let paths: String = [
        ("A", left, 60.0),
        ("B", left + width("A") + 10.0, 60.0 + 20.0),
    ]
    .map(|(text, x, y)| {
        let outline = jost.outline(text, (x, y), 40.0, 3.0).unwrap();
        format!(r#"<path d="{}"/>"#, outline.to_svg())
    })
    .concat();
    let text = r#"<text x="120" y="60" font-size="40" letter-spacing="3" text-anchor="middle">A<tspan dx="10" dy="0.5em">B</tspan></text>"#;
    assert!(alike(text, &paths));
}

#[test]
fn what_cannot_be_drawn_right_is_a_problem_and_never_another_font() {
    for (body, code, what) in [
        (
            r#"<text font-family="Helvetica">R1</text>"#,
            "unknown-font",
            "Helvetica",
        ),
        ("<text>\u{4e2d}</text>", "missing-glyph", "U+4E2D"),
        (
            r#"<text font-weight="950">R1</text>"#,
            "font-weight-out-of-range",
            "950",
        ),
        (
            r#"<text style="font-style: italic">R1</text>"#,
            "unsupported-text",
            "font-style",
        ),
        (
            r#"<text x="10 20">R1</text>"#,
            "unsupported-text",
            "'10 20'",
        ),
        (
            "<style>.a { font-size: 12px }</style>",
            "unsupported-text",
            "style sheet",
        ),
        (
            r##"<text><textPath href="#a">R1</textPath></text>"##,
            "unsupported-text",
            "textPath",
        ),
        (
            r#"<image href="logo.png" width="9" height="9"/>"#,
            "unsupported-text",
            "picture",
        ),
        ("<text>", "bad-svg", "SVG"),
    ] {
        let Err(FusioError::Validation(error)) = draw(body) else {
            panic!("{body} is drawn");
        };
        let [problem] = &error.diagnostics[..] else {
            panic!("{error}");
        };
        assert_eq!(problem.file, "overlay.svg");
        assert_eq!(problem.code, code, "{body}");
        assert!(problem.message.contains(what), "{problem}");
    }
}

#[test]
fn all_problems_come_at_once_with_their_lines() {
    let body = "\n<text font-family='A'>x</text>\n<text>y</text>\n<text font-family='B'>z</text>";
    let Err(FusioError::Validation(error)) = draw(body) else {
        panic!("it is drawn");
    };
    let lines: Vec<_> = error.diagnostics.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(lines, ["line 3", "line 5"]);
}

#[test]
fn only_the_proportions_of_the_svg_matter() {
    let svg = |width: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="30mm"
            viewBox="0 0 240 120">{PLAIN}</svg>"#
        )
    };
    let resized = rasterise(&svg("60mm"), "overlay.svg", SIZE).unwrap();
    let plain = rasterise(
        &format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120">{PLAIN}</svg>"#
        ),
        "overlay.svg",
        SIZE,
    )
    .unwrap();
    let differ = |(a, b): (&u8, &u8)| a.abs_diff(*b) > 2;
    assert!(!resized.data().iter().zip(plain.data()).any(differ));
    let error = rasterise(&svg("70mm"), "overlay.svg", SIZE).unwrap_err();
    assert!(error.to_string().contains("[wrong-proportions]"), "{error}");
}

#[test]
fn text_from_an_entity_is_a_problem() {
    let svg = r#"<!DOCTYPE svg [<!ENTITY row "<text x='20' y='80'>R1</text>">]>
        <svg xmlns="http://www.w3.org/2000/svg" width="240" height="120">&row;&row;</svg>"#;
    let error = rasterise(svg, "overlay.svg", SIZE).unwrap_err().to_string();
    assert!(error.contains("line 1: text from an entity"), "{error}");
}

#[test]
fn a_filter_reads_no_file() {
    // A picture that would fill the overlay with red, if it were opened.
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("secret.svg");
    let red = r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120"><rect width="240" height="120" fill="#FF0000"/></svg>"##;
    std::fs::write(&file, red).unwrap();
    for href in ["href", "xlink:href"] {
        let body = format!(
            r#"<filter id="f" xmlns:xlink="http://www.w3.org/1999/xlink"
                filterUnits="userSpaceOnUse" x="0" y="0" width="240" height="120"
                ><feImage {href}="{}"/></filter>
            <rect width="240" height="120" filter="url(#f)"/>"#,
            file.display()
        );
        let picture = draw(&body).unwrap();
        let drawn = picture.pixels().iter().filter(|p| p.alpha() > 0).count();
        assert_eq!(drawn, 0, "{href}");
    }
}
