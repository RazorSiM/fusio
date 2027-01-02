//! Bodies round layouts, the example boards' and made-up ones: a sound solid that no cap touches
//! and that stands flat on the desk, whatever its designer does to its numbers.

use std::collections::{BTreeMap, BTreeSet};

use fusio_core::kit::footprint::{Footprint, Spare};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::body::{
    ANGLES, Body, Design, Edge, Obstacle, Outline, Plan, obstacles, outlines,
};
use fusio_core::layout::halves::Halves;
use fusio_core::layout::model::Layout;
use fusio_core::layout::stand::{PITCH, SEAT};
use fusio_core::mesh::export::gltf::Document;
use fusio_core::mesh::{self, CapMesh, Detail};
use fusio_core::profile::spec::CapSpec;
use fusio_core::profile::{CapShape, ProfileId, SculptRow};
use fusio_core::schema::{CaseEntry, CaseOptions, LayoutFile, SchemaVersion, SeatEntry};
use glam::{DAffine3, DVec2, DVec3};
use manifold3d::{CrossSection, JoinType, Manifold};
use rayon::prelude::*;
use serde_json::Value;

mod body_checks;

/// How far a switch lets its cap down, in mm.
const TRAVEL: f64 = 4.0;

fn hhkb() -> Layout {
    Layout::load(&"example:hhkb-7u".parse().unwrap(), ProfileId::Cherry).unwrap()
}

/// A key by its place and size.
fn key(x: f64, y: f64, w: f64, h: f64) -> SeatEntry {
    let row = [SculptRow::R1, SculptRow::R2, SculptRow::R3, SculptRow::R4];
    let mut seat = SeatEntry::new(x, y, row[(y as usize).min(3)], "A");
    (seat.w, seat.h) = (w, h);
    seat
}

/// Keys side by side from a place on, by their widths. A negative one is a gap.
fn row(x: f64, y: f64, widths: &[f64]) -> Vec<SeatEntry> {
    let mut x = x;
    let mut keys = Vec::new();
    for width in widths {
        if *width > 0.0 {
            keys.push(key(x, y, *width, 1.0));
        }
        x += width.abs();
    }
    keys
}

/// Rows of single keys.
fn block(x: f64, y: f64, across: usize, down: usize) -> Vec<SeatEntry> {
    let rows = (0..down).flat_map(|n| row(x, y + n as f64, &vec![1.0; across]));
    rows.collect()
}

/// So many single keys between two others.
fn between(first: f64, singles: usize, last: f64) -> Vec<f64> {
    [vec![first], vec![1.0; singles], vec![last]].concat()
}

const ANSI: [f64; 8] = [1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25];
const WINKEYLESS: [f64; 7] = [1.5, -1.0, 1.5, 7.0, 1.5, -1.0, 1.5];

/// The five rows of a 60% keyboard, from a height on.
fn sixty(y: f64, last: &[f64]) -> Vec<SeatEntry> {
    let rows = [
        between(1.0, 12, 2.0),
        between(1.5, 12, 1.5),
        between(1.75, 11, 2.25),
        between(2.25, 10, 2.75),
        last.to_vec(),
    ];
    let rows = rows.iter().zip(0..);
    rows.flat_map(|(widths, n)| row(0.0, y + f64::from(n), widths))
        .collect()
}

/// The same with an ISO Enter, which reaches over two rows, and one more key at its left.
fn iso(y: f64) -> Vec<SeatEntry> {
    let rows = [
        between(1.0, 12, 2.0),
        between(1.5, 11, 1.0),
        between(1.75, 11, 1.0),
        [vec![1.25], vec![1.0; 11], vec![2.75]].concat(),
        ANSI.to_vec(),
    ];
    let rows = rows.iter().zip(0..);
    let mut keys: Vec<_> = rows
        .flat_map(|(widths, n)| row(0.0, y + f64::from(n), widths))
        .collect();
    let mut enter = key(13.5, y + 1.0, 1.5, 2.0);
    enter.shape = Some(CapShape::Iso);
    keys.push(enter);
    keys
}

/// What a tenkeyless keyboard has round its 60% block: the F row, and the keys at the right.
fn tenkeyless(mut keys: Vec<SeatEntry>) -> Vec<SeatEntry> {
    let four = [1.0; 4];
    keys.extend(row(0.0, 0.0, &[1.0]));
    for x in [2.0, 6.5, 11.0] {
        keys.extend(row(x, 0.0, &four));
    }
    keys.extend(block(15.25, 0.0, 3, 1));
    keys.extend(block(15.25, 1.25, 3, 2));
    keys.extend(row(16.25, 4.25, &[1.0]));
    keys.extend(block(15.25, 5.25, 3, 1));
    keys
}

/// Turn keys about a place, by degrees clockwise.
fn turned(mut keys: Vec<SeatEntry>, [x, y]: [f64; 2], degrees: f64) -> Vec<SeatEntry> {
    for key in &mut keys {
        (key.rx, key.ry, key.rotation_deg) = (x, y, degrees);
    }
    keys
}

/// A keyboard like an Alice: two blocks that lean away from each other by 12 degrees, and a straight
/// one at each side.
fn alice() -> Vec<SeatEntry> {
    /// How far a row starts further to the left than the one before.
    const STEP: f64 = 0.2;
    /// The back left corner of the turned block, before it is turned about it.
    const CORNER: [f64; 2] = [3.9, 0.0];
    /// The right edge of the right half: the thumb keys of the two are 0.45 units apart.
    const WIDTH: f64 = 16.86;
    let straight: [&[f64]; 5] = [&[1.0; 3], &[1.5, 1.0], &[1.75, 1.0], &[2.25, 1.0], &[1.5]];
    let mut left = Vec::new();
    for (widths, n) in straight.iter().zip(0..) {
        let from = (0.6 - STEP * f64::from(n)).max(0.0);
        left.extend(row(from, 0.4 + f64::from(n), widths));
    }
    let slanted: [(f64, &[f64]); 5] = [
        (0.5, &[1.0; 4]),
        (0.0, &[1.0; 4]),
        (0.25, &[1.0; 4]),
        (0.75, &[1.0; 4]),
        (0.75, &[1.5, 2.0, 1.0]),
    ];
    let [x, y] = CORNER;
    let rows = slanted.iter().zip(0..);
    let rows = rows.flat_map(|((from, widths), n)| row(x + from, y + f64::from(n), widths));
    left.extend(turned(rows.collect(), CORNER, 12.0));
    let right = left.clone().into_iter().map(|mut key| {
        key.x = WIDTH - key.x - key.w;
        (key.rx, key.rotation_deg) = (WIDTH - key.rx, -key.rotation_deg);
        key
    });
    let right: Vec<_> = right.collect();
    [left, right].concat()
}

