//! Which of many keyboards the kits cover, what the others lack, and which caps to add. The
//! keyboards are made up.

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::{Layout, Seat};
use fusio_core::layout::place::place;
use fusio_core::layout::survey::{Candidate, Family, Keyboard, NeededCap, Survey};
use fusio_core::profile::ProfileId;
use serde_json::{Value, json};

use keyset_project::{keyset, kit, project};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;

/// Seats or keys side by side, such as `Q`, `Shift R4 1.75` or `Alt/Win R4 1.5`, with their legends
/// in this field. Rows are R3 if they are not said.
fn side_by_side(caps: &str, field: &str) -> Vec<Value> {
    let mut x = 0.0;
    let caps = caps.split(", ").filter(|cap| !cap.is_empty());
    let caps = caps.map(|cap| {
        let mut words = cap.split(' ');
        let legends: Vec<String> = words
            .next()
            .unwrap()
            .split('/')
            .map(str::to_owned)
            .collect();
        let row = words.next().unwrap_or("R3");
        let width: f64 = words.next().map_or(1.0, |width| width.parse().unwrap());
        let mut cap = json!({"x": x, "y": 0, "w": width, "row": row});
        x += width;
        if field == "legend" {
            cap[field] = json!(legends[0]);
            cap["style"] = json!("alpha");
        } else {
            cap[field] = json!(legends);
        }
        cap
    });
    caps.collect()
}

fn layout(name: &str, seats: &str) -> Candidate {
    let seats = side_by_side(seats, "accepted_legends");
    let file = json!({"schema_version": 1, "name": name, "seats": seats});
    let file = serde_json::from_value(file).unwrap();
    Candidate {
        layout: Layout::new(&file, name, ProfileId::Cherry),
        is_guessed: false,
    }
}

/// A keyboard with these layouts.
fn keyboard(name: &str, layouts: &[&str]) -> Keyboard {
    let layouts = layouts.iter().zip('a'..);
    Keyboard {
        name: name.to_owned(),
        is_split: false,
        layouts: layouts
            .map(|(seats, letter)| layout(&format!("{name} {letter}"), seats))
            .collect(),
    }
}

/// Keyboards of one layout each, named by numbers.
fn keyboards(layouts: &[&str]) -> Vec<Keyboard> {
    let layouts = layouts.iter().enumerate();
    layouts
        .map(|(number, seats)| keyboard(&number.to_string(), &[seats]))
        .collect()
}

/// A keyset with a kit of these keys.
fn with(keys: &str) -> Keyset {
    let keys = json!(side_by_side(keys, "legend"));
    let files = [
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("base", &keys)),
    ];
    Keyset::load(project(&files).path()).unwrap_or_else(|problems| panic!("{problems}"))
}

fn texts(caps: &[NeededCap]) -> String {
    let caps: Vec<String> = caps.iter().map(ToString::to_string).collect();
    caps.join(", ")
}

#[test]
fn a_keyboard_is_covered_if_one_of_its_layouts_is() {
    let keyset = with("Q, W, Shift R4 2.25");
    let boards = [
        keyboard("first", &["Q, W", "Q, E"]),
        keyboard("second", &["Q, E, R", "W, Shift R4 2.25", "Q"]),
        keyboard("neither", &["Q, E, R", "Shift R4 1.75, W", "Q, W, W"]),
        // Each cap is there once.
        keyboard("twice", &["Q, Q"]),
        keyboard("other row", &["Q R2, W R3"]),
    ];
    let survey = Survey::new(&keyset, &boards, &[]);
    let of = |name: &str| {
        let report = survey
            .keyboards
            .iter()
            .find(|board| board.name == name)
            .unwrap();
        let lacks = texts(&report.lacks);
        (
            report.layout.as_str(),
            report.covered,
            report.wrong_row,
            lacks,
        )
    };
    assert_eq!(of("first"), ("first a", true, 0, String::new()));
    assert_eq!(of("second"), ("second b", true, 0, String::new()));
    // The layout that lacks the least, and of equals the first.
    let shift = "1 x 1.75u R4 Shift".to_owned();
    assert_eq!(of("neither"), ("neither b", false, 0, shift));
    assert_eq!(of("twice"), ("twice a", false, 0, "1 x 1u R3 Q".to_owned()));
    assert_eq!(of("other row"), ("other row a", true, 1, String::new()));
    let totals = survey.totals;
    assert_eq!(
        (totals.keyboards, totals.covered, totals.wrong_row),
        (5, 3, 1)
    );
}

