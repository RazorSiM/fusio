//! New projects: what they can begin with, what that comes to, and making them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};

use fusio_core::kit::iso::{
    IsoBundle, IsoKitOptions, IsoLocale, IsoMods, ResolvedLocale, build_iso_kit,
};
use fusio_core::kit::keyset::{KEYSET_FILE, Keyset, MemoryFiles};
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::process::quiet;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{
    self, FileKind, KeysetFile, KitEntry, KitFile, LayoutRef, LegendOptions, LocaleRef, Placement,
};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::{Diagnostic, FusioError, ValidationError, files};

use crate::config::home;
use crate::kitting;
use crate::palettes::{PALETTES, Palette};
use crate::sheet::{Lying, on_sheet};

/// How a new keyset is built in the wizard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StartMode {
    /// Pick target keyboards; Fusio builds deduplicated kits automatically.
    BoardFirst,
    /// Pick raw kit presets directly.
    #[default]
    RawPresets,
}

/// How deduplicated caps from selected keyboards are grouped into kits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KitGrouping {
    /// Pack all unique caps into one Base kit.
    #[default]
    OneBaseKit,
    /// Keep a shared Base kit plus per-board add-on kits for unique delta caps.
    BasePlusAddons,
}

/// Featured target keyboards in the board-first wizard, ordered primary-first.
pub const WIZARD_BOARDS: [ExampleBoard; 12] = [
    ExampleBoard::TklAnsi,
    ExampleBoard::SeventyFiveAnsi,
    ExampleBoard::SixtyFiveAnsi,
    ExampleBoard::Hhkb7u,
    ExampleBoard::TklIso,
    ExampleBoard::TklTsangan,
    ExampleBoard::FullAnsi,
    ExampleBoard::Compact1800,
    ExampleBoard::Alice,
    ExampleBoard::FortyStaggered,
    ExampleBoard::Ortho4x12,
    ExampleBoard::Split3x6,
];

/// What a new keyset is to have.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub mode: StartMode,
    pub boards: BTreeSet<ExampleBoard>,
    pub grouping: KitGrouping,
    pub profile: ProfileId,
    /// The row in front of the lower letters. `None`: the usual one of the profile.
    pub bottom_row: Option<SculptRow>,
    pub kits: BTreeSet<KitPreset>,
    /// Optional ISO / regional language locales to include in the new keyset.
    pub iso_locales: BTreeSet<IsoLocale>,
    pub palette: &'static Palette,
    /// How modifiers print.
    pub modifiers: ModifierForm,
    /// A second script on the letters.
    pub script: Option<Script>,
    /// Whether the second script replaces Latin (`true`) or sits beside it (`false`, default).
    pub script_only: bool,
    pub keyboard: FirstKeyboard,
}

/// The keyboard that shows the caps of a new keyset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FirstKeyboard {
    /// The one that shows most of them.
    #[default]
    Best,
    None,
    /// This one, or the best one if the kits do not cover it.
    This(ExampleBoard),
}

/// Ready-made choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaffold {
    /// A tenkeyless base kit and a numpad.
    Tkl,
    /// The same in SA profile.
    Sa,
    /// A tenkeyless base, and what an Alice and a tsangan board need besides.
    Alice,
    /// A 40% board, and what a split one needs besides.
    Forty,
}

impl Scaffold {
    pub const ALL: [Self; 4] = [Self::Tkl, Self::Sa, Self::Alice, Self::Forty];

    #[must_use]
    pub fn start(self) -> Start {
        let (profile, kits): (_, &[KitPreset]) = match self {
            Self::Tkl => (ProfileId::Cherry, &[KitPreset::TklBase, KitPreset::Numpad]),
            Self::Sa => (ProfileId::Sa, &[KitPreset::TklBase, KitPreset::Numpad]),
            Self::Alice => (
                ProfileId::Cherry,
                &[KitPreset::TklBase, KitPreset::Alice, KitPreset::Tsangan],
            ),
            Self::Forty => (ProfileId::Cherry, &[KitPreset::Forty, KitPreset::Split]),
        };
        let boards: &[ExampleBoard] = match self {
            Self::Tkl | Self::Sa => &[ExampleBoard::TklAnsi, ExampleBoard::FullAnsi],
            Self::Alice => &[
                ExampleBoard::TklAnsi,
                ExampleBoard::Alice,
                ExampleBoard::TklTsangan,
            ],
            Self::Forty => &[ExampleBoard::Ortho4x12, ExampleBoard::Split3x6],
        };
        Start {
            mode: StartMode::RawPresets,
            boards: boards.iter().copied().collect(),
            grouping: KitGrouping::OneBaseKit,
            profile,
            bottom_row: None,
            kits: kits.iter().copied().collect(),
            iso_locales: BTreeSet::new(),
            palette: &PALETTES[0],
            modifiers: ModifierForm::default(),
            script: None,
            script_only: false,
            keyboard: FirstKeyboard::default(),
        }
    }

    /// The same ready-made choice in board-first deduplicated mode.
    #[must_use]
    pub fn board_first(self) -> Start {
        let mut start = self.start();
        start.mode = StartMode::BoardFirst;
        start
    }

    /// Cached deduplicated cap count for [`Self::board_first`].
    #[must_use]
    pub fn board_first_caps(self) -> usize {
        static CAPS: [OnceLock<usize>; 4] = [const { OnceLock::new() }; 4];
        let idx = match self {
            Self::Tkl => 0,
            Self::Sa => 1,
            Self::Alice => 2,
            Self::Forty => 3,
        };
        let slot = &CAPS[idx];
        if let Some(&caps) = slot.get() {
            return caps;
        }
        let start = self.board_first();
        match kitting::build_board_first_kits(
            &start.ordered_boards(),
            start.rows(),
            start.modifiers,
            start.script,
        ) {
            Ok(plan) => *slot.get_or_init(|| plan.total_caps),
            Err(_) => 0,
        }
    }
}

/// What a kit is called in the files of a new project.
#[must_use]
pub fn kit_id(preset: KitPreset) -> &'static str {
    match preset {
        KitPreset::TklBase => "base",
        other => other.as_str(),
    }
}

/// Schema files written into `schema/` when a new project includes JSON Schemas.
pub const SCHEMA_FILES: [FileKind; 4] = [
    FileKind::Keyset,
    FileKind::Kit,
    FileKind::Layout,
    FileKind::Locale,
];

