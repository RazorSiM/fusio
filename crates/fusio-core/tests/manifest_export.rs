//! An export's manifest is valid, all that it names is there, and what it says of the caps on the
//! kit sheet is where they are.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::f64::consts::TAU;
use std::path::Path;

use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::manifest::{ATLAS_FILE, CAPS_FILE, Export, MANIFEST_FILE, Target, Underside};
use fusio_core::material::KeycapMaterials;
use fusio_core::mesh::{self, CapMesh, Detail, Slot};
use fusio_core::profile::ProfileId;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{self, CapInstance, KitCamera, KitSheet, Manifest, MaterialSlot};
use fusio_core::{ValidationError, files};
use glam::{DVec2, DVec3, DVec4, Vec3Swizzles};
use kurbo::Rect;
use serde_json::{Value, json};
use tempfile::TempDir;

#[expect(dead_code, reason = "shared with tests of broken projects")]
mod keyset_project;

use keyset_project::{key, key_with, keyset, kit, project, svg};

const PITCH: f64 = 19.05;

fn template(template: ProjectTemplate) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (file, text) in template
        .files("Night Shift (v2)", ProfileId::default())
        .unwrap()
    {
        files::create(&folder.path().join(file), text.as_bytes()).unwrap();
    }
    folder
}

/// A keyset with caps of every shape, a turned one, novelties, a blank one, a sublegend in the
/// middle of the caps, and cameras of its own.
fn odd_caps() -> TempDir {
    let base = kit(
        "Base",
        &json!([
            key(0.0, "Shift"),
            key(1.0, "Shift"),
            key_with("Esc", json!({"x": 2, "art": "fusio/pour"})),
            key_with(
                "Esc",
                json!({"x": 3, "style": "mod", "art": {"name": "spot", "at": "bc"}})
            ),
            key_with(
                "Blank",
                json!({"x": 5, "y": 1, "w": 1.5, "rotation_deg": 30})
            ),
            key_with("F", json!({"x": 7, "homing": "nub"})),
            key_with("J", json!({"x": 8, "homing": "bar"})),
            key_with("Middle", json!({"x": 9})),
        ]),
    );
    let shapes = kit(
        "Shapes",
        &json!([
            key_with(
                "Caps Lock",
                json!({"x": 0, "w": 1.75, "shape": "stepped", "window": true})
            ),
            key_with("Enter", json!({"x": 2, "w": 1.5, "h": 2, "shape": "iso"})),
            key_with(
                "Enter",
                json!({"x": 4, "w": 2.25, "h": 2, "row": "R2", "shape": "big-enter"})
            ),
            key_with("F1", json!({"x": 7, "row": "R1", "shape": "releg"})),
            key_with(
                "Space",
                json!({"x": 0, "y": 3, "w": 7, "row": "R4", "style": "mod"})
            ),
        ]),
    );
    let keyset = keyset(json!({
        "legends": {"Blank": {"items": []}, "Middle": {"text": "M", "at": "mc", "size": 9}},
        "kits": [{"kit": "base", "at": [0.1, 0.2]}, {"kit": "shapes", "at": [1, 4]}],
        "backdrop": "#101214",
        "cameras": {"All of it": ["shapes", "base"], "Tall": ["base"]},
        "size": [900, 1600],
        "margin": 2,
    }));
    let spot = r##"fill="#FFCC00"><circle cx="2" cy="2" r="1.5"/>"##;
    project(&[
        ("keyset.json", keyset),
        ("kits/base.json", base),
        ("kits/shapes.json", shapes),
        ("novelties/spot.svg", svg("sub", spot)),
    ])
}

fn export(folder: &Path) -> (Keyset, Export) {
    let keyset = Keyset::load(folder).unwrap_or_else(|problems| panic!("{problems}"));
    let export = Export::new(&keyset, Target::Kits, Underside::Closed, "0".repeat(64)).unwrap();
    (keyset, export)
}

fn exports() -> Vec<(Keyset, Export)> {
    let folders = [
        template(ProjectTemplate::Minimal),
        template(ProjectTemplate::Tkl),
        odd_caps(),
    ];
    folders.iter().map(|folder| export(folder.path())).collect()
}

fn sheet(export: &Export) -> &KitSheet {
    export.manifest.kit_sheet.as_ref().unwrap()
}

