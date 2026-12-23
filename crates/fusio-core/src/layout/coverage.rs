//! What a layout's caps say about a keyset's kits: the seats they cover, and what is missing.

use std::fmt;

use serde::Serialize;

use super::model::Seat;
use super::place::{Placed, Supply, Worn};
use crate::profile::spec::CapSpec;
use crate::registry::registry;

registry! {
    /// How a seat fares.
    pub enum SeatStatus ("seat status") {
        /// A kit has the cap for it.
        Covered = "covered",
        /// A kit has a cap that fits, sculpted for another row.
        WrongRow = "wrong-row",
        /// No kit has a cap for it: the placement makes one up.
        Filled = "filled",
        /// There is no cap for it.
        Missing = "missing",
    }
}

/// The coverage of a layout: a report for programs as JSON, and for people as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Coverage {
    /// Whether every seat has a cap.
    pub ok: bool,
    /// The layout's name.
    pub layout: String,
    /// The keyset's placement that was looked at. Left out if all kits were, in their order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<String>,
    pub totals: Totals,
    /// What the kits lack, seats that need the same cap together.
    pub missing: Vec<Lacking>,
    /// What the placement makes up because no kit has it, seats that need the same cap together.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filled: Vec<Lacking>,
    /// The kits that caps were taken from, the first choice first.
    pub kits: Vec<KitUse>,
    /// Every seat, in the layout's order.
    pub seats: Vec<SeatReport>,
}

/// How many seats there are of each [`SeatStatus`]. They add up to `seats`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Totals {
    pub seats: usize,
    pub covered: usize,
    pub wrong_row: usize,
    pub filled: usize,
    pub missing: usize,
}

/// A cap that a kit would need.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lacking {
    /// Its legend.
    pub legend: String,
    /// Other legends that would do.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub or: Vec<String>,
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
    /// How many of it.
    pub count: usize,
    /// The seats that want it.
    pub seats: Vec<String>,
    /// If the placement makes up caps, why not this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_filled: Option<String>,
}

/// How much of a kit the layout uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KitUse {
    /// Its file's name without `.json`.
    pub kit: String,
    pub name: String,
    /// How many keys it has, and how many of them are used and are not.
    pub keys: usize,
    pub used: usize,
    pub unused: usize,
    pub unused_keys: Vec<UnusedKey>,
}

/// A key that no seat took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnusedKey {
    /// Its place in the kit's `keys`.
    pub key: usize,
    pub legend: String,
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
}

/// A seat, and the cap on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeatReport {
    pub seat: String,
    pub status: SeatStatus,
    /// The cap it is made for.
    #[serde(serialize_with = "as_text")]
    pub needs: CapSpec,
    /// The legends it accepts, the first choice first.
    pub accepts: Vec<String>,
    /// The cap it has. Left out if it is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has: Option<WornCap>,
}

/// The cap on a seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WornCap {
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
    pub legend: String,
    pub style: String,
    /// The kit it is from, and its place in the kit's `keys`. Left out if it is made up.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub from: Option<KitKey>,
}

/// A key of a kit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KitKey {
    pub kit: String,
    pub key: usize,
}

fn as_text<S: serde::Serializer>(cap: &CapSpec, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(cap)
}

impl Coverage {
    #[must_use]
    pub fn new(placed: &Placed) -> Self {
        let options = placed.kits.first().map(|supply| &supply.kit.options);
        let report = |seat: &Seat, status, has| SeatReport {
            seat: seat.id.clone(),
            status,
            needs: options.map_or(seat.cap, |options| seat.cap_from(options)),
            accepts: seat.legends.clone(),
            has,
        };
        let worn = placed.caps.iter().map(|worn| {
            let status = match worn.from {
                None => SeatStatus::Filled,
                Some(_) if worn.has_wrong_row() => SeatStatus::WrongRow,
                Some(_) => SeatStatus::Covered,
            };
            (worn.seat, status, Some(worn_cap(worn)))
        });
        let missing = placed.missing.iter();
        let missing = missing.map(|missing| (missing.seat, SeatStatus::Missing, None));
        let mut seats: Vec<_> = worn.chain(missing).collect();
        seats.sort_by_key(|(seat, ..)| seat.index);
        let seats: Vec<SeatReport> = seats
            .into_iter()
            .map(|(seat, status, has)| report(seat, status, has))
            .collect();

        let count = |status| seats.iter().filter(|seat| seat.status == status).count();
        let filled = seats.iter().filter(|s| s.status == SeatStatus::Filled);
        let lacking = placed.missing.iter().map(|missing| {
            let not_filled = missing.not_made.as_ref().map(ToString::to_string);
            (&seats[missing.seat.index], not_filled)
        });
        Self {
            ok: placed.missing.is_empty(),
            layout: placed.layout.name.clone(),
            placement: placed.placement.map(|placement| placement.name.clone()),
            totals: Totals {
                seats: seats.len(),
                covered: count(SeatStatus::Covered),
                wrong_row: count(SeatStatus::WrongRow),
                filled: count(SeatStatus::Filled),
                missing: count(SeatStatus::Missing),
            },
            missing: together(lacking),
            filled: together(filled.map(|seat| (seat, None))),
            kits: placed.kits.iter().map(kit_use).collect(),
            seats,
        }
    }
}

