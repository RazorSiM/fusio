//! Keyboards that a keyset gets, their seats, and what the kits cover of the built-in curated
//! boards.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::{Coverage, SeatStatus};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place_with_stand_ins;
use fusio_core::layout::survey::Family;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{CaseEntry, CaseOptions, LayoutRef};
use fusio_studio::audit::{Audit, family_name, mark, percent, share, thousands, whole_share};
use fusio_studio::compiled::{Compiled, Looks, MissingCap};
use fusio_studio::edit::{Edit, KeyChange, KeyRef};
use fusio_studio::keyboards::{accepting, adding, copying, examples, harm, search};
use fusio_studio::project::Project;
use fusio_studio::seats::Seats;
use fusio_studio::spatial::KeyAt;
use kurbo::Point;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A copy of the demo.
fn demo() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    fs::create_dir(folder.path().join("kits")).unwrap();
    fs::copy(demo.join("keyset.json"), folder.path().join("keyset.json")).unwrap();
    for kit in fs::read_dir(demo.join("kits")).unwrap() {
        let kit = kit.unwrap();
        fs::copy(kit.path(), folder.path().join("kits").join(kit.file_name())).unwrap();
    }
    folder
}

fn names(found: &[(ExampleBoard, usize)]) -> Vec<String> {
    found
        .iter()
        .map(|(board, _)| format!("example:{board}"))
        .collect()
}

fn compiled(project: &Project) -> Compiled {
    project.compile().unwrap()
}

fn seats(project: &Project, placement: &str) -> Seats {
    let keyset = compiled(project).keyset.unwrap();
    let mut placements = keyset.placements.iter();
    let placement = placements.find(|own| own.name == placement).unwrap();
    Seats::of(&keyset, placement).unwrap()
}

// ------------------------------------------------------------------------------- looking for one

#[test]
fn keyboards_are_found_by_parts_of_their_names() {
    let of = |text: &str| names(&search(text));
    for text in ["65_ansi", "65 ANSI", "65ansi", "ansi/65", " 65-Ansi "] {
        assert_eq!(
            of(text),
            ["example:65-ansi", "example:65-ansi-compact"],
            "{text}"
        );
    }
    for nothing in ["", "  ", "/", "nothing of this name"] {
        assert_eq!(of(nothing), [""; 0], "{nothing:?}");
    }
    assert_eq!(names(&search("alice")).len(), 5);
    assert!(names(&search("split")).contains(&"example:split-3x6".to_owned()));
    assert_eq!(examples().count(), ExampleBoard::ALL.len());
    assert!(examples().all(|(_, keys)| keys >= 17));
}

// --------------------------------------------------------------------------------- having it

#[test]
fn a_built_in_keyboard_is_added_copied_and_taken_back() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let (name, edit) = adding(&project, ExampleBoard::SixtyFiveAnsi).unwrap();
    project.edit(&edit).unwrap();
    let (second, edit) = adding(&project, ExampleBoard::SixtyFiveAnsi).unwrap();
    assert_eq!((&*name, &*second), ("65-ansi", "65-ansi-2"));
    let keyset = project.now().keyset.as_deref().unwrap();
    let kits = ["base", "numpad", "kana", "hhkb", "forty", "extras"];
    assert_eq!(keyset.placements.get(&name).unwrap().kits, kits);
    project.edit(&edit).unwrap();
    project.save();
    assert!(!folder.path().join("layouts").exists(), "it needs no file");

    assert_eq!(copying(&project, "nothing"), None);
    project.edit(&copying(&project, &name).unwrap()).unwrap();
    assert_eq!(copying(&project, &name), None, "it is a file already");
    assert_eq!(
        project.save().written,
        ["keyset.json", "layouts/65-ansi.json"]
    );
    let keyset = project.now().keyset.as_deref().unwrap();
    let file = LayoutRef::File("layouts/65-ansi.json".to_owned());
    assert_eq!(keyset.placements.get(&name).unwrap().layout, file);
    assert!(
        compiled(&project)
            .boards
            .iter()
            .all(|board| board.layout.is_some())
    );

    for _ in 0..3 {
        assert!(project.undo().is_some());
    }
    assert!(project.save().failed.is_empty());
    let keyset = project.now().keyset.as_deref().unwrap();
    assert_eq!(keyset.placements.names().collect::<Vec<_>>(), ["hhkb"]);
}