fn bytes<'a>(export: &'a Export, name: &str) -> &'a [u8] {
    let file = export.files.iter().find(|file| file.name == name);
    &file.unwrap_or_else(|| panic!("no {name}")).bytes
}

/// The legend atlas as its file has it: width, height, and three bytes a pixel.
fn image(export: &Export) -> (usize, usize, Vec<u8>) {
    let file = std::io::Cursor::new(bytes(export, ATLAS_FILE));
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    (info.width as usize, info.height as usize, pixels)
}

/// Where a cap's matrix takes a point of its mesh.
fn stand(cap: &CapInstance, point: DVec3) -> DVec3 {
    let [x, y, z, w] = cap
        .matrix
        .map(|row| DVec4::from(row).dot(point.extend(1.0)));
    assert!((w - 1.0).abs() < 1e-12);
    DVec3::new(x, y, z)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn the_manifest_is_valid_and_reads_back() {
    let schema = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schema/manifest.schema.json"
    );
    let schema: Value = serde_json::from_slice(&std::fs::read(schema).unwrap()).unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    for (_, export) in exports() {
        let text = std::str::from_utf8(bytes(&export, MANIFEST_FILE)).unwrap();
        let document: Value = serde_json::from_str(text).unwrap();
        let errors: Vec<_> = validator.iter_errors(&document).collect();
        assert!(errors.is_empty(), "{errors:#?}");

        let mut problems = ValidationError::new();
        let read: Option<Manifest> = schema::read(text, MANIFEST_FILE, &mut problems);
        assert_eq!(read.as_ref(), Some(&export.manifest), "{problems}");
        assert_eq!(schema::write(&export.manifest).unwrap(), text);
    }
}

#[test]
fn the_same_keyset_gives_the_same_bytes() {
    let folder = odd_caps();
    assert_eq!(export(folder.path()).1, export(folder.path()).1);
}

#[test]
fn it_has_the_keyset_s_colours_and_names() {
    let (_, export) = export(odd_caps().path());
    let manifest = export.manifest;
    assert_eq!(
        (manifest.name.as_str(), manifest.slug.as_str()),
        ("Test", "test")
    );
    let named: Vec<_> = manifest.palette.iter().map(|c| c.name.as_deref()).collect();
    assert_eq!(named, [Some("Chalk"), Some("Rust"), Some("Slate")]);
    assert_eq!(manifest.backdrop.hex.to_string(), "#101214");
    let styles: Vec<_> = manifest.styles.names().collect();
    assert_eq!(styles, ["alpha", "mod"]);
    let style = manifest.styles.get("mod").unwrap();
    assert_eq!(style.cap.name.as_deref(), Some("Slate"));
    assert_eq!(style.inks.sub.process.as_str(), "uv-print");

    let (_, export) = self::export(template(ProjectTemplate::Tkl).path());
    assert_eq!(export.manifest.slug, "night-shift-v2");

    // Windows has no `con.blend`.
    let con = project(&[
        ("keyset.json", keyset(json!({"name": "Con"}))),
        ("kits/base.json", kit("Base", &json!([key(0.0, "A")]))),
    ]);
    let (_, export) = self::export(con.path());
    assert_eq!(export.manifest.slug, "con-keyset");
}

/// The JSON of a `.glb` file.
fn gltf(file: &[u8]) -> Value {
    assert_eq!((&file[..4], &file[16..20]), (&b"glTF"[..], &b"JSON"[..]));
    let length = u32::from_le_bytes(file[12..16].try_into().unwrap());
    serde_json::from_slice(&file[20..][..length as usize]).unwrap()
}