#[test]
fn what_a_keyboard_lacks_is_what_its_own_report_says() {
    let keyset = with("Q, Alt R4 1.5, Ctrl R4 1.25");
    let seats =
        "Q, Alt/Win/Ctrl R4 1.5, Win/Super/Alt R4 1.5, Win/Super/Alt R4 1.5, Ctrl R4 1.5, F";
    let boards = keyboards(&[seats]);
    let layout = boards[0].layouts[0].layout.as_ref().unwrap();
    let report = Coverage::new(&place(&keyset, layout, None));
    let survey = Survey::new(&keyset, &boards, &[]);
    let lacks = &survey.keyboards[0].lacks;
    assert_eq!(lacks.len(), report.missing.len());
    for cap in &report.missing {
        let same = |own: &&NeededCap| own.cap == cap.cap && own.legend == cap.legend;
        let own = lacks.iter().find(same).unwrap();
        assert_eq!((&own.or, own.count), (&cap.or, cap.count));
    }
    // By row and size, as a designer lists them.
    let expected = "1 x 1u R3 F, 1 x 1.5u R4 Ctrl, 2 x 1.5u R4 Win";
    assert_eq!(texts(lacks), expected);
}

#[test]
fn keys_without_a_known_legend_are_counted_apart() {
    let keyset = with("Q, W");
    let mut boards = keyboards(&["Q, Blank", "Q, Blank, E", "Q, W"]);
    boards[1].layouts[0].is_guessed = true;
    let survey = Survey::new(&keyset, &boards, &[]);
    let totals = survey.totals;
    assert_eq!(
        (totals.covered, totals.unknown_only, totals.guessed),
        (1, 1, 1)
    );
    let of = |board: usize| {
        let report = &survey.keyboards[board];
        (report.covered, report.unknown, texts(&report.lacks))
    };
    assert_eq!(of(0), (false, 1, String::new()));
    assert_eq!(of(1), (false, 1, "1 x 1u R3 E".to_owned()));
    // Nobody is told to buy a blank for a knob.
    assert_eq!(survey.near_misses.len(), 1);
    assert_eq!(survey.advice.len(), 1);
    assert_eq!(texts(&survey.advice[0].add), "1 x 1u R3 E");
    assert_eq!(
        (survey.advice[0].wins.len(), survey.advice[0].covered),
        (1, 3)
    );
    // A kit that has blanks covers them.
    let survey = Survey::new(&with("Q, Blank"), &boards[..1], &[]);
    assert_eq!((survey.totals.covered, survey.totals.unknown_only), (1, 0));
}

#[test]
fn a_keyboard_that_cannot_be_checked_counts_nowhere() {
    let bad = |name: &str| {
        let seats = json!([
            {"x": 0, "y": 0, "row": "R3", "accepted_legends": ["Q"]},
            {"x": 0.5, "y": 0, "row": "R3", "accepted_legends": ["W"]},
        ]);
        let file = json!({"schema_version": 1, "name": name, "seats": seats});
        let file = serde_json::from_value(file).unwrap();
        Candidate {
            layout: Layout::new(&file, name, ProfileId::Cherry),
            is_guessed: false,
        }
    };
    let mut one_is_good = keyboard("one", &["Q"]);
    one_is_good.layouts.insert(0, bad("bad"));
    let mut none = keyboard("none", &[]);
    none.layouts.extend([bad("bad"), bad("worse")]);
    let empty = keyboard("empty", &[]);
    let survey = Survey::new(&with("Q"), &[one_is_good, none, empty], &[]);
    let totals = survey.totals;
    assert_eq!(
        (totals.keyboards, totals.covered, totals.unchecked),
        (1, 1, 2)
    );
    let reasons = survey
        .unchecked
        .iter()
        .map(|board| (&*board.name, &*board.reason));
    let reasons: Vec<_> = reasons.collect();
    assert_eq!(reasons[0].0, "none");
    assert!(reasons[0].1.starts_with("bad: seats[1]"), "{reasons:?}");
    assert!(reasons[0].1.ends_with("[overlapping-seats]"), "{reasons:?}");
    assert_eq!(reasons[1], ("empty", "it has no layout"));
    let text = survey.to_string();
    assert!(
        text.contains("could not be checked, and count nowhere: 2\n"),
        "{text}"
    );
}

