//! What a keyset gives to others: files for a renderer, flat pictures, and how many caps of each kind
//! there are to make.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{Placed, place};
use fusio_core::manifest::{self, Export, Target, Underside};
use fusio_core::material::Finish;
use fusio_core::preview::render2d::{Panel, Request, Subject, draw_many};
use fusio_core::profile::spec::CapSpec;
use fusio_core::{FusioError, files};

/// The folder of a project for what `fusio export` writes.
pub(crate) const RENDERER: &str = "export";
/// The one for what `fusio preview` writes.
pub(crate) const PREVIEWS: &str = "previews";

/// Files that were written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exported {
    pub folder: PathBuf,
    pub files: usize,
    pub bytes: u64,
}

impl Exported {
    fn add(&mut self, bytes: usize) {
        self.files += 1;
        self.bytes += bytes as u64;
    }
}

/// Write what another renderer needs, as `fusio export` does. The project has to be saved.
pub fn for_renderer(
    project: &Path,
    keyset: &Keyset,
    is_hollow: bool,
) -> Result<Exported, FusioError> {
    let underside = if is_hollow {
        Underside::Hollow
    } else {
        Underside::Closed
    };
    let fingerprint = manifest::fingerprint(project, Target::All, underside)?;
    let export = Export::new(keyset, Target::All, underside, fingerprint)?;
    let folder = project.join(RENDERER);
    export.write(&folder)?;
    let mut exported = Exported {
        folder,
        ..Exported::default()
    };
    for file in &export.files {
        exported.add(file.bytes.len());
    }
    Ok(exported)
}

/// Draw every kit, the kit sheet and every keyboard as SVG and PNG, as `fusio preview` does: with
/// several colourways each has a folder, and there is a picture of all of them for each subject.
pub fn previews(project: &Path, keyset: &Keyset) -> Result<Exported, FusioError> {
    let names = keyset.colourway_names();
    let seen = names.iter().map(|name| {
        let seen = keyset.with_colourway(name);
        seen.map_err(FusioError::from)
    });
    let seen = seen.collect::<Result<Vec<_>, _>>()?;
    let layouts = keyset.placements.iter();
    let layouts = layouts.map(|own| Layout::for_placement(own, keyset.rows()));
    let layouts = layouts.collect::<Result<Vec<_>, _>>()?;
    let placed: Vec<Vec<Placed>> = seen
        .iter()
        .map(|seen| {
            let placements = seen.placements.iter().zip(&layouts);
            placements
                .map(|(own, layout)| place(seen, layout, Some(own)))
                .collect()
        })
        .collect();
    let subjects = |n: usize| {
        let kits = seen[n].kits.iter().map(Subject::Kit);
        let sheet = (seen[n].kits.len() > 1).then_some(Subject::Sheet);
        let keyboards = placed[n].iter().map(Subject::Keyboard);
        kits.chain(sheet).chain(keyboards).collect::<Vec<_>>()
    };
    let has_several = names.len() > 1;
    let mut requests = Vec::new();
    for (n, name) in names.iter().enumerate() {
        requests.extend(subjects(n).into_iter().map(|subject| Request::Single {
            name: if has_several {
                format!("{name}/{}", subject.name())
            } else {
                subject.name()
            },
            keyset: &seen[n],
            subject,
        }));
    }
    if has_several {
        let all: Vec<_> = (0..names.len()).map(subjects).collect();
        requests.extend((0..all[0].len()).map(|at| {
            let panels = names.iter().enumerate();
            Request::Compare {
                name: format!("compare_{}", all[0][at].name()),
                title: format!("{}: {}", keyset.name, names.join(", ")),
                panels: panels
                    .map(|(n, label)| Panel {
                        label,
                        keyset: &seen[n],
                        subject: all[n][at],
                    })
                    .collect(),
            }
        }));
    }
    let mut exported = Exported {
        folder: project.join(PREVIEWS),
        ..Exported::default()
    };
    for preview in draw_many(&keyset.context, &requests)? {
        files::check_inside(&preview.name)?;
        for (bytes, kind) in [(preview.svg.as_bytes(), "svg"), (&preview.png[..], "png")] {
            let file = format!("{}.{kind}", preview.name);
            files::save(&exported.folder.join(file), bytes)?;
            exported.add(bytes.len());
        }
    }
    Ok(exported)
}

