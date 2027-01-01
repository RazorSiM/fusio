//! The standard legends: each set is whole on every key of the usual layouts, its ink is where
//! `golden/legends_standard.tsv` has it, and stays on the cap and apart.

use std::borrow::Cow;
use std::collections::BTreeSet;

use fusio_core::profile::ProfileId;
use fusio_core::profile::params::Solid;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::LegendOptions;
use fusio_core::surface::InkChannel;
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::legends::model::{Content, Form, IconItem, IconName, Item, LegendSet};
use fusio_core::surface::legends::shape::LegendArt;
use fusio_core::surface::legends::standard::{
    KeySpec, find, has_icon, names, parse_key_spec, standard,
};
use kurbo::{BezPath, ParamCurve, Point, Rect, Shape, Size};
use resvg::{tiny_skia, usvg};
use serde_json::{Value, json};

/// Every set of the golden values, as a kit asks for it.
fn sets() -> [(&'static str, Value); 19] {
    let script = |name: &str| json!({ "script": name });
    let only = |name: &str| json!({ "script": name, "script_only": true });
    [
        ("text", json!({})),
        ("icons", json!({ "mods": "icon" })),
        ("both", json!({ "mods": "both" })),
        ("hiragana", script("hiragana")),
        ("hiragana-only", only("hiragana")),
        (
            "hiragana-small",
            json!({ "script": "hiragana", "small_kana": true }),
        ),
        (
            "hiragana-only-small",
            json!({ "script": "hiragana", "script_only": true, "small_kana": true }),
        ),
        ("katakana", script("katakana")),
        (
            "katakana-only",
            json!({ "script": "katakana", "script_only": true, "mods": "icon" }),
        ),
        (
            "katakana-small",
            json!({ "script": "katakana", "small_kana": true }),
        ),
        (
            "katakana-only-small",
            json!({ "script": "katakana", "script_only": true, "small_kana": true }),
        ),
        ("hangul", script("hangul")),
        ("hangul-only", only("hangul")),
        ("cyrillic", script("cyrillic")),
        ("cyrillic-only", only("cyrillic")),
        ("greek", script("greek")),
        ("greek-only", only("greek")),
        ("greek-full", script("greek-full")),
        ("greek-full-only", only("greek-full")),
    ]
}

/// The keys of full-size ANSI, ISO (with the German and Nordic ones) and JIS boards, on the caps
/// they come on.
const KEYS: &[(&str, &[&str])] = &[
    (
        "R1 1u",
        &[
            "Esc", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
            "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
        ],
    ),
    (
        "R1 1u",
        &[
            "Print Screen",
            "Scroll Lock",
            "Pause",
            "Insert",
            "Home",
            "Page Up",
            "Delete",
            "End",
            "Page Down",
            "PrtSc",
            "Break",
            "Ins",
            "Del",
            "PgUp",
            "PgDn",
        ],
    ),
    (
        "R1 1u",
        &[
            "`",
            "1",
            "2",
            "3",
            "4",
            "5",
            "6",
            "7",
            "8",
            "9",
            "0",
            "-",
            "=",
            "Backspace",
        ],
    ),
    (
        "R1 1u",
        &[
            "Zenkaku", "JIS 2", "JIS 6", "JIS 7", "JIS 8", "JIS 9", "JIS 0", "JIS -", "JIS ^",
            "JIS ¥",
        ],
    ),
    (
        "R1 1u",
        &[
            "^ °", "§ ½", "½ §", "| §", "2 \" ²", "2 \" @", "3 § ³", "3 # £", "4 $", "4 ¤ $",
            "5 %", "5 % €", "6 &", "7 / {", "8 ( [", "9 ) ]", "0 = }", "ß ? \\", "+ ? \\", "+ ?",
            "´ `", "´ ` |", "\\ ` ´",
            // UK, FR, IT, ES, PT, CH, BE, NL, CZ, HU, IS, TR
            "` ¬ ¦", "2 \"", "3 £", "4 $ €", "²", "& 1", "é 2 ~", "\" 3 #", "' 4 {", "( 5 [",
            "- 6 |", "è 7 `", "_ 8 \\", "ç 9 ^", "à 0 @", ") ° ]", "= + }", "\\ |", "7 /", "8 (",
            "9 )", "0 =", "' ?", "ì ^", "º ª \\", "1 ! |", "3 · #", "4 $ ~", "6 & ¬", "¡ ¿",
            "4 $ §", "« »", "§ °", "1 + ¦", "3 * #", "4 ç", "7 / |", "8 ( ¢", "' ? ´", "^ ` ~",
            "² ³", "& 1 |", "é 2 @", "' 4", "( 5", "§ 6 ^", "è 7", "! 8", "ç 9 {", "à 0 }", ") °",
            "@ § ¬", "1 ! ¹", "3 # ³", "4 $ ¼", "5 % ½", "6 & ¾", "7 _ £", "8 ( {", "9 ) }", "0 '",
            "/ ? \\", "° ~ ¸", "; °", "+ 1 ~", "ě 2 ˇ", "š 3 ^", "č 4 ˘", "ř 5 °", "ž 6 ˛",
            "ý 7 `", "á 8 ˙", "í 9 ´", "é 0 ˝", "= % ¨", "´ ˇ ¸", "0 §", "1 '", "3 +", "4 !",
            "6 /", "7 =", "° ¨", "\" é", "2 ' £", "3 ^ #", "4 + $", "5 % ½", "* ? \\", "- _ |",
        ],
    ),
    ("R1 1.5u", &["Backspace", "Delete"]),
    ("R1 2u", &["Backspace"]),
    (
        "R2 1u",
        &[
            "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]", "\\", "Tab",
        ],
    ),
    (
        "R2 1u",
        &[
            "Ü", "Å", "Ð", "Ó", "Ő", "Ú", "Ğ", "Q @", "E €", "E Ę", "O Ó", "+ * ~", "¨ ^ ~",
            "JIS @", "JIS [", "^ ¨", "$ £ ¤", "^ ¨ [", "$ * ]", "è é [", "+ * ]", "` ^ [", "+ * ¨",
            "ü è [", "¨ ! ]", "¨ ^", "* |", "ú /", ") (",
        ],
    ),
    ("R2 1.5u", &["Tab", "\\"]),
    (
        "R3 1u",
        &[
            "A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "ISO #",
        ],
    ),
    (
        "R3 1u",
        &[
            "Ö", "Ä", "Æ", "Ø", "Ñ", "Ç", "É", "Á", "Ű", "Ş", "İ", "Ç }", "A Ą", "S Ś", "L Ł",
            "# '", "' *", "' @", "JIS ;", "JIS :", "JIS ]", "ù %", "* µ", "ù % ´", "µ £ `",
            "ò ç @", "à ° #", "ù §", "´ ¨ {", "º ª", "~ ^", "ö é", "ä à {", "$ £ }", "+ ±", "ů \"",
            "§ !", "¨ '", "´ '", "+ *",
        ],
    ),
    ("R3 1u bar", &["F", "J"]),
    ("R3 1u scoop", &["F", "J"]),
    ("R3 1.25u", &["Caps Lock", "JIS Caps"]),
    ("R3 1.75u", &["Caps Lock", "JIS Caps", "Ctrl", "Control"]),
    ("R3 1.75u stepped", &["Caps Lock", "Ctrl"]),
    ("R3 2.25u", &["Enter", "Return"]),
    ("R3 1.5x2u iso", &["Enter", "Return"]),
    ("R2 2.25x2u big-enter", &["Enter"]),
    (
        "R4 1u",
        &[
            "Z", "X", "C", "V", "B", "N", "M", ",", ".", "/", "ISO \\", "JIS \\", "Shift",
        ],
    ),
    (
        "R4 1u",
        &[
            "M µ", "Z Ż", "X Ź", "C Ć", "N Ń", "Í", "Þ", "< >", "< > |", "< > \\", ", ;", ". :",
            "- _", ", ?", "; .", ": /", "! §", "= + ~", "] [", "- =",
        ],
    ),
    ("R4 1.25u", &["Shift"]),
    ("R4 1.75u", &["Shift"]),
    ("R4 2.25u", &["Shift"]),
    ("R4 2.75u", &["Shift"]),
    ("R4 1u", MODIFIERS),
    ("R4 1.25u", MODIFIERS),
    ("R4 1.5u", MODIFIERS),
    ("R4 6.25u convex", &["Space", "Blank"]),
    ("R4 1u", &["Up", "Down", "Left", "Right"]),
    ("R1 1u", &["Num Lock", "Num /", "Num *", "Num -", "Num ="]),
    ("R2 1u", &["Num 7", "Num 8", "Num 9", "Num +"]),
    ("R3 1u", &["Num 4", "Num 5", "Num 6", "Num ,"]),
    ("R3 1u nub", &["Num 5"]),
    ("R3 1x2u", &["Num +"]),
    (
        "R4 1u",
        &[
            "Num 1",
            "Num 2",
            "Num 3",
            "Num 0",
            "Num 00",
            "Num .",
            "Num Enter",
        ],
    ),
    ("R4 2u", &["Num 0"]),
    ("R4 1x2u", &["Num Enter"]),
];
const MODIFIERS: &[&str] = &[
    "Ctrl", "Control", "Super", "Win", "Alt", "AltGr", "Option", "Command", "Menu", "App", "Fn",
    "System", "Code", "Lower", "Raise", "Muhenkan", "Henkan", "Kana", "Eisu", "Kana Mac",
];
/// The words of Japanese keys on the two Enters that are an L, where all of them have room.
const ON_ENTERS: &[(&str, &[&str])] = &[
    ("R3 1.5x2u iso", JAPANESE),
    ("R2 2.25x2u big-enter", JAPANESE),
];
const JAPANESE: &[&str] = &[
    "Muhenkan", "Henkan", "Kana", "Eisu", "Kana Mac", "JIS Caps", "Zenkaku", "F1", "F12", "F24",
];
/// The same on caps that few have them on, but where they have room on SA caps.
const SA_KEYS: &[(&str, &[&str])] = &[
    (
        "R3 1u releg",
        &[
            "Esc", "F12", "1", "8", "0", "Q", "W", "M", "Q @", "Å", "[", ";", ",", ".", "/", "'",
            "- _", ", ;", ". :", "< > |", "JIS ;", "JIS :", "Shift", "Ctrl", "Up", "Zenkaku",
            "JIS Caps",
        ],
    ),
    ("R3 1u releg", MODIFIERS),
    ("R3 1.5x2u iso", MODIFIERS),
    ("R3 1.5x2u iso", &["A", "1"]),
    ("R2 2.25x2u big-enter", MODIFIERS),
    ("R2 2.25x2u big-enter", &["A", "1"]),
];
/// The keys that only sets with Hangul have.
const KOREAN_KEYS: &[(&str, &[&str])] = &[
    ("R4 1u", &["Han/Yeong", "Hanja"]),
    ("R4 1.25u", &["Han/Yeong", "Hanja"]),
    ("R3 1.5x2u iso", &["Han/Yeong", "Hanja"]),
    ("R2 2.25x2u big-enter", &["Han/Yeong", "Hanja"]),
];

fn options(json: &Value) -> LegendOptions {
    serde_json::from_value(json.clone()).unwrap()
}

fn set(json: &Value, context: &LegendContext) -> LegendSet {
    set_of(ProfileId::Cherry, json, context)
}

fn set_of(profile: ProfileId, json: &Value, context: &LegendContext) -> LegendSet {
    standard(&options(json), profile, context, "kit.json").unwrap()
}

fn cap(cap: &str) -> CapSpec {
    cap_of(ProfileId::Cherry, cap)
}

fn cap_of(profile: ProfileId, cap: &str) -> CapSpec {
    format!("{profile} {cap}").parse().unwrap()
}

/// The golden values of a profile's legends: the set, the legend, the cap, the ink, and the box round
/// that from the top's back left corner.
fn golden(profile: ProfileId) -> &'static str {
    match profile {
        ProfileId::Cherry => include_str!("golden/legends_standard.tsv"),
        ProfileId::Sa => include_str!("golden/legends_standard_sa.tsv"),
    }
}