#[test]
fn near_misses_are_grouped_by_what_is_missing() {
    let boards = keyboards(&[
        "Q, E, Shift R4 1.75",
        "Q, Shift R4 1.75",
        "Shift R4 1.75, Q",
        // Another legend would do as well, but it is the same cap.
        "Q, Shift/Fn R4 1.75",
        "Q, E",
        "Q, E, R, T",
        "Q, E, R, T, Y",
        "Q",
    ]);
    let survey = Survey::new(&with("Q"), &boards, &[]);
    let misses = survey.near_misses.iter();
    let misses: Vec<(String, String)> = misses
        .map(|miss| (texts(&miss.lacks), miss.keyboards.join(" ")))
        .collect();
    let expected = [
        ("1 x 1.75u R4 Shift", "1 2 3"),
        ("1 x 1u R3 E", "4"),
        ("1 x 1u R3 E, 1 x 1u R3 R, 1 x 1u R3 T", "5"),
        ("1 x 1u R3 E, 1 x 1.75u R4 Shift", "0"),
    ];
    let expected = expected.map(|(caps, names)| (caps.to_owned(), names.to_owned()));
    assert_eq!(misses, expected);
}

/// What the steps add, how many keyboards each wins, and how many are covered then.
fn advice(survey: &Survey) -> Vec<(String, usize, usize)> {
    let steps = survey.advice.iter();
    steps
        .map(|step| (texts(&step.add), step.wins.len(), step.covered))
        .collect()
}

#[test]
fn advice_weighs_keyboards_against_caps() {
    // One cap that wins two goes before two caps that win two more, and those before three.
    let boards = keyboards(&[
        "Q",
        "Q, E",
        "Q, E",
        "Q, R, T",
        "Q, R, T",
        "Q, Y, U, I",
        "Q, E, R, T",
        "Q, 1, 2, 3, 4, 5, 6, 7",
    ]);
    let survey = Survey::new(&with("Q"), &boards, &[]);
    let expected = [
        ("1 x 1u R3 E, 1 x 1u R3 R, 1 x 1u R3 T", 5, 6),
        ("1 x 1u R3 I, 1 x 1u R3 U, 1 x 1u R3 Y", 1, 7),
        // Seven caps are more than a step has, so the last one stays out.
    ];
    let expected = expected.map(|(caps, wins, all)| (caps.to_owned(), wins, all));
    assert_eq!(advice(&survey), expected);
    let survey = Survey::new(&with("Q"), &boards[..4], &[]);
    let expected = [("1 x 1u R3 E", 2, 3), ("1 x 1u R3 R, 1 x 1u R3 T", 1, 4)];
    let expected = expected.map(|(caps, wins, all)| (caps.to_owned(), wins, all));
    assert_eq!(advice(&survey), expected);
}

#[test]
fn caps_that_have_nothing_to_do_with_each_other_are_steps_of_their_own() {
    // By the measure alone, all five caps would be one step that wins 14.
    let boards = [
        vec!["Q, Ctrl R4 1.5, Alt R4 1.5"; 6],
        // These belong together, as one of them wins only two of the six.
        vec!["Q, 5"; 2],
        vec!["Q, 5, 5"; 4],
        vec!["Q, F13 R1 1"; 2],
    ];
    let survey = Survey::new(&with("Q"), &keyboards(&boards.concat()), &[]);
    let expected = [
        ("1 x 1.5u R4 Alt, 1 x 1.5u R4 Ctrl", 6, 6),
        ("2 x 1u R3 5", 6, 12),
        ("1 x 1u R1 F13", 2, 14),
    ];
    let expected = expected.map(|(caps, wins, all)| (caps.to_owned(), wins, all));
    assert_eq!(advice(&survey), expected);
}

#[test]
fn a_step_wins_what_the_rules_say() {
    // The kit's Win is on the only seat that takes nothing else, and an added Alt frees none. But
    // with an Alt, the first board's Win can go where only it fits.
    let keyset = with("Q, Win R4 1.5");
    let boards = keyboards(&["Q, Alt/Win R4 1.5, Win R4 1.5", "Q, Alt R4 1.5"]);
    let survey = Survey::new(&keyset, &boards, &[]);
    assert_eq!(advice(&survey), [("1 x 1.5u R4 Alt".to_owned(), 2, 2)]);
    // Modifiers that stand for each other: two Alts would win all three as well, but most ask for
    // these.
    let boards = keyboards(&[
        "Win/Alt R4 1.25, Ctrl/Alt R4 1.25",
        "Win/Alt R4 1.25, Ctrl/Alt R4 1.25",
        "Alt/Win R4 1.25, Alt/Ctrl R4 1.25",
    ]);
    let survey = Survey::new(&with("Q"), &boards, &[]);
    let expected = "1 x 1.25u R4 Ctrl, 1 x 1.25u R4 Win".to_owned();
    assert_eq!(advice(&survey), [(expected, 3, 3)]);
}

