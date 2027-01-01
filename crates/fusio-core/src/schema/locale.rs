//! `locales/<name>.json`: a custom ISO national layout.

use std::borrow::Cow;
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

use super::common::{NameMap, SchemaVersion, is_default};
use crate::kit::iso::IsoLocale;

/// A custom ISO national layout: a built-in locale to start from and the physical ISO seats whose
/// legends differ from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Fusio ISO locale")]
pub struct LocaleFile {
    /// Where this file's JSON Schema is, for editors.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub schema_version: SchemaVersion,
    /// The locale's name, such as `Romanian` or `Swiss Custom`.
    pub name: String,
    /// The built-in ISO locale to start from (left out: `iso`, the physical US-ISO baseline).
    #[serde(default, skip_serializing_if = "is_default")]
    #[schemars(extend("default" = IsoLocale::default()))]
    pub base: IsoLocale,
    /// Physical ISO seat names (such as `` ` ``, `2`, `[`, `;`, `'`, `ISO #`, `ISO \`, `Y`, `Z`,
    /// `,`, `.`, `/`) mapped to the legend printed there, overriding `base`.
    #[serde(default, skip_serializing_if = "NameMap::is_empty")]
    pub keys: NameMap<String>,
}

/// Where an ISO locale comes from: a built-in locale name such as `de`, or a `.json` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum LocaleRef {
    Builtin(IsoLocale),
    File(String),
}

impl FromStr for LocaleRef {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if let Ok(locale) = text.parse::<IsoLocale>() {
            Ok(Self::Builtin(locale))
        } else if Path::new(text).extension().is_some_and(|ext| ext == "json") {
            Ok(Self::File(text.to_owned()))
        } else {
            let locales: Vec<_> = IsoLocale::ALL
                .iter()
                .copied()
                .map(IsoLocale::as_str)
                .collect();
            Err(format!(
                "'{text}' is neither a locale .json file nor a built-in ISO locale ({})",
                locales.join(", ")
            ))
        }
    }
}

impl TryFrom<String> for LocaleRef {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<LocaleRef> for String {
    fn from(locale: LocaleRef) -> Self {
        locale.to_string()
    }
}

impl fmt::Display for LocaleRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Builtin(locale) => locale.fmt(f),
            Self::File(path) => f.write_str(path),
        }
    }
}

impl JsonSchema for LocaleRef {
    fn schema_name() -> Cow<'static, str> {
        "LocaleRef".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let builtins: Vec<_> = IsoLocale::ALL
            .iter()
            .copied()
            .map(IsoLocale::as_str)
            .collect();
        json_schema!({
            "description": "An ISO locale: one built into Fusio (such as `de`, `fr`, `uk`), or a file such as `locales/ro.json`.",
            "anyOf": [
                {"type": "string", "enum": builtins},
                {"type": "string", "pattern": r"[^/]\.json$"},
            ],
        })
    }
}
