use std::path::Path;

use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::coverage::SeatStatus;
use fusio_core::profile::SculptRow;
use fusio_studio::seats::SeatAt;
use fusio_studio::watch::Change;
use iced::{Point, mouse};
use serde_json::{Value, json};

use super::*;
use crate::audit::{Exported, Over};
use crate::canvas::seats_canvas::OnScreen;
use crate::panel::{Panel, Shelf};
use crate::qmk::{self, Qmk};
use crate::testing::{click, copy, opened, opened_in, picture, settle, type_into, window};
use crate::theme::{DARK, LIGHT};
use small_qmk::small_qmk;

#[path = "../../../fusio-studio/tests/small_qmk/mod.rs"]
mod small_qmk;

fn send(studio: &mut Studio, message: Message) {
    studio.change(tell(message));
    settle(studio);
}

fn audit(studio: &mut Studio, message: audit::Message) {
    send(studio, Message::InAudit(message));
}

/// The project in a folder with this part of the studio open, and with a small QMK.
fn at_boards(folder: &Path) -> Studio {
    let mut studio = opened_in(folder, &DARK);
    studio.qmk = Qmk::Here(small_qmk());
    click(&mut studio, "Boards & Coverage");
    settle(&mut studio);
    studio
}

fn save(studio: &mut Studio) {
    assert!(studio.finish(), "{:?}", studio.unsaved);
}

fn json_of(folder: &Path, file: &str) -> Value {
    let text = std::fs::read_to_string(folder.join(file)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn write(studio: &mut Studio, folder: &Path, file: &str, text: &str) {
    std::fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();
    std::fs::write(folder.join(file), text).unwrap();
    let change = Change::Files(vec![file.to_owned()]);
    studio.change(app::Message::Follow(change));
    settle(studio);
}

fn names(studio: &Studio) -> Vec<&str> {
    let keyset = studio.project.now().keyset.as_deref().unwrap();
    keyset.placements.names().collect()
}

fn own(studio: &Studio) -> &Placement {
    studio.own_board().unwrap().1
}

fn seats(studio: &Studio, status: SeatStatus) -> Vec<usize> {
    let seats = studio.boards.seats.as_ref().unwrap();
    let all = seats.0.iter().enumerate();
    all.filter(|(_, seat)| seat.status() == status)
        .map(|(n, _)| n)
        .collect()
}

fn undo_all(studio: &mut Studio) {
    while studio.project.history().undo_label().is_some() {
        studio.change(app::Message::Undo);
    }
    settle(studio);
    assert_eq!(names(studio), ["hhkb"]);
}

/// Move the pointer over the middle of a seat, and click there if asked to.
fn point_at(studio: &mut Studio, seat: usize, clicks: bool) {
    let board = studio.board.as_ref().unwrap();
    let picture = &board.picture;
    let part = iced::Size::new(
        picture.size_px[0] as f32 / studio.scale,
        picture.size_px[1] as f32 / studio.scale,
    );
    let on_screen = OnScreen::of(picture, part, studio.scale);
    let own = &studio.boards.seats.as_ref().unwrap().0[seat];
    let at = on_screen.to_screen(own.area.center());
    let mut ui = window(studio);
    let below = ui.find("As designed").unwrap().bounds();
    // The picture is in the middle between the two sides, and this line is below its card.
    let middle = (288.0 + 1.0 + 1440.0 - 312.0 - 1.0) / 2.0;
    let under = below.center_y() - 19.0 - 18.0 - 8.0;
    let at = Point::new(middle - part.width / 2.0 + at.x, under - part.height + at.y);
    ui.point_at(at);
    let mut events = vec![iced::Event::Mouse(mouse::Event::CursorMoved {
        position: at,
    })];
    if clicks {
        let left = mouse::Button::Left;
        events.push(iced::Event::Mouse(mouse::Event::ButtonPressed(left)));
        events.push(iced::Event::Mouse(mouse::Event::ButtonReleased(left)));
    }
    ui.simulate(events);
    for message in ui.into_messages().collect::<Vec<_>>() {
        studio.change(message);
    }
    settle(studio);
}

#[test]
fn a_keyboard_is_found_added_and_taken_back() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    picture(&studio, "boards-one.png");
    send(&mut studio, Message::Search("65 ansi".to_owned()));
    click(&mut studio, "65-ansi");
    settle(&mut studio);
    assert_eq!(names(&studio), ["hhkb", "65-ansi"]);
    assert_eq!(studio.own_board().unwrap().0, "65-ansi");
    assert_eq!(studio.placement, 1, "all parts of the studio show it");
    assert_eq!(studio.boards.search, "");
    picture(&studio, "boards-two.png");

    // One of QMK's with one layout is a click away, and one with several a click more.
    send(&mut studio, Message::Search("alder".to_owned()));
    click(&mut studio, "maker/alder");
    assert_eq!(studio.boards.taking, ["maker/alder"]);
    settle(&mut studio);
    assert_eq!(studio.boards.taking, [""; 0]);
    send(&mut studio, Message::Search("birch".to_owned()));
    click(&mut studio, "maker/birch/rev1");
    settle(&mut studio);
    picture(&studio, "boards-found.png");
    click(&mut studio, "a");
    settle(&mut studio);
    let expected = ["hhkb", "65-ansi", "alder", "birch-rev1-a"];
    assert_eq!(names(&studio), expected);
    save(&mut studio);
    let file = json_of(folder.path(), "layouts/birch-rev1-a.json");
    assert_eq!(file["name"], "maker/birch/rev1 LAYOUT_a");

    // One that cannot be shown is not taken.
    let all = Some("LAYOUT_all".to_owned());
    send(
        &mut studio,
        Message::Take("maker/birch/rev1".to_owned(), all),
    );
    assert!(
        studio
            .refused
            .as_ref()
            .is_some_and(|why| why.contains("another of its layouts"))
    );
    assert_eq!(names(&studio).len(), 4);

    undo_all(&mut studio);
    save(&mut studio);
    assert_eq!(
        json_of(folder.path(), "keyset.json")["placements"]
            .as_object()
            .unwrap()
            .len(),
        1
    );
}

/// Whoever clicks a second one before the first is there gets both, and hears of the right one.
#[test]
fn two_keyboards_are_taken_at_once() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    let take = |name: &str, layout: Option<&str>| {
        tell(Message::Take(name.to_owned(), layout.map(str::to_owned)))
    };
    studio.change(take("maker/birch/rev1", Some("LAYOUT_all")));
    studio.change(take("maker/alder", None));
    studio.change(take("maker/alder", None));
    assert_eq!(studio.boards.taking, ["maker/birch/rev1", "maker/alder"]);
    let mut news = Vec::new();
    for work in studio.take_work() {
        work(&mut |message| news.push(message));
    }
    // The one that cannot be taken is the first to answer.
    let mut told = Vec::new();
    for message in news {
        studio.change(message);
        told.extend(studio.refused.clone());
    }
    assert!(told[0].starts_with("maker/birch/rev1 cannot"), "{told:?}");
    assert_eq!(names(&studio), ["hhkb", "alder"]);
    assert_eq!(studio.boards.taking, [""; 0]);
}

#[test]
fn without_qmk_there_are_fusios_own_and_a_way_to_fetch_the_others() {
    let mut studio = opened(&LIGHT);
    click(&mut studio, "Boards & Coverage");
    send(&mut studio, Message::Search("alice".to_owned()));
    picture(&studio, "boards-no-qmk.png");
    let mut ui = window(&studio);
    ui.click("Fetch Them").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    let fetches =
        |message: &app::Message| matches!(message, app::Message::InQmk(qmk::Message::Fetch));
    assert!(
        messages.iter().any(fetches),
        "and nothing before that click"
    );
    click(&mut studio, "QMK Audit");
    settle(&mut studio);
    picture(&studio, "audit-no-qmk.png");
    window(&studio).find("Fetch QMK's Keyboards").unwrap();
    studio.qmk = Qmk::Failed("there is no curl".to_owned());
    window(&studio).find("there is no curl").unwrap();
    studio.qmk = Qmk::Coming(Some("15 MB from somewhere".to_owned()));
    window(&studio)
        .find("Fetching 15 MB from somewhere")
        .unwrap();
}

