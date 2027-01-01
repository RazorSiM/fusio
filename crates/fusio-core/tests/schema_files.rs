//! The five file types, their JSON Schemas and the committed copies in `schema/` agree.

use std::fmt::Debug;
use std::path::Path;

use fusio_core::ValidationError;
use fusio_core::colour::HexColour;
use fusio_core::kit::iso::IsoLocale;
use fusio_core::material::{Finish, GrainFilter, InkProcess, KeycapMaterials};
use fusio_core::profile::{CapShape, Homing, ProfileId, SculptRow};
use fusio_core::schema::{
    self, Art, Atlas, CapInstance, CapMesh, CaseEntry, CaseMesh, CaseOptions, ColourRef, FileKind,
    FlowArc, FlowLine, FlowMarks, Glyph, Inks, KeyEntry, KeyHoming, KeyboardCamera, KeysetFile,
    KitCamera, KitFile, KitSheet, LayoutFile, LayoutRef, LegendContent, LegendEntry, LegendUv,
    LocaleFile, LocaleRef, Manifest, MaterialSlot, NameMap, PlacedCamera, PlacedLayout, Probe,
    ResolvedColour, ResolvedInk, ResolvedStyle, SchemaVersion, SeatEntry, Tool,
};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::surface::{Anchor, InkChannel};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const KEYSET: &str = r##"{
  "$schema": "../schema/keyset.schema.json",
  "schema_version": 1,
  "name": "Harbour",
  "palette": {
    "Sand": "#E8E0CC",
    "Coal": "#30343A",
    "Brass": {"hex": "#B08D57", "finish": "metallic"}
  },
  "styles": {
    "alpha": {"cap": "Sand", "legend": "Coal"},
    "kana": {"cap": "Sand", "legend": "Coal", "sub": "Brass", "process": {"sub": "doubleshot"}},
    "accent": {"cap": "Brass", "legend": "Sand", "sub2": "Coal"}
  },
  "colourways": {
    "night": {
      "palette": {"Charcoal": "#2B3038", "Copper": {"hex": "#A9623F", "finish": "metallic"}},
      "styles": {
        "alpha": {"cap": "Charcoal", "legend": "Sand"},
        "accent": {"cap": "Copper", "legend": "Sand"}
      },
      "backdrop": "#14171B"
    },
    "rust": {"palette": {"Brass": "#A8522E"}}
  },
  "fonts": {
    "faces": {"Harbour Sans": {"file": "fonts/HarbourSans.ttf", "weight": 650}},
    "default": "Harbour Sans",
    "scripts": {"hiragana": "Noto Sans JP"}
  },
  "glyphs": {
    "&": {"path": "M0 0H8V10H0Z", "view_box": [0, 0, 9, 10]},
    "shift": {"file": "icons/arrow.svg"}
  },
  "icons": {"anchor": {"path": "M0 0H8V8H0Z", "view_box": [0, 0, 8, 8], "height_mm": 4.5}},
  "legends": {
    "Num Lock": {"text": "Num"},
    "Macro 1": {"text": "M1", "size": 4.62, "at": "mc", "spacing": 0.1},
    "Win": {"icon": "anchor"},
    "Hyper": {
      "items": [{"text": "Hyper"}, {"icon": "anchor", "at": "br", "dx": -0.4, "ink": "sub"}],
      "inset": [0.8, 1.2]
    },
    "Blank": {"items": []},
    "F1 mute": {"base": "F1", "add": [{"text": "Mute", "size": 2.3, "at": "bl", "ink": "sub"}]}
  },
  "kits": [{"kit": "base", "at": [0, 0]}, {"kit": "numpad", "at": [20, 0]}],
  "backdrop": "Coal",
  "cameras": {"Everything": ["base", "numpad"], "Base": ["base"]},
  "size": [3000, 2000],
  "margin": 0.75,
  "placements": {
    "Desk": {"layout": "example:hhkb-7u", "kits": ["base"], "fill": "alpha", "case": "Sand"},
    "Travel": {
      "layout": "layouts/65.json",
      "locale": "de",
      "kits": ["base", "numpad"],
      "swap": {"Esc": "numpad"},
      "camera": "high",
      "case": "#123456"
    }
  }
}
"##;

