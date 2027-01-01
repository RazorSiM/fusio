//! Legends and art as somebody uses them.

use std::fs;
use std::path::{Path, PathBuf};

use fusio_core::schema::{Fonts, Glyph, LegendOptions};
use fusio_core::surface::InkChannel;
use fusio_core::surface::legends::Script;
use fusio_studio::artwork::State;
use fusio_studio::typography::{add_font, items};
use fusio_studio::watch::Change;
use tempfile::TempDir;

use super::fields::Field as Own;
use super::*;
use crate::app::{Message as App, Tab};
use crate::testing::{click, copy, named, opened_in, picture, settle, type_into};
use crate::theme::{DARK, LIGHT, Tokens};
use crate::typing::Field;

const HEAD: &str =
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="8mm" viewBox="0 0 10 8">"#;

/// A novelty 8 mm wide, in two inks.
fn wave() -> String {
    format!(
        r##"{HEAD}<g id="legend" data-colour="Plaster"><path d="M1 2h8v1.5h-8z"/></g><g id="sub" fill="#D9773F"><path d="M1 5h8v1h-8z"/></g></svg>"##
    )
}

fn anchor() -> String {
    format!(r#"{HEAD}<path d="M1 1h5v6h-5z"/></svg>"#)
}

/// The demo in this part of the studio.
fn at_legends(tokens: &'static Tokens) -> (TempDir, Studio) {
    let folder = copy();
    let mut studio = opened_in(folder.path(), tokens);
    studio.change(App::Go(Tab::Legends));
    settle(&mut studio);
    (folder, studio)
}

/// It could not be named in the keyset, and would lie there for nothing.
#[test]
fn a_font_is_not_copied_into_a_project_that_cannot_take_it() {
    let (folder, mut studio) = at_legends(&DARK);
    let file = folder.path().join("keyset.json");
    let good = fs::read_to_string(&file).unwrap();
    let change = || App::Follow(Change::Files(vec!["keyset.json".to_owned()]));
    fs::write(&file, "{").unwrap();
    studio.change(change());
    drop_file(&mut studio, font("Jost/Jost[wght].ttf"));
    assert!(
        studio
            .refused
            .take()
            .is_some_and(|why| why.contains("mistake"))
    );
    assert!(!folder.path().join("fonts").exists());
    fs::write(&file, good).unwrap();
    studio.change(change());
    drop_file(&mut studio, font("Jost/Jost[wght].ttf"));
    assert_eq!(studio.refused, None);
    assert!(folder.path().join("fonts/Jost[wght].ttf").is_file());
}

#[test]
fn each_icon_is_there_once_to_choose() {
    let (folder, mut studio) = at_legends(&DARK);
    write(folder.path(), "icons/enter.svg", &anchor());
    write(folder.path(), "icons/mine.svg", &anchor());
    let files = ["icons/enter.svg", "icons/mine.svg"].map(str::to_owned);
    studio.change(App::Follow(Change::Files(files.to_vec())));
    settle(&mut studio);
    let names = crate::views::legends::icon_names(&studio);
    let mut once = names.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), names.len());
    assert!(names.contains(&"mine".to_owned()));
}

/// Every file is read for the list of all artwork, which nobody waits for while something moves.
#[test]
fn a_drag_does_not_read_all_artwork_again() {
    let (folder, mut studio) = at_legends(&DARK);
    let file = write(folder.path(), "elsewhere/wave.svg", &wave());
    drop_file(&mut studio, file);
    let at = named(&studio, "F1").in_file(&studio.keyset);
    say(&mut studio, Message::PutOn(vec![at]));
    let of = |studio: &Studio| {
        std::sync::Arc::as_ptr(studio.legends.drawn.artwork.what.as_ref().unwrap())
    };
    let before = of(&studio);
    for step in 1..4 {
        studio.change(App::InLegends(Message::Drag(
            studio.grip,
            Vec2::new(f64::from(step) * 0.2, 0.0),
        )));
        settle(&mut studio);
        let drawn = studio.legends.drawn.cap.what.as_ref().unwrap();
        assert!(drawn.key.is_some(), "the cap follows");
        assert_eq!(of(&studio), before);
    }
    say(&mut studio, Message::Drop);
    assert_ne!(of(&studio), before);
}

