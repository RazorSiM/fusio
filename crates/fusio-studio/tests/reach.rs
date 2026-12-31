//! How many keyboards the kits fit. The boards are made up.

use std::sync::Arc;

use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::qmk::archive::Archive;
use fusio_studio::reach::{Designs, Reach};
use fusio_studio::scaffold::Scaffold;
use serde_json::json;

/// A board with a row of as many digits, all of them labelled.
fn board(keys: usize, legend: &str) -> String {
    let keys = (0..keys).map(|x| json!({"x": x, "y": 0, "label": legend}));
    json!({"layouts": {"LAYOUT": {"layout": keys.collect::<Vec<_>>()}}}).to_string()
}

#[test]
fn designs_that_have_all_their_caps_are_counted() {
    let files = [
        // Too small to be a keyboard, and one with more of a cap than anybody has.
        ("keyboards/maker/pad/keyboard.json", board(12, "1")),
        ("keyboards/maker/ones/keyboard.json", board(40, "1")),
        ("keyboards/maker/broken/keyboard.json", "{".to_owned()),
    ];
    let files = files.map(|(path, text)| (path.to_owned(), text.into_bytes()));
    let archive = Arc::new(Archive::from_files("0123abc", "2026-12-21", files));
    let start = Scaffold::Tkl.start();
    let designs = Designs::new(archive, start.rows()).unwrap();
    let keyset = start.outlook("X").unwrap().keyset;
    let reach = designs.reach(&keyset);
    let expected = Reach {
        fitting: 0,
        keyboards: 1,
        date: "2026-12-21".to_owned(),
    };
    assert_eq!(reach, expected);

    let sa = Scaffold::Sa.start();
    assert_eq!(sa.rows().bottom, SculptRow::R3);
    let designs = designs.with_rows(ProfileId::Sa.into()).unwrap();
    let reach = designs.reach(&sa.outlook("X").unwrap().keyset);
    assert_eq!(reach.keyboards, 1);
}

#[test]
fn a_share_is_rounded_and_none_of_none_is_none() {
    let percent = |fitting, keyboards| {
        let date = String::new();
        let reach = Reach {
            fitting,
            keyboards,
            date,
        };
        reach.percent()
    };
    assert_eq!((percent(333, 2431), percent(704, 2431)), (14, 29));
    assert_eq!((percent(1, 1), percent(0, 0)), (100, 0));
}
