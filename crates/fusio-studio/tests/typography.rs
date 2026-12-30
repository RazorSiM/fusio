//! Faces, scripts, forms of modifiers, and legends of a keyset's own.

use std::fs;
use std::path::{Path, PathBuf};

use fusio_core::kit::keyset::{KEYSET_FILE, Keyset};
use fusio_core::profile::ProfileId;
use fusio_core::schema::{FontFace, LegendContent, LegendEntry, LegendOptions};
use fusio_core::surface::fonts::BundledFont;
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_studio::disk;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::edit::{Edit, KeyChange, KeyRef};
use fusio_studio::specimen::{self, Atlas, Specimen};
use fusio_studio::typography::{
    From, Use, add_font, can_be_glyph, faces, free_face, items, keys_with, make_default, new_item,
    new_legend, rules, scooped, take_out, takes_form, turn_script, with_base, with_rule,
    with_script, without_rule,
};
use tempfile::TempDir;

fn demo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo")
}

/// A font of Fusio's own, as somebody has it.
fn font(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/fonts")
        .join(file)
}

const JOST: &str = "Jost/Jost[wght].ttf";
const KOREAN: &str = "NotoSansKR/NotoSansKR[wght].ttf";

/// A copy of the demo to change.
struct Open {
    folder: TempDir,
    draft: ProjectDraft,
}

impl Open {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self {
            folder,
            draft: disk::read(&demo()).draft,
        }
    }

    fn make(&mut self, edit: &Edit) {
        edit.apply(&mut self.draft).unwrap();
    }

    fn keyset(&self) -> (Keyset, Vec<fusio_core::Diagnostic>) {
        let loaded = Keyset::load_draft(self.folder.path(), &self.draft.memory().unwrap());
        (loaded.keyset.unwrap(), loaded.diagnostics)
    }

    fn uses(&self) -> Vec<(String, Vec<Use>)> {
        let (keyset, errors) = self.keyset();
        let cards = faces(self.draft.keyset.as_ref().unwrap(), &keyset, &errors);
        let used = cards.into_iter().filter(|card| !card.uses.is_empty());
        used.map(|card| (card.name, card.uses)).collect()
    }

    fn add_font(&mut self, file: &str) {
        let own = self.draft.keyset.clone().unwrap();
        let (name, face) = add_font(self.folder.path(), &font(file)).unwrap().what;
        let name = free_face(&own, &name);
        self.make(&Edit::SetFace { name, face });
    }

    fn scripts(&self, kit: usize) -> Specimen {
        let own = &self.draft.keyset.as_ref().unwrap().legends;
        specimen::scripts(&self.keyset().0, own, kit)
    }

    fn forms(&self, kit: usize) -> Specimen {
        let own = &self.draft.keyset.as_ref().unwrap().legends;
        specimen::forms(&self.keyset().0, own, kit)
    }

    fn set_options(&mut self, id: &str, options: LegendOptions) {
        let id = id.to_owned();
        self.make(&Edit::SetKitLegends { id, options });
    }
}

fn name(font: BundledFont) -> String {
    font.as_str().to_owned()
}