fn write(folder: &Path, file: &str, text: &str) -> PathBuf {
    let path = folder.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

fn say(studio: &mut Studio, message: Message) {
    studio.change(App::InLegends(message));
    settle(studio);
}

fn drop_file(studio: &mut Studio, file: PathBuf) {
    studio.change(App::Dropped(file));
    settle(studio);
}

fn font(file: &str) -> PathBuf {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    fonts.join(file)
}

fn undo_all(studio: &mut Studio) {
    while studio.project.history().undo_label().is_some() {
        studio.change(App::Undo);
    }
    settle(studio);
}

fn typed(studio: &mut Studio, field: Own, texts: &[&str]) {
    type_into(studio, Field::InLegends(field), texts);
}

#[test]
fn both_screens_are_drawn() {
    for (tokens, name) in [(&DARK, "dark"), (&LIGHT, "light")] {
        let (folder, mut studio) = at_legends(tokens);
        picture(&studio, &format!("typography-{name}.png"));
        click(&mut studio, "Novelty SVG Studio (3-Ink)");
        settle(&mut studio);
        picture(&studio, &format!("novelties-{name}.png"));
        drop_file(&mut studio, write(folder.path(), "from/wave.svg", &wave()));
        drop_file(
            &mut studio,
            write(folder.path(), "from/anchor.svg", &anchor()),
        );
        click(&mut studio, "Make a Legend of It");
        settle(&mut studio);
        picture(&studio, &format!("custom-{name}.png"));
        assert_eq!((&studio.failed, &studio.refused), (&None, &None));
    }
}

#[test]
fn a_font_is_dropped_given_to_a_script_and_taken_out() {
    let (folder, mut studio) = at_legends(&DARK);
    let before = studio.legends.drawn.scripts.what.clone().unwrap();
    drop_file(&mut studio, font("NotoSansJP/NotoSansJP[wght].ttf"));
    assert_eq!(studio.refused, None);
    let name = "Noto Sans JP 2";
    assert_eq!(studio.legends.face.as_deref(), Some(name), "it is open");
    assert!(folder.path().join("fonts/NotoSansJP[wght].ttf").is_file());
    click(&mut studio, "Katakana");
    settle(&mut studio);
    let fonts = |studio: &Studio| studio.own_file().unwrap().fonts.clone();
    assert_eq!(fonts(&studio).scripts[&Script::Katakana], name);
    let after = studio.legends.drawn.scripts.what.clone().unwrap();
    assert_ne!(
        after.picture.look, before.picture.look,
        "it was drawn again"
    );
    typed(&mut studio, Own::Weight, &["9", "90", "900"]);
    assert_eq!(fonts(&studio).faces.get(name).unwrap().weight, Some(900));
    typed(&mut studio, Own::Weight, &["9000"]);
    assert!(!studio.typing.as_ref().unwrap().is_good);
    typed(&mut studio, Own::Weight, &[""]);
    settle(&mut studio);
    picture(&studio, "font-open.png");
    assert_eq!(studio.compiled.errors, []);

    click(&mut studio, "Take Out");
    assert_eq!((&studio.refused, fonts(&studio)), (&None, Fonts::default()));
    undo_all(&mut studio);
    assert!(!studio.is_changed());
    // The file that was copied stays, and nothing names it.
    assert!(folder.path().join("fonts/NotoSansJP[wght].ttf").is_file());

    let broken = write(folder.path(), "from/broken.OTF", "no font");
    drop_file(&mut studio, broken);
    assert!(
        studio
            .refused
            .as_ref()
            .is_some_and(|why| why.starts_with("broken.OTF cannot be used"))
    );
    assert!(!studio.is_changed());
}

#[test]
fn what_a_font_lacks_shows_where_it_would_be() {
    let (_folder, mut studio) = at_legends(&DARK);
    drop_file(&mut studio, font("Jost/Jost[wght].ttf"));
    // Script-coverage guard disables Hiragana (0 coverage) on Latin-only Jost in the UI.
    assert!(
        crate::testing::window(&studio)
            .find("Disabled scripts lack glyphs in this font and cannot be assigned.")
            .is_ok()
    );
    let (covered, total) = fusio_studio::typography::script_coverage(
        &studio.keyset.context,
        "Jost 2",
        Script::Hiragana,
    );
    assert_eq!(covered, 0);
    assert!(total > 0);
    assert!(
        crate::testing::window(&studio)
            .find(format!("× Hiragana (0/{total})"))
            .is_ok()
    );
    // If a file explicitly assigns Jost to Hiragana anyway, missing-glyph diagnostics still show.
    let edit = fusio_studio::typography::turn_script(
        studio.own_file().unwrap(),
        Script::Hiragana,
        "Jost 2",
    );
    studio.change(App::Edit(edit));
    settle(&mut studio);
    let missing = &studio.legends.drawn.scripts.what.as_ref().unwrap().missing;
    assert_eq!(missing[0].script, Some(Script::Hiragana));
    assert!(
        studio
            .compiled
            .errors
            .iter()
            .any(|error| error.code == "missing-glyph")
    );
    picture(&studio, "missing-glyphs.png");
    // Greek is in it, and goes back to the usual face with a second click.
    let edit = |studio: &Studio| {
        studio
            .own_file()
            .unwrap()
            .fonts
            .scripts
            .contains_key(&Script::Greek)
    };
    click(&mut studio, "Greek");
    assert!(edit(&studio));
    click(&mut studio, "Greek");
    assert!(!edit(&studio));
}

#[test]
fn a_font_whose_file_goes_says_so() {
    let (folder, mut studio) = at_legends(&DARK);
    drop_file(&mut studio, font("Jost/Jost[wght].ttf"));
    click(&mut studio, "All legends");
    settle(&mut studio);
    let file = "fonts/Jost[wght].ttf";
    fs::remove_file(folder.path().join(file)).unwrap();
    studio.change(App::Follow(Change::Files(vec![file.to_owned()])));
    settle(&mut studio);
    assert!(
        studio
            .compiled
            .errors
            .iter()
            .any(|error| error.code == "missing-file")
    );
    picture(&studio, "font-gone.png");
    click(&mut studio, "Take Out");
    settle(&mut studio);
    assert_eq!((&studio.refused, studio.compiled.errors.len()), (&None, 0));
}

#[test]
fn a_kit_has_a_script_and_rules_for_its_modifiers() {
    let (_folder, mut studio) = at_legends(&DARK);
    let options = |studio: &Studio| studio.own_kit().unwrap().1.legends.clone();
    say(&mut studio, Message::ChooseKit(2));
    assert_eq!(options(&studio).script, Some(Script::Hiragana));
    click(&mut studio, "Small kana");
    click(&mut studio, "Script only");
    assert!(options(&studio).small_kana && options(&studio).script_only);
    settle(&mut studio);
    picture(&studio, "script-only.png");
    assert_eq!(studio.failed, None);

    say(&mut studio, Message::ChooseKit(0));
    click(&mut studio, "+ Rule");
    settle(&mut studio);
    picture(&studio, "new-rule.png");
    say(&mut studio, Message::MakeRule("Shift".to_owned()));
    assert_eq!(options(&studio).icons, ["Shift"]);
    // Of the two choices for the whole kit and for the rule, the first is the rule's.
    click(&mut studio, "Both");
    assert_eq!(
        (options(&studio).icons.len(), &options(&studio).both[..]),
        (0, &["Shift".to_owned()][..])
    );
    settle(&mut studio);
    picture(&studio, "rules.png");
    click(&mut studio, "×");
    assert_eq!(options(&studio), LegendOptions::default());
    undo_all(&mut studio);
    assert!(!studio.is_changed());
}

#[test]
fn a_glyph_needs_a_name_before_its_file() {
    let (folder, mut studio) = at_legends(&DARK);
    let zero = write(folder.path(), "from/zero.svg", &anchor());
    click(&mut studio, "+ SVG");
    say(&mut studio, Message::NameGlyph(Some("00".to_owned())));
    picture(&studio, "new-glyph.png");
    // With such a name it is an icon like any other.
    drop_file(&mut studio, zero.clone());
    assert_eq!(studio.legends.screen, Screen::Novelties);
    assert_eq!(studio.own_art(), Some(Chosen::Icon("zero".to_owned())));
    studio.change(App::InLegends(Message::Show(Screen::Typography)));
    say(&mut studio, Message::NameGlyph(Some("0".to_owned())));
    drop_file(&mut studio, zero);
    let glyphs = &studio.own_file().unwrap().glyphs;
    assert_eq!(
        glyphs.get("0"),
        Some(&Glyph::File("icons/zero.svg".to_owned()))
    );
    assert_eq!((&studio.legends.glyph, &studio.refused), (&None, &None));
    settle(&mut studio);
    picture(&studio, "glyph.png");
    let icon = studio.artwork().unwrap().icon("zero").unwrap();
    assert_eq!(icon.glyph.as_deref(), Some("0"));
    click(&mut studio, "×");
    assert!(studio.own_file().unwrap().glyphs.is_empty());
}

#[test]
fn a_legend_is_made_changed_renamed_and_deleted() {
    let (_folder, mut studio) = at_legends(&DARK);
    click(&mut studio, "Custom Legends");
    click(&mut studio, "+ Add");
    settle(&mut studio);
    let entry = |studio: &Studio| {
        studio
            .own_legend()
            .map(|(id, legend)| (id.to_owned(), legend.clone()))
    };
    let (id, legend) = entry(&studio).unwrap();
    assert_eq!((&*id, items(&legend).len()), ("My legend", 1));
    typed(&mut studio, Own::Text, &["M", "Ma", "Ma\\nTwo"]);
    typed(&mut studio, Own::Size, &["4,2"]);
    typed(&mut studio, Own::Dx, &["-", "-0.5"]);
    click(&mut studio, "sub2");
    say(&mut studio, Message::AnchorItem(Anchor::BottomRight));
    say(&mut studio, Message::ToggleAdvanced);
    typed(&mut studio, Own::InsetX, &["1"]);
    typed(&mut studio, Own::Spacing, &["0.1"]);
    let LegendEntry::Items {
        items: own,
        inset,
        spacing,
        ..
    } = entry(&studio).unwrap().1
    else {
        panic!();
    };
    assert_eq!(own[0].content, LegendContent::Text("Ma\nTwo".to_owned()));
    assert_eq!(
        (own[0].size, own[0].dx, own[0].at, own[0].ink),
        (Some(4.2), -0.5, Anchor::BottomRight, InkChannel::Sub2)
    );
    assert_eq!((inset, spacing), (Some([1.0, 1.26]), 0.1));
    typed(&mut studio, Own::InsetX, &["", "0.78"]);
    typed(&mut studio, Own::Size, &[""]);
    let LegendEntry::Items {
        items: own, inset, ..
    } = entry(&studio).unwrap().1
    else {
        panic!()
    };
    assert_eq!((own[0].size, inset), (None, None), "as usual again");

    click(&mut studio, "+ Icon");
    assert_eq!(studio.own_item(), 1, "the new one is worked on");
    settle(&mut studio);
    picture(&studio, "legend-with-icon.png");
    let shown = studio.legends.drawn.cap.what.clone().unwrap();
    assert!(shown.key.is_none(), "no key prints it yet");

    // A key that is selected in the kits prints it with a click.
    let at = named(&studio, "F1");
    studio.change(App::Select(vec![at]));
    studio.change(App::Go(Tab::Legends));
    click(&mut studio, "Print It on the Selected Key");
    settle(&mut studio);
    assert_eq!(studio.key(at).1.legend, "My legend");
    assert!(
        studio
            .legends
            .drawn
            .cap
            .what
            .as_ref()
            .unwrap()
            .key
            .is_some()
    );
    click(&mut studio, "Delete Legend");
    assert!(
        studio
            .refused
            .as_ref()
            .is_some_and(|why| why.contains("in use by keys of the kit 'base'"))
    );

    typed(&mut studio, Own::LegendName, &["Macro"]);
    studio.change(App::Submit);
    assert_eq!(
        (&*entry(&studio).unwrap().0, studio.refused.take()),
        ("Macro", None)
    );
    assert_eq!(studio.key(at).1.legend, "Macro");
    settle(&mut studio);
    picture(&studio, "legend-on-key.png");
    assert_eq!(studio.compiled.errors, []);

    // Built on another one: only the items are its own.
    typed(&mut studio, Own::Base, &["E", "Es", "Esc"]);
    assert!(
        matches!(entry(&studio), Some((_, LegendEntry::Extended { base, .. })) if base == "Esc")
    );
    typed(&mut studio, Own::Base, &["No such"]);
    assert!(!studio.typing.as_ref().unwrap().is_good);
    settle(&mut studio);
    picture(&studio, "legend-built-on.png");
    undo_all(&mut studio);
    assert!(!studio.is_changed() && studio.own_legend().is_none());
}

/// On the way to Shift is S, which has no icon.
#[test]
fn keys_have_their_form_again_when_the_base_of_their_legend_is_typed() {
    let (_folder, mut studio) = at_legends(&DARK);
    let legend = typography::new_legend(LegendContent::Text("L".to_owned()));
    studio.change(App::Edit(Edit::SetLegend {
        id: "Own".to_owned(),
        legend: typography::with_base(&legend, Some("Ctrl".to_owned())),
    }));
    let at = named(&studio, "Ctrl");
    let own = Some(ModifierForm::Icon);
    studio.change(App::Edit(Edit::ChangeKeys {
        keys: vec![at.in_file(&studio.keyset)],
        change: KeyChange {
            legend: Some("Own".to_owned()),
            form: Some(own),
            ..KeyChange::default()
        },
    }));
    for (text, form) in [
        ("S", None),
        ("Sh", None),
        ("Shift", own),
        ("", None),
        ("Alt", own),
    ] {
        typed(&mut studio, Own::Base, &[text]);
        // As a pause does.
        studio.keep_going_on();
        assert_eq!(studio.entry(at).unwrap().form, form, "{text}");
        assert_eq!(studio.compiled.errors, [], "{text}");
    }
}

#[test]
fn a_new_legend_begins_with_what_it_is_made_of() {
    let (folder, mut studio) = at_legends(&DARK);
    drop_file(
        &mut studio,
        write(folder.path(), "from/anchor.svg", &anchor()),
    );
    assert_eq!(studio.own_art(), Some(Chosen::Icon("anchor".to_owned())));
    picture(&studio, "icon.png");
    click(&mut studio, "Make a Legend of It");
    settle(&mut studio);
    let (id, legend) = studio.own_legend().unwrap();
    assert_eq!(
        (id, &items(legend)[0].content),
        ("anchor", &LegendContent::Icon("anchor".to_owned()))
    );
    assert_eq!(studio.legends.screen, Screen::Custom);
}

#[test]
fn a_novelty_is_dropped_put_on_a_key_and_placed() {
    let (folder, mut studio) = at_legends(&DARK);
    let from = write(folder.path(), "from/wave.svg", &wave());
    drop_file(&mut studio, from.clone());
    assert_eq!(studio.own_art(), Some(Chosen::Novelty("wave".to_owned())));
    assert!(
        studio
            .news
            .as_ref()
            .is_some_and(|news| news.starts_with("novelties/wave.svg: ")),
        "{:?}",
        studio.news
    );
    picture(&studio, "novelty-unworn.png");
    let shown = studio.legends.drawn.cap.what.clone().unwrap();
    assert_eq!(
        (shown.key.is_none(), shown.cap.to_string()),
        (true, "cherry R1 1u".to_owned())
    );

    let at = named(&studio, "Enter");
    studio.change(App::Select(vec![at]));
    studio.change(App::Go(Tab::Legends));
    click(&mut studio, "Put It on the Selected Key");
    settle(&mut studio);
    let art = |studio: &Studio| studio.entry(at).unwrap().art.clone().unwrap();
    assert_eq!(art(&studio), Art::from("wave".to_owned()));
    assert_eq!(studio.art_keys(), [at.in_file(&studio.keyset)]);
    let edit = studio.anchor_edit(Anchor::TopRight);
    studio.change(App::Edit(edit));
    settle(&mut studio);
    typed(&mut studio, Own::ArtY, &["0.5"]);
    assert_eq!(
        (art(&studio).at, art(&studio).offset),
        (Anchor::TopRight, [0.0, 0.5])
    );
    settle(&mut studio);
    picture(&studio, "novelty-placed.png");
    assert_eq!(studio.compiled.errors, []);

    // Dragging it is one step, from where it was.
    for by in [[1.0, 0.0], [2.0, 0.51], [3.02, 1.0]] {
        studio.change(App::InLegends(Message::Drag(
            studio.grip,
            Vec2::new(by[0], by[1]),
        )));
    }
    studio.change(App::InLegends(Message::Drop));
    settle(&mut studio);
    assert_eq!(art(&studio).offset, [3.0, 1.5]);
    let State::Overflows(by) = studio.own_novelty().unwrap().state else {
        panic!()
    };
    assert!((by - 2.0).abs() < 0.2, "{by}");
    picture(&studio, "novelty-off.png");
    studio.change(App::Undo);
    assert_eq!(art(&studio).offset, [0.0, 0.5]);

    click(&mut studio, "Take It Off");
    assert_eq!(studio.entry(at).unwrap().art, None);
    undo_all(&mut studio);
    assert!(!studio.is_changed());
    // It is there twice only if it is another one.
    drop_file(&mut studio, from.clone());
    assert_eq!(
        fs::read_dir(folder.path().join("novelties"))
            .unwrap()
            .count(),
        1
    );
    fs::write(&from, wave().replace("Plaster", "Ink")).unwrap();
    drop_file(&mut studio, from);
    assert_eq!(studio.own_art(), Some(Chosen::Novelty("wave-2".to_owned())));
    assert!(
        studio
            .news
            .as_ref()
            .unwrap()
            .starts_with("wave.svg is novelties/wave-2.svg here")
    );
}

#[test]
fn a_novelty_on_many_keys_is_placed_on_all_or_on_one() {
    let (folder, mut studio) = at_legends(&DARK);
    write(folder.path(), "novelties/wave.svg", &wave());
    studio.change(App::Follow(Change::Files(vec![
        "novelties/wave.svg".to_owned(),
    ])));
    settle(&mut studio);
    say(&mut studio, Message::Show(Screen::Novelties));
    let keys: Vec<_> = ["Enter", "Tab", "A"]
        .iter()
        .map(|key| named(&studio, key))
        .collect();
    let keys: Vec<_> = keys.iter().map(|at| at.in_file(&studio.keyset)).collect();
    let change = wear(Some("wave"));
    studio.change(App::Edit(Edit::ChangeKeys {
        keys: keys.clone(),
        change,
    }));
    settle(&mut studio);
    assert_eq!(studio.art_keys().len(), 1, "only what shows is placed");
    say(&mut studio, Message::ChooseKey(Placed::All));
    let edit = studio.anchor_edit(Anchor::BottomCentre);
    studio.change(App::Edit(edit));
    settle(&mut studio);
    let places = |studio: &Studio| {
        studio
            .placed_art()
            .iter()
            .map(|(_, art)| art.at)
            .collect::<Vec<_>>()
    };
    assert_eq!(places(&studio), [Anchor::BottomCentre; 3]);
    say(&mut studio, Message::ChooseKey(Placed::On(keys[1].clone())));
    let edit = studio.anchor_edit(Anchor::Middle);
    studio.change(App::Edit(edit));
    settle(&mut studio);
    say(&mut studio, Message::ChooseKey(Placed::All));
    assert_eq!(
        places(&studio)
            .iter()
            .filter(|at| **at == Anchor::Middle)
            .count(),
        1
    );
    picture(&studio, "novelty-on-many.png");
    click(&mut studio, "Take It Off 3 Keys");
    assert!(
        studio.own_novelty().unwrap().worn.is_empty() || {
            settle(&mut studio);
            studio.own_novelty().unwrap().worn.is_empty()
        }
    );
}

#[test]
fn what_another_program_saves_shows_at_once() {
    let (folder, mut studio) = at_legends(&DARK);
    say(&mut studio, Message::Show(Screen::Novelties));
    let saved = |studio: &mut Studio, text: &str| {
        write(
            folder.path(),
            "novelties/a very long name of a novelty for the Enter.svg",
            text,
        );
        let file = "novelties/a very long name of a novelty for the Enter.svg".to_owned();
        studio.change(App::Follow(Change::Files(vec![file])));
        settle(studio);
        studio.own_novelty().unwrap().state.clone()
    };
    assert_eq!(saved(&mut studio, &wave()), State::Fits);
    let text = format!(
        r#"{HEAD}<g id="legend"><text>Hi</text></g><g id="sub"><path fill="url(#a)" d="M1 1h5v6z"/></g></svg>"#
    );
    assert!(matches!(saved(&mut studio, &text), State::Broken(_)));
    picture(&studio, "novelty-broken.png");
    let shown = |studio: &Studio| studio.legends.drawn.cap.what.clone().unwrap();
    assert!(
        shown(&studio).novelty.is_none(),
        "a blank cap shows where it will be"
    );
    let empty = format!(r#"{HEAD}<g id="legend"/><g id="sub"/></svg>"#);
    assert_eq!(saved(&mut studio, &empty), State::Empty);
    picture(&studio, "novelty-empty.png");
    assert_eq!(saved(&mut studio, &wave()), State::Fits);
    assert!(shown(&studio).novelty.is_some());
    // It is chosen by itself, and gone when its file is.
    fs::remove_dir_all(folder.path().join("novelties")).unwrap();
    studio.change(App::Follow(Change::Anything));
    settle(&mut studio);
    assert_eq!(
        studio.own_art(),
        Some(Chosen::Novelty("fusio/pour".to_owned()))
    );
}

#[test]
fn a_template_that_was_saved_is_the_next_novelty() {
    let (folder, mut studio) = at_legends(&DARK);
    assert_eq!(studio.template_cap(), None, "nobody sees a cap there");
    say(&mut studio, Message::Show(Screen::Novelties));
    let cap = studio.template_cap().unwrap();
    assert_eq!(cap.to_string(), "cherry R1 1u");
    let svg = fusio_core::surface::novelties::template(&cap);
    let path = write(folder.path(), "novelties/drop.svg", &svg);
    say(
        &mut studio,
        Message::Took(Ok(Taken::Template(path.clone()))),
    );
    assert_eq!(studio.own_art(), Some(Chosen::Novelty("drop".to_owned())));
    assert_eq!(studio.own_novelty().unwrap().state, State::Empty);
    picture(&studio, "template.png");
    // Somewhere else it is a file like any other.
    let other = write(folder.path(), "elsewhere/drip.svg", &svg);
    say(&mut studio, Message::Took(Ok(Taken::Template(other))));
    assert_eq!(studio.own_art(), Some(Chosen::Novelty("drop".to_owned())));
    fs::write(path, wave()).unwrap();
    studio.change(App::Follow(Change::Files(vec![
        "novelties/drop.svg".to_owned(),
    ])));
    settle(&mut studio);
    assert_eq!(studio.own_novelty().unwrap().state, State::Fits);
}

#[test]
fn a_keyset_with_mistakes_can_be_looked_at() {
    let (folder, mut studio) = at_legends(&DARK);
    let base = folder.path().join("kits/base.json");
    fs::write(&base, "{").unwrap();
    studio.change(App::Follow(Change::Files(vec![
        "kits/base.json".to_owned(),
    ])));
    for screen in [Screen::Typography, Screen::Novelties] {
        say(&mut studio, Message::Show(screen));
    }
    say(&mut studio, Message::Show(Screen::Typography));
    click(&mut studio, "Icon");
    assert!(
        studio
            .refused
            .as_ref()
            .is_some_and(|why| why.contains("mistake"))
    );
    // One that has never been read is not there to be changed.
    let mut studio = opened_in(folder.path(), &DARK);
    studio.change(App::Go(Tab::Legends));
    settle(&mut studio);
    picture(&studio, "kit-broken.png");
    assert_eq!(studio.failed, None);
}

#[test]
fn a_keyset_with_hardly_anything_in_it_has_nothing_to_fear() {
    let folder = tempfile::tempdir().unwrap();
    for styles in [r#"{"alpha": {"cap": "Fog", "legend": "Slate"}}"#, "{}"] {
        let keyset = format!(
            r##"{{"schema_version": 1, "name": "Bare", "palette": {{"Fog": "#D9DDD8", "Slate": "#3C4650"}},
                "styles": {styles}, "kits": [{{"kit": "base", "at": [0, 0]}}]}}"##
        );
        write(folder.path(), "keyset.json", &keyset);
        let kit = r#"{"schema_version": 1, "name": "Base", "keys": []}"#;
        write(folder.path(), "kits/base.json", kit);
        let mut studio = opened_in(folder.path(), &DARK);
        studio.change(App::Go(Tab::Legends));
        settle(&mut studio);
        for screen in [Screen::Novelties, Screen::Typography] {
            say(&mut studio, Message::Show(screen));
        }
        say(&mut studio, Message::ShowSide(Side::Custom));
        say(&mut studio, Message::AddLegend);
        assert_eq!((&studio.refused, &studio.failed), (&None, &None));
        picture(&studio, &format!("bare-{}.png", styles.len()));
        undo_all(&mut studio);
    }
}

