//! The font library: bundled and project faces, weights, charset checks and damaged files.

use fusio_core::surface::fonts::{BundledFont, Face, FontError, FontLibrary, missing_glyphs};
use kurbo::Shape;

const JOST: &[u8] = include_bytes!("../../../assets/fonts/Jost/Jost[wght].ttf");
const ROUNDED: &[u8] =
    include_bytes!("../../../assets/fonts/RoundedMplus1c/MPLUSRounded1c-Bold.ttf");
const FUSIO_SANS: &[u8] = include_bytes!("../../../assets/fonts/FusioSans/FusioSans-Bold.otf");

#[test]
fn bundled_faces_are_found_by_family_at_their_legend_weight() {
    let library = FontLibrary::new();
    for font in BundledFont::ALL {
        let face = library.face(font.as_str()).unwrap();
        assert_eq!(face.family(), library.bundled(*font).family());
        assert_eq!(face.weight(), font.weight());
        assert!(face.metrics().cap > 0.5, "{font}");
    }
    let error = library.face("Nonesuch Sans").unwrap_err();
    assert_eq!(error.code(), "unknown-font");
    assert!(error.to_string().contains("Noto Sans KR"), "{error}");
}

#[test]
fn a_library_is_shared_between_threads() {
    let library = FontLibrary::new();
    let widths: Vec<f64> = std::thread::scope(|scope| {
        let measure = || {
            library
                .bundled(BundledFont::NotoSansJp)
                .advance("かな", 5.0, 0.0)
        };
        let threads: Vec<_> = (0..8).map(|_| scope.spawn(measure)).collect();
        threads
            .into_iter()
            .map(|t| t.join().unwrap().unwrap())
            .collect()
    });
    assert!(widths.iter().all(|w| w.to_bits() == widths[0].to_bits()));
}

#[test]
fn a_project_brings_its_own_fonts() {
    let mut library = FontLibrary::new();
    let label = Face::load("Label", JOST.to_vec(), Some(700)).unwrap();
    library.add(label).unwrap();
    let label = library.face("Label").unwrap();
    assert_eq!(label.weight(), Some(700));
    let same = library.bundled(BundledFont::Jost).at_weight(700).unwrap();
    assert_eq!(label.glyph('R'), same.glyph('R'));

    let twin = Face::load("Label", FUSIO_SANS.to_vec(), None).unwrap();
    assert_eq!(library.add(twin).unwrap_err().code(), "duplicate-font");
    let bundled = Face::load("Jost", JOST.to_vec(), None).unwrap();
    assert_eq!(library.add(bundled).unwrap_err().code(), "duplicate-font");
}

#[test]
fn a_weight_must_be_one_the_font_has() {
    let error = Face::load("Label", JOST.to_vec(), Some(1000)).unwrap_err();
    let diagnostic = error.diagnostic("keyset.json", "fonts.Label.weight");
    assert_eq!(diagnostic.code, "font-weight-out-of-range");
    assert_eq!(
        diagnostic.message,
        "'Label' has weights 100 to 900, not 1000"
    );
    for font in [ROUNDED, FUSIO_SANS] {
        let error = Face::load("Label", font.to_vec(), Some(700)).unwrap_err();
        assert_eq!(error.code(), "fixed-font-weight");
    }
}

#[test]
fn a_font_says_its_name_and_its_weights() {
    let label = Face::load("Label", JOST.to_vec(), None).unwrap();
    assert_eq!(label.own_name().as_deref(), Some("Jost"));
    assert_eq!(label.weights(), Some([100, 900]));
    let sans = Face::load("Label", FUSIO_SANS.to_vec(), None).unwrap();
    assert_eq!(sans.own_name().as_deref(), Some("Fusio Sans Bold"));
    assert_eq!(sans.weights(), None);
}

#[test]
fn a_heavier_weight_draws_more_ink_at_the_same_type_size() {
    let library = FontLibrary::new();
    let regular = library.bundled(BundledFont::NotoSansJp);
    let black = regular.at_weight(900).unwrap();
    let area = |face: &Face| face.glyph('の').unwrap().outline.area().abs();
    assert!(area(&black) > 1.3 * area(regular));
    assert_eq!(black.metrics(), regular.metrics());
}