#[test]
fn a_keyboard_gets_another_name_that_no_other_has() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let (_, edit) = adding(&project, ExampleBoard::Alice).unwrap();
    project.edit(&edit).unwrap();
    let rename = |name: &str, new: &str| Edit::RenamePlacement {
        name: name.to_owned(),
        new: new.to_owned(),
    };
    for (name, new, why) in [
        ("hhkb", "alice", "already"),
        ("hhkb", "Alice", "already"),
        ("hhkb", "a/b", "'/'"),
        ("hhkb", " ", "empty"),
        ("nothing", "desk", "no keyboard"),
    ] {
        let error = project.edit(&rename(name, new)).unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    }
    let edit = rename("hhkb", "HHKB");
    assert_eq!(edit.label(), "Rename the keyboard hhkb to HHKB");
    project.edit(&edit).unwrap();
    let keyset = project.now().keyset.as_deref().unwrap();
    let names: Vec<_> = keyset.placements.names().collect();
    assert_eq!(names, ["HHKB", "alice"], "it stays where it is");
}

#[test]
fn a_change_that_would_break_a_layout_is_told_before() {
    let rows = ProfileId::Cherry.into();
    let split = |board: ExampleBoard| {
        let before = board.layout();
        let mut after = before.clone();
        after.case = Some(CaseEntry::Made(CaseOptions {
            split: true,
            colour: None,
        }));
        harm(&before, &after, rows).map(|problem| problem.message)
    };
    assert_eq!(split(ExampleBoard::Split3x6), None);
    assert!(split(ExampleBoard::SixtyAnsi).unwrap().contains("half"));
    // What was wrong before is no reason to stop.
    let mut before = ExampleBoard::SixtyAnsi.layout();
    before.seats[1].x = 0.25;
    let mut after = before.clone();
    after.typing_angle_deg = 3.0;
    assert_eq!(harm(&before, &after, rows), None);
}

// ------------------------------------------------------------------------------------- its seats

#[test]
fn a_seat_is_where_it_shows_also_when_it_is_turned() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let (name, edit) = adding(&project, ExampleBoard::AliceArrowsIso).unwrap();
    project.edit(&edit).unwrap();
    let seats = seats(&project, &name);
    let mut turned = 0;
    for (n, seat) in seats.0.iter().enumerate() {
        let outline = seat.outline();
        let middle = seat.area.center();
        assert_eq!(seats.at(middle), Some(n), "{}", seat.report.seat);
        // From a corner of an L, the middle is not always further inside.
        for corner in outline.iter().filter(|_| outline.len() == 4) {
            let inside = corner.lerp(middle, 0.05);
            assert_eq!(seats.at(inside), Some(n), "{} {corner:?}", seat.report.seat);
        }
        if seat.rotation_deg != 0.0 {
            turned += 1;
            let [corner, unturned] = [outline[0], seat.area.origin()];
            assert!((corner - unturned).hypot() > 1e-3);
        }
    }
    assert!(turned > 20);
    assert_eq!(seats.at(Point::new(-1.0, -1.0)), None);
    let enter = seats.0.iter().find(|seat| seat.outline().len() == 6);
    assert_eq!(enter.unwrap().report.seat, "Enter");
}

#[test]
fn a_seat_says_what_it_needs_and_leads_to_its_key() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let edit = |project: &mut Project, json: Value| {
        let placement = serde_json::from_value(json).unwrap();
        let name = "desk".to_owned();
        project
            .edit(&Edit::SetPlacement { name, placement })
            .unwrap();
    };
    edit(
        &mut project,
        json!({"layout": "example:split-3x6", "kits": ["numpad"]}),
    );
    let seats_of = |project: &Project| seats(project, "desk");
    let all = seats_of(&project);
    let missing = all
        .0
        .iter()
        .position(|seat| seat.status() == SeatStatus::Missing);
    let wanted = all.wanted(missing.unwrap()).unwrap();
    assert_eq!(wanted.count, wanted.seats.len());
    let keyset = compiled(&project).keyset.unwrap();
    let with_cap = all.0.iter().find(|seat| seat.key(&keyset).is_some());
    let without = all.0[missing.unwrap()].key(&keyset);
    assert_eq!(without, None);
    let has = with_cap.map(|seat| {
        let KeyAt { kit, key } = seat.key(&keyset).unwrap();
        (
            keyset.kits[kit].keys[key].legend.clone(),
            seat.report.has.clone().unwrap().legend,
        )
    });
    if let Some((key, seat)) = has {
        assert_eq!(key, seat);
    }
    assert_eq!(all.wanted(1000), None);

    // Made up caps are of no kit.
    edit(
        &mut project,
        json!({"layout": "example:split-3x6", "kits": ["numpad"], "fill": "alpha"}),
    );
    let filled = seats_of(&project);
    let seat = &filled.0[missing.unwrap()];
    assert_eq!(
        (seat.status(), seat.key(&keyset)),
        (SeatStatus::Filled, None)
    );
}