#[test]
fn all_that_it_names_is_there() {
    for (keyset, export) in exports() {
        let manifest = &export.manifest;
        let written: Vec<_> = export.files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(written, [ATLAS_FILE, CAPS_FILE, MANIFEST_FILE]);
        assert_eq!(manifest.atlas.image, ATLAS_FILE);
        let (width, height, _) = image(&export);
        assert_eq!(
            manifest.atlas.size_px.map(|side| side as usize),
            [width, height]
        );

        // Every node is a cap's and the other way round.
        let models = gltf(bytes(&export, CAPS_FILE));
        let nodes = models["nodes"].as_array().unwrap();
        let named: BTreeSet<_> = nodes.iter().map(|n| n["name"].as_str().unwrap()).collect();
        assert_eq!(named, manifest.meshes.names().collect());
        assert_eq!(nodes.len(), manifest.meshes.len());
        for (id, cap) in manifest.meshes.iter() {
            assert_eq!(
                [&cap.file, &cap.node, &cap.spec],
                [CAPS_FILE, id, id],
                "{id}"
            );
            let node = nodes.iter().find(|n| n["name"] == *cap.node).unwrap();
            assert_eq!(node.as_object().unwrap().len(), 2, "it is at the origin");
            let mesh = &models["meshes"][node["mesh"].as_u64().unwrap() as usize];
            let slots: Vec<_> = mesh["primitives"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| &models["materials"][p["material"].as_u64().unwrap() as usize]["name"])
                .collect();
            assert_eq!(json!(slots), json!(cap.material_slots), "{id}");
            let spec: CapSpec = id.parse().unwrap();
            let clear = spec.window() || spec.shape().as_str() == "releg";
            assert_eq!(cap.material_slots.contains(&MaterialSlot::Clear), clear);
            let top = spec.top_rect();
            let printed = [top.x0, top.y0, top.x1, top.y1];
            assert!(
                printed
                    .iter()
                    .zip(cap.top_rect_mm)
                    .all(|(a, b)| near(*a, b))
            );
        }

        let sheet = sheet(&export);
        assert_eq!(sheet.caps.len(), keyset.keys().count());
        let mut caps = HashSet::new();
        for cap in &sheet.caps {
            assert!(caps.insert(&cap.name), "{} is there twice", cap.name);
            assert!(manifest.meshes.contains(&cap.mesh));
            assert!(manifest.styles.contains(&cap.style));
            assert!(keyset.kit(cap.kit.as_ref().unwrap()).is_some());
        }
        let used: HashSet<_> = sheet.caps.iter().map(|cap| cap.mesh.as_str()).collect();
        assert_eq!(used, manifest.meshes.names().collect());
        for camera in &sheet.cameras {
            assert!(camera.kits.iter().all(|kit| keyset.kit(kit).is_some()));
        }
        assert!(sheet.probes.iter().all(|probe| caps.contains(&probe.cap)));
    }
}

#[test]
fn caps_lie_where_their_kits_put_them() {
    for (keyset, export) in exports() {
        for ((kit, key), cap) in keyset.keys().zip(&sheet(&export).caps) {
            assert_eq!(cap.kit.as_deref(), Some(kit.id.as_str()));
            assert_eq!((&cap.legend, cap.row), (&key.legend, key.cap.row()));
            assert_eq!(cap.mesh, key.cap.to_string());
            let [x, y, width, height] = cap.unit_rect.unwrap();
            let own = key.rect + kit.at.to_vec2();
            assert!(near(x, own.x0) && near(y, own.y0));
            assert!(near(width, own.width()) && near(height, own.height()));

            // The box round the foot, where the matrix takes it, is the one that the kit has. A
            // foot is a little smaller than its place on the grid.
            let gap = key.cap.profile().profile().gap / 2.0;
            let foot = key.cap.footprint().into_iter();
            let foot = foot.map(|corner| corner + corner.signum() * gap);
            let corners = foot.map(|corner| {
                let at = stand(cap, corner.extend(0.0));
                assert!(near(at.z, 0.0));
                kurbo::Point::new(at.x / PITCH, -at.y / PITCH)
            });
            let boxes = corners.map(|corner| Rect::from_points(corner, corner));
            let found = boxes.reduce(|a, b| a.union(b)).unwrap();
            let wanted = key.footprint().bounds() + kit.at.to_vec2();
            let far = |a: Rect| kurbo::Point::new(a.x1, a.y1);
            let apart = found.origin().distance(wanted.origin()) + far(found).distance(far(wanted));
            assert!(apart < 1e-6, "{}: {found:?} is not {wanted:?}", cap.name);
        }
    }

    let (_, export) = export(odd_caps().path());
    let names = sheet(&export).caps.iter().map(|cap| cap.name.as_str());
    let first: Vec<_> = names.take(4).collect();
    assert_eq!(
        first,
        ["base.Shift", "base.Shift.2", "base.Esc", "base.Esc.2"]
    );
    // Clockwise from above: its right side goes to the front.
    let turned = &sheet(&export).caps[4];
    let right = stand(turned, DVec3::X) - stand(turned, DVec3::ZERO);
    let turn = 30_f64.to_radians();
    assert!(right.distance(DVec3::new(turn.cos(), -turn.sin(), 0.0)) < 1e-6);
}

