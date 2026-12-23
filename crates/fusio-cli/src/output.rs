//! The CLI contract: a command's result on stdout, as text for people or as JSON, its problems on
//! stderr, and exit codes 0, 1 and 2.

use std::io::{self, ErrorKind, Write};
use std::process::ExitCode;

use fusio_core::{Diagnostic, FusioError, ValidationError};
use serde::Serialize;
use serde_json::{Value, json};

/// What every command knows about how it was called.
#[derive(Debug, Clone, Copy)]
pub struct Context {
    /// `--json`: stdout carries exactly one JSON document.
    pub json: bool,
}

/// A command's result, in both forms: the JSON document and the text for people.
#[derive(Debug)]
pub struct Outcome {
    json: Value,
    text: String,
    diagnostics_exit: bool,
}

impl Outcome {
    pub fn new(json: &impl Serialize, text: impl Into<String>) -> Result<Self, FusioError> {
        let json = serde_json::to_value(json).map_err(|e| FusioError::runtime(e.to_string()))?;
        Ok(Self {
            json,
            text: text.into(),
            diagnostics_exit: false,
        })
    }

    /// Still print this report, but exit 2: the command worked and what it checked is wrong
    /// (a coverage report with missing caps).
    #[must_use]
    pub fn failing(mut self) -> Self {
        self.diagnostics_exit = true;
        self
    }
}

pub type CommandResult = Result<Outcome, FusioError>;

/// Print a command's result and choose the exit code.
pub fn finish(context: Context, result: CommandResult) -> ExitCode {
    match result {
        Ok(outcome) => {
            let text = if context.json {
                outcome.json.to_string()
            } else {
                outcome.text.trim_end().to_owned()
            };
            let code = if outcome.diagnostics_exit { 2 } else { 0 };
            ExitCode::from(if print(&text) { code } else { 1 })
        }
        Err(error) => {
            let (code, diagnostics) = match &error {
                FusioError::Validation(ValidationError { diagnostics }) => (2, diagnostics.clone()),
                FusioError::Io { path, .. } => (
                    1,
                    vec![Diagnostic::new(
                        path.display().to_string(),
                        "",
                        "io",
                        error.to_string(),
                    )],
                ),
                FusioError::External(diagnostic) => (1, vec![diagnostic.clone()]),
                FusioError::Runtime(_) => (
                    1,
                    vec![Diagnostic::new("", "", "runtime", error.to_string())],
                ),
            };
            if context.json {
                print(&json!({ "ok": false, "errors": diagnostics }).to_string());
            }
            say(&format!("error: {error}"));
            ExitCode::from(code)
        }
    }
}

/// Write a line to stdout, if there is anything to say, and return whether that worked. Whoever
/// reads it may stop early, as `head` does: that is not an error.
fn print(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    let mut stdout = io::stdout().lock();
    match writeln!(stdout, "{text}").and_then(|()| stdout.flush()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => {
            say(&format!("error: could not write the result: {error}"));
            false
        }
        _ => true,
    }
}

/// Write a line to stderr. If even that fails there is nobody left to tell.
pub fn say(text: &str) {
    let _ = writeln!(io::stderr(), "{text}");
}
