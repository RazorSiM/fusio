//! Built projects for tests.

use std::fs;

use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::manifest::{Export, Target, Underside, fingerprint};
use fusio_core::profile::ProfileId;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A new project of these files, exported to its `build` folder.
pub fn build(files: &[(String, String)]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    for (file, text) in files {
        let file = folder.path().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let keyset = Keyset::load(folder.path()).unwrap();
    let fingerprint = fingerprint(folder.path(), Target::Kits, Underside::Closed).unwrap();
    let export = Export::new(&keyset, Target::Kits, Underside::Closed, fingerprint).unwrap();
    export.write(&folder.path().join("build")).unwrap();
    folder
}

/// A template's project with pictures of a size.
pub fn template(template: ProjectTemplate, size: [u32; 2]) -> TempDir {
    let mut files = template.files("Night Shift", ProfileId::default()).unwrap();
    let mut keyset: Value = serde_json::from_str(&files[0].1).unwrap();
    keyset["size"] = json!(size);
    files[0].1 = keyset.to_string();
    build(&files)
}
