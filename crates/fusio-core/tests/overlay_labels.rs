//! Row and size labels: what they say, and that they never touch a legend.

mod kitsheet_project;

use std::fs;
use std::path::Path;

use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::preview::kitsheet::KitSheets;
use fusio_core::preview::overlay::{self, LegendInk};
use fusio_core::profile::ProfileId;
use fusio_core::schema::{self, KitCamera, Manifest};
use kitsheet_project::{build, template};
use resvg::usvg::roxmltree::{Document, Node};
use serde_json::{Value, json};
use tempfile::TempDir;

const SIZE: [u32; 2] = [2000, 1500];

/// A camera's overlay.
fn svg(project: &Path, sheets: &KitSheets, camera: &KitCamera) -> String {
    let ink = LegendInk::read(&project.join("build/legends.png")).unwrap();
    overlay::svg(sheets.manifest(), camera, &ink).unwrap()
}

fn camera<'a>(sheets: &'a KitSheets, name: &str) -> &'a KitCamera {
    sheets.cameras(&[name.to_owned()]).unwrap()[0]
}

/// A project with these kits, each at its place.
fn keyset(kits: &[(&str, [f64; 2], Value)]) -> TempDir {
    let entries: Vec<_> = kits
        .iter()
        .map(|(id, at, _)| json!({"kit": id, "at": at}))
        .collect();
    let keyset = json!({
        "schema_version": 1,
        "name": "Test",
        "palette": {"Chalk": "#EEEEEE", "Slate": "#333A40", "Rust": "#B5522E", "Fog": "#9AA0A8"},
        "styles": {
            "alpha": {"cap": "Chalk", "legend": "Slate", "sub": "Rust"},
            "mod": {"cap": "Slate", "legend": "Chalk"},
            "fog": {"cap": "Fog", "legend": "Slate"},
        },
        "kits": entries,
        "backdrop": "Chalk",
        "size": SIZE,
    });
    let mut files = vec![("keyset.json".to_owned(), keyset.to_string())];
    files.extend(kits.iter().map(|(id, _, kit)| {
        let mut kit = kit.clone();
        kit["schema_version"] = json!(1);
        kit["name"] = json!(id);
        (format!("kits/{id}.json"), kit.to_string())
    }));
    build(&files)
}

/// A key in the style `mod`, with some fields more.
fn key(x: f64, y: f64, row: &str, legend: &str, more: Value) -> Value {
    let mut key = json!({"x": x, "y": y, "row": row, "style": "mod", "legend": legend});
    let Value::Object(more) = more else {
        panic!("fields")
    };
    key.as_object_mut().unwrap().extend(more);
    key
}

/// Every special shape and every reason for a label that is not in the usual corner.
fn specials() -> Value {
    let iso = json!({"w": 1.5, "h": 2, "shape": "iso"});
    let big = json!({"w": 2.25, "h": 2, "shape": "big-enter", "style": "fog"});
    let pour = |w: f64| json!({"w": w, "art": "fusio/pour"});
    json!({"keys": [
        key(0.0, 0.0, "R3", "Caps Lock", json!({"w": 1.75, "shape": "stepped"})),
        key(2.0, 0.0, "R3", "Caps Lock", json!({"w": 1.75, "window": true})),
        key(4.0, 0.0, "R3", "Enter", iso),
        key(5.75, 0.0, "R2", "Enter", big),
        key(8.25, 0.0, "R1", "Esc", pour(1.0)),
        key(9.25, 0.0, "R3", "Esc", pour(1.0)),
        key(10.25, 0.0, "R3", "A", json!({"homing": "scoop"})),
        key(11.25, 0.0, "R4", "A", json!({"homing": "scoop"})),
        key(0.0, 1.0, "R4", "Shift", json!({"w": 1.25})),
        key(8.25, 1.0, "R4", "Shift", pour(2.0)),
        key(10.5, 1.0, "R3", "5", json!({"homing": "bar"})),
        key(12.5, 1.0, "R4", "Alt", json!({"w": 1.5, "rotation_deg": 20})),
        key(0.0, 2.25, "R4", "Num 0", json!({"w": 2, "h": 2})),
        key(2.25, 2.25, "R4", "End", json!({"shape": "releg"})),
        key(3.5, 2.25, "R4", "Space", json!({"w": 3})),
        key(6.75, 2.25, "R4", "text:Word", json!({"w": 1.125})),
        key(8.0, 2.25, "R4", "Num Enter", json!({"h": 2, "window": true})),
    ]})
}