/// Exact file-generation counts for a [`Start`] configuration (including any ISO add-on kit and
/// localized placements).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartSummary {
    /// Number of kit JSON files that will be written (`kits/*.json`).
    pub kits: usize,
    /// Total number of keycaps across all generated kits.
    pub caps: usize,
    /// Number of board placements in `keyset.json`.
    pub placements: usize,
    /// Number of JSON Schema files written when `has_schemas` is enabled.
    pub schemas: usize,
}

/// What a [`Start`] comes to, for people to look at before it is made.
#[derive(Debug, Clone)]
pub struct Outlook {
    /// The keyset as it would be loaded.
    pub keyset: Arc<Keyset>,
    /// The example boards that its kits cover, those first that show most of them.
    pub keyboards: Vec<ExampleBoard>,
    /// The one that it begins with (or is currently previewed).
    pub keyboard: Option<ExampleBoard>,
    /// Total redundant caps avoided through deduplication in board-first mode.
    pub deduped_count: usize,
    /// Per-board cap contribution: primary board's count, or delta caps for each other board.
    pub board_deltas: BTreeMap<ExampleBoard, usize>,
    /// Cap count breakdown of the add-on split (`(id, name, caps)`) for the grouping toggle.
    pub addon_kits: Vec<(String, String, usize)>,
}

impl Outlook {
    /// Exact counts of kits, caps, placements, and schemas for this outlook.
    #[must_use]
    pub fn summary(&self) -> StartSummary {
        StartSummary {
            kits: self.keyset.kits.len(),
            caps: self.keyset.keys().count(),
            placements: self.keyset.placements.len(),
            schemas: SCHEMA_FILES.len(),
        }
    }
}

impl Start {
    /// Default board-first starter: starts with TKL so extra keyboards can be toggled cleanly.
    #[must_use]
    pub fn board_first() -> Self {
        let mut start = Scaffold::Tkl.board_first();
        start.boards = [ExampleBoard::TklAnsi].into_iter().collect();
        start
    }

