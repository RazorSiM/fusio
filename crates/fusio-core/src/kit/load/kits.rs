//! The kits, and how their keys lie.

use std::collections::BTreeMap;

use kurbo::Point;
use serde_json::json;

use super::names::did_you_mean;
use super::partly::{self, Partly};
use super::print::KitLegends;
use super::views::OVERVIEW;
use super::{Loader, at, files_in, id_of, read_text, required};
use crate::kit::footprint::{Footprint, Spare, each_overlap};
use crate::kit::keyset::KEYSET_FILE;
use crate::kit::kit::{Key, Kit};
use crate::profile::ProfileId;
use crate::schema::KitFile;
use crate::{JsonPath, files};

/// A kit that the keyset names, as far as the keyset says it.
struct Listed {
    id: String,
    /// Its place in the keyset's `kits`, and on the kit sheet.
    place: Option<(usize, Point)>,
}

/// What the keys of a kit share.
pub struct KitContext {
    pub file: String,
    pub profile: ProfileId,
    pub legends: KitLegends,
    /// Whether those are printed as the file asks for.
    pub options_known: bool,
}

/// The code of a kit's name that no file can have.
pub const BAD_NAME: &str = "bad-kit-name";

/// A kit's file in the project, by the name that the keyset uses. If no file can have it, why.
pub fn file_of(id: &str) -> Result<String, String> {
    match files::unfit(id) {
        None => Ok(format!("kits/{id}.json")),
        Some(why) => Err(format!(
            "bad kit name '{id}': {why}. '<name>' stands for kits/<name>.json, without any folder"
        )),
    }
}