/// The ink of a legend on a cap, as boxes on its printed top.
fn inks(
    set: &LegendSet,
    id: &str,
    on: &CapSpec,
    context: &LegendContext,
) -> Vec<(InkChannel, Rect)> {
    let art = set[id]
        .for_cap(on)
        .draw(on.top_rect().size(), context)
        .unwrap();
    let ink = |&ink| art.bounds(ink).map(|bounds| (ink, bounds));
    InkChannel::ALL.iter().filter_map(ink).collect()
}

#[test]
fn ink_is_where_it_should_be() {
    const TOLERANCE: f64 = 0.01;
    let context = LegendContext::default();
    let sets = ProfileId::ALL
        .iter()
        .flat_map(|profile| sets().map(|(name, json)| (*profile, name, json)));
    for (profile, name, json) in sets {
        let set = set_of(profile, &json, &context);
        let rows = golden(profile).lines();
        let rows: Vec<Vec<&str>> = rows
            .map(|row| row.split('\t').collect::<Vec<_>>())
            .filter(|fields| fields[0] == name)
            .collect();
        assert!(!rows.is_empty(), "no golden values for {profile} {name}");
        for fields in rows {
            let inks = inks(&set, fields[1], &cap_of(profile, fields[2]), &context);
            let ink = inks.iter().find(|(ink, _)| ink.as_str() == fields[3]);
            let (_, ink) = ink.unwrap_or_else(|| panic!("{fields:?} is not printed"));
            let edges = [ink.x0, ink.y0, ink.x1, ink.y1];
            for (edge, golden) in edges.iter().zip(&fields[4..]) {
                let off = edge - golden.parse::<f64>().unwrap();
                assert!(off.abs() < TOLERANCE, "{fields:?}: {ink:?}");
            }
        }
    }
}