#[test]
fn every_face_says_what_it_is_for() {
    let mut open = Open::new();
    let scripts = |scripts: &[Script]| scripts.iter().copied().map(Use::Script).collect::<Vec<_>>();
    let latin = [Script::Cyrillic, Script::Greek, Script::GreekFull];
    let of_latin = [vec![Use::Legends], scripts(&latin)].concat();
    assert_eq!(
        open.uses(),
        [
            (name(BundledFont::FusioSans), of_latin.clone()),
            (name(BundledFont::NotoSansJp), scripts(&[Script::Hiragana])),
            (name(BundledFont::NotoSansKr), scripts(&[Script::Hangul])),
            (
                name(BundledFont::RoundedMplus),
                scripts(&[Script::Katakana])
            ),
            (name(BundledFont::Jost), vec![Use::SheetLabels]),
        ]
    );

    open.add_font(JOST);
    let own = open.draft.keyset.clone().unwrap();
    // It has the name that the font has, which is taken by Fusio's own.
    assert_eq!(own.fonts.faces.names().collect::<Vec<_>>(), ["Jost 2"]);
    assert_eq!(
        own.fonts.faces.get("Jost 2").unwrap().file,
        "fonts/Jost[wght].ttf"
    );
    open.make(&make_default(&own, "Jost 2"));
    let own = open.draft.keyset.clone().unwrap();
    open.make(&turn_script(&own, Script::Greek, "Fusio Sans"));
    let own = open.draft.keyset.clone().unwrap();
    open.make(&turn_script(&own, Script::Katakana, "Noto Sans JP"));
    let uses = open.uses();
    let of = |face: &str| {
        uses.iter()
            .find(|(name, _)| name == face)
            .map(|(_, uses)| uses.clone())
    };
    let own = [
        vec![Use::Legends],
        scripts(&[Script::Cyrillic, Script::GreekFull]),
    ]
    .concat();
    assert_eq!(of("Jost 2"), Some(own));
    assert_eq!(of("Fusio Sans"), Some(scripts(&[Script::Greek])));
    assert_eq!(
        of("Noto Sans JP"),
        Some(scripts(&[Script::Hiragana, Script::Katakana]))
    );
    assert_eq!(of("Rounded Mplus 1c"), None);
    assert_eq!(open.keyset().1, []);

    // Back to the usual ones, which the file does not say.
    for (script, face) in [
        (Script::Katakana, "Noto Sans JP"),
        (Script::Greek, "Fusio Sans"),
    ] {
        let own = open.draft.keyset.clone().unwrap();
        open.make(&turn_script(&own, script, face));
    }
    let own = open.draft.keyset.clone().unwrap();
    open.make(&make_default(&own, "Fusio Sans"));
    let own = open.draft.keyset.clone().unwrap();
    assert_eq!((&own.fonts.default, own.fonts.scripts.len()), (&None, 0));
    assert_eq!(
        turn_script(&own, Script::Hangul, "Noto Sans KR"),
        make_default(&own, "Fusio Sans")
    );
}

