//! Layout-driven kit composition using pointwise supremum multiset math.
//!
//! Given one or more target keyboard layouts (and optional ISO national locales), [`compose_kit`]
//! computes the exact minimum multiset of `(CapSpec, own_name)` caps needed to cover every target
//! board as designed — taking the pointwise maximum count across targets so shared keys are never
//! over-duplicated while preserving per-board multiplicity (for example 2× `3u Space` or 2× `B`).
//!
//! Optionally subtracts caps already supplied by an existing [`Keyset`], filters by functional
//! [`KeyCategory`] (`alphas`, `mods`, `spacebars`, `numpad`), forces a single style override, and
//! packs the resulting kit cleanly into functional blocks preserving every cap's [`SculptRow`].

use std::collections::{BTreeMap, BTreeSet};

use super::iso::ResolvedLocale;
use super::keyset::Keyset;
use super::kit::{usual_homing, usual_shape};
use crate::layout::ExampleBoard;
use crate::layout::model::Layout;
use crate::profile::bottom_row::Rows;
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, SculptRow};
use crate::registry::registry;
use crate::schema::{KeyEntry, KeyHoming, KitFile, LegendOptions};
use crate::surface::legends::standard::{KeySpec, is_literal, own_name, parse_key_spec};
use crate::{Diagnostic, ValidationError};

const MAX_ROW_WIDTH: f64 = 15.0;
const BLOCK_GAP: f64 = 0.5;

/// Cap identity for kit deduplication and supremum composition: physical geometry plus canonical
/// legend name.
pub type CapKey = (CapSpec, String);

registry! {
    /// A functional keycap category for filtering composed kits.
    pub enum KeyCategory ("key category") {
        /// Letters, number-row digits, punctuation, ISO `#`/`\`, and JIS kana/punctuation.
        Alphas = "alphas",
        /// Modifiers, navigation, function keys, layer keys, and non-convex blanks.
        Mods = "mods",
        /// Spacebars and any convex cap (such as split spacebars or convex thumbs).
        Spacebars = "spacebars",
        /// Numeric keypad keys (`Num *`, `Num Lock`).
        Numpad = "numpad",
    }
}

impl KeyCategory {
    /// Display label for UI chips and default kit names.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Alphas => "Alphas",
            Self::Mods => "Mods",
            Self::Spacebars => "Spacebars",
            Self::Numpad => "Numpad",
        }
    }
}

/// Classify a keycap legend and physical shape into its functional [`KeyCategory`].
///
/// Spacebars and convex caps are checked before modifier fallbacks so `Space` (and convex
/// `Blank` thumb/split bars) always classify as [`KeyCategory::Spacebars`].
#[must_use]
pub fn classify_category(legend: &str, shape: CapShape) -> KeyCategory {
    let own = own_name(legend.trim());
    let lower = own.to_ascii_lowercase();

    if own.eq_ignore_ascii_case("Space") || shape == CapShape::Convex {
        return KeyCategory::Spacebars;
    }

    if is_numpad_legend(&lower) {
        return KeyCategory::Numpad;
    }

    if is_f_row_legend(own) {
        return KeyCategory::Mods;
    }

    let mut chars = own.chars();
    if let (Some(ch), None) = (chars.next(), chars.next())
        && (ch.is_alphabetic()
            || ch.is_ascii_digit()
            || matches!(ch, '¹' | '²' | '³')
            || ch.is_ascii_punctuation()
            || !ch.is_whitespace())
    {
        return KeyCategory::Alphas;
    }

    if parse_key_spec(own).is_some()
        || own.starts_with("ISO ")
        || (own.starts_with("JIS ") && own != "JIS Caps")
        || is_named_punctuation(&lower)
        || (is_literal(own) && !matches!(own, "Up" | "Down" | "Left" | "Right" | "Num Lock"))
    {
        return KeyCategory::Alphas;
    }

    KeyCategory::Mods
}

/// Whether `lower` (already lowercased `own_name`) identifies a numeric keypad key.
#[must_use]
pub fn is_numpad_legend(lower: &str) -> bool {
    lower.starts_with("num ")
        || lower.starts_with("kp ")
        || lower.starts_with("numpad")
        || matches!(lower, "numlock" | "num lock")
}

