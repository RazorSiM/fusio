//! Importing keyboard-layout-editor (KLE) JSON as a Fusio kit or layout.
//!
//! [`Kle::read`] takes a downloaded file or the text of the editor's Raw data tab, and reports
//! everything in it that cannot be a cap at once. What is left becomes a kit ([`Kle::kit`]) or a
//! layout ([`Kle::layout`]). KLE has no legend ids or styles, and seldom sculpt rows, so these are
//! worked out from what the file does say. Whatever was guessed or left out is a [`Note`].
//!
//! - `text` and `read`: the file's keys, by the editor's own rules.
//! - `shape`: the caps that its rectangles draw.
//! - `styles`: colours as styles.
//!
//! What does not depend on this kind of file, such as sculpt rows, is in [`import`](super::import).

mod read;
mod shape;
mod styles;
mod text;

use kurbo::Rect;

use self::read::Labelled;
use self::styles::{Colours, Styles};
use super::footprint::Spare;
use super::import::labels::{LegendIndex, Lines, Printed, script_of};
use super::import::{Cap, Key, accepted, caps, note_overlaps, seated, tidy};
use super::kit::usual_homing;
use crate::ValidationError;
use crate::colour::HexColour;
use crate::profile::{CapShape, Homing, ProfileId, SculptRow};
use crate::schema::{KeyEntry, KeyHoming, KitFile, LegendOptions, NameMap, PaletteColour, Style};
use crate::surface::legends::standard::TEXT;

pub use super::import::{LayoutImport, Note};

/// The keys of a KLE file that can be caps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kle {
    /// Its file, for problems.
    file: String,
    /// The name in its metadata.
    name: Option<String>,
    keys: Vec<Labelled>,
    /// What reading it left out.
    notes: Vec<Note>,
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
        note_overlaps(&caps, Spare::ON_SHEET, &mut notes);
        let colours: Vec<(Colours, &str)> = self
            .keys
            .iter()
            .zip(&caps)
            .enumerate()
            .map(|(index, (labelled, cap))| {
                let colours = colours(index, labelled, &cap.printed, &mut notes);
                (colours, cap.legend())
            })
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
            let usual = usual_homing(cap.spec.profile(), cap.legend(), cap.spec.shape(), &options);
            let homing = match (marks_homing, cap.key.homing) {
                (false, _) => usual,
                (true, false) => None,
                (true, true) => usual.or_else(|| {
                    let scoop = options.script.is_some() && cap.spec.shape() == CapShape::Plain;
                    let homing = if scoop { Homing::Scoop } else { Homing::Bar };
                    cap.homing(index, homing, &mut notes)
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
                    cap.legend(),
                )
            }
        });
        let keys = keys.collect();
        let named = self.keys.iter().find_map(|labelled| labelled.key.profile);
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
        note_overlaps(&caps, Spare::ON_KEYBOARD, &mut notes);
        let accepted = |index: usize| accepted(caps[index].legend());
        Ok(seated(&caps, accepted, name, typing_angle_deg, notes))
    }

    /// Find out what the file does not say: every key's cap and legend, and the kit's script.
    fn caps(&self) -> Result<(LegendOptions, Vec<Cap<'_>>, Vec<Note>), ValidationError> {
        let mut notes = self.notes.clone();
        let labels = self.keys.iter().map(|labelled| &labelled.labels);
        let lines: Vec<Lines> = labels.map(|labels| Lines::new(labels)).collect();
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
        let printed = lines.iter().map(|lines| index.read(lines)).collect();
        let keys = self.keys.iter().map(|labelled| &labelled.key).collect();
        let (caps, inferred) = caps(keys, printed, &self.file, &mut notes)?;
        self.note_rows(inferred, &mut notes);
        note_labels(&caps, &mut notes);
        Ok((options, caps, notes))
    }

    /// Say why sculpt rows go by where the keys are, and how many.
    fn note_rows(&self, inferred: usize, notes: &mut Vec<Note>) {
        let mut others: Vec<&str> = Vec::new();
        for Labelled { other_profile, .. } in &self.keys {
            if let Some(other) = other_profile
                && !others.contains(&other.as_str())
            {
                others.push(other);
            }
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

/// The colours of a key. In place of those that are none it has the editor's own.
fn colours(index: usize, labelled: &Labelled, printed: &Printed, notes: &mut Vec<Note>) -> Colours {
    const CAP: HexColour = HexColour::new(0xCC, 0xCC, 0xCC);
    const TEXT: HexColour = HexColour::new(0, 0, 0);
    let Labelled { key, cap, text, .. } = labelled;
    let mut colour = |text: &str, usual: HexColour| {
        styles::colour(text).unwrap_or_else(|| {
            let message = format!("'{text}' is not a colour such as #1A2B3C: {usual} is there");
            let path = key.path.clone();
            notes.push(Note::new(Some(index), path, "unknown-colour", message));
            usual
        })
    };
    Colours {
        cap: colour(cap, CAP),
        legend: colour(&text[printed.slot.unwrap_or_default()], TEXT),
        sub: printed.sub.map(|slot| colour(&text[slot], TEXT)),
        prints: !matches!(printed.legend.as_str(), "Space" | "Blank"),
    }
}

/// The box round a key that is turned about its own middle, where a turn about its pivot takes it.
fn turned(key: &Key) -> Rect {
    let middle = key.rect.center();
    key.rect + ((key.turn.affine() * middle) - middle)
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
        let sa = Named {
            profile: Some(ProfileId::Sa),
            row: Some(SculptRow::R3),
            ..Named::default()
        };
        assert_eq!(Named::parse("SA R3"), sa);
        // Another profile's R1 can be at the front, or a row that no profile here has.
        let other = |other: &str, space| Named {
            other: Some(other.to_owned()),
            space,
            ..Named::default()
        };
        assert_eq!(Named::parse("OEM R3"), other("OEM", false));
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