#[test]
fn put_legend_on_follows_rename_and_screen_keeps_side_synced() {
    let folder = copy();
    let mut studio = opened_in(folder.path(), &DARK);
    studio.change(App::Go(Tab::Legends));
    settle(&mut studio);
    say(&mut studio, Message::Show(Screen::Custom));
    assert_eq!(studio.legends.side, Side::Custom);
    say(&mut studio, Message::Show(Screen::Typography));
    assert_eq!(studio.legends.side, Side::Rules);
    say(&mut studio, Message::Show(Screen::Custom));
    say(&mut studio, Message::Show(Screen::Novelties));
    assert_eq!(studio.legends.side, Side::Rules);

    let mut msg = App::InLegends(Message::PutLegendOn("Old".to_owned(), Vec::new()));
    msg.follow(&Edit::RenameLegend {
        id: "Old".to_owned(),
        new: "New".to_owned(),
    });
    assert!(matches!(
        msg,
        App::InLegends(Message::PutLegendOn(id, _)) if id == "New"
    ));
}

/// Do what is begun, and keep what comes of it.
fn answers(studio: &mut Studio) -> Vec<App> {
    let mut told = Vec::new();
    for work in studio.take_work() {
        work(&mut |message| told.push(message));
    }
    told
}

/// The keyset breaks while the file is copied. It cannot be named any more, and is taken away again.
#[test]
fn a_file_that_cannot_be_named_does_not_stay() {
    let glyph = |file| App::InLegends(Message::Take(Wanted::Glyph("é".to_owned()), file));
    let (folder, mut studio) = at_legends(&DARK);
    let svg = write(folder.path(), "elsewhere/accent.svg", &anchor());
    let keyset = folder.path().join("keyset.json");
    let good = fs::read_to_string(&keyset).unwrap();
    let change = || App::Follow(Change::Files(vec!["keyset.json".to_owned()]));
    let jost = font("Jost/Jost[wght].ttf");
    for (take, file) in [
        (App::Dropped(jost.clone()), "fonts/Jost[wght].ttf"),
        (glyph(svg.clone()), "icons/accent.svg"),
    ] {
        let file = folder.path().join(file);
        say(&mut studio, Message::Show(Screen::Novelties));
        say(&mut studio, Message::NameGlyph(Some("é".to_owned())));
        for is_there in [false, true] {
            if is_there {
                // One that somebody has put there is not Studio's to delete.
                fs::write(
                    &file,
                    fs::read(if file.ends_with("accent.svg") {
                        &svg
                    } else {
                        &jost
                    })
                    .unwrap(),
                )
                .unwrap();
            }
            studio.change(take.clone());
            studio.change(App::InLegends(Message::Show(Screen::Novelties)));
            let told = answers(&mut studio);
            assert!(file.is_file());
            fs::write(&keyset, "{").unwrap();
            studio.change(change());
            for message in told {
                studio.change(message);
            }
            let why = studio.refused.take();
            assert!(why.is_some_and(|why| why.contains("mistake")));
            assert_eq!(file.is_file(), is_there, "{}", file.display());
            assert_eq!(studio.legends.screen, Screen::Novelties, "all is as it was");
            assert_eq!(studio.legends.face, None);
            assert_eq!(studio.legends.glyph.as_deref(), Some("é"));
            fs::write(&keyset, &good).unwrap();
            studio.change(change());
        }
    }
}

