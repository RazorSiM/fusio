//! Novelties and icons of a project: what is told of them, and bringing more in.

use std::fs;
use std::path::{Path, PathBuf};

use fusio_core::kit::keyset::Keyset;
use fusio_core::schema::{Art, Glyph, LegendContent};
use fusio_core::surface::InkChannel;
use fusio_core::surface::novelties::{Novelty, template};
use fusio_studio::artwork::{Artwork, Kind, State, add_glyph, add_svg, copy_in, kind_of};
use fusio_studio::disk;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::edit::{Edit, KeyChange, KeyRef};
use fusio_studio::specimen;
use fusio_studio::typography::new_legend;
use tempfile::TempDir;

const HEAD: &str =
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="8mm" viewBox="0 0 10 8">"#;

/// A novelty in two inks, 4 mm wide.
fn wave() -> String {
    format!(
        r##"{HEAD}<g id="legend" data-colour="Ember"><path d="M3 2h4v2h-4z"/></g><g id="sub" fill="#112233"><path d="M3 5h4v1h-4z"/></g></svg>"##
    )
}

fn anchor() -> String {
    format!(r#"{HEAD}<path d="M1 1h5v6h-5z"/></svg>"#)
}

struct Open {
    folder: TempDir,
    /// Where files are from.
    elsewhere: TempDir,
    draft: ProjectDraft,
}

impl Open {
    fn new() -> Self {
        let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
        Self {
            folder: tempfile::tempdir().unwrap(),
            elsewhere: tempfile::tempdir().unwrap(),
            draft: disk::read(&demo).draft,
        }
    }

    fn path(&self) -> &Path {
        self.folder.path()
    }

    /// Write a file of the project.
    fn write(&self, file: &str, text: &str) {
        let path = self.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A file from elsewhere.
    fn from(&self, file: &str, text: &str) -> PathBuf {
        let path = self.elsewhere.path().join(file);
        fs::write(&path, text).unwrap();
        path
    }

    fn keyset(&self) -> (Keyset, Vec<fusio_core::Diagnostic>) {
        let loaded = Keyset::load_draft(self.path(), &self.draft.memory().unwrap());
        (loaded.keyset.unwrap(), loaded.diagnostics)
    }

    fn look(&self) -> Artwork {
        let (keyset, errors) = self.keyset();
        Artwork::of(&keyset, &self.draft, &errors)
    }

    fn wear(&mut self, key: usize, art: Art) {
        let keys = vec![KeyRef {
            kit: "base".to_owned(),
            key,
        }];
        let change = KeyChange {
            art: Some(Some(art)),
            ..KeyChange::default()
        };
        Edit::ChangeKeys { keys, change }
            .apply(&mut self.draft)
            .unwrap();
    }
}

#[test]
fn novelties_say_where_they_are_worn_and_whether_they_fit() {
    let mut open = Open::new();
    let none = open.look();
    assert_eq!(
        (none.own.len(), none.icons.len(), none.fusio.len()),
        (0, 0, 1)
    );
    assert_eq!(none.fusio[0].file(), None);
    assert!(!none.fusio[0].worn.is_empty() && none.fusio[0].state == State::Fits);

    open.write("novelties/wave.svg", &wave());
    let look = open.look();
    let card = look.novelty("wave").unwrap();
    assert_eq!(
        (card.size, card.worn.len(), &card.state),
        (Some([10.0, 8.0]), 0, &State::Fits)
    );
    assert_eq!(card.inks, [InkChannel::Legend, InkChannel::Sub]);
    assert_eq!(card.file().as_deref(), Some("novelties/wave.svg"));

    open.wear(0, Art::from("wave".to_owned()));
    let out = Art {
        offset: [6.0, 0.0],
        ..Art::from("wave".to_owned())
    };
    open.wear(1, out);
    let look = open.look();
    let card = look.novelty("wave").unwrap();
    assert_eq!(card.worn.len(), 2);
    let State::Overflows(by) = card.state else {
        panic!("{card:?}")
    };
    assert!((by - 2.3).abs() < 0.2, "{by}");
}

#[test]
fn what_is_wrong_with_a_novelty_is_told() {
    let mut open = Open::new();
    let layer = |inside: &str| format!(r#"{HEAD}<g id="legend">{inside}</g></svg>"#);
    let fade = r#"<defs><linearGradient id="a"><stop offset="0"/><stop offset="1" stop-color="red"/></linearGradient></defs><path fill="url(#a)" d="M1 1h5v6z"/>"#;
    open.write("novelties/text.svg", &layer("<text>hi</text>"));
    open.write("novelties/fade.svg", &layer(fade));
    open.write("novelties/bad.svg", "<svg");
    let cap = "cherry R1 1u".parse().unwrap();
    open.write("novelties/empty.svg", &template(&cap));
    open.wear(0, Art::from("gone".to_owned()));
    let look = open.look();
    let codes = |name: &str| match &look.novelty(name).unwrap().state {
        State::Broken(problems) => problems
            .iter()
            .map(|p| p.code.to_string())
            .collect::<Vec<_>>(),
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(codes("text"), ["novelty-has-text"]);
    assert_eq!(codes("bad"), ["bad-svg"]);
    assert_eq!(codes("gone"), ["missing-file"]);
    assert_eq!(codes("fade"), ["unsupported-svg"]);
    assert_eq!(
        look.novelty("empty").unwrap().state,
        State::Empty,
        "a new template"
    );
}

#[test]
fn icons_say_which_legends_print_them() {
    let mut open = Open::new();
    open.write("icons/anchor.svg", &anchor());
    open.write("icons/zero.svg", &anchor());
    open.write("icons/bad.svg", &format!("{HEAD}<text>a</text></svg>"));
    let legend = new_legend(LegendContent::Icon("anchor".to_owned()));
    let id = "Port".to_owned();
    Edit::SetLegend { id, legend }
        .apply(&mut open.draft)
        .unwrap();
    let glyph = Glyph::File("icons/zero.svg".to_owned());
    let name = "0".to_owned();
    Edit::SetGlyph { name, glyph }
        .apply(&mut open.draft)
        .unwrap();
    let look = open.look();
    let card = look.icon("anchor").unwrap();
    assert_eq!(
        (&card.legends[..], &card.glyph),
        (&["Port".to_owned()][..], &None)
    );
    let [width, height] = card.size.unwrap();
    assert!((width - 5.0).abs() < 1e-6 && (height - 6.0).abs() < 1e-6);
    assert_eq!(look.icon("zero").unwrap().glyph.as_deref(), Some("0"));
    assert_eq!(look.icon("zero").unwrap().problem, None);
    assert_eq!(
        look.icon("bad").unwrap().problem.as_ref().unwrap().code,
        "icon-has-text"
    );
}

#[test]
fn nothing_is_written_over_another_file() {
    let open = Open::new();
    let first = open.from("wave.svg", &wave());
    let add = |file: &Path| copy_in(open.path(), "novelties", file, &[]).unwrap();
    let copy = |file: &Path| add(file).what;
    let new = open.from("new.svg", &wave().replace("Ember", "Damson"));
    assert_eq!(add(&new).made.as_deref(), Some("novelties/new.svg"));
    assert_eq!(add(&new).made, None, "it is there already");
    assert_eq!(copy(&first), "novelties/wave.svg");
    assert_eq!(
        copy(&first),
        "novelties/wave.svg",
        "the same file twice is one"
    );
    let other = open.from("Wave.SVG", &anchor());
    assert_eq!(copy(&other), "novelties/Wave-2.svg");
    let third = open.from("wave.svg", &wave().replace("Ember", "Ink"));
    assert_eq!(copy(&third), "novelties/wave-3.svg");
    assert_eq!(
        fs::read_to_string(open.path().join("novelties/wave.svg")).unwrap(),
        wave()
    );
    // One that is there is used as it is.
    let own = open.path().join("novelties/wave-3.svg");
    assert_eq!(copy(&own), "novelties/wave-3.svg");
    // What some system cannot have in a name goes.
    let odd = open.from(" what: a \"wave\"?.svg", &anchor().replace("M1", "M2"));
    assert_eq!(copy(&odd), "novelties/what- a -wave.svg");
    let nothing = open.from("---.svg", &anchor().replace("M1", "M0"));
    assert_eq!(copy(&nothing), "novelties/drawing.svg");
    let bare = open.from("myfont", "no extension");
    assert_eq!(copy(&bare), "novelties/myfont", "and no dot at the end");
}

/// A file may be in the folder already, under a name that means something else or nothing at all.
#[test]
fn an_icon_that_nothing_could_name_gets_another_name() {
    let open = Open::new();
    let icons = open.path().join("icons");
    fs::create_dir_all(&icons).unwrap();
    for (file, name) in [("enter.svg", "enter-2"), ("my anchor.svg", "my-anchor")] {
        let own = icons.join(file);
        fs::write(&own, anchor()).unwrap();
        let add = |file: &Path| add_svg(open.path(), file, Kind::Icon, &[]).unwrap();
        assert_eq!(add(&own), name);
        assert_eq!(add(&own), name, "and only once");
        let elsewhere = open.from(file, &anchor());
        assert_eq!(add(&elsewhere), name);
        for file in [own, icons.join(format!("{name}.svg"))] {
            fs::remove_file(file).unwrap();
        }
    }
}

#[test]
fn an_svg_is_a_novelty_or_an_icon_by_its_layers() {
    let open = Open::new();
    let palette = &open.draft.keyset.as_ref().unwrap().palette;
    let kind = |file: &Path| kind_of(file, palette).unwrap();
    let (wave, plain) = (
        open.from("wave.svg", &wave()),
        open.from("enter.svg", &anchor()),
    );
    assert_eq!((kind(&wave), kind(&plain)), (Kind::Novelty, Kind::Icon));
    let bad = open.from("bad.svg", "<html/>");
    let why = kind_of(&bad, palette).unwrap_err().to_string();
    assert!(
        why.starts_with("bad.svg cannot be used: not a readable SVG"),
        "{why}"
    );
    // One with a layer that is wrong is still a novelty, to be repaired there.
    let text = format!(r#"{HEAD}<g id="sub"><text>a</text></g></svg>"#);
    assert_eq!(kind(&open.from("text.svg", &text)), Kind::Novelty);

    assert_eq!(
        add_svg(open.path(), &wave, Kind::Novelty, &[]).unwrap(),
        "wave"
    );
    // `enter` is a built-in icon, and `dot` one that the keyset has.
    assert_eq!(
        add_svg(open.path(), &plain, Kind::Icon, &[]).unwrap(),
        "enter-2"
    );
    let dot = open.from("dot.svg", &anchor().replace("h5", "h4"));
    assert_eq!(
        add_svg(open.path(), &dot, Kind::Icon, &["dot"]).unwrap(),
        "dot-2"
    );
    let spaced = open.from("My anchor (1).svg", &anchor().replace("h5", "h3"));
    assert_eq!(
        add_svg(open.path(), &spaced, Kind::Icon, &[]).unwrap(),
        "My-anchor--1"
    );
    assert_eq!(open.keyset().1, []);
}

#[test]
fn a_glyph_needs_a_cell() {
    let open = Open::new();
    let good = open.from("zero.svg", &anchor());
    assert_eq!(
        add_glyph(open.path(), &good).unwrap().what,
        Glyph::File("icons/zero.svg".to_owned())
    );
    let bare = open.from("bare.svg", &anchor().replace(r#"viewBox="0 0 10 8""#, ""));
    let why = add_glyph(open.path(), &bare).unwrap_err().to_string();
    assert!(why.contains("no viewBox"), "{why}");
    assert!(
        !open.path().join("icons/bare.svg").exists(),
        "it is not copied"
    );
}

#[test]
fn a_novelty_that_nobody_wears_shows_on_a_cap() {
    let open = Open::new();
    open.write("novelties/wave.svg", &wave());
    let (keyset, _) = open.keyset();
    let novelty = Novelty::load("wave", open.path(), &keyset.palette).unwrap();
    let key = specimen::wearing(&keyset, 0, novelty).unwrap();
    assert_eq!(key.cap.to_string(), "cherry R1 1u");
    assert_eq!(key.inks().legend.colour.name.as_deref(), Some("Ember"));
    assert_eq!(key.inks().sub.colour.hex.to_string(), "#112233");
    let shown = specimen::alone(&keyset, &key);
    let subject = [fusio_core::preview::render2d::Subject::Sheet];
    let drawn = fusio_core::preview::render2d::draw_rgba(&shown, &subject, 4.0).unwrap();
    assert!(
        (drawn[0].size_mm[0] - 1.64 * 19.05).abs() < 0.2,
        "{:?}",
        drawn[0].size_mm
    );
}