#[test]
fn a_step_that_would_win_nothing_is_none() {
    // The first board lacks an E for its third seat. But as soon as there is one, the rules give it
    // to the first seat, the Q to the last, and the blank to the one that nobody knows the legend
    // of. That is as good for them, and the third seat still has none. It takes two.
    let keyset = with("Blank, Q");
    let boards = keyboards(&["E/Q R2, Blank R2, E R2, P/Blank/Q", "Q, T", "Q, E R2"]);
    let lacks = &Survey::new(&keyset, &boards, &[]).keyboards[0].lacks;
    assert_eq!(texts(lacks), "1 x 1u R2 E");
    let with_it = Survey::new(&with("Blank, Q, E R2"), &boards[..1], &[]);
    assert_eq!(texts(&with_it.keyboards[0].lacks), "1 x 1u R2 E");

    let step = |cap: &str, wins, covered| (cap.to_owned(), wins, covered);
    let survey = Survey::new(&keyset, &boards[..1], &[]);
    assert_eq!(advice(&survey), [step("2 x 1u R2 E", 1, 1)]);
    // What wins as much with fewer caps goes before it now.
    let survey = Survey::new(&keyset, &boards[..2], &[]);
    let expected = [step("1 x 1u R3 T", 1, 1), step("2 x 1u R2 E", 1, 2)];
    assert_eq!(advice(&survey), expected);
    // A board that one E is enough for does not hide it.
    let survey = Survey::new(&keyset, &boards, &[]);
    let expected = [step("2 x 1u R2 E", 2, 2), step("1 x 1u R3 T", 1, 3)];
    assert_eq!(advice(&survey), expected);
    // Without a kit nobody knows what a cap prints, so none ever helps. Looking for one ends all
    // the same.
    let mut no_kits = keyset;
    no_kits.kits.clear();
    assert_eq!(advice(&Survey::new(&no_kits, &boards, &[])), []);
}

#[test]
fn a_kit_with_the_added_caps_covers_what_was_promised() {
    let boards = keyboards(&[
        "Q, W, E",
        "Q, Shift R4 1.75, Alt/Win R4 1.5",
        "Shift R4 1.75",
        "Q, W, Shift R4 1.75, Win/Alt R4 1.5",
        "Q, W, W",
    ]);
    let survey = Survey::new(&with("Q"), &boards, &[]);
    let mut keys = "Q".to_owned();
    for step in &survey.advice {
        for cap in &step.add {
            let key = format!(", {} {} {}", cap.legend, cap.cap.row(), cap.cap.width());
            keys += &key.repeat(cap.count);
        }
        let again = Survey::new(&with(&keys), &boards, &[]);
        assert_eq!(again.totals.covered, step.covered, "{keys}");
    }
    assert_eq!(survey.advice.last().unwrap().covered, 5);
}

#[test]
fn the_same_input_gives_the_same_report() {
    let rows = [
        "Q, W",
        "E, R",
        "Alt/Win R4 1.5",
        "Win/Alt R4 1.5",
        "Shift R4 1.75, T",
    ];
    let boards: Vec<Keyboard> = (0..200)
        .map(|n| {
            let (a, b, c) = (rows[n % 5], rows[n / 5 % 5], rows[n / 25 % 5]);
            keyboard(
                &n.to_string(),
                &[&format!("{a}, {b}"), &format!("{b}, {c}, {a}")],
            )
        })
        .collect();
    let keyset = with("Q, W, E");
    let first = Survey::new(&keyset, &boards, &boards[..5]);
    for _ in 0..5 {
        assert_eq!(Survey::new(&keyset, &boards, &boards[..5]), first);
    }
    assert_eq!(first.standard.len(), 5);
    let text = first.to_string();
    assert!(text.contains("Of 5 standard layouts"), "{text}");
}

/// A board of rows, each its height and the widths of its keys. A negative one is a gap.
fn shape(rows: &[(f64, &[f64])]) -> Layout {
    let seats = rows.iter().flat_map(|(y, widths)| {
        let mut x = 0.0;
        let seats = widths.iter().filter_map(move |width| {
            let at = x;
            x += width.abs();
            let seat = json!({"x": at, "y": y, "w": width, "row": "R3", "accepted_legends": ["A"]});
            (*width > 0.0).then_some(seat)
        });
        seats.collect::<Vec<_>>()
    });
    let file = json!({"schema_version": 1, "name": "Shape", "seats": seats.collect::<Value>()});
    Layout::new(
        &serde_json::from_value(file).unwrap(),
        "x",
        ProfileId::Cherry,
    )
    .unwrap()
}