/// While something is dragged, files wait: that the keyset is broken is known when it is let go.
#[test]
fn a_font_that_comes_during_a_drag_finds_a_broken_keyset() {
    let (folder, mut studio) = at_legends(&DARK);
    studio.change(App::Go(Tab::Kits));
    let at = named(&studio, "F1");
    studio.change(App::Select(vec![at]));
    let start = studio.key(at).1.rect;
    studio.later({
        let project = folder.path().to_owned();
        move |news| {
            let font = add_font(&project, &font("Jost/Jost[wght].ttf")).unwrap();
            news(App::InLegends(Message::Took(Ok(Taken::Font(font)))));
        }
    });
    let told = answers(&mut studio);
    studio.change(App::Drag(studio.grip, Vec2::new(0.0, -1.0)));
    fs::write(folder.path().join("keyset.json"), "{").unwrap();
    let change = Change::Files(vec!["keyset.json".to_owned()]);
    studio.change(App::Follow(change));
    for message in told {
        studio.change(message);
    }
    assert!(studio.refused.is_some() && studio.legends.face.is_none());
    assert!(!folder.path().join("fonts/Jost[wght].ttf").exists());
    let by = studio.key(at).1.rect.y0 - start.y0;
    assert_eq!(by, -1.0, "what was dragged is not lost");
}