const KIT: &str = r#"{
  "schema_version": 1,
  "name": "Base",
  "profile": "cherry",
  "legends": {"mods": "icon", "both": ["Tab"], "script": "hiragana", "small_kana": true},
  "keys": [
    {"x": 0, "y": 0, "row": "R1", "style": "accent", "legend": "Esc"},
    {"x": 0, "y": 1.25, "w": 1.75, "row": "R3", "style": "alpha", "legend": "Caps Lock", "shape": "stepped", "window": true},
    {"x": 2, "y": 1.25, "row": "R3", "style": "kana", "legend": "F", "homing": "none"},
    {"x": 0, "y": 2.25, "w": 2.25, "row": "R4", "style": "alpha", "legend": "Shift", "form": "both"},
    {"x": 5, "y": 0, "row": "R1", "style": "accent", "legend": "Esc", "art": "fusio/pour"},
    {"x": 6, "y": 0, "row": "R1", "style": "accent", "legend": "Esc", "art": {"name": "wave", "at": "tl", "offset": [0.5, 0.8]}, "rotation_deg": -12},
    {"x": 7, "y": 0, "row": "R2", "style": "alpha", "legend": "Q", "prints": {"text": "Macro", "family": "Fusio Sans"}},
    {"x": 8, "y": 0, "row": "R2", "style": "alpha", "legend": "W", "prints": {"script": "hiragana", "script_only": true, "small_kana": true}},
    {"x": 9, "y": 0, "row": "R2", "style": "alpha", "legend": "E", "prints": {"blank": true}}
  ]
}
"#;

const LAYOUT: &str = r##"{
  "schema_version": 1,
  "name": "Split thing",
  "typing_angle_deg": 7.5,
  "case": {"colour": "#30343A"},
  "seats": [
    {"x": 0, "y": 0, "row": "R1", "accepted_legends": ["Esc"]},
    {"id": "left space", "x": 3, "y": 4, "w": 2.75, "row": "R4", "accepted_legends": ["Space"], "shape": "convex", "rotation_deg": 12, "rx": 3, "ry": 4.5},
    {"x": 4, "y": 2, "row": "R3", "accepted_legends": ["F"], "homing": "bar"},
    {"x": 1, "y": 4, "w": 1.5, "row": "R4", "accepted_legends": ["Win", "Super"]}
  ]
}
"##;

const LOCALE: &str = r#"{
  "$schema": "../schema/locale.schema.json",
  "schema_version": 1,
  "name": "Romanian",
  "base": "uk",
  "keys": {"[": "key:ă Ă", ";": "text:Ș"}
}
"#;

fn read<T: DeserializeOwned>(text: &str) -> T {
    let mut problems = ValidationError::new();
    schema::read(text, "test.json", &mut problems).unwrap_or_else(|| panic!("{problems}"))
}