    /// Whether no kits or boards are currently selected.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self.mode {
            StartMode::BoardFirst => self.boards.is_empty(),
            StartMode::RawPresets => self.kits.is_empty(),
        }
    }

    /// Selected boards in deterministic wizard order (primary first).
    #[must_use]
    pub fn ordered_boards(&self) -> Vec<ExampleBoard> {
        let mut out: Vec<ExampleBoard> = WIZARD_BOARDS
            .iter()
            .copied()
            .filter(|b| self.boards.contains(b))
            .collect();
        for &b in &self.boards {
            if !out.contains(&b) {
                out.push(b);
            }
        }
        out
    }

    /// Toggle a target board on or off in board-first mode.
    pub fn turn_board(&mut self, board: ExampleBoard) {
        if !self.boards.remove(&board) {
            self.boards.insert(board);
        }
    }

    #[must_use]
    pub fn rows(&self) -> Rows {
        Rows::new(self.profile, self.bottom_row).unwrap_or_else(|_| self.profile.into())
    }

    /// The rows that caps of a profile can have in front of the lower letters.
    pub fn bottom_rows(profile: ProfileId) -> impl Iterator<Item = SculptRow> {
        let rows = [SculptRow::R3, SculptRow::R4, SculptRow::R5].into_iter();
        rows.filter(move |row| Rows::new(profile, Some(*row)).is_ok())
    }

    /// Take another profile, with its usual row at the bottom.
    pub fn set_profile(&mut self, profile: ProfileId) {
        if self.profile != profile {
            self.profile = profile;
            self.bottom_row = None;
        }
    }

    /// Take a kit, or leave it out.
    pub fn turn(&mut self, preset: KitPreset) {
        if !self.kits.remove(&preset) {
            self.kits.insert(preset);
        }
    }

    /// Toggle an ISO regional locale on or off.
    pub fn turn_iso_locale(&mut self, locale: IsoLocale) {
        if !self.iso_locales.remove(&locale) {
            self.iso_locales.insert(locale);
        }
    }

    /// Toggle an ISO bundle's locales: if every member of the bundle is already selected, remove
    /// only those members (preserving any other selected locales); otherwise add all missing
    /// members of the bundle.
    pub fn toggle_iso_bundle(&mut self, bundle: IsoBundle) {
        let members = bundle.locales();
        if members
            .iter()
            .all(|locale| self.iso_locales.contains(locale))
        {
            for locale in members {
                self.iso_locales.remove(locale);
            }
        } else {
            self.iso_locales.extend(members.iter().copied());
        }
    }

    /// How many keys a kit has with these rows.
    #[must_use]
    pub fn keys_of(&self, preset: KitPreset) -> usize {
        preset.kit_of(self.rows()).keys.len()
    }

    /// How many caps all of it has (including any generated ISO locale caps).
    #[must_use]
    pub fn caps(&self) -> usize {
        if self.iso_locales.is_empty() {
            return match self.mode {
                StartMode::RawPresets => self.kits.iter().map(|&preset| self.keys_of(preset)).sum(),
                StartMode::BoardFirst => kitting::build_board_first_kits(
                    &self.ordered_boards(),
                    self.rows(),
                    self.modifiers,
                    self.script,
                )
                .map_or(0, |plan| plan.total_caps),
            };
        }
        match self.mode {
            StartMode::RawPresets => {
                let Ok((mut file, kits)) = self.parts("Plan") else {
                    return 0;
                };
                let mut named: Vec<(String, KitFile)> = kits
                    .into_iter()
                    .map(|(preset, kit)| (kit_id(preset).to_owned(), kit))
                    .collect();
                if append_iso_to_raw(&mut file, &mut named, self).is_err() {
                    return 0;
                }
                named.iter().map(|(_, kit)| kit.keys.len()).sum()
            }
            StartMode::BoardFirst => self
                .parts_board_first("Plan")
                .map_or(0, |(_, kits, _, _, _)| {
                    kits.iter().map(|(_, kit)| kit.keys.len()).sum()
                }),
        }
    }

    /// Exact counts of kits, caps, placements, and schemas that this configuration produces.
    pub fn summary(&self) -> Result<StartSummary, FusioError> {
        Ok(self.outlook("Plan")?.summary())
    }

    /// Its kits, and the keyset without a keyboard.
    fn parts(&self, name: &str) -> Result<(KeysetFile, Vec<(KitPreset, KitFile)>), FusioError> {
        if self.kits.is_empty() {
            let message = "a keyset needs at least one kit";
            return Err(Diagnostic::new("", "", "no-kits", message).into());
        }
        let rows = self.rows();
        let template = ProjectTemplate::Minimal.files(name, rows)?;
        let mut problems = ValidationError::new();
        let keyset = template.iter().find(|(file, _)| file == KEYSET_FILE);
        let keyset = keyset.and_then(|(file, text)| schema::read(text, file, &mut problems));
        let mut keyset: KeysetFile = keyset.ok_or(problems)?;
        self.palette.dress(&mut keyset, self.script.is_some());
        let kits = self.kits.iter().map(|&preset| {
            let mut kit = preset.kit_of(rows);
            kit.legends = LegendOptions {
                mods: self.modifiers,
                script: self.script,
                script_only: self.script_only && self.script.is_some(),
                ..LegendOptions::default()
            };
            (preset, kit)
        });
        let kits: Vec<_> = kits.collect();
        let lying: Vec<Lying> = kits.iter().map(|(of, kit)| lying(*of, kit)).collect();
        let places = on_sheet(&lying, keyset.size);
        let entries = kits.iter().zip(places).map(|((preset, _), at)| KitEntry {
            kit: kit_id(*preset).to_owned(),
            at,
        });
        keyset.kits = entries.collect();
        Ok((keyset, kits))
    }

    /// Build deduplicated kits for board-first mode. Returns `(keyset, named_kits, deduped_count, addon_summary)`.
    #[expect(
        clippy::too_many_lines,
        reason = "composes board-first base, grouping, optional ISO locales, style fallback and layout"
    )]
    fn parts_board_first(&self, name: &str) -> Result<BoardFirstBuilt, FusioError> {
        let ordered = self.ordered_boards();
        if ordered.is_empty() {
            let message = "choose at least one keyboard to begin with";
            return Err(Diagnostic::new("", "", "no-kits", message).into());
        }
        let rows = self.rows();
        let template = ProjectTemplate::Minimal.files(name, rows)?;
        let mut problems = ValidationError::new();
        let keyset = template.iter().find(|(file, _)| file == KEYSET_FILE);
        let keyset = keyset.and_then(|(file, text)| schema::read(text, file, &mut problems));
        let mut keyset: KeysetFile = keyset.ok_or(problems)?;
        self.palette.dress(&mut keyset, self.script.is_some());

        let plan = kitting::build_board_first_kits(&ordered, rows, self.modifiers, self.script)?;
        let per_board_added = plan.per_board_added;
        let mut addon_kits: Vec<(String, String, usize)> = plan
            .kits
            .iter()
            .map(|k| (k.id.clone(), k.name.clone(), k.kit.keys.len()))
            .collect();

        let mut named_kits: Vec<(String, KitFile)> =
            if self.grouping == KitGrouping::OneBaseKit && plan.kits.len() > 1 {
                let mut iter = plan.kits.into_iter();
                let mut base = iter.next().expect("non-empty").kit;
                let mut extra = Vec::new();
                for addon in iter {
                    extra.extend(addon.kit.keys);
                }
                let start_y = base
                    .keys
                    .iter()
                    .map(|k| kitting::entry_bounds(k).y1)
                    .fold(0.0_f64, f64::max);
                let start_y = if start_y > 0.0 {
                    ((start_y + 0.5) * 4.0).ceil() / 4.0
                } else {
                    0.0
                };
                kitting::pack_entries(&mut extra, start_y);
                base.keys.extend(extra);
                vec![("base".to_owned(), base)]
            } else {
                plan.kits.into_iter().map(|k| (k.id, k.kit)).collect()
            };

        // Append deduplicated ISO locale kit when the wizard selects regional ISO support.
        if !self.iso_locales.is_empty() {
            let existing = load_named(&keyset, &named_kits)?;
            let locales: Vec<ResolvedLocale> = self
                .iso_locales
                .iter()
                .copied()
                .map(ResolvedLocale::builtin)
                .collect();
            let mut built = build_iso_kit(IsoKitOptions {
                name: None,
                locales,
                rows,
                full: false,
                iso_mods: IsoMods::Basic,
                existing: Some(&existing),
                dedupe: true,
                legends: LegendOptions {
                    mods: self.modifiers,
                    script: self.script,
                    script_only: self.script_only && self.script.is_some(),
                    ..LegendOptions::default()
                },
            })?;
            if !built.kit.keys.is_empty() {
                let taken_ids: Vec<&str> =
                    addon_kits.iter().map(|(id, _, _)| id.as_str()).collect();
                let iso_id =
                    crate::edit::free_name(&iso_kit_slug(&self.iso_locales), "-", taken_ids);
                let taken_names: Vec<&str> = addon_kits
                    .iter()
                    .map(|(_, name, _)| name.as_str())
                    .collect();
                built.kit.name = crate::edit::free_name(&built.kit.name, " ", taken_names);
                addon_kits.push((iso_id.clone(), built.kit.name.clone(), built.kit.keys.len()));
                if self.grouping == KitGrouping::OneBaseKit {
                    let base = &mut named_kits[0].1;
                    let start_y = base
                        .keys
                        .iter()
                        .map(|k| kitting::entry_bounds(k).y1)
                        .fold(0.0_f64, f64::max);
                    let start_y = if start_y > 0.0 {
                        ((start_y + 0.5) * 4.0).ceil() / 4.0
                    } else {
                        0.0
                    };
                    let mut extra = built.kit.keys;
                    kitting::pack_entries(&mut extra, start_y);
                    base.keys.extend(extra);
                } else {
                    named_kits.push((iso_id, built.kit));
                }
            }
        }

        // Ensure every key's style exists in the dressed palette and apply script_only preference.
        let fallback_style = keyset.styles.names().next().map(str::to_owned);
        for (_, kit) in &mut named_kits {
            kit.legends.script_only = self.script_only && self.script.is_some();
            for key in &mut kit.keys {
                if !keyset.styles.contains(&key.style)
                    && let Some(ref fallback) = fallback_style
                {
                    key.style.clone_from(fallback);
                }
            }
        }

        // Stack kits vertically on the sheet with clean non-overlapping gaps.
        let mut cursor_y = 0.0_f64;
        let mut entries = Vec::with_capacity(named_kits.len());
        for (id, kit) in &named_kits {
            let max_y = kit
                .keys
                .iter()
                .map(|k| kitting::entry_bounds(k).y1)
                .fold(0.0_f64, f64::max);
            entries.push(KitEntry {
                kit: id.clone(),
                at: [0.0, cursor_y],
            });
            cursor_y = ((cursor_y + max_y + 0.75) * 4.0).ceil() / 4.0;
        }
        keyset.kits = entries;
        Ok((
            keyset,
            named_kits,
            plan.deduped_count,
            addon_kits,
            per_board_added,
        ))
    }

    /// What it comes to. This loads the keyset and tries every example board, which takes a moment.
    pub fn outlook(&self, name: &str) -> Result<Outlook, FusioError> {
        if self.mode == StartMode::BoardFirst {
            let (file, kits, deduped_count, addon_kits, per_board_added) =
                self.parts_board_first(name)?;
            let selected = self.ordered_boards();
            let base_loaded = load_named(&file, &kits)?;
            let (file, added_tkl_iso) =
                with_board_placements(file, &base_loaded, &selected, &self.iso_locales);
            let mut preview_boards = selected.clone();
            if added_tkl_iso && !preview_boards.contains(&ExampleBoard::TklIso) {
                preview_boards.push(ExampleBoard::TklIso);
            }
            let keyset = load_named(&file, &kits)?;
            let primary_iso = primary_iso_locale(&self.iso_locales);
            let board_deltas =
                compute_board_deltas(&keyset, &selected, &per_board_added, primary_iso);
            let keyboard = match self.keyboard {
                FirstKeyboard::This(b) if preview_boards.contains(&b) => Some(b),
                FirstKeyboard::None => None,
                _ => preview_boards.first().copied(),
            };
            return Ok(Outlook {
                keyset: Arc::new(keyset),
                keyboards: preview_boards,
                keyboard,
                deduped_count,
                board_deltas,
                addon_kits,
            });
        }
        let (mut file, kits) = self.parts(name)?;
        let mut named: Vec<(String, KitFile)> = kits
            .iter()
            .map(|(preset, kit)| (kit_id(*preset).to_owned(), kit.clone()))
            .collect();
        if !self.iso_locales.is_empty() {
            append_iso_to_raw(&mut file, &mut named, self)?;
        }
        let first_iso = primary_iso_locale(&self.iso_locales);
        let (keyset, keyboards) = covered_named(&file, &named, first_iso)?;
        let keyboard = self.chosen(&keyboards);
        let keyset = match keyboard {
            Some(board) => {
                let locale = is_iso_board(board)
                    .then_some(first_iso)
                    .flatten()
                    .map(LocaleRef::Builtin);
                load_named(&with_keyboard(file, board, locale), &named)?
            }
            None => keyset,
        };
        Ok(Outlook {
            keyset: Arc::new(keyset),
            keyboards,
            keyboard,
            deduped_count: 0,
            board_deltas: BTreeMap::new(),
            addon_kits: Vec::new(),
        })
    }

    fn chosen(&self, covered: &[ExampleBoard]) -> Option<ExampleBoard> {
        let best = covered.first().copied();
        match self.keyboard {
            FirstKeyboard::None => None,
            FirstKeyboard::This(board) if covered.contains(&board) => Some(board),
            FirstKeyboard::Best | FirstKeyboard::This(_) => best,
        }
    }

    /// The files of a project with this name, by their paths in its folder, in the order to write
    /// them. With `has_schemas`, editors know what can be in them.
    pub fn files(
        &self,
        name: &str,
        has_schemas: bool,
    ) -> Result<Vec<(String, String)>, FusioError> {
        let (mut keyset, mut named_kits) = if self.mode == StartMode::BoardFirst {
            let (file, kits, _, _, _) = self.parts_board_first(name)?;
            let ordered = self.ordered_boards();
            let base_loaded = load_named(&file, &kits)?;
            let (file, _) = with_board_placements(file, &base_loaded, &ordered, &self.iso_locales);
            (file, kits)
        } else {
            let (mut keyset, kits) = self.parts(name)?;
            let mut named: Vec<(String, KitFile)> = kits
                .into_iter()
                .map(|(preset, kit)| (kit_id(preset).to_owned(), kit))
                .collect();
            if !self.iso_locales.is_empty() {
                append_iso_to_raw(&mut keyset, &mut named, self)?;
            }
            let first_iso = primary_iso_locale(&self.iso_locales);
            let (_, keyboards) = covered_named(&keyset, &named, first_iso)?;
            if let Some(board) = self.chosen(&keyboards) {
                let locale = is_iso_board(board)
                    .then_some(first_iso)
                    .flatten()
                    .map(LocaleRef::Builtin);
                keyset = with_keyboard(keyset, board, locale);
            }
            (keyset, named)
        };
        let mut files = Vec::new();
        if has_schemas {
            for kind in SCHEMA_FILES {
                let path = format!("schema/{}", kind.schema_file());
                files.push((path, schema::write(&kind.schema())?));
            }
            keyset.schema = Some(schema_link(FileKind::Keyset));
            for (_, kit) in &mut named_kits {
                kit.schema = Some(schema_link(FileKind::Kit));
            }
        }
        for (id, kit) in &named_kits {
            files.push((format!("kits/{id}.json"), schema::write(kit)?));
        }
        // The keyset comes last: until then, there is no project that lacks its kits.
        files.push((KEYSET_FILE.to_owned(), schema::write(&keyset)?));
        Ok(files)
    }
}