#[test]
fn a_font_of_the_project_is_copied_once_and_taken_out_wherever_it_is_used() {
    let mut open = Open::new();
    open.add_font(KOREAN);
    let own = open.draft.keyset.clone().unwrap();
    open.make(&turn_script(&own, Script::Hangul, "Noto Sans KR 2"));
    let (keyset, errors) = open.keyset();
    let cards = faces(open.draft.keyset.as_ref().unwrap(), &keyset, &errors);
    assert_eq!(cards[0].name, "Noto Sans KR 2");
    let From::Project {
        weights, problem, ..
    } = &cards[0].from
    else {
        panic!("{cards:?}");
    };
    assert_eq!((weights, problem), (&Some([100, 900]), &None));

    let own = open.draft.keyset.clone().unwrap();
    open.make(&take_out(&own, "Noto Sans KR 2"));
    assert_eq!(open.draft.keyset.as_ref().unwrap().fonts, demo_file().fonts);

    // Legends of the keyset's own may name it, all of one or a part.
    open.add_font(KOREAN);
    let legends = r#"{
        "Whole": {"items": [{"text": "a"}], "family": "Noto Sans KR 2"},
        "Part": {"items": [{"text": "a", "family": "Noto Sans KR 2"}, {"text": "b", "family": "Jost"}]},
        "More": {"base": "Esc", "add": [{"text": "a", "family": "Noto Sans KR 2"}]}
    }"#;
    let legends: fusio_core::schema::NameMap<LegendEntry> = serde_json::from_str(legends).unwrap();
    for (id, legend) in legends {
        open.make(&Edit::SetLegend { id, legend });
    }
    let own = open.draft.keyset.clone().unwrap();
    open.make(&take_out(&own, "Noto Sans KR 2"));
    let own = open.draft.keyset.clone().unwrap();
    assert!(!own.fonts.faces.contains("Noto Sans KR 2"));
    let families = own.legends.iter().flat_map(|(_, legend)| items(legend));
    let families: Vec<_> = families.map(|item| item.family.as_deref()).collect();
    assert_eq!(families, [None, None, Some("Jost"), None]);
    // The file stays, and the same one is not copied again.
    open.add_font(KOREAN);
    let files = fs::read_dir(open.folder.path().join("fonts")).unwrap();
    assert_eq!(files.count(), 1);

    // One that says no name, in a file that says none either.
    let mut nameless = fs::read(font(JOST)).unwrap();
    let tag = nameless.windows(4).position(|tag| tag == b"name").unwrap();
    nameless[tag..tag + 4].copy_from_slice(b"namd");
    let blank = open.folder.path().join(" .ttf");
    fs::write(&blank, nameless).unwrap();
    let added = add_font(open.folder.path(), &blank).unwrap();
    assert_eq!(added.what.0, "Font");
    assert_eq!(added.made.as_deref(), Some("fonts/drawing.ttf"));

    // One that is broken, and one that is gone.
    let broken = open.folder.path().join("broken.ttf");
    fs::write(&broken, "no font").unwrap();
    let why = add_font(open.folder.path(), &broken).unwrap_err();
    assert!(
        why.to_string()
            .starts_with("broken.ttf cannot be used: not a readable"),
        "{why}"
    );
    let why = add_font(open.folder.path(), Path::new("/no/such.ttf")).unwrap_err();
    assert!(
        why.to_string().starts_with("such.ttf cannot be read"),
        "{why}"
    );
    let face = FontFace {
        file: "fonts/none.ttf".to_owned(),
        weight: None,
    };
    open.make(&Edit::SetFace {
        name: "Gone".to_owned(),
        face,
    });
    let (keyset, errors) = open.keyset();
    let cards = faces(open.draft.keyset.as_ref().unwrap(), &keyset, &errors);
    let gone = cards.iter().find(|card| card.name == "Gone").unwrap();
    let From::Project { problem, .. } = &gone.from else {
        panic!()
    };
    assert!(
        problem
            .as_ref()
            .is_some_and(|why| why.contains("there is no file")),
        "{problem:?}"
    );
}

fn demo_file() -> std::sync::Arc<fusio_core::schema::KeysetFile> {
    disk::read(&demo()).draft.keyset.unwrap()
}

#[test]
fn a_face_that_a_legend_names_is_in_use() {
    let mut open = Open::new();
    open.add_font(JOST);
    let mut legend = new_legend(LegendContent::Text("Hi".to_owned()));
    let LegendEntry::Items { family, .. } = &mut legend else {
        panic!()
    };
    *family = Some("Jost 2".to_owned());
    let id = "Greeting".to_owned();
    open.make(&Edit::SetLegend {
        id: id.clone(),
        legend: legend.clone(),
    });
    let mut draft = open.draft.clone();
    let why = Edit::DeleteFace("Jost 2".to_owned())
        .apply(&mut draft)
        .unwrap_err();
    assert_eq!(
        why.to_string(),
        "the face 'Jost 2' is in use by the legend 'Greeting'"
    );
    let LegendEntry::Items { family, items, .. } = &mut legend else {
        panic!()
    };
    items[0].family = family.take();
    open.make(&Edit::SetLegend { id, legend });
    assert!(
        Edit::DeleteFace("Jost 2".to_owned())
            .apply(&mut open.draft)
            .is_err()
    );
}

#[test]
fn what_only_goes_with_a_script_goes_with_it() {
    let all = LegendOptions {
        script: Some(Script::Hiragana),
        script_only: true,
        small_kana: true,
        mods: ModifierForm::Icon,
        ..LegendOptions::default()
    };
    let katakana = with_script(&all, Some(Script::Katakana));
    assert!(katakana.small_kana && katakana.script_only);
    let greek = with_script(&all, Some(Script::Greek));
    assert!(!greek.small_kana && greek.script_only);
    let none = with_script(&all, None);
    assert_eq!(
        (none.script_only, none.small_kana, none.mods),
        (false, false, ModifierForm::Icon)
    );
}

