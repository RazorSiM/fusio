//! Importing keyboard-layout-editor (KLE) JSON as a Fusio kit or layout.
//!
//! [`Kle::read`] takes a downloaded file or the text of the editor's Raw data tab, and reports
//! everything in it that cannot be a cap at once. What is left becomes a kit ([`Kle::kit`]) or a
//! layout ([`Kle::layout`]). KLE has no legend ids or styles, and seldom sculpt rows, so these are
//! worked out from what the file does say. Whatever was guessed or left out is a [`Note`].
//!
//! - `text` and `read`: the file's keys, by the editor's own rules.
//! - `shape`: the caps that its rectangles draw.
//! - `labels`: labels as standard legends, and sublegends as a script.
//! - `place`: sculpt rows and the legends that depend on where a key is.
//! - `styles`: colours as styles.

mod labels;
mod place;
mod read;
mod shape;
mod styles;
mod text;

use std::collections::BTreeMap;

use kurbo::Rect;
use serde::Serialize;

use self::labels::{LegendIndex, Lines, Printed, script_of};
use self::read::Key;
use self::styles::{Colours, Styles};
use super::footprint::{Footprint, each_overlap};
use super::kit::{usual_homing, usual_shape};
use crate::colour::HexColour;
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, Homing, ProfileId, SculptRow};
use crate::schema::{
    KeyEntry, KeyHoming, KitFile, LayoutFile, LegendOptions, NameMap, PaletteColour, SchemaVersion,
    SeatEntry, Style,
};
use crate::surface::legends::standard::TEXT;
use crate::{Diagnostic, ValidationError};

/// The keys of a KLE file that can be caps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kle {
    /// Its file, for problems.
    file: String,
    /// The name in its metadata.
    name: Option<String>,
    keys: Vec<Key>,
    /// What reading it left out.
    notes: Vec<Note>,
}

/// Something that an import guessed or left out.
///
/// | Code | What |
/// | --- | --- |
/// | `decal`, `ghost-key` | It is no key, and is left out. |
/// | `guessed-step` | A stepped key without its raised part has the usual one. |
/// | `rows-inferred` | The sculpt rows are from where the keys are. |
/// | `other-profile` | `p` names a profile that Fusio does not have. |
/// | `literal-label` | The labels are no standard legend, and are the key's own text. |
/// | `label-dropped` | A label that the key's legend does not print. |
/// | `script-dropped` | Sublegends that are not in one script. |
/// | `no-label` | The key has no label, and prints nothing. |
/// | `guessed-space` | A short key without a label is taken to be a spacebar. |
/// | `homing-dropped` | A homing key whose cap cannot have a homing feature. |
/// | `unknown-colour` | A colour that is not `#rrggbb`. |
/// | `overlapping-keys` | Two keys lie on each other, which a keyset does not allow. |
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// The key or the seat in the written file, by its place there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<usize>,
    /// Where in the KLE file: a JSON path such as `[2][5]` (empty for the whole file).
    pub path: String,
    /// A stable kebab-case code.
    pub code: &'static str,
    /// What was done, for people.
    pub message: String,
}

impl Note {
    fn new(
        key: Option<usize>,
        path: impl Into<String>,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            key,
            path: path.into(),
            code,
            message: message.into(),
        }
    }
}

/// A KLE file as a kit.
#[derive(Debug, Clone, PartialEq)]
pub struct KitImport {
    pub kit: KitFile,
    /// The colours for the keyset's `palette`.
    pub palette: NameMap<PaletteColour>,
    /// The styles that the kit's keys name, for the keyset's `styles`.
    pub styles: NameMap<Style>,
    pub notes: Vec<Note>,
}

/// A KLE file as a layout.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutImport {
    pub layout: LayoutFile,
    pub notes: Vec<Note>,
}

/// A key with everything found out about it.
struct Cap<'a> {
    key: &'a Key,
    spec: CapSpec,
    printed: Printed,
}

impl Cap<'_> {
    /// Its shape, if a file has to say it.
    fn own_shape(&self) -> Option<CapShape> {
        let shape = self.spec.shape();
        (shape != usual_shape(&self.printed.legend)).then_some(shape)
    }

    fn footprint(&self) -> Footprint {
        let Key { rect, turn, .. } = self.key;
        Footprint::new(&self.spec, rect.origin(), turn.degrees, turn.pivot)
    }
}

