//! From a keyboard's name to its layouts, on made-up repositories.

use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::board::{Board, BoardKey, Boards};
use fusio_core::{Diagnostic, FusioError};
use serde_json::{Value, json};

/// An archive of these files, by their paths under `keyboards/`, or from the root with a `/`.
fn archive(files: &[(&str, &str)]) -> Archive {
    let files = files.iter().map(|(path, text)| {
        let path = match path.strip_prefix('/') {
            Some(path) => path.to_owned(),
            None => format!("keyboards/{path}"),
        };
        (path, text.as_bytes().to_vec())
    });
    Archive::from_files("0123abc", "2026-12-21", files)
}

/// A file with these layouts, each a row of as many 1u keys.
fn rows(layouts: &[(&str, usize)]) -> String {
    let layouts = layouts.iter().map(|(name, count)| {
        let keys: Vec<Value> = (0..*count).map(|x| json!({"x": x, "y": 0})).collect();
        ((*name).to_owned(), json!({"layout": keys}))
    });
    json!({"layouts": layouts.collect::<Value>()}).to_string()
}

fn find(files: &[(&str, &str)], name: &str) -> Result<Board, FusioError> {
    Boards::new(&archive(files)).find(name)
}

/// The names of a board's layouts with the number of their keys.
fn layouts(board: &Board) -> Vec<(&str, usize)> {
    let layouts = board.layouts.iter();
    let layouts = layouts.map(|layout| (layout.name.as_str(), layout.keys.len()));
    layouts.collect()
}

/// The keys of a board with one layout that has these.
fn keys(keys: &Value) -> Vec<BoardKey> {
    let file = json!({"layouts": {"LAYOUT": {"layout": keys}}}).to_string();
    let board = find(&[("board/keyboard.json", &file)], "board").unwrap();
    board.layout(None).unwrap().keys.clone()
}

/// The one problem of the input that this is.
fn problem<T>(result: Result<T, FusioError>) -> Diagnostic {
    match result {
        Err(FusioError::Validation(problems)) if problems.len() == 1 => {
            problems.into_iter().next().unwrap()
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("there is no problem"),
    }
}

/// What is wrong with a file of QMK's.
fn unreadable<T>(result: Result<T, FusioError>) -> Diagnostic {
    match result {
        Err(FusioError::External(problem)) => {
            assert_eq!(problem.code, "unreadable-board");
            problem
        }
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("there is no problem"),
    }
}

// ------------------------------------------------------------------------------------- the files

#[test]
fn a_board_has_what_every_folder_on_the_way_says_and_the_deepest_wins() {
    let files = [
        ("maker/info.json", rows(&[("LAYOUT_a", 1), ("LAYOUT_b", 1)])),
        (
            "maker/board/info.json",
            rows(&[("LAYOUT_b", 2), ("LAYOUT_c", 2)]),
        ),
        (
            "maker/board/rev1/info.json",
            rows(&[("LAYOUT_c", 3), ("LAYOUT_d", 3)]),
        ),
        ("maker/board/rev1/keyboard.json", rows(&[("LAYOUT_d", 4)])),
        ("maker/board/rev2/keyboard.json", rows(&[("LAYOUT_e", 5)])),
        ("maker/other/keyboard.json", rows(&[("LAYOUT_f", 6)])),
    ];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));

    let board = find(&files, "maker/board/rev1").unwrap();
    assert_eq!(board.name, "maker/board/rev1");
    assert!(!board.standard);
    let expected = [
        ("LAYOUT_a", 1),
        ("LAYOUT_b", 2),
        ("LAYOUT_c", 3),
        ("LAYOUT_d", 4),
    ];
    assert_eq!(layouts(&board), expected);
    let other = find(&files, "maker/other").unwrap();
    assert_eq!(
        layouts(&other),
        [("LAYOUT_a", 1), ("LAYOUT_b", 1), ("LAYOUT_f", 6)]
    );
}

