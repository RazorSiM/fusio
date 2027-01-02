//! Laying out kits from Rust, and the ready-made ones.

use std::fs;

use fusio_core::kit::footprint::{Footprint, Spare, each_overlap};
use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::kit::KitBuilder;
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::profile::ProfileId;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::spec::CapSpec;
use fusio_core::profile::{CapShape, Homing, SculptRow};
use fusio_core::schema::{self, KeyHoming, KitFile};
use kurbo::Point;

#[test]
fn rows_of_keys_go_from_left_to_right() {
    let mut kit = KitBuilder::new("Small");
    kit.row(1.0, 0.5, SculptRow::R2, "mod")
        .wide(1.5, "Tab")
        .style("alpha")
        .keys("QW".chars())
        .gap(0.25)
        .add("Enter", |key| {
            (key.w, key.h, key.row) = (1.5, 2.0, SculptRow::R3);
            key.shape = Some(CapShape::Iso);
        })
        .keys(["Home"]);
    kit.row(0.0, 1.5, SculptRow::R3, "alpha")
        .add("F", |key| key.homing = Some(KeyHoming::None));
    let kit = kit.build();
    let keys: Vec<_> = kit
        .keys
        .iter()
        .map(|key| (key.legend.as_str(), key.x, key.y, key.w, key.style.as_str()))
        .collect();
    assert_eq!(
        keys,
        [
            ("Tab", 1.0, 0.5, 1.5, "mod"),
            ("Q", 2.5, 0.5, 1.0, "alpha"),
            ("W", 3.5, 0.5, 1.0, "alpha"),
            ("Enter", 4.75, 0.5, 1.5, "alpha"),
            ("Home", 6.25, 0.5, 1.0, "alpha"),
            ("F", 0.0, 1.5, 1.0, "alpha"),
        ]
    );

    let text = schema::write(&kit).unwrap();
    let mut problems = fusio_core::ValidationError::new();
    assert_eq!(
        schema::read::<KitFile>(&text, "kit.json", &mut problems),
        Some(kit)
    );
}

fn footprint(spec: &str, corner: (f64, f64), turn: f64) -> Footprint {
    let cap: CapSpec = spec.parse().unwrap();
    let corner = Point::from(corner);
    let (w, h) = (cap.width(), cap.height());
    Footprint::new(&cap, corner, turn, corner + kurbo::Vec2::new(w, h) / 2.0)
}

#[test]
fn caps_lie_on_each_other_only_if_they_share_some_area() {
    let one = footprint("cherry R3 1u", (0.0, 0.0), 0.0);
    let overlaps_with = |spare, spec, corner, turn| {
        let other = footprint(spec, corner, turn);
        assert_eq!(one.overlaps(&other, spare), other.overlaps(&one, spare));
        one.overlaps(&other, spare)
    };
    // What is true whatever they can spare.
    let overlaps = |spec, corner, turn| {
        let [sheet, keyboard] = [Spare::ON_SHEET, Spare::ON_KEYBOARD]
            .map(|spare| overlaps_with(spare, spec, corner, turn));
        assert_eq!(sheet, keyboard, "{spec} at {corner:?}");
        sheet
    };
    assert!(!overlaps("cherry R3 1u", (1.0, 0.0), 0.0), "side by side");
    assert!(
        !overlaps("cherry R3 1u", (1.0, 1.0), 0.0),
        "corner to corner"
    );
    assert!(overlaps("cherry R3 1u", (0.9, 0.9), 0.0));
    // On a keyboard they may come closer than on a kit sheet, as their feet are smaller than their
    // places. Half a millimetre is left between them.
    for (x, on_sheet, on_keyboard) in [
        (1.0 - 1e-9, false, false),
        (0.999, true, false),
        (0.98, true, false),
        (0.97, true, true),
    ] {
        let overlaps = |spare| overlaps_with(spare, "cherry R3 1u", (x, 0.0), 0.0);
        assert_eq!(overlaps(Spare::ON_SHEET), on_sheet, "{x}");
        assert_eq!(overlaps(Spare::ON_KEYBOARD), on_keyboard, "{x}");
    }
    // The box round it is in the way, but it is not.
    assert!(!overlaps("cherry R3 1u", (0.9, 0.9), 45.0));
    assert!(
        overlaps("cherry R3 1u", (1.0, 0.0), 45.0),
        "a corner sticks out"
    );
    // Nothing is in the notch of an ISO Enter, to the left of its lower half.
    let enter = footprint("cherry R3 1.5x2u iso", (1.0, 0.0), 0.0);
    let below = |x| footprint("cherry R3 1u", (x, 1.0), 0.0);
    assert!(!enter.overlaps(&below(0.25), Spare::ON_SHEET));
    assert!(enter.overlaps(&below(0.5), Spare::ON_KEYBOARD));
}

