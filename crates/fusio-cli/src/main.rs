use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "fusio",
    version,
    about = "Keycap modeling, legends, materials, kitting, and keyboard placement"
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
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Command::Info => {
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({
                        "name": "Fusio",
                        "version": fusio_core::VERSION,
                    })
                );
            } else {
                println!("Fusio {}", fusio_core::VERSION);
            }
        }
    }
}
