//! Board-first kitting, cap deduplication, kit auto-packing, and board isolation / coverage impact.

use std::collections::{BTreeMap, BTreeSet};

use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::kit::kit::{Key, usual_homing};
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::spec::CapSpec;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{self, KeyEntry, KeysetFile, KitEntry, KitFile, LegendOptions};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::{FusioError, ValidationError};

use crate::compiled::{MissingCap, key_for};
use crate::edit::{Edit, KeyRef, free_name};
use crate::sheet::GAP;
use crate::spatial::{self, KeyAt};

/// A cap identity for kit deduplication: physical cap geometry + canonical legend.
type CapKey = (CapSpec, String);

/// Result of deduplicating a preset kit's keys against an existing keyset.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetDelta {
    /// Keys from the preset not already covered by the existing keyset (cleanly packed).
    pub unique: Vec<KeyEntry>,
    /// Number of caps from the preset already present in the existing keyset.
    pub duplicates: usize,
    /// Total keys in the original preset.
    pub total: usize,
}

/// Result of checking a candidate keyboard layout against an existing keyset.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardDelta {
    pub total_seats: usize,
    pub as_designed: usize,
    pub could_fit: usize,
    pub wrong_row: usize,
    /// Deduplicated missing caps needed to cover every seat of the board as designed.
    pub missing: Vec<MissingCap>,
    /// Ready-to-insert `KeyEntry` values for every missing cap, packed cleanly.
    pub keys_to_add: Vec<KeyEntry>,
}

/// A single generated kit in a board-first plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedKit {
    pub id: String,
    pub name: String,
    pub kit: KitFile,
}

/// Result of planning zero-duplicate kits from a set of target example boards.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardFirstPlan {
    pub kits: Vec<PlannedKit>,
    pub total_caps: usize,
    /// How many duplicate caps were eliminated compared to combining un-deduplicated presets.
    pub deduped_count: usize,
}

/// Coverage change on one placement if a set of keys is moved to another kit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardImpact {
    pub board: String,
    pub before_missing: usize,
    pub after_missing: usize,
    pub before_wrong_row: usize,
    pub after_wrong_row: usize,
    pub before_filled: usize,
    pub after_filled: usize,
    /// Seat IDs that would lose coverage (becoming missing, wrong-row, or filled) if `to_kit` is
    /// not in this board's kit list.
    pub lost_seats: Vec<String>,
}

/// Normalize legend aliases so `Control`/`Ctrl`, `Return`/`Enter`, etc. deduplicate cleanly.
#[must_use]
pub fn canonical_legend(legend: &str) -> &str {
    match legend {
        "Control" => "Ctrl",
        "Return" => "Enter",
        "Del" => "Delete",
        "Ins" => "Insert",
        "PgUp" => "Page Up",
        "PgDn" => "Page Down",
        "PrtSc" => "Print Screen",
        "Break" => "Pause",
        "App" => "Menu",
        other => other,
    }
}

/// Default style for a generated cap based on its legend: `"alpha"` for letters/digits/punctuation
/// and spacebars, `"accent"` for Esc/Enter, `"mod"` for modifiers and navigation.
#[must_use]
pub fn default_style_for(legend: &str, available: &[&str]) -> String {
    let pick = |wanted: &str| {
        if available.contains(&wanted) {
            wanted.to_owned()
        } else {
            available.first().copied().unwrap_or("alpha").to_owned()
        }
    };
    let canon = canonical_legend(legend);
    if matches!(canon, "Esc" | "Enter") && available.contains(&"accent") {
        return "accent".to_owned();
    }
    let is_alpha = canon.chars().count() == 1
        || matches!(
            canon,
            "Space"
                | "Blank"
                | "Num 0"
                | "Num 00"
                | "Num 1"
                | "Num 2"
                | "Num 3"
                | "Num 4"
                | "Num 5"
                | "Num 6"
                | "Num 7"
                | "Num 8"
                | "Num 9"
                | "Num ."
                | "Num +"
                | "Num -"
                | "Num *"
                | "Num /"
        )
        || canon.starts_with("JIS ")
        || canon.starts_with("ISO ");
    if is_alpha { pick("alpha") } else { pick("mod") }
}

