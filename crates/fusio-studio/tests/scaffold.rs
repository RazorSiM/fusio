//! New projects are right from the start, whatever somebody chooses.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use fusio_core::kit::keyset::{Keyset, MemoryFiles};
use fusio_core::kit::templates::KitPreset;
use fusio_core::layout::ExampleBoard;
use fusio_core::manifest::check_keyboards;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_studio::palettes::PALETTES;
use fusio_studio::project::Project;
use fusio_studio::scaffold::{
    FirstKeyboard, Git, Order, Scaffold, Site, Start, look_at_site, new_name,
};

/// What `fusio validate` says about the files of a new project.
fn problems(start: &Start) -> Vec<String> {
    let files = start.files("Any name", true).unwrap();
    let files = files.into_iter().collect();
    let loaded = Keyset::load_draft(Path::new("/nowhere"), &MemoryFiles { files });
    let mut problems = loaded.diagnostics;
    if let Some(Err(more)) = loaded.keyset.as_ref().map(check_keyboards) {
        problems.extend(more);
    }
    assert!(loaded.keyset.is_some());
    problems.iter().map(ToString::to_string).collect()
}

/// Everything that can be chosen, but for the palettes: they take turns.
fn all_starts() -> Vec<Start> {
    let mut kits: Vec<Vec<KitPreset>> = KitPreset::ALL.iter().map(|kit| vec![*kit]).collect();
    kits.push(KitPreset::ALL.to_vec());
    let scripts = Script::ALL.iter().copied().map(Some);
    let scripts: Vec<Option<Script>> = [None].into_iter().chain(scripts).collect();
    let mut starts = Vec::new();
    for profile in [ProfileId::Cherry, ProfileId::Sa] {
        for bottom_row in Start::bottom_rows(profile) {
            for kits in &kits {
                for &script in &scripts {
                    for &modifiers in ModifierForm::ALL {
                        starts.push(Start {
                            profile,
                            bottom_row: Some(bottom_row),
                            kits: kits.iter().copied().collect(),
                            palette: &PALETTES[starts.len() % PALETTES.len()],
                            modifiers,
                            script,
                            keyboard: FirstKeyboard::Best,
                            ..Scaffold::Tkl.start()
                        });
                    }
                }
            }
        }
    }
    starts
}

fn check(starts: &[Start]) {
    let (next, found) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let threads = std::thread::available_parallelism().map_or(2, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(start) = starts.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let problems = problems(start);
                    if !problems.is_empty() {
                        found.lock().unwrap().push((start.clone(), problems));
                    }
                }
            });
        }
    });
    let found = found.into_inner().unwrap();
    assert!(
        found.is_empty(),
        "{} are wrong: {:?}",
        found.len(),
        found.first()
    );
}

#[test]
fn every_choice_makes_a_project_without_problems() {
    let starts = all_starts();
    assert_eq!(starts.len(), 5 * (KitPreset::ALL.len() + 1) * 7 * 3);
    check(&starts);
}

#[test]
fn every_palette_goes_with_everything() {
    let mut starts = Vec::new();
    for palette in &PALETTES {
        for profile in [ProfileId::Cherry, ProfileId::Sa] {
            for script in [None, Some(Script::Hiragana)] {
                starts.push(Start {
                    profile,
                    palette,
                    script,
                    ..Scaffold::Alice.start()
                });
            }
        }
    }
    check(&starts);
}

/// All of it together takes minutes: `cargo test -p fusio-studio -- --ignored`.
#[test]
#[ignore = "it is long, and the tests above cover it"]
fn every_combination_makes_a_project_without_problems() {
    let starts = all_starts().into_iter().flat_map(|start| {
        PALETTES.iter().map(move |palette| Start {
            palette,
            ..start.clone()
        })
    });
    check(&starts.collect::<Vec<_>>());
}