/// The seats of a keyboard are told as `fusio coverage` does, and what pictures have there beside it.
#[test]
fn a_seat_tells_what_could_fit_and_what_pictures_have() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let (name, edit) = adding(&project, ExampleBoard::SixtyFiveAnsi).unwrap();
    project.edit(&edit).unwrap();
    let state = compiled(&project);
    let keyset = state.keyset.as_ref().unwrap();
    let board = &state.boards[1];
    let layout = Layout::load(
        &LayoutRef::Example(ExampleBoard::SixtyFiveAnsi),
        keyset.rows(),
    )
    .unwrap();
    let placement = Some(&keyset.placements[1]);
    let told = Coverage::new(&place_with_stand_ins(keyset, &layout, placement));
    assert_eq!(board.fit, told.totals);
    assert_eq!((board.totals.missing, board.totals.wrong_row), (0, 4));
    assert_eq!((board.fit.could_fit, board.fit.wrong_row), (5, 0));
    let all = seats(&project, &name);
    let count = |status, is_shown| {
        let mut all = all.0.iter();
        all.by_ref()
            .filter(|seat| seat.status() == status && seat.is_shown() == is_shown)
            .count()
    };
    assert_eq!(count(SeatStatus::CouldFit, true), 1);
    assert_eq!(count(SeatStatus::CouldFit, false), 4);
    let mut put = 0;
    for (n, seat) in all.0.iter().enumerate() {
        // What pictures do not have there they get as soon as the layout accepts it.
        let cap = all.to_put(keyset, &keyset.placements[1], n);
        assert_eq!(cap.is_some(), !seat.is_shown(), "{}", seat.report.seat);
        if let Some(cap) = cap {
            assert!(all.is_left_over(n));
            let edit = accepting(&project, &name, n, &cap.legend).unwrap();
            let mut copy = Project::open(folder.path());
            copy.edit(&adding(&copy, ExampleBoard::SixtyFiveAnsi).unwrap().1)
                .unwrap();
            copy.edit(&edit).unwrap();
            let after = seats(&copy, &name);
            assert_eq!(after.0[n].shown.as_ref().unwrap().legend, cap.legend);
            put += 1;
        }
        // A click leads to the key that shows.
        let key = seat.key(keyset).unwrap();
        let shown = seat.shown.as_ref().unwrap();
        assert_eq!(keyset.kits[key.kit].keys[key.key].legend, shown.legend);
    }
    assert_eq!(put, 4);
    assert_eq!(all.to_put(keyset, &keyset.placements[1], 1000), None);
    assert!(!all.is_left_over(1000));
}

/// A legend that is accepted already is no way to have pictures show the cap.
#[test]
fn nothing_can_be_put_that_the_layout_accepts_already() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let (name, edit) = adding(&project, ExampleBoard::SixtyFiveAnsi).unwrap();
    project.edit(&edit).unwrap();
    let keyset = compiled(&project).keyset.unwrap();
    let mut all = seats(&project, &name);
    let placement = &keyset.placements[1];
    let mut hidden = 0..all.0.len();
    let hidden = hidden.find(|n| all.to_put(&keyset, placement, *n).is_some());
    let hidden = hidden.unwrap();
    let legend = all.0[hidden].report.has.as_ref().unwrap().legend.clone();
    all.0[hidden].report.accepts.push(legend);
    assert_eq!(all.to_put(&keyset, placement, hidden), None);
}