/// Whether `trimmed` is a function row key (`F1`–`F24`).
#[must_use]
pub fn is_f_row_legend(trimmed: &str) -> bool {
    trimmed
        .strip_prefix('F')
        .or_else(|| trimmed.strip_prefix('f'))
        .is_some_and(|rest| {
            !rest.is_empty()
                && rest.bytes().all(|b| b.is_ascii_digit())
                && rest.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
        })
}

/// Whether `lower` is a named punctuation key alias.
#[must_use]
pub fn is_named_punctuation(lower: &str) -> bool {
    matches!(
        lower,
        "grave"
            | "minus"
            | "equal"
            | "lbracket"
            | "rbracket"
            | "backslash"
            | "semicolon"
            | "quote"
            | "comma"
            | "period"
            | "slash"
            | "iso #"
            | "iso \\"
            | "iso hash"
            | "iso backslash"
            | "non-us #"
            | "non-us \\"
    )
}

/// Default style for a generated cap based on its legend and physical shape.
///
/// Maps `Esc`/`Enter` to `"accent"` when available, alphas/spacebars/convex caps and numpad
/// digits/operators to `"alpha"`, and modifiers, plain blanks, `Num Lock`, and `Num Enter` to
/// `"mod"`. Falls back to the first available style when the preferred one is absent.
#[must_use]
pub fn default_style_for_cap(legend: &str, shape: CapShape, available: &[&str]) -> String {
    let pick = |wanted: &str| {
        if available.contains(&wanted) {
            wanted.to_owned()
        } else {
            available.first().copied().unwrap_or("alpha").to_owned()
        }
    };
    let own = own_name(legend.trim());
    if matches!(own, "Esc" | "Enter") && available.contains(&"accent") {
        return "accent".to_owned();
    }
    if shape == CapShape::Convex || own.eq_ignore_ascii_case("Space") {
        return pick("alpha");
    }
    if classify_category(legend, shape) == KeyCategory::Alphas {
        return pick("alpha");
    }
    if matches!(
        own,
        "Num 0"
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
            | "Num ="
    ) {
        return pick("alpha");
    }
    pick("mod")
}

/// Default style for a generated plain-shaped cap based on its legend.
#[must_use]
pub fn default_style_for(legend: &str, available: &[&str]) -> String {
    default_style_for_cap(legend, CapShape::Plain, available)
}

/// Build a multiset of `(CapSpec, own_name)` already supplied by `keyset`.
#[must_use]
pub fn existing_supply(keyset: &Keyset) -> BTreeMap<CapKey, usize> {
    let mut supply = BTreeMap::new();
    for (_, key) in keyset.keys() {
        let id = (key.cap, own_name(&key.legend).to_owned());
        *supply.entry(id).or_insert(0) += 1;
    }
    supply
}

/// A resolved target layout to include in a composed kit.
#[derive(Debug, Clone)]
pub struct ComposeTarget {
    pub layout: Layout,
    pub label: String,
    pub is_iso: bool,
}

impl ComposeTarget {
    /// Construct a target from a curated [`ExampleBoard`].
    pub fn example(board: ExampleBoard, rows: Rows) -> Result<Self, ValidationError> {
        let layout = Layout::new(&board.layout(), board.as_str(), rows)?;
        Ok(Self {
            is_iso: board.is_iso() || layout.is_iso(),
            layout,
            label: board.as_str().to_owned(),
        })
    }

    /// Construct a target from an already-resolved [`Layout`].
    #[must_use]
    pub fn from_layout(layout: Layout, label: impl Into<String>) -> Self {
        let is_iso = layout.is_iso();
        Self {
            layout,
            label: label.into(),
            is_iso,
        }
    }
}