#[test]
fn a_seat_says_what_it_is_and_gets_its_cap() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::AddExample(ExampleBoard::Alice));
    let missing = seats(&studio, SeatStatus::Missing);
    assert!(missing.len() > 1);
    let covered = seats(&studio, SeatStatus::AsDesigned)[20];
    point_at(&mut studio, covered, false);
    assert_eq!(studio.boards.over, Some(covered));
    window(&studio).find("Needs").unwrap();
    picture(&studio, "seat-hint.png");

    // The last of them is turned.
    let seat = *missing.last().unwrap();
    point_at(&mut studio, seat, true);
    assert_eq!(studio.boards.open, Some(seat));
    picture(&studio, "seat-missing.png");
    let before = studio.keyset.kits[1].keys.len();
    send(&mut studio, Message::Into("numpad".to_owned()));
    click(&mut studio, "+ Add to numpad");
    settle(&mut studio);
    assert_eq!(studio.refused, None);
    assert_eq!(studio.keyset.kits[1].keys.len(), before + 1);
    assert_eq!(studio.boards.open, None, "it has a cap now");
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), missing.len() - 1);
    assert_eq!(studio.tab, Tab::Boards);

    // The others are made up.
    let seat = seats(&studio, SeatStatus::Missing)[0];
    point_at(&mut studio, seat, true);
    click(&mut studio, "Set Fill Style");
    settle(&mut studio);
    picture(&studio, "seat-styles.png");
    click(&mut studio, "accent");
    settle(&mut studio);
    assert_eq!(own(&studio).fill.as_deref(), Some("accent"));
    assert_eq!(studio.boards.open, None, "that was all there was to choose");
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), 0);
    assert_eq!(seats(&studio, SeatStatus::Filled).len(), missing.len() - 1);
    picture(&studio, "seat-filled.png");
    undo_all(&mut studio);
}

#[test]
fn a_covered_seat_leads_to_its_key() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    let seat = seats(&studio, SeatStatus::AsDesigned)[17];
    let legend = {
        let seat = &studio.boards.seats.as_ref().unwrap().0[seat];
        seat.report.has.clone().unwrap().legend
    };
    point_at(&mut studio, seat, true);
    assert_eq!(studio.tab, Tab::Kits);
    let [only] = studio.selected[..] else {
        panic!("one key is selected");
    };
    assert_eq!(studio.key(only).1.legend, legend);
    assert!(!studio.is_changed());
}

/// Change the keys with this legend in all kits of a project.
fn change_keys(folder: &Path, legend: &str, field: &str, value: &str) {
    for kit in std::fs::read_dir(folder.join("kits")).unwrap() {
        let file = kit.unwrap().path();
        let text = std::fs::read_to_string(&file).unwrap();
        let mut json: Value = serde_json::from_str(&text).unwrap();
        for key in json["keys"].as_array_mut().unwrap() {
            if key["legend"] == legend {
                key[field] = json!(value);
            }
        }
        std::fs::write(file, json.to_string()).unwrap();
    }
}

fn seat(studio: &Studio, seat: usize) -> &SeatAt {
    &studio.boards.seats.as_ref().unwrap().0[seat]
}

#[test]
fn a_cap_with_another_legend_is_not_called_covered() {
    let folder = copy();
    // Right of the space, a seat for Menu also accepts an Fn.
    change_keys(folder.path(), "Menu", "legend", "Fn");
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::AddExample(ExampleBoard::SixtyAnsi));
    let [other] = seats(&studio, SeatStatus::CouldFit)[..] else {
        panic!("one has another legend");
    };
    assert!(seat(&studio, other).is_shown());
    assert_eq!(seats(&studio, SeatStatus::AsDesigned).len(), 60);
    window(&studio).find("1 could fit").unwrap();
    window(&studio).find("Could fit").unwrap();
    assert!(window(&studio).find("All as designed").is_err());
    studio.change(app::Message::Open(Panel::Problems(Shelf::Passed)));
    let words =
        "Every one of its 61 seats has a cap, 1 of them with another legend than the keyboard has.";
    window(&studio).find(words).unwrap();
    studio.change(app::Message::ClosePanel);
    // The 3-row Seat Diff beside it says what is needed, what stands in, and leads to its key.
    point_at(&mut studio, other, true);
    assert_eq!(studio.boards.open, Some(other));
    window(&studio).find("Seat needs").unwrap();
    window(&studio).find("Stand-in").unwrap();
    window(&studio).find("R4 1.25u Fn in base").unwrap();
    window(&studio).find("+ Add Menu to base").unwrap();
    picture(&studio, "seat-stands-in.png");
    click(&mut studio, "Show Its Key");
    assert_eq!(studio.tab, Tab::Kits);
    let [only] = studio.selected[..] else {
        panic!("one key is selected");
    };
    assert_eq!(studio.key(only).1.legend, "Fn");
}

/// Pictures have a cap of another row there, and one of the right row is left over.
#[test]
fn a_cap_that_could_fit_is_put_there() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(
        &mut studio,
        Message::AddExample(ExampleBoard::SixtyFiveAnsi),
    );
    let hints = studio.compiled.advisories.len();
    let could_fit = seats(&studio, SeatStatus::CouldFit);
    let mut hidden = could_fit.iter().filter(|n| !seat(&studio, **n).is_shown());
    let other = *hidden.next().unwrap();
    let legend = |studio: &Studio| {
        let has = &seat(studio, other).report.has;
        has.as_ref().unwrap().legend.clone()
    };
    let new = legend(&studio);
    point_at(&mut studio, other, false);
    window(&studio).find("Shows").unwrap();
    picture(&studio, "seat-could-fit-hint.png");
    point_at(&mut studio, other, true);
    picture(&studio, "seat-could-fit.png");
    click(&mut studio, &format!("Put the {new} There"));
    settle(&mut studio);
    // The built-in keyboard is a file now, in which only this seat accepts one more.
    assert_eq!(studio.refused, None);
    save(&mut studio);
    let file = json_of(folder.path(), "layouts/65-ansi.json");
    let accepted = file["seats"][other]["accepted_legends"].as_array().unwrap();
    assert_eq!(accepted.last().unwrap(), &json!(new));
    let mut before = ExampleBoard::SixtyFiveAnsi.layout();
    before.seats[other].accepted_legends.push(new.clone());
    assert_eq!(studio.own_layout().unwrap().1, &before);
    // Pictures have it, and it still is not what the keyboard was designed with.
    assert_eq!(
        (legend(&studio), seat(&studio, other).status()),
        (new, SeatStatus::CouldFit)
    );
    assert!(seat(&studio, other).is_shown());
    assert_eq!(studio.compiled.advisories.len(), hints - 1);
    assert_eq!(studio.boards.open, Some(other), "it says what is so now");
    window(&studio).find("Show Its Key").unwrap();
    picture(&studio, "seat-put-there.png");
    // Again there is nothing to do, and it is one step.
    send(&mut studio, Message::PutThere);
    assert_eq!(studio.own_layout().unwrap().1, &before);
    studio.change(app::Message::Undo);
    settle(&mut studio);
    assert!(studio.own_layout().is_none());
    assert_eq!(studio.compiled.advisories.len(), hints);
}