/// Pictures follow a swap to a cap of another row, whatever else the layout accepts.
#[test]
fn nothing_can_be_put_where_a_swap_says_what_pictures_have() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let kits = project.now().kits.iter();
    let escs = kits.flat_map(|(kit, own)| {
        let keys = own.keys.iter().enumerate();
        let escs = keys.filter(|(_, key)| key.legend == "Esc");
        escs.map(|(key, _)| KeyRef {
            kit: kit.clone(),
            key,
        })
    });
    let edit = Edit::ChangeKeys {
        keys: escs.collect(),
        change: KeyChange {
            row: Some(SculptRow::R2),
            ..KeyChange::default()
        },
    };
    project.edit(&edit).unwrap();
    let state = compiled(&project);
    let keyset = state.keyset.unwrap();
    let all = seats(&project, "hhkb");
    let mut esc = all.0.iter();
    let esc = esc
        .position(|seat| seat.report.accepts[0] == "Esc")
        .unwrap();
    let seat = &all.0[esc];
    assert_eq!(
        (seat.status(), seat.is_shown()),
        (SeatStatus::CouldFit, false)
    );
    assert!(all.is_left_over(esc));
    assert_eq!(all.to_put(&keyset, &keyset.placements[0], esc), None);
}

#[test]
fn a_seat_accepts_one_more_legend() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    for _ in 0..2 {
        let (_, edit) = adding(&project, ExampleBoard::SixtyFiveAnsi).unwrap();
        project.edit(&edit).unwrap();
    }
    assert_eq!(accepting(&project, "nothing", 0, "End"), None);
    assert_eq!(accepting(&project, "65-ansi", 1000, "End"), None);
    // A built-in keyboard becomes a file, and other placements of it stay as they are.
    let edit = accepting(&project, "65-ansi", 14, "End").unwrap();
    project.edit(&edit).unwrap();
    let mut expected = ExampleBoard::SixtyFiveAnsi.layout();
    expected.seats[14].accepted_legends.push("End".to_owned());
    let path = "layouts/65-ansi.json";
    assert_eq!(*project.now().layouts[path], expected);
    let layout = |project: &Project, name: &str| {
        let keyset = project.now().keyset.as_deref().unwrap();
        keyset.placements.get(name).unwrap().layout.to_string()
    };
    assert_eq!(layout(&project, "65-ansi"), path);
    assert_eq!(layout(&project, "65-ansi-2"), "example:65-ansi");
    // A file is changed where it is.
    let edit = accepting(&project, "65-ansi", 14, "Home").unwrap();
    project.edit(&edit).unwrap();
    expected.seats[14].accepted_legends.push("Home".to_owned());
    assert_eq!(*project.now().layouts[path], expected);
    assert_eq!(project.now().layouts.len(), 1);
}

#[test]
fn a_picture_is_out_of_date_only_for_what_shows_in_it() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let (name, edit) = adding(&project, ExampleBoard::Alice).unwrap();
    project.edit(&edit).unwrap();
    let kits = |project: &Project, name: &str, kits: &[&str]| {
        let mut placement = {
            let keyset = project.now().keyset.as_deref().unwrap();
            keyset.placements.get(name).unwrap().clone()
        };
        placement.kits = kits.iter().map(|kit| (*kit).to_owned()).collect();
        Edit::SetPlacement {
            name: name.to_owned(),
            placement,
        }
    };
    let edit = kits(&project, &name, &["base", "numpad"]);
    project.edit(&edit).unwrap();
    let looks = |project: &Project| -> Vec<u64> {
        let keyset: Arc<Keyset> = compiled(project).keyset.unwrap();
        let looks = Looks::of(&keyset);
        let all = keyset.placements.iter();
        all.map(|own| looks.of_board(&keyset, own)).collect()
    };
    let before = looks(&project);
    // Only the first one has caps from this kit.
    let style = Edit::ChangeKeys {
        keys: vec![KeyRef {
            kit: "hhkb".to_owned(),
            key: 0,
        }],
        change: KeyChange {
            style: Some("accent".to_owned()),
            ..KeyChange::default()
        },
    };
    project.edit(&style).unwrap();
    let after = looks(&project);
    assert_ne!(before[0], after[0]);
    assert_eq!(before[1], after[1]);
    let edit = kits(&project, &name, &["numpad", "base"]);
    project.edit(&edit).unwrap();
    assert_ne!(looks(&project)[1], after[1]);
}

// ------------------------------------------------------------------------------------- the audit