/// Options controlling [`compose_kit`].
#[derive(Debug, Clone)]
pub struct ComposeOptions<'a> {
    /// Explicit display name for the generated kit (`None` or blank derives one from targets).
    pub name: Option<String>,
    /// One or more target keyboard layouts to cover.
    pub targets: Vec<ComposeTarget>,
    /// Optional ISO locales applied to physical ISO targets only.
    pub locales: Vec<ResolvedLocale>,
    /// Target profile and bottom sculpt row.
    pub rows: Rows,
    /// Categories to emit. Empty means all four ([`KeyCategory::ALL`]).
    pub categories: BTreeSet<KeyCategory>,
    /// Subtract caps already supplied by `existing` (only effective when `existing` is `Some`).
    pub dedupe: bool,
    /// Optional existing keyset for supply deduplication and style validation/fallback.
    pub existing: Option<&'a Keyset>,
    /// Force every emitted cap into this style instead of automatic mapping.
    pub style_override: Option<String>,
    /// Legend options applied to the emitted kit and homing calculation.
    pub legends: LegendOptions,
}

/// Result of composing a kit via [`compose_kit`].
#[derive(Debug, Clone, PartialEq)]
pub struct ComposeResult {
    pub kit: KitFile,
    /// Number of caps skipped because `existing` already supplies them.
    pub duplicates_skipped: usize,
    /// Total caps required by the pointwise supremum before deduplicating against `existing`.
    pub total_before_dedupe: usize,
    /// Emitted key counts grouped by [`KeyCategory`].
    pub category_counts: BTreeMap<KeyCategory, usize>,
    /// Whether any target layout had one or more ISO locales applied.
    pub locales_applied: bool,
}

struct SupremumEntry {
    count: usize,
    legend: String,
    category: KeyCategory,
    first_y: f64,
    first_x: f64,
}

struct PackMeta {
    block: u8,
    row: SculptRow,
    w: f64,
    first_y: f64,
    first_x: f64,
    legend: String,
}