/// Numbers that happen to be between two others: the same ones for the same seed.
fn numbers(seed: u64) -> impl FnMut(f64, f64) -> f64 {
    let mut state = seed;
    let mut between = move |least: f64, most: f64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        least + (most - least) * (state >> 33) as f64 / f64::from(1_u32 << 31)
    };
    // The first numbers of seeds that are close are close as well.
    for _ in 0..4 {
        between(0.0, 1.0);
    }
    between
}

/// Two turned blocks between two straight ones, by an angle from 0 to 20 degrees, wherever they
/// happen to be: the same ones for the same number. Keys that would lie on others are left out.
fn scattered(seed: u64) -> Layout {
    let mut between = numbers(seed);
    let angle = between(0.0, 20.0);
    let blocks = [
        ([0.0, 0.0], 0.0, [3, 4]),
        ([between(4.0, 6.5), between(-1.0, 1.0)], angle, [4, 5]),
        ([between(10.0, 13.0), between(0.0, 2.0)], -angle, [4, 5]),
        ([between(16.0, 18.0), between(-1.0, 1.0)], 0.0, [3, 4]),
    ];
    let mut keys = Vec::new();
    for ([x, y], angle, [across, down]) in blocks {
        for n in 0..down {
            let from = x + between(0.0, 4.0).floor() / 4.0;
            let row = block(from, y + n as f64, across, 1);
            keys.extend(turned(row, [x, y], angle));
        }
    }
    let seats = side_by_side(keys);
    layout(&format!("{seed}, turned by {angle:.2}"), seats)
}

/// The keys that do not lie on one before them.
fn side_by_side(keys: Vec<SeatEntry>) -> Vec<SeatEntry> {
    let mut footprints: Vec<Footprint> = Vec::new();
    let mut kept = Vec::new();
    for key in keys {
        let found = footprint(&key);
        if !footprints
            .iter()
            .any(|other| other.overlaps(&found, Spare::ON_KEYBOARD))
        {
            footprints.push(found);
            kept.push(key);
        }
    }
    kept
}

fn footprint(key: &SeatEntry) -> Footprint {
    layout("one of many", vec![key.clone()]).seats[0].footprint()
}

/// The same keys as seen in a mirror.
fn mirrored(keys: &[SeatEntry]) -> Vec<SeatEntry> {
    let keys = keys.iter().cloned().map(|mut key| {
        key.x = -key.x - key.w;
        (key.rx, key.rotation_deg) = (-key.rx, -key.rotation_deg);
        key
    });
    keys.collect()
}

/// A file with a case round each of two halves, whose keys are so many units apart where they are
/// nearest to each other.
fn split_file(name: &str, left: &[SeatEntry], right: &[SeatEntry], apart: f64) -> LayoutFile {
    let corners = [left, right].concat();
    let corners: Vec<Vec<DVec2>> = corners
        .iter()
        .map(|key| {
            let cells: Vec<_> = footprint(key).cells().collect();
            let corners = cells.concat().into_iter();
            corners.map(|at| DVec2::new(at.x, at.y)).collect()
        })
        .collect();
    let sides = [0..left.len(), left.len()..corners.len()];
    let gap = Halves::of(&corners, sides.map(Iterator::collect)).gap;
    let right = right.iter().cloned().map(|mut key| {
        key.x += apart - gap;
        key.rx += apart - gap;
        key
    });
    LayoutFile {
        schema: None,
        schema_version: SchemaVersion,
        name: name.to_owned(),
        typing_angle_deg: Design::default().typing_angle_deg,
        case: Some(CaseEntry::Made(CaseOptions {
            colour: None,
            split: true,
        })),
        seats: left.iter().cloned().chain(right).collect(),
    }
}

