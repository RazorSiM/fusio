//! The example boards: the keys they have, and the starter kits that cover them.

use std::fs;

use fusio_core::kit::import::{self, PlacedKey};
use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::boards::LayoutBuilder;
use fusio_core::layout::body::Well;
use fusio_core::layout::coverage::{Coverage, Totals};
use fusio_core::layout::model::{Layout, Seat};
use fusio_core::layout::place::place;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{CapShape, ProfileId, SculptRow};
use fusio_core::schema::{self, LayoutFile, SeatEntry};
use glam::{DVec2, DVec3};
use kurbo::{Point, Rect};
use manifold3d::{CrossSection, FillRule, JoinType};
use serde_json::{Value, json};

/// Each board with its number of keys, its size in units, and starter kits that cover it.
const BOARDS: [(ExampleBoard, usize, [f64; 2], &[KitPreset]); 64] = [
    (ExampleBoard::Hhkb7u, 60, [15.0, 5.0], &[KitPreset::Hhkb]),
    (ExampleBoard::SixtyAnsi, 61, [15.0, 5.0], &[KitPreset::Base]),
    (
        ExampleBoard::SixtyIso,
        62,
        [15.0, 5.0],
        &[KitPreset::Base, KitPreset::Iso],
    ),
    (
        ExampleBoard::SixtyIsoTsangan,
        61,
        [15.0, 5.0],
        &[KitPreset::Base, KitPreset::Iso],
    ),
    (
        ExampleBoard::SixtyTsangan,
        60,
        [15.0, 5.0],
        &[KitPreset::Base],
    ),
    (ExampleBoard::SixtyWkl, 58, [15.0, 5.0], &[KitPreset::Base]),
    (
        ExampleBoard::SixtyAnsiSplit,
        63,
        [15.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SixtyAnsiArrows,
        63,
        [15.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::Sixty2uShift,
        64,
        [15.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SixtySplitSpace,
        63,
        [15.0, 5.0],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
    (
        ExampleBoard::SixtySplit7u,
        62,
        [15.0, 5.0],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
    (
        ExampleBoard::SixtyFiveAnsi,
        67,
        [16.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SixtyFiveIso,
        68,
        [16.0, 5.0],
        &[KitPreset::Base, KitPreset::Iso],
    ),
    (
        ExampleBoard::SixtyFiveAnsiCompact,
        68,
        [16.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SixtyFiveTsangan,
        66,
        [16.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SixtyFiveWkl,
        65,
        [16.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SixtyFiveSplitBs,
        68,
        [16.0, 5.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SixtyFiveXt,
        77,
        [18.25, 5.0],
        &[KitPreset::Base, KitPreset::Extensions],
    ),
    (
        ExampleBoard::SeventyFiveAnsi,
        83,
        [16.5, 6.5],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SeventyFiveIso,
        84,
        [16.5, 6.5],
        &[KitPreset::Base, KitPreset::Iso],
    ),
    (
        ExampleBoard::SeventyFiveCompact,
        84,
        [16.0, 6.0],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::SeventyFiveWkl,
        80,
        [16.5, 6.5],
        &[KitPreset::Base],
    ),
    (ExampleBoard::TklAnsi, 87, [18.25, 6.25], &[KitPreset::Base]),
    (
        ExampleBoard::TklIso,
        88,
        [18.25, 6.25],
        &[KitPreset::Base, KitPreset::Iso],
    ),
    (
        ExampleBoard::TklTsangan,
        86,
        [18.25, 6.25],
        &[KitPreset::Base],
    ),
    (ExampleBoard::TklWkl, 84, [18.25, 6.25], &[KitPreset::Base]),
    (
        ExampleBoard::TklF13Ansi,
        88,
        [18.25, 6.25],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::TklF13Wkl,
        85,
        [18.25, 6.25],
        &[KitPreset::Base],
    ),
    (
        ExampleBoard::TklF13Iso,
        89,
        [18.25, 6.25],
        &[KitPreset::Base, KitPreset::Iso],
    ),
    (ExampleBoard::TklFrl, 71, [18.25, 5.0], &[KitPreset::Base]),
    (
        ExampleBoard::Compact1800,
        98,
        [19.5, 6.5],
        &[KitPreset::Base, KitPreset::Numpad],
    ),
    (
        ExampleBoard::Compact1800Iso,
        99,
        [19.5, 6.5],
        &[KitPreset::Base, KitPreset::Numpad, KitPreset::Iso],
    ),
    (
        ExampleBoard::Compact1800Southpaw,
        98,
        [20.75, 6.5],
        &[KitPreset::Base, KitPreset::Numpad],
    ),
    (
        ExampleBoard::NinetySixAnsi,
        100,
        [19.0, 6.0],
        &[KitPreset::Base, KitPreset::Numpad],
    ),
    (
        ExampleBoard::FullAnsi,
        104,
        [22.5, 6.25],
        &[KitPreset::Base, KitPreset::Numpad],
    ),
    (
        ExampleBoard::FullIso,
        105,
        [22.5, 6.25],
        &[KitPreset::Base, KitPreset::Numpad, KitPreset::Iso],
    ),
    (ExampleBoard::Numpad, 17, [4.0, 5.0], &[KitPreset::Numpad]),
    (
        ExampleBoard::Ortho4x12,
        47,
        [12.0, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Ortho4x12Grid,
        48,
        [12.0, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Ortho4x122x2u,
        46,
        [12.0, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Ortho5x12,
        59,
        [12.0, 5.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Ortho5x12Grid,
        60,
        [12.0, 5.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Ortho5x15,
        75,
        [15.0, 5.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::FortyStaggered,
        43,
        [12.75, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::FortySplitSpace,
        45,
        [12.75, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Forty12uSplit,
        43,
        [12.0, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Forty13u3u,
        45,
        [13.0, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::FortyFive13uArrows,
        49,
        [13.75, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::ThirtyFive10uStaggered,
        37,
        [10.25, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Alice,
        65,
        [18.0243, 6.0303],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
    (
        ExampleBoard::AliceSplitBs,
        66,
        [18.0243, 6.0303],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
    (
        ExampleBoard::AliceArrows,
        69,
        [18.1315, 5.9783],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
    (
        ExampleBoard::Alice75,
        82,
        [18.1315, 7.3283],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
    (
        ExampleBoard::AliceArrowsIso,
        70,
        [18.1315, 5.9783],
        &[KitPreset::Base, KitPreset::Spacebars, KitPreset::Iso],
    ),
    (
        ExampleBoard::ErgoUnibody3x6,
        41,
        [14.8351, 5.2971],
        &[KitPreset::Base, KitPreset::Ergo],
    ),
    (
        ExampleBoard::ErgoUnibody4x6,
        52,
        [15.0351, 6.2819],
        &[KitPreset::Base, KitPreset::Ergo],
    ),
    (
        ExampleBoard::Split3x6,
        42,
        // The innermost thumb key is turned about its front left corner by 24 degrees.
        [15.6, 4.4 + 0.406_736_643],
        &[KitPreset::Base, KitPreset::Ergo],
    ),
    (
        ExampleBoard::Split3x5,
        36,
        [13.6, 4.4 + 0.406_736_643],
        &[KitPreset::Base, KitPreset::Ergo],
    ),
    (
        ExampleBoard::Split4x6,
        58,
        [17.6, 5.53 + 0.406_736_643],
        &[KitPreset::Base, KitPreset::Ergo],
    ),
    (
        ExampleBoard::Split4x6Splay,
        50,
        [16.4410, 5.4 + 0.406_736_643],
        &[KitPreset::Base, KitPreset::Ergo],
    ),
    (
        ExampleBoard::SplitThumb76,
        76,
        [21.6, 6.0],
        &[KitPreset::Base, KitPreset::Ergo],
    ),
    (
        ExampleBoard::SplitOrtho4x12,
        48,
        [14.6, 4.0],
        &[KitPreset::Base, KitPreset::Forty],
    ),
    (
        ExampleBoard::Split60Staggered,
        63,
        [18.25, 5.0],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
    (
        ExampleBoard::Split65Staggered,
        70,
        [19.25, 5.0],
        &[KitPreset::Base, KitPreset::Spacebars],
    ),
];

/// The five whose letters are in turned blocks.
const ALICES: [ExampleBoard; 5] = [
    ExampleBoard::Alice,
    ExampleBoard::AliceSplitBs,
    ExampleBoard::AliceArrows,
    ExampleBoard::Alice75,
    ExampleBoard::AliceArrowsIso,
];

fn resolved(file: &LayoutFile) -> Layout {
    Layout::new(file, "board.json", ProfileId::Cherry).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn every_board_has_its_keys_and_a_case() {
    let boards = BOARDS.map(|(board, ..)| board);
    assert_eq!(boards, ExampleBoard::ALL);
    for (board, keys, size, _) in BOARDS {
        let layout = resolved(&board.layout());
        assert_eq!(layout.seats.len(), keys, "{board}");
        let bounds = layout.bounds();
        // The places of turned keys are rounded.
        let corners = [bounds.x0, bounds.y0, bounds.x1, bounds.y1];
        let expected = [0.0, 0.0, size[0], size[1]];
        let mut off = corners.iter().zip(expected).map(|(at, to)| (at - to).abs());
        assert!(off.all(|off| off < 1e-4), "{board}: {bounds}");
        assert!(layout.case.is_some() && layout.body().is_some(), "{board}");
        // Pictures of it are called as it is.
        let name = layout.name.to_lowercase().replace(' ', "-");
        assert_eq!(name, board.to_string());
    }
}

/// A seat as an import finds it: a key at its place that does what it does.
fn as_key(seat: &SeatEntry) -> PlacedKey {
    let rect = Rect::new(seat.x, seat.y, seat.x + seat.w, seat.y + seat.h);
    PlacedKey {
        rotation_deg: seat.rotation_deg,
        pivot: Point::new(seat.rx, seat.ry),
        shape: seat.shape.unwrap_or(CapShape::Plain),
        ..PlacedKey::new(rect, Some(&seat.accepted_legends[0]))
    }
}

/// An import that has the same keys makes the same seats, with the same rows and legends.
fn is_as_imported(board: &LayoutFile) {
    let keys: Vec<PlacedKey> = board.seats.iter().map(as_key).collect();
    let import = import::layout(&keys, "board.json", &board.name, board.typing_angle_deg);
    let mut import = LayoutFile {
        // This is not for the keys to say.
        case: board.case,
        ..import.unwrap().layout
    };
    for seat in &mut import.seats {
        // An import only knows what a key does, and a board knows which cap it has.
        if ["Lower", "Raise"].contains(&&*seat.accepted_legends[0]) {
            seat.accepted_legends.truncate(1);
        }
    }
    assert_eq!(import, *board);
}

#[test]
fn boards_have_the_rows_and_legends_that_an_import_gives_them() {
    // The first is laid out as its kit is, and its seats take what that has.
    for board in &ExampleBoard::ALL[1..] {
        is_as_imported(&board.layout());
    }
}

/// The seat of an Alice with this legend, in the block that is turned this way: 1 clockwise, 0 not
/// at all.
fn seat_of<'a>(layout: &'a Layout, legend: &str, turned: f64) -> &'a Seat {
    let mut seats = layout.seats.iter();
    let turn = |seat: &Seat| (seat.rotation_deg / 12.0 - turned).abs() < 1e-9;
    let seat = seats.find(|seat| seat.legend() == legend && turn(seat));
    seat.unwrap_or_else(|| panic!("{}: no {legend} in block {turned}", layout.name))
}

#[test]
fn the_rows_of_an_alice_are_in_line_and_lean_by_twelve_degrees() {
    let rows = [
        (1.0, ["3456", "WERT", "SDFG", "XCVB"]),
        (-1.0, ["7890", "YUIO", "HJKL", "BNM,"]),
    ];
    for board in ALICES {
        let layout = resolved(&board.layout());
        for (turned, rows) in rows {
            let (sin, cos) = (12.0_f64 * turned).to_radians().sin_cos();
            // The middles of the keys as they would lie without the turn.
            let straight = |legend: char| {
                let at = seat_of(&layout, &legend.to_string(), turned).rect.center();
                Point::new(at.x * cos + at.y * sin, at.y * cos - at.x * sin)
            };
            let first = straight(rows[0].chars().next().unwrap());
            for (row, n) in rows.iter().zip(0..) {
                let ends: Vec<Point> = row.chars().map(straight).collect();
                for (at, along) in ends.iter().zip(0..) {
                    let expected = Point::new(ends[0].x + f64::from(along), first.y + f64::from(n));
                    assert!((*at - expected).hypot() < 1e-3, "{board}: {row}: {at}");
                }
            }
        }
        // Those of the straight blocks are level.
        for row in ["1", "QP[]", "A;'", "Z/"] {
            let heights = row.chars().map(|legend| legend.to_string());
            let heights = heights.filter_map(|legend| {
                let mut seats = layout.seats.iter();
                let is_it = |seat: &&Seat| seat.legend() == legend && seat.rotation_deg == 0.0;
                seats
                    .find(is_it)
                    .map(|seat| (seat.rect.center().x > 9.0, seat.rect.y0))
            });
            let heights: Vec<(bool, f64)> = heights.collect();
            for (side, y) in &heights {
                let same = heights.iter().filter(|(other, _)| other == side);
                assert!(
                    same.into_iter().all(|(_, other)| (y - other).abs() < 1e-3),
                    "{board}"
                );
            }
        }
    }
}

/// The outline of a cap's foot on the plate, in millimetres, as if its corners were sharp.
fn foot(seat: &Seat) -> Vec<DVec2> {
    let corners = seat.cap.footprint().into_iter();
    let corners = corners.map(|at| seat.on_plate().transform_point3(at.extend(0.0)));
    corners.map(DVec3::truncate).collect()
}

/// How far apart two outlines are that do not cross.
fn apart(one: &[DVec2], other: &[DVec2]) -> f64 {
    let from = |corners: &[DVec2], sides: &[DVec2]| {
        let mut least = f64::INFINITY;
        for corner in corners {
            for (i, start) in sides.iter().enumerate() {
                let side = sides[(i + 1) % sides.len()] - *start;
                let share = (*corner - *start).dot(side) / side.length_squared();
                least = least.min(corner.distance(*start + side * share.clamp(0.0, 1.0)));
            }
        }
        least
    };
    from(one, other).min(from(other, one))
}

#[test]
fn the_blocks_of_an_alice_are_as_close_as_the_caps_allow() {
    for board in ALICES {
        let layout = resolved(&board.layout());
        let feet: Vec<_> = layout.seats.iter().map(foot).collect();
        let mut least = f64::INFINITY;
        for (n, one) in feet.iter().enumerate() {
            for (other, seat) in feet[..n].iter().zip(&layout.seats) {
                let air = apart(one, other);
                assert!(
                    air > 0.48,
                    "{board}: {} and {}: {air}",
                    layout.seats[n].id,
                    seat.id
                );
                least = least.min(air);
            }
        }
        assert!(least < 0.6, "{board}: {least}");

        // From key to key over the wedges, in units.
        let over = |straight: &str, slanted: &str, turned: f64| {
            let [a, b] = [(straight, 0.0), (slanted, turned)]
                .map(|(legend, turned)| seat_of(&layout, legend, turned).rect.center());
            a.distance(b)
        };
        for (straight, slanted) in [("2", "3"), ("Q", "W"), ("A", "S"), ("Z", "X")] {
            let units = over(straight, slanted, 1.0);
            assert!(
                (1.05..1.12).contains(&units),
                "{board}: {straight}: {units}"
            );
        }
        let (right, range) = if matches!(board, ExampleBoard::Alice | ExampleBoard::AliceSplitBs) {
            ([("-", "0"), ("P", "O"), (";", "L"), (".", ",")], 1.05..1.12)
        } else {
            ([("-", "0"), ("[", "P"), (";", "L"), ("/", ".")], 1.05..1.27)
        };
        for (straight, slanted) in right {
            let units = over(straight, slanted, -1.0);
            assert!(range.contains(&units), "{board}: {straight}: {units}");
        }
        // The thumb rows are 0.45 units apart.
        let [mut left, mut right] = [f64::NEG_INFINITY, f64::INFINITY];
        let thumbs = |seat: &&Seat| ["Alt", "Space", "Fn"].contains(&seat.legend());
        for seat in layout.seats.iter().filter(thumbs) {
            for corner in seat.footprint().cells().flatten() {
                if seat.rotation_deg > 0.0 {
                    left = left.max(corner.x);
                } else if seat.rotation_deg < 0.0 {
                    right = right.min(corner.x);
                }
            }
        }
        assert!(
            (right - left - 0.45).abs() < 1e-3,
            "{board}: {left} to {right}"
        );
    }
}

/// Whether the middle of the gap between two keys is case, or open.
fn is_case_between(board: ExampleBoard, one: &str, other: &str) -> bool {
    let layout = resolved(&board.layout());
    let find = |id: &str| layout.seats.iter().find(|seat| seat.id == id).unwrap();
    let (one, other) = (find(one), find(other));
    // The two places of their feet that are nearest to each other.
    let mut nearest = [DVec2::ZERO, DVec2::INFINITY];
    let places = |seat| {
        let corners: Vec<DVec2> = foot(seat);
        let n = corners.len();
        let side = move |i: usize| {
            let (start, end) = (corners[i], corners[(i + 1) % n]);
            (0..=40).map(move |step| start.lerp(end, f64::from(step) / 40.0))
        };
        (0..n).flat_map(side).collect::<Vec<_>>()
    };
    for a in places(one) {
        for b in places(other) {
            if a.distance(b) < nearest[0].distance(nearest[1]) - 1e-9 {
                nearest = [a, b];
            }
        }
    }
    let at = nearest[0].midpoint(nearest[1]);
    let within = |ring: &[DVec2]| {
        let sides = (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]));
        let crossed = sides.filter(|(a, b)| {
            (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) * (b.x - a.x) / (b.y - a.y)
        });
        crossed.count() % 2 == 1
    };
    let wells = layout
        .plan()
        .unwrap()
        .into_iter()
        .flat_map(|plan| plan.wells);
    let is_open =
        |well: Well| within(&well.edge) && !well.islands.iter().any(|island| within(island));
    !wells.into_iter().any(is_open)
}

#[test]
fn gaps_of_an_alice_are_case_and_narrow_wedges_are_open() {
    let [plain, split_bs, arrows, _f_row, iso] = ALICES;
    for (board, one, other) in [
        (plain, "Esc", "`"),
        (plain, "Page Up", "Tab"),
        (plain, "Page Down", "Caps Lock"),
        (split_bs, "Esc", "`"),
        (split_bs, "Page Up", "Tab"),
        (split_bs, "Page Down", "Caps Lock"),
        (arrows, "Win", "Alt"),
        (arrows, "Backspace", "Delete"),
        (arrows, "\\", "Page Up"),
        (arrows, "Enter", "Page Down"),
        (iso, "Win", "Alt"),
        (iso, "Enter", "Page Up"),
        (iso, "Enter", "Page Down"),
    ] {
        assert!(
            is_case_between(board, one, other),
            "{board}: {one} and {other}"
        );
    }
    for board in ALICES {
        for (one, other) in [("Q", "W"), ("A", "S"), ("Z", "X"), ("0", "-"), ("L", ";")] {
            assert!(
                !is_case_between(board, one, other),
                "{board}: {one} and {other}"
            );
        }
    }
}

#[test]
fn nothing_wide_is_open_on_any_board_but_what_is_under_the_caps() {
    let polygon = |ring: &[DVec2]| {
        let corners: Vec<[f64; 2]> = ring.iter().map(DVec2::to_array).collect();
        CrossSection::from_simple_polygon_with_fill_rule(&corners, FillRule::NonZero)
    };
    let union = |shapes: Vec<CrossSection>| CrossSection::batch_union(&shapes);
    for board in ExampleBoard::ALL {
        let layout = resolved(&board.layout());
        let feet = union(
            layout
                .seats
                .iter()
                .map(|seat| polygon(&foot(seat)))
                .collect(),
        );
        for well in layout
            .plan()
            .unwrap()
            .into_iter()
            .flat_map(|plan| plan.wells)
        {
            let islands = union(well.islands.iter().map(|island| polygon(island)).collect());
            let open = polygon(&well.edge).difference(&islands).difference(&feet);
            // A gap of a quarter unit between two keys leaves this much between their feet. A wedge
            // beside turned keys may be a tenth of a unit wider.
            let turned = layout.seats.iter().any(|seat| seat.rotation_deg != 0.0);
            let widest = if turned { 0.35 } else { 0.24 } * 19.05 + 0.95;
            let wide = open.offset(-widest / 2.0, JoinType::Round, 2.0, 64);
            assert!(wide.is_empty(), "{board}: {:?}", wide.bounds());
        }
    }
}

/// A 60% board with a tsangan bottom row, which no example has.
fn tsangan() -> LayoutFile {
    let mut board = LayoutBuilder::new("Tsangan");
    let bottom = 4.0;
    board
        .row(0.0, bottom, SculptRow::R4)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .wide(7.0, "Space")
        .wide(1.5, "Alt")
        .keys(["Win"])
        .wide(1.5, "Ctrl");
    let mut file = board.build();
    let sixty = ExampleBoard::SixtyAnsi.layout().seats;
    let above = sixty.into_iter().filter(|seat| seat.y < bottom);
    file.seats.extend(above);
    file
}

/// A 65% board without a gap before the arrows, and with a Home where the example has a Delete.
fn sixty_five_without_a_gap() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 without a gap");
    let bottom = 4.0;
    board.row(15.0, 0.0, SculptRow::R1).keys(["Home"]);
    board
        .row(0.0, bottom, SculptRow::R4)
        .wide(1.25, "Ctrl")
        .wide(1.25, "Win")
        .wide(1.25, "Alt")
        .wide(6.25, "Space")
        .keys(["Alt", "Fn", "Ctrl", "Left", "Down", "Right"]);
    let mut file = board.build();
    let example = ExampleBoard::SixtyFiveAnsi.layout().seats;
    let is_same = |seat: &SeatEntry| seat.y < bottom && seat.accepted_legends[0] != "Delete";
    file.seats.extend(example.into_iter().filter(is_same));
    file
}

#[test]
fn a_builder_lays_out_rows_that_are_turned() {
    let mut board = LayoutBuilder::new("Turned");
    let rows = [
        (SculptRow::R2, "QWE"),
        (SculptRow::R3, "ASD"),
        (SculptRow::R4, "ZXC"),
    ];
    board.turned(-12.0, [3.0, 4.0]);
    for ((row, letters), y) in rows.into_iter().zip([0.0, 1.0, 2.0]) {
        board.row(0.25 * y, y, row).keys(letters.chars());
    }
    board
        .row(0.0, 3.0, SculptRow::R4)
        .wide(2.0, "Space")
        .gap(0.25)
        .keys(["Win"]);
    let board = board.build();
    is_as_imported(&board);
    let last = board.seats.last().unwrap();
    assert_eq!((last.x, last.rotation_deg), (2.25, -12.0));
    assert_eq!((last.rx, last.ry), (3.0, 4.0));
    let legends = ["Win", "Super", "Alt", "Fn", "Menu", "Ctrl"];
    assert_eq!(last.accepted_legends, legends);
    // It turns about the pivot: the first key goes down and left.
    let layout = resolved(&board);
    let first = layout.seats[0].rect.center();
    let (sin, cos) = 12_f64.to_radians().sin_cos();
    let expected = Point::new(3.0 - 2.5 * cos - 3.5 * sin, 4.0 + 2.5 * sin - 3.5 * cos);
    assert!((first - expected).hypot() < 1e-9, "{first} {expected}");
}

/// What a new project with such caps and these kits has for a board.
fn coverage(rows: impl Into<Rows>, presets: &[KitPreset], board: &LayoutFile) -> Totals {
    let rows = rows.into();
    let folder = tempfile::tempdir().unwrap();
    let files = ProjectTemplate::Minimal.files("Test", rows).unwrap();
    let keyset = files.iter().find(|(file, _)| file == "keyset.json");
    let mut keyset: Value = serde_json::from_str(&keyset.unwrap().1).unwrap();
    fs::create_dir(folder.path().join("kits")).unwrap();
    let mut y = 0.0_f64;
    let mut kits = Vec::new();
    for preset in presets {
        let kit = preset.kit_of(rows);
        let height = kit.keys.iter().map(|k| k.y + k.h).fold(0.0_f64, f64::max);
        let file = folder.path().join(format!("kits/{preset}.json"));
        fs::write(file, schema::write(&kit).unwrap()).unwrap();
        kits.push(json!({"kit": preset.to_string(), "at": [0.0, y]}));
        y = ((y + height + 1.0) * 4.0).ceil() / 4.0;
    }
    keyset["kits"] = kits.into();
    fs::write(folder.path().join("keyset.json"), keyset.to_string()).unwrap();
    let keyset = Keyset::load(folder.path()).unwrap_or_else(|problems| panic!("{problems}"));
    assert_eq!(keyset.rows(), rows);
    let layout = Layout::new(board, "board.json", keyset.rows()).unwrap();
    Coverage::new(&place(&keyset, &layout, None)).totals
}

#[test]
fn starter_kits_cover_every_board_with_caps_of_the_right_rows() {
    let tsangan = (tsangan(), &[KitPreset::Base] as &[KitPreset]);
    let without_a_gap = (
        sixty_five_without_a_gap(),
        &[KitPreset::Base] as &[KitPreset],
    );
    let boards = BOARDS.map(|(board, _, _, kits)| (board.layout(), kits));
    for (board, kits) in boards.into_iter().chain([tsangan, without_a_gap]) {
        let seats = board.seats.len();
        let all = Totals {
            seats,
            as_designed: seats,
            ..Totals::default()
        };
        let usual = ProfileId::ALL.iter().map(|profile| Rows::from(*profile));
        let own = [
            (ProfileId::Sa, SculptRow::R4),
            (ProfileId::Cherry, SculptRow::R5),
        ];
        let own = own.map(|(profile, bottom)| Rows::new(profile, Some(bottom)).unwrap());
        for rows in usual.chain(own) {
            let totals = coverage(rows, kits, &board);
            assert_eq!(totals, all, "{} with {kits:?} and {rows:?}", board.name);
        }
        // It takes all of them.
        for left_out in 0..kits.len() {
            let mut fewer = kits.to_vec();
            fewer.remove(left_out);
            if !fewer.is_empty() {
                let totals = coverage(ProfileId::Cherry, &fewer, &board);
                assert!(totals.as_designed < seats, "{} with {fewer:?}", board.name);
            }
        }
    }
}

/// Whichever caps a layout was written for, it is good for all.
#[test]
fn a_layout_written_for_other_caps_wants_those_of_the_keyset() {
    let written = |profile: ProfileId| {
        let mut board = ExampleBoard::TklAnsi.layout();
        let seats = Layout::new(&board, "board.json", profile).unwrap().seats;
        for (entry, seat) in board.seats.iter_mut().zip(seats) {
            entry.row = seat.cap.row();
        }
        board
    };
    let [cherry, sa] = [ProfileId::Cherry, ProfileId::Sa].map(written);
    assert_ne!(cherry, sa);
    let kits = &[KitPreset::Base];
    let sa_with_r4 = Rows::new(ProfileId::Sa, Some(SculptRow::R4)).unwrap();
    for rows in [ProfileId::Cherry.into(), ProfileId::Sa.into(), sa_with_r4] {
        for board in [&cherry, &sa] {
            assert_eq!(coverage(rows, kits, board).wrong_row, 0, "{rows:?}");
        }
    }
}

#[test]
fn the_bottom_row_of_sa_caps_is_level() {
    let rows = |board: ExampleBoard, legends: &[&str]| -> Vec<SculptRow> {
        let layout = Layout::new(&board.layout(), "board.json", ProfileId::Sa).unwrap();
        let row = |legend: &&str| {
            let mut seats = layout.seats.iter();
            let seat = seats.find(|seat| seat.legend() == *legend);
            seat.expect("the board has the key").cap.row()
        };
        legends.iter().map(row).collect()
    };
    let level = [SculptRow::R3; 5];
    let bottom = ["Ctrl", "Space", "Left", "Down", "Right"];
    for board in [ExampleBoard::TklAnsi, ExampleBoard::SeventyFiveAnsi] {
        assert_eq!(rows(board, &bottom), level, "{board}");
        let others = rows(board, &["Esc", "1", "Q", "A", "Z", "Shift", "Up"]);
        let [r1, r2, r3, r4] = [SculptRow::R1, SculptRow::R2, SculptRow::R3, SculptRow::R4];
        assert_eq!(others, [r1, r1, r2, r3, r4, r4, r4], "{board}");
    }
    let numpad = rows(ExampleBoard::FullAnsi, &["Num 1", "Num 0", "Num ."]);
    assert_eq!(numpad, [SculptRow::R4, SculptRow::R3, SculptRow::R3]);
}