#[test]
fn a_revision_can_say_that_it_is_no_split() {
    let keys = rows(&[("LAYOUT", 4)]);
    let files = [
        (
            "board/info.json",
            r#"{"split": {"enabled": true, "serial": {"pin": "D2"}}}"#,
        ),
        ("board/halves/keyboard.json", &keys),
        (
            "board/pins/info.json",
            r#"{"split": {"serial": {"pin": "D3"}}}"#,
        ),
        ("board/pins/keyboard.json", &keys),
        ("board/whole/info.json", r#"{"split": {"enabled": false}}"#),
        ("board/whole/keyboard.json", &keys),
        ("plain/keyboard.json", &keys),
    ];
    let split = |name| find(&files, name).unwrap().split;
    assert!(split("board/halves"));
    assert!(split("board/pins"));
    assert!(!split("board/whole"));
    assert!(!split("plain"));
}

#[test]
fn a_file_that_is_not_strict_json_is_read_all_the_same() {
    let text = r#"// Copyright of nobody
{
    "keyboard_name": "Board", // https://example.org/
    "layouts": {
        "LAYOUT": {
            "layout": [
                /* The first row, */
                {"label": "\'\"", "x": 0, "y": 0}
                {"label": "//", "x": 1, "y": 0,},
            ],
        }
    }
    "split": {"enabled": true}
}
"#;
    let board = find(&[("board/keyboard.json", text)], "board").unwrap();
    assert!(board.split);
    let labels = board.layouts[0].keys.iter().map(|key| key.label.as_deref());
    assert_eq!(labels.collect::<Vec<_>>(), [Some("'\""), Some("//")]);
}

#[test]
fn only_who_asks_for_a_broken_board_hears_of_it() {
    let good = rows(&[("LAYOUT", 4)]);
    let far = r#"{"layouts": {"LAYOUT": {"layout": [{"x": 0, "y": 0}, {"x": 1001, "y": 0}]}}}"#;
    let archive = archive(&[
        ("broken/keyboard.json", "{\n\"layouts\" {}\n}"),
        (
            "empty/keyboard.json",
            r#"{"layouts": {"LAYOUT": {"layout": []}}}"#,
        ),
        ("far/info.json", far),
        ("far/rev1/keyboard.json", &good),
        ("good/keyboard.json", &good),
    ]);
    let boards = Boards::new(&archive);

    let problem = unreadable(boards.find("broken"));
    assert_eq!(problem.file, "keyboards/broken/keyboard.json");
    assert!(problem.message.contains("line 2"), "{}", problem.message);
    let problem = unreadable(boards.find("far/rev1"));
    assert_eq!(problem.file, "keyboards/far/info.json");
    assert_eq!(problem.path, "layouts.LAYOUT.layout[1].x");
    unreadable(boards.find("far"));
    let problem = unreadable(boards.find("empty"));
    assert!(problem.message.contains("no layout"), "{}", problem.message);

    let all = boards.all();
    let all = all.iter().map(|(name, board)| (*name, board.is_ok()));
    let expected = [
        ("broken", false),
        ("empty", false),
        ("far/rev1", false),
        ("good", true),
    ];
    assert_eq!(all.collect::<Vec<_>>(), expected);
}

// -------------------------------------------------------------------------------------- the keys

#[test]
fn a_key_is_1u_and_straight_unless_the_file_says_more() {
    let read = keys(&json!([
        {"x": 0.25, "y": 3},
        {"x": 1, "y": 2, "w": 2.25, "h": 1.5, "label": "Shift", "matrix": [3, 12], "hand": "L"},
        {"x": 5, "y": 1, "r": -12, "rx": 6.5, "ry": 2},
    ]));
    let plain = BoardKey {
        x: 0.25,
        y: 3.0,
        w: 1.0,
        h: 1.0,
        r: 0.0,
        rx: 0.0,
        ry: 0.0,
        iso_enter: false,
        label: None,
        matrix: None,
    };
    let shift = BoardKey {
        x: 1.0,
        y: 2.0,
        w: 2.25,
        h: 1.5,
        label: Some("Shift".to_owned()),
        matrix: Some([3, 12]),
        ..plain.clone()
    };
    let turned = BoardKey {
        x: 5.0,
        y: 1.0,
        r: -12.0,
        rx: 6.5,
        ry: 2.0,
        ..plain.clone()
    };
    assert_eq!(read, [plain, shift, turned]);
}

#[test]
fn a_turned_key_without_a_pivot_turns_about_its_middle() {
    let read = keys(&json!([
        {"x": 4, "y": 3, "h": 2, "r": 30},
        {"x": 4, "y": 3, "h": 2},
        {"x": 4, "y": 3, "h": 2, "r": 30, "rx": null, "ry": null},
        {"x": 4, "y": 3, "h": 2, "r": 30, "rx": 4, "ry": null},
    ]));
    let pivots = read.iter().map(|key| (key.rx, key.ry));
    // One that is null is not given.
    let expected = [(4.5, 4.0), (0.0, 0.0), (4.5, 4.0), (4.0, 4.0)];
    assert_eq!(pivots.collect::<Vec<_>>(), expected);
}

#[test]
fn an_iso_enter_is_the_l_that_it_is() {
    let read = keys(&json!([
        {"x": 13.75, "y": 1, "w": 1.25, "h": 2},
        {"x": 12.75, "y": 2},
        {"x": 13.75, "y": 3, "w": 1.25},
        {"x": 16, "y": 3, "h": 2},
        {"x": 1, "y": 1, "w": 1.25, "h": 2, "r": 10},
    ]));
    let boxes = read.iter().map(|key| (key.x, key.y, key.w, key.h));
    let expected = [
        (13.5, 1.0, 1.5, 2.0),
        (12.75, 2.0, 1.0, 1.0),
        (13.75, 3.0, 1.25, 1.0),
        (16.0, 3.0, 1.0, 2.0),
        (0.75, 1.0, 1.5, 2.0),
    ];
    assert_eq!(boxes.collect::<Vec<_>>(), expected);
    let are_iso: Vec<bool> = read.iter().map(|key| key.iso_enter).collect();
    assert_eq!(are_iso, [true, false, false, false, true]);
    // It turns about the middle of the box that QMK has.
    assert_eq!((read[4].rx, read[4].ry), (1.625, 2.0));
}

#[test]
fn a_label_is_one_line_without_control_characters() {
    let read = keys(&json!([
        {"x": 0, "y": 0, "label": "!\n1"},
        {"x": 1, "y": 0, "label": "\u{1b}[2J"},
        {"x": 2, "y": 0, "label": " "},
        {"x": 3, "y": 0, "label": ""},
        {"x": 4, "y": 0, "label": null},
    ]));
    let labels: Vec<_> = read.iter().map(|key| key.label.as_deref()).collect();
    assert_eq!(labels, [Some("! 1"), Some(" [2J"), None, None, None]);
}

#[test]
fn a_key_has_a_place_and_a_size_that_can_be() {
    let whole = |key: &str| format!(r#"{{"layouts": {{"LAYOUT": {{"layout": [{key}]}}}}}}"#);
    for (key, field) in [
        (r#"{"x": 0}"#, ""),
        (r#"{"x": "0", "y": 0}"#, ".x"),
        (r#"{"x": NaN, "y": 0}"#, ".x"),
        (r#"{"x": 1e999, "y": 0}"#, ".x"),
        (r#"{"x": 0, "y": -1000.5}"#, ".y"),
        (r#"{"x": 0, "y": 0, "w": 0}"#, ".w"),
        (r#"{"x": 0, "y": 0, "h": -1}"#, ".h"),
        (r#"{"x": 0, "y": 0, "w": 1e6}"#, ".w"),
        (r#"{"x": 0, "y": 0, "r": 15, "rx": 1e6}"#, ".rx"),
    ] {
        let problem = unreadable(find(&[("board/keyboard.json", &whole(key))], "board"));
        assert_eq!(
            problem.path,
            format!("layouts.LAYOUT.layout[0]{field}"),
            "{key}"
        );
    }
}

#[test]
fn a_layout_has_400_keys_at_most() {
    let most = rows(&[("LAYOUT", 400)]);
    let board = find(&[("board/keyboard.json", &most)], "board").unwrap();
    assert_eq!(layouts(&board), [("LAYOUT", 400)]);
    let more = rows(&[("LAYOUT", 401)]);
    let problem = unreadable(find(&[("board/keyboard.json", &more)], "board"));
    assert_eq!(problem.path, "layouts.LAYOUT.layout");
    assert!(problem.message.contains("401"), "{}", problem.message);
}

// ------------------------------------------------------------------------------------- the names

#[test]
fn a_layout_is_found_with_and_without_its_prefix_in_any_case() {
    let text = rows(&[
        ("LAYOUT_60_ansi", 1),
        ("LAYOUT_60_ISO", 2),
        ("LAYOUT_60_iso", 3),
        ("LAYOUT", 4),
    ]);
    let board = find(&[("board/keyboard.json", &text)], "board").unwrap();
    let keys = |name| board.layout(Some(name)).unwrap().keys.len();
    assert_eq!(keys("LAYOUT_60_ansi"), 1);
    assert_eq!(keys("60_ansi"), 1);
    assert_eq!(keys("layout_60_Ansi"), 1);
    // One that is exactly right goes first.
    assert_eq!(keys("LAYOUT_60_ISO"), 2);
    assert_eq!(keys("LAYOUT_60_iso"), 3);
    assert_eq!(keys("layout"), 4);
}

#[test]
fn a_layout_is_found_by_its_aliases_and_is_still_one() {
    let shared =
        r#"{"layout_aliases": {"LAYOUT_all": "LAYOUT_60_ansi", "LAYOUT_old": "LAYOUT_gone"}}"#;
    let mut own: Value = serde_json::from_str(&rows(&[("LAYOUT_60_ansi", 3)])).unwrap();
    own["layout_aliases"] = json!({"LAYOUT": "LAYOUT_60_ansi"});
    let files = [
        ("board/info.json", shared),
        ("board/rev1/keyboard.json", &own.to_string()),
    ];
    let board = find(&files, "board/rev1").unwrap();

    let only = board.layout(None).unwrap();
    assert_eq!(only.name, "LAYOUT_60_ansi");
    assert_eq!(only.aliases, ["LAYOUT", "LAYOUT_all"]);
    for name in ["LAYOUT_60_ansi", "LAYOUT_all", "all", "LAYOUT", "layout"] {
        assert_eq!(board.layout(Some(name)).unwrap(), only, "{name}");
    }
    assert_eq!(
        problem(board.layout(Some("LAYOUT_old"))).code,
        "unknown-board-layout"
    );
}

#[test]
fn a_layout_of_an_aliases_name_goes_before_the_alias() {
    let shared = r#"{"layout_aliases": {"LAYOUT_all": "LAYOUT_60_ansi"}}"#;
    let own = rows(&[("LAYOUT_60_ansi", 1), ("LAYOUT_all", 2)]);
    let files = [
        ("board/info.json", shared),
        ("board/rev1/keyboard.json", &own),
    ];
    let board = find(&files, "board/rev1").unwrap();
    assert_eq!(board.layout(Some("LAYOUT_all")).unwrap().keys.len(), 2);
    assert!(board.layouts.iter().all(|layout| layout.aliases.is_empty()));
}

#[test]
fn a_revision_can_be_left_out_if_all_have_the_same_layouts() {
    let labelled = r#"{"layouts": {"LAYOUT": {"layout":
        [{"x": 0, "y": 0, "label": "A", "matrix": [0, 0]}, {"x": 1, "y": 0}]}}}"#;
    let mut files = vec![
        ("maker/board/rev1/keyboard.json", "{"),
        ("maker/board/rev2/keyboard.json", labelled),
    ];
    let (same, moved) = (
        rows(&[("LAYOUT", 2)]),
        labelled.replace("\"x\": 1", "\"x\": 1.25"),
    );
    files.push(("maker/board/rev3/keyboard.json", &same));
    let board = find(&files, "maker/board").unwrap();
    assert_eq!(board.name, "maker/board/rev2");

    files.push(("maker/board/rev4/keyboard.json", &moved));
    let problem = problem(find(&files, "maker/board"));
    assert_eq!(problem.code, "unknown-board");
    let names = "maker/board/rev1, maker/board/rev2, maker/board/rev3, maker/board/rev4";
    assert!(problem.message.ends_with(names), "{}", problem.message);
}

#[test]
fn a_makers_folder_does_not_list_hundreds_of_boards() {
    let files = (0..123).map(|index| {
        let path = format!("keyboards/maker/board{index:03}/keyboard.json");
        (path, rows(&[("LAYOUT", index % 9 + 1)]).into_bytes())
    });
    let archive = Archive::from_files("", "", files);
    let message = problem(Boards::new(&archive).find("maker")).message;
    assert!(message.contains("maker/board019 and 103 more"), "{message}");
    assert!(!message.contains("maker/board020"), "{message}");
}

#[test]
fn standard_layouts_have_the_names_of_their_folders() {
    let (ansi, alice) = (
        rows(&[("LAYOUT_60_ansi", 61)]),
        rows(&[("LAYOUT_alice", 65)]),
    );
    let own = rows(&[("LAYOUT", 64)]);
    let files = [
        ("/layouts/default/60_ansi/info.json", ansi.as_str()),
        ("/layouts/default/alice/info.json", &alice),
        ("/layouts/default/alice/default_alice/info.json", &own),
        ("/layouts/community/60_iso/info.json", &own),
        ("/layouts/default/info.json", &own),
        ("/users/somebody/info.json", &own),
        ("alice/rev1/keyboard.json", &own),
        ("maker/60_ansi/keyboard.json", &own),
        ("maker/60_ansi/keymaps/default/keymap.json", &own),
    ];
    let board = find(&files, "60_ansi").unwrap();
    assert!(board.standard);
    assert_eq!(board.name, "60_ansi");
    assert_eq!(layouts(&board), [("LAYOUT_60_ansi", 61)]);
    // A board of the same name goes first.
    let board = find(&files, "alice").unwrap();
    assert!(!board.standard);
    assert_eq!(board.name, "alice/rev1");

    let archive = archive(&files);
    let boards = Boards::new(&archive);
    let names = ["alice/rev1", "maker/60_ansi", "60_ansi"];
    assert_eq!(boards.names().collect::<Vec<_>>(), names);
    let all = boards.all().into_iter();
    let all = all.map(|(name, board)| (name, board.unwrap()));
    for (name, board) in all {
        assert_eq!(board, boards.find(name).unwrap());
    }
}

// ----------------------------------------------------------------------------------- wrong names

#[test]
fn a_wrong_name_gets_up_to_five_close_ones() {
    let keys = rows(&[("LAYOUT", 1)]);
    let mut paths = vec![
        "/layouts/default/60_ansi_tsangan/info.json".to_owned(),
        "maker/granite/rev1/keyboard.json".to_owned(),
        "maker/granite/rev2/keyboard.json".to_owned(),
        "maker/slate_65/keyboard.json".to_owned(),
        "maker/slate/pro/keyboard.json".to_owned(),
    ];
    paths.extend((0..9).map(|index| format!("other/pebble{index}/keyboard.json")));
    // A board with versions, and its neighbours in the maker's list.
    paths.extend(
        ["m0", "m1v1", "m1_rev2", "m2", "m3", "m10", "m11"]
            .map(|board| format!("third/{board}/keyboard.json")),
    );
    let files: Vec<_> = paths
        .iter()
        .map(|path| (path.as_str(), keys.as_str()))
        .collect();
    let message = |name| problem(find(&files, name)).message;
    for (asked, hint) in [
        ("60_ansi_tsangn", ": did you mean '60_ansi_tsangan'?"),
        (
            "maker/granit/rev1",
            ": did you mean 'maker/granite/rev1' or 'maker/granite/rev2'?",
        ),
        // Without the maker, or with a wrong one.
        ("granite", ": did you mean 'maker/granite'?"),
        ("nobody/granite", ": did you mean 'maker/granite'?"),
        ("Slate 65", ": did you mean 'maker/slate_65'?"),
        ("Slate Pro", ": did you mean 'maker/slate/pro'?"),
        (
            "pebble",
            ": did you mean 'other/pebble0', 'other/pebble1', 'other/pebble2', \
                    'other/pebble3' or 'other/pebble4'?",
        ),
        // Without the version: those come before boards with another number.
        (
            "third/m1",
            ": did you mean 'third/m1v1', 'third/m1_rev2', 'third/m0', 'third/m2' or 'third/m3'?",
        ),
        ("quartz", ""),
        ("", ""),
        ("/", ""),
    ] {
        assert_eq!(message(asked), format!("QMK has no board '{asked}'{hint}"));
    }
    let long = "pebble".repeat(20_000);
    assert_eq!(message(&long), format!("QMK has no board '{long}'"));
}

#[test]
fn a_name_that_leads_out_of_the_folder_is_only_a_wrong_name() {
    let keys = rows(&[("LAYOUT", 1)]);
    let files = [
        ("board/keyboard.json", keys.as_str()),
        ("/layouts/default/one/info.json", &keys),
    ];
    for name in [
        "../layouts/default/one",
        "board/",
        "/board",
        "board/.",
        "Board",
        "keyboards/board",
    ] {
        assert_eq!(problem(find(&files, name)).code, "unknown-board", "{name}");
    }
}

#[test]
fn several_layouts_are_listed_with_their_keys() {
    let mut file: Value =
        serde_json::from_str(&rows(&[("LAYOUT_iso", 2), ("LAYOUT_ansi", 1)])).unwrap();
    file["layout_aliases"] = json!({"LAYOUT_all": "LAYOUT_iso"});
    let board = find(&[("board/keyboard.json", &file.to_string())], "board").unwrap();
    let list = "LAYOUT_ansi (1 key), LAYOUT_iso (2 keys, also LAYOUT_all)";

    let several = problem(board.layout(None));
    assert_eq!(several.code, "several-layouts");
    assert_eq!(
        several.message,
        format!("'board' has several layouts, choose one: {list}")
    );
    let unknown = problem(board.layout(Some("jis")));
    assert_eq!(unknown.code, "unknown-board-layout");
    assert_eq!(
        unknown.message,
        format!("'board' has no layout 'jis': {list}")
    );
}

#[test]
fn no_message_has_a_control_character() {
    let keys = rows(&[("LAYOUT", 1), ("LAYOUT_b", 1)]);
    let odd = rows(&[("LAYOUT_\u{1b}[2J", 1)]);
    let archive = archive(&[
        ("board/keyboard.json", &keys),
        ("boar\u{1b}/keyboard.json", &keys),
        ("odd/keyboard.json", &odd),
    ]);
    let boards = Boards::new(&archive);
    assert_eq!(boards.names().collect::<Vec<_>>(), ["board", "odd"]);
    let board = boards.find("board").unwrap();
    for error in [
        boards.find("boar\u{1b}").unwrap_err(),
        boards.find("odd").unwrap_err(),
        board.layout(Some("\u{1b}[2J\r\n")).unwrap_err(),
    ] {
        let problem = match error {
            FusioError::Validation(problems) => problems.diagnostics[0].clone(),
            FusioError::External(problem) => problem,
            other => panic!("{other:?}"),
        };
        let printed = format!("{}{}{}", problem.file, problem.path, problem.message);
        assert!(!printed.contains(char::is_control), "{printed:?}");
    }
}