/// The corners of a printed top that is not a rectangle, from its back left (mm).
fn corners(cap: &CapSpec) -> Option<BezPath> {
    let resolved = cap.resolve();
    let Solid::Poly(poly) = resolved.printed() else {
        return None;
    };
    let top = resolved.top_rect;
    let points = poly
        .top
        .map(|corner| Point::new(corner.at.x - top.x0, top.y1 - corner.at.y));
    let mut path = BezPath::new();
    path.move_to(points[0]);
    points[1..].iter().for_each(|&point| path.line_to(point));
    path.close_path();
    Some(path)
}

/// Which pixels of a printed top a legend inks.
fn mask(art: &LegendArt, top: Size) -> Vec<bool> {
    const FINE: f64 = 20.0;
    let side = |length: f64| (length * FINE).ceil() as u32;
    let mut pixels = tiny_skia::Pixmap::new(side(top.width), side(top.height)).unwrap();
    let white = "#ffffff".parse().unwrap();
    let ink: String = InkChannel::ALL
        .iter()
        .map(|&ink| art.svg(ink, white))
        .collect();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}">{ink}</svg>"#,
        top.width, top.height
    );
    let (options, resolvers) = (usvg::Options::default(), usvg::Resolvers::default());
    let tree = usvg::Tree::from_str(&svg, &options, &resolvers).unwrap();
    let to_pixels = tiny_skia::Transform::from_scale(FINE as f32, FINE as f32);
    resvg::render(&tree, to_pixels, &mut pixels.as_mut());
    pixels
        .pixels()
        .iter()
        .map(|pixel| pixel.alpha() > 127)
        .collect()
}

