//! Cap identity: text in and out, which combinations are caps, and where things are in plan.

use std::collections::{BTreeSet, HashSet};

use fusio_core::profile::params::{CapParams, RectOutline, Solid};
use fusio_core::profile::spec::{CapSpec, SpecError, catalogue};
use fusio_core::profile::{CapShape, Homing, ProfileId, SculptRow};
use glam::DVec2;

const CHERRY: ProfileId = ProfileId::Cherry;

fn cap(text: &str) -> CapSpec {
    text.parse().unwrap()
}

fn error(text: &str) -> SpecError {
    text.parse::<CapSpec>().unwrap_err()
}

/// A row and sizes that a shape comes in.
fn samples(shape: CapShape) -> (SculptRow, Vec<[f64; 2]>) {
    match shape {
        CapShape::Plain => (
            SculptRow::R4,
            vec![[0.75, 1.0], [1.0, 1.0], [1.0, 2.0], [2.0833, 1.0]],
        ),
        CapShape::Convex => (SculptRow::R4, vec![[6.25, 1.0], [10.0, 1.0]]),
        CapShape::Stepped => (SculptRow::R3, vec![[1.25, 1.0], [1.75, 1.0]]),
        CapShape::Iso => (SculptRow::R3, vec![[1.5, 2.0]]),
        CapShape::BigEnter => (SculptRow::R2, vec![[2.25, 2.0]]),
        CapShape::Releg => (SculptRow::R1, vec![[1.0, 1.0], [2.0, 1.0]]),
    }
}

fn homings() -> impl Iterator<Item = Option<Homing>> {
    [None]
        .into_iter()
        .chain(Homing::ALL.iter().copied().map(Some))
}

#[test]
fn every_combination_round_trips_or_is_refused() {
    let mut made = BTreeSet::new();
    for &shape in CapShape::ALL {
        let (row, sizes) = samples(shape);
        for size in sizes {
            for homing in homings() {
                for window in [false, true] {
                    let Ok(spec) = CapSpec::new(CHERRY, row, size, shape, homing, window) else {
                        continue;
                    };
                    let text = spec.to_string();
                    assert_eq!(cap(&text), spec, "{text}");
                    assert_eq!(cap(&text.to_uppercase()), spec, "{text}");
                    // Whatever the name says is in the parts: nothing is dropped silently.
                    let resolved = spec.resolve();
                    let bumped = resolved
                        .body
                        .iter()
                        .any(|p| matches!(p.solid, Solid::Capsule(_)));
                    assert_eq!(bumped, spec.homing_mark().is_some(), "{text}");
                    let two_pieces = window || shape == CapShape::Releg;
                    assert_eq!(!resolved.clear.is_empty(), two_pieces, "{text}");
                    made.insert((shape, homing, window));
                }
            }
        }
    }
    let allowed: BTreeSet<_> = CapShape::ALL
        .iter()
        .flat_map(|&shape| homings().flat_map(move |h| [(shape, h, false), (shape, h, true)]))
        .filter(|&(shape, homing, window)| match shape {
            CapShape::Plain => true,
            CapShape::Convex => homing != Some(Homing::Scoop),
            CapShape::Stepped => homing.is_none(),
            CapShape::Iso | CapShape::BigEnter | CapShape::Releg => homing.is_none() && !window,
        })
        .collect();
    assert_eq!(made, allowed);
}

#[test]
fn text_is_read_leniently_and_written_canonically() {
    for (text, canonical) in [
        (
            "CHE R3 1.75u stepped window",
            "cherry R3 1.75u stepped window",
        ),
        (
            "cherry r3 1.75U Window STEPPED",
            "cherry R3 1.75u stepped window",
        ),
        ("  cherry  R1 1.00x1u  plain ", "cherry R1 1u"),
        ("cherry R3 1X2u", "cherry R3 1x2u"),
        ("cherry R4 1u window nub", "cherry R4 1u nub window"),
        ("cherry R4 6.25u convex", "cherry R4 6.25u convex"),
    ] {
        assert_eq!(cap(text).to_string(), canonical, "{text}");
    }
}

