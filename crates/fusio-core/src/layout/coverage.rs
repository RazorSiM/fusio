//! What a layout's caps say about a keyset's kits: how each seat fares, and what is missing.
//!
//! Whether the kits fit a keyboard is a question for
//! [`place_with_stand_ins`](super::place::place_with_stand_ins). After [`place`](fn@super::place::place),
//! the report is about the caps of a picture, which takes fewer.

use std::fmt;

use serde::Serialize;

use super::model::Seat;
use super::place::{Placed, Supply, Worn};
use super::stand_in::LegendFit;
use crate::profile::spec::CapSpec;
use crate::registry::registry;

registry! {
    /// How a seat fares.
    pub enum SeatStatus ("seat status") {
        /// A kit has the cap that the keyboard was designed with.
        AsDesigned = "as-designed",
        /// A kit has a cap of its size and row, with another legend.
        CouldFit = "could-fit",
        /// A kit has a cap of its size with a legend that it accepts, sculpted for another row.
        WrongRow = "wrong-row",
        /// No kit has a cap for it: the placement makes one up.
        Filled = "filled",
        /// There is no cap for it.
        Missing = "missing",
    }
}

impl SeatStatus {
    /// That of a seat with a cap from a kit.
    pub(super) fn of(fit: LegendFit, has_wrong_row: bool) -> Self {
        match fit {
            _ if has_wrong_row => Self::WrongRow,
            LegendFit::AsDesigned => Self::AsDesigned,
            LegendFit::CouldFit(_) => Self::CouldFit,
        }
    }

    /// Whether a kit has a cap that fits.
    #[must_use]
    pub fn fits(self) -> bool {
        matches!(self, Self::AsDesigned | Self::CouldFit)
    }
}

/// The coverage of a layout: a report for programs as JSON, and for people as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Coverage {
    /// Whether every seat has a cap in its row. One that is made up counts too.
    pub ok: bool,
    /// The layout's name.
    pub layout: String,
    /// The keyset's placement that was looked at. Left out if all kits were, in their order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<String>,
    pub totals: Totals,
    /// What the kits lack, seats that need the same cap together.
    pub missing: Vec<Lacking>,
    /// The caps that are sculpted for another row than their seats, the same ones together.
    pub wrong_row: Vec<Instead>,
    /// The caps with another legend than the keyboard has, the same ones together.
    pub could_fit: Vec<Instead>,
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
    pub as_designed: usize,
    pub could_fit: usize,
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
    /// Whether nobody knows the legend of their keys, see [`Seat::is_unknown`]. A knob needs no cap.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
    /// If the placement makes up caps, why not this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_filled: Option<String>,
}

/// A cap on seats that were designed with another one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Instead {
    /// The legend that the keyboard has there.
    pub legend: String,
    /// The cap that the seats are made for.
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
    pub has: OtherCap,
    /// How many of it.
    pub count: usize,
    /// The seats that have it.
    pub seats: Vec<String>,
    /// Whether nobody knows the legend of their keys, see [`Seat::is_unknown`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
}

/// What seats have in place of the cap that they were designed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OtherCap {
    pub legend: String,
    #[serde(serialize_with = "as_text")]
    pub cap: CapSpec,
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
    /// Whether nobody knows the legend of its key, see [`Seat::is_unknown`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unknown: bool,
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
            unknown: seat.is_unknown(),
            has,
        };
        let worn = placed.caps.iter().map(|worn| {
            let status = match worn.from {
                None => SeatStatus::Filled,
                Some(_) => SeatStatus::of(worn.fit, worn.has_wrong_row()),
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
        let totals = Totals {
            seats: seats.len(),
            as_designed: count(SeatStatus::AsDesigned),
            could_fit: count(SeatStatus::CouldFit),
            wrong_row: count(SeatStatus::WrongRow),
            filled: count(SeatStatus::Filled),
            missing: count(SeatStatus::Missing),
        };
        Self {
            ok: totals.missing == 0 && totals.wrong_row == 0,
            layout: placed.layout.name.clone(),
            placement: placed.placement.map(|placement| placement.name.clone()),
            totals,
            missing: together(lacking),
            wrong_row: instead(&seats, SeatStatus::WrongRow),
            could_fit: instead(&seats, SeatStatus::CouldFit),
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
                unknown: seat.unknown,
                not_filled,
            });
        }
    }
    lacking
}