/// Two items of a form with ink at the same place.
fn overlap(form: &Form, top: Size, context: &LegendContext) -> Option<(usize, usize)> {
    let draw = |item: &Item| {
        let alone = Form {
            items: vec![item.clone()],
            ..form.clone()
        };
        let art = alone.draw(top, context).unwrap();
        (art.bounds(item.ink).unwrap(), art)
    };
    let items: Vec<_> = form.items.iter().map(draw).collect();
    let pairs = (0..items.len()).flat_map(|i| (0..i).map(move |j| (j, i)));
    pairs.into_iter().find(|&(i, j)| {
        let ((a, first), (b, second)) = (&items[i], &items[j]);
        let shared = |(a, b): (bool, bool)| a && b;
        a.overlaps(*b)
            && mask(first, top)
                .into_iter()
                .zip(mask(second, top))
                .any(shared)
    })
}

/// Every key of every layout in every set: it is there, nothing it prints is missing, its ink is
/// on the printed top, and no part of it is on another.
#[test]
fn every_set_prints_every_key() {
    /// The least there is between ink and the edge of the top (mm).
    const MARGIN: f64 = 0.15;
    let context = LegendContext::default();
    let sets = ProfileId::ALL
        .iter()
        .flat_map(|profile| sets().map(|(name, json)| (*profile, name, json)));
    for (profile, name, json) in sets {
        let set = set_of(profile, &json, &context);
        for (id, legend) in &set {
            assert_eq!(legend.problems(&context), [], "{profile} {name}: {id}");
        }
        let hangul = name.starts_with("hangul");
        let korean = if hangul { KOREAN_KEYS } else { &[] };
        let own = if profile == ProfileId::Sa {
            SA_KEYS
        } else {
            &[]
        };
        // As an icon, JIS Caps is where that of Caps Lock is.
        let is_icon = json["mods"] == "icon";
        let on_enters = ON_ENTERS.iter().filter(|_| !is_icon);
        let keys = KEYS.iter().chain(korean).chain(on_enters).chain(own);
        for (cap_name, id) in keys.flat_map(|(cap, ids)| ids.iter().map(move |id| (*cap, *id))) {
            let on = cap_of(profile, cap_name);
            let place = format!("{profile} {name}: {id} on {cap_name}");
            assert!(set.contains_key(id), "{place}");
            let top = on.top_rect().size();
            let inks = inks(&set, id, &on, &context);
            assert_eq!(inks.is_empty(), ["Space", "Blank"].contains(&id), "{place}");
            // The corners of SA caps are rounder.
            let margin = if profile == ProfileId::Sa && !cap_name.ends_with("releg") {
                0.3
            } else {
                MARGIN
            };
            let edge = top.to_rect().inset(-margin);
            let outline = corners(&on);
            for (_, ink) in inks {
                assert!(edge.contains_rect(ink), "{place}: {ink:?} on {top:?}");
                let mut corners = ink.path_segments(0.1).map(|side| side.start());
                let on_top = |point| outline.as_ref().is_none_or(|top| top.contains(point));
                assert!(corners.all(on_top), "{place}: {ink:?} is off the corner");
            }
            let form = set[id].for_cap(&on);
            assert_eq!(overlap(form, top, &context), None, "{place}: items overlap");
        }
    }
}