type BoardFirstBuilt = (
    KeysetFile,
    Vec<(String, KitFile)>,
    usize,
    Vec<(String, String, usize)>,
    BTreeMap<ExampleBoard, usize>,
);

fn load_named(keyset: &KeysetFile, kits: &[(String, KitFile)]) -> Result<Keyset, FusioError> {
    let mut memory = MemoryFiles::default();
    for (id, kit) in kits {
        memory
            .files
            .insert(format!("kits/{id}.json"), schema::write(kit)?);
    }
    memory
        .files
        .insert(KEYSET_FILE.to_owned(), schema::write(keyset)?);
    let loaded = Keyset::load_draft(Path::new(""), &memory);
    match loaded.keyset {
        Some(keyset) if loaded.diagnostics.is_empty() => Ok(keyset),
        _ => Err(ValidationError {
            diagnostics: loaded.diagnostics,
        }
        .into()),
    }
}

fn iso_kit_slug(locales: &BTreeSet<IsoLocale>) -> String {
    for &bundle in IsoBundle::ALL {
        let members: BTreeSet<IsoLocale> = bundle.locales().iter().copied().collect();
        if *locales == members {
            return bundle.as_str().to_owned();
        }
    }
    if locales.len() == 1 {
        return locales.iter().next().unwrap().as_str().to_owned();
    }
    "iso-intl".to_owned()
}

