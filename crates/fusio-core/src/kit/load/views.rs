//! What shows the kits: the kit sheet's cameras, and keyboards wearing their caps.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use super::print::KitLegends;
use super::sources::{OUTSIDE, leads_outside};
use super::{Loader, at};
use crate::kit::iso::ResolvedLocale;
use crate::kit::keyset::{Camera, KEYSET_FILE, Placement, PlacementLayout};
use crate::kit::kit::Kit;
use crate::layout::model::Layout;
use crate::schema::{self, LayoutRef, LocaleFile, LocaleRef, NameMap};
use crate::{JsonPath, files};

/// The name of the usual picture with all the kits in it.
pub const OVERVIEW: &str = "Overview";

impl Loader<'_> {
    /// The kits' pictures: the keyset's own, or one of each kit and one of them all.
    pub fn cameras(&mut self, kits: &[Kit]) -> Vec<Camera> {
        if self.file.cameras.is_empty() {
            let each = kits.iter().enumerate().map(|(index, kit)| Camera {
                name: kit.name.clone(),
                kits: vec![index],
            });
            let all = (kits.len() > 1).then(|| Camera {
                name: OVERVIEW.to_owned(),
                kits: (0..kits.len()).collect(),
            });
            return each.chain(all).collect();
        }
        self.check_file_names("cameras", &self.file.cameras);
        let cameras = self.file.cameras.iter();
        let cameras = cameras.map(|(name, kits)| {
            let path = at(&["cameras", name]);
            if kits.is_empty() {
                let message = "a camera shows at least one kit";
                self.report(KEYSET_FILE, path.clone(), "empty-list", message);
            }
            Camera {
                name: name.to_owned(),
                kits: self.kits_named(kits, &path),
            }
        });
        cameras.collect()
    }

    /// Check the names of a field's entries, which their pictures and models have in their files'
    /// names. Some systems do not tell upper from lower case there.
    fn check_file_names<T>(&mut self, field: &str, entries: &NameMap<T>) {
        let names: Vec<&str> = entries.iter().map(|(name, _)| name).collect();
        for (index, name) in names.iter().enumerate() {
            let same = |other: &&&str| other.to_lowercase() == name.to_lowercase();
            let same = names[..index].iter().find(same);
            let same = same.map(|other| format!("it differs from '{other}' by case alone"));
            if let Some(why) = files::unfit(name).or(same) {
                let message =
                    format!("'{name}' cannot name a file, and pictures need it to: {why}");
                self.report(KEYSET_FILE, at(&[field, name]), "bad-name", message);
            }
        }
    }

    /// Check that no two pictures of keyboards have the same name: `desk` from the front has that of
    /// a keyboard called `desk_front`.
    fn check_pictures(&mut self) {
        let mut taken: BTreeMap<String, &str> = BTreeMap::new();
        for (name, placement) in self.file.placements.iter() {
            for picture in placement.camera.pictures_of(name) {
                let other = taken.insert(picture.to_lowercase(), name);
                // Names that differ by case alone are told of already.
                let other = other.filter(|other| other.to_lowercase() != name.to_lowercase());
                if let Some(other) = other {
                    let message = format!(
                        "its picture '{picture}' would be one of '{other}' as well: change a name"
                    );
                    self.report(KEYSET_FILE, at(&["placements", name]), "bad-name", message);
                }
            }
        }
    }

    /// The places of the kits that a list in the keyset names.
    fn kits_named(&mut self, ids: &[String], path: &JsonPath) -> Vec<usize> {
        let mut kits = Vec::new();
        for (index, id) in ids.iter().enumerate() {
            let path = path.index(index);
            if ids[..index].contains(id) {
                let message = format!("the kit '{id}' is there twice");
                self.report(KEYSET_FILE, path, "duplicate-kit", message);
            } else {
                kits.extend(self.kit_named(id, path));
            }
        }
        kits
    }

    fn kit_named(&mut self, id: &str, path: JsonPath) -> Option<usize> {
        let found = self.kits.find(id, KEYSET_FILE, path, &mut self.problems);
        found.copied()
    }

    pub fn placements(&mut self, kits: &[Kit]) -> Vec<Placement> {
        self.check_file_names("placements", &self.file.placements);
        self.check_pictures();
        let mut placements = Vec::new();
        for (name, placement) in self.file.placements.iter() {
            let path = at(&["placements", name]);
            let layout = self.layout(&placement.layout, &path.key("layout"));
            let locale = placement
                .locale
                .as_ref()
                .and_then(|locale| self.locale(locale, &path.key("locale")));
            let from = self.kits_named(&placement.kits, &path.key("kits"));
            let fill = placement.fill.as_ref();
            let fill = fill.map(|style| self.style(style, KEYSET_FILE, path.key("fill")));
            let case = placement
                .case
                .as_ref()
                .map(|colour| self.colour(colour, &path.key("case")));
            let mut swap = NameMap::default();
            for (legend, id) in placement.swap.iter() {
                let path = path.key("swap").key(legend);
                let Some(kit) = self.kit_named(id, path.clone()) else {
                    continue;
                };
                let legends = KitLegends {
                    options: kits[kit].options.clone(),
                    profile: kits[kit].profile,
                    set: Arc::clone(&kits[kit].legends),
                };
                let in_kit_keys = kits[kit].keys.iter().any(|k| k.legend == *legend);
                if !in_kit_keys
                    && let Err((code, message)) = self.printer.legend(legend, &legends, true)
                {
                    self.report(KEYSET_FILE, path, code, message);
                }
                swap.insert(legend, kit);
            }
            placements.extend(layout.map(|layout| Placement {
                name: name.to_owned(),
                layout,
                locale,
                kits: from,
                fill,
                swap,
                camera: placement.camera.clone(),
                case,
            }));
        }
        placements
    }

    fn locale(&mut self, locale: &LocaleRef, path: &JsonPath) -> Option<ResolvedLocale> {
        let file = match locale {
            LocaleRef::Builtin(builtin) => return Some(ResolvedLocale::builtin(*builtin)),
            LocaleRef::File(file) => file,
        };
        let text = leads_outside(file)
            .map_or(Ok(()), |message| Err((OUTSIDE, message)))
            .and_then(|()| self.source.read_text(file));
        match text {
            Ok(text) => {
                let parsed: LocaleFile = schema::read(&text, file, &mut self.problems)?;
                match ResolvedLocale::from_file(&parsed, file) {
                    Ok(resolved) => {
                        if !self.lost.field("legends") {
                            let unread: HashSet<&str> = self.lost.names("legends").collect();
                            for diagnostic in resolved.validate_legends(file, &self.file.legends) {
                                let is_unread = !unread.is_empty()
                                    && resolved.overrides.iter().any(|(seat, legend)| {
                                        JsonPath::root().key("keys").key(seat).to_string()
                                            == diagnostic.path
                                            && unread.contains(legend.as_str())
                                    });
                                if !is_unread {
                                    self.problems.push(diagnostic);
                                }
                            }
                        }
                        Some(resolved)
                    }
                    Err(wrong) => {
                        self.problems.extend(wrong);
                        None
                    }
                }
            }
            Err((code, message)) => {
                self.report(KEYSET_FILE, path.clone(), code, message);
                None
            }
        }
    }

    fn layout(&mut self, layout: &LayoutRef, path: &JsonPath) -> Option<PlacementLayout> {
        let file = match layout {
            LayoutRef::Example(board) => return Some(PlacementLayout::Example(*board)),
            LayoutRef::File(file) => file,
        };
        let text = leads_outside(file)
            .map_or(Ok(()), |message| Err((OUTSIDE, message)))
            .and_then(|()| self.source.read_text(file));
        match text {
            Ok(text) => {
                let layout = schema::read(&text, file, &mut self.problems)?;
                if let Err(wrong) = Layout::new(&layout, file, self.rows) {
                    self.problems.extend(wrong);
                }
                let file = file.clone();
                Some(PlacementLayout::File { file, layout })
            }
            Err((code, message)) => {
                self.report(KEYSET_FILE, path.clone(), code, message);
                None
            }
        }
    }
}