/// A swap takes the cap of its kit, also one of another row, and pictures follow it.
#[test]
fn a_cap_that_a_swap_hides_is_told() {
    let folder = copy();
    let extras = folder.path().join("kits/extras.json");
    let text = std::fs::read_to_string(&extras).unwrap();
    let mut json: Value = serde_json::from_str(&text).unwrap();
    let mut keys = json["keys"].as_array_mut().unwrap().iter_mut();
    keys.find(|key| key["legend"] == "Esc").unwrap()["row"] = json!("R2");
    std::fs::write(extras, json.to_string()).unwrap();
    let mut studio = at_boards(folder.path());
    let hint = studio.compiled.advisories[0].clone();
    assert_eq!(studio.compiled.boards[0].fit.as_designed, 60);
    window(&studio).find("1 not shown").unwrap();
    window(&studio).find("As designed, not shown").unwrap();
    assert!(window(&studio).find("100% ok").is_err());
    // Whoever is led to the seat sees the 3-row Seat Diff with the swap override note.
    studio.change(app::Message::ShowSeat(hint.board, Some(hint.seat)));
    settle(&mut studio);
    window(&studio).find("R1 1u Esc in base").unwrap();
    window(&studio)
        .find("Swap override replaces the designed cap in render.")
        .unwrap();
    assert!(window(&studio).find("+ Add to base").is_err(), "it has one");
    picture(&studio, "seat-swap.png");
    send(&mut studio, Message::Unswap("Esc".to_owned()));
    assert_eq!(studio.boards.open, None);
    window(&studio).find("100% ok").unwrap();
}

/// An Alice has two keys for B, and most kits have one.
#[test]
fn a_kit_that_has_the_cap_for_another_seat_is_not_said_to_lack_it() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::AddExample(ExampleBoard::Alice));
    for kit in ["numpad", "kana", "hhkb", "forty", "extras"] {
        send(&mut studio, Message::LeaveOut(kit.to_owned()));
    }
    let mut missing = seats(&studio, SeatStatus::Missing).into_iter();
    let second = missing.find(|n| seat(&studio, *n).report.accepts[0] == "B");
    send(&mut studio, Message::Press(second.unwrap()));
    assert!(
        window(&studio)
            .find("All copies used on other seats")
            .is_ok()
    );
}

/// The card says what stops an export, and the line below the keyboard how the kits fit it.
#[test]
fn an_empty_seat_that_a_cap_could_fit_is_not_called_missing() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::AddExample(ExampleBoard::Ortho4x12));
    for kit in ["numpad", "kana", "hhkb", "forty"] {
        send(&mut studio, Message::LeaveOut(kit.to_owned()));
    }
    let empty = studio.compiled.boards[1].totals.missing;
    let missing = seats(&studio, SeatStatus::Missing);
    assert!(empty > missing.len(), "{empty}");
    window(&studio).find(format!("{empty} empty")).unwrap();
    let words = format!("{empty} empty seats");
    window(&studio).find(words).unwrap();
    window(&studio).find("Could fit, not shown").unwrap();
    let mut could_fit = seats(&studio, SeatStatus::CouldFit).into_iter();
    let open = could_fit.find(|n| seat(&studio, *n).shown.is_none());
    point_at(&mut studio, open.unwrap(), true);
    picture(&studio, "seat-empty.png");
}

#[test]
fn a_cap_of_another_row_can_be_replaced() {
    let folder = copy();
    // Nothing can stand in for a letter.
    for letter in ["Q", "W"] {
        change_keys(folder.path(), letter, "row", "R3");
    }
    let mut studio = at_boards(folder.path());
    let wrong = seats(&studio, SeatStatus::WrongRow);
    assert_eq!(wrong.len(), 2);
    point_at(&mut studio, wrong[0], true);
    picture(&studio, "seat-wrong-row.png");
    window(&studio).find("Show Its Key").unwrap();
    send(&mut studio, Message::AddCap);
    let next = seats(&studio, SeatStatus::WrongRow);
    assert_eq!(next, wrong[1..]);
    point_at(&mut studio, next[0], true);
    // Escape closes what is open, and then what is looked for.
    studio.boards.search = "x".to_owned();
    studio.change(app::Message::Leave);
    assert_eq!((studio.boards.open, &*studio.boards.search), (None, "x"));
    studio.change(app::Message::Leave);
    assert_eq!(studio.boards.search, "");
}

#[test]
fn the_rules_of_a_placement_are_changed_and_saved() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    for camera in ["Front", "Left", "Right"] {
        click(&mut studio, camera);
    }
    send(&mut studio, Message::Later(0));
    send(&mut studio, Message::Earlier(2));
    send(&mut studio, Message::Earlier(0));
    send(&mut studio, Message::Later(2));
    click(&mut studio, "+ numpad");
    send(&mut studio, Message::LeaveOut("extras".to_owned()));
    send(&mut studio, Message::Unswap("Esc".to_owned()));
    click(&mut studio, "+ Swap");
    settle(&mut studio);
    picture(&studio, "rules-swap.png");
    send(&mut studio, Message::SwapLegend("Q".to_owned()));
    picture(&studio, "rules-swap-kit.png");
    send(&mut studio, Message::SwapTo("kana".to_owned()));
    assert!(studio.boards.swap.is_none());
    send(&mut studio, Message::Fill(Some("mod".to_owned())));
    save(&mut studio);
    let file = &json_of(folder.path(), "keyset.json")["placements"]["hhkb"];
    let expected = json!({
        "layout": "example:hhkb-7u",
        "kits": ["hhkb", "base", "numpad"],
        "fill": "mod",
        "swap": {"Q": "kana"},
        "camera": ["front", "left"],
    });
    assert_eq!(*file, expected);
    assert_eq!(studio.compiled.errors, []);

    // The last camera and the last kit stay.
    click(&mut studio, "Front");
    click(&mut studio, "Left");
    assert_eq!(own(&studio).camera.iter().count(), 1);
    for kit in ["hhkb", "base", "numpad"] {
        send(&mut studio, Message::LeaveOut(kit.to_owned()));
    }
    assert_eq!(own(&studio).kits, ["numpad"]);
    assert!(
        studio
            .refused
            .as_ref()
            .is_some_and(|why| why.contains("one kit"))
    );
    undo_all(&mut studio);
    assert!(own(&studio).swap.contains("Esc"));
}

#[test]
fn a_keyboard_is_renamed_and_deleted() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::AddExample(ExampleBoard::SixtyAnsi));
    type_into(&mut studio, Field::BoardName, &["d", "de", "desk"]);
    assert_eq!(
        names(&studio)[1],
        "60-ansi",
        "a name counts when it is finished"
    );
    studio.change(app::Message::Submit);
    settle(&mut studio);
    assert_eq!(studio.own_board().unwrap().0, "desk");
    for (name, why) in [("HHKB", "already"), ("a/b", "/")] {
        type_into(&mut studio, Field::BoardName, &[name]);
        studio.change(app::Message::Submit);
        assert!(
            studio
                .refused
                .as_ref()
                .is_some_and(|said| said.contains(why))
        );
    }
    // Whoever goes to another keyboard has finished the name of this one.
    type_into(&mut studio, Field::BoardName, &["table"]);
    send(&mut studio, Message::Choose("hhkb".to_owned()));
    assert_eq!(names(&studio), ["hhkb", "table"]);
    assert_eq!(studio.own_board().unwrap().0, "hhkb");
    send(&mut studio, Message::Choose("table".to_owned()));
    click(&mut studio, "Delete");
    settle(&mut studio);
    assert_eq!(studio.own_board().unwrap().0, "hhkb");
    click(&mut studio, "Delete");
    settle(&mut studio);
    assert_eq!((studio.own_board(), studio.failed.as_ref()), (None, None));
    picture(&studio, "boards-none.png");
    // Everything goes on without one, and there is one again after a click.
    for tab in [Tab::Kits, Tab::Boards] {
        studio.change(app::Message::Go(tab));
        settle(&mut studio);
    }
    click(&mut studio, "ortho-4x12");
    settle(&mut studio);
    assert_eq!(names(&studio), ["ortho-4x12"]);
    undo_all(&mut studio);
}

