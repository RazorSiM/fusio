//! What an export is made from, and its fingerprint.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use super::{Target, Underside};
use crate::kit::keyset::KEYSET_FILE;
use crate::kit::load::kits;
use crate::kit::load::sources::{OUTSIDE, leads_outside};
use crate::schema::{
    self, Glyph, KeysetFile, KitFile, LayoutRef, LegendContent, LegendEntry, LocaleRef,
};
use crate::surface::icons::BuiltinIcon;
use crate::surface::legends::context::is_icon_name;
use crate::surface::legends::error::LegendError;
use crate::surface::novelties::{self, BundledNovelty};
use crate::{Diagnostic, FusioError, VERSION, ValidationError};

/// The SHA-256, in hexadecimal, of everything that decides what an export of a project holds: this
/// version of Fusio, the target, whether caps are hollow, and the files that the keyset uses, by
/// their names in its folder.
/// A manifest with the same [`fingerprint`](crate::schema::Manifest::fingerprint) is up to date.
///
/// The files are `keyset.json`, the kits it lists, and the fonts, glyphs, icons and novelties that
/// these name, with the placements' layouts if the target has them. Nothing is drawn or built, and
/// nothing checked but that those files are in the project's folder and can be read:
/// [`Keyset::load`] finds what is wrong with a project.
///
/// [`Keyset::load`]: crate::kit::keyset::Keyset::load
pub fn fingerprint(
    project: &Path,
    target: Target,
    underside: Underside,
) -> Result<String, FusioError> {
    let is_file = project.ends_with(KEYSET_FILE) && !project.is_dir();
    let folder = project.parent().filter(|_| is_file).unwrap_or(project);
    let mut input = Input {
        folder,
        files: BTreeMap::new(),
    };
    let keyset: KeysetFile = input.parse(KEYSET_FILE)?;
    for (_, face) in keyset.fonts.faces.iter() {
        input.read(&face.file)?;
    }
    for (_, glyph) in keyset.glyphs.iter() {
        if let Glyph::File(file) = glyph {
            input.read(file)?;
        }
    }
    for icon in icon_files(&keyset) {
        input.read(&icon?)?;
    }
    for entry in &keyset.kits {
        let file = kits::file_of(&entry.kit)
            .map_err(|message| Diagnostic::new(KEYSET_FILE, "", kits::BAD_NAME, message))?;
        let kit: KitFile = input.parse(&file)?;
        for art in kit.keys.iter().filter_map(|key| key.art.as_ref()) {
            if BundledNovelty::named(&art.name).is_none() {
                let art = novelties::own_file(&art.name);
                input.read(&art.map_err(|error| error.diagnostic(&*file, ""))?)?;
            }
        }
    }
    let placements = &keyset.placements;
    if target != Target::Kits {
        for (_, placement) in placements.iter() {
            if let LayoutRef::File(file) = &placement.layout {
                input.read(file)?;
            }
            if let Some(LocaleRef::File(file)) = &placement.locale {
                input.read(file)?;
            }
        }
    }
    let target = match target {
        Target::All if placements.is_empty() => Target::Kits,
        target => target,
    };
    Ok(input.hash(target, underside))
}

/// The files of the icons that the keyset's legends print, but for those written in the keyset.
fn icon_files(keyset: &KeysetFile) -> impl Iterator<Item = Result<String, Diagnostic>> {
    let items = keyset.legends.iter().flat_map(|(_, legend)| match legend {
        LegendEntry::Items { items, .. } | LegendEntry::Extended { add: items, .. } => items,
    });
    items.filter_map(|item| match &item.content {
        LegendContent::Icon(name) => {
            let elsewhere = BuiltinIcon::named(name).is_some() || keyset.icons.contains(name);
            (!elsewhere).then(|| {
                let name = name.clone();
                if is_icon_name(&name) {
                    Ok(format!("icons/{name}.svg"))
                } else {
                    Err(LegendError::BadIconName { name }.diagnostic(KEYSET_FILE, ""))
                }
            })
        }
        LegendContent::Text(_) => None,
    })
}

/// The files read so far.
struct Input<'a> {
    folder: &'a Path,
    /// By their names in the folder.
    files: BTreeMap<String, Vec<u8>>,
}

impl Input<'_> {
    /// Read a file by its name in the folder, and none that is anywhere else.
    fn read(&mut self, name: &str) -> Result<&[u8], FusioError> {
        if let Some(message) = leads_outside(name) {
            return Err(Diagnostic::new(KEYSET_FILE, "", OUTSIDE, message).into());
        }
        let path = self.folder.join(name);
        let bytes = fs::read(&path).map_err(|error| FusioError::io(&path, error))?;
        Ok(self.files.entry(name.to_owned()).or_insert(bytes))
    }

    fn parse<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, FusioError> {
        let text = String::from_utf8_lossy(self.read(name)?);
        let mut problems = ValidationError::new();
        schema::read(&text, name, &mut problems).ok_or_else(|| problems.into())
    }

    fn hash(&self, target: Target, underside: Underside) -> String {
        let mut hash = Sha256::new();
        // Each part after its length, so that no two lists of parts run into the same bytes.
        let mut add = |part: &[u8]| {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        };
        add(VERSION.as_bytes());
        add(target.as_str().as_bytes());
        if underside == Underside::Hollow {
            add(b"underside");
        }
        for (name, bytes) in &self.files {
            add(name.as_bytes());
            add(bytes);
        }
        let mut digits = String::new();
        for byte in hash.finalize() {
            // Writing to a string never fails.
            let _ = write!(digits, "{byte:02x}");
        }
        digits
    }
}
