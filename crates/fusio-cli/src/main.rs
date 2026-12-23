//! The `fusio` command: keycap modeling, legends, kitting and placement from the terminal.

mod commands;
mod output;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

use output::{Context, Outcome, finish};

#[derive(Parser)]
#[command(
    name = "fusio",
    version,
    about = "Keycap modeling, legends, materials, kitting, and keyboard placement",
    after_help = "`fusio guide` says how to work with Fusio, and has the documents. AI agents start there."
)]
struct Cli {
    /// Emit machine-readable JSON on stdout.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print version and workspace info.
    Info,
    /// Read the documents, beginning with the one for AI agents.
    Guide(commands::guide::Args),
    /// Create a new keyset project.
    Init(commands::init::Args),
    /// Check a project and report every problem at once.
    Validate(commands::validate::Args),
    /// Check which seats of a keyboard layout the kits cover.
    Coverage(commands::coverage::Args),
    /// Work with a single cap: mesh, template, inspect.
    Cap(commands::cap::Args),
    /// Kit authoring helpers.
    Kit(commands::kit::Args),
    /// Import other formats as native Fusio files.
    Import(commands::import::Args),
    /// Draw instant 2D previews of kits and layouts.
    Preview(commands::preview::Args),
    /// Export meshes, legend atlas and manifest.
    Export(commands::export::Args),
    /// Composite rendered kits with row and size overlays.
    Sheet(commands::sheet::Args),
    /// Write WebP and AVIF versions of the finished images.
    Web(commands::web::Args),
    /// Build and render with the optional Blender backend.
    Blender(commands::blender::Args),
    /// List what is built in.
    List(commands::list::Args),
    /// Print or write the JSON Schemas.
    Schema(commands::schema::Args),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let context = Context { json: cli.json };
    let result = match &cli.command {
        Command::Info => Outcome::new(
            &serde_json::json!({ "name": "Fusio", "version": fusio_core::VERSION }),
            format!("Fusio {}", fusio_core::VERSION),
        ),
        Command::Guide(args) => commands::guide::run(args, context),
        Command::Init(args) => commands::init::run(args, context),
        Command::Validate(args) => commands::validate::run(args, context),
        Command::Coverage(args) => commands::coverage::run(args, context),
        Command::Cap(args) => commands::cap::run(args, context),
        Command::Kit(args) => commands::kit::run(args, context),
        Command::Import(args) => commands::import::run(args, context),
        Command::Preview(args) => commands::preview::run(args, context),
        Command::Export(args) => commands::export::run(args, context),
        Command::Sheet(args) => commands::sheet::run(args, context),
        Command::Web(args) => commands::web::run(args, context),
        Command::Blender(args) => commands::blender::run(args, context),
        Command::List(args) => commands::list::run(args, context),
        Command::Schema(args) => commands::schema::run(args, context),
    };
    finish(context, result)
}