#[test]
fn overlaps_are_the_same_as_comparing_each_with_each() {
    let mut place = 7_u32;
    let mut random = |most: f64| {
        place = place.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(place >> 8) / f64::from(1 << 24) * most
    };
    let caps: Vec<Footprint> = (0..120)
        .map(|n| {
            let spec = ["cherry R3 1u", "cherry R3 2.25u", "cherry R3 1.5x2u iso"][n % 3];
            footprint(spec, (random(25.0), random(6.0)), random(90.0))
        })
        .collect();
    let mut expected = Vec::new();
    for later in 0..caps.len() {
        let earlier =
            (0..later).filter(|&earlier| caps[earlier].overlaps(&caps[later], Spare::ON_SHEET));
        expected.extend(earlier.map(|earlier| (earlier, later)));
    }
    let mut found = Vec::new();
    each_overlap(&caps, Spare::ON_SHEET, |earlier, later| {
        found.push((earlier, later));
    });
    found.sort_by_key(|&(earlier, later)| (later, earlier));
    assert!(expected.len() > 50);
    assert_eq!(found, expected);
}

/// The width of a row of a board, from its first key to its last, and how many keys it has.
type Row = (f64, usize);

fn rows(kit: &KitFile) -> Vec<Row> {
    let mut tops: Vec<f64> = kit.keys.iter().map(|key| key.y).collect();
    tops.sort_by(f64::total_cmp);
    tops.dedup();
    let row = |top: f64| {
        let keys = kit
            .keys
            .iter()
            .filter(move |key| key.y.total_cmp(&top).is_eq());
        let (left, right) = keys
            .clone()
            .fold((f64::MAX, f64::MIN), |(left, right), key| {
                (left.min(key.x), right.max(key.x + key.w))
            });
        (right - left, keys.count())
    };
    tops.into_iter().map(row).collect()
}