fn is_iso_board(board: ExampleBoard) -> bool {
    matches!(board, ExampleBoard::TklIso | ExampleBoard::AliceArrowsIso)
}

fn primary_iso_locale(iso_locales: &BTreeSet<IsoLocale>) -> Option<IsoLocale> {
    iso_locales
        .iter()
        .copied()
        .find(|&l| l != IsoLocale::Iso)
        .or_else(|| iso_locales.iter().next().copied())
}

fn board_covered(keyset: &Keyset, board: ExampleBoard, locale: Option<IsoLocale>) -> bool {
    let Ok(mut layout) = Layout::new(&board.layout(), board.as_str(), keyset.rows()) else {
        return false;
    };
    if let Some(iso) = locale {
        layout = layout.with_locale(&ResolvedLocale::builtin(iso));
    }
    let placed = place(keyset, &layout, None);
    Coverage::new(&placed).totals.missing == 0
}

fn append_iso_to_raw(
    keyset: &mut KeysetFile,
    named: &mut Vec<(String, KitFile)>,
    start: &Start,
) -> Result<(), FusioError> {
    let existing = load_named(keyset, named)?;
    let locales: Vec<ResolvedLocale> = start
        .iso_locales
        .iter()
        .copied()
        .map(ResolvedLocale::builtin)
        .collect();
    let mut built = build_iso_kit(IsoKitOptions {
        name: None,
        locales,
        rows: start.rows(),
        full: false,
        iso_mods: IsoMods::Basic,
        existing: Some(&existing),
        dedupe: true,
        legends: LegendOptions {
            mods: start.modifiers,
            script: start.script,
            script_only: start.script_only && start.script.is_some(),
            ..LegendOptions::default()
        },
    })?;
    if built.kit.keys.is_empty() {
        return Ok(());
    }
    let taken_ids: Vec<&str> = named.iter().map(|(id, _)| id.as_str()).collect();
    let id = crate::edit::free_name(&iso_kit_slug(&start.iso_locales), "-", taken_ids);
    let taken_names: Vec<&str> = named.iter().map(|(_, kit)| kit.name.as_str()).collect();
    built.kit.name = crate::edit::free_name(&built.kit.name, " ", taken_names);
    let bottom = existing
        .kits
        .iter()
        .map(|k| k.at.y + k.bounds().y1)
        .fold(0.0_f64, f64::max);
    let y = ((bottom + 0.75) * 4.0).ceil() / 4.0;
    keyset.kits.push(KitEntry {
        kit: id.clone(),
        at: [0.0, y],
    });
    named.push((id, built.kit));
    Ok(())
}

fn with_board_placements(
    mut keyset: KeysetFile,
    loaded: &Keyset,
    boards: &[ExampleBoard],
    iso_locales: &BTreeSet<IsoLocale>,
) -> (KeysetFile, bool) {
    let all_kits: Vec<String> = keyset.kits.iter().map(|entry| entry.kit.clone()).collect();
    let primary_iso = primary_iso_locale(iso_locales);
    let mut has_iso_board = false;
    for &board in boards {
        let locale = if is_iso_board(board) {
            has_iso_board = true;
            primary_iso
                .filter(|&iso| board_covered(loaded, board, Some(iso)))
                .map(LocaleRef::Builtin)
        } else {
            None
        };
        let placement = Placement {
            layout: LayoutRef::Example(board),
            locale,
            kits: all_kits.clone(),
            fill: None,
            swap: schema::NameMap::default(),
            camera: schema::KeyboardCameras::default(),
            case: None,
        };
        keyset.placements.insert(board.as_str(), placement);
    }
    let mut added_tkl_iso = false;
    if let Some(iso) = primary_iso
        && !has_iso_board
        && board_covered(loaded, ExampleBoard::TklIso, Some(iso))
    {
        keyset.placements.insert(
            ExampleBoard::TklIso.as_str(),
            Placement {
                layout: LayoutRef::Example(ExampleBoard::TklIso),
                locale: Some(LocaleRef::Builtin(iso)),
                kits: all_kits,
                fill: None,
                swap: schema::NameMap::default(),
                camera: schema::KeyboardCameras::default(),
                case: None,
            },
        );
        added_tkl_iso = true;
    }
    (keyset, added_tkl_iso)
}

/// Compute per-board cap contributions for all featured wizard boards:
/// - selected boards use their exact incremental contribution from `build_board_first_kits`
///   (guaranteed to sum to `total_caps`),
/// - unselected boards use how many additional caps adding them would require.
fn compute_board_deltas(
    keyset: &Keyset,
    selected: &[ExampleBoard],
    per_board_added: &BTreeMap<ExampleBoard, usize>,
    primary_iso: Option<IsoLocale>,
) -> BTreeMap<ExampleBoard, usize> {
    let rows = keyset.rows();
    let mut out = BTreeMap::new();
    for &board in &WIZARD_BOARDS {
        if selected.contains(&board) {
            if let Some(&added) = per_board_added.get(&board) {
                out.insert(board, added);
            }
            continue;
        }
        let Ok(mut layout) = Layout::new(&board.layout(), board.as_str(), rows) else {
            continue;
        };
        if is_iso_board(board)
            && let Some(iso) = primary_iso
        {
            layout = layout.with_locale(&ResolvedLocale::builtin(iso));
        }
        let delta = kitting::board_delta_as_designed(keyset, &layout);
        out.insert(board, delta.keys_to_add.len());
    }
    out
}

/// How a project's files name the schema of their kind, if the project has the schemas.
#[must_use]
pub fn schema_link(kind: FileKind) -> String {
    let up = if kind == FileKind::Keyset { "" } else { "../" };
    format!("{up}schema/{}", kind.schema_file())
}

