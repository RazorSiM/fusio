//! `fusio guide`: the documents for users, for whoever has only the program.

use clap::{Args as ClapArgs, ValueEnum};
use serde_json::json;

use crate::output::{CommandResult, Context, Outcome};

/// A document in `docs/`, as it is there.
macro_rules! document {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/",
            $name,
            ".md"
        ))
    };
}

/// A document, under the name of its file, so that a link to it says what to ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Topic {
    /// How to work with Fusio, for AI agents. Start here.
    Agents,
    /// From an empty folder to two kits and a keyboard.
    GettingStarted,
    /// The project folder, and every field of keyset.json and the kits.
    Format,
    /// What a cap prints: legends, scripts, fonts, icons, novelties.
    Surface,
    /// Plastics, inks and colour.
    Materials,
    /// Rows, sizes, shapes, homing marks, mesh files.
    Profiles,
    /// Keyboards: layout files, imports from QMK and KLE, coverage, placements.
    Layouts,
    /// Previews, renders with Blender, kit sheets, files for the web.
    Pictures,
    /// Every problem code, and what to do about it.
    Problems,
    /// Every command, its options and what it answers with --json.
    Cli,
    /// The manifest and the legend atlas, for any renderer.
    Export,
    /// The Cycles script on its own.
    Blender,
    /// The Rust library.
    Library,
    /// Downloads, Nix, building it, and the optional programs.
    Install,
    /// What the words mean.
    Glossary,
}

impl Topic {
    fn text(self) -> &'static str {
        match self {
            Self::Agents => document!("agents"),
            Self::GettingStarted => document!("getting-started"),
            Self::Format => document!("format"),
            Self::Surface => document!("surface"),
            Self::Materials => document!("materials"),
            Self::Profiles => document!("profiles"),
            Self::Layouts => document!("layouts"),
            Self::Pictures => document!("pictures"),
            Self::Problems => document!("problems"),
            Self::Cli => document!("cli"),
            Self::Export => document!("export"),
            Self::Blender => document!("blender"),
            Self::Library => document!("library"),
            Self::Install => document!("install"),
            Self::Glossary => document!("glossary"),
        }
    }
}

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Which document.
    #[arg(value_enum, default_value_t = Topic::Agents)]
    pub topic: Topic,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let topic = args.topic.to_possible_value();
    let topic = topic.as_ref().map_or("", |value| value.get_name());
    let text = args.topic.text();
    Outcome::new(&json!({ "topic": topic, "text": text }), text)
}