#[test]
fn presets_are_the_usual_boards() {
    let expected: [(KitPreset, usize, [f64; 2], &[Row]); 8] = [
        (
            KitPreset::Base,
            126,
            [18.25, 10.75],
            &[
                (18.25, 16),
                (18.25, 17),
                (18.25, 17),
                (15.0, 13),
                (17.25, 13),
                (18.25, 11),
                (11.0, 10),
                (16.75, 13),
                (15.0, 7),
                (10.75, 9),
            ],
        ),
        (
            KitPreset::Hhkb,
            60,
            [15.0, 5.0],
            &[(15.0, 15), (15.0, 14), (15.0, 13), (15.0, 13), (12.0, 5)],
        ),
        (
            KitPreset::Numpad,
            20,
            [4.0, 6.25],
            &[(4.0, 4), (4.0, 4), (3.0, 3), (4.0, 4), (3.0, 2), (3.0, 3)],
        ),
        (
            KitPreset::Iso,
            7,
            [6.0, 4.0],
            &[(1.0, 1), (6.0, 5), (1.5, 1)],
        ),
        (
            KitPreset::Spacebars,
            18,
            [14.0, 3.0],
            &[(11.75, 9), (14.0, 6), (12.0, 3)],
        ),
        (
            KitPreset::Forty,
            43,
            [15.75, 5.0],
            &[(8.25, 7), (10.75, 9), (8.5, 7), (12.75, 12), (15.75, 8)],
        ),
        (
            KitPreset::Ergo,
            47,
            [10.0, 8.0],
            &[
                (6.0, 4),
                (8.5, 7),
                (10.0, 8),
                (8.5, 7),
                (10.0, 10),
                (8.5, 5),
                (6.5, 6),
            ],
        ),
        (
            KitPreset::Extensions,
            24,
            [14.5, 3.0],
            &[(8.0, 8), (10.0, 8), (14.5, 8)],
        ),
    ];
    assert_eq!(expected.len(), KitPreset::ALL.len());
    for (preset, count, [width, height], row_widths) in expected {
        let kit = preset.kit();
        assert_eq!(kit.keys.len(), count, "{preset}");
        assert_eq!(rows(&kit), row_widths, "{preset}");
        let bounds = kit
            .keys
            .iter()
            .fold((0.0_f64, 0.0_f64), |(right, bottom), key| {
                (right.max(key.x + key.w), bottom.max(key.y + key.h))
            });
        assert_eq!(bounds, (width, height), "{preset}");
    }
}