#[test]
fn rules_are_of_the_kit_or_of_keys() {
    let mut open = Open::new();
    let kit = |open: &Open| open.draft.kits["base"].clone();
    assert_eq!(rules("base", &kit(&open)), []);
    let free = without_rule(&kit(&open));
    assert_eq!(free[..3], ["Backspace", "Tab", "Caps Lock"], "{free:?}");

    let options = with_rule(&kit(&open).legends, "Shift", Some(ModifierForm::Icon));
    let options = with_rule(&options, "Enter", Some(ModifierForm::Icon));
    let options = with_rule(&options, "Enter", Some(ModifierForm::Both));
    assert_eq!(
        (&options.icons[..], &options.both[..]),
        (&["Shift".to_owned()][..], &["Enter".to_owned()][..])
    );
    open.set_options("base", options.clone());
    assert!(!without_rule(&kit(&open)).contains(&"Shift".to_owned()));
    let shifts = keys_with("Shift", &open.draft);
    let of_base: Vec<KeyRef> = shifts.into_iter().filter(|at| at.kit == "base").collect();
    assert_eq!(of_base.len(), 2);
    let change = KeyChange {
        form: Some(Some(ModifierForm::Text)),
        ..KeyChange::default()
    };
    open.make(&Edit::ChangeKeys {
        keys: of_base[1..].to_vec(),
        change,
    });
    let found = rules("base", &kit(&open));
    let found: Vec<_> = found
        .iter()
        .map(|rule| (&*rule.legend, rule.form, rule.keys.len()))
        .collect();
    assert_eq!(
        found,
        [
            ("Shift", ModifierForm::Icon, 0),
            ("Enter", ModifierForm::Both, 0),
            ("Shift", ModifierForm::Text, 1)
        ]
    );
    assert_eq!(open.keyset().1, []);
    let none = with_rule(
        &with_rule(&options, "Shift", None),
        "Enter",
        Some(ModifierForm::Text),
    );
    assert_eq!(none, LegendOptions::default());
}

#[test]
fn a_form_is_for_legends_with_an_icon() {
    let mut open = Open::new();
    let added = |base: &str| LegendEntry::Extended {
        base: base.to_owned(),
        add: vec![new_item(LegendContent::Text("L".to_owned()))],
    };
    for (id, legend) in [
        ("Left Ctrl", added("Ctrl")),
        ("Own Ctrl", added("Left Ctrl")),
        ("Wide Space", added("Space")),
        ("Win", new_legend(LegendContent::Text("W".to_owned()))),
    ] {
        open.make(&Edit::SetLegend {
            id: id.to_owned(),
            legend,
        });
    }
    let of = |legend: &str| {
        let mut key = open.draft.kits["base"].keys[0].clone();
        key.legend = legend.to_owned();
        key
    };
    let keyset = open.draft.keyset.as_ref().unwrap();
    for legend in ["Ctrl", "Shift", "Enter", "Left Ctrl", "Own Ctrl"] {
        assert!(takes_form(keyset, &of(legend)), "{legend}");
    }
    for legend in ["Space", "Fn", "Home", "A", "text:Hi", "Wide Space", "Win"] {
        assert!(!takes_form(keyset, &of(legend)), "{legend}");
    }
    let mut art = of("Ctrl");
    art.art = Some("fusio/pour".to_owned().into());
    assert!(!takes_form(keyset, &art), "a novelty has none");
}

const FORMS: [Option<ModifierForm>; 2] = [Some(ModifierForm::Icon), Some(ModifierForm::Both)];

/// A project with a legend of its own, and two keys that print another one in forms of their own.
fn with_forms_of_keys(own: Option<(&str, LegendEntry)>, printed: &str) -> (Open, Vec<KeyRef>) {
    let mut open = Open::new();
    if let Some((id, legend)) = own {
        let id = id.to_owned();
        open.make(&Edit::SetLegend { id, legend });
    }
    let keys = keys_with("Alt", &open.draft)[..2].to_vec();
    for (at, form) in keys.iter().zip(FORMS) {
        open.make(&Edit::ChangeKeys {
            keys: vec![at.clone()],
            change: KeyChange {
                legend: Some(printed.to_owned()),
                form: Some(form),
                ..KeyChange::default()
            },
        });
    }
    assert_eq!((open.forms_of(&keys), open.keyset().1), (FORMS, vec![]));
    (open, keys)
}

