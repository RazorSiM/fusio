//! `fusio cap`: one cap: its mesh, its numbers, a template for its art.

mod inspect;
mod mesh;
mod template;

use clap::{Args as ClapArgs, Subcommand};
use fusio_core::profile::spec::CapSpec;
use fusio_core::{Diagnostic, FusioError, ValidationError};

use crate::output::{CommandResult, Context};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Write a cap as .glb, .obj or .stl (by the extension of --out).
    Mesh(mesh::Args),
    /// Write an SVG template, 1:1 in mm, to draw a novelty on.
    Template(template::Args),
    /// Print a cap's dimensions, printed top and mesh statistics.
    Inspect(inspect::Args),
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    match &args.command {
        Command::Mesh(args) => mesh::run(args),
        Command::Template(args) => template::run(args),
        Command::Inspect(args) => inspect::run(args),
    }
}

/// The cap that an argument names. A name that is not a cap is invalid input, not a failure.
fn parse(spec: &str) -> Result<CapSpec, FusioError> {
    spec.parse::<CapSpec>().map_err(|error| {
        let diagnostic = Diagnostic::new("", "", error.code(), error.to_string());
        ValidationError::from(diagnostic).into()
    })
}