#[test]
fn a_built_in_keyboard_is_copied_and_then_its_case_is_changed() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::AddExample(ExampleBoard::Split3x6));
    assert!(studio.own_layout().is_none());
    assert!(studio.typed_on_board(Field::TypingAngle, "5").is_none());
    // Dismiss the one-question missing-caps card to inspect layout & case rules.
    click(&mut studio, "Choose for Each Cap");
    click(&mut studio, "Copy to layouts/");
    settle(&mut studio);
    type_into(&mut studio, Field::TypingAngle, &["3", "3.", "3.5"]);
    type_into(&mut studio, Field::CaseColour, &["#30", "#30343A"]);
    settle(&mut studio);
    picture(&studio, "case.png");
    // A keyboard with a case cannot lean like this, so the field is red and the last good one stays.
    type_into(&mut studio, Field::TypingAngle, &["20"]);
    assert!(!studio.typing.as_ref().unwrap().is_good);
    assert_eq!(studio.own_layout().unwrap().1.typing_angle_deg, 3.5);
    send(&mut studio, Message::Dismiss);
    send(&mut studio, Message::Split(false));
    save(&mut studio);
    let file = |folder: &Path| json_of(folder, "layouts/split-3x6.json");
    let now = file(folder.path());
    assert_eq!(now["typing_angle_deg"], 3.5);
    assert_eq!(now["case"], json!({"colour": "#30343A"}));

    send(&mut studio, Message::Case(false));
    type_into(&mut studio, Field::TypingAngle, &["20"]);
    save(&mut studio);
    assert_eq!(file(folder.path())["case"], json!(false));
    assert_eq!(file(folder.path())["typing_angle_deg"], 20.0);
    settle(&mut studio);
    send(&mut studio, Message::Case(true));
    assert!(
        studio
            .refused
            .as_ref()
            .is_some_and(|why| why.contains("15 degrees"))
    );
    let mut errors = studio.compiled.errors.iter();
    assert!(
        errors.all(|error| error.code == "missing-cap"),
        "it was told and not done"
    );
    undo_all(&mut studio);

    // A board that is no split has no halves.
    send(&mut studio, Message::Copy);
    send(&mut studio, Message::Split(true));
    assert!(
        studio
            .refused
            .as_ref()
            .is_some_and(|why| why.contains("half"))
    );
    assert!(studio.compiled.boards[0].layout.is_some());
}

#[test]
fn a_layout_that_is_broken_or_gone_is_told_and_can_be_repaired() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::Copy);
    send(&mut studio, Message::AddExample(ExampleBoard::SixtyAnsi));
    save(&mut studio);
    let good = std::fs::read_to_string(folder.path().join("layouts/hhkb-7u.json")).unwrap();

    // Somebody names a file that is not there, and one whose keys lie on each other.
    let keyset = std::fs::read_to_string(folder.path().join("keyset.json")).unwrap();
    let gone = keyset.replace("layouts/hhkb-7u.json", "layouts/gone.json");
    write(&mut studio, folder.path(), "keyset.json", &gone);
    assert_eq!(
        studio.keyset.placements.len(),
        1,
        "it is none of the keyset"
    );
    assert_eq!(names(&studio), ["hhkb", "60-ansi"]);
    assert_eq!(
        studio.own_board().unwrap().0,
        "60-ansi",
        "who works on one stays there"
    );
    send(&mut studio, Message::Choose("hhkb".to_owned()));
    window(&studio)
        .find("This keyboard cannot be shown")
        .unwrap();
    picture(&studio, "boards-gone.png");
    // Its rules can still be changed, and the other one is left alone.
    send(&mut studio, Message::LeaveOut("extras".to_owned()));
    assert_eq!(own(&studio).kits, ["base", "hhkb"]);
    type_into(&mut studio, Field::BoardName, &["mine"]);
    studio.change(app::Message::Submit);
    settle(&mut studio);
    assert_eq!(studio.own_board().unwrap().0, "mine");
    save(&mut studio);

    let mut layout: Value = serde_json::from_str(&good).unwrap();
    layout["seats"][1]["x"] = json!(0.25);
    write(
        &mut studio,
        folder.path(),
        "layouts/gone.json",
        &layout.to_string(),
    );
    window(&studio)
        .find("This keyboard cannot be shown")
        .unwrap();
    assert_eq!(studio.failed, None, "nobody tries to draw it");
    picture(&studio, "boards-broken.png");
    write(&mut studio, folder.path(), "layouts/gone.json", &good);
    assert_eq!(studio.own_board().unwrap().0, "mine");
    assert!(studio.boards.seats.is_some());
    assert_eq!(studio.placement, 0);
    settle(&mut studio);
    assert!(studio.board.is_some());

    // Whoever looks at one that cannot be shown comes back to it.
    write(
        &mut studio,
        folder.path(),
        "keyset.json",
        &gone.replace("gone.json", "none.json"),
    );
    send(&mut studio, Message::Choose("hhkb".to_owned()));
    for tab in [Tab::Kits, Tab::Boards] {
        studio.change(app::Message::Go(tab));
        settle(&mut studio);
    }
    assert_eq!(studio.own_board().unwrap().0, "hhkb");
    studio.change(app::Message::Undo);
    settle(&mut studio);
    send(&mut studio, Message::Choose("mine".to_owned()));

    // While the file is broken, what was good stays and nobody writes over it.
    write(&mut studio, folder.path(), "layouts/gone.json", "{");
    send(&mut studio, Message::Case(false));
    assert!(studio.refused.is_some());
    assert_eq!(
        std::fs::read_to_string(folder.path().join("layouts/gone.json")).unwrap(),
        "{"
    );
    assert!(studio.boards.seats.is_some());
}

/// Its picture comes back under the name that it had when somebody began to draw it.
#[test]
fn a_keyboard_that_is_renamed_while_it_is_drawn_is_drawn_again() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    for (n, board) in ExampleBoard::ALL.iter().take(3).enumerate() {
        studio.change(tell(Message::AddExample(*board)));
        let drawing = studio.take_work();
        let new = format!("board {n}");
        type_into(&mut studio, Field::BoardName, &[&new]);
        studio.change(app::Message::Submit);
        assert_eq!(studio.refused, None);
        for work in drawing {
            work(&mut |message| studio.change(message));
        }
    }
    settle(&mut studio);
    for name in names(&studio) {
        assert!(studio.boards.picture(name).is_some(), "{name}");
    }
}

#[test]
fn twenty_keyboards_and_long_names() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    for board in ExampleBoard::ALL.iter().cycle().take(19) {
        studio.change(tell(Message::AddExample(*board)));
    }
    let long = "a keyboard with a name that is much longer than there is room for on its card";
    type_into(&mut studio, Field::BoardName, &[long]);
    studio.change(app::Message::Submit);
    settle(&mut studio);
    assert_eq!(names(&studio).len(), 20);
    assert_eq!(studio.failed, None);
    for name in names(&studio) {
        assert!(studio.boards.picture(name).is_some(), "{name}");
    }
    picture(&studio, "boards-many.png");
    // Only what is different is drawn again.
    let drawn = |studio: &Studio, name: &str| {
        std::ptr::from_ref(studio.boards.picture(name).unwrap()).addr()
    };
    let before: Vec<_> = names(&studio)
        .iter()
        .map(|name| drawn(&studio, name))
        .collect();
    send(&mut studio, Message::Fill(Some("accent".to_owned())));
    let after: Vec<_> = names(&studio)
        .iter()
        .map(|name| drawn(&studio, name))
        .collect();
    let same = before.iter().zip(&after).filter(|(a, b)| a == b).count();
    assert_eq!(same, 19);
}

#[test]
fn what_an_agent_changes_shows_at_once() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    let keyset = std::fs::read_to_string(folder.path().join("keyset.json")).unwrap();
    let mut theirs: Value = serde_json::from_str(&keyset).unwrap();
    theirs["placements"]["desk"] = json!({"layout": "example:tkl-ansi", "kits": ["numpad"]});
    write(
        &mut studio,
        folder.path(),
        "keyset.json",
        &theirs.to_string(),
    );
    assert_eq!(names(&studio), ["desk", "hhkb"], "theirs is the first now");
    assert!(studio.news.is_some());
    assert_eq!(studio.own_board().unwrap().0, "hhkb");
    send(&mut studio, Message::Choose("desk".to_owned()));
    let seat = seats(&studio, SeatStatus::Missing)[0];
    send(&mut studio, Message::Press(seat));
    // The keyboard that somebody looks at is gone.
    write(&mut studio, folder.path(), "keyset.json", &keyset);
    assert_eq!(studio.own_board().unwrap().0, "hhkb");
    assert_eq!(studio.boards.open, None);
}