impl Open {
    fn forms_of(&self, keys: &[KeyRef]) -> [Option<ModifierForm>; 2] {
        [0, 1].map(|n| self.draft.kits[&keys[n].kit].keys[keys[n].key].form)
    }
}

#[test]
fn a_key_keeps_its_form_with_another_legend_that_has_an_icon() {
    for (legend, forms) in [
        ("Shift", FORMS),
        ("text:Enter", FORMS),
        ("Space", [None; 2]),
        ("S", [None; 2]),
        ("text:Hi", [None; 2]),
    ] {
        let (mut open, keys) = with_forms_of_keys(None, "Ctrl");
        open.make(&Edit::ChangeKeys {
            keys: keys.clone(),
            change: KeyChange {
                legend: Some(legend.to_owned()),
                ..KeyChange::default()
            },
        });
        assert_eq!(open.forms_of(&keys), forms, "{legend}");
        assert_eq!(open.keyset().1, [], "{legend}");
    }
}

#[test]
fn keys_lose_their_form_with_the_icon_of_their_legend() {
    let drawn = || new_legend(LegendContent::Text("L".to_owned()));
    let over = |base: &str| with_base(&drawn(), Some(base.to_owned()));
    let set = |legend| Edit::SetLegend {
        id: "Own".to_owned(),
        legend,
    };
    let rename = |id: &str, new: &str| Edit::RenameLegend {
        id: id.to_owned(),
        new: new.to_owned(),
    };
    let delete = Edit::DeleteLegend("Space".to_owned());
    // The keyset's own legend, the one that the keys print, and what happens.
    let cases = [
        (("Own", over("Ctrl")), "Own", set(over("Shift")), FORMS),
        (("Own", over("Ctrl")), "Own", set(over("Space")), [None; 2]),
        (("Own", over("Ctrl")), "Own", set(drawn()), [None; 2]),
        (("Own", over("Ctrl")), "Own", rename("Own", "New"), FORMS),
        (("Ctrl", over("Ctrl")), "Ctrl", rename("Ctrl", "New"), FORMS),
        // It takes the place of the standard one.
        (("Own", drawn()), "Ctrl", rename("Own", "Ctrl"), [None; 2]),
        // The standard one takes its place.
        (("Space", over("Ctrl")), "Space", delete, [None; 2]),
    ];
    for (own, printed, edit, forms) in cases {
        let (mut open, keys) = with_forms_of_keys(Some(own), printed);
        open.make(&edit);
        assert_eq!(open.forms_of(&keys), forms, "{edit:?}");
        assert_eq!(open.keyset().1, [], "{edit:?}");
    }
}

/// What is wrong in a file already is for whoever wrote it to mend.
#[test]
fn a_form_that_was_wrong_before_stays() {
    let mut open = Open::new();
    let at = keys_with("Space", &open.draft)[0].clone();
    open.make(&Edit::ChangeKeys {
        keys: vec![at.clone()],
        change: KeyChange {
            form: Some(FORMS[0]),
            ..KeyChange::default()
        },
    });
    let before = open.draft.kits.clone();
    open.make(&Edit::SetLegend {
        id: "Own".to_owned(),
        legend: new_legend(LegendContent::Text("L".to_owned())),
    });
    assert_eq!(open.draft.kits, before);
}

#[test]
fn glyphs_are_for_characters_and_built_in_icons() {
    for name in ["0", "か", "super", "caps-lock"] {
        assert!(can_be_glyph(name), "{name}");
    }
    for name in ["", " ", "\n", "00", "Super", "anchor"] {
        assert!(!can_be_glyph(name), "{name}");
    }
}