#[test]
fn the_first_keyboard_is_one_that_the_kits_cover() {
    use ExampleBoard as Board;
    let of = |kits: &[KitPreset], keyboard| {
        let start = Start {
            kits: kits.iter().copied().collect(),
            keyboard,
            ..Scaffold::Tkl.start()
        };
        let outlook = start.outlook("X").unwrap();
        assert_eq!(
            outlook.keyset.placements.len(),
            usize::from(outlook.keyboard.is_some())
        );
        (outlook.keyboards, outlook.keyboard)
    };
    let best = FirstKeyboard::Best;
    let base = [KitPreset::Base, KitPreset::Numpad];
    let (all, chosen) = of(&base, best);
    assert_eq!(chosen, Some(Board::FullAnsi), "it shows both kits: {all:?}");
    assert!(all.contains(&Board::TklAnsi) && all.contains(&Board::SixtyAnsi));
    let (_, chosen) = of(&base, FirstKeyboard::This(Board::SixtyAnsi));
    assert_eq!(chosen, Some(Board::SixtyAnsi));
    let (_, chosen) = of(&base, FirstKeyboard::This(Board::Alice));
    assert_eq!(chosen, Some(Board::FullAnsi), "these kits do not cover it");
    assert_eq!(of(&base, FirstKeyboard::None).1, None);
    // Numpad alone covers the standalone numpad board; ISO conversion alone covers no whole board.
    assert_eq!(
        of(&[KitPreset::Numpad], best),
        (vec![Board::Numpad], Some(Board::Numpad))
    );
    assert_eq!(of(&[KitPreset::Iso], best), (vec![], None));
    let (_, chosen) = of(&[KitPreset::Base, KitPreset::Ergo], best);
    assert_eq!(chosen, Some(Board::SplitThumb76));
}

#[test]
fn a_profile_has_its_own_rows_and_brings_its_usual_one() {
    use SculptRow::{R3, R4, R5};
    let rows = |profile| Start::bottom_rows(profile).collect::<Vec<_>>();
    assert_eq!(rows(ProfileId::Cherry), [R3, R4, R5]);
    assert_eq!(rows(ProfileId::Sa), [R3, R4]);
    let mut start = Scaffold::Alice.start();
    start.bottom_row = Some(R5);
    let caps = start.caps();
    start.set_profile(ProfileId::Sa);
    assert_eq!((start.bottom_row, start.rows().bottom), (None, R3));
    assert_eq!(start.keys_of(KitPreset::Spacebars), 18);
    assert_eq!(caps, start.caps());
    start.turn(KitPreset::Spacebars);
    assert!(!start.kits.contains(&KitPreset::Spacebars));
    start.turn(KitPreset::Spacebars);
    assert!(start.kits.contains(&KitPreset::Spacebars));
    start.kits.clear();
    let error = start.outlook("X").unwrap_err();
    assert!(error.to_string().contains("at least one kit"), "{error}");
}

fn order(name: &str, parent: &Path) -> Order {
    Order {
        name: name.to_owned(),
        parent: parent.to_owned(),
        start: Scaffold::Tkl.start(),
        has_git: false,
        has_schemas: true,
    }
}

#[test]
fn a_project_is_written_with_its_schemas_and_can_be_edited() {
    let parent = tempfile::tempdir().unwrap();
    // The folder for keysets does not have to be there.
    let keysets = parent.path().join("my/keysets");
    let made = order("  First / Pour  ", &keysets).make().unwrap();
    assert_eq!(made.folder, keysets.join("first-pour"));
    assert_eq!(made.without_git, None);
    let keyset = Keyset::load(&made.folder).unwrap();
    assert_eq!(keyset.name, "First / Pour");
    check_keyboards(&keyset).unwrap();
    let text = |file: &str| fs::read_to_string(made.folder.join(file)).unwrap();
    for (file, link) in [
        ("keyset.json", "schema/keyset.schema.json"),
        ("kits/base.json", "../schema/kit.schema.json"),
    ] {
        assert!(text(file).contains(&format!("\"$schema\": \"{link}\"")));
        let folder = made.folder.join(file);
        assert!(folder.parent().unwrap().join(link).is_file());
    }
    let project = Project::open(&made.folder);
    assert_eq!(project.unsaved(), Vec::<String>::new());
    assert_eq!(project.compile().unwrap().errors, []);
    assert!(!made.folder.join(".git").exists() && !made.folder.join(".gitignore").exists());

    let plain = Order {
        has_schemas: false,
        ..order("Plain", &keysets)
    };
    let plain = plain.make().unwrap().folder;
    assert!(!plain.join("schema").exists());
    assert!(
        !fs::read_to_string(plain.join("keyset.json"))
            .unwrap()
            .contains("$schema")
    );
}