#[test]
fn sizes_are_exact_decimals() {
    // The parsed number is the decimal's own, so rules see 1.1 and not a neighbour of it.
    for steps in 7500..=100_000_u32 {
        let width = f64::from(steps) / 10_000.0;
        let spec = CapSpec::new(
            CHERRY,
            SculptRow::R3,
            [width, 1.0],
            CapShape::Plain,
            None,
            false,
        );
        assert_eq!(spec.unwrap().width().to_bits(), width.to_bits());
    }
    // Sizes that were added up are the size that was meant.
    let summed = CapSpec::new(
        CHERRY,
        SculptRow::R1,
        [0.7 + 0.1 + 0.3, 1.0],
        CapShape::Plain,
        None,
        false,
    );
    assert_eq!(summed.unwrap(), cap("cherry R1 1.1u"));
    let distinct: HashSet<_> = catalogue(CHERRY).into_iter().collect();
    assert_eq!(distinct.len(), catalogue(CHERRY).len());
    assert!(cap("cherry R3 1.25u") < cap("cherry R3 1.5u"));
}

#[test]
fn problems_name_the_bad_word_and_what_is_allowed() {
    for (text, code, message) in [
        (
            "cherry R3",
            "incomplete-cap",
            "cap 'cherry R3' is incomplete (expected '<profile> <row> <width>[x<height>]u [shape] \
             [homing] [window]')",
        ),
        (
            "oem R3 1u",
            "unknown-cap-word",
            "unknown profile 'oem' (one of: cherry, sa)",
        ),
        (
            "cherry R7 1u",
            "unknown-cap-word",
            "unknown row 'R7' (one of: R0, R1, R2, R3, R4, R5)",
        ),
        (
            "cherry R3 1u barr",
            "unknown-cap-word",
            "unknown cap feature 'barr' (one of: plain, convex, stepped, iso, big-enter, releg, \
             bar, nub, scoop, window)",
        ),
        (
            "cherry R3 1.75",
            "bad-cap-size",
            "bad size '1.75' (expected units such as '1.75u', or width by height such as '1x2u')",
        ),
        (
            "cherry R3 1u bar nub",
            "repeated-cap-word",
            "'nub' is one homing too many (a cap has at most one)",
        ),
        (
            "cherry R3 11u",
            "cap-size-not-allowed",
            "plain caps cannot be 11u (allowed: 0.75u to 10x3u)",
        ),
        (
            "cherry R3 1u stepped",
            "cap-size-not-allowed",
            "stepped caps cannot be 1u (allowed: 1.25u to 10u)",
        ),
        (
            "cherry R3 2.25x2u iso",
            "cap-size-not-allowed",
            "iso caps cannot be 2.25x2u (allowed: 1.5x2u)",
        ),
        (
            "cherry R2 1.5x2u iso",
            "wrong-cap-row",
            "iso caps are R3, not R2",
        ),
        (
            "cherry R3 1.75u stepped bar",
            "homing-not-allowed",
            "stepped caps cannot have a homing bar (allowed: none)",
        ),
        (
            "cherry R4 2u convex scoop",
            "homing-not-allowed",
            "convex caps cannot have a homing scoop (allowed: bar, nub)",
        ),
        (
            "cherry R1 1u releg window",
            "window-not-allowed",
            "releg caps cannot have a window (allowed on: plain, convex, stepped)",
        ),
    ] {
        let error = error(text);
        assert_eq!((error.code(), error.to_string().as_str()), (code, message));
    }
}

#[test]
fn a_size_is_a_plain_decimal() {
    for size in [
        "u", "xu", "1xu", "x2u", "infu", "nanu", "1e0u", "+1u", "-1u", "1..5u", "1x2x3u", "1,5u",
    ] {
        let text = format!("cherry R3 {size}");
        assert_eq!(error(&text), SpecError::BadSize(size.to_owned()));
    }
    for width in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        let made = CapSpec::new(
            CHERRY,
            SculptRow::R3,
            [width, 1.0],
            CapShape::Plain,
            None,
            false,
        );
        assert_eq!(made.unwrap_err().code(), "cap-size-not-allowed");
    }
}