/// The caps on seats that fare like this, those that are the same on the same kind of seat together.
fn instead(seats: &[SeatReport], status: SeatStatus) -> Vec<Instead> {
    let mut all: Vec<Instead> = Vec::new();
    for seat in seats.iter().filter(|seat| seat.status == status) {
        let Some(worn) = &seat.has else { continue };
        let has = OtherCap {
            legend: worn.legend.clone(),
            cap: worn.cap,
        };
        let legend = seat.accepts.first().unwrap_or(&seat.seat);
        let same = |other: &&mut Instead| {
            other.has == has && other.cap == seat.needs && other.legend == *legend
        };
        if let Some(same) = all.iter_mut().find(same) {
            same.count += 1;
            same.seats.push(seat.seat.clone());
        } else {
            all.push(Instead {
                legend: legend.clone(),
                cap: seat.needs,
                has,
                count: 1,
                seats: vec![seat.seat.clone()],
                unknown: seat.unknown,
            });
        }
    }
    all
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
    /// A short report: what is missing first, then what else is not as the keyboard was designed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.layout)?;
        if let Some(placement) = &self.placement {
            write!(f, " as placed by '{placement}'")?;
        }
        writeln!(f, ": {}.", self.totals)?;
        table(f, "Missing", self.missing.iter().map(Row::from))?;
        let wrong_row = self.wrong_row.iter().map(|instead| Row {
            cap: instead.cap,
            more: format!(", has {}", instead.has.cap),
            ..Row::from(instead)
        });
        table(f, "Wrong row, so not covered", wrong_row)?;
        table(f, "Could fit", self.could_fit.iter().map(Row::from))?;
        self.other_shapes(f)?;
        let filled = self.filled.iter().map(Row::from);
        table(f, "In no kit, and made up by the placement", filled)?;
        let unused = self
            .kits
            .iter()
            .map(|kit| format!("{} of {} in {}", kit.unused, kit.keys, kit.kit));
        let unused: Vec<_> = unused.collect();
        write!(f, "\nCaps left over: {}.", unused.join(", "))
    }
}

impl fmt::Display for Totals {
    /// `57 of 60 seats as designed, 2 could fit, 1 missing`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            seats,
            as_designed,
            could_fit,
            wrong_row,
            filled,
            missing,
        } = *self;
        if as_designed == seats {
            return write!(f, "all {seats} seats as designed");
        }
        write!(f, "{as_designed} of {seats} seats as designed")?;
        let others = [
            (could_fit, "could fit"),
            (wrong_row, "in a wrong row"),
            (filled, "made up"),
            (missing, "missing"),
        ];
        let mut others = others.into_iter().filter(|(count, _)| *count > 0);
        others.try_for_each(|(count, how)| write!(f, ", {count} {how}"))
    }
}

impl Coverage {
    /// The seats as designed whose cap has another shape, by what is different.
    fn other_shapes(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut kinds: Vec<(String, Vec<&str>)> = Vec::new();
        let as_designed = self.seats.iter();
        for seat in as_designed.filter(|seat| seat.status == SeatStatus::AsDesigned) {
            let Some(WornCap {
                cap,
                from: Some(from),
                ..
            }) = &seat.has
            else {
                continue;
            };
            let (has, needs) = (cap.shape(), seat.needs.shape());
            if has == needs {
                continue;
            }
            let kind = format!("{has} on {needs}, from {}", from.kit);
            match kinds.iter_mut().find(|(known, _)| *known == kind) {
                Some((_, seats)) => seats.push(&seat.seat),
                None => kinds.push((kind, vec![&seat.seat])),
            }
        }
        if !kinds.is_empty() {
            writeln!(f, "\nCaps that fit, but with the shape of another seat:")?;
        }
        for (kind, seats) in kinds {
            writeln!(f, "  {kind}: {}", seats.join(", "))?;
        }
        Ok(())
    }
}

/// A line of a table: how many caps, what they print, which they are, and what else there is to say.
struct Row {
    count: usize,
    legend: String,
    cap: CapSpec,
    more: String,
}

impl From<&Lacking> for Row {
    fn from(lacking: &Lacking) -> Self {
        let or = lacking.or.iter().map(|legend| format!(" or {legend}"));
        let why = lacking.not_filled.as_ref();
        let unknown = if lacking.unknown {
            ", as nobody knows the legend"
        } else {
            ""
        };
        Self {
            count: lacking.count,
            legend: format!("{}{}{unknown}", lacking.legend, or.collect::<String>()),
            cap: lacking.cap,
            more: why.map_or_else(String::new, |why| {
                format!(", which cannot be made up: {why}")
            }),
        }
    }
}

impl From<&Instead> for Row {
    fn from(instead: &Instead) -> Self {
        let Instead { legend, has, .. } = instead;
        Self {
            count: instead.count,
            legend: match &has.legend {
                has if has == legend => legend.clone(),
                has if instead.unknown => format!("{has}, nobody knows what the board has"),
                has => format!("{has}, the board has {legend}"),
            },
            cap: has.cap,
            more: String::new(),
        }
    }
}

/// Lines below a title.
fn table(f: &mut fmt::Formatter<'_>, title: &str, rows: impl Iterator<Item = Row>) -> fmt::Result {
    let rows: Vec<Row> = rows.collect();
    let Some(width) = rows.iter().map(|row| row.legend.chars().count()).max() else {
        return Ok(());
    };
    writeln!(f, "\n{title}:")?;
    for row in rows {
        let Row {
            count,
            legend,
            cap,
            more,
        } = row;
        writeln!(f, "  {count} x {legend:width$}  {cap}{more}")?;
    }
    Ok(())
}