#[test]
fn every_missing_character_is_reported_once_per_family_with_its_texts() {
    let library = FontLibrary::new();
    let latin = library.bundled(BundledFont::FusioSans);
    let labels = library.bundled(BundledFont::Jost);
    let kana = library.bundled(BundledFont::NotoSansJp);
    let problems = missing_glyphs([
        (latin, "Page\nUp"),
        (latin, "☃ 1"),
        (labels, "ㅂ"),
        (kana, "ぬ"),
        (latin, "Num"),
        (latin, "♔ ♔"),
        (latin, "☃♔"),
    ]);
    let found: Vec<_> = problems
        .iter()
        .map(|p| p.diagnostic("kits/base.json", ""))
        .collect();
    assert!(found.iter().all(|d| d.code == "missing-glyph"));
    let messages: Vec<_> = found.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            r#"'Fusio Sans' has no glyph for '☃' U+2603 (in "☃ 1", "☃♔"), '♔' U+2654 (in "♔ ♔", "☃♔")"#,
            r#"'Jost' has no glyph for 'ㅂ' U+3142 (in "ㅂ")"#,
        ]
    );
    assert_eq!(missing_glyphs([(latin, "Num Lock"), (latin, "Ä\n×−Ω")]), []);
}

#[test]
fn fusio_gorton_covers_all_standard_scripts_and_has_normal_spacing() {
    let library = FontLibrary::new();
    let gorton = library.bundled(BundledFont::FusioGorton);
    let samples = [
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
        "!@#$%^&*()-_=+[]{}|\\;:'\",.<>/?`~",
        "×÷−ÄÖÜÅÆØÑÇßẞ€£¥₩₽µ°§½²³¤´¨",
        "ЁЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ№",
        "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩς΄",
        "CAPS LOCK NUM LOCK SCROLL LOCK",
    ];
    assert_eq!(
        missing_glyphs(samples.into_iter().map(|text| (gorton, text))),
        []
    );
    let space = gorton.advance(" ", 1.0, 0.0).unwrap();
    assert!((0.25..0.5).contains(&space), "space advance = {space}");

    // Variable weight axis 400..=700 grows stroke ink smoothly while keeping cap height stable
    let regular = gorton.at_weight(400).unwrap();
    let medium = gorton.at_weight(550).unwrap();
    let bold = gorton.at_weight(700).unwrap();
    assert_eq!(
        gorton.at_weight(800).unwrap_err().code(),
        "font-weight-out-of-range"
    );
    let area = |face: &Face| face.glyph('H').unwrap().outline.area().abs();
    assert!(area(&medium) > area(&regular) * 1.15);
    assert!(area(&bold) > area(&medium) * 1.15);
    assert_eq!(bold.metrics(), regular.metrics());
}

/// Signs share their caps with digits. The mean stroke of an outline is twice its area over its length.
#[test]
fn signs_of_fusio_gorton_are_no_heavier_than_its_digits() {
    let library = FontLibrary::new();
    for weight in [400, 550, 700] {
        let face = library.bundled(BundledFont::FusioGorton);
        let face = face.at_weight(weight).unwrap();
        let stroke = |character| {
            let outline = &face.glyph(character).unwrap().outline;
            2.0 * outline.area().abs() / outline.perimeter(1e-4)
        };
        for sign in "&%#'\"`´‘’“”".chars() {
            let heavier = stroke(sign) / stroke('8');
            assert!(heavier < 1.05, "{sign} at {weight}: {heavier:.2}");
        }
    }
}

#[test]
fn text_with_missing_characters_is_never_drawn() {
    let library = FontLibrary::new();
    let latin = library.bundled(BundledFont::FusioSans);
    let error = latin.outline("a☃", (0.0, 0.0), 5.0, 0.0).unwrap_err();
    assert!(matches!(error, FontError::MissingGlyphs { .. }));
    assert_eq!(latin.ink_box("a☃", 5.0, 0.0, 0.0), Err(error.clone()));
    assert_eq!(latin.advance("a☃", 5.0, 0.0), Err(error));
}

#[test]
fn a_file_that_is_no_usable_font_is_refused() {
    let half = &FUSIO_SANS[..FUSIO_SANS.len() / 2];
    for data in [&b""[..], b"not a font at all", &JOST[..100], half] {
        let error = Face::load("Label", data.to_vec(), None).unwrap_err();
        assert_eq!(error.code(), "unreadable-font", "{error}");
    }
}

/// Bytes overwritten all over the file: each font is refused, or its glyphs draw or are missing.
#[test]
fn a_damaged_font_never_panics() {
    for font in [JOST, FUSIO_SANS] {
        for i in 0..300 {
            let mut data = font.to_vec();
            // Half of the damage goes to the headers and small tables at the start.
            let reach = if i % 2 == 0 { 2000 } else { data.len() };
            for k in 0..4 {
                let at = (i * 7919 + k * 104_729) % reach;
                data[at] = data[at].wrapping_add(85 + u8::try_from(k).unwrap());
            }
            if let Ok(face) = Face::load("Label", data, None) {
                assert!(face.type_size(4.0).is_finite());
                for c in "Hxgß&".chars() {
                    let _ = face.ink_box(&c.to_string(), 5.0, 0.0, 0.0);
                }
            }
        }
    }
}
