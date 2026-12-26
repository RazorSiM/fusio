//! Exports with hollow caps: what plastic shows at a place inside each, read from the files the way
//! a renderer does.

use std::collections::BTreeSet;

use fusio_core::kit::keyset::Keyset;
use fusio_core::manifest::{ATLAS_FILE, CAPS_FILE, Export, MANIFEST_FILE, Target, Underside};
use fusio_core::mesh::quad::{ROOF_U, WALL_UNIT, WALLS_U};
use fusio_core::mesh::{self, Detail};
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{CapInstance, Manifest};
use glam::{DVec2, DVec3};
use serde_json::json;

#[expect(dead_code, reason = "shared with tests of broken projects")]
mod keyset_project;

use keyset_project::{key_with, keyset, kit, project, svg};

/// Caps of every kind, by where they are in the kit.
const DOUBLE: usize = 0;
const WIDE: usize = 1;
const PRINTED: usize = 2;
const BLANK: usize = 3;
const TWO_PLASTICS: usize = 4;
const ONE_COLOUR: usize = 5;
const SUB_PRINTED: usize = 6;
const NOVELTY: usize = 7;
const ENTER: usize = 8;
const RELEG: usize = 9;

fn export(underside: Underside) -> Export {
    let styles = json!({
        "alpha": {"cap": "Chalk", "legend": "Slate"},
        "printed": {"cap": "Chalk", "legend": "Slate", "process": {"legend": "uv-print"}},
        "two": {"cap": "Chalk", "legend": "Slate", "sub": "Rust", "process": {"sub": "doubleshot"}},
        "sub printed": {"cap": "Chalk", "legend": "Slate", "sub": "Rust"},
    });
    let base = kit(
        "Base",
        &json!([
            key_with("A", json!({"x": 0})),
            key_with("Shift", json!({"x": 1, "w": 2.25, "row": "R4"})),
            key_with("A", json!({"x": 4, "style": "printed"})),
            key_with("Blank", json!({"x": 5})),
            key_with("Both", json!({"x": 6, "style": "two"})),
            key_with("Both", json!({"x": 7})),
            key_with("Both", json!({"x": 8, "style": "sub printed"})),
            key_with("Esc", json!({"x": 9, "art": "spot"})),
            key_with(
                "Enter",
                json!({"x": 10, "w": 2.25, "h": 2, "row": "R2", "shape": "big-enter"})
            ),
            key_with("F1", json!({"x": 13, "shape": "releg"})),
        ]),
    );
    let keyset = keyset(json!({
        "styles": styles,
        "legends": {
            "Blank": {"items": []},
            "Both": {"items": [
                {"text": "x", "at": "br", "size": 3},
                {"text": "y", "at": "tl", "size": 3, "ink": "sub"},
            ]},
        },
        "kits": [{"kit": "base", "at": [0, 0]}],
    }));
    let spot = r##"fill="#B5522E"><circle cx="2" cy="2" r="1.5"/>"##;
    let folder = project(&[
        ("keyset.json", keyset),
        ("kits/base.json", base),
        ("novelties/spot.svg", svg("sub", spot)),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap_or_else(|problems| panic!("{problems}"));
    Export::new(&keyset, Target::Kits, underside, "0".repeat(64)).unwrap()
}

fn caps(manifest: &Manifest) -> &[CapInstance] {
    &manifest.kit_sheet.as_ref().unwrap().caps
}

/// The atlas's pixels, and how many are in a row.
fn atlas(export: &Export) -> (Vec<u8>, usize) {
    let file = export.files.iter().find(|f| f.name == ATLAS_FILE).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(&file.bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    (pixels, reader.info().width as usize)
}

/// What a renderer sees in a cap: which ink's plastic is at a place in its UVs, `None` for the cap's
/// own.
struct Seen<'a> {
    cap: &'a CapInstance,
    pixels: Vec<u8>,
    width: usize,
}

impl<'a> Seen<'a> {
    fn new(export: &'a Export, cap: usize) -> Self {
        let (pixels, width) = atlas(export);
        Self {
            cap: &caps(&export.manifest)[cap],
            pixels,
            width,
        }
    }

    fn at(&self, uv: DVec2) -> Option<usize> {
        let place = self.cap.underside_uv?;
        let height = self.pixels.len() / 3 / self.width;
        let share = |at: f64, side: usize| {
            let [from, to] = [side, side + 2].map(|i| place.cap[i]);
            let share = ((at - from) / (to - from)).clamp(0.0, 1.0);
            place.atlas[side] + (place.atlas[side + 2] - place.atlas[side]) * share
        };
        let pixel = |share: f64, count: usize| ((share * count as f64) as usize).min(count - 1);
        let column = pixel(share(uv.x, 0), self.width);
        let row = pixel(1.0 - share(uv.y, 1), height);
        let inks = &self.pixels[3 * (row * self.width + column)..][..3];
        inks.iter().position(|ink| *ink > 127)
    }

    /// The roof, `x` and `y` as shares of it.
    fn roof(&self, x: f64, y: f64) -> Option<usize> {
        self.at(DVec2::new(ROOF_U + x, y))
    }

    /// A wall at a height, beside this share of the roof.
    fn wall(&self, height: f64, y: f64) -> Option<usize> {
        self.at(DVec2::new(WALLS_U + (height - 0.9) / WALL_UNIT, y))
    }
}

#[test]
fn a_doubleshot_legend_lines_the_walls_and_shows_in_stripes_on_the_roof() {
    let export = export(Underside::Hollow);
    let seen = Seen::new(&export, DOUBLE);
    for y in [0.0, 0.3, 1.0] {
        assert_eq!(seen.wall(0.0, y), None, "the rim is the cap's");
        assert_eq!(seen.wall(0.7, y), None, "the rim is the cap's");
        assert_eq!(seen.wall(1.1, y), Some(0));
        assert_eq!(seen.wall(9.0, y), Some(0));
    }
    // From side to side: five stripes of the cap's plastic, from front to back.
    let across = |y: f64| -> Vec<Option<usize>> {
        let bands = (0..11).map(|band| (f64::from(band) + 0.5) / 11.0);
        bands.map(|x| seen.roof(x, y)).collect()
    };
    let stripes: Vec<_> = (0..11).map(|band| (band % 2 == 0).then_some(0)).collect();
    assert_eq!(across(0.02), stripes);
    assert_eq!(across(0.98), stripes);

    // On a wide cap they run from side to side.
    let seen = Seen::new(&export, WIDE);
    let along: Vec<_> = [0.02, 0.5, 0.98].map(|x| seen.roof(x, 1.5 / 11.0)).into();
    assert_eq!(along, [None; 3]);
    assert_eq!(seen.roof(0.5, 0.5 / 11.0), Some(0));
    // An Enter is long from front to back, although it is wider than that.
    let seen = Seen::new(&export, ENTER);
    assert_eq!(seen.roof(1.5 / 11.0, 0.02), None);
    assert_eq!(seen.roof(1.5 / 11.0, 0.98), None);
}

#[test]
fn only_what_is_moulded_shows_inside() {
    let export = export(Underside::Hollow);
    let caps = caps(&export.manifest);
    for cap in [PRINTED, BLANK, RELEG] {
        assert_eq!(caps[cap].underside_uv, None, "{}", caps[cap].name);
    }
    // The sublegend is another colour, so it is printed, and leaves all of it to the legend.
    let seen = Seen::new(&export, SUB_PRINTED);
    assert_eq!([0.1, 0.9].map(|y| seen.wall(3.0, y)), [Some(0); 2]);
    // Two inks of one colour are one plastic.
    let seen = Seen::new(&export, ONE_COLOUR);
    assert_eq!([0.1, 0.9].map(|y| seen.wall(3.0, y)), [Some(0); 2]);
}

#[test]
fn plastics_of_two_colours_share_the_inside_as_they_lie_on_the_top() {
    let export = export(Underside::Hollow);
    // The sublegend is at the back.
    let seen = Seen::new(&export, TWO_PLASTICS);
    assert_eq!(
        [0.0, 0.45, 0.55, 1.0].map(|y| seen.wall(3.0, y)),
        [Some(0), Some(0), Some(1), Some(1)]
    );
    // Half way across is a stripe of the cap's, and beside it are both plastics.
    assert_eq!([0.4, 0.6].map(|y| seen.roof(5.5 / 11.0, y)), [None; 2]);
    assert_eq!(
        [0.4, 0.6].map(|y| seen.roof(4.5 / 11.0, y)),
        [Some(0), Some(1)]
    );
}

#[test]
fn a_novelty_has_the_plastics_of_its_own_inks() {
    let export = export(Underside::Hollow);
    let cap = &caps(&export.manifest)[NOVELTY];
    let inks = cap.inks.as_ref().unwrap();
    let is_moulded = inks.sub.process.as_str() == "doubleshot";
    assert_eq!(cap.underside_uv.is_some(), is_moulded);
}

#[test]
fn caps_with_the_same_plastics_share_a_drawing() {
    let export = export(Underside::Hollow);
    let caps = caps(&export.manifest);
    let place = |cap: usize| caps[cap].underside_uv.unwrap();
    assert_eq!(place(DOUBLE), place(ONE_COLOUR));
    assert_eq!(place(DOUBLE), place(ENTER));
    let drawings: BTreeSet<_> = caps
        .iter()
        .filter_map(|cap| Some(cap.underside_uv?.atlas.map(f64::to_bits)))
        .collect();
    assert!(drawings.len() <= 4, "{} drawings", drawings.len());
}

#[test]
fn the_mask_is_where_the_uvs_of_the_mesh_are() {
    let export = export(Underside::Hollow);
    for cap in [DOUBLE, WIDE, ENTER] {
        let seen = Seen::new(&export, cap);
        let spec: CapSpec = seen.cap.mesh.parse().unwrap();
        let mesh = mesh::of(&spec, Underside::Hollow, Detail::Normal).unwrap();
        let mut found = BTreeSet::new();
        for triangle in mesh.triangles() {
            let corners = triangle.corners.map(|c| mesh.corners[c as usize]);
            if corners[0].uv.x < 1.5 {
                continue;
            }
            let uv = corners.iter().map(|c| c.uv).sum::<DVec2>() / 3.0;
            let at = triangle.corners.map(|c| mesh.position(c));
            let at = at.into_iter().sum::<DVec3>() / 3.0;
            let plastic = seen.at(uv);
            // Away from the line between rim and lining, which the edge's blur moves a little.
            if uv.x > WALLS_U - 0.4 && (at.z - 0.9).abs() > 0.05 {
                assert_eq!(plastic.is_some(), at.z > 0.9, "{spec} at {at}");
            }
            found.insert(plastic);
        }
        assert_eq!(found, BTreeSet::from([None, Some(0)]), "{spec}");
    }
}

#[test]
fn without_undersides_nothing_of_it_is_there() {
    let (closed, hollow) = (export(Underside::Closed), export(Underside::Hollow));
    let file = |export: &Export, name: &str| {
        let file = export.files.iter().find(|file| file.name == name).unwrap();
        file.bytes.clone()
    };
    let text = String::from_utf8(file(&closed, MANIFEST_FILE)).unwrap();
    assert!(!text.contains("underside"));
    assert_ne!(file(&closed, CAPS_FILE), file(&hollow, CAPS_FILE));
    // Legends, places and cameras are the same, only the atlas may be packed differently.
    for (cap, same) in caps(&closed.manifest).iter().zip(caps(&hollow.manifest)) {
        assert_eq!(
            (
                &cap.name,
                &cap.mesh,
                cap.matrix,
                cap.legend_uv.map(|uv| uv.cap)
            ),
            (
                &same.name,
                &same.mesh,
                same.matrix,
                same.legend_uv.map(|uv| uv.cap)
            )
        );
    }
    assert_eq!(
        closed.manifest.kit_sheet.unwrap().cameras,
        hollow.manifest.kit_sheet.unwrap().cameras
    );
}