/// How a ready-made kit goes together with others on the sheet.
fn lying(preset: KitPreset, kit: &KitFile) -> Lying {
    let end = |edge: fn(&schema::KeyEntry) -> f64| kit.keys.iter().map(edge).fold(0.0, f64::max);
    let size = [end(|key| key.x + key.w), end(|key| key.y + key.h)];
    match preset {
        KitPreset::Numpad => Lying::Beside(size),
        // The digits are below a row of F keys.
        KitPreset::TklBase | KitPreset::Iso => Lying::Board { size, digits: 1.25 },
        KitPreset::SixtyFive | KitPreset::Hhkb | KitPreset::Forty | KitPreset::FortyStaggered => {
            Lying::Board { size, digits: 0.0 }
        }
        KitPreset::Tsangan | KitPreset::Alice | KitPreset::Split => Lying::Alone(size),
    }
}

/// The keyset loaded, and the example boards that it has the right cap for on every seat: those first
/// that take caps from most of its kits, and of these the largest.
fn covered_named(
    file: &KeysetFile,
    kits: &[(String, KitFile)],
    primary_iso: Option<IsoLocale>,
) -> Result<(Keyset, Vec<ExampleBoard>), FusioError> {
    let keyset = load_named(file, kits)?;
    let mut found = Vec::new();
    for &board in ExampleBoard::ALL {
        let mut layout = Layout::load(&LayoutRef::Example(board), keyset.rows())?;
        if is_iso_board(board)
            && let Some(iso) = primary_iso
        {
            layout = layout.with_locale(&ResolvedLocale::builtin(iso));
        }
        let placed = place(&keyset, &layout, None);
        let totals = Coverage::new(&placed).totals;
        if totals.as_designed == totals.seats {
            let kits = placed.caps.iter().filter_map(|cap| cap.from);
            let kits: BTreeSet<&str> = kits.map(|(kit, _)| &*kit.id).collect();
            found.push((kits.len(), totals.seats, board));
        }
    }
    found.sort_by_key(|(kits, seats, _)| Reverse((*kits, *seats)));
    let boards = found.into_iter().map(|(_, _, board)| board).collect();
    Ok((keyset, boards))
}

fn with_keyboard(
    mut keyset: KeysetFile,
    board: ExampleBoard,
    locale: Option<LocaleRef>,
) -> KeysetFile {
    let placement = Placement {
        layout: LayoutRef::Example(board),
        locale,
        kits: keyset.kits.iter().map(|entry| entry.kit.clone()).collect(),
        fill: None,
        swap: schema::NameMap::default(),
        camera: schema::KeyboardCameras::default(),
        case: None,
    };
    keyset.placements.insert("desk", placement);
    keyset
}

// ---------------------------------------------------------------------------------- where it goes

/// The longest name of a project's folder, in characters. What systems allow is about 255 bytes, and
/// nobody reads that much.
const LONGEST: usize = 60;

/// The place of a new project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// The folder that will be made, or why there can be none.
    pub folder: Result<PathBuf, String>,
    pub git: Git,
}

/// Whether a new project can have a Git repository of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Git {
    Ready,
    /// The program is not there.
    Missing,
    /// This folder is one already, and the project would be in it.
    Inside(PathBuf),
}

/// Look at the place that a project of this name would have. `parent` is as somebody types it.
#[must_use]
pub fn look_at_site(name: &str, parent: &str) -> Site {
    let parent = full(parent);
    let folder = folder_for(name, &parent).map_err(|error| said(&error));
    Site {
        git: git_for(folder.as_ref().unwrap_or(&parent)),
        folder,
    }
}

/// The folder of a project of this name, if it can be made in this one.
fn folder_for(name: &str, parent: &Path) -> Result<PathBuf, FusioError> {
    let problem = |code, message: String| Err(Diagnostic::new("", "", code, message).into());
    if !parent.is_absolute() {
        let message = "a new project needs a whole path to go into, such as ~/keysets";
        return problem("bad-folder", message.to_owned());
    }
    let mut above = parent.ancestors().filter(|folder| folder.exists());
    if let Some(file) = above.next().filter(|above| !above.is_dir()) {
        let message = format!("{} is a file and no folder", short(file));
        return problem("bad-folder", message);
    }
    let folder = parent.join(folder_name(name)?);
    if !is_free(&folder) {
        let message = format!("{} is there already: choose another name", short(&folder));
        return problem("file-exists", message);
    }
    Ok(folder)
}

/// Whether a project can go into a folder: it is not there, or has nothing in it but a repository.
fn is_free(folder: &Path) -> bool {
    match fs::read_dir(folder) {
        Ok(files) => files.flatten().all(|file| file.file_name() == ".git"),
        Err(error) => error.kind() == ErrorKind::NotFound,
    }
}

fn git_for(folder: &Path) -> Git {
    let mut above = folder.ancestors();
    if let Some(folder) = above.find(|folder| folder.join(".git").exists()) {
        return Git::Inside(folder.to_owned());
    }
    let mut git = quiet("git");
    let answer = git.arg("--version").stdout(Stdio::null()).status();
    match answer {
        Ok(status) if status.success() => Git::Ready,
        _ => Git::Missing,
    }
}

/// The path that somebody means: `~` is their own folder.
#[must_use]
pub fn full(path: &str) -> PathBuf {
    let path = path.trim();
    let own = path.strip_prefix('~');
    let own = own.filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
    match (own, home()) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(path),
    }
}

/// A path as people write it, with `~` for their own folder.
#[must_use]
pub fn short(path: &Path) -> String {
    let own = home().and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned));
    match own {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => {
            let parts = rest.components().map(Component::as_os_str);
            let parts = parts.map(|part| part.to_string_lossy().into_owned());
            format!("~/{}", parts.collect::<Vec<_>>().join("/"))
        }
        None => path.display().to_string(),
    }
}

/// The name of a project's folder: `First Pour` is in `first-pour`.
pub(crate) fn folder_name(name: &str) -> Result<String, FusioError> {
    let bad = |message| Err(Diagnostic::new("", "", "bad-name", message).into());
    if name.trim().is_empty() {
        return bad("the keyset needs a name".to_owned());
    }
    let parts = name.split(|c: char| !(c.is_alphanumeric() || "-_.".contains(c)));
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    let folder = parts.join("-").to_lowercase();
    let folder: String = folder.chars().take(LONGEST).collect();
    let folder = folder.trim_end_matches(['-', '.']);
    match files::unfit(folder) {
        None => Ok(folder.to_owned()),
        Some(_) => bad(format!(
            "no folder can have a name like '{}': use some letters or digits",
            name.trim()
        )),
    }
}