/// Build a multiset of `(CapSpec, canonical_legend)` already supplied by `keyset`.
fn existing_supply(keyset: &Keyset) -> BTreeMap<CapKey, usize> {
    let mut supply = BTreeMap::new();
    for (_, key) in keyset.keys() {
        let id = (key.cap, canonical_legend(&key.legend).to_owned());
        *supply.entry(id).or_insert(0) += 1;
    }
    supply
}

/// Compute the cap spec of a `KeyEntry` within a kit.
fn entry_cap(entry: &KeyEntry, profile: ProfileId, options: &LegendOptions) -> Option<CapSpec> {
    CapSpec::new(
        profile,
        entry.row,
        [entry.w, entry.h],
        entry.cap_shape(),
        entry.cap_homing(profile, options),
        entry.window,
    )
    .ok()
}

/// Deduplicate a candidate preset `KitFile` against every cap already present in `existing`.
///
/// Multiplicity is preserved: if `existing` has one `R4 1.25u Alt` and `preset` has two, one is
/// treated as duplicate and the second is kept. Remaining unique keys are cleanly packed from
/// `(0, 0)`.
#[must_use]
pub fn dedupe_preset_keys(existing: &Keyset, preset: &KitFile) -> PresetDelta {
    let mut supply = existing_supply(existing);
    let profile = preset.profile.unwrap_or(existing.profile);
    let mut unique = Vec::new();
    let mut duplicates = 0;

    for entry in &preset.keys {
        if let Some(cap) = entry_cap(entry, profile, &preset.legends) {
            let key = (cap, canonical_legend(&entry.legend).to_owned());
            if let Some(count) = supply.get_mut(&key)
                && *count > 0
            {
                *count -= 1;
                duplicates += 1;
                continue;
            }
        }
        unique.push(entry.clone());
    }

    pack_entries(&mut unique, 0.0);
    PresetDelta {
        total: preset.keys.len(),
        duplicates,
        unique,
    }
}

/// Compute the deduplicated cap delta needed for `layout` against all kits currently in `keyset`.
/// Includes every missing cap and wrong-row cap; if `as_designed` is true, also adds exact-legend
/// caps for seats that only matched a secondary legend in `accepted_legends`.
#[must_use]
pub fn board_delta(keyset: &Keyset, layout: &Layout) -> BoardDelta {
    board_delta_mode(keyset, layout, false)
}

/// Like [`board_delta`], also adding exact-legend caps for `CouldFit` seats so the board reaches
/// 100% as-designed coverage.
#[must_use]
pub fn board_delta_as_designed(keyset: &Keyset, layout: &Layout) -> BoardDelta {
    board_delta_mode(keyset, layout, true)
}