impl Kle {
    /// Read a KLE file, strict JSON or the editor's raw data. `file` names it in problems.
    ///
    /// Their codes are `not-json`, `not-kle`, `no-keys`, `invalid-value`, `misplaced-rotation`,
    /// `unknown-cap-shape` and those of [`SpecError`](crate::profile::spec::SpecError).
    pub fn read(text: &str, file: &str) -> Result<Self, ValidationError> {
        let mut kle = read::read(text, file)?;
        file.clone_into(&mut kle.file);
        Ok(kle)
    }

    /// The name that the file gives the keyboard, if it does.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Its keys as a kit.
    pub fn kit(&self, name: &str) -> Result<KitImport, ValidationError> {
        let (options, caps, mut notes) = self.caps()?;
        let colours: Vec<(Colours, &str)> = caps
            .iter()
            .enumerate()
            .map(|(index, cap)| (colours(index, cap, &mut notes), cap.printed.legend.as_str()))
            .collect();
        let Styles {
            of_keys,
            palette,
            by_name: styles,
        } = styles::styles(&colours);
        // A file that marks no homing key leaves them to the kit.
        let marks_homing = caps.iter().any(|cap| cap.key.homing);
        let keys = caps.iter().enumerate().zip(of_keys);
        let keys = keys.map(|((index, cap), style)| {
            let usual = usual_homing(&cap.printed.legend, cap.spec.shape(), &options);
            let homing = match (marks_homing, cap.key.homing) {
                (false, _) => usual,
                (true, false) => None,
                (true, true) => usual.or_else(|| {
                    let scoop = options.script.is_some() && cap.spec.shape() == CapShape::Plain;
                    let homing = if scoop { Homing::Scoop } else { Homing::Bar };
                    self.homing(index, cap, homing, &mut notes)
                }),
            };
            let rect = turned(cap.key);
            KeyEntry {
                w: tidy(rect.width()),
                h: tidy(rect.height()),
                shape: cap.own_shape(),
                homing: (homing != usual).then(|| KeyHoming::from(homing)),
                form: cap.printed.form,
                rotation_deg: cap.key.turn.degrees,
                ..KeyEntry::new(
                    tidy(rect.x0),
                    tidy(rect.y0),
                    cap.spec.row(),
                    style,
                    cap.printed.legend.as_str(),
                )
            }
        });
        let keys = keys.collect();
        let named = self.keys.iter().find_map(|key| key.named.profile);
        Ok(KitImport {
            kit: KitFile {
                name: name.to_owned(),
                profile: named,
                legends: options,
                keys,
                ..KitFile::default()
            },
            palette,
            styles,
            notes,
        })
    }

    /// Its keys as the seats of a keyboard that leans towards the typist by this angle.
    pub fn layout(
        &self,
        name: &str,
        typing_angle_deg: f64,
    ) -> Result<LayoutImport, ValidationError> {
        let (_, caps, mut notes) = self.caps()?;
        let seats = caps.iter().enumerate().map(|(index, cap)| {
            let Key { rect, turn, .. } = cap.key;
            let homing = cap.key.homing.then_some(Homing::Bar);
            let legend = cap.printed.legend.as_str();
            let mut seat = SeatEntry::new(tidy(rect.x0), tidy(rect.y0), cap.spec.row(), legend);
            let others = also_accepted(legend).iter().map(|&other| other.to_owned());
            seat.accepted_legends.extend(others);
            SeatEntry {
                w: tidy(rect.width()),
                h: tidy(rect.height()),
                shape: cap.own_shape(),
                homing: homing.and_then(|homing| self.homing(index, cap, homing, &mut notes)),
                rotation_deg: turn.degrees,
                rx: turn.pivot.x,
                ry: turn.pivot.y,
                ..seat
            }
        });
        let seats = seats.collect();
        Ok(LayoutImport {
            layout: LayoutFile {
                schema: None,
                schema_version: SchemaVersion,
                name: name.to_owned(),
                typing_angle_deg,
                case: None,
                seats,
            },
            notes,
        })
    }

