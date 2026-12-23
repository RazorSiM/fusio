//! Structured diagnostics: every problem names its file, JSON path, stable code and message.
//!
//! Validation never stops at the first problem: loaders collect [`Diagnostic`]s in a
//! [`ValidationError`] and hand the whole batch back at once.

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One problem in a user's input.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Diagnostic {
    /// The file it is in, relative to the project (empty when the input is not a file).
    pub file: String,
    /// Where in the file: a JSON path such as `keys[12].style` (empty for the whole file).
    pub path: String,
    /// A stable kebab-case code for programs to match on, such as `unknown-style`.
    pub code: Cow<'static, str>,
    /// What is wrong, for people.
    pub message: String,
}

impl Diagnostic {
    pub fn new(
        file: impl Into<String>,
        path: impl Into<String>,
        code: impl Into<Cow<'static, str>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            path: path.into(),
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for part in [&self.file, &self.path] {
            if !part.is_empty() {
                write!(f, "{part}: ")?;
            }
        }
        write!(f, "{} [{}]", self.message, self.code)
    }
}

/// A JSON path built step by step: `JsonPath::root().key("keys").index(12).key("style")` prints
/// `keys[12].style`. Keys that are not plain identifiers are quoted: `legends["F1 mute"]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JsonPath(String);

impl JsonPath {
    #[must_use]
    pub fn root() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn key(&self, key: &str) -> Self {
        let mut chars = key.chars();
        let plain = chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if plain {
            let dot = if self.0.is_empty() { "" } else { "." };
            Self(format!("{}{dot}{key}", self.0))
        } else {
            Self(format!("{}[{}]", self.0, serde_json::Value::from(key)))
        }
    }

    #[must_use]
    pub fn index(&self, index: usize) -> Self {
        Self(format!("{}[{index}]", self.0))
    }
}

impl fmt::Display for JsonPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<JsonPath> for String {
    fn from(path: JsonPath) -> Self {
        path.0
    }
}

/// A batch of [`Diagnostic`]s: every problem found, in the order found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ValidationError {
    pub diagnostics: Vec<Diagnostic>,
}

impl ValidationError {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.diagnostics.len()
    }

    /// `value` if no problem was collected, else the batch.
    pub fn into_result<T>(self, value: T) -> Result<T, Self> {
        if self.is_empty() {
            Ok(value)
        } else {
            Err(self)
        }
    }
}

impl Extend<Diagnostic> for ValidationError {
    fn extend<I: IntoIterator<Item = Diagnostic>>(&mut self, iter: I) {
        self.diagnostics.extend(iter);
    }
}

impl IntoIterator for ValidationError {
    type Item = Diagnostic;
    type IntoIter = std::vec::IntoIter<Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.diagnostics.into_iter()
    }
}

impl From<Diagnostic> for ValidationError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self {
            diagnostics: vec![diagnostic],
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.len();
        write!(f, "{n} problem{}", if n == 1 { "" } else { "s" })?;
        for diagnostic in &self.diagnostics {
            write!(f, "\n  {diagnostic}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationError {}

/// Anything that can go wrong in Fusio: the user's input is invalid, or the machine failed.
#[derive(Debug, thiserror::Error)]
pub enum FusioError {
    /// The input is wrong (CLI exit code 2).
    #[error(transparent)]
    Validation(#[from] ValidationError),
    /// A file could not be read or written (CLI exit code 1).
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// Another program that Fusio needs is missing or has failed (CLI exit code 1).
    #[error("{0}")]
    External(Diagnostic),
    /// Any other failure at run time (CLI exit code 1).
    #[error("{0}")]
    Runtime(String),
}

impl FusioError {
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }

    pub fn runtime(message: impl Into<String>) -> Self {
        Self::Runtime(message.into())
    }
}

impl From<Diagnostic> for FusioError {
    fn from(diagnostic: Diagnostic) -> Self {
        Self::Validation(diagnostic.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_paths_quote_only_what_needs_it() {
        let root = JsonPath::root();
        assert_eq!(
            root.key("keys").index(12).key("style").to_string(),
            "keys[12].style"
        );
        assert_eq!(
            root.key("legends").key("F1 \"mute\"").key("at").to_string(),
            r#"legends["F1 \"mute\""].at"#
        );
        assert_eq!(root.key("1").to_string(), r#"["1"]"#);
        assert_eq!(root.to_string(), "");
    }

    #[test]
    fn a_batch_serialises_as_a_plain_array_and_back() {
        let mut batch = ValidationError::new();
        batch.push(Diagnostic::new(
            "kits/base.json",
            "keys[12].style",
            "unknown-style",
            "unknown style 'alfa'",
        ));
        batch.push(Diagnostic::new("keyset.json", "", "not-json", "bad"));
        let json = serde_json::to_value(&batch).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                {"file": "kits/base.json", "path": "keys[12].style", "code": "unknown-style",
                 "message": "unknown style 'alfa'"},
                {"file": "keyset.json", "path": "", "code": "not-json", "message": "bad"},
            ])
        );
        assert_eq!(
            serde_json::from_value::<ValidationError>(json).unwrap(),
            batch
        );
        assert_eq!(
            batch.to_string(),
            "2 problems\n  kits/base.json: keys[12].style: unknown style 'alfa' [unknown-style]\n  \
             keyset.json: bad [not-json]"
        );
    }

    #[test]
    fn only_an_empty_batch_is_ok() {
        assert_eq!(ValidationError::new().into_result(7), Ok(7));
        let one = ValidationError::from(Diagnostic::new("", "", "x", "y"));
        assert_eq!(one.clone().into_result(7), Err(one));
    }
}