fn board_delta_mode(keyset: &Keyset, layout: &Layout, strict_as_designed: bool) -> BoardDelta {
    let placed = place(keyset, layout, None);
    let cov = Coverage::new(&placed);
    let fit = crate::seats::fit(keyset, &placed).totals;
    let styles: Vec<&str> = keyset.styles.iter().map(|s| s.name.as_str()).collect();
    let options = keyset
        .kits
        .first()
        .map(|k| k.options.clone())
        .unwrap_or_default();

    let mut missing: Vec<MissingCap> = cov.missing.into_iter().map(Into::into).collect();
    // Seats that only received a cap of the wrong sculpt row (or, in strict mode, a fallback
    // legend) also need an exact right-row cap.
    let mut extra_by_cap: BTreeMap<(CapSpec, String), Vec<String>> = BTreeMap::new();
    for seat in &cov.seats {
        let needs_cap = seat.status == fusio_core::layout::coverage::SeatStatus::WrongRow
            || (strict_as_designed
                && seat.status == fusio_core::layout::coverage::SeatStatus::CouldFit);
        if needs_cap {
            let legend = seat.accepts.first().cloned().unwrap_or_default();
            extra_by_cap
                .entry((seat.needs, legend))
                .or_default()
                .push(seat.seat.clone());
        }
    }
    for ((cap, legend), seats) in extra_by_cap {
        if let Some(existing) = missing
            .iter_mut()
            .find(|m| m.cap == cap && canonical_legend(&m.legend) == canonical_legend(&legend))
        {
            existing.count += seats.len();
            existing.seats.extend(seats);
        } else {
            missing.push(MissingCap {
                cap,
                legend,
                count: seats.len(),
                seats,
            });
        }
    }
    let mut keys_to_add = Vec::new();
    for cap in &missing {
        let style = default_style_for(&cap.legend, &styles);
        for _ in 0..cap.count {
            keys_to_add.push(key_for(&cap.cap, &cap.legend, &style, &options, [0.0, 0.0]));
        }
    }
    pack_entries(&mut keys_to_add, 0.0);

    BoardDelta {
        total_seats: cov.totals.seats,
        as_designed: cov.totals.as_designed,
        could_fit: fit.could_fit,
        wrong_row: cov.totals.wrong_row,
        missing,
        keys_to_add,
    }
}

/// Axis-aligned bounding box of a `KeyEntry` accounting for its `rotation_deg` around its center.
#[must_use]
pub fn entry_bounds(entry: &KeyEntry) -> kurbo::Rect {
    let rect = kurbo::Rect::new(entry.x, entry.y, entry.x + entry.w, entry.y + entry.h);
    if entry.rotation_deg == 0.0 {
        return rect;
    }
    let turn = kurbo::Affine::rotate_about(entry.rotation_deg.to_radians(), rect.center());
    let corners = [
        kurbo::Point::new(rect.x0, rect.y0),
        kurbo::Point::new(rect.x1, rect.y0),
        kurbo::Point::new(rect.x1, rect.y1),
        kurbo::Point::new(rect.x0, rect.y1),
    ];
    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for p in corners {
        let q = turn * p;
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    kurbo::Rect::new(x0, y0, x1, y1)
}

/// Pack a slice of keys neatly by sculpt row starting at `start_y` with zero overlaps.
/// Preserves every key property (including `rotation_deg`) and wraps rows cleanly at 15u.
pub fn pack_entries(entries: &mut [KeyEntry], start_y: f64) {
    const MAX_ROW_WIDTH: f64 = 15.0;
    if entries.is_empty() {
        return;
    }
    entries.sort_by(|a, b| {
        row_rank(a.row)
            .cmp(&row_rank(b.row))
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.x.total_cmp(&b.x))
            .then_with(|| a.legend.cmp(&b.legend))
    });

    let mut y = round_grid(start_y);
    let mut x = 0.0;
    let mut row_h = 0.0_f64;
    let mut current_row = entries[0].row;

    for entry in entries.iter_mut() {
        let bbox = entry_bounds(entry);
        let bw = bbox.width();
        let bh = bbox.height();
        let off_x = entry.x - bbox.x0;
        let off_y = entry.y - bbox.y0;
        let new_sculpt = entry.row != current_row;
        let next_x = round_grid(x);
        let wraps = x > 0.0 && next_x + bw > MAX_ROW_WIDTH + 1e-6;
        if new_sculpt || wraps {
            y = round_grid(y + row_h.max(1.0));
            x = 0.0;
            row_h = 0.0;
            current_row = entry.row;
        }
        let place_x = round_grid(x);
        entry.x = ((place_x + off_x) * 1e6).round() / 1e6 + 0.0;
        entry.y = ((y + off_y) * 1e6).round() / 1e6 + 0.0;
        x = place_x + bw;
        row_h = row_h.max(bh);
    }
}