/// The letters of a kit in Latin and kana, and two wide keys that print in all four corners.
fn kana() -> Value {
    let rows = [
        (0.0, "R1", "`1234567890-="),
        (0.5, "R2", "QWERTYUIOP[]"),
        (0.75, "R3", "ASDFGHJKL;'"),
        (1.25, "R4", "ZXCVBNM,./"),
    ];
    let mut keys = Vec::new();
    for (line, (x, row, legends)) in rows.into_iter().enumerate() {
        keys.extend(legends.chars().enumerate().map(|(column, legend)| {
            let (x, y) = (x + column as f64, line as f64);
            key(x, y, row, &legend.to_string(), json!({"style": "alpha"}))
        }));
    }
    for (legend, x) in [("\\", 14.0), ("3", 16.0), ("E", 18.0)] {
        let wide = json!({"style": "alpha", "w": 1.5});
        keys.push(key(x, 0.0, "R1", legend, wide));
    }
    json!({"legends": {"script": "hiragana", "small_kana": true}, "keys": keys})
}

/// Go through every inked pixel of the atlas on every cap in the picture, and check that no label
/// is there.
fn assert_clear_of_ink(project: &Path, sheets: &KitSheets, camera: &KitCamera) {
    let manifest = sheets.manifest();
    let picture = overlay::rasterise(&svg(project, sheets, camera), "", camera.size_px).unwrap();
    let is_label = |x: f64, y: f64| {
        let pixel = picture.pixel(x as u32, y as u32);
        pixel.is_some_and(|pixel| pixel.alpha() > 0)
    };
    assert!(picture.pixels().iter().any(|pixel| pixel.alpha() > 0));

    let decoder = png::Decoder::new(std::io::Cursor::new(
        fs::read(project.join("build/legends.png")).unwrap(),
    ));
    let mut reader = decoder.read_info().unwrap();
    let mut atlas = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut atlas).unwrap();
    let [width, height] = manifest.atlas.size_px.map(f64::from);
    let scale = f64::from(camera.size_px[0]) / (camera.hi_mm[0] - camera.lo_mm[0]);

    let caps = manifest.kit_sheet.iter().flat_map(|sheet| &sheet.caps);
    let mut inked = 0;
    for cap in caps.filter(|cap| camera.kits.contains(cap.kit.as_ref().unwrap())) {
        let Some(uv) = cap.legend_uv else { continue };
        let [left, front, right, back] = manifest.meshes.get(&cap.mesh).unwrap().top_rect_mm;
        let [u0, v0, u1, v1] = uv.atlas;
        let columns = (u0 * width).round() as usize..(u1 * width).round() as usize;
        for y in ((1.0 - v1) * height).round() as usize..((1.0 - v0) * height).round() as usize {
            for x in columns.clone() {
                let pixel = (y * width as usize + x) * 3;
                if atlas[pixel..pixel + 3] == [0; 3] {
                    continue;
                }
                inked += 1;
                let u = ((x as f64 + 0.5) / width - u0) / (u1 - u0);
                let v = (1.0 - (y as f64 + 0.5) / height - v0) / (v1 - v0);
                let u = uv.cap[0] + u * (uv.cap[2] - uv.cap[0]);
                let v = uv.cap[1] + v * (uv.cap[3] - uv.cap[1]);
                let point = [
                    left + u * (right - left),
                    front + v * (back - front),
                    0.0,
                    1.0,
                ];
                let on_sheet =
                    |row: usize| -> f64 { (0..4).map(|i| cap.matrix[row][i] * point[i]).sum() };
                let x = (on_sheet(0) - camera.lo_mm[0]) * scale;
                let y = (camera.hi_mm[1] - on_sheet(1)) * scale;
                assert!(!is_label(x, y), "{}: a label is on ink", cap.name);
            }
        }
    }
    assert!(inked > 10_000, "there is hardly any ink");
}

/// The texts of a group, and their elements.
fn texts<'a>(document: &'a Document, group: &str) -> Vec<(&'a str, Node<'a, 'a>)> {
    let mut groups = document.descendants();
    let group = groups.find(|node| node.attribute("id") == Some(group));
    let texts = group.unwrap().children().filter(Node::is_element);
    texts.map(|text| (text.text().unwrap(), text)).collect()
}

fn words(svg: &str, group: &str) -> Vec<String> {
    let document = Document::parse(svg).unwrap();
    let texts = texts(&document, group).into_iter();
    texts.map(|(text, _)| text.to_owned()).collect()
}