#[test]
fn the_audit_counts_again_when_the_kits_change() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    click(&mut studio, "QMK Audit");
    settle(&mut studio);
    picture(&studio, "audit.png");
    let totals = |studio: &Studio| studio.boards.counting.audit().unwrap().survey.totals;
    assert_eq!(
        (totals(&studio).fitting(), totals(&studio).keyboards),
        (2, 4)
    );
    let steps = studio.boards.counting.audit().unwrap().survey.advice.len();
    assert_eq!(steps, 2);

    // All caps of a step are one change, and a second click adds nothing.
    let caps = |studio: &Studio| studio.keyset.kits[0].keys.len();
    let before = caps(&studio);
    let mut ui = window(&studio);
    ui.click("+ Add to base").unwrap();
    let messages: Vec<_> = ui.into_messages().collect();
    studio.change(tell(Message::InAudit(audit::Message::Add(1))));
    assert_eq!(caps(&studio), before + 4);
    assert!(studio.boards.counting.is_old());
    for message in messages {
        studio.change(message);
    }
    assert_eq!(caps(&studio), before + 4);
    assert_eq!(studio.compiled.errors, [], "they lie on nothing");
    settle(&mut studio);
    assert!(!studio.boards.counting.is_old());
    assert_eq!(totals(&studio).fitting(), 3);
    audit(&mut studio, audit::Message::Into("numpad".to_owned()));
    click(&mut studio, "+ Add to numpad");
    settle(&mut studio);
    assert_eq!(totals(&studio).fitting(), 4);
    window(&studio)
        .find("There is nothing to add: all keyboards fit.")
        .unwrap();
    picture(&studio, "audit-all.png");
    studio.change(app::Message::Undo);
    settle(&mut studio);
    assert_eq!(totals(&studio).fitting(), 3);

    // Another colour is no reason to count, and neither is another keyboard.
    let last = Arc::as_ptr(studio.boards.counting.audit().unwrap());
    send(&mut studio, Message::AddExample(ExampleBoard::TklAnsi));
    send(&mut studio, Message::See(View::Audit));
    assert_eq!(Arc::as_ptr(studio.boards.counting.audit().unwrap()), last);
    // Elsewhere nobody counts, and here they do again.
    studio.change(app::Message::Go(Tab::Kits));
    studio.change(app::Message::AddPreset(KitPreset::Alice));
    assert_eq!(studio.refused, None);
    settle(&mut studio);
    assert_eq!(Arc::as_ptr(studio.boards.counting.audit().unwrap()), last);
    studio.change(app::Message::Go(Tab::Boards));
    settle(&mut studio);
    assert_ne!(Arc::as_ptr(studio.boards.counting.audit().unwrap()), last);
}

/// QMK with one keyboard: numbers and letters, and an Insert right of the numbers.
fn qmk_with_an_insert() -> Arc<Archive> {
    let rows = [
        "1 2 3 4 5 6 7 8 9 0 INS",
        "Q W E R T Y U I O P",
        "A S D F G H J K L SCLN",
        "Z X C V B N M COMM DOT SLSH",
    ];
    let keys = rows.iter().enumerate().flat_map(|(y, row)| {
        let codes = row.split(' ').enumerate();
        codes.map(move |(x, code)| (json!({"x": x, "y": y}), format!("KC_{code}")))
    });
    let (keys, codes): (Vec<Value>, Vec<String>) = keys.unzip();
    let info = json!({"layouts": {"LAYOUT": {"layout": keys}}});
    let keymap = json!({"layout": "LAYOUT", "layers": [codes]});
    let files = [
        ("keyboards/maker/fir/keyboard.json", info),
        ("keyboards/maker/fir/keymaps/default/keymap.json", keymap),
    ];
    let files = files.map(|(path, json)| (path.to_owned(), json.to_string().into_bytes()));
    Arc::new(Archive::from_files("0123abc", "2026-12-21", files))
}

#[test]
fn a_cap_is_added_that_has_another_one_in_its_place() {
    let folder = copy();
    change_keys(folder.path(), "Insert", "legend", "Page Up");
    let mut studio = opened_in(folder.path(), &DARK);
    studio.qmk = Qmk::Here(qmk_with_an_insert());
    click(&mut studio, "Boards & Coverage");
    settle(&mut studio);
    click(&mut studio, "QMK Audit");
    settle(&mut studio);
    picture(&studio, "audit-could-fit.png");
    let survey = |studio: &Studio| studio.boards.counting.audit().unwrap().survey.clone();
    let before = survey(&studio);
    assert_eq!((before.totals.as_designed, before.totals.could_fit), (0, 1));
    assert_eq!(before.own_legends.len(), 1);
    // A second click adds nothing.
    let caps = |studio: &Studio| studio.keyset.kits[0].keys.len();
    let count = caps(&studio);
    click(&mut studio, "R1 1u Insert");
    studio.change(tell(Message::InAudit(audit::Message::AddOwn(0))));
    assert_eq!(caps(&studio), count + 1);
    let last = studio.keyset.kits[0].keys.last().unwrap();
    assert_eq!((&*last.legend, last.cap.width()), ("Insert", 1.0));
    studio.change(app::Message::Undo);
    settle(&mut studio);
    // If it cannot be added, that is told, also where no keyboard is a near miss.
    assert_eq!(survey(&studio).near_misses, []);
    save(&mut studio);
    let file = folder.path().join("kits/base.json");
    let good = std::fs::read_to_string(&file).unwrap();
    write(&mut studio, folder.path(), "kits/base.json", "{");
    click(&mut studio, "R1 1u Insert");
    let why = studio.refused.clone().unwrap();
    window(&studio).find(why.as_str()).unwrap();
    write(&mut studio, folder.path(), "kits/base.json", &good);
    click(&mut studio, "R1 1u Insert");
    settle(&mut studio);
    let after = survey(&studio);
    assert_eq!((after.totals.as_designed, after.totals.could_fit), (1, 0));
    assert_eq!(after.own_legends, []);
    assert!(window(&studio).find("FOR MORE KEYS AS DESIGNED").is_err());
}

/// QMK's keyboards are read for the rows of a profile, which takes the longest.
#[test]
fn a_change_of_the_rows_while_it_counts_is_counted_for_the_new_ones() {
    let count = |studio: &Studio| {
        let audit = studio.boards.counting.audit().unwrap();
        audit.json().unwrap()
    };
    let rows = |bottom_row| {
        app::Message::Edit(Edit::SetProfile {
            profile: fusio_core::profile::ProfileId::Cherry,
            bottom_row: Some(bottom_row),
        })
    };
    let [first, second] = [SculptRow::R4, SculptRow::R3];
    let folder = copy();
    let mut fresh = at_boards(folder.path());
    fresh.change(rows(second));
    send(&mut fresh, Message::See(View::Audit));
    let expected = count(&fresh);
    assert_ne!(expected, {
        fresh.change(rows(first));
        settle(&mut fresh);
        count(&fresh)
    });

    let folder = copy();
    let mut studio = at_boards(folder.path());
    studio.change(tell(Message::See(View::Audit)));
    // Somebody counts, and has not told yet.
    studio.boards.counting = Counting::default();
    studio.count_again();
    let mut told = Vec::new();
    for work in studio.take_work() {
        work(&mut |message| told.push(message));
    }
    for message in told {
        studio.change(message);
    }
    let counting = studio.take_work();
    assert_eq!(counting.len(), 1);
    studio.change(rows(second));
    for work in counting {
        work(&mut |message| studio.change(message));
    }
    settle(&mut studio);
    assert_eq!(count(&studio), expected);
}