fn row_rank(row: SculptRow) -> u8 {
    match row {
        SculptRow::R0 => 0,
        SculptRow::R1 => 1,
        SculptRow::R2 => 2,
        SculptRow::R3 => 3,
        SculptRow::R4 => 4,
        SculptRow::R5 => 5,
    }
}

fn round_grid(units: f64) -> f64 {
    ((units * 4.0).ceil() / 4.0) + 0.0
}

/// Find a clean non-overlapping sheet origin `[x, y]` for a newly added or empty kit.
#[must_use]
pub fn next_kit_at(keyset: &Keyset) -> [f64; 2] {
    let bottom = keyset
        .kits
        .iter()
        .map(|kit| {
            if kit.keys.is_empty() {
                kit.at.y + 1.0
            } else {
                kit.at.y + kit.bounds().y1
            }
        })
        .fold(0.0_f64, f64::max);
    if keyset.kits.is_empty() {
        [0.0, 0.0]
    } else {
        [0.0, round_grid(bottom + GAP)]
    }
}

/// Create an empty kit edit at a clean sheet position with a unique ID and name.
#[must_use]
pub fn empty_kit_edit(keyset: &Keyset, requested_name: &str) -> (String, Edit) {
    let name = if requested_name.trim().is_empty() {
        "New Kit"
    } else {
        requested_name.trim()
    };
    let taken_ids: Vec<&str> = keyset.kits.iter().map(|k| k.id.as_str()).collect();
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-');
    let fallback = format!("kit-{slug}");
    let base_id = if slug.is_empty() {
        "kit"
    } else if fusio_core::files::unfit(slug).is_some() {
        if fusio_core::files::unfit(&fallback).is_none() {
            &fallback
        } else {
            "kit"
        }
    } else {
        slug
    };
    let id = free_name(base_id, "-", taken_ids);
    let taken_names: Vec<&str> = keyset.kits.iter().map(|k| k.name.as_str()).collect();
    let display = free_name(name, " ", taken_names);
    let kit = KitFile {
        name: display,
        keys: Vec::new(),
        ..KitFile::default()
    };
    let at = next_kit_at(keyset);
    (id.clone(), Edit::AddKit { id, kit, at })
}

/// Choose the cleanest primary starter preset for a set of selected target boards.
fn primary_preset(boards: &[ExampleBoard]) -> KitPreset {
    if boards.iter().any(|b| {
        matches!(
            b,
            ExampleBoard::FullAnsi | ExampleBoard::TklAnsi | ExampleBoard::SeventyFiveAnsi
        )
    }) {
        return KitPreset::TklBase;
    }
    if boards.contains(&ExampleBoard::AliceArrowsIso) {
        return KitPreset::Iso;
    }
    if boards.iter().any(|b| {
        matches!(
            b,
            ExampleBoard::SixtyFiveAnsi | ExampleBoard::Alice | ExampleBoard::AliceArrows
        )
    }) {
        return KitPreset::SixtyFive;
    }
    if boards.contains(&ExampleBoard::Hhkb7u) {
        return KitPreset::Hhkb;
    }
    if boards.contains(&ExampleBoard::SixtyAnsi) {
        return KitPreset::TklBase;
    }
    if boards.contains(&ExampleBoard::Ortho4x12) {
        return KitPreset::Forty;
    }
    if boards.contains(&ExampleBoard::FortyStaggered) {
        return KitPreset::FortyStaggered;
    }
    KitPreset::Forty
}