/// Where a kit's legend is not at the golden values' place, it is where its neighbours are.
#[test]
fn words_line_up() {
    let context = LegendContext::default();
    let left = |set: &LegendSet, id: &str, on: &str| inks(set, id, &cap(on), &context)[0].1.x0;
    let both = set(&json!({ "mods": "both" }), &context);
    for id in ["Caps Lock", "JIS Caps", "Menu"] {
        assert!((left(&both, id, "R3 1.25u") - 1.5).abs() < 0.01, "{id}");
    }
    // The Japanese words are centred on one line, also those that are smaller to fit.
    let text = set(&json!({}), &context);
    let middle = |id: &str, on: &str| {
        let [(_, ink)] = inks(&text, id, &cap(on), &context)[..] else {
            panic!("{id} prints one ink");
        };
        ink.center() - cap(on).top_rect().size().to_rect().center()
    };
    for on in ["R4 1u", "R4 1.25u"] {
        for id in ["Henkan", "Muhenkan", "Eisu", "Kana Mac", "Kana"] {
            assert!(middle(id, on).x.abs() < 0.01, "{id} on {on}");
            assert!(
                (middle(id, on).y - middle("Henkan", on).y).abs() < 0.25,
                "{id} on {on}"
            );
        }
    }
    // A digit is as high on a wide cap as on a narrow one, in kanji too.
    let kanji = set(
        &json!({ "script": "katakana", "script_only": true }),
        &context,
    );
    for set in [&text, &kanji] {
        let top = |on| inks(set, "Num 0", &cap(on), &context)[0].1.y0;
        assert!((top("R4 1u") - top("R4 2u")).abs() < 0.01);
    }
}

/// What is wrong with them as `path code`.
fn wrong(json: &Value) -> Vec<String> {
    let result = standard(
        &options(json),
        ProfileId::Cherry,
        &LegendContext::default(),
        "kit.json",
    );
    let problems = result.err().unwrap_or_default().into_iter();
    problems
        .map(|problem| {
            assert_eq!(problem.file, "kit.json");
            format!("{} {}", problem.path, problem.code)
        })
        .collect()
}

#[test]
fn options_that_do_not_go_together_are_all_reported() {
    assert_eq!(
        wrong(&json!({ "icons": ["Return", "Shift"], "both": ["Tab"] })),
        [""; 0]
    );
    assert_eq!(
        wrong(&json!({
            "icons": ["Shift", "Q"],
            "both": ["Shift", "Shfit"],
            "small_kana": true,
            "script_only": true,
        })),
        [
            "legends.icons[1] no-icon-form",
            "legends.both[1] no-icon-form",
            "legends conflicting-forms",
            "legends.small_kana small-kana-without-kana",
            "legends.script_only script-only-without-script",
        ]
    );
    // An alias names the same key.
    assert_eq!(
        wrong(&json!({ "icons": ["Enter"], "both": ["Return"] })),
        ["legends conflicting-forms"]
    );
    assert_eq!(
        wrong(&json!({ "script": "cyrillic", "small_kana": true })),
        ["legends.small_kana small-kana-without-kana"]
    );
}

/// The words and the icons a legend prints on a cap.
fn printed(set: &LegendSet, id: &str, on: &str) -> Vec<String> {
    let items = &set[id].for_cap(&cap(on)).items;
    let printed = items.iter().map(|item| match &item.content {
        Content::Text(text) => text.text.clone(),
        Content::Icon(IconItem {
            icon: IconName::Builtin(icon),
            ..
        }) => format!("({icon})"),
        other => panic!("{id} prints {other:?}"),
    });
    printed.collect()
}

#[test]
fn a_key_s_form_comes_before_that_of_all_modifiers() {
    let context = LegendContext::default();
    let kit = set(
        &json!({ "mods": "icon", "icons": ["Tab"], "both": ["Control", "Caps Lock"] }),
        &context,
    );
    assert_eq!(printed(&kit, "Shift", "R4 2.25u"), ["(shift)"]);
    assert_eq!(printed(&kit, "Ctrl", "R4 1.25u"), ["(ctrl)", "Ctrl"]);
    assert_eq!(printed(&kit, "Control", "R4 1.5u"), ["(ctrl)", "Control"]);
    assert_eq!(
        printed(&kit, "Caps Lock", "R3 1.75u"),
        ["(caps)", "Caps\nLock"]
    );
    // Japanese boards' Caps Lock follows the other.
    assert_eq!(kit["JIS Caps"], kit["Caps Lock"]);
    assert_eq!(printed(&kit, "Esc", "R1 1u"), ["Esc"]);
    // Where there is no room for the icon and the word, the word.
    assert_eq!(printed(&kit, "Ctrl", "R4 1u"), ["Ctrl"]);
}

