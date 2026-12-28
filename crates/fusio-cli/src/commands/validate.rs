//! `fusio validate`: check a whole project and report every problem at once.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use fusio_core::kit::keyset::Keyset;
use fusio_core::manifest;
use serde_json::json;

use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let keyset = Keyset::load(&args.project)?;
    manifest::check_keyboards(&keyset)?;
    let kits: Vec<_> = keyset
        .kits
        .iter()
        .map(|kit| json!({ "kit": kit.id, "name": kit.name, "keys": kit.keys.len() }))
        .collect();
    let (keys, caps, legends) = (
        keyset.keys().count(),
        keyset.caps().len(),
        keyset.forms().len(),
    );
    let colourways: Vec<_> = keyset.colourways.iter().map(|cw| &cw.name).collect();
    let text = if colourways.is_empty() {
        format!(
            "{} is valid: {}, {}, {} and {}.",
            keyset.name,
            count(kits.len(), "kit"),
            count(keys, "key"),
            count(caps, "different cap"),
            count(legends, "different legend"),
        )
    } else {
        format!(
            "{} is valid: {}, {}, {}, {} and {}.",
            keyset.name,
            count(kits.len(), "kit"),
            count(keys, "key"),
            count(caps, "different cap"),
            count(legends, "different legend"),
            count(colourways.len(), "colourway"),
        )
    };
    let mut report = json!({
        "ok": true,
        "name": keyset.name,
        "kits": kits,
        "keys": keys,
        "distinct_caps": caps,
        "distinct_legends": legends,
    });
    if !colourways.is_empty() {
        report["colourways"] = json!(colourways);
    }
    Outcome::new(&report, text)
}

/// `1 kit`, `2 kits`.
fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