fn audit(project: &Project) -> Audit {
    let keyset = compiled(project).keyset.unwrap();
    Audit::new(&keyset)
}

#[test]
fn an_audit_counts_what_the_kits_cover() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let before = audit(&project);
    assert_eq!(before.kits.len(), 6);
    let totals = before.survey.totals;
    assert_eq!(totals.keyboards, ExampleBoard::ALL.len());
    assert_eq!(totals.unchecked, 0);
    assert!(totals.fitting() > 0);
    let json: Value = serde_json::from_str(&before.json().unwrap()).unwrap();
    assert_eq!(json["source"], "curated");
    assert_eq!(
        json["survey"]["totals"]["keyboards"],
        ExampleBoard::ALL.len()
    );

    // Without its Q key across every kit that has one, keyboards that need Q drop out.
    let q_keys: Vec<KeyRef> = ["base", "kana", "hhkb", "forty", "extras"]
        .into_iter()
        .filter_map(|kit| {
            let keys = &project.now().kits.get(kit)?.keys;
            let key = keys.iter().position(|key| key.legend == "Q")?;
            Some(KeyRef {
                kit: kit.to_owned(),
                key,
            })
        })
        .collect();
    project.edit(&Edit::DeleteKeys(q_keys)).unwrap();
    let after = audit(&project);
    // Only the standalone numpad fits without a Q key.
    assert_eq!(after.survey.totals.fitting(), 1);
    assert!(
        after
            .survey
            .keyboards
            .iter()
            .any(|k| k.name == "numpad" && k.status.fits())
    );
    if let Some(step) = after.survey.advice.first() {
        let caps: Vec<MissingCap> = step.add.iter().map(Into::into).collect();
        assert_ne!(caps, []);
    }
}

#[test]
fn a_survey_is_made_again_for_other_caps_and_not_for_other_colours() {
    let folder = demo();
    let mut project = Project::open(folder.path());
    let now = |project: &Project| {
        let own = project.now().keyset.clone().unwrap();
        mark(&compiled(project).keyset.unwrap(), &own)
    };
    let before = now(&project);
    let first = || {
        vec![KeyRef {
            kit: "base".to_owned(),
            key: 3,
        }]
    };
    let change = |change: KeyChange| Edit::ChangeKeys {
        keys: first(),
        change,
    };
    let same = [
        Edit::MoveKeys {
            keys: first(),
            by: [0.0, -3.0],
        },
        change(KeyChange {
            style: Some("accent".to_owned()),
            ..KeyChange::default()
        }),
        Edit::SetColour {
            name: "Ink".to_owned(),
            colour: "#101010"
                .parse::<fusio_core::colour::HexColour>()
                .unwrap()
                .into(),
        },
    ];
    for edit in same {
        project.edit(&edit).unwrap();
        assert_eq!(now(&project), before, "{}", edit.label());
    }
    let mut marks = vec![before];
    let others = [
        change(KeyChange {
            legend: Some("F13".to_owned()),
            ..KeyChange::default()
        }),
        change(KeyChange {
            w: Some(1.5),
            ..KeyChange::default()
        }),
        Edit::DeleteKit("kana".to_owned()),
    ];
    for edit in others {
        project.edit(&edit).unwrap();
        let mark = now(&project);
        assert!(!marks.contains(&mark), "{}", edit.label());
        marks.push(mark);
    }
}

#[test]
fn shares_and_numbers_as_people_read_them() {
    for (part, all, text) in [
        (0, 0, "0%"),
        (0, 9, "0%"),
        (1, 3014, "under 0.1%"),
        (1, 4, "25.0%"),
        (2351, 3014, "78.0%"),
        (3013, 3014, "99.9%"),
        (7, 7, "100%"),
    ] {
        assert_eq!(share(part, all), text);
    }
    for (part, all, text) in [
        (0, 9, "0%"),
        (1, 300, "<1%"),
        (1, 8, "13%"),
        (299, 300, "99%"),
        (7, 7, "100%"),
    ] {
        assert_eq!(whole_share(part, all), text);
    }
    assert!((percent(1, 8) - 12.5).abs() < 1e-9);
    let numbers = [0, 7, 384, 3014, 12_345, 1_234_567].map(thousands);
    assert_eq!(numbers, ["0", "7", "384", "3,014", "12,345", "1,234,567"]);
    let mut kinds: Vec<_> = Family::ALL.iter().map(|kind| family_name(*kind)).collect();
    kinds.dedup();
    assert_eq!(kinds.len(), Family::ALL.len());
}