#[test]
fn a_legend_is_renamed_wherever_it_is_named() {
    let mut open = Open::new();
    let text = |text: &str| new_legend(LegendContent::Text(text.to_owned()));
    let set = |id: &str, legend| Edit::SetLegend {
        id: id.to_owned(),
        legend,
    };
    open.make(&set("Layer", text("FN")));
    open.make(&set(
        "Layer 2",
        with_base(&text("2"), Some("Layer".to_owned())),
    ));
    open.make(&set("Esc", with_base(&text("~"), Some("Esc".to_owned()))));
    let keys = keys_with("Fn", &open.draft);
    let legend = |legend: &str| KeyChange {
        legend: Some(legend.to_owned()),
        ..KeyChange::default()
    };
    open.make(&Edit::ChangeKeys {
        keys: keys[..1].to_vec(),
        change: legend("Layer"),
    });
    let one = vec![KeyRef {
        kit: "base".to_owned(),
        key: 1,
    }];
    open.make(&Edit::ChangeKeys {
        keys: one,
        change: legend("text:Layer"),
    });
    assert_eq!(keys_with("Layer", &open.draft).len(), 2);

    let refused =
        |edit: Edit, open: &Open| edit.apply(&mut open.draft.clone()).unwrap_err().to_string();
    let delete = || Edit::DeleteLegend("Layer".to_owned());
    assert_eq!(
        refused(delete(), &open),
        "the legend 'Layer' is in use by keys of the kit 'base'"
    );
    let rename = |id: &str, new: &str| Edit::RenameLegend {
        id: id.to_owned(),
        new: new.to_owned(),
    };
    assert!(refused(rename("Layer", "Esc"), &open).contains("already"));
    assert!(refused(rename("Layer", " "), &open).contains("empty"));
    // On a key that would be the text itself.
    assert!(refused(rename("Layer", "text:Layer"), &open).contains("only a text"));
    assert!(refused(set("text:Mine", text("M")), &open).contains("only a text"));

    open.make(&rename("Layer", "Momentary"));
    let own = open.draft.keyset.clone().unwrap();
    assert_eq!(
        own.legends.names().collect::<Vec<_>>(),
        ["Momentary", "Layer 2", "Esc"]
    );
    let Some(LegendEntry::Extended { base, .. }) = own.legends.get("Layer 2") else {
        panic!()
    };
    assert_eq!(base, "Momentary");
    let named = keys_with("Momentary", &open.draft);
    let entry = |at: &KeyRef| open.draft.kits[&at.kit].keys[at.key].legend.clone();
    let named: Vec<_> = named.iter().map(entry).collect();
    assert_eq!(named, ["Momentary", "Momentary"]);
    assert_eq!(open.keyset().1, []);

    // One that builds on the standard one of its own name still does, under another name.
    let keys = keys_with("Esc", &open.draft).len();
    open.make(&rename("Esc", "Escape"));
    let own = open.draft.keyset.clone().unwrap();
    let Some(LegendEntry::Extended { base, .. }) = own.legends.get("Escape") else {
        panic!()
    };
    assert_eq!(
        (&**base, keys_with("Escape", &open.draft).len()),
        ("Esc", keys)
    );
    // A standard legend takes the place of one that is deleted.
    let mut open = Open::new();
    open.make(&set("Esc", text("out")));
    open.make(&Edit::DeleteLegend("Esc".to_owned()));
    assert_eq!(open.keyset().1, []);
}

/// One that takes the name of a standard legend takes its place on keyboards as well.
#[test]
fn a_renamed_legend_keeps_the_kit_that_a_keyboard_takes_it_from() {
    let mut open = Open::new();
    open.make(&Edit::SetLegend {
        id: "Layer".to_owned(),
        legend: new_legend(LegendContent::Text("FN".to_owned())),
    });
    let keyset = open.draft.keyset.clone().unwrap();
    let mut placement = keyset.placements.get("hhkb").unwrap().clone();
    placement.swap = [("Fn", "base"), ("Layer", "extras")]
        .map(|(legend, kit)| (legend, kit.to_owned()))
        .into_iter()
        .collect();
    open.make(&Edit::SetPlacement {
        name: "hhkb".to_owned(),
        placement,
    });
    open.make(&Edit::RenameLegend {
        id: "Layer".to_owned(),
        new: "Fn".to_owned(),
    });
    let keyset = open.draft.keyset.clone().unwrap();
    let swap = &keyset.placements.get("hhkb").unwrap().swap;
    let swap: Vec<_> = swap.iter().map(|(id, kit)| (id, &**kit)).collect();
    assert_eq!(swap, [("Fn", "extras")]);
}