fn worn_cap(worn: &Worn) -> WornCap {
    WornCap {
        cap: worn.cap,
        legend: worn.legend.to_owned(),
        style: worn.style.name.clone(),
        from: worn.from.map(|(kit, key)| KitKey {
            kit: kit.id.clone(),
            key: key.index,
        }),
    }
}

/// What seats lack, those that need the same together.
fn together<'a>(seats: impl Iterator<Item = (&'a SeatReport, Option<String>)>) -> Vec<Lacking> {
    let mut lacking: Vec<Lacking> = Vec::new();
    for (seat, not_filled) in seats {
        let (legend, or) = seat.accepts.split_first().unwrap_or((&seat.seat, &[]));
        let same = |other: &&mut Lacking| {
            other.cap == seat.needs && other.legend == *legend && other.or == or
        };
        if let Some(same) = lacking.iter_mut().find(same) {
            same.count += 1;
            same.seats.push(seat.seat.clone());
        } else {
            lacking.push(Lacking {
                legend: legend.clone(),
                or: or.to_vec(),
                cap: seat.needs,
                count: 1,
                seats: vec![seat.seat.clone()],
                not_filled,
            });
        }
    }
    lacking
}

fn kit_use(supply: &Supply) -> KitUse {
    let (keys, unused) = (supply.kit.keys.len(), supply.unused.len());
    let unused_keys = supply.unused.iter().map(|key| UnusedKey {
        key: key.index,
        legend: key.legend.clone(),
        cap: key.cap,
    });
    KitUse {
        kit: supply.kit.id.clone(),
        name: supply.kit.name.clone(),
        keys,
        used: keys - unused,
        unused,
        unused_keys: unused_keys.collect(),
    }
}

// ----------------------------------------------------------------------------------- as text

impl fmt::Display for Coverage {
    /// A short report: what is missing first, then what else is not as the layout wants it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Totals { seats, missing, .. } = self.totals;
        write!(f, "{}", self.layout)?;
        if let Some(placement) = &self.placement {
            write!(f, " as placed by '{placement}'")?;
        }
        let caps = seats - missing;
        match missing {
            0 => writeln!(f, ": all {seats} seats have a cap.")?,
            _ => writeln!(f, ": {caps} of {seats} seats have a cap.")?,
        }
        table(f, "Missing", &self.missing)?;
        self.other_caps(f)?;
        table(f, "In no kit, and made up by the placement", &self.filled)?;
        let unused = self
            .kits
            .iter()
            .map(|kit| format!("{} of {} in {}", kit.unused, kit.keys, kit.kit));
        let unused: Vec<_> = unused.collect();
        write!(f, "\nCaps left over: {}.", unused.join(", "))
    }
}

impl Coverage {
    /// The seats whose cap has another row or shape, by what is different.
    fn other_caps(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut kinds: Vec<(String, Vec<&str>)> = Vec::new();
        for seat in &self.seats {
            let Some(WornCap {
                cap,
                from: Some(from),
                ..
            }) = &seat.has
            else {
                continue;
            };
            let row = (cap.row(), seat.needs.row());
            let shape = (cap.shape(), seat.needs.shape());
            let differences = [
                (row.0 != row.1).then(|| format!("{} on {}", row.0, row.1)),
                (shape.0 != shape.1).then(|| format!("{} on {}", shape.0, shape.1)),
            ];
            for difference in differences.into_iter().flatten() {
                let kind = format!("{difference}, from {}", from.kit);
                match kinds.iter_mut().find(|(known, _)| *known == kind) {
                    Some((_, seats)) => seats.push(&seat.seat),
                    None => kinds.push((kind, vec![&seat.seat])),
                }
            }
        }
        if !kinds.is_empty() {
            writeln!(
                f,
                "\nCaps that fit, but with the sculpt or shape of another seat:"
            )?;
        }
        for (kind, seats) in kinds {
            writeln!(f, "  {kind}: {}", seats.join(", "))?;
        }
        Ok(())
    }
}

/// Caps with how many of each, their legends and what they are, below a title.
fn table(f: &mut fmt::Formatter<'_>, title: &str, caps: &[Lacking]) -> fmt::Result {
    if caps.is_empty() {
        return Ok(());
    }
    let legends = caps.iter().map(|cap| {
        let or = cap.or.iter().map(|legend| format!(" or {legend}"));
        format!("{}{}", cap.legend, or.collect::<String>())
    });
    let legends: Vec<String> = legends.collect();
    let width = legends.iter().map(|legend| legend.chars().count()).max();
    let width = width.unwrap_or_default();
    writeln!(f, "\n{title}:")?;
    for (cap, legend) in caps.iter().zip(&legends) {
        write!(f, "  {} x {legend:width$}  {}", cap.count, cap.cap)?;
        if let Some(why) = &cap.not_filled {
            write!(f, ", which cannot be made up: {why}")?;
        }
        writeln!(f)?;
    }
    Ok(())
}
