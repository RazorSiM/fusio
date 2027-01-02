//! Board-first kitting, cap deduplication, kit auto-packing, and board isolation / coverage impact.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use kurbo::Rect;

pub use fusio_core::kit::compose::{
    ComposeOptions, ComposeResult, ComposeTarget, KeyCategory, classify_category, compose_kit,
    default_style_for_cap, existing_supply,
};
use fusio_core::kit::compose::{is_f_row_legend, is_named_punctuation, is_numpad_legend};
use fusio_core::kit::iso::{
    ISO_SEATS, IsoKitOptions, IsoMods, IsoSeat, ResolvedLocale, build_iso_kit, iso_seat,
};
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::kit::kit::{Key, usual_homing};
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::{Coverage, SeatStatus};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::spec::CapSpec;
use fusio_core::profile::{CapShape, Homing, ProfileId, SculptRow};
use fusio_core::schema::{
    self, KeyEntry, KeyboardCameras, KeysetFile, KitEntry, KitFile, LayoutRef, LegendOptions,
    LocaleRef, NameMap, Placement,
};
use fusio_core::surface::legends::standard::{KeySpec, own_name, parse_key_spec};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::{FusioError, ValidationError};

use crate::compiled::{MissingCap, key_for};
use crate::draft::ProjectDraft;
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
    /// Exact incremental cap count contributed by each selected board (sums to `total_caps`).
    pub per_board_added: BTreeMap<ExampleBoard, usize>,
}

/// Precomputed board-usage partition for fast UI rendering (`Isolate by board`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardUsage {
    /// Caps used by two or more placements.
    pub shared_core: Vec<KeyAt>,
    /// Per-placement exclusive caps `(placement_name, keys)` in placement order.
    pub board_only: Vec<(String, Vec<KeyAt>)>,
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
    pub before_as_designed: usize,
    pub after_as_designed: usize,
    /// Seat IDs that would lose coverage (becoming missing, wrong-row, filled, or stand-in) if
    /// `to_kit` is not in this board's kit list.
    pub lost_seats: Vec<String>,
}

impl BoardImpact {
    /// Whether this placement loses coverage quality unless the destination kit is added to it.
    #[must_use]
    pub fn regressed(&self) -> bool {
        let before_unfilled = self.before_missing + self.before_filled;
        let after_unfilled = self.after_missing + self.after_filled;
        let before_bad = before_unfilled + self.before_wrong_row;
        let after_bad = after_unfilled + self.after_wrong_row;
        self.after_missing > self.before_missing
            || after_unfilled > before_unfilled
            || after_bad > before_bad
            || self.after_as_designed < self.before_as_designed
            || !self.lost_seats.is_empty()
    }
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
    fusio_core::kit::compose::default_style_for(legend, available)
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
    ((units * 4.0 - 1e-9).ceil() / 4.0) + 0.0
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

/// Derive a valid, collision-free `(id, display_name)` for a new kit, sanitizing both against
/// `files::unfit` and `"Overview"` camera collisions (when a keyset has no explicit `cameras`).
fn sanitize_kit_id_and_name(
    keyset: &Keyset,
    requested: &str,
    default_id: &str,
    default_name: &str,
) -> (String, String) {
    let name = if requested.trim().is_empty() {
        default_name
    } else {
        requested.trim()
    };
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let fallback = format!("{default_id}-{slug}");
    let base_id = if slug.is_empty() {
        default_id
    } else if fusio_core::files::unfit(slug).is_some() {
        if fusio_core::files::unfit(&fallback).is_none() {
            &fallback
        } else {
            default_id
        }
    } else {
        slug
    };
    let taken_ids: Vec<&str> = keyset.kits.iter().map(|k| k.id.as_str()).collect();
    let id = free_name(base_id, "-", taken_ids);
    let safe_name =
        if fusio_core::files::unfit(name).is_some() || name.eq_ignore_ascii_case("Overview") {
            if !slug.is_empty()
                && fusio_core::files::unfit(slug).is_none()
                && !slug.eq_ignore_ascii_case("Overview")
            {
                slug
            } else if !slug.is_empty()
                && fusio_core::files::unfit(&fallback).is_none()
                && !fallback.eq_ignore_ascii_case("Overview")
            {
                &fallback
            } else {
                default_name
            }
        } else {
            name
        };
    let taken_names: Vec<&str> = keyset.kits.iter().map(|k| k.name.as_str()).collect();
    let display = free_name(safe_name, " ", taken_names);
    (id, display)
}

/// Create an empty kit edit at a clean sheet position with a unique ID and name.
#[must_use]
pub fn empty_kit_edit(keyset: &Keyset, requested_name: &str) -> (String, Edit) {
    let (id, display) = sanitize_kit_id_and_name(keyset, requested_name, "kit", "New Kit");
    let kit = KitFile {
        name: display,
        legends: keyset
            .kits
            .first()
            .map(|k| k.options.clone())
            .unwrap_or_default(),
        keys: Vec::new(),
        ..KitFile::default()
    };
    let at = next_kit_at(keyset);
    (id.clone(), Edit::AddKit { id, kit, at })
}

/// Functional keycap group inferred from a cap's legend ID and shape (independent of its style).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyGroup {
    Alphas,
    Numbers,
    Punctuation,
    Modifiers,
    Spacebars,
    FRow,
    Numpad,
}

impl KeyGroup {
    pub const ALL: [Self; 7] = [
        Self::Alphas,
        Self::Numbers,
        Self::Punctuation,
        Self::Modifiers,
        Self::Spacebars,
        Self::FRow,
        Self::Numpad,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Alphas => "Alphas",
            Self::Numbers => "Numbers",
            Self::Punctuation => "Punctuation",
            Self::Modifiers => "Modifiers",
            Self::Spacebars => "Spacebars",
            Self::FRow => "F row",
            Self::Numpad => "Numpad",
        }
    }
}

/// Classify a keycap legend and physical shape into its functional group.
#[must_use]
pub fn classify_key(legend: &str, shape: CapShape) -> KeyGroup {
    let own = own_name(legend.trim());
    let lower = own.to_ascii_lowercase();
    if own.eq_ignore_ascii_case("Space") || shape == CapShape::Convex {
        return KeyGroup::Spacebars;
    }
    if is_numpad_legend(&lower) {
        return KeyGroup::Numpad;
    }
    if is_f_row_legend(own) {
        return KeyGroup::FRow;
    }
    let mut chars = own.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        if ch.is_alphabetic() {
            return KeyGroup::Alphas;
        }
        if ch.is_ascii_digit() || matches!(ch, '²' | '³' | '¹') {
            return KeyGroup::Numbers;
        }
        if ch.is_ascii_punctuation() || !ch.is_whitespace() {
            return KeyGroup::Punctuation;
        }
    }
    if let Some(spec) = parse_key_spec(own) {
        return match spec {
            KeySpec::Letter(_) | KeySpec::LetterAltGr { .. } => KeyGroup::Alphas,
            KeySpec::Key {
                character, shifted, ..
            } => {
                if character.is_ascii_digit()
                    || shifted.is_some_and(|c| c.is_ascii_digit())
                    || matches!(character, '²' | '³' | '¹')
                {
                    KeyGroup::Numbers
                } else {
                    KeyGroup::Punctuation
                }
            }
        };
    }
    if is_named_punctuation(&lower) {
        return KeyGroup::Punctuation;
    }
    KeyGroup::Modifiers
}