/// How many caps of each kind the kits have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    /// The names of the kits.
    pub kits: Vec<String>,
    /// Every different cap, with how many of it each kit has.
    pub caps: Vec<(CapSpec, Vec<usize>)>,
    /// Everything together.
    pub keys: usize,
    pub legends: usize,
    /// The plastics that caps are moulded in, by their names in the palette.
    pub plastics: Vec<Plastic>,
}

/// A plastic, with what is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plastic {
    pub name: String,
    pub is_metallic: bool,
    /// What it is called on a physical swatch.
    pub swatch: Option<String>,
}

impl Counts {
    #[must_use]
    pub fn of(keyset: &Keyset) -> Self {
        let mut caps: BTreeMap<CapSpec, Vec<usize>> = BTreeMap::new();
        for (n, kit) in keyset.kits.iter().enumerate() {
            for key in &kit.keys {
                caps.entry(key.cap)
                    .or_insert_with(|| vec![0; keyset.kits.len()])[n] += 1;
            }
        }
        let moulded = |name: &str| {
            let mut keys = keyset.keys();
            keys.any(|(_, key)| key.style.cap.name.as_deref() == Some(name))
        };
        let plastics = keyset.palette.iter().filter(|(name, _)| moulded(name));
        Self {
            kits: keyset.kits.iter().map(|kit| kit.name.clone()).collect(),
            caps: caps.into_iter().collect(),
            keys: keyset.keys().count(),
            legends: keyset.forms().len(),
            plastics: plastics
                .map(|(name, colour)| Plastic {
                    name: name.to_owned(),
                    is_metallic: colour.finish == Finish::Metallic,
                    swatch: colour.swatch.clone(),
                })
                .collect(),
        }
    }

    /// Format the BOM cap counts table as RFC 4180 CSV (`CapSpec,<kit1>,...,All`).
    #[must_use]
    pub fn to_csv(&self) -> String {
        fn escape(field: &str) -> String {
            let neutralized = if field.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                std::borrow::Cow::Owned(format!("'{field}"))
            } else {
                std::borrow::Cow::Borrowed(field)
            };
            if neutralized.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", neutralized.replace('"', "\"\""))
            } else {
                neutralized.into_owned()
            }
        }
        let mut out = String::from("CapSpec");
        for kit in &self.kits {
            out.push(',');
            out.push_str(&escape(kit));
        }
        out.push_str(",All\n");
        for (cap, counts) in &self.caps {
            let cap_str = cap.to_string();
            let short = cap_str.split_once(' ').map_or(&*cap_str, |(_, s)| s);
            out.push_str(&escape(short));
            let mut total = 0usize;
            for &n in counts {
                total += n;
                out.push(',');
                out.push_str(&n.to_string());
            }
            out.push(',');
            out.push_str(&total.to_string());
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_csv_neutralizes_formula_injection_in_kit_names() {
        let counts = Counts {
            kits: vec![
                "=SUM(1,2)".to_owned(),
                "+cmd|' /C calc'!A0".to_owned(),
                "-1+2".to_owned(),
                "@foo".to_owned(),
                "\tbar".to_owned(),
                "\rbaz".to_owned(),
                "Base, \"1\"".to_owned(),
            ],
            caps: Vec::new(),
            keys: 0,
            legends: 0,
            plastics: Vec::new(),
        };
        let csv = counts.to_csv();
        assert_eq!(
            csv,
            "CapSpec,\"'=SUM(1,2)\",'+cmd|' /C calc'!A0,'-1+2,'@foo,'\tbar,\"'\rbaz\",\"Base, \"\"1\"\"\",All\n"
        );
    }
}