/// Compose a kit covering every target layout as designed using pointwise supremum multiset math.
pub fn compose_kit(options: ComposeOptions<'_>) -> Result<ComposeResult, ValidationError> {
    if options.targets.is_empty() {
        return Err(Diagnostic::new(
            "",
            "",
            "no-targets",
            "at least one target keyboard layout is required",
        )
        .into());
    }

    let style_override =
        validate_style_override(options.style_override.as_deref(), options.existing)?;
    let wanted_categories: BTreeSet<KeyCategory> = if options.categories.is_empty() {
        KeyCategory::ALL.iter().copied().collect()
    } else {
        options.categories.clone()
    };

    let mut supremum: BTreeMap<CapKey, SupremumEntry> = BTreeMap::new();
    let mut locales_applied = false;

    for target in &options.targets {
        if !options.locales.is_empty() && target.is_iso {
            locales_applied = true;
            for locale in &options.locales {
                let localized = target.layout.clone().with_locale(locale);
                accumulate_target(
                    &localized,
                    &options.legends,
                    &wanted_categories,
                    &mut supremum,
                );
            }
        } else {
            accumulate_target(
                &target.layout,
                &options.legends,
                &wanted_categories,
                &mut supremum,
            );
        }
    }

    let total_before_dedupe: usize = supremum.values().map(|e| e.count).sum();

    let supply = if options.dedupe {
        options.existing.map(existing_supply).unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    let available: Vec<&str> = options.existing.map_or_else(
        || vec!["alpha", "mod", "accent"],
        |ks| ks.styles.iter().map(|s| s.name.as_str()).collect(),
    );
    let (items, duplicates_skipped, category_counts) = build_pack_items(
        supremum,
        &supply,
        &available,
        style_override,
        &options.legends,
    );

    let keys = pack_composed_keys(items);
    let name = options.name.filter(|n| !n.trim().is_empty()).map_or_else(
        || default_kit_name(&options.targets, &options.categories),
        |n| n.trim().to_owned(),
    );

    Ok(ComposeResult {
        kit: KitFile {
            name,
            legends: options.legends,
            keys,
            ..KitFile::default()
        },
        duplicates_skipped,
        total_before_dedupe,
        category_counts,
        locales_applied,
    })
}

fn build_pack_items(
    supremum: BTreeMap<CapKey, SupremumEntry>,
    supply: &BTreeMap<CapKey, usize>,
    available: &[&str],
    style_override: Option<&str>,
    legends: &LegendOptions,
) -> (
    Vec<(PackMeta, KeyEntry)>,
    usize,
    BTreeMap<KeyCategory, usize>,
) {
    let mut duplicates_skipped = 0usize;
    let mut category_counts: BTreeMap<KeyCategory, usize> = BTreeMap::new();
    let mut items: Vec<(PackMeta, KeyEntry)> = Vec::new();

    for ((cap, canon), info) in supremum {
        let have = supply.get(&(cap, canon)).copied().unwrap_or(0);
        let skipped = info.count.min(have);
        duplicates_skipped += skipped;
        let needed = info.count - skipped;
        if needed == 0 {
            continue;
        }

        let style = style_override.map_or_else(
            || default_style_for_cap(&info.legend, cap.shape(), available),
            str::to_owned,
        );
        let usual_sh = usual_shape(&info.legend);
        let shape_opt = (cap.shape() != usual_sh).then_some(cap.shape());
        let usual_hm = usual_homing(cap.profile(), &info.legend, cap.shape(), legends);
        let homing_opt = (cap.homing() != usual_hm).then(|| KeyHoming::from(cap.homing()));

        let mut template = KeyEntry::new(0.0, 0.0, cap.row(), &style, &info.legend);
        template.w = cap.width();
        template.h = cap.height();
        template.shape = shape_opt;
        template.homing = homing_opt;
        template.window = cap.window();

        let block = block_rank(info.category, cap.height(), cap.shape());
        for _ in 0..needed {
            items.push((
                PackMeta {
                    block,
                    row: cap.row(),
                    w: cap.width(),
                    first_y: info.first_y,
                    first_x: info.first_x,
                    legend: info.legend.clone(),
                },
                template.clone(),
            ));
        }
        *category_counts.entry(info.category).or_insert(0) += needed;
    }

    (items, duplicates_skipped, category_counts)
}

fn validate_style_override<'a>(
    style: Option<&'a str>,
    existing: Option<&Keyset>,
) -> Result<Option<&'a str>, ValidationError> {
    let Some(raw) = style else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Diagnostic::new("", "style", "bad-style", "style name cannot be empty").into());
    }
    if let Some(keyset) = existing
        && !keyset.styles.iter().any(|st| st.name == trimmed)
    {
        let available: Vec<&str> = keyset.styles.iter().map(|s| s.name.as_str()).collect();
        return Err(Diagnostic::new(
            "keyset.json",
            "styles",
            "unknown-style",
            format!(
                "keyset has no style '{trimmed}' (available: {})",
                available.join(", ")
            ),
        )
        .into());
    }
    Ok(Some(trimmed))
}

fn accumulate_target(
    layout: &Layout,
    legends: &LegendOptions,
    wanted_categories: &BTreeSet<KeyCategory>,
    supremum: &mut BTreeMap<CapKey, SupremumEntry>,
) {
    let mut eval_counts: BTreeMap<CapKey, SupremumEntry> = BTreeMap::new();
    for seat in &layout.seats {
        let cap = seat.cap_from(legends);
        let legend = seat.legend();
        let category = classify_category(legend, cap.shape());
        if !wanted_categories.contains(&category) {
            continue;
        }
        let key = (cap, own_name(legend).to_owned());
        eval_counts
            .entry(key)
            .and_modify(|e| {
                e.count += 1;
                if (seat.rect.y0, seat.rect.x0) < (e.first_y, e.first_x) {
                    e.first_y = seat.rect.y0;
                    e.first_x = seat.rect.x0;
                }
            })
            .or_insert_with(|| SupremumEntry {
                count: 1,
                legend: legend.to_owned(),
                category,
                first_y: seat.rect.y0,
                first_x: seat.rect.x0,
            });
    }

    for (key, eval) in eval_counts {
        supremum
            .entry(key)
            .and_modify(|existing| {
                existing.count = existing.count.max(eval.count);
                if (eval.first_y, eval.first_x) < (existing.first_y, existing.first_x) {
                    existing.first_y = eval.first_y;
                    existing.first_x = eval.first_x;
                }
            })
            .or_insert(eval);
    }
}