/// Classify a plain-shaped keycap legend into its functional group.
#[must_use]
pub fn classify_legend(legend: &str) -> KeyGroup {
    classify_key(legend, CapShape::Plain)
}

/// Non-empty functional groups in `kit`, in display order, with the key indices belonging to each.
#[must_use]
pub fn kit_groups(kit: &fusio_core::kit::kit::Kit) -> Vec<(KeyGroup, Vec<usize>)> {
    let mut buckets: BTreeMap<KeyGroup, Vec<usize>> = BTreeMap::new();
    for (idx, key) in kit.keys.iter().enumerate() {
        buckets
            .entry(classify_key(&key.legend, key.cap.shape()))
            .or_default()
            .push(idx);
    }
    KeyGroup::ALL
        .into_iter()
        .filter_map(|group| {
            let indices = buckets.remove(&group)?;
            (!indices.is_empty()).then_some((group, indices))
        })
        .collect()
}

/// If `selected` (sorted key indices within `kit`) equals one exact non-empty group, return it.
#[must_use]
pub fn matching_group(kit: &fusio_core::kit::kit::Kit, selected: &[usize]) -> Option<KeyGroup> {
    if selected.is_empty() {
        return None;
    }
    kit_groups(kit)
        .into_iter()
        .find_map(|(group, indices)| (indices == selected).then_some(group))
}

/// Shift kits positioned below `grown_id` downward in `draft` so growing `grown_id` never creates
/// cross-kit sheet overlaps (`overlapping-kits`).
pub fn push_kits_below(draft: &mut ProjectDraft, grown_id: &str) {
    let Some(keyset) = draft.keyset.as_mut().map(std::sync::Arc::make_mut) else {
        return;
    };
    let mut boxes: Vec<(String, [f64; 4])> = keyset
        .kits
        .iter()
        .map(|entry| {
            let b = draft
                .kits
                .get(&entry.kit)
                .map_or([entry.at[0], entry.at[1], entry.at[0], entry.at[1]], |k| {
                    kit_file_sheet_box(k, entry.at)
                });
            (entry.kit.clone(), b)
        })
        .collect();

    let shifts = compute_cascade_shifts(&mut boxes, grown_id);
    for (id, dy) in shifts {
        if let Some(entry) = keyset.kits.iter_mut().find(|k| k.kit == id) {
            entry.at[1] = round_grid(entry.at[1] + dy);
        }
    }
}

/// Compute `Edit::MoveKit` shifts needed when appending keys into `grown_id` expands its local
/// bounding box to `new_bounds`.
#[must_use]
pub fn kit_shifts_for_growth(keyset: &Keyset, grown_id: &str, new_bounds: Rect) -> Vec<Edit> {
    let mut boxes: Vec<(String, [f64; 4])> = keyset
        .kits
        .iter()
        .map(|kit| {
            let b = kit.bounds();
            let (mut x0, mut y0, mut x1, mut y1) = if kit.keys.is_empty() {
                (kit.at.x, kit.at.y, kit.at.x + 1.0, kit.at.y + 1.0)
            } else {
                (
                    kit.at.x + b.x0,
                    kit.at.y + b.y0,
                    kit.at.x + b.x1,
                    kit.at.y + b.y1,
                )
            };
            if kit.id == grown_id {
                if kit.keys.is_empty() {
                    x0 = kit.at.x + new_bounds.x0;
                    y0 = kit.at.y + new_bounds.y0;
                    x1 = kit.at.x + new_bounds.x1;
                    y1 = kit.at.y + new_bounds.y1;
                } else {
                    x0 = x0.min(kit.at.x + new_bounds.x0);
                    y0 = y0.min(kit.at.y + new_bounds.y0);
                    x1 = x1.max(kit.at.x + new_bounds.x1);
                    y1 = y1.max(kit.at.y + new_bounds.y1);
                }
            }
            (kit.id.clone(), [x0, y0, x1, y1])
        })
        .collect();

    let shifts = compute_cascade_shifts(&mut boxes, grown_id);
    shifts
        .into_iter()
        .filter_map(|(id, dy)| {
            let kit = keyset.kit(&id)?;
            Some(Edit::MoveKit {
                id,
                at: [kit.at.x, round_grid(kit.at.y + dy)],
            })
        })
        .collect()
}

fn kit_file_sheet_box(kit: &KitFile, at: [f64; 2]) -> [f64; 4] {
    let Some(first) = kit.keys.first() else {
        return [at[0], at[1], at[0] + 1.0, at[1] + 1.0];
    };
    let mut b = entry_bounds(first);
    for key in &kit.keys[1..] {
        b = b.union(entry_bounds(key));
    }
    [at[0] + b.x0, at[1] + b.y0, at[0] + b.x1, at[1] + b.y1]
}

fn compute_cascade_shifts(boxes: &mut [(String, [f64; 4])], root: &str) -> Vec<(String, f64)> {
    let mut total_dy: BTreeMap<String, f64> = BTreeMap::new();
    let mut queue = vec![root.to_owned()];
    while let Some(current) = queue.pop() {
        let Some(curr_box) = boxes.iter().find(|(id, _)| id == &current).map(|(_, b)| *b) else {
            continue;
        };
        let [gx0, gy0, gx1, gy1] = curr_box;
        for (other_id, other_box) in boxes.iter_mut() {
            if other_id == &current {
                continue;
            }
            let [ox0, oy0, ox1, oy1] = *other_box;
            let horiz_overlap = ox0 < gx1 + GAP - 0.01 && ox1 > gx0 - GAP + 0.01;
            let vert_overlap = oy1 > gy0 + 0.01 && oy0 < gy1 + GAP - 0.01;
            if horiz_overlap && vert_overlap {
                let needed = round_grid((gy1 + GAP) - oy0);
                if needed > 0.0 {
                    *other_box = [ox0, oy0 + needed, ox1, oy1 + needed];
                    *total_dy.entry(other_id.clone()).or_insert(0.0) += needed;
                    queue.push(other_id.clone());
                }
            }
        }
    }
    total_dy.into_iter().collect()
}