#[test]
fn no_label_touches_a_legend() {
    let mut projects = vec![template(ProjectTemplate::Tkl, SIZE)];
    projects.push(keyset(&[
        ("specials", [0.0, 0.0], specials()),
        ("kana", [0.0, 5.0], kana()),
    ]));
    for preset in KitPreset::ALL {
        let mut files = ProjectTemplate::Minimal
            .files("Test", ProfileId::default())
            .unwrap();
        files[1].1 = schema::write(&preset.kit()).unwrap();
        projects.push(build(&files));
    }
    for project in &projects {
        let sheets = KitSheets::open(project.path()).unwrap();
        for camera in sheets.cameras(&[]).unwrap() {
            assert_clear_of_ink(project.path(), &sheets, camera);
        }
    }
}

#[test]
fn every_line_has_its_row_and_every_wide_cap_its_size() {
    let project = template(ProjectTemplate::Tkl, SIZE);
    let sheets = KitSheets::open(project.path()).unwrap();
    let svg = |name| svg(project.path(), &sheets, camera(&sheets, name));

    let base = svg("Base");
    assert_eq!(
        words(&base, "rows"),
        ["R1", "R1", "R2", "R3", "R4", "R4", "R1", "R4", "R4", "R4"]
    );
    let sizes = [
        "2.00",
        "1.50",
        "1.50",
        "1.75",
        "2.25",
        "2.25",
        "2.75",
        "1.25",
        "1.25",
        "1.25",
        "6.25",
        "1.25",
        "1.25",
        "1.25",
        "1.25",
        "1.50 \u{b7} R2",
        "R2",
        "R2",
        "R2",
        "1.75 \u{b7} stepped \u{b7} R3",
        "1.75 \u{b7} R3",
        "R3",
        "R3",
        "R3",
        "R3",
        "2.00",
        "1.75",
        "1.50",
        "1.50",
        "7.00",
        "1.50",
        "1.50",
        "1.50",
        "1.50",
        "1.25",
        "1.50",
    ];
    assert_eq!(words(&base, "sizes"), sizes);

    // The 2u Plus lies on lines R2 and R3 and is R3, so the labels beside it tell its row.
    // The extra row below the main numpad has R4 1u Num 0 / Num 00 and R1 Num =.
    let numpad = svg("Numpad");
    assert_eq!(words(&numpad, "rows"), ["R1", "R2", "R3", "R4", "R4", "R4"]);
    assert_eq!(words(&numpad, "sizes"), ["2.00", "2.00", "2.00", "R1"]);

    // The numpad's first five lines go on from the base's, half a unit to its left.
    let overview = svg("Overview");
    assert_eq!(
        words(&overview, "rows"),
        [
            "R1", "R1", "R2", "R3", "R4", "R4", "R1", "R4", "R4", "R4", "R4"
        ]
    );
    assert_eq!(words(&overview, "sizes").len(), sizes.len() + 4);
}

#[test]
fn labels_are_where_the_camera_sees_their_caps() {
    let project = template(ProjectTemplate::Tkl, SIZE);
    let sheets = KitSheets::open(project.path()).unwrap();
    let camera = camera(&sheets, "Numpad");
    let svg = svg(project.path(), &sheets, camera);
    let document = Document::parse(&svg).unwrap();
    let root = document.root_element();
    assert_eq!(root.attribute("width"), Some("2000"));
    assert_eq!(root.attribute("height"), Some("1500"));
    assert_eq!(root.attribute("font-family"), Some("Jost"));

    let number = |node: Node, name| -> f64 { node.attribute(name).unwrap().parse().unwrap() };
    let unit = 19.05 * 2000.0 / (camera.hi_mm[0] - camera.lo_mm[0]);
    let left = -camera.lo_mm[0] / (camera.hi_mm[0] - camera.lo_mm[0]) * 2000.0 + 18.75 * unit;
    let top = camera.hi_mm[1] / (camera.hi_mm[1] - camera.lo_mm[1]) * 1500.0 + 1.25 * unit;
    for (line, (_, row)) in texts(&document, "rows").into_iter().enumerate() {
        assert!((number(row, "x") - (left - 0.4 * unit)).abs() < 0.02);
        // Its capitals, seven tenths of its size, are in the middle of the line.
        // The extra 1u Num 0 line sits 0.25u below the main numpad.
        let y_off = if line == 5 { 5.25 } else { line as f64 };
        let middle = number(row, "y") - 0.35 * number(row, "font-size");
        assert!((middle - (top + (y_off + 0.5) * unit)).abs() < 0.01 * unit);
    }
    // The 0, in the bottom left corner, has its size in the front right corner of its top.
    let zero = texts(&document, "sizes")[2].1;
    assert_eq!(zero.attribute("text-anchor"), Some("end"));
    let (x, y) = (number(zero, "x"), number(zero, "y"));
    assert!((left + 1.7 * unit..left + 1.8 * unit).contains(&x), "{x}");
    assert!((top + 4.7 * unit..top + 4.8 * unit).contains(&y), "{y}");
}