/// Artwork stays where somebody left it, whatever they look at next.
#[test]
fn artwork_that_is_dragged_is_let_go() {
    let (folder, mut studio) = at_legends(&DARK);
    drop_file(
        &mut studio,
        write(folder.path(), "elsewhere/wave.svg", &wave()),
    );
    let at = named(&studio, "F1").in_file(&studio.keyset);
    say(&mut studio, Message::PutOn(vec![at]));
    let offset = |studio: &Studio| {
        let kit = studio.project.now().kits["base"].clone();
        let key = named(studio, "F1").in_file(&studio.keyset).key;
        kit.keys[key].art.as_ref().unwrap().offset
    };
    let grip = studio.grip;
    let drag = |grip, x| App::InLegends(Message::Drag(grip, Vec2::new(x, 0.0)));
    studio.change(drag(grip, 0.5));
    say(
        &mut studio,
        Message::ChooseArt(Chosen::Novelty("fusio/pour".to_owned())),
    );
    assert!(!studio.project.history().is_live());
    studio.change(drag(grip, 1.0));
    say(
        &mut studio,
        Message::ChooseArt(Chosen::Novelty("wave".to_owned())),
    );
    assert_eq!(offset(&studio), [0.5, 0.0]);
    studio.change(drag(studio.grip, 0.5));
    say(&mut studio, Message::Drop);
    assert_eq!(offset(&studio), [1.0, 0.0]);
}