#[test]
fn a_key_names_a_legend_or_any_text() {
    let context = LegendContext::default();
    let set = set(&json!({ "script": "hiragana" }), &context);
    let found = |id: &str| find(&set, id, ProfileId::Cherry, &context);
    assert!(matches!(found("A"), Ok(Cow::Borrowed(legend)) if *legend == set["A"]));
    // Text that is a legend's name is that legend; other text prints as it is.
    assert!(matches!(found("text:A"), Ok(Cow::Borrowed(legend)) if *legend == set["A"]));
    let literal = |id: &str| found(id).unwrap().into_owned();
    let on = cap("R4 1u");
    let ink = |id: &str| {
        let art = literal(id)
            .for_cap(&on)
            .draw(on.top_rect().size(), &context)
            .unwrap();
        art.bounds(InkChannel::Legend).unwrap()
    };
    // A letter is as tall as the set's, words as tall as a modifier's and on its line.
    let latin = |id: &str| {
        let form = Form {
            items: set[id].for_cap(&on).items[..1].to_vec(),
            ..Form::default()
        };
        form.draw(on.top_rect().size(), &context)
            .unwrap()
            .bounds(InkChannel::Legend)
            .unwrap()
    };
    assert!((ink("text:Þ").height() - latin("H").height()).abs() < 0.01);
    let menu = inks(&set, "Menu", &on, &context)[0].1;
    let macro_key = ink("text:Mn");
    assert!((macro_key.y0 - menu.y0).abs() < 0.01 && (macro_key.x0 - menu.x0).abs() < 0.01);

    for unknown in [
        "Shfit",
        "text:",
        "text: ",
        "",
        "key:",
        "key: ",
        "key:a b c d",
        "key:ab c",
    ] {
        let error = found(unknown).unwrap_err();
        assert_eq!(error.code(), "unknown-legend", "{unknown}");
    }
}

#[test]
fn dynamic_key_legends_render_on_cherry_and_sa() {
    let context = LegendContext::default();
    for profile in ProfileId::ALL {
        let set = set_of(*profile, &json!({}), &context);
        // Existing standard keys resolve via key: as well.
        assert!(matches!(
            find(&set, "key:7 / {", *profile, &context),
            Ok(Cow::Borrowed(legend)) if *legend == set["7 / {"]
        ));
        // Arbitrary custom stacked, AltGr, and number/punctuation hinted keys typeset cleanly.
        for id in [
            "key:ă Ă",
            "key:š 3 ~",
            "key:C €",
            "key:num:^ °",
            "key:punct:ö ä {",
            "key:num:²",
        ] {
            let legend = find(&set, id, *profile, &context)
                .unwrap_or_else(|e| panic!("{profile} {id}: {e}"))
                .into_owned();
            assert_eq!(legend.problems(&context), [], "{profile} {id}");
            let on = cap_of(*profile, "R1 1u");
            let form = legend.for_cap(&on);
            let top = on.top_rect().size();
            let art = form.draw(top, &context).unwrap();
            let bounds = art.bounds(InkChannel::Legend).expect("has ink");
            assert!(
                top.to_rect().contains_rect(bounds),
                "{profile} {id}: {bounds:?} outside {top:?}"
            );
            assert_eq!(
                overlap(form, top, &context),
                None,
                "{profile} {id}: overlap"
            );
        }
    }
}

#[test]
fn dynamic_single_letter_uses_letter_size_unless_hinted() {
    assert_eq!(parse_key_spec("Ă"), Some(KeySpec::Letter('Ă')));
    assert!(matches!(
        parse_key_spec("punct:Ă"),
        Some(KeySpec::Key {
            shifted: None,
            character: 'Ă',
            altgr: None,
            ..
        })
    ));

    let context = LegendContext::default();
    for profile in ProfileId::ALL {
        let set = set_of(*profile, &json!({}), &context);
        let on = cap_of(*profile, "R3 1u");
        let top = on.top_rect().size();
        let draw_bounds = |id: &str| {
            let legend = find(&set, id, *profile, &context).unwrap().into_owned();
            assert_eq!(legend.problems(&context), [], "{profile} {id}");
            legend
                .for_cap(&on)
                .draw(top, &context)
                .unwrap()
                .bounds(InkChannel::Legend)
                .unwrap()
        };
        let std_a_umlaut = draw_bounds("Ä");
        let dyn_a_breve = draw_bounds("key:Ă");
        let hinted_punct = draw_bounds("key:punct:Ă");
        // `key:Ă` renders at full LETTER size matching `Ä` (same baseline/size family, not shrunk).
        assert!(
            (dyn_a_breve.height() - std_a_umlaut.height()).abs() < 0.35,
            "{profile}: key:Ă {dyn_a_breve:?} vs Ä {std_a_umlaut:?}"
        );
        // `key:punct:Ă` uses punctuation sizing/drop, noticeably smaller than full LETTER `key:Ă`.
        assert!(
            hinted_punct.height() < dyn_a_breve.height() - 0.8,
            "{profile}: key:punct:Ă {hinted_punct:?} should be smaller than key:Ă {dyn_a_breve:?}"
        );
        if *profile == ProfileId::Cherry {
            // Cherry `key:Ă` sits at the top-left letter position, not dropped to the lower punct row.
            assert!(
                (dyn_a_breve.y0 - std_a_umlaut.y0).abs() < 0.35,
                "Cherry key:Ă {dyn_a_breve:?} vs Ä {std_a_umlaut:?}"
            );
            assert!(
                hinted_punct.y0 > dyn_a_breve.y0 + 4.0,
                "Cherry key:punct:Ă {hinted_punct:?} should sit in lower punctuation slot"
            );
        }
    }
}