fn assert_valid(kind: FileKind, document: &Value) {
    let validator = jsonschema::draft202012::new(&kind.schema()).unwrap();
    let errors: Vec<_> = validator
        .iter_errors(document)
        .map(|e| format!("{}: {e}", e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{kind}: {errors:#?}");
}

/// The document is valid, and reads into a value that writes back to the same text.
fn assert_round_trip<T>(kind: FileKind, text: &str) -> T
where
    T: Serialize + DeserializeOwned + PartialEq + Debug,
{
    assert_valid(kind, &serde_json::from_str(text).unwrap());
    let value: T = read(text);
    let written = schema::write(&value).unwrap();
    assert_eq!(written, text);
    assert_eq!(read::<T>(&written), value);
    value
}

#[test]
fn committed_schemas_are_the_live_ones() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema");
    for kind in FileKind::ALL {
        let file = kind.schema_file();
        // Compared as JSON: the order of an object's names is not a difference.
        let committed = std::fs::read(folder.join(&file)).unwrap();
        let committed: Value = serde_json::from_slice(&committed).unwrap();
        assert!(
            committed == kind.schema(),
            "schema/{file} is stale: run `fusio schema --write schema`"
        );
    }
    let files = std::fs::read_dir(folder).unwrap().count();
    assert_eq!(files, FileKind::ALL.len());
}

#[test]
fn schemas_are_titled_2020_12_documents_without_an_id() {
    for kind in FileKind::ALL {
        let schema = kind.schema();
        assert!(jsonschema::draft202012::meta::is_valid(&schema), "{kind}");
        assert_eq!(
            schema["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        assert!(schema["title"].as_str().unwrap().starts_with("Fusio "));
        assert!(schema.get("$id").is_none());
        assert!(
            !schema.to_string().contains("null"),
            "{kind}: files never say null"
        );
    }
}

#[test]
fn registries_are_closed_enums() {
    let keyset = FileKind::Keyset.schema();
    let kit = FileKind::Kit.schema();
    let layout = FileKind::Layout.schema();
    let locale = FileKind::Locale.schema();
    let manifest = FileKind::Manifest.schema();
    for (schema, name, all) in [
        (&keyset, "ProfileId", json!(ProfileId::ALL)),
        (&keyset, "Finish", json!(Finish::ALL)),
        (&keyset, "InkProcess", json!(InkProcess::ALL)),
        (&keyset, "InkChannel", json!(InkChannel::ALL)),
        (&keyset, "Anchor", json!(Anchor::ALL)),
        (&keyset, "KeyboardCamera", json!(KeyboardCamera::ALL)),
        (&kit, "SculptRow", json!(SculptRow::ALL)),
        (&kit, "CapShape", json!(CapShape::ALL)),
        (&kit, "KeyHoming", json!(["bar", "nub", "scoop", "none"])),
        (&kit, "ModifierForm", json!(ModifierForm::ALL)),
        (&kit, "Script", json!(Script::ALL)),
        (&layout, "Homing", json!(Homing::ALL)),
        (&locale, "IsoLocale", json!(IsoLocale::ALL)),
        (&manifest, "MaterialSlot", json!(MaterialSlot::ALL)),
    ] {
        assert_eq!(schema["$defs"][name]["enum"], all, "{name}");
    }
    let style = &keyset["$defs"]["Style"]["properties"]["process"];
    assert_eq!(style["propertyNames"]["enum"], json!(InkChannel::ALL));
    let scripts = &keyset["$defs"]["Fonts"]["properties"]["scripts"];
    assert_eq!(scripts["propertyNames"]["enum"], json!(Script::ALL));
}

#[test]
fn a_keyset_round_trips() {
    let keyset: KeysetFile = assert_round_trip(FileKind::Keyset, KEYSET);

    let names: Vec<_> = keyset.palette.names().collect();
    assert_eq!(names, ["Sand", "Coal", "Brass"], "in the file's order");
    assert_eq!(
        keyset.palette.get("Brass").unwrap().finish,
        Finish::Metallic
    );
    assert_eq!(keyset.backdrop, ColourRef::Name("Coal".into()));
    let colourways: Vec<_> = keyset.colourways.names().collect();
    assert_eq!(colourways, ["night", "rust"], "in the file's order");
    assert_eq!(
        keyset
            .colourways
            .get("night")
            .unwrap()
            .palette
            .get("Copper")
            .unwrap()
            .finish,
        Finish::Metallic
    );
    assert_eq!(
        keyset.colourways.get("night").unwrap().backdrop,
        Some(ColourRef::Hex("#14171B".parse().unwrap()))
    );
    assert_eq!(
        keyset.glyphs.get("shift"),
        Some(&Glyph::File("icons/arrow.svg".into()))
    );
    let layouts: Vec<_> = keyset
        .placements
        .iter()
        .map(|(_, placement)| placement.layout.to_string())
        .collect();
    assert_eq!(layouts, ["example:hhkb-7u", "layouts/65.json"]);

    // The short form of a legend is a list of one item.
    let Some(LegendEntry::Items { items, spacing, .. }) = keyset.legends.get("Macro 1") else {
        panic!("{:?}", keyset.legends.get("Macro 1"));
    };
    assert_eq!(items[0].content, LegendContent::Text("M1".into()));
    assert_eq!((items.len(), items[0].at), (1, Anchor::Middle));
    assert!((spacing - 0.1).abs() < 1e-12);
}

#[test]
fn an_item_with_its_own_face_keeps_it() {
    let text = r#"{"items": [{"text": "A", "family": "Jost"}], "family": "Fusio Sans"}"#;
    let legend: LegendEntry = serde_json::from_str(text).unwrap();
    let again = serde_json::to_string(&legend).unwrap();
    assert_eq!(serde_json::from_str::<LegendEntry>(&again).unwrap(), legend);
}

#[test]
fn a_kit_round_trips() {
    let kit: KitFile = assert_round_trip(FileKind::Kit, KIT);
    assert_eq!(kit.legends.script, Some(Script::Hiragana));
    assert_eq!(kit.keys[2].homing, Some(KeyHoming::None));
    assert_eq!(kit.keys[4].art, Some(Art::from("fusio/pour".to_owned())));
    assert_eq!(kit.keys[4].art.as_ref().unwrap().at, Anchor::Middle);
}

#[test]
fn a_layout_round_trips() {
    let layout: LayoutFile = assert_round_trip(FileKind::Layout, LAYOUT);
    assert_eq!(layout.seats[3].accepted_legends, ["Win", "Super"]);
}

#[test]
fn a_locale_round_trips() {
    let locale: LocaleFile = assert_round_trip(FileKind::Locale, LOCALE);
    assert_eq!(locale.base, IsoLocale::Uk);
    assert_eq!(locale.keys.get("[").map(String::as_str), Some("key:ă Ă"));
    assert_eq!(
        "locales/ro.json".parse::<LocaleRef>().unwrap(),
        LocaleRef::File("locales/ro.json".into())
    );
}

const MATRIX: [[f64; 4]; 4] = [
    [1.0, 0.0, 0.0, 9.525],
    [0.0, 1.0, 0.0, -9.525],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn brass(finish: Finish) -> ResolvedColour {
    let hex = "#B08D57".parse().unwrap();
    ResolvedColour::new(Some("Brass".into()), hex, finish)
}

fn inks() -> Inks {
    let ink = |process| ResolvedInk {
        colour: brass(Finish::Solid),
        process,
    };
    Inks {
        legend: ink(InkProcess::Doubleshot),
        sub: ink(InkProcess::UvPrint),
        sub2: ink(InkProcess::UvPrint),
    }
}

fn kit_sheet() -> KitSheet {
    KitSheet {
        caps: vec![CapInstance {
            name: "base.Esc".into(),
            kit: Some("base".into()),
            mesh: "cherry-r1-1u".into(),
            style: "accent".into(),
            legend: "Esc".into(),
            row: SculptRow::R1,
            art: Some("fusio/pour".into()),
            legend_uv: Some(LegendUv {
                cap: [0.1, 0.2, 0.8, 0.9],
                atlas: [0.0, 0.5, 0.25, 1.0],
            }),
            underside_uv: Some(LegendUv {
                cap: [1.9, -0.1, 4.8, 1.1],
                atlas: [0.5, 0.0, 0.75, 0.25],
            }),
            inks: Some(inks()),
            flow_marks: Some(FlowMarks {
                lines: vec![
                    FlowLine {
                        from_mm: [-1.5, 6.25],
                        to_mm: [-2.0, 0.5],
                        end_y_mm: None,
                        strength: 0.75,
                    },
                    FlowLine {
                        from_mm: [2.5, 6.25],
                        to_mm: [2.5, 4.0],
                        end_y_mm: Some(3.9),
                        strength: 0.25,
                    },
                ],
                arcs: [-1.0, 1.0].map(|side| FlowArc {
                    foot_x_mm: 2.0 * side,
                    lean: 1.25 * side,
                    strength: 0.5,
                }),
            }),
            matrix: MATRIX,
            unit_rect: Some([0.0, 0.0, 1.0, 1.0]),
        }],
        cameras: vec![KitCamera {
            name: "Overview".into(),
            kits: vec!["base".into()],
            lo_mm: [-28.575, -28.575],
            hi_mm: [28.575, 9.525],
            size_px: [3000, 2000],
            grain_filter: GrainFilter::UNFILTERED,
        }],
        probes: vec![Probe {
            cap: "base.Esc".into(),
            point_mm: [9.525, -12.525, 9.1],
            reference: "#B08D57".parse().unwrap(),
        }],
    }
}

/// A keyboard with one blank cap that no kit has.
fn placement() -> PlacedLayout {
    PlacedLayout {
        name: "Desk".into(),
        layout: "HHKB 7u".into(),
        typing_angle_deg: 6.0,
        caps: vec![CapInstance {
            name: "Desk.Esc".into(),
            kit: None,
            mesh: "cherry-r1-1u".into(),
            style: "accent".into(),
            legend: "Esc".into(),
            row: SculptRow::R1,
            art: None,
            legend_uv: None,
            underside_uv: None,
            inks: None,
            flow_marks: None,
            matrix: MATRIX,
            unit_rect: None,
        }],
        case: Some(CaseMesh {
            file: "cases/hhkb-7u.glb".into(),
            node: "case".into(),
            matrix: MATRIX,
        }),
        camera: PlacedCamera {
            matrix: MATRIX,
            lens_mm: 85.0,
            sensor_width_mm: 36.0,
            size_px: [3840, 2160],
            grain_filter: GrainFilter::UNFILTERED,
        },
        cameras: Vec::new(),
    }
}

#[test]
fn a_manifest_round_trips() {
    let style = ResolvedStyle {
        cap: brass(Finish::Metallic),
        inks: inks(),
    };
    let mesh = CapMesh {
        file: "caps/cherry-r1-1u.glb".into(),
        node: "cherry-r1-1u".into(),
        spec: "cherry R1 1u".into(),
        top_rect_mm: [-6.0, -5.5, 6.0, 7.5],
        material_slots: vec![MaterialSlot::Keycap],
    };
    let manifest = Manifest {
        schema: None,
        schema_version: SchemaVersion,
        tool: Tool {
            name: "fusio".into(),
            version: fusio_core::VERSION.into(),
        },
        fingerprint: "0f".repeat(32),
        name: "Harbour".into(),
        slug: "harbour".into(),
        palette: vec![brass(Finish::Metallic)],
        backdrop: ResolvedColour::new(None, "#000000".parse().unwrap(), Finish::Solid),
        styles: NameMap::from_iter([("accent", style)]),
        materials: KeycapMaterials::default(),
        atlas: Atlas {
            image: "legends.png".into(),
            size_px: [2048, 1024],
            px_per_mm: 40.0,
        },
        meshes: NameMap::from_iter([("cherry-r1-1u", mesh)]),
        kit_sheet: Some(kit_sheet()),
        placements: vec![placement()],
    };
    let text = schema::write(&manifest).unwrap();
    assert_eq!(
        assert_round_trip::<Manifest>(FileKind::Manifest, &text),
        manifest
    );
}

/// `object` with every field its schema gives a default for.
fn with_defaults(definition: &Value, object: &Value) -> Value {
    let mut full = object.clone();
    let mut added = 0;
    for (name, field) in definition["properties"].as_object().unwrap() {
        if let (Some(default), None) = (field.get("default"), object.get(name)) {
            full[name] = default.clone();
            added += 1;
        }
    }
    assert!(added > 0, "no defaults in {definition}");
    full
}

#[test]
fn a_field_left_out_is_its_schema_default() {
    fn check<T: DeserializeOwned + PartialEq + Debug>(definition: &Value, minimal: &Value) -> T {
        let value: T = serde_json::from_value(minimal.clone()).unwrap();
        let full = with_defaults(definition, minimal);
        assert_eq!(serde_json::from_value::<T>(full).unwrap(), value);
        value
    }

    let keyset = FileKind::Keyset.schema();
    let kit = FileKind::Kit.schema();
    let layout = FileKind::Layout.schema();
    check::<KeysetFile>(
        &keyset,
        &json!({"schema_version": 1, "name": "", "palette": {}, "styles": {}, "kits": []}),
    );
    check::<LayoutFile>(
        &layout,
        &json!({"schema_version": 1, "name": "", "seats": []}),
    );
    check::<schema::LegendItem>(&keyset["$defs"]["LegendItem"], &json!({"text": "A"}));
    check::<schema::PaletteColour>(
        &keyset["$defs"]["FullPaletteColour"],
        &json!({"hex": "#000000"}),
    );
    check::<schema::LegendOptions>(&kit["$defs"]["LegendOptions"], &json!({}));
    check::<Art>(&kit["$defs"]["PlacedArt"], &json!({"name": "wave"}));
    let key = check::<KeyEntry>(
        &kit["$defs"]["KeyEntry"],
        &json!({"x": 1, "y": 2, "row": "R3", "style": "alpha", "legend": "F"}),
    );
    assert_eq!(key, KeyEntry::new(1.0, 2.0, SculptRow::R3, "alpha", "F"));
    let seat = check::<SeatEntry>(
        &layout["$defs"]["SeatEntry"],
        &json!({"x": 1, "y": 2, "row": "R3", "accepted_legends": ["F"]}),
    );
    assert_eq!(seat, SeatEntry::new(1.0, 2.0, SculptRow::R3, "F"));
}

/// A schema refuses each bad value at its pointer, and the reader does too and says where.
fn assert_refused<T: DeserializeOwned>(kind: FileKind, text: &str, cases: &[(&str, Value, &str)]) {
    let good: Value = serde_json::from_str(text).unwrap();
    let validator = jsonschema::draft202012::new(&kind.schema()).unwrap();
    for (pointer, bad, path) in cases {
        let mut document = good.clone();
        let (parent, name) = pointer.rsplit_once('/').unwrap();
        match document.pointer_mut(parent).expect(parent) {
            Value::Array(list) => list[name.parse::<usize>().unwrap()] = bad.clone(),
            object => object[name] = bad.clone(),
        }
        assert!(
            !validator.is_valid(&document),
            "{kind} takes {bad} at {pointer}"
        );
        let mut problems = ValidationError::new();
        assert!(schema::read::<T>(&document.to_string(), "f", &mut problems).is_none());
        let paths: Vec<_> = problems.diagnostics.iter().map(|d| &d.path).collect();
        assert_eq!(paths, [path], "{problems}");
    }
}

#[test]
fn schema_and_reader_refuse_the_same_keysets() {
    assert_refused::<KeysetFile>(
        FileKind::Keyset,
        KEYSET,
        &[
            ("/profile", json!("round"), "profile"),
            ("/palette/Sand", json!("E8E0CC"), "palette.Sand"),
            (
                "/palette/Brass/finish",
                json!("matte"),
                "palette.Brass.finish",
            ),
            ("/styles/alpha", json!({"cap": "Sand"}), "styles.alpha"),
            (
                "/styles/kana/process",
                json!({"cap": "uv-print"}),
                "styles.kana.process",
            ),
            (
                "/fonts/faces/Harbour Sans/weight",
                json!(1001),
                "fonts.faces[\"Harbour Sans\"].weight",
            ),
            ("/fonts/scripts", json!({"runes": "Jost"}), "fonts.scripts"),
            ("/glyphs/&", json!({"path": "M0 0Z"}), "glyphs[\"&\"]"),
            (
                "/icons/anchor/height_mm",
                json!(0),
                "icons.anchor.height_mm",
            ),
            (
                "/legends/Win",
                json!({"icon": "a", "text": "b"}),
                "legends.Win",
            ),
            (
                "/legends/Win",
                json!({"items": [], "at": "tl"}),
                "legends.Win",
            ),
            ("/legends/Win", json!({"base": "Win"}), "legends.Win"),
            (
                "/legends/Win",
                json!({"base": "Win", "add": []}),
                "legends.Win",
            ),
            ("/legends/Win", json!({"text": ""}), "legends.Win"),
            (
                "/legends/Win",
                json!({"text": "Win", "size": 0}),
                "legends.Win.size",
            ),
            (
                "/legends/Hyper/items/1/ink",
                json!(1),
                "legends.Hyper.items[1].ink",
            ),
            ("/kits/1/at", json!([20]), "kits[1].at"),
            ("/backdrop", json!("#12"), "backdrop"),
            ("/backdrop", json!(""), "backdrop"),
            ("/size", json!([0, 10]), "size"),
            ("/size", json!([10]), "size"),
            ("/size", json!([10, 10, 10]), "size"),
            ("/margin", json!(-1), "margin"),
            (
                "/placements/Desk/layout",
                json!("hhkb-7u"),
                "placements.Desk.layout",
            ),
            (
                "/placements/Desk/layout",
                json!("example:no-such-board"),
                "placements.Desk.layout",
            ),
        ],
    );
}

#[test]
fn schema_and_reader_refuse_the_same_kits() {
    assert_refused::<KitFile>(
        FileKind::Kit,
        KIT,
        &[
            ("/keys/0/row", json!("R6"), "keys[0].row"),
            ("/keys/1/w", json!(0), "keys[1].w"),
            ("/keys/1/shape", json!("normal"), "keys[1].shape"),
            ("/keys/2/homing", json!("dot"), "keys[2].homing"),
            ("/keys/5/art/at", json!("middle"), "keys[5].art.at"),
            ("/legends/mods", json!("icons"), "legends.mods"),
        ],
    );
}

#[test]
fn schema_and_reader_refuse_the_same_layouts() {
    assert_refused::<LayoutFile>(
        FileKind::Layout,
        LAYOUT,
        &[
            (
                "/seats/0/accepted_legends",
                json!([]),
                "seats[0].accepted_legends",
            ),
            ("/seats/2/homing", json!("none"), "seats[2].homing"),
            ("/case", json!("alice"), "case"),
            ("/case", json!(1), "case"),
            ("/case", json!({"colour": "grey"}), "case.colour"),
            ("/case", json!({"split": "yes"}), "case.split"),
            ("/case", json!({"halves": 2}), "case.halves"),
        ],
    );
}

#[test]
fn a_case_is_written_as_short_as_it_can_be() {
    const OWN: &str = r##"  "case": {"colour": "#30343A"},
"##;
    let with = |case: &str| LAYOUT.replace(OWN, &format!("  \"case\": {case},\n"));
    let made = |colour| {
        Some(CaseEntry::Made(CaseOptions {
            colour,
            split: false,
        }))
    };
    let split = CaseEntry::Made(CaseOptions {
        colour: None,
        split: true,
    });
    let dark = HexColour::new(0x30, 0x34, 0x3A);
    for (text, case) in [
        (LAYOUT.replace(OWN, ""), None),
        (with("false"), Some(CaseEntry::None)),
        (with("true"), made(None)),
        (with(r#"{"split": true}"#), Some(split)),
        (LAYOUT.to_owned(), made(Some(dark))),
    ] {
        let layout: LayoutFile = assert_round_trip(FileKind::Layout, &text);
        assert_eq!(layout.case, case);
    }
    // Older files name the example board. They are read, and written anew.
    for other in [r#""hhkb-7u""#, "{}"] {
        let text = with(other);
        assert_valid(FileKind::Layout, &serde_json::from_str(&text).unwrap());
        let layout: LayoutFile = read(&text);
        assert_eq!(layout.case, made(None), "{other}");
        assert_eq!(schema::write(&layout).unwrap(), with("true"));
    }
}

/// The pointer of every value in a document.
fn pointers(value: &Value, at: &str, found: &mut Vec<String>) {
    found.push(at.to_owned());
    match value {
        Value::Array(list) => {
            for (index, entry) in list.iter().enumerate() {
                pointers(entry, &format!("{at}/{index}"), found);
            }
        }
        Value::Object(entries) => {
            for (name, entry) in entries {
                let name = name.replace('~', "~0").replace('/', "~1");
                pointers(entry, &format!("{at}/{name}"), found);
            }
        }
        _ => {}
    }
}

#[test]
fn schema_and_reader_agree_whatever_a_value_is_replaced_with() {
    fn check<T: DeserializeOwned>(kind: FileKind, text: &str) {
        let good: Value = serde_json::from_str(text).unwrap();
        let validator = jsonschema::draft202012::new(&kind.schema()).unwrap();
        let mut all = Vec::new();
        pointers(&good, "", &mut all);
        for pointer in all {
            for other in [
                json!(-3),
                json!(1.5),
                json!("x"),
                json!(true),
                json!([]),
                json!({}),
            ] {
                let mut document = good.clone();
                let place = document.pointer_mut(&pointer).unwrap();
                if place.is_object() && other.is_array() {
                    continue; // serde also takes a list of an object's values
                }
                *place = other.clone();
                let mut problems = ValidationError::new();
                let value = schema::read::<T>(&document.to_string(), "f", &mut problems);
                assert_eq!(
                    value.is_some(),
                    validator.is_valid(&document),
                    "{kind} {pointer} as {other}: {problems}"
                );
                assert_eq!(value.is_none(), !problems.is_empty());
            }
        }
    }

    check::<KeysetFile>(FileKind::Keyset, KEYSET);
    check::<KitFile>(FileKind::Kit, KIT);
    check::<LayoutFile>(FileKind::Layout, LAYOUT);
    check::<LocaleFile>(FileKind::Locale, LOCALE);
}

#[test]
fn an_ink_is_printed_when_it_adds_a_colour() {
    let style = |json: Value| serde_json::from_value::<schema::Style>(json).unwrap();
    let processes = |style: &schema::Style| {
        InkChannel::ALL
            .iter()
            .map(|&ink| style.process(ink).as_str())
            .collect::<Vec<_>>()
    };
    let plain = style(json!({"cap": "Sand", "legend": "Coal"}));
    assert_eq!(processes(&plain), ["doubleshot"; 3]);
    assert_eq!(plain.ink(InkChannel::Sub2), "Coal");

    let coloured = style(json!({"cap": "Sand", "legend": "Coal", "sub": "Brass", "sub2": "Coal"}));
    assert_eq!(
        processes(&coloured),
        ["doubleshot", "uv-print", "doubleshot"]
    );
    assert_eq!(coloured.ink(InkChannel::Sub), "Brass");

    let said = style(json!({
        "cap": "Sand", "legend": "Coal", "sub": "Brass",
        "process": {"legend": "uv-print", "sub": "doubleshot"},
    }));
    assert_eq!(processes(&said), ["uv-print", "doubleshot", "doubleshot"]);
}

#[test]
fn layouts_are_examples_or_files() {
    assert_eq!(
        "example:HHKB-7U".parse::<LayoutRef>().unwrap().to_string(),
        "example:hhkb-7u"
    );
    let error = "hhkb-7u".parse::<LayoutRef>().unwrap_err();
    assert!(error.contains("(example:hhkb-7u, example:"), "{error}");
}