#[test]
fn a_label_says_what_does_not_show_from_above() {
    let project = keyset(&[("specials", [0.0, 0.0], specials())]);
    let sheets = KitSheets::open(project.path()).unwrap();
    let svg = svg(project.path(), &sheets, camera(&sheets, "specials"));
    // Of the first line, where most are R3, the R1 and R2 are told as they are not; of the second,
    // R4, the R3; and a turned cap is on no line.
    let expected = [
        "1.75 \u{b7} stepped",
        "1.75",
        "ISO",
        "big enter \u{b7} R2",
        "R1",
        "sculpted",
        "R4 \u{b7} sculpted",
        "1.25",
        "2.00",
        "R3",
        "1.50",
        "2.00 x 2.00",
        "3.00",
        "1.125",
        "2.00",
    ];
    assert_eq!(words(&svg, "sizes"), expected);
    assert_eq!(words(&svg, "rows"), ["R3", "R4", "R4"]);

    let document = Document::parse(&svg).unwrap();
    let turned = texts(&document, "sizes")[10].1.attribute("transform");
    assert!(turned.unwrap().starts_with("rotate(20.0000 "), "{turned:?}");
}

#[test]
fn a_kit_without_room_for_row_labels_has_them_on_its_caps() {
    let base = json!({"keys": [
        key(0.0, 0.0, "R1", "Esc", json!({})),
        key(0.0, 1.0, "R2", "Tab", json!({})),
    ]});
    let side = json!({"keys": [
        key(0.0, 0.0, "R1", "A", json!({})),
        key(0.0, 1.0, "R3", "B", json!({})),
        key(1.0, 1.0, "R3", "C", json!({"w": 1.5})),
    ]});
    let project = keyset(&[("base", [0.0, 0.0], base), ("side", [1.25, 0.0], side)]);
    let sheets = KitSheets::open(project.path()).unwrap();
    let both = svg(project.path(), &sheets, camera(&sheets, "Overview"));
    // R1 goes on from the base. Beside the R3 is the base's R2.
    assert_eq!(words(&both, "rows"), ["R1", "R2"]);
    assert_eq!(words(&both, "sizes"), ["R3", "1.50 \u{b7} R3"]);
    let alone = svg(project.path(), &sheets, camera(&sheets, "side"));
    assert_eq!(words(&alone, "rows"), ["R1", "R3"]);
    assert_eq!(words(&alone, "sizes"), ["1.50"]);
}

/// The contrast ratio of two colours as the web's accessibility guidelines have it, at least 3 for
/// what has to be made out.
#[test]
fn labels_stand_out_from_what_they_are_on() {
    let mut contrasts = Vec::new();
    for hex in [
        "#000000", "#2C3034", "#B5522E", "#8A8F98", "#E6DFD1", "#FFFFFF",
    ] {
        let mut files = ProjectTemplate::Tkl
            .files("Test", ProfileId::default())
            .unwrap();
        let mut keyset: Value = serde_json::from_str(&files[0].1).unwrap();
        keyset["palette"]["Lagoon"] = json!(hex);
        keyset["backdrop"] = json!("Lagoon");
        files[0].1 = keyset.to_string();
        let project = build(&files);
        let sheets = KitSheets::open(project.path()).unwrap();
        let manifest: &Manifest = sheets.manifest();
        let svg = svg(project.path(), &sheets, camera(&sheets, "Base"));
        let document = Document::parse(&svg).unwrap();
        let light = |hex: &str| {
            let hex: fusio_core::colour::HexColour = serde_json::from_value(json!(hex)).unwrap();
            let [r, g, b] = hex.to_linear();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let contrast = |node: Node| {
            let (a, b) = (light(node.attribute("fill").unwrap()), light(hex));
            a.max(b) / a.min(b)
        };
        assert_eq!(manifest.backdrop.hex.to_string(), hex);
        contrasts.push(contrast(texts(&document, "rows")[0].1));
        // Backspace, in the same colour as the backdrop.
        contrasts.push(contrast(texts(&document, "sizes")[0].1));
    }
    assert!(contrasts.iter().all(|c| *c >= 3.0), "{contrasts:?}");
}