/// Short kit id & display name for a secondary board's delta kit.
fn board_kit_label(board: ExampleBoard) -> (&'static str, &'static str) {
    match board {
        ExampleBoard::FullAnsi => ("numpad", "Numpad"),
        ExampleBoard::TklAnsi => ("tkl", "TKL Extras"),
        ExampleBoard::SeventyFiveAnsi => ("75", "75% Extras"),
        ExampleBoard::SixtyFiveAnsi => ("65", "65% Extras"),
        ExampleBoard::SixtyAnsi => ("60", "60% Extras"),
        ExampleBoard::Hhkb7u => ("hhkb", "HHKB"),
        ExampleBoard::Ortho4x12 => ("ortho", "40% Ortho"),
        ExampleBoard::FortyStaggered => ("forty", "40% Staggered"),
        ExampleBoard::Alice | ExampleBoard::AliceArrows => ("alice", "Alice"),
        ExampleBoard::AliceArrowsIso => ("alice-iso", "Alice ISO"),
        ExampleBoard::Split3x6 => ("split", "Split"),
    }
}

/// Plan a zero-duplicate set of kits that achieves 100% as-designed coverage for every selected
/// `ExampleBoard`.
///
/// Selecting overlapping boards (e.g. TKL + 65% + Alice) produces one `base` kit plus only the
/// unique delta caps for each additional board — never duplicate alphas or modifiers.
pub fn build_board_first_kits(
    boards: &[ExampleBoard],
    rows: Rows,
    modifiers: ModifierForm,
    script: Option<Script>,
) -> Result<BoardFirstPlan, FusioError> {
    if boards.is_empty() {
        return Ok(BoardFirstPlan {
            kits: Vec::new(),
            total_caps: 0,
            deduped_count: 0,
        });
    }

    let options = LegendOptions {
        mods: modifiers,
        script,
        ..LegendOptions::default()
    };

    // Start with the single best-fitting primary preset as `base`.
    let primary = primary_preset(boards);
    let mut base_kit = primary.kit_of(rows);
    "Base".clone_into(&mut base_kit.name);
    base_kit.legends = options.clone();

    let mut planned = vec![PlannedKit {
        id: "base".to_owned(),
        name: "Base".to_owned(),
        kit: base_kit,
    }];

    // Build an in-memory keyset to evaluate real `fusio-core` coverage incrementally.
    let template = ProjectTemplate::Minimal.files("Plan", rows)?;
    let mut problems = ValidationError::new();
    let base_keyset: KeysetFile = template
        .iter()
        .find(|(file, _)| file == KEYSET_FILE)
        .and_then(|(file, text)| schema::read(text, file, &mut problems))
        .ok_or(problems)?;

    let mut deduped_count = 0usize;
    let mut seen_boards = BTreeSet::new();
    for &board in boards {
        if !seen_boards.insert(board) {
            continue;
        }
        let keyset = load_planned(&base_keyset, &planned)?;
        let layout = Layout::new(&board.layout(), board.as_str(), rows)?;
        let delta = board_delta_as_designed(&keyset, &layout);
        deduped_count += delta.as_designed;
        if delta.keys_to_add.is_empty() {
            continue;
        }
        let (wanted_id, wanted_name) = board_kit_label(board);
        // Merge into an existing delta kit if one has the same id (e.g. Alice + AliceArrows).
        if let Some(existing) = planned.iter_mut().find(|k| k.id == wanted_id) {
            existing.kit.keys.extend(delta.keys_to_add);
            pack_entries(&mut existing.kit.keys, 0.0);
        } else {
            let mut kit = KitFile {
                name: wanted_name.to_owned(),
                legends: options.clone(),
                keys: delta.keys_to_add,
                ..KitFile::default()
            };
            // Ensure homing matches kit options cleanly.
            for entry in &mut kit.keys {
                let usual = usual_homing(rows.profile, &entry.legend, entry.cap_shape(), &options);
                if entry.homing.map(Option::from) == Some(usual) {
                    entry.homing = None;
                }
            }
            planned.push(PlannedKit {
                id: wanted_id.to_owned(),
                name: wanted_name.to_owned(),
                kit,
            });
        }
    }

    let total_caps = planned.iter().map(|k| k.kit.keys.len()).sum();
    Ok(BoardFirstPlan {
        kits: planned,
        total_caps,
        deduped_count,
    })
}