#[test]
fn footprints_are_the_key_less_the_gap() {
    let points = |text: &str| cap(text).footprint();
    let v = DVec2::new;
    assert_eq!(
        points("cherry R3 1u"),
        [
            v(-9.05, -9.05),
            v(9.05, -9.05),
            v(9.05, 9.05),
            v(-9.05, 9.05)
        ]
    );
    // Each L is its two rows, both flush right; the wider row keeps its half of the gap.
    let iso = points("cherry R3 1.5x2u iso");
    assert_eq!(iso.len(), 6);
    assert!(iso[4].abs_diff_eq(v(-13.8125, 0.475), 1e-12), "{iso:?}");
    assert!(iso[5].abs_diff_eq(v(-9.05, 0.475), 1e-12), "{iso:?}");
    let big = points("cherry R2 2.25x2u big-enter");
    assert!(big[3].abs_diff_eq(v(-6.66875, 18.575), 1e-12), "{big:?}");
    assert!(big[4].abs_diff_eq(v(-6.66875, -0.475), 1e-12), "{big:?}");
    for outline in [iso, big] {
        let area: f64 = (0..6)
            .map(|i| outline[i].perp_dot(outline[(i + 1) % 6]) / 2.0)
            .sum();
        assert!(area > 0.0, "counter-clockwise");
    }

    let cells = |text: &str| -> Vec<[f64; 4]> {
        let cells = cap(text).cells();
        cells.iter().map(|r| [r.x0, r.y0, r.x1, r.y1]).collect()
    };
    assert_eq!(cells("cherry R3 1x2u"), [[0.0, 0.0, 1.0, 2.0]]);
    assert_eq!(
        cells("cherry R3 1.5x2u iso"),
        [[0.0, 0.0, 1.5, 1.0], [0.25, 1.0, 1.5, 2.0]]
    );
    assert_eq!(
        cells("cherry R2 2.25x2u big-enter"),
        [[0.75, 0.0, 2.25, 1.0], [0.0, 1.0, 2.25, 2.0]]
    );
}

#[test]
fn homing_marks_lie_on_the_printed_top() {
    let mark = cap("cherry R3 1u bar").homing_mark().unwrap();
    assert!((mark.width() - 3.8776).abs() < 1e-9 && (mark.height() - 0.6828).abs() < 1e-9);
    assert!((mark.center().y + 3.7227).abs() < 1e-9);
    for row in SculptRow::ALL {
        for features in ["0.75u bar", "1u nub", "1x2u bar", "6.25u convex bar"] {
            let spec = cap(&format!("cherry {row} {features}"));
            assert!(
                spec.top_rect().contains_rect(spec.homing_mark().unwrap()),
                "{spec}"
            );
        }
    }
    assert_eq!(cap("cherry R3 1u scoop").homing_mark(), None);
    assert_eq!(cap("cherry R3 1u").homing_mark(), None);
}

/// Every rectangular loft in a list of parts.
fn lofts<'a>(solid: &'a Solid, found: &mut Vec<&'a CapParams>) {
    match solid {
        Solid::Cap(cap) => found.push(cap),
        Solid::Tree(parts) => parts.iter().for_each(|p| lofts(&p.solid, found)),
        Solid::Poly(_) | Solid::Capsule(_) | Solid::Prism(_) => {}
    }
}

/// Whether an outline's corners leave some of every side between them.
fn corners_fit(o: &RectOutline) -> bool {
    let (width, height) = (o.sides.right - o.sides.left, o.sides.back - o.sides.front);
    let c = &o.corners;
    c.back_left.x + c.back_right.x < width
        && c.front_left.x + c.front_right.x < width
        && c.front_left.y + c.back_left.y < height
        && c.front_right.y + c.back_right.y < height
}

#[test]
fn the_rules_hold_over_the_whole_range_of_sizes() {
    let mut checked = 0;
    for &shape in CapShape::ALL {
        for &row in SculptRow::ALL {
            for homing in homings() {
                for size in (15..=200).flat_map(|w| [4, 5, 8, 12].map(|h| [w, h])) {
                    let size = [f64::from(size[0]) / 20.0, f64::from(size[1]) / 4.0];
                    let Ok(spec) = CapSpec::new(CHERRY, row, size, shape, homing, false) else {
                        continue;
                    };
                    let resolved = spec.resolve();
                    let mut found = Vec::new();
                    for part in resolved.body.iter().chain(&resolved.clear) {
                        lofts(&part.solid, &mut found);
                    }
                    for cap in found {
                        assert!(corners_fit(&cap.foot) && corners_fit(&cap.top), "{spec}");
                        let (foot, top) = (&cap.foot.sides, &cap.top.sides);
                        assert!(
                            foot.left < top.left
                                && top.right < foot.right
                                && foot.front < top.front
                                && top.back < foot.back,
                            "{spec}: the top hangs over the foot"
                        );
                        for x in [top.left, top.right] {
                            for y in [top.front, top.back] {
                                let z = cap.dish.z(DVec2::new(x, y));
                                assert!(z > 1.0, "{spec}: the top runs down to the foot");
                            }
                        }
                    }
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 10_000, "{checked}");
}