#[test]
fn legends_are_as_large_on_the_caps_as_in_the_atlas() {
    for (keyset, export) in exports() {
        let atlas = &export.manifest.atlas;
        for ((_, key), cap) in keyset.keys().zip(&sheet(&export).caps) {
            let Some(uv) = cap.legend_uv else {
                assert!(["Blank", "Space"].contains(&&*cap.legend), "{}", cap.name);
                continue;
            };
            let top = key.cap.top_rect();
            for (side, mm) in [top.width(), top.height()].into_iter().enumerate() {
                let on_cap = (uv.cap[side + 2] - uv.cap[side]) * mm;
                let pixels = (uv.atlas[side + 2] - uv.atlas[side]) * f64::from(atlas.size_px[side]);
                assert!(near(on_cap * atlas.px_per_mm, pixels), "{}", cap.name);
            }
            assert!(uv.atlas.iter().all(|share| (0.0..=1.0).contains(share)));
        }
    }
}

#[test]
fn a_novelty_brings_its_own_inks() {
    let (_, export) = export(odd_caps().path());
    let caps = &sheet(&export).caps;
    let art = caps.iter().filter_map(|cap| cap.art.as_deref());
    assert_eq!(art.collect::<Vec<_>>(), ["fusio/pour", "spot"]);
    assert!(
        caps.iter()
            .all(|cap| cap.art.is_some() == cap.inks.is_some())
    );
    let inks = caps[3].inks.as_ref().unwrap();
    assert_eq!(inks.sub.colour.hex.to_string(), "#FFCC00");
    assert_eq!(inks.sub.colour.name, None);
    let style = export.manifest.styles.get("mod").unwrap();
    assert_eq!(inks.legend, style.inks.legend);
}

/// The backdrop that a camera shows beside the caps of its kits: left, front, right and back, in
/// units.
fn backdrop(keyset: &Keyset, camera: &KitCamera) -> [f64; 4] {
    let kits = camera.kits.iter().map(|id| keyset.kit(id).unwrap());
    let caps = kits.map(|kit| kit.bounds() + kit.at.to_vec2());
    let caps = caps.reduce(|a, b| a.union(b)).unwrap();
    let ([x0, y0], [x1, y1]) = (camera.lo_mm, camera.hi_mm);
    [
        caps.x0 - x0 / PITCH,
        -y0 / PITCH - caps.y1,
        x1 / PITCH - caps.x1,
        caps.y0 + y1 / PITCH,
    ]
}

#[test]
fn caps_have_the_plastic_of_their_profile() {
    let of = |profile: ProfileId| {
        let folder = tempfile::tempdir().unwrap();
        for (file, text) in ProjectTemplate::Tkl.files("Plastic", profile).unwrap() {
            files::create(&folder.path().join(file), text.as_bytes()).unwrap();
        }
        let (keyset, export) = export(folder.path());
        let materials = export.manifest.materials;
        assert_eq!(materials, KeycapMaterials::of(profile));
        // The pictures filter the grain that the caps have.
        let camera = &sheet(&export).cameras[0];
        let pixel_um = (camera.hi_mm[0] - camera.lo_mm[0]) * 1000.0 / f64::from(keyset.size[0]);
        let filter = materials.textured_abs.grain.filter(pixel_um);
        let lost = camera.grain_filter.added_roughness;
        assert!((filter.added_roughness - lost).abs() < 1e-9, "{profile}");
        materials
    };
    assert_ne!(of(ProfileId::Sa), of(ProfileId::Cherry));
}