    /// Find out what the file does not say: every key's cap and legend, and the kit's script.
    fn caps(&self) -> Result<(LegendOptions, Vec<Cap<'_>>, Vec<Note>), ValidationError> {
        let mut notes = self.notes.clone();
        let lines: Vec<Lines> = self
            .keys
            .iter()
            .map(|key| Lines::new(&key.labels))
            .collect();
        let options = script_of(&lines).unwrap_or_else(|scripts| {
            let scripts: Vec<&str> = scripts.iter().map(|script| script.as_str()).collect();
            let message = format!(
                "left out the sublegends in {}: a kit has one script, on its letters",
                scripts.join(", ")
            );
            notes.push(Note::new(None, "", "script-dropped", message));
            LegendOptions::default()
        });
        let index = LegendIndex::new(&options)?;
        let printed = lines.iter().map(|lines| index.read(lines));
        let printed = self.by_place(printed.collect(), &mut notes);

        let rows = self.rows(&printed, &mut notes);
        let mut problems = ValidationError::new();
        let mut caps = Vec::with_capacity(self.keys.len());
        for ((key, printed), row) in self.keys.iter().zip(printed).zip(rows) {
            let size = [key.rect.width(), key.rect.height()];
            let profile = key.named.profile.unwrap_or_default();
            let cap = |shape| CapSpec::new(profile, row, size, shape, None, false);
            // A Space has its usual shape if there is one of its size.
            let usual = usual_shape(&printed.legend);
            let is_plain = key.shape == CapShape::Plain && usual != CapShape::Plain;
            let spec = if is_plain { cap(usual) } else { cap(key.shape) };
            match spec.or_else(|_| cap(key.shape)) {
                Ok(spec) => caps.push(Cap { key, spec, printed }),
                Err(error) => problems.push(Diagnostic::new(
                    self.file.as_str(),
                    key.path.clone(),
                    error.code(),
                    error.to_string(),
                )),
            }
        }
        note_labels(&caps, &mut notes);
        note_overlaps(&caps, &mut notes);
        problems.into_result((options, caps, notes))
    }

    /// Change the legends that depend on where a key is.
    fn by_place(&self, mut printed: Vec<Printed>, notes: &mut Vec<Note>) -> Vec<Printed> {
        let numpads = place::on_numpads(&self.placed(&printed));
        for (printed, legend) in printed.iter_mut().zip(numpads) {
            printed.legend = legend.unwrap_or_else(|| std::mem::take(&mut printed.legend));
        }
        let placed = self.placed(&printed);
        let changed: Vec<Option<&str>> = placed
            .iter()
            .enumerate()
            .map(|(index, (key, legend))| match *legend {
                "\\" if place::is_before_letter(&placed, index) => Some("ISO \\"),
                "Blank" if key.shape == CapShape::Convex => Some("Space"),
                "Blank" if place::is_spacebar(&placed, index) => {
                    let width = key.rect.width();
                    if width < 3.0 {
                        let message = format!(
                            "a {width}u key without a label in the bottom row is taken to be a Space"
                        );
                        let path = key.path.clone();
                        notes.push(Note::new(Some(index), path, "guessed-space", message));
                    }
                    Some("Space")
                }
                _ => None,
            })
            .collect();
        for (printed, legend) in printed.iter_mut().zip(changed) {
            if let Some(legend) = legend {
                legend.clone_into(&mut printed.legend);
            }
        }
        printed
    }