fn family(layout: Layout, is_split: bool) -> Family {
    let board = Keyboard {
        name: "x".to_owned(),
        is_split,
        layouts: vec![Candidate {
            layout: Ok(layout),
            is_guessed: false,
        }],
    };
    let survey = Survey::new(&with("Q"), &[board], &[]);
    assert_eq!(survey.families.len(), 1);
    survey.families[0].family
}

#[test]
fn a_keyboards_kind_is_its_shape() {
    let ones = |count: usize| vec![1.0; count];
    let joined = |parts: &[&[f64]]| parts.concat();
    let number = joined(&[&ones(13), &[2.0]]);
    let second = joined(&[&[1.5], &ones(12), &[1.5]]);
    let third = joined(&[&[1.75], &ones(11), &[2.25]]);
    let fourth = joined(&[&[2.25], &ones(10), &[2.75]]);
    let last = vec![1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25];
    // The five rows of a 60, each with this to its right, below a function row if there is one.
    let board = |functions: Option<&[f64]>, right: &[f64]| {
        let rows = [&number, &second, &third, &fourth, &last];
        let mut all: Vec<(f64, Vec<f64>)> = Vec::new();
        all.extend(functions.map(|widths| (0.0, widths.to_vec())));
        for (y, row) in rows.into_iter().enumerate() {
            all.push((y as f64 + 1.25, joined(&[row, right])));
        }
        let rows: Vec<(f64, &[f64])> = all.iter().map(|(y, row)| (*y, row.as_slice())).collect();
        shape(&rows)
    };
    let functions = joined(&[&[1.0, -1.0], &ones(12)]);
    let functions = Some(functions.as_slice());
    let navigation: &[f64] = &[-0.25, 1.0, 1.0, 1.0];
    let numpad = joined(&[navigation, &[-0.25], &ones(4)]);
    for (layout, expected) in [
        (board(None, &[]), Family::Sixty),
        (board(None, &[1.0]), Family::SixtyFive),
        (board(functions, &[1.0]), Family::SeventyFive),
        (board(functions, navigation), Family::Tkl),
        // As wide as a TKL, but with a numpad.
        (board(functions, &[1.0; 4]), Family::NinetySix),
        (board(functions, &[1.0; 5]), Family::NinetySix),
        (board(functions, &numpad), Family::FullSize),
        (
            shape(&[
                (0.0, &ones(12)),
                (
                    1.0,
                    &[1.25, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.75],
                ),
                (2.0, &ones(12)),
                (3.0, &ones(12)),
            ]),
            Family::Forty,
        ),
        (
            shape(&[
                (0.0, &ones(12)),
                (1.0, &ones(12)),
                (2.0, &ones(12)),
                (
                    3.0,
                    &[1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0],
                ),
            ]),
            Family::Ortho,
        ),
        (shape(&[(0.0, &ones(3))]), Family::Other),
    ] {
        assert_eq!(family(layout.clone(), false), expected);
        // That cannot be seen by the shape.
        assert_eq!(family(layout, true), Family::Split);
    }
    // An Alice as it is drawn without its angles.
    let half = ones(8);
    let row = joined(&[&half, &[-1.0], &half]);
    let bars: &[f64] = &[1.5, -2.0, 1.5, 2.0, 1.0, -1.0, 2.75, 1.5, -2.0, 1.5];
    let alice = shape(&[
        (0.0, &row),
        (1.0, &row),
        (2.0, &row),
        (3.0, &row),
        (4.0, bars),
    ]);
    assert_eq!(family(alice, false), Family::Alice);
}

fn example(board: ExampleBoard) -> Layout {
    Layout::new(&board.layout(), "x", ProfileId::Cherry).unwrap()
}

#[test]
fn an_alice_can_be_turned() {
    for board in [
        ExampleBoard::Alice,
        ExampleBoard::AliceArrows,
        ExampleBoard::AliceArrowsIso,
    ] {
        assert_eq!(family(example(board), false), Family::Alice, "{board}");
        assert_eq!(family(example(board), true), Family::Split, "{board}");
    }
}