#[test]
fn dynamic_key_edge_clamping_on_cherry_and_sa() {
    let context = LegendContext::default();

    // Cherry: tall accented shifted characters stay clear of the back edge and don't overlap lower.
    // `ĺ` (U+013A) and `ĥ` (U+0125) sit above `LETTER_TOP_MARGIN` unclamped, genuinely exercising
    // the top-edge clamp in `stack()` across both punctuation and number rows.
    let cherry_set = set_of(ProfileId::Cherry, &json!({}), &context);
    let cherry_r1 = cap_of(ProfileId::Cherry, "R1 1u");
    let cherry_top = cherry_r1.top_rect().size();
    let cherry_edge = cherry_top.to_rect().inset(-0.15);
    for id in [
        "key:g Ő",
        "key:num:; Ő",
        "key:g ĺ",
        "key:num:; ĺ",
        "key:g ĥ",
        "key:punct:Ä ĺ",
    ] {
        let legend = find(&cherry_set, id, ProfileId::Cherry, &context)
            .unwrap()
            .into_owned();
        assert_eq!(legend.problems(&context), [], "cherry {id}");
        let form = legend.for_cap(&cherry_r1);
        let bounds = form
            .draw(cherry_top, &context)
            .unwrap()
            .bounds(InkChannel::Legend)
            .unwrap();
        assert!(
            cherry_edge.contains_rect(bounds),
            "cherry {id}: {bounds:?} outside {cherry_edge:?}"
        );
        assert_eq!(
            overlap(form, cherry_top, &context),
            None,
            "cherry {id}: items overlap"
        );
    }
    // Verify `ĺ` shifted legends actually triggered top-edge clamping on both punct and digit rows.
    for id in ["key:g ĺ", "key:num:; ĺ", "key:punct:Ä ĺ"] {
        let legend = find(&cherry_set, id, ProfileId::Cherry, &context)
            .unwrap()
            .into_owned();
        let form = legend.for_cap(&cherry_r1);
        assert!(
            form.items.len() == 2 && form.items[0].offset.y > 0.0,
            "cherry {id} should clamp shifted item downward: {:?}",
            form.items
        );
        let bounds = form
            .draw(cherry_top, &context)
            .unwrap()
            .bounds(InkChannel::Legend)
            .unwrap();
        assert!(
            bounds.y0 >= 0.145,
            "cherry {id} top {:?} should be clamped near LETTER_TOP_MARGIN",
            bounds.y0
        );
    }

    // SA: R1 clamps descenders on both 2-char and 3-char AltGr keys, does not overestimate tall
    // glyphs like `|`, and leaves R3 punctuation keys unclamped.
    let sa_set = set_of(ProfileId::Sa, &json!({}), &context);
    for (id, cap_name) in [
        ("key:num:| °", "R1 1u"),
        ("key:num:; ° ~", "R1 1u"),
        ("key:punct:; °", "R3 1u"),
    ] {
        let legend = find(&sa_set, id, ProfileId::Sa, &context)
            .unwrap()
            .into_owned();
        assert_eq!(legend.problems(&context), [], "sa {id} on {cap_name}");
        let on = cap_of(ProfileId::Sa, cap_name);
        let top = on.top_rect().size();
        let edge = top.to_rect().inset(-0.3);
        let form = legend.for_cap(&on);
        let bounds = form
            .draw(top, &context)
            .unwrap()
            .bounds(InkChannel::Legend)
            .unwrap();
        assert!(
            edge.contains_rect(bounds),
            "sa {id} on {cap_name}: {bounds:?} outside {edge:?}"
        );
        assert_eq!(
            overlap(form, top, &context),
            None,
            "sa {id} on {cap_name}: items overlap"
        );
    }
    // `key:punct:; °` on SA R3 matches standard `;` bottom (not shifted upward by the R1 clamp).
    let sa_r3 = cap_of(ProfileId::Sa, "R3 1u");
    let std_semi = inks(&sa_set, ";", &sa_r3, &context)[0].1;
    let punct_semi = find(&sa_set, "key:punct:; °", ProfileId::Sa, &context)
        .unwrap()
        .into_owned()
        .for_cap(&sa_r3)
        .draw(sa_r3.top_rect().size(), &context)
        .unwrap()
        .bounds(InkChannel::Legend)
        .unwrap();
    assert!(
        (punct_semi.y1 - std_semi.y1).abs() < 0.01,
        "sa R3 key:punct:; ° bottom {punct_semi:?} should match standard ; {std_semi:?}"
    );
}