#[test]
fn board_family_partitions_all_64_curated_boards_without_duplicates() {
    use fusio_studio::keyboards::BoardFamily;
    use std::collections::BTreeSet;

    let mut seen = BTreeSet::new();
    for family in BoardFamily::ALL {
        let boards = family.boards();
        assert!(!boards.is_empty(), "empty family {family:?}");
        for board in boards {
            assert!(
                seen.insert(board),
                "board {board} appeared in multiple BoardFamily buckets"
            );
            assert_eq!(BoardFamily::of(board), family);
        }
    }
    assert_eq!(seen.len(), ExampleBoard::ALL.len());
}

#[test]
fn adding_with_locale_sets_locale_and_suffixes_placement_name() {
    use fusio_core::kit::iso::IsoLocale;
    use fusio_core::schema::LocaleRef;
    use fusio_studio::keyboards::adding_with_locale;

    let folder = demo();
    let project = Project::open(folder.path());
    let (name, edit) = adding_with_locale(
        &project,
        ExampleBoard::TklIso,
        Some(LocaleRef::Builtin(IsoLocale::De)),
    )
    .unwrap();
    assert_eq!(name, "tkl-iso-de");
    let Edit::SetPlacement { placement, .. } = edit else {
        panic!("expected SetPlacement");
    };
    assert_eq!(placement.locale, Some(LocaleRef::Builtin(IsoLocale::De)));
    assert_eq!(placement.layout, LayoutRef::Example(ExampleBoard::TklIso));
}

#[test]
fn apply_composed_kit_edit_handles_new_kit_and_append_with_placements() {
    use fusio_core::kit::compose::{ComposeOptions, ComposeTarget, compose_kit};
    use fusio_core::kit::iso::IsoLocale;
    use fusio_core::schema::{LegendOptions, LocaleRef};
    use fusio_studio::kitting::{IsoDestination, apply_composed_kit_edit};
    use std::collections::BTreeSet;

    let folder = demo();
    let keyset = Keyset::load(folder.path()).unwrap();
    let rows = keyset.rows();
    let built = compose_kit(ComposeOptions {
        name: Some("Split Pack".to_owned()),
        targets: vec![
            ComposeTarget::example(ExampleBoard::TklAnsi, rows).unwrap(),
            ComposeTarget::example(ExampleBoard::TklIso, rows).unwrap(),
        ],
        locales: Vec::new(),
        rows,
        categories: BTreeSet::new(),
        dedupe: true,
        existing: Some(&keyset),
        style_override: None,
        legends: LegendOptions::default(),
    })
    .unwrap();

    let (id, edit) = apply_composed_kit_edit(
        &keyset,
        built.kit.clone(),
        IsoDestination::NewKit {
            name: String::new(),
        },
        &[ExampleBoard::TklAnsi, ExampleBoard::TklIso],
        Some(&LocaleRef::Builtin(IsoLocale::Uk)),
    );
    assert_eq!(id, "split-pack");
    let Edit::Several(edits) = edit else {
        panic!("expected Edit::Several");
    };
    assert_eq!(edits.len(), 3);
    assert!(matches!(edits[0], Edit::AddKit { .. }));
    assert!(matches!(
        &edits[1],
        Edit::SetPlacement { name, placement } if name == "tkl-ansi" && placement.locale.is_none()
    ));
    assert!(matches!(
        &edits[2],
        Edit::SetPlacement { name, placement }
            if name == "tkl-iso-uk" && placement.locale == Some(LocaleRef::Builtin(IsoLocale::Uk))
    ));

    let first_kit_id = keyset.kits[0].id.clone();
    let (append_id, append_edit) = apply_composed_kit_edit(
        &keyset,
        built.kit,
        IsoDestination::IntoKit(first_kit_id.clone()),
        &[],
        None,
    );
    assert_eq!(append_id, first_kit_id);
    match append_edit {
        Edit::AddKeys { kit, .. } => assert_eq!(kit, first_kit_id),
        Edit::Several(list) => assert!(list.iter().any(|e| matches!(e, Edit::AddKeys { .. }))),
        other => panic!("unexpected edit: {other:?}"),
    }
}