    /// The keys with their legends.
    fn placed<'a>(&'a self, printed: &'a [Printed]) -> Vec<(&'a Key, &'a str)> {
        let legends = printed.iter().map(|printed| printed.legend.as_str());
        self.keys.iter().zip(legends).collect()
    }

    /// Every key's sculpt row: the one `p` names, else by where it is.
    fn rows(&self, printed: &[Printed], notes: &mut Vec<Note>) -> Vec<SculptRow> {
        let placed = self.placed(printed);
        let by_place = place::rows(&placed);
        let mut inferred = 0;
        let mut others: Vec<&str> = Vec::new();
        let mut rows = Vec::with_capacity(self.keys.len());
        for ((key, legend), by_place) in placed.into_iter().zip(by_place) {
            let Named {
                profile,
                row,
                other,
                ..
            } = &key.named;
            if let Some(other) = other
                && !others.contains(&other.as_str())
            {
                others.push(other);
            }
            let numbers = profile.unwrap_or_default().profile();
            let l_shape = numbers.l_shape(key.shape);
            let is_space = key.shape == CapShape::Convex || legend == "Space";
            rows.push(if let Some(l_shape) = l_shape {
                l_shape.row
            } else if let Some(row) = row {
                *row
            } else if is_space {
                SculptRow::R4
            } else {
                inferred += 1;
                by_place
            });
        }
        for other in others {
            let message = format!(
                "there is no profile '{other}' here: the keys are {} caps, and their sculpt rows go by \
                 their places",
                ProfileId::default()
            );
            notes.push(Note::new(None, "", "other-profile", message));
        }
        if inferred > 0 {
            let message = format!(
                "the file names no sculpt row for {inferred} of {} keys: they go by the places of \
                 the keys",
                self.keys.len()
            );
            notes.push(Note::new(None, "", "rows-inferred", message));
        }
        rows
    }

    /// A homing feature, if the cap can have it.
    fn homing(
        &self,
        index: usize,
        cap: &Cap,
        homing: Homing,
        notes: &mut Vec<Note>,
    ) -> Option<Homing> {
        let spec = &cap.spec;
        let size = [spec.width(), spec.height()];
        let with = CapSpec::new(
            spec.profile(),
            spec.row(),
            size,
            spec.shape(),
            Some(homing),
            false,
        );
        if let Err(error) = with {
            let message = format!("'{}' has no homing: {error}", cap.printed.legend);
            let path = self.keys[index].path.clone();
            notes.push(Note::new(Some(index), path, "homing-dropped", message));
            return None;
        }
        Some(homing)
    }
}

/// Say which labels are no standard legend, and which are not printed.
fn note_labels(caps: &[Cap], notes: &mut Vec<Note>) {
    for (index, Cap { key, printed, .. }) in caps.iter().enumerate() {
        let mut note = |code, message| {
            notes.push(Note::new(Some(index), key.path.clone(), code, message));
        };
        let legend = &printed.legend;
        if let Some(text) = legend.strip_prefix(TEXT) {
            let message = format!("no standard legend is {text:?}: the key prints it as a text");
            note("literal-label", message);
        }
        if legend == "Blank" {
            note(
                "no-label",
                "a key without a label: it is a Blank".to_owned(),
            );
        }
        if !printed.dropped.is_empty() {
            let dropped: Vec<String> = printed.dropped.iter().map(|d| format!("{d:?}")).collect();
            let message = format!("{legend:?} does not print {}", dropped.join(", "));
            note("label-dropped", message);
        }
    }
}

/// Say which caps are in each other's way.
fn note_overlaps(caps: &[Cap], notes: &mut Vec<Note>) {
    let footprints: Vec<Footprint> = caps.iter().map(Cap::footprint).collect();
    // By the later one: the first that it lies on.
    let mut found: BTreeMap<usize, usize> = BTreeMap::new();
    each_overlap(&footprints, |earlier, later| {
        let first = found.entry(later).or_insert(earlier);
        *first = earlier.min(*first);
    });
    for (later, earlier) in found {
        let [on, under] = [later, earlier].map(|index| &caps[index]);
        let message = format!(
            "'{}' lies on '{}' ({})",
            on.printed.legend, under.printed.legend, under.key.path
        );
        let path = on.key.path.clone();
        notes.push(Note::new(Some(later), path, "overlapping-keys", message));
    }
}

/// The colours of a key. In place of those that are none it has the editor's own.
fn colours(index: usize, cap: &Cap, notes: &mut Vec<Note>) -> Colours {
    const CAP: HexColour = HexColour::new(0xCC, 0xCC, 0xCC);
    const TEXT: HexColour = HexColour::new(0, 0, 0);
    let Cap { key, printed, .. } = cap;
    let mut colour = |text: &str, usual: HexColour| {
        styles::colour(text).unwrap_or_else(|| {
            let message = format!("'{text}' is not a colour such as #1A2B3C: {usual} is there");
            let path = key.path.clone();
            notes.push(Note::new(Some(index), path, "unknown-colour", message));
            usual
        })
    };
    Colours {
        cap: colour(&key.cap, CAP),
        legend: colour(&key.text[printed.slot.unwrap_or_default()], TEXT),
        sub: printed.sub.map(|slot| colour(&key.text[slot], TEXT)),
        prints: !matches!(printed.legend.as_str(), "Space" | "Blank"),
    }
}