const fn block_rank(category: KeyCategory, height: f64, shape: CapShape) -> u8 {
    if height > 1.0 || matches!(shape, CapShape::Iso) {
        4
    } else {
        match category {
            KeyCategory::Alphas => 0,
            KeyCategory::Mods => 1,
            KeyCategory::Spacebars => 2,
            KeyCategory::Numpad => 3,
        }
    }
}

const fn row_order(row: SculptRow) -> u8 {
    match row {
        SculptRow::R0 => 0,
        SculptRow::R1 => 1,
        SculptRow::R2 => 2,
        SculptRow::R3 => 3,
        SculptRow::R4 => 4,
        SculptRow::R5 => 5,
    }
}

fn round_quarter(units: f64) -> f64 {
    ((units * 4.0 - 1e-9).ceil() / 4.0) + 0.0
}

fn pack_composed_keys(mut items: Vec<(PackMeta, KeyEntry)>) -> Vec<KeyEntry> {
    if items.is_empty() {
        return Vec::new();
    }

    items.sort_by(|(a, _), (b, _)| {
        a.block
            .cmp(&b.block)
            .then_with(|| row_order(a.row).cmp(&row_order(b.row)))
            .then_with(|| {
                if a.block == 2 {
                    // Spacebars: widest first within each sculpt row.
                    b.w.total_cmp(&a.w).then_with(|| a.legend.cmp(&b.legend))
                } else {
                    let row_a = (a.first_y * 4.0).round() as i64;
                    let row_b = (b.first_y * 4.0).round() as i64;
                    row_a
                        .cmp(&row_b)
                        .then_with(|| a.first_x.total_cmp(&b.first_x))
                        .then_with(|| a.w.total_cmp(&b.w))
                        .then_with(|| a.legend.cmp(&b.legend))
                }
            })
    });

    let mut y = 0.0_f64;
    let mut x = 0.0_f64;
    let mut row_h = 0.0_f64;
    let mut current_block = items[0].0.block;
    let mut current_row = items[0].0.row;

    let mut out = Vec::with_capacity(items.len());
    for (meta, mut entry) in items {
        let new_block = meta.block != current_block;
        let new_row = !new_block && meta.block != 4 && meta.row != current_row;
        let wraps = x > 0.0 && x + entry.w > MAX_ROW_WIDTH + 1e-6;

        if new_block {
            y = round_quarter(y + row_h.max(1.0) + BLOCK_GAP);
            x = 0.0;
            row_h = 0.0;
            current_block = meta.block;
            current_row = meta.row;
        } else if new_row || wraps {
            y = round_quarter(y + row_h.max(1.0));
            x = 0.0;
            row_h = 0.0;
            current_row = meta.row;
        }

        entry.x = (x * 1e6).round() / 1e6 + 0.0;
        entry.y = (y * 1e6).round() / 1e6 + 0.0;
        x = round_quarter(x + entry.w);
        row_h = row_h.max(entry.h);
        out.push(entry);
    }

    out
}

fn default_kit_name(targets: &[ComposeTarget], categories: &BTreeSet<KeyCategory>) -> String {
    let base = match targets {
        [only] => only.layout.name.clone(),
        many if many.len() <= 3 => many
            .iter()
            .map(|t| t.label.as_str())
            .collect::<Vec<_>>()
            .join(" + "),
        many => format!("Custom ({} boards)", many.len()),
    };
    if categories.len() == 1
        && let Some(&only) = categories.iter().next()
    {
        format!("{base} ({})", only.label())
    } else {
        base
    }
}

/// Re-export [`KeySpec`] check for callers that previously depended on `fusio-studio` parsing.
#[must_use]
pub fn is_letter_key_spec(legend: &str) -> bool {
    matches!(
        parse_key_spec(own_name(legend.trim())),
        Some(KeySpec::Letter(_) | KeySpec::LetterAltGr { .. })
    )
}