#[test]
fn a_near_miss_becomes_a_keyboard_of_the_keyset_once() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    for _ in 0..2 {
        click(&mut studio, "QMK Audit");
        settle(&mut studio);
        click(&mut studio, "maker/tkl_cedar (−1)");
        settle(&mut studio);
        assert_eq!(studio.boards.view, View::Placements);
        assert_eq!(names(&studio), ["hhkb", "tkl-cedar"]);
        assert_eq!(studio.own_board().unwrap().0, "tkl-cedar");
        send(&mut studio, Message::Choose("hhkb".to_owned()));
    }
    send(&mut studio, Message::Choose("tkl-cedar".to_owned()));
    let missing = seats(&studio, SeatStatus::Missing);
    assert_eq!(missing.len(), 1);
    send(&mut studio, Message::Press(missing[0]));
    picture(&studio, "near-miss.png");
}

#[test]
fn a_report_is_written_and_nothing_is_written_over_without_asking() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    click(&mut studio, "QMK Audit");
    settle(&mut studio);
    let report = folder.path().join("coverage.json");
    click(&mut studio, "Export JSON Report");
    settle(&mut studio);
    let written = |name: &str| Some(Exported::Written(name.to_owned()));
    assert_eq!(studio.boards.counting.exported, written("coverage.json"));
    let text = std::fs::read_to_string(&report).unwrap();
    let json: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["source"]["date"], "2026-12-21");
    assert_eq!(json["totals"]["as_designed"], 2);
    // The same again is no reason to ask.
    click(&mut studio, "Export JSON Report");
    settle(&mut studio);
    assert_eq!(studio.boards.counting.exported, written("coverage.json"));

    std::fs::write(&report, "mine").unwrap();
    click(&mut studio, "Export JSON Report");
    settle(&mut studio);
    assert_eq!(studio.boards.counting.exported, Some(Exported::Asks));
    picture(&studio, "audit-asks.png");
    assert_eq!(std::fs::read_to_string(&report).unwrap(), "mine");
    click(&mut studio, "Keep Both");
    settle(&mut studio);
    assert_eq!(studio.boards.counting.exported, written("coverage-2.json"));
    assert_eq!(std::fs::read_to_string(&report).unwrap(), "mine");
    audit(&mut studio, audit::Message::Export(Over::Write));
    assert_eq!(std::fs::read_to_string(&report).unwrap(), text);

    // With other kits it says something else, and that is not written.
    assert_eq!(studio.boards.counting.exported, written("coverage.json"));
    audit(&mut studio, audit::Message::Add(0));
    assert_eq!(studio.boards.counting.exported, None);
}

#[test]
fn the_problems_show_here_too() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    send(&mut studio, Message::AddExample(ExampleBoard::Alice));
    // All missing caps for Alice are grouped into one issue entry in the top bar.
    click(&mut studio, "1 issue");
    settle(&mut studio);
    assert!(matches!(studio.panel, Some(Panel::Problems(_))));
    picture(&studio, "boards-problems.png");
    // It lies over the box beside a seat, so it closes first.
    let seat = seats(&studio, SeatStatus::Missing)[0];
    studio.boards.open = Some(seat);
    studio.change(app::Message::Leave);
    assert_eq!(
        (studio.panel.is_none(), studio.boards.open),
        (true, Some(seat))
    );
    studio.change(app::Message::Leave);
    assert_eq!(studio.boards.open, None);
}

#[test]
fn a_problem_leads_to_its_seat() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    for board in [ExampleBoard::Alice, ExampleBoard::SixtyFiveAnsi] {
        send(&mut studio, Message::AddExample(board));
    }
    let hint = studio.compiled.advisories[0].clone();
    let missing = &studio.compiled.boards[1];
    let missing = (missing.name.clone(), missing.missing[0].seats[0].clone());
    for (words, (board, seat), status) in [
        ("Inspect Board", missing, SeatStatus::Missing),
        (
            "Jump to Seat",
            (hint.board, hint.seat),
            // A cap of its own row is left over for it.
            SeatStatus::CouldFit,
        ),
    ] {
        studio.change(app::Message::Go(Tab::Kits));
        let shelf = match status {
            SeatStatus::Missing => Shelf::Errors,
            _ => Shelf::Hints,
        };
        studio.change(app::Message::Open(Panel::Problems(shelf)));
        settle(&mut studio);
        picture(&studio, &format!("problems-{status}.png"));
        click(&mut studio, words);
        settle(&mut studio);
        assert_eq!((studio.tab, studio.panel.is_none()), (Tab::Boards, true));
        assert_eq!(studio.own_board().unwrap().0, board);
        let open = studio.boards.open.expect("its seat is open");
        let open = &studio.boards.seats.as_ref().unwrap().0[open];
        assert_eq!((open.status(), &open.report.seat), (status, &seat));
    }
}

#[test]
fn without_kits_nothing_dresses_a_keyboard_and_nothing_breaks() {
    let folder = copy();
    let path = folder.path().join("keyset.json");
    let mut own = json_of(folder.path(), "keyset.json");
    own["kits"] = json!([]);
    std::fs::write(&path, own.to_string()).unwrap();
    let mut studio = Studio::open(folder.path(), &DARK).unwrap();
    studio.qmk = Qmk::Here(small_qmk());
    studio.tab = Tab::Boards;
    settle(&mut studio);
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), 60);
    let seat = seats(&studio, SeatStatus::Missing)[0];
    send(&mut studio, Message::Press(seat));
    send(&mut studio, Message::AddCap);
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), 60);
    send(&mut studio, Message::See(View::Audit));
    audit(&mut studio, audit::Message::Add(0));
    let totals = studio.boards.counting.audit().unwrap().survey.totals;
    assert_eq!((totals.fitting(), studio.failed.as_ref()), (0, None));
}

/// While another part of the studio shows, nobody asks for a count of what the kits are by then.
#[test]
fn a_count_is_of_the_kits_that_it_was_asked_for() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    click(&mut studio, "QMK Audit");
    settle(&mut studio);
    let covered = |studio: &Studio| {
        let audit = studio.boards.counting.audit().unwrap();
        audit.survey.totals.fitting()
    };
    let answers = |studio: &mut Studio| {
        let mut told = Vec::new();
        for work in studio.take_work() {
            work(&mut |message| told.push(message));
        }
        told
    };
    studio.change(tell(Message::InAudit(audit::Message::Add(1))));
    let asked = answers(&mut studio);
    // Somebody goes away before it is counted, and takes the caps out of the kits.
    studio.change(app::Message::Go(Tab::Kits));
    studio.change(app::Message::Edit(Edit::DeleteKit("base".to_owned())));
    for message in asked.clone() {
        studio.change(message);
    }
    let counted = answers(&mut studio);
    for message in counted {
        studio.change(message);
    }
    assert_eq!(covered(&studio), 3, "with the caps that were added");
    // It is known, whoever asks for it once more.
    for message in asked {
        studio.change(message);
    }
    assert!(answers(&mut studio).is_empty(), "nothing is counted twice");

    studio.change(app::Message::Undo);
    studio.change(app::Message::Go(Tab::Boards));
    settle(&mut studio);
    assert!(!studio.boards.counting.is_old());
    assert_eq!(covered(&studio), 3);
    studio.change(app::Message::Edit(Edit::DeleteKit("base".to_owned())));
    settle(&mut studio);
    assert_eq!(covered(&studio), 0);
}

/// It comes when it comes, and somebody may be at something else.
#[test]
fn a_keyboard_that_was_taken_in_does_not_get_in_the_way() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    let take = Message::Take("maker/tkl_cedar".to_owned(), None);
    studio.change(tell(take));
    let work = studio.take_work();
    type_into(&mut studio, Field::KeysetName, &["Harb"]);
    let why = "that is not possible".to_owned();
    studio.refused = Some(why.clone());
    for work in work {
        work(&mut |message| studio.change(message));
    }
    assert_eq!(names(&studio), ["hhkb", "tkl-cedar"]);
    assert_eq!(studio.refused, Some(why));
    assert_eq!(studio.keyset.name, "Harb", "what is typed is not lost");
    assert!(studio.typing.is_some());
    type_into(&mut studio, Field::KeysetName, &["Harbour"]);
    studio.change(app::Message::Submit);
    assert_eq!(studio.keyset.name, "Harbour");
}