/// Short kit id & display name for a secondary board's delta kit.
fn board_kit_label(board: ExampleBoard) -> (&'static str, &'static str) {
    match board {
        ExampleBoard::FullAnsi | ExampleBoard::Numpad => ("numpad", "Numpad"),
        ExampleBoard::FullIso => ("full-iso", "Full ISO"),
        ExampleBoard::Compact1800 => ("1800", "1800 Compact"),
        ExampleBoard::Compact1800Iso => ("1800-iso", "1800 ISO"),
        ExampleBoard::Compact1800Southpaw => ("1800-southpaw", "1800 Southpaw"),
        ExampleBoard::NinetySixAnsi => ("96", "96% Compact"),
        ExampleBoard::TklAnsi => ("tkl", "TKL Extras"),
        ExampleBoard::TklIso => ("iso", "ISO"),
        ExampleBoard::TklTsangan => ("tsangan", "Tsangan"),
        ExampleBoard::TklWkl => ("tkl-wkl", "TKL WKL"),
        ExampleBoard::TklF13Ansi => ("tkl-f13", "TKL F13"),
        ExampleBoard::TklF13Wkl => ("tkl-f13-wkl", "TKL F13 WKL"),
        ExampleBoard::TklF13Iso => ("tkl-f13-iso", "TKL F13 ISO"),
        ExampleBoard::TklFrl => ("tkl-frl", "TKL FRL"),
        ExampleBoard::SeventyFiveAnsi => ("75", "75% Extras"),
        ExampleBoard::SeventyFiveIso => ("75-iso", "75% ISO"),
        ExampleBoard::SeventyFiveCompact => ("75-compact", "75% Compact"),
        ExampleBoard::SeventyFiveWkl => ("75-wkl", "75% WKL"),
        ExampleBoard::SixtyFiveAnsi => ("65", "65% Extras"),
        ExampleBoard::SixtyFiveIso => ("65-iso", "65% ISO"),
        ExampleBoard::SixtyFiveAnsiCompact => ("65-compact", "65% Compact"),
        ExampleBoard::SixtyFiveTsangan => ("65-tsangan", "65% Tsangan"),
        ExampleBoard::SixtyFiveWkl => ("65-wkl", "65% WKL"),
        ExampleBoard::SixtyFiveSplitBs => ("65-split-bs", "65% Split BS"),
        ExampleBoard::SixtyFiveXt => ("65-xt", "65% XT"),
        ExampleBoard::SixtyAnsi => ("60", "60% Extras"),
        ExampleBoard::SixtyIso => ("60-iso", "60% ISO"),
        ExampleBoard::SixtyIsoTsangan => ("60-iso-tsangan", "60% ISO Tsangan"),
        ExampleBoard::SixtyTsangan => ("60-tsangan", "60% Tsangan"),
        ExampleBoard::SixtyWkl => ("60-wkl", "60% WKL"),
        ExampleBoard::SixtyAnsiSplit => ("60-split", "60% Split"),
        ExampleBoard::SixtyAnsiArrows => ("60-arrows", "60% Arrows"),
        ExampleBoard::Sixty2uShift => ("60-2u-shift", "60% 2u Shift"),
        ExampleBoard::SixtySplitSpace => ("60-split-space", "60% Split Space"),
        ExampleBoard::SixtySplit7u => ("60-split-7u", "60% Split 7u"),
        ExampleBoard::Hhkb7u => ("hhkb", "HHKB"),
        ExampleBoard::Ortho4x12 => ("ortho", "40% Ortho"),
        ExampleBoard::Ortho4x12Grid => ("ortho-grid", "40% Ortho Grid"),
        ExampleBoard::Ortho4x122x2u => ("ortho-2x2u", "40% Ortho 2x2u"),
        ExampleBoard::Ortho5x12 => ("ortho-5x12", "50% Ortho"),
        ExampleBoard::Ortho5x12Grid => ("ortho-5x12-grid", "50% Ortho Grid"),
        ExampleBoard::Ortho5x15 => ("ortho-5x15", "60% Ortho 5x15"),
        ExampleBoard::FortyStaggered => ("forty", "40% Staggered"),
        ExampleBoard::FortySplitSpace => ("forty-split", "40% Split Space"),
        ExampleBoard::Forty12uSplit => ("40-12u-split", "40% 12u Split"),
        ExampleBoard::Forty13u3u => ("40-13u-3u", "40% 13u 3u"),
        ExampleBoard::FortyFive13uArrows => ("45-13u-arrows", "45% 13u Arrows"),
        ExampleBoard::ThirtyFive10uStaggered => ("35-10u", "35% 10u"),
        ExampleBoard::Alice | ExampleBoard::AliceArrows => ("alice", "Alice"),
        ExampleBoard::AliceSplitBs => ("alice-split-bs", "Alice Split BS"),
        ExampleBoard::Alice75 => ("alice-75", "Alice 75"),
        ExampleBoard::AliceArrowsIso => ("alice-iso", "Alice ISO"),
        ExampleBoard::ErgoUnibody3x6 => ("ergo-3x6", "Ergo 3x6"),
        ExampleBoard::ErgoUnibody4x6 => ("ergo-4x6", "Ergo 4x6"),
        ExampleBoard::Split3x6 => ("split", "Split"),
        ExampleBoard::Split3x5 => ("split-3x5", "Split 3x5"),
        ExampleBoard::Split4x6 => ("split-4x6", "Split 4x6"),
        ExampleBoard::Split4x6Splay => ("split-4x6-splay", "Split 4x6 Splay"),
        ExampleBoard::SplitThumb76 => ("split-thumb-76", "Split Thumb 76"),
        ExampleBoard::SplitOrtho4x12 => ("split-ortho-4x12", "Split Ortho 4x12"),
        ExampleBoard::Split60Staggered => ("split-60", "Split 60%"),
        ExampleBoard::Split65Staggered => ("split-65", "Split 65%"),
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
            per_board_added: BTreeMap::new(),
        });
    }

    let options = LegendOptions {
        mods: modifiers,
        script,
        ..LegendOptions::default()
    };

    // Build an in-memory keyset to evaluate real `fusio-core` coverage incrementally.
    let template = ProjectTemplate::Minimal.files("Plan", rows)?;
    let mut problems = ValidationError::new();
    let base_keyset: KeysetFile = template
        .iter()
        .find(|(file, _)| file == KEYSET_FILE)
        .and_then(|(file, text)| schema::read(text, file, &mut problems))
        .ok_or(problems)?;

    let base_kit = initial_base_kit(boards, rows, &options)?;
    let initial_base_caps = base_kit.keys.len();

    let mut planned = vec![PlannedKit {
        id: "base".to_owned(),
        name: "Base".to_owned(),
        kit: base_kit,
    }];

    let mut deduped_count = 0usize;
    let mut per_board_added: BTreeMap<ExampleBoard, usize> = BTreeMap::new();
    let mut seen_boards = BTreeSet::new();
    for &board in boards {
        if !seen_boards.insert(board) {
            continue;
        }
        let is_first = seen_boards.len() == 1;
        if is_first {
            per_board_added.insert(board, initial_base_caps);
            continue;
        }
        let keyset = load_planned(&base_keyset, &planned)?;
        let built = compose_kit(ComposeOptions {
            name: None,
            targets: vec![ComposeTarget::example(board, rows)?],
            locales: Vec::new(),
            rows,
            categories: BTreeSet::new(),
            dedupe: true,
            existing: Some(&keyset),
            style_override: None,
            legends: options.clone(),
        })?;
        deduped_count += built.duplicates_skipped;
        let added_now = built.kit.keys.len();
        per_board_added.insert(board, added_now);
        if built.kit.keys.is_empty() {
            continue;
        }
        let (wanted_id, wanted_name) = board_kit_label(board);
        // Merge into an existing delta kit if one has the same id (e.g. Alice + AliceArrows).
        if let Some(existing) = planned.iter_mut().find(|k| k.id == wanted_id) {
            existing.kit.keys.extend(built.kit.keys);
            pack_entries(&mut existing.kit.keys, 0.0);
        } else {
            let mut kit = built.kit;
            wanted_name.clone_into(&mut kit.name);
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
        per_board_added,
    })
}

