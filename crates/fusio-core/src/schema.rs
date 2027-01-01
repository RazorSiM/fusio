//! The five Fusio files as plain data, their JSON Schemas, and reading and writing them.
//!
//! | File | Type | Written by |
//! | --- | --- | --- |
//! | `keyset.json` | [`KeysetFile`] | people, agents, `fusio init` |
//! | `kits/<name>.json` | [`KitFile`] | people, agents, scaffolds, imports |
//! | `layouts/<name>.json` | [`LayoutFile`] | people, agents, imports |
//! | `locales/<name>.json` | [`LocaleFile`] | people, agents, Studio |
//! | `manifest.json` | [`Manifest`] | `fusio export` |
//!
//! These types say what a file says and check what one value can tell: names from a registry,
//! ranges, one of several forms. What refers to what (a key's style, a camera's kits) is the
//! loaders' business. The JSON Schemas come from the types, so doc comments here are the
//! descriptions people read in their editor.

mod common;
mod json;
mod keyset;
mod kit;
mod layout;
mod locale;
mod manifest;

use schemars::generate::SchemaSettings;
use schemars::transform::transform_subschemas;
use schemars::{JsonSchema, Schema};
use serde_json::{Value, json};

use crate::registry::registry;

pub use common::{NameMap, SCHEMA_VERSION, SchemaVersion};
pub use json::{read, write};
pub use keyset::{
    ColourRef, Colourway, FontFace, Fonts, Glyph, IconShape, KeyboardCamera, KeyboardCameras,
    KeysetFile, KitEntry, LegendContent, LegendEntry, LegendItem, PaletteColour, Placement, Style,
};
pub use kit::{Art, KeyEntry, KeyHoming, KeyPrints, KitFile, LegendOptions};
pub use layout::{CaseEntry, CaseOptions, LayoutFile, LayoutRef, SeatEntry};
pub use locale::{LocaleFile, LocaleRef};
pub use manifest::{
    Atlas, CapInstance, CapMesh, CaseMesh, FlowArc, FlowLine, FlowMarks, Inks, KitCamera, KitSheet,
    LegendUv, Manifest, MaterialSlot, NamedCamera, PlacedCamera, PlacedLayout, Probe,
    ResolvedColour, ResolvedInk, ResolvedStyle, Tool,
};

registry! {
    /// One of the Fusio files, by the name of its JSON Schema.
    pub enum FileKind ("schema") {
        /// `keyset.json`: a keycap product.
        Keyset = "keyset",
        /// `kits/<name>.json`: the keys of one kit.
        Kit = "kit",
        /// `layouts/<name>.json`: a keyboard's seats.
        Layout = "layout",
        /// `locales/<name>.json`: a custom ISO national layout.
        Locale = "locale",
        /// `manifest.json`: what `fusio export` hands to a renderer.
        Manifest = "manifest",
    }
}

impl FileKind {
    /// Its JSON Schema (draft 2020-12), generated from its type.
    #[must_use]
    pub fn schema(self) -> Value {
        match self {
            Self::Keyset => schema_of::<KeysetFile>(),
            Self::Kit => schema_of::<KitFile>(),
            Self::Layout => schema_of::<LayoutFile>(),
            Self::Locale => schema_of::<LocaleFile>(),
            Self::Manifest => schema_of::<Manifest>(),
        }
    }

    /// The file its schema is kept in.
    #[must_use]
    pub fn schema_file(self) -> String {
        format!("{self}.schema.json")
    }
}

fn schema_of<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .with_transform(simplify)
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

/// Tidy a generated schema for the people and tools that read it.
fn simplify(schema: &mut Schema) {
    // Rust's number types say nothing about the JSON.
    schema.remove("format");
    if let Some(about) = schema.get("description").and_then(Value::as_str) {
        let about = unwrap_lines(about);
        schema.insert("description".into(), about.into());
    }
    leave_out_null(schema);
    name_enum(schema);
    transform_subschemas(&mut simplify, schema);
}

/// A doc comment's text with each paragraph on one line.
fn unwrap_lines(text: &str) -> String {
    let paragraphs = text.split("\n\n").map(|p| p.replace('\n', " "));
    paragraphs.collect::<Vec<_>>().join("\n\n")
}

/// Describe what an optional field holds when it is there: Fusio files leave a field out rather
/// than say `null`.
fn leave_out_null(schema: &mut Schema) {
    if let Some(Value::Array(types)) = schema.get_mut("type") {
        types.retain(|name| name != "null");
        if let [only] = types.as_slice() {
            let only = only.clone();
            schema.insert("type".into(), only);
        }
    }
    if let Some(Value::Array(options)) = schema.get("anyOf")
        && let [Value::Object(option), null] = options.as_slice()
        && *null == json!({"type": "null"})
    {
        let option = option.clone();
        schema.remove("anyOf");
        for (keyword, value) in option {
            schema.ensure_object().entry(keyword).or_insert(value);
        }
    }
}

/// Write a closed set of names as `enum`, which every tool understands, instead of a `oneOf` of
/// described constants. What the names mean joins the description, as a list.
fn name_enum(schema: &mut Schema) {
    let Some((names, meanings)) = schema.get("oneOf").and_then(described_names) else {
        return;
    };
    let about = schema.get("description").and_then(Value::as_str);
    let description = format!("{}\n\n{meanings}", about.unwrap_or_default());
    schema.remove("oneOf");
    schema.insert("type".into(), "string".into());
    schema.insert("enum".into(), names);
    schema.insert("description".into(), description.trim().into());
}

/// The names in a list of `{"const": name, "description": meaning}`, and a line about each.
fn described_names(options: &Value) -> Option<(Value, String)> {
    let mut names = Vec::new();
    let mut lines = Vec::new();
    for option in options.as_array()? {
        let name = option.get("const")?.as_str()?;
        let meaning = option.get("description")?.as_str()?;
        names.push(name);
        lines.push(format!("- `{name}`: {}", unwrap_lines(meaning)));
    }
    Some((json!(names), lines.join("\n")))
}