#[test]
fn a_keyboard_that_is_named_and_then_deleted_is_the_same_one() {
    let mut studio = opened(&DARK);
    send(&mut studio, Message::AddExample(ExampleBoard::TklAnsi));
    let name = studio.own_board().unwrap().0.to_owned();
    type_into(&mut studio, Field::BoardName, &["desk"]);
    studio.change(tell(Message::Delete(name)));
    assert_eq!((names(&studio), &studio.refused), (vec!["hhkb"], &None));
}

#[test]
fn one_question_delta_card_resolves_all_missing_caps_in_one_step() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    let kits_before = studio.keyset.kits.len();
    send(&mut studio, Message::AddExample(ExampleBoard::Alice));
    // Adding an incomplete board immediately opens the one-question delta card with dashed preview.
    assert!(studio.boards.active_question("alice").is_some());
    assert!(studio.preview_fill_style().is_some());
    // All missing caps for Alice are grouped into one issue entry in the top bar.
    window(&studio).find("1 issue").unwrap();
    window(&studio).find("1 question").unwrap();
    window(&studio)
        .find("Dashed caps are new. The keyboard shows them as they would look.")
        .unwrap();
    picture(&studio, "boards-delta-question.png");

    // Apply default "new add-on kit" resolution in ONE Undo step.
    send(&mut studio, Message::ApplyDelta);
    assert_eq!(studio.refused, None);
    assert_eq!(studio.boards.active_question("alice"), None);
    assert_eq!(studio.keyset.kits.len(), kits_before + 1);
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), 0);
    assert_eq!(studio.compiled.errors, []);

    // One Ctrl Z reverts the entire new kit + placement wiring at once.
    studio.change(app::Message::Undo);
    settle(&mut studio);
    assert_eq!(studio.keyset.kits.len(), kits_before);
    assert_ne!(seats(&studio, SeatStatus::Missing), [] as [usize; 0]);

    // Regression: "Add directly into Base" shifts kits below Base so zero `overlapping-kits` occur.
    send(&mut studio, Message::OpenDelta);
    send(&mut studio, Message::DeltaChoice(DeltaChoice::IntoBase));
    send(&mut studio, Message::ApplyDelta);
    assert_eq!(studio.refused, None);
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), 0);
    assert_eq!(
        studio.compiled.errors,
        [],
        "appending into base shifts lower kits with zero overlaps"
    );
    studio.change(app::Message::Undo);
    settle(&mut studio);
    assert_ne!(seats(&studio, SeatStatus::Missing), [] as [usize; 0]);

    // Re-open via Resolve All… and test preview-only fill in one Undo step.
    send(&mut studio, Message::OpenDelta);
    send(&mut studio, Message::DeltaChoice(DeltaChoice::FillOnly));
    send(&mut studio, Message::ApplyDelta);
    assert_eq!(studio.keyset.kits.len(), kits_before);
    assert!(own(&studio).fill.is_some());
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), 0);

    // `+ Scaffold` defaults to `Only missing caps`: adding `Forty` (already in demo) is refused
    // cleanly, while `Alice` adds only unique caps with zero duplicate alphas.
    studio.change(app::Message::Go(Tab::Kits));
    assert!(studio.kitting.preset_only_missing);
    studio.change(app::Message::AddPreset(KitPreset::Forty));
    assert!(
        studio
            .refused
            .as_deref()
            .is_some_and(|why| why.contains("already in your set")),
        "{:?}",
        studio.refused
    );
    studio.change(app::Message::AddPreset(KitPreset::Alice));
    assert_eq!(studio.refused, None);
    let added = studio.keyset.kits.last().unwrap();
    assert!(
        !added.keys.iter().any(|k| k.legend == "A"),
        "deduplicated preset never adds duplicate alphas"
    );
}

#[test]
fn boards_filter_bar_fix_all_case_swatch_and_search_work() {
    let folder = copy();
    let mut studio = at_boards(folder.path());

    // Clickable Case Colour swatch on a built-in board sets Placement.case without copying.
    send(&mut studio, Message::ToggleCasePicker);
    assert!(studio.boards.case_picker.is_open());
    let palette_name = studio.seen().unwrap().colours().next().unwrap().to_owned();
    send(
        &mut studio,
        Message::SetBoardCase(Some(ColourRef::Name(palette_name.clone()))),
    );
    assert!(!studio.boards.case_picker.is_open());
    assert!(studio.own_layout().is_none(), "built-in layout not copied");
    assert_eq!(own(&studio).case, Some(ColourRef::Name(palette_name)));
    studio.change(app::Message::Undo);
    settle(&mut studio);
    assert_eq!(own(&studio).case, None);

    // Filter pills highlight a status on the canvas and clear on second click or Escape.
    send(&mut studio, Message::AddExample(ExampleBoard::Alice));
    send(&mut studio, Message::DismissDelta);
    send(&mut studio, Message::Filter(Some(SeatFilter::Missing)));
    assert_eq!(studio.boards.filter, Some(SeatFilter::Missing));
    studio.change(app::Message::Leave);
    assert_eq!(studio.boards.filter, None);

    // Fix all opens the one-question delta card when caps are missing.
    send(&mut studio, Message::FixAll);
    assert!(studio.boards.active_question("alice").is_some());
    send(&mut studio, Message::ApplyDelta);
    assert_eq!(seats(&studio, SeatStatus::Missing).len(), 0);

    // When a board has only wrong-row / stand-in seats, FixAll resolves them in 1 Undo step.
    let folder2 = copy();
    for letter in ["Q", "W"] {
        change_keys(folder2.path(), letter, "row", "R3");
    }
    let mut studio2 = at_boards(folder2.path());
    assert_eq!(seats(&studio2, SeatStatus::WrongRow).len(), 2);
    let caps_before = studio2.keyset.kits[0].keys.len();
    send(&mut studio2, Message::FixAll);
    assert_eq!(seats(&studio2, SeatStatus::WrongRow).len(), 0);
    assert_eq!(studio2.keyset.kits[0].keys.len(), caps_before + 2);
    studio2.change(app::Message::Undo);
    settle(&mut studio2);
    assert_eq!(seats(&studio2, SeatStatus::WrongRow).len(), 2);
}

#[test]
fn audit_scope_family_drilldown_new_kit_target_and_near_miss_preview_work() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    click(&mut studio, "QMK Audit");
    settle(&mut studio);
    let all_fitting = studio
        .boards
        .counting
        .audit()
        .unwrap()
        .survey
        .totals
        .fitting();

    // Base-only scope restricts the audit to the first kit only.
    audit(&mut studio, audit::Message::ScopeBaseOnly);
    assert_eq!(studio.boards.counting.scope.len(), 1);
    let base_fitting = studio
        .boards
        .counting
        .audit()
        .unwrap()
        .survey
        .totals
        .fitting();
    assert!(base_fitting <= all_fitting);
    // Toggle another kit in, then reset to All.
    audit(&mut studio, audit::Message::ToggleKit("numpad".to_owned()));
    assert_eq!(studio.boards.counting.scope.len(), 2);
    audit(&mut studio, audit::Message::ScopeAll);
    assert!(studio.boards.counting.scope.is_empty());

    // Family drilldown expands, closes on Escape in Audit view, and shows boards.
    let family = studio.boards.counting.audit().unwrap().survey.families[0].family;
    audit(&mut studio, audit::Message::SelectFamily(Some(family)));
    assert_eq!(studio.boards.counting.selected_family, Some(family));
    studio.change(app::Message::Leave);
    assert_eq!(studio.boards.counting.selected_family, None);
    audit(&mut studio, audit::Message::SelectFamily(Some(family)));
    let drill = studio
        .boards
        .counting
        .audit()
        .unwrap()
        .family_drilldown(family, 5, 3);
    assert!(drill.total > 0);
    // Clicking the same family collapses the drawer.
    audit(&mut studio, audit::Message::SelectFamily(Some(family)));
    assert_eq!(studio.boards.counting.selected_family, None);

    // Adding advised caps to a kit outside active subset scope adds that kit into the scope.
    audit(&mut studio, audit::Message::ScopeBaseOnly);
    audit(&mut studio, audit::Message::Into("extras".to_owned()));
    audit(&mut studio, audit::Message::Add(0));
    assert!(studio.boards.counting.includes_kit("extras"));
    studio.change(app::Message::Undo);
    settle(&mut studio);
    audit(&mut studio, audit::Message::ScopeAll);

    // Near-miss pills include exact missing cap preview.
    let nearest = studio.boards.counting.audit().unwrap().nearest_with_caps(8);
    assert_ne!(nearest.len(), 0);
    assert_ne!(nearest[0].2.len(), 0);

    // `+ New kit` target creates a new kit in 1 Undo step and switches target to it.
    let kits_before = studio.keyset.kits.len();
    audit(&mut studio, audit::Message::TargetNewKit);
    assert!(studio.boards.counting.new_kit_target);
    audit(&mut studio, audit::Message::Add(0));
    assert_eq!(studio.refused, None);
    assert_eq!(studio.keyset.kits.len(), kits_before + 1);
    assert!(!studio.boards.counting.new_kit_target);
    studio.change(app::Message::Undo);
    settle(&mut studio);
    assert_eq!(studio.keyset.kits.len(), kits_before);
}