/// A name for a new keyset that has no folder there yet: `My keyset`, or `My keyset 2`.
#[must_use]
pub fn new_name(parent: &Path) -> String {
    const NAME: &str = "My keyset";
    let more = (2..100).map(|n| format!("{NAME} {n}"));
    let mut names = std::iter::once(NAME.to_owned()).chain(more);
    let is_free = |name: &String| folder_name(name).is_ok_and(|own| is_free(&parent.join(own)));
    names.find(is_free).unwrap_or_else(|| NAME.to_owned())
}

/// What is wrong, in words for a window.
#[must_use]
pub fn said(error: &FusioError) -> String {
    match error {
        FusioError::Validation(problems) => {
            let messages = problems.diagnostics.iter().map(|problem| &*problem.message);
            messages.collect::<Vec<_>>().join(". ")
        }
        error => error.to_string(),
    }
}

// ------------------------------------------------------------------------------------- making it

/// A new project that somebody has asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub name: String,
    /// The folder that its own goes into.
    pub parent: PathBuf,
    pub start: Start,
    /// Whether it gets a Git repository.
    pub has_git: bool,
    /// Whether it gets the JSON Schemas, and its files name them.
    pub has_schemas: bool,
}

/// A project that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub folder: PathBuf,
    /// Why it has no Git repository, if it was to have one.
    pub without_git: Option<String>,
}

impl Order {
    /// Write the project. A repository that cannot be made is no reason to have no project.
    pub fn make(&self) -> Result<Made, FusioError> {
        let name = self.name.trim();
        let folder = folder_for(name, &self.parent)?;
        for (file, text) in self.start.files(name, self.has_schemas)? {
            files::create(&folder.join(file), text.as_bytes())?;
        }
        let without_git = self.has_git.then(|| start_git(&folder).err()).flatten();
        Ok(Made {
            folder,
            without_git,
        })
    }
}

/// What Git is to leave alone: what Fusio makes from the other files.
const IGNORED: &str = "/build/\n/renders/\n";