#[test]
fn turned_keys_alone_make_no_alice() {
    // The Alice with its turned keys changed.
    let changed = |change: fn(&mut Seat)| {
        let mut alice = example(ExampleBoard::Alice);
        let seats = alice.seats.iter_mut();
        seats
            .filter(|seat| seat.rotation_deg != 0.0)
            .for_each(change);
        alice
    };
    // Three rows of twelve with a fan of three thumb keys on each side, the inner ones 2u wide.
    let mut fans = shape(&[
        (0.0, &[1.0; 12]),
        (1.0, &[1.0; 12]),
        (2.0, &[1.0; 12]),
        (4.0, &[1.0, 1.0, 2.0, -4.0, 2.0, 1.0, 1.0]),
    ]);
    let angles = [10.0, 20.0, 30.0, -30.0, -20.0, -10.0];
    for (seat, degrees) in fans.seats[36..].iter_mut().zip(angles) {
        seat.rotation_deg = degrees;
    }
    // The same with thumb keys that are all turned by as much.
    let mut clusters = fans.clone();
    for seat in &mut clusters.seats[36..] {
        seat.rotation_deg = 15.0_f64.copysign(seat.rotation_deg);
    }
    let mut pad = shape(&[(0.0, &[1.0; 3]), (1.0, &[1.0; 3]), (2.0, &[2.0, 1.0])]);
    pad.seats[7].rotation_deg = 45.0;
    for (what, layout) in [
        ("a split drawn as one", example(ExampleBoard::Split3x6)),
        ("fans of thumb keys", fans),
        ("clusters of thumb keys", clusters),
        ("a pad with a turned key", pad),
        (
            "blocks that lean to each other",
            changed(|seat| seat.rotation_deg = -seat.rotation_deg),
        ),
        (
            "one turned block",
            changed(|seat| seat.rotation_deg = seat.rotation_deg.max(0.0)),
        ),
        (
            "blocks without a spacebar",
            changed(|seat| seat.rect.x1 = seat.rect.x0 + 1.0),
        ),
    ] {
        assert_eq!(family(layout, false), Family::Other, "{what}");
    }
}

#[test]
fn the_text_says_where_keys_without_a_known_legend_are_left_out() {
    let sentence = |survey: &Survey| {
        let text = survey.to_string();
        let mut lines = text.lines().map(str::to_owned);
        lines.find(|line| line.starts_with("Keys whose legend nobody knows"))
    };
    let said = |text: &str| {
        Some(format!(
            "Keys whose legend nobody knows are left out {text}."
        ))
    };
    let survey = |board: &str| Survey::new(&with("Q"), &keyboards(&[board]), &[]);
    let both = survey("Q, E");
    assert_eq!(sentence(&both), said("of both"));
    // Four caps are no near miss, but a step.
    let only_advice = survey("Q, E, R, T, Y");
    assert_eq!(
        (only_advice.near_misses.len(), only_advice.advice.len()),
        (0, 1)
    );
    assert_eq!(sentence(&only_advice), said("here"));
    let only_misses = Survey {
        advice: Vec::new(),
        ..both
    };
    assert_eq!(sentence(&only_misses), said("here"));
    assert_eq!(sentence(&survey("Q, Blank")), None);
}

#[test]
fn the_text_is_for_a_designer() {
    let mut boards = keyboards(&["Q", "Q R2", "Q, Blank", "Q, Shift R4 1.75", "Q, E, R, T, Y"]);
    boards[2].layouts[0].is_guessed = true;
    let standard = [keyboard("one", &["Q"]), keyboard("two", &["Q, W"])];
    let survey = Survey::new(&with("Q"), &boards, &standard);
    assert_eq!(
        survey.to_string(),
        "\
The kits cover 2 of 5 keyboards (40 %).
On 1 of these, some caps are sculpted for another row.
They cover 1 more but for keys whose legend nobody knows, such as a knob.

Kind       Keyboards  Covered
other              5        2       40 %

Of 2 standard layouts the kits cover 1:
  one

Keyboards that lack one to three caps: 1
     1  1 x 1.75u R4 Shift

Caps that would win the most, each step added to those before:
  1. 1 x 1.75u R4 Shift
     1 more, 4 in all (80 %)
  2. 1 x 1u R3 E, 1 x 1u R3 R, 1 x 1u R3 T, 1 x 1u R3 Y
     1 more, 5 in all (100 %)
Keys whose legend nobody knows are left out of both.

Keyboards on which some legends are a guess by where the keys are: 1
"
    );
}