fn load_planned(base: &KeysetFile, planned: &[PlannedKit]) -> Result<Keyset, FusioError> {
    let mut keyset = base.clone();
    keyset.kits = planned
        .iter()
        .enumerate()
        .map(|(i, kit)| KitEntry {
            kit: kit.id.clone(),
            at: [0.0, (i as f64) * 10.0],
        })
        .collect();
    let mut memory = MemoryFiles::default();
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(&keyset)?);
    for kit in planned {
        memory
            .files
            .insert(format!("kits/{}.json", kit.id), schema::write(&kit.kit)?);
    }
    let loaded = Keyset::load_draft(std::path::Path::new("."), &memory);
    loaded.keyset.ok_or_else(|| {
        ValidationError {
            diagnostics: loaded.diagnostics,
        }
        .into()
    })
}

/// Find every cap in `keyset` that is used by placement `target_board` and by **no other**
/// placement in `keyset.placements` (for "Isolate by board", e.g. Alice-only caps).
#[must_use]
pub fn isolate_by_board(keyset: &Keyset, target_board: &str) -> Vec<KeyAt> {
    let mut by_board: BTreeMap<&str, BTreeSet<KeyAt>> = BTreeMap::new();
    for placement in &keyset.placements {
        let Ok(layout) = Layout::for_placement(placement, keyset.rows()) else {
            continue;
        };
        let placed = place(keyset, &layout, Some(placement));
        let mut used = BTreeSet::new();
        for worn in &placed.caps {
            if let Some((kit, key)) = worn.from
                && let Some(kit_idx) = keyset.kits.iter().position(|k| k.id == kit.id)
                && let Some(key_idx) = keyset.kits[kit_idx]
                    .keys
                    .iter()
                    .position(|k| std::ptr::eq(k, key))
            {
                used.insert(KeyAt {
                    kit: kit_idx,
                    key: key_idx,
                });
            }
        }
        by_board.insert(placement.name.as_str(), used);
    }
    let Some(target) = by_board.get(target_board) else {
        return Vec::new();
    };
    let others: BTreeSet<KeyAt> = by_board
        .iter()
        .filter(|(name, _)| **name != target_board)
        .flat_map(|(_, keys)| keys.iter().copied())
        .collect();
    target.difference(&others).copied().collect()
}