/// Make a folder a Git repository, without a commit: what is in the first one is for people to say.
fn start_git(folder: &Path) -> Result<(), String> {
    let git = quiet("git")
        .args(["init", "--quiet"])
        .current_dir(folder)
        .stdin(Stdio::null())
        .output();
    let git = git.map_err(|error| match error.kind() {
        ErrorKind::NotFound => "git is not installed".to_owned(),
        _ => error.to_string(),
    })?;
    if !git.status.success() {
        let words = String::from_utf8_lossy(&git.stderr);
        let first = words.lines().find(|line| !line.trim().is_empty());
        return Err(first.unwrap_or("git gives no reason").trim().to_owned());
    }
    let ignored: io::Result<()> = fs::write(folder.join(".gitignore"), IGNORED);
    ignored.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_have_names_that_every_system_takes() {
        assert_eq!(folder_name("First Pour").unwrap(), "first-pour");
        assert_eq!(folder_name(" ../a\\b:c ").unwrap(), "..-a-b-c");
        assert_eq!(folder_name("a / b").unwrap(), "a-b");
        assert_eq!(folder_name("\u{65e5}\u{672c}").unwrap(), "\u{65e5}\u{672c}");
        assert_eq!(folder_name(&"long name ".repeat(40)).unwrap().len(), 59);
        for bad in ["", "   ", "...", "NUL", "?!", "/"] {
            assert!(folder_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn paths_are_short_for_people_and_whole_for_programs() {
        let home = home().expect("tests have a home");
        assert_eq!(full("~"), home);
        assert_eq!(full(" ~/keysets "), home.join("keysets"));
        assert_eq!(full("~other/keysets"), Path::new("~other/keysets"));
        assert_eq!(full("/srv"), Path::new("/srv"));
        assert_eq!(short(&home), "~");
        assert_eq!(short(&home.join("a").join("b")), "~/a/b");
        assert_eq!(short(Path::new("/srv/a")), "/srv/a");
    }

    /// Of all kits that can be chosen together, none lies on another one.
    #[test]
    fn ready_made_kits_never_lie_on_each_other() {
        for profile in [ProfileId::Cherry, ProfileId::Sa] {
            for chosen in 1..1_u32 << KitPreset::ALL.len() {
                let presets = KitPreset::ALL.iter().enumerate();
                let presets = presets.filter(|(n, _)| chosen & (1 << n) != 0);
                let start = Start {
                    kits: presets.map(|(_, preset)| *preset).collect(),
                    profile,
                    ..Scaffold::Tkl.start()
                };
                let (keyset, kits) = start.parts("X").unwrap();
                let boxes = keyset.kits.iter().zip(&kits);
                let boxes: Vec<[f64; 4]> = boxes
                    .map(|(entry, (preset, kit))| {
                        let (Lying::Board { size, .. } | Lying::Beside(size) | Lying::Alone(size)) =
                            lying(*preset, kit);
                        let [x, y] = entry.at;
                        [x, y, x + size[0], y + size[1]]
                    })
                    .collect();
                for (n, a) in boxes.iter().enumerate() {
                    for b in &boxes[n + 1..] {
                        let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
                        assert!(apart, "{chosen:b}: {a:?} {b:?}");
                    }
                }
            }
        }
    }

    fn validate_start(start: &Start) -> (Keyset, Vec<(String, String)>) {
        let files = start.files("Test Set", true).unwrap();
        let map: BTreeMap<String, String> = files.iter().cloned().collect();
        let loaded = Keyset::load_draft(Path::new("/nowhere"), &MemoryFiles { files: map });
        assert!(
            loaded.diagnostics.is_empty(),
            "diagnostics for {start:?}: {:?}",
            loaded.diagnostics
        );
        let keyset = loaded.keyset.expect("keyset loads");
        fusio_core::manifest::check_keyboards(&keyset).unwrap();
        (keyset, files)
    }

    #[test]
    fn board_first_sub_tkl_with_iso_locales_validates_without_broken_tkl_iso() {
        for board in [
            ExampleBoard::SixtyFiveAnsi,
            ExampleBoard::Hhkb7u,
            ExampleBoard::SeventyFiveAnsi,
            ExampleBoard::FortyStaggered,
            ExampleBoard::Ortho4x12,
            ExampleBoard::Alice,
            ExampleBoard::Split3x6,
            ExampleBoard::TklTsangan,
        ] {
            for grouping in [KitGrouping::OneBaseKit, KitGrouping::BasePlusAddons] {
                let mut start = Start::board_first();
                start.boards = [board].into_iter().collect();
                start.grouping = grouping;
                start.iso_locales = [IsoLocale::De].into_iter().collect();
                let (keyset, _) = validate_start(&start);
                assert!(
                    !keyset.placements.iter().any(|p| p.name == "tkl-iso"),
                    "{board:?} {grouping:?} should not append uncovered tkl-iso placement"
                );
                let outlook = start.outlook("Test Set").unwrap();
                assert!(!outlook.keyboards.contains(&ExampleBoard::TklIso));
                assert_eq!(start.caps(), outlook.keyset.keys().count());
                let summary = outlook.summary();
                assert_eq!(summary.kits, keyset.kits.len());
                assert_eq!(summary.caps, keyset.keys().count());
                assert_eq!(summary.placements, keyset.placements.len());
                assert_eq!(summary.schemas, 4);
            }
        }
    }

    #[test]
    fn board_first_tkl_and_iso_boards_with_iso_locales_localize_and_validate() {
        // TKL ANSI + DE covers localized TklIso -> appends localized tkl-iso placement.
        let mut tkl_de = Start::board_first();
        tkl_de.boards = [ExampleBoard::TklAnsi].into_iter().collect();
        tkl_de.iso_locales = [IsoLocale::De].into_iter().collect();
        let (keyset, _) = validate_start(&tkl_de);
        let tkl_iso = keyset
            .placements
            .iter()
            .find(|p| p.name == "tkl-iso")
            .expect("tkl-ansi + DE appends localized tkl-iso");
        assert!(tkl_iso.locale.is_some());
        let outlook = tkl_de.outlook("Test Set").unwrap();
        assert!(outlook.keyboards.contains(&ExampleBoard::TklIso));
        assert_eq!(outlook.board_deltas.get(&ExampleBoard::TklIso), Some(&0));
        assert_eq!(tkl_de.caps(), outlook.keyset.keys().count());
        assert_eq!(outlook.addon_kits.len(), 2);
        let addon_sum: usize = outlook.addon_kits.iter().map(|(_, _, n)| *n).sum();
        assert_eq!(addon_sum, outlook.keyset.keys().count());
        assert_eq!(tkl_de.summary().unwrap(), outlook.summary());

        // Already-selected ISO boards (TklIso, AliceArrowsIso) localize in place with zero errors.
        for iso_board in [ExampleBoard::TklIso, ExampleBoard::AliceArrowsIso] {
            let mut start = Start::board_first();
            start.boards = [iso_board].into_iter().collect();
            start.iso_locales = [IsoLocale::De].into_iter().collect();
            let (ks, _) = validate_start(&start);
            assert_eq!(ks.placements.len(), 1);
            assert_eq!(ks.placements[0].name, iso_board.as_str());
            assert!(ks.placements[0].locale.is_some());
        }
    }

    #[test]
    fn has_schemas_writes_locale_schema_alongside_other_schemas() {
        let start = Start::board_first();
        let files = start.files("Schema Check", true).unwrap();
        let paths: BTreeSet<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        for expected in [
            "schema/keyset.schema.json",
            "schema/kit.schema.json",
            "schema/layout.schema.json",
            "schema/locale.schema.json",
        ] {
            assert!(paths.contains(expected), "missing {expected} in {paths:?}");
        }
    }

    #[test]
    fn toggle_iso_bundle_preserves_other_selected_locales() {
        let mut start = Start::board_first();
        start.turn_iso_locale(IsoLocale::Fr);
        start.toggle_iso_bundle(IsoBundle::Nordeuk);
        assert!(start.iso_locales.contains(&IsoLocale::Fr));
        for &loc in IsoBundle::Nordeuk.locales() {
            assert!(start.iso_locales.contains(&loc));
        }

        // Clicking NorDeUK again removes only NorDeUK members and preserves FR.
        start.toggle_iso_bundle(IsoBundle::Nordeuk);
        assert_eq!(start.iso_locales, [IsoLocale::Fr].into_iter().collect());

        // Clicking NorDeUK when FR is not selected toggles cleanly on and off.
        start.iso_locales.clear();
        start.toggle_iso_bundle(IsoBundle::Nordeuk);
        let expected: BTreeSet<IsoLocale> = IsoBundle::Nordeuk.locales().iter().copied().collect();
        assert_eq!(start.iso_locales, expected);
        start.toggle_iso_bundle(IsoBundle::Nordeuk);
        assert!(start.iso_locales.is_empty());
    }

    #[test]
    fn raw_presets_with_iso_locales_cover_localized_tkl_iso_and_count_caps() {
        for locale in [IsoLocale::De, IsoLocale::Fr] {
            let mut start = Scaffold::Tkl.start();
            start.kits = [KitPreset::TklBase].into_iter().collect();
            start.iso_locales = [locale].into_iter().collect();
            start.keyboard = FirstKeyboard::Best;
            let outlook = start.outlook("Raw ISO").unwrap();
            assert!(
                outlook.keyboards.contains(&ExampleBoard::TklIso),
                "{locale:?} should cover localized TklIso: {:?}",
                outlook.keyboards
            );
            assert_eq!(
                outlook.keyboard,
                Some(ExampleBoard::TklIso),
                "{locale:?} Best keyboard should prefer localized TklIso using both kits"
            );
            assert_eq!(start.caps(), outlook.keyset.keys().count());
            assert!(start.caps() > start.keys_of(KitPreset::TklBase));
            let (ks, _) = validate_start(&start);
            assert_eq!(ks.placements.len(), 1);
            assert!(ks.placements[0].locale.is_some());
            assert_eq!(outlook.summary().kits, ks.kits.len());
            assert_eq!(outlook.summary().caps, ks.keys().count());
            assert_eq!(outlook.summary().placements, ks.placements.len());
        }
    }
}