#[test]
fn cameras_show_their_kits_with_room_for_labels() {
    for (keyset, export) in exports() {
        let cameras = &sheet(&export).cameras;
        assert_eq!(cameras.len(), keyset.cameras.len());
        for camera in cameras {
            let [left, front, right, back] = backdrop(&keyset, camera);
            let least = keyset.margin;
            assert!(left > least.max(1.5) - 1e-6, "{}: {left}", camera.name);
            assert!([front, right, back].iter().all(|room| *room > least - 1e-6));
            // No more than it takes in one of the two directions.
            let tight = near(left + right, least.max(1.5) + least) || near(front, least);
            assert!(tight && near(front, back), "{}", camera.name);
            assert!(near(left - least.max(1.5), right - least));

            let [width, height] = camera.size_px.map(f64::from);
            let [w, h] = [0, 1].map(|axis| camera.hi_mm[axis] - camera.lo_mm[axis]);
            assert!((w / h * height / width - 1.0).abs() < 1e-10);
            let pixel_um = w * 1000.0 / width;
            let grain = export.manifest.materials.textured_abs.grain;
            let filter = grain.filter(pixel_um);
            let mut layers = filter.bump_scale.iter().zip(camera.grain_filter.bump_scale);
            assert!(layers.all(|(want, got)| (want - got).abs() < 1e-9));
            let roughness = camera.grain_filter.added_roughness;
            assert!((filter.added_roughness - roughness).abs() < 1e-9);
        }
    }
    let named = |folder: &TempDir| {
        let (_, export) = export(folder.path());
        let cameras = sheet(&export).cameras.iter();
        let cameras = cameras.map(|camera| (camera.name.clone(), camera.kits.join(" ")));
        cameras.collect::<Vec<_>>()
    };
    let as_text = |cameras: &[(&str, &str)]| {
        let cameras = cameras.iter();
        let cameras = cameras.map(|(name, kits)| ((*name).to_owned(), (*kits).to_owned()));
        cameras.collect::<Vec<_>>()
    };
    assert_eq!(
        named(&template(ProjectTemplate::Tkl)),
        as_text(&[
            ("Base", "base"),
            ("Numpad", "numpad"),
            ("Overview", "base numpad")
        ])
    );
    assert_eq!(
        named(&template(ProjectTemplate::Minimal)),
        as_text(&[("HHKB", "base")])
    );
    assert_eq!(
        named(&odd_caps()),
        as_text(&[("All of it", "shapes base"), ("Tall", "base")])
    );
}

/// The height of a mesh over a place in plan and how level it is there, by looking straight down on
/// it. `None` beside it, or over something clear.
fn seen_from_above(mesh: &CapMesh, at: DVec2) -> Option<(f64, f64)> {
    let mut highest: Option<(f64, f64, Slot)> = None;
    for triangle in mesh.triangles() {
        let [a, b, c] = triangle.corners.map(|corner| mesh.position(corner));
        let normal = (b - a).cross(c - a);
        let inside = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|(from, to)| (to.xy() - from.xy()).perp_dot(at - from.xy()) >= 0.0);
        if normal.z <= 1e-12 || !inside {
            continue;
        }
        let z = a.z - normal.xy().dot(at - a.xy()) / normal.z;
        if highest.is_none_or(|(top, ..)| z > top) {
            let slot = mesh.faces[triangle.face as usize].slot;
            highest = Some((z, normal.normalize().z, slot));
        }
    }
    let (z, level, slot) = highest?;
    (slot == Slot::Cap).then_some((z, level))
}

/// Points of a grid on a disc.
fn disc(radius: f64) -> Vec<DVec2> {
    let steps = -30..=30;
    let points = steps
        .clone()
        .flat_map(|x| steps.clone().map(move |y| (x, y)));
    let points = points.map(|(x, y)| DVec2::new(x.into(), y.into()) / 30.0 * radius);
    points.filter(|point| point.length() <= radius).collect()
}

/// The atlas's coverage at a point of a cap's top in the cap's own UVs, 0 outside the legend.
fn coverage(
    cap: &CapInstance,
    (width, height, pixels): &(usize, usize, Vec<u8>),
    own: DVec2,
) -> u8 {
    let Some(uv) = cap.legend_uv else { return 0 };
    let corners = |[u0, v0, u1, v1]: [f64; 4]| (DVec2::new(u0, v0), DVec2::new(u1, v1));
    let ((from, to), (atlas_from, atlas_to)) = (corners(uv.cap), corners(uv.atlas));
    let share = (own - from) / (to - from);
    if share.min_element() < 0.0 || share.max_element() >= 1.0 {
        return 0;
    }
    let at = atlas_from + share * (atlas_to - atlas_from);
    let column = (at.x * *width as f64) as usize;
    let row = ((1.0 - at.y) * *height as f64) as usize;
    let pixel = &pixels[(row * width + column) * 3..][..3];
    *pixel.iter().max().unwrap()
}