#[test]
fn scripts_are_beside_each_other_as_the_kit_prints_them() {
    let mut open = Open::new();
    let shown = open.scripts(0);
    assert_eq!((shown.keyset.kits.len(), shown.missing.len()), (6, 0));
    assert!(shown.keyset.kits.iter().all(|kit| kit.keys.len() == 7));
    // The colours are those of the kit that has a script.
    assert_eq!(shown.keyset.kits[0].keys[1].style.name, "kana");
    let items = |shown: &Specimen, kit: usize| shown.keyset.kits[kit].keys[3].form.items.len();
    assert_eq!((items(&shown, 0), items(&shown, 3)), (2, 2));
    let kana = open.draft.kits["kana"].legends.clone();
    open.set_options(
        "base",
        LegendOptions {
            small_kana: true,
            ..with_script(&kana, Some(Script::Hiragana))
        },
    );
    let small = open.scripts(0);
    assert_eq!(
        (items(&small, 0), items(&small, 3)),
        (3, 2),
        "only kana have small ones"
    );
    open.set_options(
        "base",
        LegendOptions {
            script_only: true,
            small_kana: false,
            ..with_script(&kana, Some(Script::Hangul))
        },
    );
    assert_eq!(items(&open.scripts(0), 0), 1);

    // A face that has no kana says which.
    open.add_font(JOST);
    let own = open.draft.keyset.clone().unwrap();
    open.make(&turn_script(&own, Script::Katakana, "Jost 2"));
    let shown = open.scripts(0);
    let [missing] = &shown.missing[..] else {
        panic!("{:?}", shown.missing)
    };
    assert_eq!(
        (missing.script, &*missing.face),
        (Some(Script::Katakana), "Jost 2")
    );
    assert_eq!(missing.characters, "タテイスカン");
    let blank = &shown.keyset.kits[1].keys[1];
    assert!(blank.form.items.is_empty(), "nothing is made up for it");
}

#[test]
fn forms_end_with_the_modifiers_of_the_kit() {
    for profile in ProfileId::ALL {
        let mut open = Open::new();
        open.make(&Edit::SetProfile {
            profile: *profile,
            bottom_row: None,
        });
        let count = |shown: &Specimen| {
            shown
                .keyset
                .kits
                .iter()
                .map(|kit| kit.keys.len())
                .collect::<Vec<_>>()
        };
        let shown = open.forms(0);
        assert_eq!(count(&shown)[..3], [7, 7, 7]);
        let own = shown.keyset.kits.last().unwrap();
        let of = |legend: &str| {
            let key = shown
                .keyset
                .kits
                .last()
                .unwrap()
                .keys
                .iter()
                .find(|key| key.legend == legend);
            key.unwrap().form.clone()
        };
        assert!(own.bounds().width() <= 12.25, "{:?}", own.bounds());
        let before = of("Shift");
        let options = with_rule(&LegendOptions::default(), "Shift", Some(ModifierForm::Icon));
        open.set_options("base", options);
        let after = open.forms(0);
        let after = after
            .keyset
            .kits
            .last()
            .unwrap()
            .keys
            .iter()
            .find(|key| key.legend == "Shift")
            .unwrap()
            .clone();
        assert_ne!(after.form, before, "{profile}");
        assert_eq!(shown.keyset.placements.len(), 0);
    }
    // A kit that has none has no row of its own.
    let mut open = Open::new();
    let numbers = open
        .draft
        .keyset
        .as_ref()
        .unwrap()
        .kits
        .iter()
        .position(|kit| kit.kit == "numpad")
        .unwrap();
    let keys = without_rule(&open.draft.kits["numpad"]);
    let own = open.forms(numbers).keyset.kits.len();
    assert_eq!(
        own == 3,
        keys.iter().all(|key| key == "Num Enter"),
        "{keys:?}"
    );
    // Nor does a keyset without styles say anything.
    let file = std::sync::Arc::make_mut(open.draft.keyset.as_mut().unwrap());
    file.styles = fusio_core::schema::NameMap::default();
    let loaded = Keyset::load_draft(open.folder.path(), &open.draft.memory().unwrap());
    if let Some(keyset) = loaded.keyset {
        let own = fusio_core::schema::NameMap::default();
        assert!(specimen::forms(&keyset, &own, 0).keyset.kits.len() <= 4);
        assert!(specimen::scripts(&keyset, &own, 99).keyset.kits.len() <= 6);
    }
}