#[test]
fn the_names_are_those_of_every_set() {
    let context = LegendContext::default();
    let listed: Vec<String> = names().into_iter().map(|legend| legend.name).collect();
    let listed_once: BTreeSet<&str> = listed.iter().map(String::as_str).collect();
    assert_eq!(listed.len(), listed_once.len());
    let sets = sets().map(|(_, json)| set(&json, &context));
    let ids: BTreeSet<&str> = sets
        .iter()
        .flat_map(|set| set.keys().map(String::as_str))
        .collect();
    assert_eq!(listed_once, ids);
    assert!(has_icon("Shift") && has_icon("Return") && !has_icon("Esc"));
}

/// On spherical caps, a legend is in the middle, whatever is on the cap and however wide that is.
#[test]
fn legends_of_spherical_caps_are_in_the_middle() {
    let context = LegendContext::default();
    let sa = |json: &Value| set_of(ProfileId::Sa, json, &context);
    let ink = |set: &LegendSet, id: &str, on: &str| {
        let on = cap_of(ProfileId::Sa, on);
        let inks = inks(set, id, &on, &context);
        let whole = inks.iter().map(|(_, ink)| *ink).reduce(|a, b| a.union(b));
        let middle = on.top_rect().size().to_rect().center();
        (whole.unwrap(), whole.unwrap().center() - middle)
    };
    let text = sa(&json!({}));
    for (id, on, height) in [
        ("H", "R3 1u", 5.9),
        ("H", "R3 2u", 5.9),
        ("Num 7", "R2 1u", 5.9),
        ("Shift", "R4 2.25u", 2.62),
        ("Shift", "R4 2.75u", 2.62),
        ("Tab", "R2 1.5u", 2.62),
        ("F1", "R1 1u", 2.62),
        ("7", "R1 1u", 9.3),
        ("Num Lock", "R1 1u", 6.02),
    ] {
        let (ink, off) = ink(&text, id, on);
        assert!(off.hypot() < 0.15, "{id} on {on}: off by {off:?}");
        assert!(
            (ink.height() - height).abs() < 0.15,
            "{id} on {on}: {ink:?}"
        );
    }
    // An Enter of two rows has it where both rows are.
    let shift = |on: &str| ink(&text, "Enter", on).1.x;
    assert!((shift("R3 1.5x2u iso") - 2.38).abs() < 0.01);
    assert!((shift("R2 2.25x2u big-enter") - 7.14).abs() < 0.01);
    // With a script, the letter is at the back left, and the script's at the front right.
    let beside = sa(&json!({ "script": "cyrillic" }));
    let on = cap_of(ProfileId::Sa, "R2 1u");
    let [(InkChannel::Legend, latin), (InkChannel::Sub, sub)] =
        inks(&beside, "Q", &on, &context)[..]
    else {
        panic!("a letter and one of the script");
    };
    assert!(latin.x1 < sub.x1 && latin.y1 < sub.y1);
    let alone = sa(&json!({ "script": "cyrillic", "script_only": true }));
    let (alone, off) = ink(&alone, "W", "R2 1u");
    assert!(off.x.abs() < 0.01 && alone.height() > 5.8, "{alone:?}");
}

#[test]
fn words_of_spherical_caps_are_in_capitals() {
    let context = LegendContext::default();
    let set = set_of(ProfileId::Sa, &json!({}), &context);
    let printed = |id: &str, on: &str| {
        let items = &set[id].for_cap(&cap_of(ProfileId::Sa, on)).items;
        let Content::Text(text) = &items[0].content else {
            panic!("{id} prints a word");
        };
        text.text.clone()
    };
    for (id, on, word) in [
        ("Shift", "R4 2.25u", "SHIFT"),
        ("Caps Lock", "R3 1.75u", "CAPS LOCK"),
        ("Caps Lock", "R3 1.75u stepped", "CAPS\nLOCK"),
        ("Caps Lock", "R3 1.25u", "CAPS\nLOCK"),
        ("Backspace", "R1 2u", "BACKSPACE"),
        ("Backspace", "R1 1.5u", "BACK\nSPACE"),
        ("Ctrl", "R3 1.25u", "CTRL"),
        ("Control", "R3 1.5u", "CONTROL"),
        ("PgUp", "R1 1u", "PGUP"),
        ("Page Down", "R2 1u", "PGDN"),
        ("Return", "R3 2.25u", "ENTER"),
    ] {
        assert_eq!(printed(id, on), word, "{id} on {on}");
    }
}