/// Compute the live per-board coverage impact of moving `keys` from their current kit(s) into
/// `to_kit`. Boards whose kit list does not include `to_kit` will report any seats that would
/// lose coverage.
#[must_use]
pub fn move_impact(keyset: &Keyset, keys: &[KeyAt], to_kit: &str) -> Vec<BoardImpact> {
    let moved_refs: BTreeSet<KeyRef> = keys
        .iter()
        .filter(|at| spatial::has(keyset, **at))
        .map(|at| at.in_file(keyset))
        .collect();
    if moved_refs.is_empty() {
        return Vec::new();
    }

    // Build a lightweight simulated copy of `keyset` with those keys relocated to `to_kit`.
    let mut after = keyset.clone();
    let to_idx = after.kits.iter().position(|k| k.id == to_kit);
    let mut extracted: Vec<Key> = Vec::new();
    for kit in &mut after.kits {
        let kit_id = kit.id.clone();
        if kit_id == to_kit {
            continue;
        }
        let mut kept = Vec::with_capacity(kit.keys.len());
        for key in std::mem::take(&mut kit.keys) {
            let r = KeyRef {
                kit: kit_id.clone(),
                key: key.index,
            };
            if moved_refs.contains(&r) {
                extracted.push(key);
            } else {
                kept.push(key);
            }
        }
        kit.keys = kept;
    }
    if let Some(idx) = to_idx {
        after.kits[idx].keys.extend(extracted);
    }

    let mut impacts = Vec::new();
    for (before_p, after_p) in keyset.placements.iter().zip(&after.placements) {
        let Ok(layout) = Layout::for_placement(before_p, keyset.rows()) else {
            continue;
        };
        let before_cov = Coverage::new(&place(keyset, &layout, Some(before_p)));
        let after_cov = Coverage::new(&place(&after, &layout, Some(after_p)));
        let regressed = after_cov.totals.missing > before_cov.totals.missing
            || after_cov.totals.wrong_row > before_cov.totals.wrong_row
            || after_cov.totals.filled > before_cov.totals.filled;
        if regressed {
            use fusio_core::layout::coverage::SeatStatus;
            let is_degraded = |s: SeatStatus| {
                matches!(
                    s,
                    SeatStatus::Missing | SeatStatus::WrongRow | SeatStatus::Filled
                )
            };
            let before_bad: BTreeSet<&str> = before_cov
                .seats
                .iter()
                .filter(|s| is_degraded(s.status))
                .map(|s| s.seat.as_str())
                .collect();
            let lost_seats: Vec<String> = after_cov
                .seats
                .iter()
                .filter(|s| is_degraded(s.status) && !before_bad.contains(s.seat.as_str()))
                .map(|s| s.seat.clone())
                .collect();
            impacts.push(BoardImpact {
                board: before_p.name.clone(),
                before_missing: before_cov.totals.missing,
                after_missing: after_cov.totals.missing,
                before_wrong_row: before_cov.totals.wrong_row,
                after_wrong_row: after_cov.totals.wrong_row,
                before_filled: before_cov.totals.filled,
                after_filled: after_cov.totals.filled,
                lost_seats,
            });
        }
    }
    impacts
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn demo() -> Keyset {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
        Keyset::load(&folder).unwrap()
    }

    #[test]
    fn board_first_tkl_plus_65_plus_alice_has_zero_duplicates_and_full_coverage() {
        let boards = [
            ExampleBoard::TklAnsi,
            ExampleBoard::SixtyFiveAnsi,
            ExampleBoard::Alice,
        ];
        let rows = Rows::from(ProfileId::Cherry);
        let plan = build_board_first_kits(&boards, rows, ModifierForm::Text, None).unwrap();
        assert!(plan.deduped_count > 100, "{plan:?}");

        // Verify zero duplicate alphas across all generated kits.
        let mut a_count = 0usize;
        for kit in &plan.kits {
            a_count += kit.kit.keys.iter().filter(|k| k.legend == "A").count();
        }
        assert_eq!(a_count, 1, "alphas must never be duplicated across kits");

        // Verify 100% as-designed coverage on every selected board.
        let template = ProjectTemplate::Minimal.files("Plan", rows).unwrap();
        let mut problems = ValidationError::new();
        let base_keyset: KeysetFile = template
            .iter()
            .find(|(file, _)| file == KEYSET_FILE)
            .and_then(|(file, text)| schema::read(text, file, &mut problems))
            .unwrap();
        let loaded = load_planned(&base_keyset, &plan.kits).unwrap();
        for board in boards {
            let layout = Layout::new(&board.layout(), board.as_str(), rows).unwrap();
            let cov = Coverage::new(&place(&loaded, &layout, None));
            assert_eq!(cov.totals.missing, 0, "{board:?} missing caps");
            assert_eq!(cov.totals.wrong_row, 0, "{board:?} wrong row caps");
            assert_eq!(
                cov.totals.as_designed, cov.totals.seats,
                "{board:?} not 100% as-designed"
            );
        }

        // Even selecting all 12 example boards at once yields zero duplicate alphas and 100% coverage.
        let all_plan =
            build_board_first_kits(ExampleBoard::ALL, rows, ModifierForm::Text, None).unwrap();
        let a_total: usize = all_plan
            .kits
            .iter()
            .map(|k| k.kit.keys.iter().filter(|e| e.legend == "A").count())
            .sum();
        assert_eq!(a_total, 1, "even all 12 boards must not duplicate alphas");
        let loaded_all = load_planned(&base_keyset, &all_plan.kits).unwrap();
        for &board in ExampleBoard::ALL {
            let layout = Layout::new(&board.layout(), board.as_str(), rows).unwrap();
            let cov = Coverage::new(&place(&loaded_all, &layout, None));
            assert_eq!(cov.totals.missing, 0, "{board:?} missing");
            assert_eq!(cov.totals.wrong_row, 0, "{board:?} wrong row");
        }
    }

    #[test]
    fn dedupe_preset_keys_removes_existing_caps_and_keeps_unique_ones() {
        let keyset = demo();
        let rows = keyset.rows();
        let sixty_five = KitPreset::SixtyFive.kit_of(rows);
        let delta = dedupe_preset_keys(&keyset, &sixty_five);
        assert!(delta.duplicates > 50, "most 65% caps exist in demo");
        assert!(
            delta.unique.len() < sixty_five.keys.len(),
            "duplicates were stripped"
        );
        assert_eq!(delta.unique.len() + delta.duplicates, delta.total);
    }

    #[test]
    fn isolate_by_board_and_move_impact_detect_exclusive_caps_and_lost_coverage() {
        let mut keyset = demo();
        // Add an Alice placement alongside demo's hhkb placement.
        let mut alice_p = keyset.placements[0].clone();
        alice_p.name = "alice".to_owned();
        alice_p.layout = fusio_core::kit::keyset::PlacementLayout::Example(ExampleBoard::Alice);
        keyset.placements.push(alice_p);

        let hhkb_only = isolate_by_board(&keyset, "hhkb");
        assert!(!hhkb_only.is_empty(), "HHKB has exclusive caps vs Alice");
        // Moving HHKB's exclusive caps to a non-included kit reports coverage loss on hhkb.
        let impacts = move_impact(&keyset, &hhkb_only, "nonexistent-kit");
        assert!(
            impacts
                .iter()
                .any(|i| i.board == "hhkb" && i.after_missing > i.before_missing),
            "{impacts:?}"
        );
    }

    #[test]
    fn pack_entries_handles_non_quarter_widths_and_rotated_keys_without_overlap() {
        let mut a = KeyEntry::new(0.0, 0.0, SculptRow::R3, "alpha", "A");
        a.w = 1.1;
        let mut b = KeyEntry::new(0.0, 0.0, SculptRow::R3, "alpha", "B");
        b.w = 1.1;
        let mut c = KeyEntry::new(0.0, 0.0, SculptRow::R3, "alpha", "C");
        c.w = 2.0;
        c.rotation_deg = 15.0;
        let d = KeyEntry::new(0.0, 0.0, SculptRow::R3, "alpha", "D");
        let mut entries = vec![a, b, c, d];
        pack_entries(&mut entries, 0.0);
        for (i, first) in entries.iter().enumerate() {
            let a = entry_bounds(first);
            for (j, second) in entries.iter().enumerate().skip(i + 1) {
                let b = entry_bounds(second);
                let overlap_x = a.x0 < b.x1 - 0.001 && a.x1 > b.x0 + 0.001;
                let overlap_y = a.y0 < b.y1 - 0.001 && a.y1 > b.y0 + 0.001;
                assert!(
                    !(overlap_x && overlap_y),
                    "entries {i} ({a:?}) and {j} ({b:?}) overlap"
                );
            }
        }
    }

    #[test]
    fn empty_kit_edit_sanitises_reserved_device_names() {
        let keyset = demo();
        let (id, edit) = empty_kit_edit(&keyset, "CON");
        assert!(
            fusio_core::files::unfit(&id).is_none(),
            "reserved filename should be prefixed: {id}"
        );
        assert!(matches!(edit, Edit::AddKit { .. }));
    }
}