#[test]
fn steep_typing_angle_hides_case_colour_picker() {
    let folder = copy();
    let mut studio = at_boards(folder.path());
    click(&mut studio, "Copy to layouts/");
    settle(&mut studio);
    save(&mut studio);
    let file = match &studio.own_board().unwrap().1.layout {
        fusio_core::schema::LayoutRef::File(file) => file.clone(),
        fusio_core::schema::LayoutRef::Example(_) => panic!("expected local layout copy"),
    };
    let mut layout = json_of(folder.path(), &file);
    layout["typing_angle_deg"] = json!(20);
    if let Some(obj) = layout.as_object_mut() {
        obj.remove("case");
    }
    write(&mut studio, folder.path(), &file, &layout.to_string());
    assert_eq!(studio.own_layout().unwrap().1.typing_angle_deg, 20.0);
    let mut shown = window(&studio);
    assert!(
        shown
            .find("It leans too far for a case, which can have 0 to 15 degrees.")
            .is_ok()
    );
    assert!(shown.find("Case Colour").is_err());
}

#[test]
fn audit_scope_cache_and_delta_kit_guards() {
    let folder = copy();
    let mut studio = at_boards(folder.path());

    // Audit caches nearest/family drills and tracks subset scope across consecutive adds.
    send(&mut studio, Message::See(View::Audit));
    settle(&mut studio);
    assert!(!studio.boards.counting.nearest.is_empty());
    assert!(!studio.boards.counting.family_drills.is_empty());
    let audit_full = studio.boards.counting.audit().unwrap();
    assert!(!audit_full.is_subset);
    audit(&mut studio, audit::Message::ScopeBaseOnly);
    settle(&mut studio);
    assert!(studio.boards.counting.audit().unwrap().is_subset);

    // append_delta_into_kit refuses schema-broken target kit instead of dumping into Base Kit.
    let broken_folder = copy();
    std::fs::write(broken_folder.path().join("kits/extras.json"), "{").unwrap();
    let broken_studio = opened_in(broken_folder.path(), &DARK);
    let q = DeltaQuestion {
        board: "hhkb".to_owned(),
        choice: DeltaChoice::IntoKit("extras".to_owned()),
        style: None,
        just_added: false,
    };
    let placement = studio
        .project
        .now()
        .keyset
        .as_deref()
        .unwrap()
        .placements
        .get("hhkb")
        .unwrap()
        .clone();
    let err = broken_studio
        .append_delta_into_kit(&q, &[], placement)
        .unwrap_err();
    assert!(err.contains("cannot be read"), "unexpected error: {err}");

    // DeltaChoice::FillOnly with auto-matched style matches preview_fill_style().
    send(&mut studio, Message::See(View::Placements));
    send(
        &mut studio,
        Message::AddExample(ExampleBoard::AliceArrowsIso),
    );
    settle(&mut studio);
    let (board_name, board_placement) = studio.own_board().unwrap();
    let (board_name, board_placement) = (board_name.to_owned(), board_placement.clone());
    send(&mut studio, Message::OpenDelta);
    let expected_idx = studio
        .preview_fill_style()
        .expect("expected active preview_fill_style on Placements board with missing caps");
    let expected_style = studio.keyset.styles[expected_idx].name.clone();
    let q_fill = DeltaQuestion {
        board: board_name,
        choice: DeltaChoice::FillOnly,
        style: None,
        just_added: false,
    };
    let edit = studio
        .build_delta_edit(&q_fill, &[], board_placement)
        .unwrap();
    let Edit::SetPlacement { placement, .. } = edit else {
        panic!("expected SetPlacement");
    };
    assert_eq!(placement.fill.as_deref(), Some(expected_style.as_str()));
}

#[test]
fn boards_locale_picker_localizes_coverage_and_resolves_missing_caps() {
    let folder = copy();
    let mut studio = at_boards(folder.path());

    // Add a TKL ISO board, switch its locale to German, and verify missing German caps appear.
    send(&mut studio, Message::AddExample(ExampleBoard::TklIso));
    settle(&mut studio);
    let board_name = studio.own_board().unwrap().0.to_owned();
    send(
        &mut studio,
        Message::Locale(Some(fusio_core::schema::LocaleRef::Builtin(
            fusio_core::kit::iso::IsoLocale::De,
        ))),
    );
    settle(&mut studio);
    assert_eq!(
        own(&studio).locale,
        Some(fusio_core::schema::LocaleRef::Builtin(
            fusio_core::kit::iso::IsoLocale::De
        ))
    );
    let de_board = studio
        .compiled
        .boards
        .iter()
        .find(|b| b.name == board_name)
        .expect("de board");
    assert!(
        de_board.missing.iter().any(|m| m.legend == "Ü"),
        "expected German Ü in missing caps, got: {:?}",
        de_board.missing
    );

    // One-click Resolve All adds every missing German ISO cap, and FixAll replaces any stand-ins!
    send(&mut studio, Message::OpenDelta);
    send(&mut studio, Message::ApplyDelta);
    settle(&mut studio);
    assert_eq!(studio.refused, None);
    let after_delta = studio
        .compiled
        .boards
        .iter()
        .find(|b| b.name == board_name)
        .expect("after delta de board");
    assert_eq!(after_delta.totals.missing, 0);
    send(&mut studio, Message::FixAll);
    settle(&mut studio);
    assert_eq!(studio.refused, None);
    let resolved = studio
        .compiled
        .boards
        .iter()
        .find(|b| b.name == board_name)
        .expect("resolved de board");
    assert_eq!(resolved.totals.missing, 0);
    assert_eq!(resolved.totals.as_designed, resolved.totals.seats);

    // Switching to a custom project locale (`locales/ro.json`) also localizes coverage live.
    let mut keys = fusio_core::schema::NameMap::default();
    keys.insert("[".to_owned(), "key:ă Ă".to_owned());
    studio.change(app::Message::Edit(Edit::SetLocale {
        path: "locales/ro.json".to_owned(),
        locale: fusio_core::schema::LocaleFile {
            schema: None,
            schema_version: fusio_core::schema::SchemaVersion,
            name: "Romanian".to_owned(),
            base: fusio_core::kit::iso::IsoLocale::Iso,
            keys,
        },
    }));
    send(
        &mut studio,
        Message::Locale(Some(fusio_core::schema::LocaleRef::File(
            "locales/ro.json".to_owned(),
        ))),
    );
    settle(&mut studio);
    let ro_board = studio
        .compiled
        .boards
        .iter()
        .find(|b| b.name == board_name)
        .expect("ro board");
    assert!(
        ro_board.missing.iter().any(|m| m.legend == "key:ă Ă"),
        "expected custom key:ă Ă in missing caps, got: {:?}",
        ro_board.missing
    );
}