fn split(name: &str, left: &[SeatEntry], right: &[SeatEntry], apart: f64) -> Layout {
    let file = split_file(name, left, right, apart);
    Layout::new(&file, name, ProfileId::Cherry).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// The left half of a keyboard with columns that are a little further up or down, and thumb keys
/// that are turned more and more.
fn columns_with_thumbs() -> Vec<SeatEntry> {
    let columns = [0.375, 0.25, 0.0, 0.125, 0.25].iter().zip(0..);
    let columns = columns.flat_map(|(y, x)| block(f64::from(x), *y, 1, 3));
    let thumbs = [([2.75, 3.3], 0.0), ([3.8, 3.35], 15.0), ([4.95, 3.6], 30.0)];
    let thumbs = thumbs
        .into_iter()
        .flat_map(|([x, y], degrees)| turned(vec![key(x, y, 1.0, 1.0)], [x, y + 1.0], degrees));
    columns.chain(thumbs).collect()
}

/// The two parts of a 60% keyboard that is cut between T and Y.
fn sixty_in_two() -> [Vec<SeatEntry>; 2] {
    let last = [1.25, 1.25, 1.25, 2.25, -0.25, 2.75, 1.25, 1.25, 1.25, 1.25];
    let ends = [7.0, 6.5, 6.75, 7.25, 6.25];
    let keys = sixty(0.0, &last).into_iter();
    let (left, right) = keys.partition(|key| key.x + 0.01 < ends[key.y as usize]);
    [left, right]
}

/// Half of a keyboard as it happens to be: columns up and down, or rows that start anywhere, and
/// some thumb keys of several sizes that are turned from 0 to 40 degrees.
fn random_half(between: &mut impl FnMut(f64, f64) -> f64) -> Vec<SeatEntry> {
    let mut whole = |least: usize, most: usize| between(least as f64, most as f64 + 1.0) as usize;
    let (across, down) = (whole(3, 7), whole(2, 5));
    let mut keys = Vec::new();
    if whole(0, 2) == 0 {
        for y in 0..down {
            let first = 1.0 + 0.25 * whole(0, 5) as f64;
            keys.extend(row(
                0.0,
                y as f64,
                &[vec![first], vec![1.0; across]].concat(),
            ));
        }
    } else {
        for x in 0..across {
            let from = 0.125 * whole(0, 5) as f64;
            keys.extend(block(x as f64, from, 1, down));
        }
    }
    let thumbs = whole(0, 4);
    let mut at = [
        across as f64 - between(0.0, 3.0),
        down as f64 + between(0.6, 1.0),
    ];
    let mut degrees = 0.0;
    for _ in 0..thumbs {
        let sizes = [[1.0, 1.0], [1.5, 1.0], [1.0, 1.5], [2.0, 1.0]];
        let [w, h] = sizes[between(0.0, 4.0) as usize];
        // About its front left corner, so that it turns away from the one before.
        let thumb = vec![key(at[0], at[1], w, h)];
        let thumb = turned(thumb, [at[0], at[1] + h], degrees);
        let count = keys.len();
        keys = side_by_side([keys, thumb].concat());
        if keys.len() == count {
            // One further out would be far from the others.
            break;
        }
        degrees += between(0.0, 13.0);
        at = [at[0] + w + between(0.0, 0.2), at[1] + between(0.0, 0.4)];
    }
    keys
}

/// Two halves that happen to be alike or not, so far apart.
fn random_split(seed: u64, apart: f64) -> LayoutFile {
    let mut between = numbers(seed);
    let name = format!("split {seed}");
    let left = random_half(&mut between);
    if !seed.is_multiple_of(3) {
        return split_file(&name, &left, &mirrored(&left), apart);
    }
    loop {
        let right = random_half(&mut between);
        let file = split_file(&name, &left, &mirrored(&right), apart);
        let (left, right) = file.seats.split_at(left.len());
        let ends = |keys: &[SeatEntry]| {
            let boxes = keys.iter().map(|key| footprint(key).bounds());
            boxes.fold([f64::MAX, f64::MIN], |[from, to], own| {
                [from.min(own.x0), to.max(own.x1)]
            })
        };
        let ([_, middle], [other, end]) = (ends(left), ends(right));
        // No half is much wider than the other, or goes on below it.
        if other > middle && (0.75..1.33).contains(&(middle / (end - other))) {
            return file;
        }
    }
}

fn layout(name: &str, seats: Vec<SeatEntry>) -> Layout {
    let file = LayoutFile {
        schema: None,
        schema_version: SchemaVersion,
        name: name.to_owned(),
        typing_angle_deg: Design::default().typing_angle_deg,
        case: None,
        seats,
    };
    Layout::new(&file, name, ProfileId::Cherry).unwrap()
}

/// The example boards and one made-up layout of each kind, with how many openings and islands the
/// body round it has.
fn layouts() -> Vec<(Layout, usize, usize)> {
    let mut gapped = sixty(0.0, &ANSI);
    gapped.extend(block(15.25, 0.0, 1, 5));
    let mut full = tenkeyless(sixty(1.25, &ANSI));
    full.extend(block(18.5, 1.25, 4, 1));
    full.extend(block(18.5, 2.25, 3, 3));
    full.extend(row(18.5, 5.25, &[2.0, 1.0]));
    full.extend([key(21.5, 2.25, 1.0, 2.0), key(21.5, 4.25, 1.0, 2.0)]);
    // Pieces of body between keys: a quarter unit, a whole one, and a quarter between wide keys.
    let pieces = [
        row(0.0, 0.0, &[1.0; 7]),
        row(0.0, 1.0, &[1.0, -0.25, 1.0, 1.0, -1.0, 1.0, 1.0, 0.75]),
        row(0.0, 2.0, &[1.0; 7]),
        vec![key(0.0, 3.0, 3.0, 1.0), key(3.25, 3.0, 3.75, 1.0)],
        row(0.0, 4.0, &[1.0; 7]),
    ];
    // A whole unit of body round a key, which goes too: an island has no key within.
    let mut nested = [row(0.0, 0.0, &[1.0; 5]), row(0.0, 4.0, &[1.0; 5])].concat();
    nested.extend(block(0.0, 1.0, 1, 3));
    nested.extend(block(4.0, 1.0, 1, 3));
    nested.push(key(2.0, 2.0, 1.0, 1.0));
    // Corners of three openings in line, where cutting the level top into triangles is hard.
    let mut in_line = row(1.0, 0.0, &[1.0]);
    in_line.extend(row(1.0, 1.25, &[1.0]));
    in_line.extend(block(1.0, 2.5, 1, 3));
    in_line.push(key(1.0, 5.5, 1.0, 2.0));
    in_line.push(key(0.0, 6.5, 1.0, 1.0));
    // Columns that are a little further up or down, by less and by more than what gets a step.
    let stagger = [0.1, 0.05, 0.0, 0.02, 0.15, 0.125];
    let columns = stagger.iter().zip(0..);
    let columns = columns.flat_map(|(y, x)| block(f64::from(x), *y, 1, 3));

    // Two keys that stand cornerwise, with no more than a neck of body between them.
    let cornerwise = vec![key(0.0, 0.0, 1.0, 1.0), key(1.04, 1.04, 1.0, 1.0)];

    let made_up = [
        ("60", sixty(0.0, &ANSI), 1, 0),
        ("winkeyless 60", sixty(0.0, &WINKEYLESS), 1, 0),
        ("65 with a gap", gapped, 2, 0),
        ("tenkeyless", tenkeyless(sixty(1.25, &ANSI)), 8, 0),
        ("ISO tenkeyless", tenkeyless(iso(1.25)), 8, 0),
        ("full size", full, 9, 0),
        ("ortho 4x12", block(0.0, 0.0, 12, 4), 1, 0),
        ("body between keys", pieces.concat(), 1, 3),
        ("a key within body", nested, 1, 0),
        ("openings in line", in_line, 3, 0),
        ("staggered columns", columns.collect(), 1, 0),
        ("cornerwise", cornerwise, 1, 0),
        ("like an Alice", alice(), 2, 0),
        ("one key", block(0.0, 0.0, 1, 1), 1, 0),
        ("2x2", block(0.0, 0.0, 2, 2), 1, 0),
    ];
    let made_up = made_up
        .into_iter()
        .map(|(name, seats, openings, islands)| (layout(name, seats), openings, islands));
    let openings = |board: ExampleBoard| match board {
        ExampleBoard::SeventyFiveAnsi
        | ExampleBoard::SeventyFiveIso
        | ExampleBoard::SeventyFiveWkl
        | ExampleBoard::TklF13Ansi
        | ExampleBoard::TklF13Wkl
        | ExampleBoard::TklF13Iso
        | ExampleBoard::FullAnsi
        | ExampleBoard::FullIso => (9, 0),
        ExampleBoard::TklAnsi
        | ExampleBoard::TklIso
        | ExampleBoard::TklTsangan
        | ExampleBoard::TklWkl
        | ExampleBoard::Compact1800
        | ExampleBoard::Compact1800Iso
        | ExampleBoard::Compact1800Southpaw => (8, 0),
        // One for each half, and one for the arrows. The islands are beside the column, and on the
        // ISO one beside the Enter. Split 4x6 has an island on each half behind its thumb cluster.
        ExampleBoard::Alice | ExampleBoard::AliceSplitBs | ExampleBoard::Split4x6 => (2, 2),
        ExampleBoard::AliceArrows | ExampleBoard::AliceArrowsIso => (3, 1),
        ExampleBoard::Alice75 => (7, 1),
        ExampleBoard::TklFrl => (3, 0),
        ExampleBoard::SixtyFiveXt
        | ExampleBoard::Split3x6
        | ExampleBoard::Split3x5
        | ExampleBoard::Split4x6Splay
        | ExampleBoard::SplitThumb76
        | ExampleBoard::SplitOrtho4x12
        | ExampleBoard::Split60Staggered
        | ExampleBoard::Split65Staggered => (2, 0),
        _ => (1, 0),
    };
    let examples = ExampleBoard::ALL.iter().map(|&board| {
        let layout = Layout::new(&board.layout(), "example", ProfileId::Cherry);
        let (openings, islands) = openings(board);
        (layout.unwrap(), openings, islands)
    });
    // As far apart as the widest body of `any_number_can_be_tuned` needs.
    let thumbs = columns_with_thumbs();
    let [left, right] = sixty_in_two();
    let splits = [
        (
            split("columns in two", &thumbs, &mirrored(&thumbs), 2.6),
            2,
            0,
        ),
        (split("a 60 in two", &left, &right, 2.6), 2, 0),
    ];
    examples.chain(made_up).chain(splits).collect()
}

fn solid(mesh: &CapMesh, matrix: DAffine3) -> Manifold {
    let points = mesh.positions.iter();
    let points: Vec<f64> = points
        .flat_map(|p| matrix.transform_point3(*p).to_array())
        .collect();
    let triangles = mesh.triangles().into_iter();
    let triangles: Vec<u64> = triangles
        .flat_map(|t| t.corners.map(|c| mesh.corners[c as usize].vertex.into()))
        .collect();
    let solid = Manifold::from_mesh_f64(&points, 3, &triangles).unwrap();
    solid.status().unwrap();
    solid
}

/// Every cap of a layout on its seat, in the plate's frame, let down by `pressed`.
fn caps(layout: &Layout, pressed: f64) -> Vec<(String, Manifold)> {
    // Many seats have the same cap.
    let kinds: BTreeSet<CapSpec> = layout.seats.iter().map(|seat| seat.cap).collect();
    let resolved: Vec<_> = kinds.iter().map(CapSpec::resolve).collect();
    let meshes = mesh::build_all(&resolved, Detail::Normal).into_iter();
    let solids = meshes.map(|mesh| solid(&mesh.unwrap(), DAffine3::IDENTITY));
    let solids: BTreeMap<_, _> = kinds.into_iter().zip(solids).collect();
    let down = DAffine3::from_translation(DVec3::NEG_Z * pressed);
    let caps = layout.seats.iter().map(|seat| {
        let to_seat = down * seat.on_plate();
        let cap = solids[&seat.cap].transform(&to_seat.to_cols_array());
        assert!(cap.volume() > 100.0);
        (seat.id.clone(), cap)
    });
    caps.collect()
}

/// A layout's body and its outlines, with the layout at the design's angle.
fn body(layout: &mut Layout, design: &Design) -> (Body, Vec<Outline>) {
    layout.typing_angle_deg = design.typing_angle_deg;
    let body = Body::new(layout, design).unwrap();
    (body, outlines(layout, design).unwrap())
}

/// Check that a body stands on the whole of its base, and holds the switches: their pins end within
/// it, over at least a millimetre of floor.
fn stands_flat(name: &str, body: &Body, layout: &Layout, design: &Design) {
    let stand = layout.stand(body.points());
    let points: Vec<DVec3> = body.points().map(|p| stand.transform_point3(p)).collect();
    let box_of = |points: &mut dyn Iterator<Item = &DVec3>| {
        points.fold([DVec3::INFINITY, DVec3::NEG_INFINITY], |[min, max], p| {
            [min.min(*p), max.max(*p)]
        })
    };
    let [least, most] = box_of(&mut points.iter());
    assert!(least.z.abs() < 1e-9, "{name}");
    let [front, back] = box_of(&mut points.iter().filter(|p| p.z < 1e-9));
    let (base, all) = (back - front, most - least);
    // The walls and the plinth's inset take more of a small body.
    let narrower = 2.0 * (design.plinth_inset + 12.5);
    let least = |share: f64, of: f64| (share * of).min(of - narrower);
    assert!(
        base.x > least(0.8, all.x) && base.y > least(0.6, all.y),
        "{name}: {base} of {all}"
    );
    let floor = design.plinth_height + 1.0 - 1e-9;
    for pin in layout.pins() {
        let height = stand.transform_point3(pin).z;
        assert!(height > floor, "{name}: a pin ends at {height}");
    }
}

/// How many pieces the body round a layout's keys has.
fn pieces(layout: &Layout) -> usize {
    1 + usize::from(layout.case.is_some_and(|case| case.split))
}

#[test]
fn every_layout_has_a_sound_body() {
    for (mut layout, openings, islands) in layouts() {
        let name = layout.name.clone();
        for angle in [6.0, *ANGLES.start(), 2.5, 11.0, *ANGLES.end()] {
            let design = Design {
                typing_angle_deg: angle,
                ..Design::default()
            };
            let (body, outlines) = body(&mut layout, &design);
            assert_eq!(outlines.len(), pieces(&layout), "{name}");
            let openings_of = outlines.iter().flat_map(|outline| &outline.openings);
            let pieces = openings_of.map(|opening| opening.islands.len());
            assert_eq!(pieces.clone().count(), openings, "{name}");
            assert_eq!(pieces.sum::<usize>(), islands, "{name}");

            body_checks::check(&name, &body, &outlines, &design);
            stands_flat(&name, &body, &layout, &design);
            assert!(body.mesh().triangles().len() < 40_000, "{name}");
            // It hides the feet of the caps.
            let [_, highest] = body.mesh().bounds();
            assert!(highest.z > SEAT + 1.0, "{name}: it is {highest} high");
            // A drawing of it has the same edges.
            let plan = Plan::new(&layout, &design).unwrap();
            let of_outlines: Vec<Plan> = outlines.iter().map(Plan::of).collect();
            assert_eq!(plan, of_outlines, "{name}");
        }
    }
}

#[test]
fn every_example_board_has_a_sound_body_and_clearance_in_sa() {
    let design = Design::default();
    for &board in ExampleBoard::ALL {
        let mut layout = Layout::new(&board.layout(), "example", ProfileId::Sa).unwrap();
        let (body, outlines) = body(&mut layout, &design);
        let name = format!("{} (SA)", layout.name);
        assert_eq!(outlines.len(), pieces(&layout), "{name}");
        body_checks::check(&name, &body, &outlines, &design);
        stands_flat(&name, &body, &layout, &design);
        feet_have_room(&layout, &body, &design);
        for at_a_wall in caps_have_room(&layout, &body, &design) {
            assert!(at_a_wall > 0, "{name}");
        }
    }
}

#[test]
fn no_cap_touches_its_body_pressed_or_not() {
    let design = Design::default();
    for (mut layout, _, _) in layouts() {
        let (body, _) = body(&mut layout, &design);
        for at_a_wall in caps_have_room(&layout, &body, &design) {
            assert!(at_a_wall > 0, "{}", layout.name);
            if layout.name == "HHKB 7u" {
                assert_eq!(layout.seats.len(), 60);
                // All of the first and the last row, the ends of the others, and the right Shift,
                // which is partly behind a block.
                assert_eq!(at_a_wall, 15 + 5 + 3 * 2 + 1);
            }
        }
    }
}

/// Check that the feet of the caps do not come near the body, neither pressed nor not: from above,
/// at the heights that they are at then. No cap is wider further up.
fn feet_have_room(layout: &Layout, body: &Body, design: &Design) {
    /// The radius of a foot's corners.
    const CORNER: f64 = 0.38;
    let grown = |shape: &CrossSection, by, join| shape.offset(by, join, 4.0, 64);
    let feet = layout.seats.iter().map(|seat| {
        let corners = seat.cap.footprint().into_iter();
        let corners = corners.map(|at| seat.on_plate().transform_point3(at.extend(0.0)));
        let corners: Vec<[f64; 2]> = corners.map(|at| [at.x, at.y]).collect();
        let foot = CrossSection::from_simple_polygon(&corners);
        assert!(!foot.is_empty());
        let round = CORNER + design.clearance - 0.02;
        grown(
            &grown(&foot, -CORNER, JoinType::Miter),
            round,
            JoinType::Round,
        )
    });
    let feet = CrossSection::batch_union(&feet.collect::<Vec<_>>());
    let body = solid(body.mesh(), DAffine3::IDENTITY);
    for height in [SEAT, SEAT - TRAVEL] {
        let near = body.slice_to_cross_section(height).intersection(&feet);
        assert!(near.area() < 1e-6, "{}: {:?}", layout.name, near.bounds());
    }
}

/// Check that no cap comes near the body, neither pressed nor not. Returns how many are as near to
/// a wall as they are meant to be, for both.
fn caps_have_room(layout: &Layout, body: &Body, design: &Design) -> [usize; 2] {
    let body = solid(body.mesh(), DAffine3::IDENTITY);
    [0.0, TRAVEL].map(|pressed| {
        let caps = caps(layout, pressed).into_par_iter();
        let at_a_wall = caps.filter(|(cap, solid)| {
            let name = format!("{cap} of {}, {pressed} down", layout.name);
            let shared = body.intersection(solid);
            assert!(shared.is_empty() && shared.volume() == 0.0, "{name}");
            let gap = body.min_gap(solid, 3.0);
            assert!(gap > design.clearance - 0.02, "{name}: {gap}");
            gap < design.clearance + 1e-3
        });
        at_a_wall.count()
    })
}

#[test]
fn the_example_board_has_caps_of_all_rows_and_is_as_fine_as_ever() {
    let mut layout = hhkb();
    let rows: BTreeSet<SculptRow> = layout.seats.iter().map(|seat| seat.cap.row()).collect();
    let rows = rows.iter().map(ToString::to_string);
    assert!(rows.eq(["R1", "R2", "R3", "R4"]));

    let design = Design::default();
    let (body, _) = body(&mut layout, &design);
    let mesh = body.mesh();
    assert!(mesh.triangles().len() < 10_000);
    let stand = layout.stand(body.points());
    let mut folds = [0; 3];
    for edge in mesh.sharp_edges() {
        let on_plate = edge.map(|vertex| mesh.positions[vertex as usize]);
        let height = stand.transform_point3(on_plate[0]).z;
        let at = if on_plate[0].z == 0.0 {
            0
        } else if (height - design.plinth_height).abs() < 1e-9 {
            1
        } else {
            2
        };
        folds[at] += 1;
    }
    let round_field = 8 * (8 + 1);
    let round_body = 4 * (16 + 1);
    assert_eq!(folds, [round_field, round_body, round_body]);
}

/// How high the desk leaves the upper front edge of a body, less what the bevel takes.
fn front_height(layout: &Layout, body: &Body) -> f64 {
    let stand = layout.stand(body.points());
    let front = body.points().map(|p| stand.transform_point3(p));
    let front = front.filter(|p| p.z > 1.0);
    front.min_by(|a, b| a.y.total_cmp(&b.y)).unwrap().z
}

#[test]
fn the_front_is_as_high_as_the_design_says_or_as_the_switches_need() {
    let design = Design::default();
    let mut layout = hhkb();
    let (usual, _) = body(&mut layout, &design);
    let below = design.front_height - front_height(&layout, &usual);
    assert!(
        below > 0.0 && below < design.top_edge.height + design.top_edge.softness,
        "{below}"
    );
    // Lower it by half a millimetre, and a pin has a millimetre of floor left. No design gets the
    // front lower than that.
    let lowest = [17.5, 10.0].map(|front_height| {
        let design = Design {
            front_height,
            ..design
        };
        let (body, _) = body(&mut layout, &design);
        let stand = layout.stand(body.points());
        let pins = layout.pins().map(|pin| stand.transform_point3(pin).z);
        let least = pins.into_iter().fold(f64::MAX, f64::min);
        assert!((least - design.plinth_height - 1.0).abs() < 1e-9, "{least}");
        self::front_height(&layout, &body)
    });
    assert!((lowest[0] - lowest[1]).abs() < 1e-9);
}

#[test]
fn a_layout_has_a_body_unless_it_leans_too_far() {
    let design = Design::default();
    let has_body = |layout: &Layout| {
        let body = Body::new(layout, &design).is_some();
        assert_eq!(outlines(layout, &design).is_some(), body);
        assert_eq!(Plan::new(layout, &design).is_some(), body);
        body
    };
    let mut layout = hhkb();
    for (angle, expected) in [
        (*ANGLES.start(), true),
        (*ANGLES.end(), true),
        (ANGLES.start() - 0.1, false),
        (ANGLES.end() + 0.1, false),
    ] {
        layout.typing_angle_deg = angle;
        assert_eq!(has_body(&layout), expected, "{angle}");
    }

    layout.typing_angle_deg = 6.0;
    layout.seats.clear();
    assert!(!has_body(&layout));
}

#[test]
fn a_key_that_is_turned_by_a_right_angle_is_straight() {
    let design = Design::default();
    // A key beside others, turned about its middle.
    let beside = |degrees: f64| {
        let key = turned(vec![key(4.0, 1.0, 1.0, 1.0)], [4.5, 1.5], degrees);
        layout("a key turned", [block(0.0, 0.0, 3, 3), key].concat())
    };
    let straight = outlines(&beside(0.0), &design).unwrap();
    for degrees in [90.0, 180.0, 270.0, -90.0, 360.0] {
        let same = outlines(&beside(degrees), &design).unwrap();
        assert_eq!(same, straight, "{degrees}");
    }
    for degrees in [12.0, -1.0, 45.0, 90.5] {
        let other = outlines(&beside(degrees), &design).unwrap();
        assert_ne!(other, straight, "{degrees}");
    }
}

#[test]
fn the_front_of_a_body_follows_turned_keys() {
    let design = Design::default();
    let layout = layout("like an Alice", alice());
    let outlines = outlines(&layout, &design).unwrap();
    let edge = &outlines[0].edge;
    let (min, max) = edge
        .iter()
        .fold((DVec2::MAX, DVec2::MIN), |(min, max), corner| {
            (min.min(corner.at), max.max(corner.at))
        });
    // The back is one straight wall, and so are the sides.
    let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let at_the_back: Vec<_> = edge.iter().filter(|c| same(c.at.y, max.y)).collect();
    let back: Vec<f64> = at_the_back.iter().map(|corner| corner.at.x).collect();
    assert_eq!(back, [max.x, min.x]);
    let of_side = |x: f64| edge.iter().filter(move |c| same(c.at.x, x));
    assert_eq!((of_side(min.x).count(), of_side(max.x).count()), (2, 2));
    // They end 8 mm in front of the keys there. The middle goes as far as the thumb keys.
    let corner = |x: f64| of_side(x).map(|c| c.at.y).fold(f64::MAX, f64::min);
    let front_of_keys = -5.4 * PITCH - 0.325;
    for side in [min.x, max.x] {
        let ahead = front_of_keys - corner(side);
        assert!((7.0..9.0).contains(&ahead), "{ahead}");
        assert!(corner(side) > min.y + 10.0);
    }
    // It has no hollow, and the same corners at both sides.
    let n = edge.len();
    for (i, corner) in edge.iter().enumerate() {
        let [before, after] = [edge[(i + n - 1) % n].at, edge[(i + 1) % n].at];
        assert!((corner.at - before).perp_dot(after - corner.at) > 0.0);
        let mirrored = min.x + max.x - corner.at.x;
        let is_there = edge
            .iter()
            .any(|c| c.at.abs_diff_eq(DVec2::new(mirrored, corner.at.y), 1e-6));
        assert!(is_there, "{}", corner.at);
    }
}

#[test]
fn any_turned_blocks_have_a_sound_body_that_no_cap_touches() {
    (0..200_u32).into_par_iter().for_each(|seed| {
        let mut layout = scattered(seed.into());
        let name = layout.name.clone();
        let design = Design {
            typing_angle_deg: [6.0, *ANGLES.start(), *ANGLES.end()][seed as usize % 3],
            ..Design::default()
        };
        let (body, outlines) = body(&mut layout, &design);
        body_checks::check(&name, &body, &outlines, &design);
        stands_flat(&name, &body, &layout, &design);
        feet_have_room(&layout, &body, &design);
        // That is quick, and the caps themselves say the same.
        if seed % 20 == 0 {
            caps_have_room(&layout, &body, &design);
        }
    });
}

/// How far the two pieces of a body are apart, in millimetres: 5 if it is more.
fn apart(body: &Body) -> f64 {
    let pieces = solid(body.mesh(), DAffine3::IDENTITY).decompose();
    let [one, other] = &pieces[..] else {
        panic!("{} pieces", pieces.len())
    };
    one.min_gap(other, 5.0)
}

#[test]
fn any_split_has_two_sound_bodies_that_no_cap_touches() {
    (0..200_u32).into_par_iter().for_each(|seed| {
        // From where there is always room on. A unit is enough between straight sides.
        let gap = 1.5 + f64::from(seed % 8) / 4.0;
        let file = random_split(seed.into(), gap);
        let layout = Layout::new(&file, "split", ProfileId::Cherry);
        let mut layout = layout.unwrap_or_else(|error| panic!("{seed}: {error}"));
        let name = layout.name.clone();
        let design = Design {
            typing_angle_deg: [6.0, *ANGLES.start(), *ANGLES.end()][seed as usize % 3],
            ..Design::default()
        };
        let (body, outlines) = body(&mut layout, &design);
        assert_eq!(outlines.len(), 2, "{name}");
        body_checks::check(&name, &body, &outlines, &design);
        stands_flat(&name, &body, &layout, &design);
        assert!(apart(&body) > 2.0 - 1e-6, "{name}: {}", apart(&body));
        feet_have_room(&layout, &body, &design);
        if seed % 20 == 0 {
            caps_have_room(&layout, &body, &design);
        }
    });
}

#[test]
fn halves_as_close_as_they_may_be_never_touch() {
    // The walls of the usual design lean in. Those of the others lean out, or are further away.
    let designs: [(&str, Change); 5] = [
        ("the usual design", |_| {}),
        ("a plinth that goes on with leaning walls", |d| {
            (d.side_tuck_deg, d.front_tuck_deg, d.back_tuck_deg) = (-5.0, -6.0, -10.0);
            (d.plinth_height, d.plinth_inset) = (6.0, 0.01);
            d.lower_edge = Edge {
                width: 0.2,
                height: 0.2,
                softness: 0.0,
            };
        }),
        ("walls that lean out", |d| {
            (d.side_tuck_deg, d.front_tuck_deg, d.back_tuck_deg) = (-5.0, -6.0, -10.0);
        }),
        ("a higher body", |d| {
            (d.side_tuck_deg, d.front_height) = (-5.0, 30.0);
        }),
        ("a wide frame", |d| d.side = 20.0),
    ];
    (0..60_u32).into_par_iter().for_each(|seed| {
        for (what, change) in designs {
            for angle in [*ANGLES.start(), 6.0, *ANGLES.end()] {
                let mut design = Design::default();
                change(&mut design);
                design.typing_angle_deg = angle;
                let name = format!("split {seed} with {what} at {angle}");
                // The layout by itself is for the usual design.
                let far = Layout::new(&random_split(seed.into(), 9.0), &name, ProfileId::Cherry);
                let mut far = far.unwrap_or_else(|error| panic!("{name}: {error}"));
                far.typing_angle_deg = angle;
                let moved = |by: f64| {
                    let mut layout = far.clone();
                    let middle = far.bounds().center().x;
                    let right = layout.seats.iter_mut();
                    for seat in right.filter(|seat| seat.rect.center().x > middle) {
                        seat.rect = seat.rect - kurbo::Vec2::new(by, 0.0);
                    }
                    layout
                };
                // Nearly on each other, they say how far they have to move. While they are that close,
                // the keys can seem to part in another place, so that may take several times.
                let mut nearer = 8.7;
                assert!(Body::new(&moved(nearer), &design).is_none(), "{name}");
                while let [obstacle, ..] = obstacles(&moved(nearer), true, &design)[..] {
                    let Obstacle::HalvesTooClose(Some(by)) = obstacle else {
                        panic!("{name}: {obstacle:?}");
                    };
                    assert!(by > 0.0 && nearer > by, "{name}: {by} of {nearer}");
                    nearer -= by;
                }
                let apart = apart(&Body::new(&moved(nearer), &design).unwrap());
                // Lengths to the back are a little shorter on the desk than on the plate, and a
                // rounding is made of short straight pieces.
                let least = 2.0 * angle.to_radians().cos() - 0.01;
                assert!(apart > least, "{name}: {apart}");
            }
        }
    });
}

#[test]
fn halves_that_are_too_close_say_how_far_they_have_to_move() {
    let problem = |file: &LayoutFile| {
        let problems = Layout::new(file, "split", ProfileId::Cherry).unwrap_err();
        let [problem] = &problems.diagnostics[..] else {
            panic!("{problems}")
        };
        assert_eq!(problem.code, "halves-too-close");
        assert_eq!(&*problem.path, "case.split");
        problem.message.clone()
    };
    let thumbs = columns_with_thumbs();
    let columns = [thumbs.clone(), mirrored(&thumbs)];
    for (name, [left, right]) in [("columns", columns), ("a 60 in two", sixty_in_two())] {
        for gap in [0.3, 0.47, 0.62, 0.8, 0.95] {
            let with = |gap: f64| split_file(name, &left, &right, gap);
            let message = problem(&with(gap));
            let (_, by) = message.split_once("another ").unwrap();
            let by: f64 = by.trim_end_matches('u').parse().unwrap();
            // It takes as much, and no more. The walls lean in, so what is left of the bodies is a
            // little further apart than their edges.
            let layout = Layout::new(&with(gap + by), name, ProfileId::Cherry).unwrap();
            let apart = apart(&layout.body().unwrap());
            assert!((2.0..2.6).contains(&apart), "{name}: {apart}");
            problem(&with(gap + by - 0.02));
        }
    }
    // One column has no halves.
    let mut column = split_file("a column", &block(0.0, 0.0, 1, 3), &[], 0.0);
    let message = problem(&column);
    assert!(message.contains("no two halves"), "{message}");
    // Nobody has to have two.
    column.case = None;
    assert!(Layout::new(&column, "", ProfileId::Cherry).is_ok());
}

#[test]
fn a_small_body_is_only_as_round_as_its_leaning_walls_have_room_for() {
    let mut layout = layout("one key", block(0.0, 0.0, 1, 1));
    for typing_angle_deg in [*ANGLES.start(), 6.0, *ANGLES.end()] {
        let design = Design {
            typing_angle_deg,
            corner_radius: 40.0,
            ..Design::default()
        };
        let (body, outlines) = body(&mut layout, &design);
        body_checks::check("a round one", &body, &outlines, &design);
        let edge = &outlines[0].edge;
        let side = edge[0].at.distance(edge[1].at);
        for corner in edge {
            // As good as all of it: the rest is what the walls lose on their way down.
            assert!((0.35 * side..0.45 * side).contains(&corner.radius));
        }
    }
}

/// A change to one number of the design.
type Change = fn(&mut Design);

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "sweeps 34 design parameters across all layouts"
)]
fn any_number_can_be_tuned() {
    let changes: [(&str, Change); 34] = [
        ("typing angle 0", |d| d.typing_angle_deg = 0.0),
        ("typing angle 11", |d| d.typing_angle_deg = 11.0),
        ("front 5", |d| d.front = 5.0),
        ("front 25", |d| d.front = 25.0),
        ("back 5", |d| d.back = 5.0),
        ("back 30", |d| d.back = 30.0),
        ("side 5", |d| d.side = 5.0),
        ("side 20", |d| d.side = 20.0),
        ("corner radius 1", |d| d.corner_radius = 1.0),
        ("corner radius 14", |d| d.corner_radius = 14.0),
        ("front height 16", |d| d.front_height = 16.0),
        ("front height 30", |d| d.front_height = 30.0),
        ("rim 4", |d| d.rim = 4.0),
        ("rim 10", |d| d.rim = 10.0),
        ("front tuck -6", |d| d.front_tuck_deg = -6.0),
        ("front tuck 30", |d| d.front_tuck_deg = 30.0),
        ("back tuck -10", |d| d.back_tuck_deg = -10.0),
        ("back tuck 20", |d| d.back_tuck_deg = 20.0),
        ("side tuck -5", |d| d.side_tuck_deg = -5.0),
        ("side tuck 20", |d| d.side_tuck_deg = 20.0),
        ("no bevels to speak of", |d| {
            let fine = Edge {
                width: 0.2,
                height: 0.2,
                softness: 0.0,
            };
            (d.top_edge, d.lower_edge, d.field_edge) = (fine, fine, fine);
        }),
        ("a wide top edge", |d| {
            d.top_edge = Edge {
                width: 5.0,
                height: 1.0,
                softness: 2.0,
            }
        }),
        ("a round top edge", |d| {
            d.top_edge = Edge {
                width: 3.0,
                height: 3.0,
                softness: 99.0,
            }
        }),
        ("a tall lower edge", |d| {
            d.lower_edge = Edge {
                width: 2.0,
                height: 8.0,
                softness: 5.0,
            }
        }),
        ("a round lower edge", |d| {
            d.lower_edge = Edge {
                width: 4.0,
                height: 4.0,
                softness: 99.0,
            }
        }),
        ("a wide field edge", |d| {
            d.field_edge = Edge {
                width: 0.9,
                height: 1.5,
                softness: 0.3,
            }
        }),
        ("clearance 0.3", |d| d.clearance = 0.3),
        ("clearance 1.5", |d| d.clearance = 1.5),
        ("field radius 0.3", |d| d.field_radius = 0.3),
        ("block radius 4", |d| d.block_radius = 4.0),
        ("plinth height 0.3", |d| d.plinth_height = 0.3),
        ("plinth height 4", |d| d.plinth_height = 4.0),
        ("plinth inset 0.5", |d| d.plinth_inset = 0.5),
        ("plinth inset 12", |d| d.plinth_inset = 12.0),
    ];
    layouts().into_par_iter().for_each(|(mut layout, _, _)| {
        let caps: Vec<Manifold> = caps(&layout, 0.0).into_iter().map(|(_, cap)| cap).collect();
        let caps = Manifold::batch_union(&caps);
        for (change, apply) in changes {
            let mut design = Design::default();
            apply(&mut design);
            let name = format!("{} with {change}", layout.name);
            // There is nothing left of so narrow a plinth.
            if name == "one key with plinth inset 12" {
                continue;
            }
            // The halves of these splits are as far apart as the usual frame needs, and not this one.
            if matches!(
                name.as_str(),
                "Split 3x6 with side 20"
                    | "Split 3x5 with side 20"
                    | "Split 4x6 Splay with side 20"
            ) {
                let found = obstacles(&layout, true, &design);
                assert!(matches!(found[..], [Obstacle::HalvesTooClose(Some(_))]));
                assert!(Body::new(&layout, &design).is_none());
                continue;
            }
            let (body, _) = body(&mut layout, &design);
            assert_eq!(body.mesh().flaws(), [], "{name}");
            let solid = solid(body.mesh(), DAffine3::IDENTITY);
            let solids = solid.decompose();
            assert_eq!(solids.len(), pieces(&layout), "{name}");
            assert!(solids.iter().all(|solid| solid.genus() == 0), "{name}");
            assert!(solid.intersection(&caps).is_empty(), "{name}");
            stands_flat(&name, &body, &layout, &design);
        }
    });
}

#[test]
fn a_file_has_it_with_its_material() {
    let case = hhkb().body().unwrap();
    let mut document = Document::default();
    case.add_to(&mut document, "case", hhkb().stand(case.points()));
    let file = document.finish();
    let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&file[20..20 + length]).unwrap();
    assert_eq!(json["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(json["nodes"][0]["name"], "case");
    assert_eq!(json["nodes"][0]["matrix"].as_array().unwrap().len(), 16);
    let surfaces = json["meshes"][0]["primitives"].as_array().unwrap();
    assert_eq!(
        (surfaces.len(), &surfaces[0]["material"]),
        (1, &Value::from(0))
    );
    let look = &json["materials"][0]["pbrMetallicRoughness"];
    let design = Design::default();
    assert_eq!(json["materials"][0]["name"], "case");
    assert_eq!(look["roughnessFactor"], design.roughness);
    let [red, _, _] = design.colour.to_linear();
    assert_eq!(look["baseColorFactor"][0], red);
}