impl Loader<'_> {
    pub fn load_kits(&mut self) -> Vec<Kit> {
        if self.file.kits.is_empty() && !self.lost.any_of("kits") {
            let message = "a keyset has at least one kit".to_owned();
            self.report(KEYSET_FILE, at(&["kits"]), "empty-list", message);
        }
        let mut kits: Vec<Kit> = Vec::new();
        let mut on_sheet = Vec::new();
        for Listed { id, place } in self.listed_kits() {
            let entry = at(&["kits"]);
            let entry = place.map_or(entry.clone(), |(place, _)| entry.index(place));
            let entry = entry.key("kit");
            if self.kits.contains(&id) {
                let message = format!("the kit '{id}' is there twice");
                self.report(KEYSET_FILE, entry, "duplicate-kit", message);
                continue;
            }
            let at = place.map_or(Point::ZERO, |(_, at)| at);
            let kit = self.kit(&id, at, entry);
            self.kits.add(id, kit.is_some().then_some(kits.len()));
            if let Some(kit) = kit {
                self.check_name(&kit, &kits);
                on_sheet.extend(place.map(|(place, _)| (place, kits.len())));
                kits.push(kit);
            }
        }
        self.check_sheet(&kits, &on_sheet);
        kits
    }

    /// The kits that the keyset lists. If its list could not be read, those that are there.
    fn listed_kits(&self) -> Vec<Listed> {
        if self.lost.field("kits") {
            let files = files_in(&self.folder.join("kits"), "json").into_iter();
            let ids = files.map(|file| file.file_stem().unwrap_or_default().to_owned());
            return ids
                .map(|id| Listed {
                    id: id.to_string_lossy().into_owned(),
                    place: None,
                })
                .collect();
        }
        let kits = self.file.kits.iter().enumerate();
        let kits = kits.map(|(index, kit)| Listed {
            id: kit.kit.clone(),
            place: Some((
                self.lost.place("kits", index),
                Point::new(kit.at[0], kit.at[1]),
            )),
        });
        let unplaced = self.lost.entries("kits").filter_map(id_of);
        let unplaced = unplaced.map(|id| Listed {
            id: id.to_owned(),
            place: None,
        });
        kits.chain(unplaced).collect()
    }

    /// Load a kit. `entry` is where the keyset names it.
    fn kit(&mut self, id: &str, at: Point, entry: JsonPath) -> Option<Kit> {
        let file = match file_of(id) {
            Ok(file) => file,
            Err(message) => {
                self.report(KEYSET_FILE, entry, BAD_NAME, message);
                return None;
            }
        };
        let text = match read_text(self.folder, &file) {
            Ok(text) => text,
            Err((code, mut message)) => {
                let there = files_in(&self.folder.join("kits"), "json");
                let there = there.iter().filter_map(|file| file.file_stem()?.to_str());
                message.extend(did_you_mean(id, there));
                self.report(KEYSET_FILE, entry, code, message);
                return None;
            }
        };
        let empty = required(json!({"name": "", "keys": []}));
        let Partly { file: read, lost } =
            partly::read::<KitFile>(&text, &file, &empty, &mut self.problems)?;
        if read.keys.is_empty() && !lost.any_of("keys") {
            let message = "a kit has at least one key".to_owned();
            self.report(&file, self::at(&["keys"]), "empty-list", message);
        }

        let profile = read.profile.unwrap_or(self.file.profile);
        if profile != self.file.profile && !self.lost.any_of("profile") {
            let message = format!(
                "this kit's caps are {profile}, and the keyset's are {}: all kits of a keyset have \
                 its profile",
                self.file.profile
            );
            self.report(&file, self::at(&["profile"]), "mixed-profiles", message);
        }
        let legends = self
            .printer
            .legends(&read.legends, profile, &file, &mut self.problems);
        let context = KitContext {
            file,
            profile,
            options_known: !lost.any_of("legends") && legends.options.script == read.legends.script,
            legends,
        };
        let keys = read.keys.iter().enumerate();
        let keys: Vec<Key> = keys
            .filter_map(|(index, key)| self.key(&context, lost.place("keys", index), key))
            .collect();
        self.check_overlaps(&context.file, &keys);
        Some(Kit {
            id: id.to_owned(),
            file: context.file,
            name: read.name,
            at,
            profile,
            options: context.legends.options,
            legends: context.legends.set,
            keys,
        })
    }

    /// A kit's name is its own, and that of its picture if the keyset has no `cameras`. Case makes
    /// no difference, as it makes none to the files of some systems.
    fn check_name(&mut self, kit: &Kit, before: &[Kit]) {
        let is_same = |other: &str| other.to_lowercase() == kit.name.to_lowercase();
        let same = before.iter().find(|other| is_same(&other.name));
        let names_picture = self.file.cameras.is_empty() && !self.lost.any_of("cameras");
        if kit.name.is_empty() {
            return;
        }
        if let Some(why) = files::unfit(&kit.name).filter(|_| names_picture) {
            let message = format!(
                "'{}' cannot name a file, and this kit's picture needs it to: {why}. Change it, or \
                 give the keyset `cameras` of its own",
                kit.name
            );
            self.report(&kit.file, at(&["name"]), "bad-name", message);
        }
        let message = if let Some(other) = same {
            format!("'{}' is the name of {} as well", kit.name, other.file)
        } else if is_same(OVERVIEW) && names_picture && self.file.kits.len() > 1 {
            format!(
                "'{OVERVIEW}' is the picture of all the kits: give this one another name, or the \
                 keyset `cameras` of its own"
            )
        } else {
            return;
        };
        self.report(&kit.file, at(&["name"]), "duplicate-name", message);
    }

    fn check_overlaps(&mut self, file: &str, keys: &[Key]) {
        let footprints: Vec<Footprint> = keys.iter().map(Key::footprint).collect();
        // By the later key: the first one it lies on, and on how many.
        let mut overlaps: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        each_overlap(&footprints, Spare::ON_SHEET, |earlier, later| {
            let (first, count) = overlaps.entry(later).or_insert((earlier, 0));
            *first = earlier.min(*first);
            *count += 1;
        });
        for (later, (first, count)) in overlaps {
            let (key, other) = (&keys[later], &keys[first]);
            let more = match count - 1 {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let message = format!(
                "'{}' lies on '{}' ({}){more}",
                key.legend,
                other.legend,
                other.path()
            );
            self.report(file, key.path(), "overlapping-keys", message);
        }
    }

    /// Check that kits do not lie on each other. `on_sheet` has their places in the keyset's list
    /// and in `kits`.
    fn check_sheet(&mut self, kits: &[Kit], on_sheet: &[(usize, usize)]) {
        let placed = on_sheet.iter().enumerate();
        let keys: Vec<(usize, &Kit, &Key)> = placed
            .flat_map(|(n, &(_, kit))| kits[kit].keys.iter().map(move |key| (n, &kits[kit], key)))
            .collect();
        let footprints: Vec<Footprint> = keys
            .iter()
            .map(|(_, kit, key)| key.footprint().moved(kit.at.to_vec2()))
            .collect();
        // By the two kits, the later one first: the first two keys, and how many there are.
        let mut overlaps: BTreeMap<(usize, usize), ((usize, usize), usize)> = BTreeMap::new();
        each_overlap(&footprints, Spare::ON_SHEET, |earlier, later| {
            let kits = (keys[later].0, keys[earlier].0);
            if kits.0 != kits.1 {
                let pair = (later, earlier);
                let (first, count) = overlaps.entry(kits).or_insert((pair, 0));
                *first = pair.min(*first);
                *count += 1;
            }
        });
        for ((later, _), ((key, other), count)) in overlaps {
            let ((_, kit, key), (_, other_kit, other)) = (&keys[key], &keys[other]);
            let more = match count - 1 {
                0 => String::new(),
                more => format!(" and {more} more of its keys on others"),
            };
            let message = format!(
                "'{}' lies on '{}' on the kit sheet: '{}' on '{}'{more}",
                kit.id, other_kit.id, key.legend, other.legend
            );
            let path = at(&["kits"]).index(on_sheet[later].0).key("at");
            self.report(KEYSET_FILE, path, "overlapping-kits", message);
        }
    }
}