#[test]
fn without_a_kit_there_are_no_rules_to_set() {
    let folder = copy();
    let file = folder.path().join("keyset.json");
    let mut keyset: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    keyset["kits"] = serde_json::json!([]);
    keyset["placements"] = serde_json::json!({});
    keyset["cameras"] = serde_json::json!({});
    fs::write(&file, keyset.to_string()).unwrap();
    let mut studio = opened_in(folder.path(), &DARK);
    studio.change(App::Go(Tab::Legends));
    settle(&mut studio);
    let words = "The keyset has no kit yet. Add one in Kits & Colours, and say here how it prints.";
    assert!(crate::testing::window(&studio).find(words).is_ok());
    assert!(crate::testing::window(&studio).find("?").is_err());
    // A list from before the kits were gone.
    say(&mut studio, Message::ChooseKit(3));
    assert_eq!(studio.kit, 0);
}

#[test]
fn a_legend_that_is_named_and_then_deleted_is_the_same_one() {
    let (_folder, mut studio) = at_legends(&DARK);
    say(&mut studio, Message::AddLegend);
    let id = studio.own_legend().unwrap().0.to_owned();
    let count = |studio: &Studio| studio.own_file().unwrap().legends.len();
    let before = count(&studio);
    typed(&mut studio, Own::LegendName, &["Anchor"]);
    studio.change(App::Edit(Edit::DeleteLegend(id)));
    assert_eq!((count(&studio), &studio.refused), (before - 1, &None));
}