/// A new project with other files.
fn project(template: ProjectTemplate, more: &[(String, String)]) -> Keyset {
    let folder = tempfile::tempdir().unwrap();
    for (file, text) in template
        .files("Test", ProfileId::default())
        .unwrap()
        .iter()
        .chain(more)
    {
        let file = folder.path().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    Keyset::load(folder.path()).unwrap()
}

#[test]
fn presets_load_without_a_problem_and_home_on_f_and_j() {
    for preset in KitPreset::ALL {
        let kit = schema::write(&preset.kit()).unwrap();
        let more = [("kits/base.json".to_owned(), kit)];
        let keyset = project(ProjectTemplate::Minimal, &more);
        let kit = &keyset.kits[0];
        assert_eq!(kit.keys.len(), preset.kit().keys.len());
        let homing: Vec<&str> = kit
            .keys
            .iter()
            .filter(|key| key.cap.homing() == Some(Homing::Bar))
            .map(|key| key.legend.as_str())
            .collect();
        let expected: &[&str] = match preset {
            KitPreset::Base | KitPreset::Hhkb => &["F", "J"],
            KitPreset::Numpad => &["Num 5"],
            KitPreset::Iso
            | KitPreset::Spacebars
            | KitPreset::Forty
            | KitPreset::Ergo
            | KitPreset::Extensions => &[],
        };
        assert_eq!(homing, expected, "{preset}");
        for key in &kit.keys {
            let row = match key.legend.as_str() {
                "Q" | "P" => SculptRow::R2,
                "A" | "L" => SculptRow::R3,
                "Z" | "M" | "Space" => SculptRow::R4,
                _ => continue,
            };
            assert_eq!(key.cap.row(), row, "{preset}: {}", key.legend);
        }
    }

    // Fixed R4 keys stay R4 under SA while bottom-row keys follow rows.bottom.
    let sa = Rows::from(ProfileId::Sa);
    let base_sa = KitPreset::Base.kit_of(sa);
    assert!(
        base_sa
            .keys
            .iter()
            .any(|k| k.legend == "Shift" && (k.w - 1.75).abs() < 1e-6 && k.row == SculptRow::R4),
        "1.75u Shift must remain R4 in SA"
    );
    assert!(
        base_sa
            .keys
            .iter()
            .filter(|k| k.legend == "Space")
            .all(|k| k.row == SculptRow::R3),
        "Spacebars must follow SA bottom row (R3)"
    );
    let r5 = Rows::new(ProfileId::Cherry, Some(SculptRow::R5)).unwrap();
    let base_r5 = KitPreset::Base.kit_of(r5);
    assert!(
        base_r5
            .keys
            .iter()
            .filter(|k| k.legend == "Space")
            .all(|k| k.row == SculptRow::R5),
        "Spacebars must follow Cherry R5 bottom row"
    );
}

#[test]
fn presets_have_every_key_once_except_intentional_pairs() {
    use std::collections::BTreeMap;
    for preset in KitPreset::ALL {
        let kit = preset.kit();
        let mut counts: BTreeMap<(SculptRow, u64, u64, Option<CapShape>, &str), usize> =
            BTreeMap::new();
        for key in &kit.keys {
            *counts
                .entry((
                    key.row,
                    key.w.to_bits(),
                    key.h.to_bits(),
                    key.shape,
                    key.legend.as_str(),
                ))
                .or_default() += 1;
        }
        let max_allowed = |row: SculptRow, w: f64, h: f64, legend: &str| -> usize {
            match (preset, legend) {
                (KitPreset::Ergo, "Backspace" | "Enter")
                    if (w - 1.0).abs() < 1e-6 && (h - 1.0).abs() < 1e-6 =>
                {
                    2
                }
                (KitPreset::Base, "Shift") if (w - 1.0).abs() < 1e-6 => 1,
                (_, "Ctrl" | "Alt" | "Win" | "Fn" | "Shift" | "Space" | "Command" | "Option") => 2,
                (KitPreset::Base, "Delete" | "End" | "Page Down" | "Home" | "Page Up")
                    if row != SculptRow::R1 || (w - 1.0).abs() < 1e-6 && (h - 1.0).abs() < 1e-6 =>
                {
                    2
                }
                _ => 1,
            }
        };
        for ((row, w_bits, h_bits, shape, legend), count) in counts {
            let (w, h) = (f64::from_bits(w_bits), f64::from_bits(h_bits));
            let limit = max_allowed(row, w, h, legend);
            assert!(
                count <= limit,
                "{preset}: {row:?} {w}x{h} {shape:?} {legend:?} appeared {count} times (limit {limit})"
            );
        }
    }
}

#[test]
fn project_templates_have_their_kits_side_by_side() {
    for template in ProjectTemplate::ALL {
        let keyset = project(*template, &[]);
        assert_eq!(keyset.name, "Test");
        let kits = match template {
            ProjectTemplate::Minimal => 1,
            ProjectTemplate::Tkl => 2,
            ProjectTemplate::Complete => 7,
        };
        assert_eq!(keyset.kits.len(), kits);
    }

    // Complete covers every built-in example board across every (profile, bottom_row) combo.
    let combos = [
        Rows::from(ProfileId::Cherry),
        Rows::from(ProfileId::Sa),
        Rows::new(ProfileId::Cherry, Some(SculptRow::R3)).unwrap(),
        Rows::new(ProfileId::Cherry, Some(SculptRow::R5)).unwrap(),
        Rows::new(ProfileId::Sa, Some(SculptRow::R4)).unwrap(),
    ];
    for rows in combos {
        let folder = tempfile::tempdir().unwrap();
        for (file, text) in ProjectTemplate::Complete.files("All", rows).unwrap() {
            let file = folder.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let keyset = Keyset::load(folder.path()).unwrap();
        for &board in fusio_core::layout::ExampleBoard::ALL {
            let layout =
                fusio_core::layout::model::Layout::new(&board.layout(), "board.json", rows)
                    .unwrap();
            let totals = fusio_core::layout::coverage::Coverage::new(
                &fusio_core::layout::place::place(&keyset, &layout, None),
            )
            .totals;
            assert_eq!(
                totals.as_designed, totals.seats,
                "Complete missed {board} under {rows:?}: {totals:?}"
            );
            assert_eq!(totals.wrong_row, 0, "{board} under {rows:?}");
        }
    }
}
