//! What the tests of the window share: a project that is open, and a window without a screen.

use std::path::{Path, PathBuf};

use fusio_core::kit::keyset::Keyset;
use fusio_studio::spatial::{self, KeyAt};
use iced::advanced::renderer::Headless as _;
use iced::futures::executor::block_on;
use iced::{Settings, Size, window as windows};
use iced_test::Simulator;
use tempfile::TempDir;

use crate::app::{Message, Studio};
use crate::qmk::Qmk;
use crate::theme::{FONTS, SANS, Tokens};
use crate::typing::Field;

pub const WINDOW: Size = Size::new(1440.0, 900.0);

pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo")
}

pub fn demo() -> Keyset {
    Keyset::load(&folder()).unwrap()
}

pub fn window(studio: &Studio) -> Simulator<'_, Message> {
    let settings = Settings {
        fonts: FONTS.map(Into::into).to_vec(),
        default_font: SANS,
        ..Settings::default()
    };
    Simulator::with_size(settings, WINDOW, crate::views::project::view(studio))
}

/// What draws a canvas that is in no window.
pub fn renderer() -> iced::Renderer {
    let renderer = iced::Renderer::new(SANS, 13.into(), None);
    block_on(renderer).expect("one that needs no screen")
}

/// Let the window go on until there is nothing left to draw.
pub fn settle(studio: &mut Studio) {
    loop {
        let mut ui = window(studio);
        // Every event tells the canvases how large they are.
        ui.simulate([iced::Event::Window(windows::Event::Focused)]);
        for message in ui.into_messages().collect::<Vec<_>>() {
            studio.change(message);
        }
        let work = studio.take_work();
        let is_done = work.is_empty();
        for work in work {
            let mut news = Vec::new();
            work(&mut |message| news.push(message));
            for message in news {
                studio.change(message);
            }
        }
        match studio.next_job() {
            Some(job) => studio.change(Message::Drawn(job.run())),
            None if is_done => return,
            None => {}
        }
    }
}

/// A copy of the demo, as the window writes to what it has open.
pub fn copy() -> TempDir {
    let copy = tempfile::tempdir().unwrap();
    std::fs::create_dir(copy.path().join("kits")).unwrap();
    for file in demo()
        .kits
        .iter()
        .map(|kit| &*kit.file)
        .chain(["keyset.json"])
    {
        std::fs::copy(folder().join(file), copy.path().join(file)).unwrap();
    }
    copy
}

pub fn opened(tokens: &'static Tokens) -> Studio {
    opened_in(&folder(), tokens)
}

pub fn opened_in(folder: &Path, tokens: &'static Tokens) -> Studio {
    let mut studio = Studio::open(folder, tokens).unwrap();
    // What this computer has of QMK makes no difference to a test.
    studio.qmk = Qmk::Absent;
    // Pictures of tests have two pixels for one of the window.
    studio.change(Message::Scaled(2.0));
    settle(&mut studio);
    studio
}

/// A picture of the window, for whoever wants to look at it: `FUSIO_STUDIO_PICTURES` names a
/// folder without older ones.
pub fn picture(studio: &Studio, name: &str) {
    let Some(folder) = std::env::var_os("FUSIO_STUDIO_PICTURES") else {
        return;
    };
    let snapshot = window(studio).snapshot(&studio.tokens.theme()).unwrap();
    let file = PathBuf::from(folder).join(name);
    assert!(snapshot.matches_image(file).unwrap());
}

pub fn named(studio: &Studio, legend: &str) -> KeyAt {
    let mut keys = spatial::keys(&studio.keyset);
    let found = keys.find(|(_, _, key)| key.legend == legend);
    found.map(|(at, _, _)| at).unwrap()
}

/// Click something by its words.
pub fn click(studio: &mut Studio, words: &str) {
    let mut ui = window(studio);
    ui.click(words).unwrap();
    for message in ui.into_messages().collect::<Vec<_>>() {
        studio.change(message);
    }
}

pub fn type_into(studio: &mut Studio, field: Field, texts: &[&str]) {
    for text in texts {
        studio.change(Message::Type(field, (*text).to_owned()));
    }
}