#[test]
fn custom_legend_canvas_drag_searchable_picker_and_novelty_center_work() {
    let (folder, mut studio) = at_legends(&DARK);
    say(&mut studio, Message::AddLegend);
    assert_eq!(studio.legends.screen, Screen::Custom);
    let id = studio.own_legend().unwrap().0.to_owned();

    // Dragging on the Custom Legend Canvas snaps to 0.25mm in 1 Undo step.
    studio.change(App::InLegends(Message::Drag(
        studio.grip,
        Vec2::new(0.6, -0.4),
    )));
    say(&mut studio, Message::Drop);
    let item = items(studio.own_legend().unwrap().1)[0].clone();
    assert_eq!((item.dx, item.dy), (0.5, -0.5));
    studio.change(App::Undo);
    settle(&mut studio);
    let item = items(studio.own_legend().unwrap().1)[0].clone();
    assert_eq!((item.dx, item.dy), (0.0, 0.0));

    // Searchable key picker ranks single-letter legends first and supports tokenized queries.
    say(&mut studio, Message::SearchKey("E".to_owned()));
    assert!(
        crate::testing::window(&studio)
            .find("E · base · R2 1u")
            .is_ok(),
        "typing E ranks the E key at the top ahead of 'base' kit matches"
    );
    say(&mut studio, Message::SearchKey("E R2".to_owned()));
    assert!(
        crate::testing::window(&studio)
            .find("E · base · R2 1u")
            .is_ok(),
        "whitespace-tokenized queries match legend + row across separators"
    );

    // Searchable key picker finds and applies the custom legend in 1 Undo step.
    let enter = named(&studio, "Enter");
    say(&mut studio, Message::SearchKey("Enter".to_owned()));
    assert!(
        crate::testing::window(&studio)
            .find("Enter · base · R3 2.25u")
            .is_ok()
    );
    click(&mut studio, "Enter · base · R3 2.25u");
    settle(&mut studio);
    assert_eq!(studio.legends.key_search, "");
    assert_eq!(studio.key(enter).1.legend, id);

    // Novelty Studio: searchable key picker + Center toolbar action resets to Middle [0, 0].
    drop_file(&mut studio, write(folder.path(), "from/wave.svg", &wave()));
    say(&mut studio, Message::SearchKey("Esc".to_owned()));
    click(&mut studio, "Esc · base · R1 1u");
    settle(&mut studio);
    let esc = named(&studio, "Esc");
    let edit = studio.anchor_edit(Anchor::TopLeft);
    studio.change(App::Edit(edit));
    typed(&mut studio, Own::ArtX, &["1.5"]);
    assert_eq!(
        studio.entry(esc).unwrap().art.as_ref().unwrap().offset[0],
        1.5
    );
    click(&mut studio, "Center");
    settle(&mut studio);
    let centered = studio.entry(esc).unwrap().art.as_ref().unwrap();
    assert_eq!((centered.at, centered.offset), (Anchor::Middle, [0.0, 0.0]));
}