#[test]
fn probes_are_on_plain_plastic() {
    /// The clear room round a probe, a little less than what it should have.
    const CLEAR: f64 = 1.45;
    for (_, export) in exports() {
        let sheet = sheet(&export);
        let image = image(&export);
        let mut meshes: BTreeMap<&str, CapMesh> = BTreeMap::new();
        for probe in &sheet.probes {
            let cap = sheet.caps.iter().find(|cap| cap.name == probe.cap).unwrap();
            let style = export.manifest.styles.get(&cap.style).unwrap();
            assert_eq!(probe.reference, style.cap.hex);
            let spec: CapSpec = cap.mesh.parse().unwrap();
            let mesh = meshes
                .entry(&cap.mesh)
                .or_insert_with(|| mesh::build(&spec.resolve(), Detail::Normal).unwrap());

            // Back into the cap's frame: the matrix only turns and moves.
            let point = DVec3::from(probe.point_mm);
            let origin = stand(cap, DVec3::ZERO);
            let [x, y] =
                [DVec3::X, DVec3::Y].map(|axis| (stand(cap, axis) - origin).dot(point - origin));
            let at = DVec2::new(x, y);
            let (z, _) = seen_from_above(mesh, at).expect("it is on the cap");
            assert!((z - point.z).abs() < 0.005, "{}: {z} mm", probe.cap);

            // Beyond an edge the surface soon falls off.
            for turn in 0..16 {
                let near = at + DVec2::from_angle(f64::from(turn) * TAU / 16.0) * CLEAR;
                let level = seen_from_above(mesh, near).map_or(0.0, |(_, level)| level);
                assert!(level > 0.93, "{}: an edge at {near}", probe.cap);
            }
            let [left, front, right, back] =
                export.manifest.meshes.get(&cap.mesh).unwrap().top_rect_mm;
            let (corner, size) = (
                DVec2::new(left, front),
                DVec2::new(right - left, back - front),
            );
            for off in disc(CLEAR) {
                let own = (at + off - corner) / size;
                assert_eq!(coverage(cap, &image, own), 0, "{}: ink", probe.cap);
            }
            if let Some(mark) = spec.homing_mark() {
                let nearest = at.clamp(DVec2::new(mark.x0, mark.y0), DVec2::new(mark.x1, mark.y1));
                assert!(at.distance(nearest) > CLEAR, "{}: its mark", probe.cap);
            }
        }

        // There is one on every cap but those with a lid, so every plastic is measured.
        let probed: Vec<_> = sheet.probes.iter().map(|probe| &probe.cap).collect();
        let open = sheet.caps.iter().filter(|cap| !cap.mesh.contains("releg"));
        assert_eq!(probed, open.map(|cap| &cap.name).collect::<Vec<_>>());
    }
}

/// The names of the caps that have a probe on a sheet of keys of R1 with kana: `(legend, style)`.
fn probed(profile: &str, keys: &[(&str, &str)]) -> Vec<String> {
    let keys = keys.iter().enumerate();
    let keys: Vec<Value> = keys
        .map(|(x, (legend, style))| key_with(legend, json!({"x": x, "row": "R1", "style": style})))
        .collect();
    let base = json!({
        "schema_version": 1,
        "name": "Base",
        "legends": {"script": "katakana"},
        "keys": keys,
    });
    let folder = project(&[
        ("keyset.json", keyset(json!({"profile": profile}))),
        ("kits/base.json", base.to_string()),
    ]);
    let (_, export) = export(folder.path());
    let probes = sheet(&export).probes.iter();
    probes.map(|probe| probe.cap.clone()).collect()
}

#[test]
fn a_cap_with_room_only_on_a_steep_part_has_no_probe() {
    let keys = [("6", "alpha"), ("Esc", "alpha"), ("8", "alpha")];
    // SA's digits and kana leave the middle, where R1 leans by 13 degrees.
    assert_eq!(probed("sa", &keys), ["base.Esc"]);
    // Cherry's R1 is level all along its middle line.
    assert_eq!(probed("cherry", &keys), ["base.6", "base.Esc", "base.8"]);
}

#[test]
fn a_plastic_that_no_level_cap_shows_is_measured_once() {
    let keys = [("6", "mod"), ("Esc", "alpha"), ("3", "mod"), ("8", "mod")];
    let least_steep = ["base.Esc", "base.3"];
    assert_eq!(probed("sa", &keys), least_steep);
}