#[test]
fn a_folder_that_is_there_stays_as_it_is() {
    let parent = tempfile::tempdir().unwrap();
    let taken = parent.path().join("harbour");
    fs::create_dir(&taken).unwrap();
    // An empty one can be used.
    let there = parent.path().to_str().unwrap();
    assert_eq!(look_at_site("Harbour", there).folder, Ok(taken.clone()));
    fs::write(taken.join("notes.txt"), "mine").unwrap();
    let site = look_at_site("Harbour", there);
    assert!(site.folder.unwrap_err().contains("is there already"));
    let error = order("Harbour", parent.path()).make().unwrap_err();
    assert!(error.to_string().contains("is there already"), "{error}");
    assert_eq!(fs::read_dir(&taken).unwrap().count(), 1);

    let why = |name: &str, parent: &str| look_at_site(name, parent).folder.unwrap_err();
    assert!(why("   ", there).contains("needs a name"));
    assert!(why("Harbour", "keysets").contains("whole path"));
    assert!(why("Harbour", "").contains("whole path"));
    let file = taken.join("notes.txt/below");
    assert!(why("Harbour", file.to_str().unwrap()).contains("is a file"));
}

#[test]
fn a_new_name_has_no_folder_yet() {
    let parent = tempfile::tempdir().unwrap();
    assert_eq!(new_name(parent.path()), "My keyset");
    order("My keyset", parent.path()).make().unwrap();
    assert_eq!(new_name(parent.path()), "My keyset 2");
}

#[test]
fn a_project_gets_a_repository_unless_it_is_in_one() {
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let there = parent.path().to_str().unwrap();
    assert_eq!(look_at_site("Harbour", there).git, Git::Ready);
    let made = Order {
        has_git: true,
        ..order("Harbour", parent.path())
    };
    let made = made.make().unwrap();
    assert_eq!(made.without_git, None);
    assert!(made.folder.join(".git").is_dir());
    let ignored = fs::read_to_string(made.folder.join(".gitignore")).unwrap();
    assert_eq!(ignored, "/build/\n/renders/\n");

    let inside = made.folder.to_str().unwrap();
    let Site { git, folder } = look_at_site("Another", inside);
    assert_eq!(git, Git::Inside(made.folder.clone()));
    assert!(folder.is_ok());
}

#[test]
fn a_repository_that_cannot_be_made_is_told_and_the_project_is_there() {
    let parent = tempfile::tempdir().unwrap();
    let folder = parent.path().join("harbour");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join(".git"), "nothing that git can read").unwrap();
    let made = Order {
        has_git: true,
        ..order("Harbour", parent.path())
    };
    let made = made.make().unwrap();
    assert_ne!(made.without_git.expect("it says why"), "");
    Keyset::load(&made.folder).unwrap();
}

#[test]
fn board_first_scaffolds_match_caps_and_produce_valid_projects() {
    use fusio_studio::scaffold::{KitGrouping, StartMode};
    for scaffold in Scaffold::ALL {
        for grouping in [KitGrouping::OneBaseKit, KitGrouping::BasePlusAddons] {
            let mut start = scaffold.board_first();
            start.grouping = grouping;
            assert_eq!(start.mode, StartMode::BoardFirst);
            let found = problems(&start);
            assert!(
                found.is_empty(),
                "{scaffold:?} {grouping:?} problems: {found:?}"
            );
            let outlook = start.outlook("Plan").unwrap();
            assert_eq!(
                start.caps(),
                outlook.keyset.keys().count(),
                "{scaffold:?} {grouping:?} Start::caps() must match BoardFirst key count"
            );
        }
        let cached = scaffold.board_first_caps();
        assert!(cached > 0, "{scaffold:?} board_first_caps must be non-zero");
        assert_eq!(
            cached,
            scaffold.board_first().caps(),
            "{scaffold:?} board_first_caps must match Start::caps()"
        );
    }
    assert!(
        Scaffold::Tkl
            .board_first()
            .boards
            .contains(&ExampleBoard::FullAnsi)
    );
    assert!(
        Scaffold::Alice
            .board_first()
            .boards
            .contains(&ExampleBoard::TklTsangan)
    );
    assert_eq!(
        Start::board_first().boards,
        [ExampleBoard::TklAnsi].into_iter().collect()
    );

    let mut extra = Start::board_first();
    extra.boards = [
        ExampleBoard::TklIso,
        ExampleBoard::TklTsangan,
        ExampleBoard::Compact1800,
    ]
    .into_iter()
    .collect();
    assert_eq!(problems(&extra), [] as [String; 0]);
    let outlook = extra.outlook("Expanded").unwrap();
    assert_eq!(extra.caps(), outlook.keyset.keys().count());
}