#[test]
fn a_legend_that_no_key_has_shows_on_a_cap() {
    let mut open = Open::new();
    let legend = new_legend(LegendContent::Icon("anchor".to_owned()));
    open.make(&Edit::SetLegend {
        id: "Port".to_owned(),
        legend,
    });
    assert!(
        specimen::printing(&open.keyset().0, 0, "Port").is_none(),
        "there is no such icon"
    );
    let legend = new_legend(LegendContent::Icon("shift".to_owned()));
    open.make(&Edit::SetLegend {
        id: "Port".to_owned(),
        legend,
    });
    let (keyset, _) = open.keyset();
    let key = specimen::printing(&keyset, 0, "Port").unwrap();
    assert_eq!((key.form.items.len(), key.cap.width()), (1, 1.0));
    let shown = specimen::alone(&keyset, &key);
    assert_eq!(shown.keys().count(), 1);
    assert!(specimen::printing(&keyset, 0, "Harbour").is_none());
}

#[test]
fn homing_that_makes_room_for_a_script_is_told() {
    let mut open = Open::new();
    assert_eq!(scooped(&open.keyset().0, &open.draft), [Script::Hiragana]);
    open.set_options(
        "base",
        with_script(&LegendOptions::default(), Some(Script::Hangul)),
    );
    assert_eq!(
        scooped(&open.keyset().0, &open.draft),
        [Script::Hangul, Script::Hiragana]
    );
    // Not if somebody has chosen it.
    let keys: Vec<_> = ["F", "J"]
        .iter()
        .flat_map(|key| keys_with(key, &open.draft))
        .collect();
    let change = KeyChange {
        homing: Some(Some(fusio_core::schema::KeyHoming::Scoop)),
        ..KeyChange::default()
    };
    open.make(&Edit::ChangeKeys { keys, change });
    assert_eq!(scooped(&open.keyset().0, &open.draft), []);
}

#[test]
fn the_atlas_counts_different_legends_and_shows_where_they_are() {
    let keyset = Keyset::load(&demo()).unwrap();
    let atlas = Atlas::of(&keyset).unwrap();
    assert!(
        atlas.legends > 60 && atlas.legends < keyset.keys().count(),
        "{}",
        atlas.legends
    );
    let novelty = keyset.keys().find(|(_, key)| key.art.is_some()).unwrap();
    let at = KeyRef {
        kit: novelty.0.id.clone(),
        key: novelty.1.index,
    };
    let part = atlas.around(&at, [500, 260]).unwrap();
    assert_eq!(part.rgba.len(), 500 * 260 * 4);
    let has = |channel: usize| part.rgba.chunks(4).any(|pixel| pixel[channel] > 200);
    assert!(has(0) && has(1), "it has two inks");
    // Even where the atlas is smaller than that.
    let large = atlas.around(&at, [9000, 9000]).unwrap();
    assert_eq!(large.size_px, [9000, 9000]);
    let blank = KeyRef {
        kit: "none".to_owned(),
        key: 0,
    };
    assert_eq!(atlas.around(&blank, [10, 10]), None);
    assert_eq!(KEYSET_FILE, "keyset.json");
}