fn initial_base_kit(
    boards: &[ExampleBoard],
    rows: Rows,
    options: &LegendOptions,
) -> Result<KitFile, FusioError> {
    if boards[0] == ExampleBoard::Hhkb7u {
        let mut kit = KitPreset::Hhkb.kit_of(rows);
        "Base".clone_into(&mut kit.name);
        kit.legends = options.clone();
        return Ok(kit);
    }
    let built = compose_kit(ComposeOptions {
        name: Some("Base".to_owned()),
        targets: vec![ComposeTarget::example(boards[0], rows)?],
        locales: Vec::new(),
        rows,
        categories: BTreeSet::new(),
        dedupe: false,
        existing: None,
        style_override: None,
        legends: options.clone(),
    })?;
    Ok(built.kit)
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
    let by_board = caps_by_board(keyset);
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

/// Find every cap in `keyset` that is shared by two or more placements ("Shared core").
#[must_use]
pub fn shared_core(keyset: &Keyset) -> Vec<KeyAt> {
    let by_board = caps_by_board(keyset);
    if by_board.len() < 2 {
        return Vec::new();
    }
    let mut counts: BTreeMap<KeyAt, usize> = BTreeMap::new();
    for used in by_board.values() {
        for &at in used {
            *counts.entry(at).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .filter(|&(_, n)| n >= 2)
        .map(|(at, _)| at)
        .collect()
}

/// Compute shared-core and per-board exclusive caps in a single pass (one `place()` per
/// placement) for caching across UI repaints.
#[must_use]
pub fn board_usage(keyset: &Keyset) -> BoardUsage {
    if keyset.placements.len() < 2 {
        return BoardUsage::default();
    }
    let by_board = caps_by_board(keyset);
    let mut counts: BTreeMap<KeyAt, usize> = BTreeMap::new();
    for used in by_board.values() {
        for &at in used {
            *counts.entry(at).or_insert(0) += 1;
        }
    }
    let shared_core: Vec<KeyAt> = counts
        .iter()
        .filter(|&(_, &n)| n >= 2)
        .map(|(&at, _)| at)
        .collect();
    let board_only: Vec<(String, Vec<KeyAt>)> = keyset
        .placements
        .iter()
        .map(|p| {
            let only = by_board
                .get(p.name.as_str())
                .map(|used| {
                    used.iter()
                        .copied()
                        .filter(|at| counts.get(at) == Some(&1))
                        .collect()
                })
                .unwrap_or_default();
            (p.name.clone(), only)
        })
        .collect();
    BoardUsage {
        shared_core,
        board_only,
    }
}

fn caps_by_board(keyset: &Keyset) -> BTreeMap<&str, BTreeSet<KeyAt>> {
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
    by_board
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

    let status_rank = |s: SeatStatus| -> u8 {
        match s {
            SeatStatus::AsDesigned => 0,
            SeatStatus::CouldFit => 1,
            SeatStatus::WrongRow => 2,
            SeatStatus::Filled => 3,
            SeatStatus::Missing => 4,
        }
    };
    let mut impacts = Vec::new();
    for (before_p, after_p) in keyset.placements.iter().zip(&after.placements) {
        let Ok(layout) = Layout::for_placement(before_p, keyset.rows()) else {
            continue;
        };
        let before_cov = Coverage::new(&place(keyset, &layout, Some(before_p)));
        let after_cov = Coverage::new(&place(&after, &layout, Some(after_p)));
        let lost_seats: Vec<String> = before_cov
            .seats
            .iter()
            .zip(&after_cov.seats)
            .filter(|(before, after)| status_rank(after.status) > status_rank(before.status))
            .map(|(_, after)| after.seat.clone())
            .collect();
        impacts.push(BoardImpact {
            board: before_p.name.clone(),
            before_missing: before_cov.totals.missing,
            after_missing: after_cov.totals.missing,
            before_wrong_row: before_cov.totals.wrong_row,
            after_wrong_row: after_cov.totals.wrong_row,
            before_filled: before_cov.totals.filled,
            after_filled: after_cov.totals.filled,
            before_as_designed: before_cov.totals.as_designed,
            after_as_designed: after_cov.totals.as_designed,
            lost_seats,
        });
    }
    impacts
}

// ----------------------------------------------------------------------- ISO kit composition

/// Where newly generated ISO caps should be placed in the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IsoDestination {
    /// Create a new kit with this display name (slugified to a free `kits/<id>.json`).
    NewKit { name: String },
    /// Append cleanly below existing rows of an existing kit id.
    IntoKit(String),
}

/// Live preview of an ISO kit being composed in Studio.
#[derive(Debug, Clone, PartialEq)]
pub struct IsoPlan {
    pub kit: KitFile,
    /// Caps skipped because the keyset already supplies them.
    pub duplicates_skipped: usize,
    /// Total unique caps across the selected locales before deduplicating against the keyset.
    pub total_before_dedupe: usize,
}

/// Plan a deduplicated ISO kit against `keyset` using its first kit's `LegendOptions` (or defaults).
pub fn plan_iso_kit(
    keyset: &Keyset,
    locales: Vec<ResolvedLocale>,
    full: bool,
    iso_mods: IsoMods,
    only_missing: bool,
    name: Option<String>,
) -> Result<IsoPlan, ValidationError> {
    let legends = keyset
        .kits
        .first()
        .map(|k| k.options.clone())
        .unwrap_or_default();
    plan_iso_kit_with_legends(keyset, locales, full, iso_mods, only_missing, name, legends)
}

/// Plan a deduplicated ISO kit against `keyset` using explicit `LegendOptions` (such as the
/// destination kit's options when appending).
pub fn plan_iso_kit_with_legends(
    keyset: &Keyset,
    locales: Vec<ResolvedLocale>,
    full: bool,
    iso_mods: IsoMods,
    only_missing: bool,
    name: Option<String>,
    legends: LegendOptions,
) -> Result<IsoPlan, ValidationError> {
    let built = build_iso_kit(IsoKitOptions {
        name,
        locales,
        rows: keyset.rows(),
        full,
        iso_mods,
        existing: Some(keyset),
        dedupe: only_missing,
        legends,
    })?;
    let total_before_dedupe = built.kit.keys.len() + built.duplicates_skipped;
    Ok(IsoPlan {
        kit: built.kit,
        duplicates_skipped: built.duplicates_skipped,
        total_before_dedupe,
    })
}

/// Cap identity for ISO add-on delta computation, matching `build_iso_kit` deduplication.
type IsoCapId = (SculptRow, String, Option<Homing>);

/// Precomputed existing-keyset supply and physical ISO mod count shared across a batch of delta
/// queries.
struct IsoDeltaContext {
    profile: ProfileId,
    legends: LegendOptions,
    existing_supply: Option<HashMap<CapKey, usize>>,
    phys_remaining: usize,
}

impl IsoDeltaContext {
    fn new(keyset: &Keyset, iso_mods: IsoMods, only_missing: bool, legends: LegendOptions) -> Self {
        let profile = keyset.profile;
        let rows = keyset.rows();
        let existing_supply = only_missing.then(|| {
            let mut supply = HashMap::new();
            for (_, key) in keyset.keys() {
                let id = (key.cap, own_name(&key.legend).to_owned());
                *supply.entry(id).or_insert(0) += 1;
            }
            supply
        });
        let phys_remaining = if iso_mods == IsoMods::None {
            0
        } else {
            let enter_count = if iso_mods == IsoMods::Both { 2 } else { 1 };
            let phys = [
                (SculptRow::R4, [1.25, 1.0], CapShape::Plain, "Shift", 1usize),
                (rows.bottom, [1.25, 1.0], CapShape::Plain, "AltGr", 1usize),
                (rows.bottom, [1.0, 1.0], CapShape::Plain, "AltGr", 1usize),
                (rows.bottom, [1.5, 1.0], CapShape::Plain, "AltGr", 1usize),
                (
                    SculptRow::R3,
                    [1.5, 2.0],
                    CapShape::Iso,
                    "Enter",
                    enter_count,
                ),
            ];
            let mut remaining = 0;
            for (row, size, shape, legend, needed) in phys {
                if let Some(supply) = &existing_supply {
                    let homing = usual_homing(profile, legend, shape, &legends);
                    let have = CapSpec::new(profile, row, size, shape, homing, false)
                        .ok()
                        .and_then(|cap| supply.get(&(cap, own_name(legend).to_owned())).copied())
                        .unwrap_or(0);
                    remaining += needed.saturating_sub(have);
                } else {
                    remaining += needed;
                }
            }
            remaining
        };
        Self {
            profile,
            legends,
            existing_supply,
            phys_remaining,
        }
    }

    fn collect_locale_caps(&self, locale: &ResolvedLocale, out: &mut HashSet<IsoCapId>) {
        for seat in ISO_SEATS {
            let legend = locale.legend_for(seat.id).unwrap_or(seat.id);
            if seat.in_ansi && legend == seat.id {
                continue;
            }
            let effective_homing =
                usual_homing(self.profile, seat.id, CapShape::Plain, &self.legends);
            if is_reused_from_ansi(
                seat,
                legend,
                effective_homing,
                locale,
                self.profile,
                &self.legends,
            ) {
                continue;
            }
            let canon = own_name(legend);
            if let Some(supply) = &self.existing_supply
                && let Ok(cap) = CapSpec::new(
                    self.profile,
                    seat.row,
                    [seat.width, 1.0],
                    CapShape::Plain,
                    effective_homing,
                    false,
                )
                && supply.get(&(cap, canon.to_owned())).copied().unwrap_or(0) > 0
            {
                continue;
            }
            out.insert((seat.row, canon.to_owned(), effective_homing));
        }
    }
}

fn is_reused_from_ansi(
    seat: &IsoSeat,
    legend: &str,
    effective_homing: Option<Homing>,
    locale: &ResolvedLocale,
    profile: ProfileId,
    options: &LegendOptions,
) -> bool {
    let canon = own_name(legend);
    let Some(ansi_seat) = iso_seat(canon) else {
        return false;
    };
    if !ansi_seat.in_ansi || ansi_seat.row != seat.row {
        return false;
    }
    if locale.legend_for(ansi_seat.id).is_none() {
        return false;
    }
    let ansi_homing = usual_homing(profile, ansi_seat.id, CapShape::Plain, options);
    effective_homing == ansi_homing
}

/// Compute `(new_caps, shared_caps)` for every locale in `candidates` against `already_selected`
/// (and optionally `keyset` when `only_missing` is true) using the keyset's first kit's
/// `LegendOptions`.
#[must_use]
pub fn iso_locale_deltas(
    keyset: &Keyset,
    already_selected: &[ResolvedLocale],
    candidates: &[ResolvedLocale],
    iso_mods: IsoMods,
    only_missing: bool,
) -> Vec<(usize, usize)> {
    let legends = keyset
        .kits
        .first()
        .map(|k| k.options.clone())
        .unwrap_or_default();
    iso_locale_deltas_with_legends(
        keyset,
        already_selected,
        candidates,
        iso_mods,
        only_missing,
        legends,
    )
}

/// Compute `(new_caps, shared_caps)` for every locale in `candidates` using explicit
/// `LegendOptions` (such as the destination kit's options when appending).
#[must_use]
pub fn iso_locale_deltas_with_legends(
    keyset: &Keyset,
    already_selected: &[ResolvedLocale],
    candidates: &[ResolvedLocale],
    iso_mods: IsoMods,
    only_missing: bool,
    legends: LegendOptions,
) -> Vec<(usize, usize)> {
    let ctx = IsoDeltaContext::new(keyset, iso_mods, only_missing, legends);
    let mut base_caps = HashSet::new();
    for locale in already_selected {
        ctx.collect_locale_caps(locale, &mut base_caps);
    }
    let has_selected = !already_selected.is_empty();
    candidates
        .iter()
        .map(|candidate| {
            let mut own_caps = HashSet::new();
            ctx.collect_locale_caps(candidate, &mut own_caps);
            let own_total = own_caps.len() + ctx.phys_remaining;
            if !has_selected {
                return (own_total, 0);
            }
            let added = own_caps
                .iter()
                .filter(|cap| !base_caps.contains(*cap))
                .count();
            let shared = own_total.saturating_sub(added);
            (added, shared)
        })
        .collect()
}

/// Compute `(new_caps, shared_caps)` that toggling `candidate` adds on top of `already_selected`
/// (and optionally `keyset` when `only_missing` is true).
#[must_use]
pub fn iso_locale_delta(
    keyset: &Keyset,
    already_selected: &[ResolvedLocale],
    candidate: ResolvedLocale,
    iso_mods: IsoMods,
    only_missing: bool,
) -> (usize, usize) {
    iso_locale_deltas(
        keyset,
        already_selected,
        &[candidate],
        iso_mods,
        only_missing,
    )
    .into_iter()
    .next()
    .unwrap_or((0, 0))
}

/// Build an atomic [`Edit`] that adds the planned ISO caps to the project (either as a new kit or
/// appended below an existing kit with cascade shifts) and optionally creates localized `TklIso`
/// board placement(s) referencing the new kit.
#[must_use]
pub fn apply_iso_kit_edit(
    keyset: &Keyset,
    plan: &IsoPlan,
    destination: IsoDestination,
    placement_locales: &[LocaleRef],
) -> (String, Edit) {
    let mut edits = Vec::new();
    let target_kit_id = match destination {
        IsoDestination::NewKit { name } => {
            let requested = if name.trim().is_empty() {
                plan.kit.name.as_str()
            } else {
                name.trim()
            };
            let (id, display) = sanitize_kit_id_and_name(keyset, requested, "iso", "ISO");
            let mut kit = plan.kit.clone();
            kit.name = display;
            let at = next_kit_at(keyset);
            edits.push(Edit::AddKit {
                id: id.clone(),
                kit,
                at,
            });
            id
        }
        IsoDestination::IntoKit(id) => {
            let mut keys = plan.kit.keys.clone();
            let start_y = keyset
                .kit(&id)
                .filter(|k| !k.keys.is_empty())
                .map_or(0.0, |k| round_grid(k.bounds().y1 + 0.5));
            pack_entries(&mut keys, start_y);
            if let Some(bounds) = keys.iter().map(entry_bounds).reduce(|a, b| a.union(b)) {
                edits.extend(kit_shifts_for_growth(keyset, &id, bounds));
            }
            edits.push(Edit::AddKeys {
                kit: id.clone(),
                keys,
            });
            id
        }
    };

    if !placement_locales.is_empty() {
        let mut all_kits: Vec<String> = keyset.kits.iter().map(|k| k.id.clone()).collect();
        if !all_kits.contains(&target_kit_id) {
            all_kits.push(target_kit_id.clone());
        }
        let mut taken: Vec<String> = keyset.placements.iter().map(|p| p.name.clone()).collect();
        for locale_ref in placement_locales {
            let stem = match locale_ref {
                LocaleRef::Builtin(loc) => format!("tkl-iso-{}", loc.as_str()),
                LocaleRef::File(path) => std::path::Path::new(path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase(),
            };
            let base = if stem.is_empty() || fusio_core::files::unfit(&stem).is_some() {
                "tkl-iso".to_owned()
            } else {
                stem
            };
            let name = free_name(&base, "-", taken.iter().map(String::as_str));
            taken.push(name.clone());
            edits.push(Edit::SetPlacement {
                name,
                placement: Placement {
                    layout: LayoutRef::Example(ExampleBoard::TklIso),
                    locale: Some(locale_ref.clone()),
                    kits: all_kits.clone(),
                    fill: None,
                    swap: NameMap::default(),
                    camera: KeyboardCameras::default(),
                    case: None,
                },
            });
        }
    }

    let edit = if edits.len() == 1 {
        edits.remove(0)
    } else {
        Edit::Several(edits)
    };
    (target_kit_id, edit)
}

/// Build an atomic [`Edit`] that adds a composed [`KitFile`] to the project (either as a new kit
/// or appended below an existing kit with cascade shifts) and optionally creates board placements
/// referencing all kits (attaching `locale_ref` to physical ISO boards only).
#[must_use]
pub fn apply_composed_kit_edit(
    keyset: &Keyset,
    kit: KitFile,
    destination: IsoDestination,
    target_boards: &[ExampleBoard],
    locale_ref: Option<&LocaleRef>,
) -> (String, Edit) {
    let mut edits = Vec::new();
    let target_kit_id = match destination {
        IsoDestination::NewKit { name } => {
            let requested = if name.trim().is_empty() {
                kit.name.as_str()
            } else {
                name.trim()
            };
            let (id, display) = sanitize_kit_id_and_name(keyset, requested, "kit", "Custom Kit");
            let mut kit = kit;
            kit.name = display;
            let at = next_kit_at(keyset);
            edits.push(Edit::AddKit {
                id: id.clone(),
                kit,
                at,
            });
            id
        }
        IsoDestination::IntoKit(id) => {
            let mut keys = kit.keys;
            let start_y = keyset
                .kit(&id)
                .filter(|k| !k.keys.is_empty())
                .map_or(0.0, |k| round_grid(k.bounds().y1 + 0.5));
            pack_entries(&mut keys, start_y);
            if let Some(bounds) = keys.iter().map(entry_bounds).reduce(|a, b| a.union(b)) {
                edits.extend(kit_shifts_for_growth(keyset, &id, bounds));
            }
            edits.push(Edit::AddKeys {
                kit: id.clone(),
                keys,
            });
            id
        }
    };

    if !target_boards.is_empty() {
        let mut all_kits: Vec<String> = keyset.kits.iter().map(|k| k.id.clone()).collect();
        if !all_kits.contains(&target_kit_id) {
            all_kits.push(target_kit_id.clone());
        }
        let mut taken: Vec<String> = keyset.placements.iter().map(|p| p.name.clone()).collect();
        for &board in target_boards {
            let loc = board.is_iso().then(|| locale_ref.cloned()).flatten();
            let base = match &loc {
                Some(LocaleRef::Builtin(l)) => format!("{board}-{}", l.as_str()),
                Some(LocaleRef::File(path)) => {
                    let stem = std::path::Path::new(path)
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    if stem.is_empty() || fusio_core::files::unfit(&stem).is_some() {
                        board.to_string()
                    } else {
                        format!("{board}-{stem}")
                    }
                }
                None => board.to_string(),
            };
            let name = free_name(&base, "-", taken.iter().map(String::as_str));
            taken.push(name.clone());
            edits.push(Edit::SetPlacement {
                name,
                placement: Placement {
                    layout: LayoutRef::Example(board),
                    locale: loc,
                    kits: all_kits.clone(),
                    fill: None,
                    swap: NameMap::default(),
                    camera: KeyboardCameras::default(),
                    case: None,
                },
            });
        }
    }

    let edit = if edits.len() == 1 {
        edits.remove(0)
    } else {
        Edit::Several(edits)
    };
    (target_kit_id, edit)
}

/// Build an atomic [`Edit`] adding a preset [`KitFile`] either as a new kit or appended into an
/// existing kit (with cascade shifts).
#[must_use]
pub fn apply_preset_kit_edit(
    keyset: &Keyset,
    kit: KitFile,
    destination: IsoDestination,
    default_id: &str,
) -> (String, Edit) {
    match destination {
        IsoDestination::NewKit { name } => {
            let requested = if name.trim().is_empty() {
                kit.name.as_str()
            } else {
                name.trim()
            };
            let (id, display) = sanitize_kit_id_and_name(keyset, requested, default_id, &kit.name);
            let mut kit = kit;
            kit.name = display;
            let at = next_kit_at(keyset);
            (id.clone(), Edit::AddKit { id, kit, at })
        }
        IsoDestination::IntoKit(id) => {
            apply_composed_kit_edit(keyset, kit, IsoDestination::IntoKit(id), &[], None)
        }
    }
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
        let base = KitPreset::Base.kit_of(rows);
        let delta = dedupe_preset_keys(&keyset, &base);
        assert!(delta.duplicates > 50, "most base caps exist in demo");
        assert!(
            delta.unique.len() < base.keys.len(),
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
        for requested in ["CON", "a/b", "Overview"] {
            let (id, edit) = empty_kit_edit(&keyset, requested);
            assert!(
                fusio_core::files::unfit(&id).is_none(),
                "reserved filename should be sanitised: {id}"
            );
            let Edit::AddKit { kit, .. } = edit else {
                panic!("expected AddKit");
            };
            assert!(
                fusio_core::files::unfit(&kit.name).is_none(),
                "kit name should be valid filename when cameras is empty: {:?}",
                kit.name
            );
            assert!(
                !kit.name.eq_ignore_ascii_case("Overview"),
                "kit name should not collide with reserved Overview: {:?}",
                kit.name
            );
        }
    }

    #[test]
    fn classify_legend_and_default_style_handle_iso_and_jis_caps() {
        assert_eq!(classify_legend("ISO #"), KeyGroup::Punctuation);
        assert_eq!(classify_legend("ISO \\"), KeyGroup::Punctuation);
        assert_eq!(classify_legend("Space"), KeyGroup::Spacebars);
        assert_eq!(classify_key("Blank", CapShape::Convex), KeyGroup::Spacebars);
        assert_eq!(classify_key("Blank", CapShape::Plain), KeyGroup::Modifiers);
        assert_eq!(default_style_for("Space", &["alpha", "mod"]), "alpha");
        assert_eq!(default_style_for("JIS Caps", &["alpha", "mod"]), "mod");
        assert_eq!(default_style_for("JIS 2", &["alpha", "mod"]), "alpha");
    }

    #[test]
    fn board_impact_regressed_does_not_flag_missing_to_wrong_row_improvement() {
        let improved = BoardImpact {
            board: "b".to_owned(),
            before_missing: 1,
            after_missing: 0,
            before_wrong_row: 0,
            after_wrong_row: 1,
            before_filled: 0,
            after_filled: 0,
            before_as_designed: 0,
            after_as_designed: 0,
            lost_seats: Vec::new(),
        };
        assert!(!improved.regressed());
        let degraded = BoardImpact {
            before_missing: 0,
            after_missing: 0,
            before_wrong_row: 0,
            after_wrong_row: 1,
            before_as_designed: 1,
            after_as_designed: 0,
            ..improved.clone()
        };
        assert!(degraded.regressed());
        let wrong_to_filled = BoardImpact {
            board: "b".to_owned(),
            before_missing: 0,
            after_missing: 0,
            before_wrong_row: 1,
            after_wrong_row: 0,
            before_filled: 0,
            after_filled: 1,
            before_as_designed: 0,
            after_as_designed: 0,
            lost_seats: Vec::new(),
        };
        assert!(wrong_to_filled.regressed());
    }

    #[test]
    fn round_grid_handles_cardinal_rotation_epsilon() {
        assert_eq!(round_grid(1.0 + 1e-12), 1.0);
        assert_eq!(round_grid(6.25 + 4e-12), 6.25);
        assert_eq!(round_grid(1.01), 1.25);
        let mut r = KeyEntry::new(0.0, 0.0, SculptRow::R3, "alpha", "A");
        r.w = 6.25;
        r.h = 1.0;
        r.rotation_deg = 90.0;
        let b = entry_bounds(&r);
        assert_eq!(round_grid(b.width()), 1.0);
        assert_eq!(round_grid(b.height()), 6.25);
    }

    #[test]
    fn cascade_shifts_handle_horizontal_growth_and_staggered_kits() {
        // Staggered kit B (y=0..4) beside growing kit A (y=1..3).
        let mut boxes = vec![
            ("a".to_owned(), [0.0, 1.0, 6.0, 3.0]),
            ("b".to_owned(), [4.0, 0.0, 8.0, 4.0]),
        ];
        let shifts = compute_cascade_shifts(&mut boxes, "a");
        assert_eq!(shifts.len(), 1);
        assert_eq!(shifts[0].0, "b");
        assert!(shifts[0].1 >= 3.0 + GAP - 1e-9);

        // Strictly-above kit U (y=0..4) within GAP above growing lower kit L (y=4.5..7.5) stays put.
        let mut above = vec![
            ("u".to_owned(), [0.0, 0.0, 6.0, 4.0]),
            ("l".to_owned(), [0.0, 4.5, 6.0, 7.5]),
        ];
        let above_shifts = compute_cascade_shifts(&mut above, "l");
        assert!(
            above_shifts.is_empty(),
            "upper kit must not move down: {above_shifts:?}"
        );
    }

    #[test]
    fn move_impact_handles_duplicate_seat_names_without_collisions() {
        use fusio_core::layout::boards::LayoutBuilder;
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
        let mut keyset = Keyset::load(&folder).unwrap();

        // Build a synthetic placement with two "Shift" seats: a 2.25u (covered) and a 1.75u (missing).
        let mut builder = LayoutBuilder::new("dup-shift");
        builder
            .row(0.0, 0.0, SculptRow::R4)
            .wide(2.25, "Shift")
            .wide(1.75, "Shift")
            .keys(["A"]);
        let layout_file = builder.build();
        let placement = fusio_core::kit::keyset::Placement {
            name: "dup".to_owned(),
            layout: fusio_core::kit::keyset::PlacementLayout::File {
                file: "layouts/dup.json".to_owned(),
                layout: layout_file,
            },
            locale: None,
            kits: vec![0],
            fill: None,
            swap: fusio_core::schema::NameMap::default(),
            camera: fusio_core::schema::KeyboardCameras::default(),
            case: None,
        };
        keyset.placements = vec![placement];

        // Moving unrelated key "B" must NOT flag "Shift" as lost even though one Shift is Missing.
        let key_b = keyset.kits[0]
            .keys
            .iter()
            .find(|k| k.legend == "B")
            .map(|k| KeyAt {
                kit: 0,
                key: k.index,
            })
            .expect("key B");
        let impacts_b = move_impact(&keyset, &[key_b], "nonexistent");
        assert_eq!(impacts_b.len(), 1);
        assert!(
            impacts_b[0].lost_seats.is_empty(),
            "unrelated move should not report duplicate Shift as lost: {:?}",
            impacts_b[0]
        );
        assert!(!impacts_b[0].regressed());

        // Moving the healthy 2.25u Shift key MUST report "Shift" as lost and regressed.
        let key_shift = keyset.kits[0]
            .keys
            .iter()
            .find(|k| k.legend == "Shift" && (k.cap.width() - 2.25).abs() < 1e-6)
            .map(|k| KeyAt {
                kit: 0,
                key: k.index,
            })
            .expect("2.25u Shift");
        let impacts_s = move_impact(&keyset, &[key_shift], "nonexistent");
        assert_eq!(impacts_s.len(), 1);
        assert_eq!(impacts_s[0].lost_seats, vec!["Shift".to_owned()]);
        assert!(impacts_s[0].regressed());
    }

    #[test]
    fn board_first_kits_build_base_from_first_board_without_unused_tkl_keys() {
        let rows = Rows::from(ProfileId::Cherry);
        let plan = build_board_first_kits(
            &[ExampleBoard::SixtyFiveAnsi, ExampleBoard::AliceArrowsIso],
            rows,
            ModifierForm::Text,
            None,
        )
        .unwrap();
        assert!(
            !plan
                .kits
                .iter()
                .flat_map(|k| k.kit.keys.iter())
                .any(|e| e.legend == "F1"),
            "65% + Alice should not inject unused F-row keys"
        );
        let hhkb_full = build_board_first_kits(
            &[ExampleBoard::Hhkb7u, ExampleBoard::FullAnsi],
            rows,
            ModifierForm::Text,
            None,
        )
        .unwrap();
        assert_eq!(hhkb_full.per_board_added[&ExampleBoard::Hhkb7u], 60);
    }

    #[test]
    fn international_and_key_legends_classify_and_style_as_alphas_numbers_or_punctuation() {
        let styles = ["alpha", "mod", "accent"];
        for (legend, expected_group) in [
            ("Ä", KeyGroup::Alphas),
            ("Ö", KeyGroup::Alphas),
            ("Q @", KeyGroup::Alphas),
            ("E €", KeyGroup::Alphas),
            ("text:Ă", KeyGroup::Alphas),
            ("key:C €", KeyGroup::Alphas),
            ("2 \" ²", KeyGroup::Numbers),
            ("é 2 ~", KeyGroup::Numbers),
            ("3 £", KeyGroup::Numbers),
            ("²", KeyGroup::Numbers),
            ("key:7 / {", KeyGroup::Numbers),
            ("è é [", KeyGroup::Punctuation),
            ("ò ç @", KeyGroup::Punctuation),
            ("< > |", KeyGroup::Punctuation),
            (", ;", KeyGroup::Punctuation),
            ("key:ä à {", KeyGroup::Punctuation),
        ] {
            assert_eq!(classify_legend(legend), expected_group, "{legend}");
            assert_eq!(default_style_for(legend, &styles), "alpha", "{legend}");
        }
        assert_eq!(classify_legend("AltGr"), KeyGroup::Modifiers);
        assert_eq!(default_style_for("AltGr", &styles), "mod");
    }

    #[test]
    fn iso_plan_and_apply_edit_add_deduplicated_nordeuk_and_placement() {
        use fusio_core::kit::iso::{IsoBundle, IsoLocale};
        let keyset = demo();
        let nordeuk: Vec<ResolvedLocale> = IsoBundle::Nordeuk
            .locales()
            .iter()
            .copied()
            .map(ResolvedLocale::builtin)
            .collect();
        let plan = plan_iso_kit(
            &keyset,
            nordeuk,
            false,
            IsoMods::Basic,
            true,
            Some("NorDeUK".to_owned()),
        )
        .unwrap();
        assert!(plan.kit.keys.len() > 20);

        let (added_de, shared_de) = iso_locale_delta(
            &keyset,
            &[ResolvedLocale::builtin(IsoLocale::SeFi)],
            ResolvedLocale::builtin(IsoLocale::De),
            IsoMods::Basic,
            true,
        );
        assert!(added_de > 0 && shared_de > 0, "DE shares keys with SE-FI");

        let (kit_id, edit) = apply_iso_kit_edit(
            &keyset,
            &plan,
            IsoDestination::NewKit {
                name: "NorDeUK".to_owned(),
            },
            &[LocaleRef::Builtin(IsoLocale::De)],
        );
        assert_eq!(kit_id, "nordeuk");
        assert!(matches!(edit, Edit::Several(_)));
    }

    #[test]
    fn apply_iso_kit_edit_sanitizes_unfit_and_overview_kit_names_for_validation() {
        use fusio_core::kit::iso::IsoLocale;
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
        let base_disk = crate::disk::read(&folder);
        // Clear cameras so `Keyset::load` enforces filename validity and Overview avoidance on kit names.
        let mut base_draft = base_disk.draft;
        std::sync::Arc::make_mut(base_draft.keyset.as_mut().unwrap()).cameras = NameMap::default();
        let loaded_base = Keyset::load_draft(&folder, &base_draft.memory().unwrap())
            .keyset
            .expect("base keyset loads");
        let plan = plan_iso_kit(
            &loaded_base,
            vec![ResolvedLocale::builtin(IsoLocale::De)],
            false,
            IsoMods::Basic,
            true,
            None,
        )
        .unwrap();

        for requested in ["DE / AT", "Overview", "CON"] {
            let mut draft = base_draft.clone();
            let (kit_id, edit) = apply_iso_kit_edit(
                &loaded_base,
                &plan,
                IsoDestination::NewKit {
                    name: requested.to_owned(),
                },
                &[],
            );
            assert!(
                fusio_core::files::unfit(&kit_id).is_none(),
                "unfit id for {requested:?}: {kit_id}"
            );
            edit.apply(&mut draft).unwrap();
            let kit = &draft.kits[&kit_id];
            assert!(
                fusio_core::files::unfit(&kit.name).is_none(),
                "unfit kit name for {requested:?}: {:?}",
                kit.name
            );
            assert!(
                !kit.name.eq_ignore_ascii_case("Overview"),
                "kit name must not collide with Overview: {:?}",
                kit.name
            );
            let loaded = Keyset::load_draft(&folder, &draft.memory().unwrap());
            assert!(
                loaded.diagnostics.is_empty(),
                "requested={requested:?} produced diagnostics: {:?}",
                loaded.diagnostics
            );
            let ks = loaded.keyset.expect("valid keyset");
            fusio_core::manifest::check_keyboards(&ks).unwrap();
        }
    }

    fn reference_iso_locale_delta(
        keyset: &Keyset,
        already_selected: &[ResolvedLocale],
        candidate: &ResolvedLocale,
        iso_mods: IsoMods,
        only_missing: bool,
    ) -> (usize, usize) {
        let legends = keyset
            .kits
            .first()
            .map(|k| k.options.clone())
            .unwrap_or_default();
        let existing = only_missing.then_some(keyset);
        let build_count = |locales: Vec<ResolvedLocale>| {
            build_iso_kit(IsoKitOptions {
                name: None,
                locales,
                rows: keyset.rows(),
                full: false,
                iso_mods,
                existing,
                dedupe: only_missing,
                legends: legends.clone(),
            })
            .map_or(0, |b| b.kit.keys.len())
        };
        let own = build_count(vec![candidate.clone()]);
        if already_selected.is_empty() {
            return (own, 0);
        }
        let before = build_count(already_selected.to_vec());
        let mut combined = already_selected.to_vec();
        combined.push(candidate.clone());
        let after = build_count(combined);
        let added = after.saturating_sub(before);
        (added, own.saturating_sub(added))
    }

    #[test]
    fn iso_locale_deltas_matches_build_iso_kit_across_all_locales_and_modes() {
        use fusio_core::kit::iso::IsoLocale;

        let keyset = demo();
        let all_candidates: Vec<ResolvedLocale> = IsoLocale::ALL
            .iter()
            .copied()
            .map(ResolvedLocale::builtin)
            .collect();
        let selections: Vec<Vec<ResolvedLocale>> = vec![
            vec![],
            vec![ResolvedLocale::builtin(IsoLocale::Iso)],
            vec![ResolvedLocale::builtin(IsoLocale::De)],
            vec![
                ResolvedLocale::builtin(IsoLocale::SeFi),
                ResolvedLocale::builtin(IsoLocale::Fr),
            ],
        ];

        for selected in &selections {
            for iso_mods in [IsoMods::None, IsoMods::Basic, IsoMods::Both] {
                for only_missing in [false, true] {
                    let batch = iso_locale_deltas(
                        &keyset,
                        selected,
                        &all_candidates,
                        iso_mods,
                        only_missing,
                    );
                    assert_eq!(batch.len(), all_candidates.len());
                    for (candidate, &got) in all_candidates.iter().zip(&batch) {
                        let expected = reference_iso_locale_delta(
                            &keyset,
                            selected,
                            candidate,
                            iso_mods,
                            only_missing,
                        );
                        assert_eq!(
                            got, expected,
                            "mismatch for candidate={} mods={iso_mods:?} only_missing={only_missing}",
                            candidate.name
                        );
                        assert_eq!(
                            iso_locale_delta(
                                &keyset,
                                selected,
                                candidate.clone(),
                                iso_mods,
                                only_missing
                            ),
                            expected
                        );
                    }
                }
            }
        }
    }
}