/// The box round a key that is turned about its own middle, where a turn about its pivot takes it.
fn turned(key: &Key) -> Rect {
    let middle = key.rect.center();
    key.rect + ((key.turn.affine() * middle) - middle)
}

/// A place or a size without the noise of the sums it comes from. What is left is far smaller than
/// what caps may reach over each other.
fn tidy(units: f64) -> f64 {
    const PER_UNIT: f64 = 1e7;
    // Adding 0 makes -0 a 0.
    (units * PER_UNIT).round() / PER_UNIT + 0.0
}

/// Legends that a seat takes as well as its own: other names for what its key does.
fn also_accepted(legend: &str) -> &'static [&'static str] {
    match legend {
        "Win" => &["Super"],
        "Super" => &["Win"],
        "AltGr" => &["Alt"],
        "ISO \\" => &["\\"],
        _ => &[],
    }
}

/// What a key's `p` says: a profile, a row, or that it is a spacebar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Named {
    profile: Option<ProfileId>,
    /// Only that of a profile Fusio has: others count their rows in ways of their own.
    row: Option<SculptRow>,
    space: bool,
    /// A profile that Fusio does not have.
    other: Option<String>,
}

impl Named {
    fn parse(text: &str) -> Self {
        let mut named = Self::default();
        for word in text.split(|c: char| c.is_whitespace() || "-_,".contains(c)) {
            if let Some(profile) = profile_of(word) {
                named.profile = Some(profile);
            } else if let Ok(row) = word.parse() {
                named.row = Some(row);
            } else if ["SPACE", "SPACEBAR", "CONVEX"]
                .iter()
                .any(|space| space.eq_ignore_ascii_case(word))
            {
                named.space = true;
            } else if !word.is_empty() && named == Self::default() {
                // Only the first word names a profile.
                named.other = Some(word.to_owned());
            }
        }
        if named.other.is_some() {
            named.row = None;
        }
        named
    }
}

/// A profile by its name, or by what KLE files call it.
fn profile_of(word: &str) -> Option<ProfileId> {
    if word.eq_ignore_ascii_case("GMK") {
        return Some(ProfileId::Cherry);
    }
    word.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p_names_a_profile_and_a_row() {
        let cherry = |row| Named {
            profile: Some(ProfileId::Cherry),
            row,
            ..Named::default()
        };
        for text in ["CHERRY R3", "CHE R3", "GMK R3", "gmk r3", "Cherry-R3"] {
            assert_eq!(Named::parse(text), cherry(Some(SculptRow::R3)), "{text}");
        }
        assert_eq!(Named::parse("GMK"), cherry(None));
        assert_eq!(Named::parse(""), Named::default());
        let row = Some(SculptRow::R0);
        let only_row = Named {
            row,
            ..Named::default()
        };
        assert_eq!(Named::parse("R0"), only_row);
        let space = Named {
            space: true,
            ..cherry(None)
        };
        assert_eq!(Named::parse("GMK SPACE"), space);
        // Another profile's R1 can be at the front, or a row that Cherry's has not.
        let other = |other: &str, space| Named {
            other: Some(other.to_owned()),
            space,
            ..Named::default()
        };
        assert_eq!(Named::parse("SA R3"), other("SA", false));
        assert_eq!(Named::parse("dsa space"), other("dsa", true));
    }

    #[test]
    fn every_alias_makes_the_same_kit() {
        let kit = |alias: &str| {
            let text = format!(
                r#"[[{{"p": "{alias} R1"}}, "Esc", "!\n1"], [{{"p": "{alias} R4"}}, "Z"]]"#
            );
            Kle::read(&text, "x.json").unwrap().kit("X").unwrap()
        };
        let cherry = kit("CHERRY");
        let rows: Vec<SculptRow> = cherry.kit.keys.iter().map(|key| key.row).collect();
        assert_eq!(rows, [SculptRow::R1, SculptRow::R1, SculptRow::R4]);
        assert!(cherry.notes.is_empty(), "{:?}", cherry.notes);
        for alias in ["CHE", "GMK"] {
            assert_eq!(kit(alias), cherry);
        }
    }
}
