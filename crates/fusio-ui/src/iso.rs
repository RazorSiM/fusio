//! Composable ISO / international kit builder and custom locale editor state.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::sync::{Arc, OnceLock, Weak};

use fusio_core::kit::iso::{ISO_SEATS, IsoBundle, IsoLocale, IsoMods, ResolvedLocale, iso_seat};
use fusio_core::kit::keyset::Keyset;
use fusio_core::schema::{LegendEntry, LocaleFile, LocaleRef, NameMap};
use fusio_core::surface::legends::standard;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::edit::Edit;
use fusio_studio::kitting::{self, IsoDestination, IsoPlan};
use fusio_studio::project::Project;

use crate::app::{self, Studio};
use crate::panel::{AddKitTab, Panel};

/// Widget ID for focusing the ISO kit name input.
pub const KIT_NAME_ID: &str = "iso-kit-name-input";
/// Widget ID for focusing the custom locale name input.
pub const CUSTOM_NAME_ID: &str = "custom-locale-name-input";
/// Widget ID for focusing the custom locale seat legend input.
pub const CUSTOM_LEGEND_ID: &str = "custom-locale-legend-input";

#[derive(Debug, Clone)]
pub enum Message {
    /// Open the ISO & International Kit Builder panel.
    Open,
    /// Toggle every locale belonging to a named ISO bundle (`nordeuk`, `nordic`, `euro`, …).
    Bundle(IsoBundle),
    /// Toggle a single built-in ISO locale.
    ToggleLocale(IsoLocale),
    /// Toggle a project custom locale file (`locales/<name>.json`).
    ToggleCustom(String),
    /// Clear all selected built-in and custom locales.
    ClearSelection,
    /// Switch between add-on kit (`false`) and full standalone 88-key ISO kit (`true`).
    FullMode(bool),
    /// Choose which physical ISO conversion modifiers to include (`none` / `basic` / `both`).
    Mods(IsoMods),
    /// Toggle deduplication against kits already in the keyset.
    OnlyMissing(bool),
    /// Edit the optional custom kit name when creating a new kit.
    KitName(String),
    /// Choose destination: `None` = create a new kit, `Some(id)` = append into an existing kit.
    Destination(Option<String>),
    /// Toggle creating localized `TklIso` board placement(s) alongside the ISO kit.
    AddPlacements(bool),
    /// Commit the planned ISO kit (and optional board placements) in 1 Undo step.
    Commit,

    /// Open the interactive Custom Locale Editor for a new locale file.
    OpenNewCustom,
    /// Open the interactive Custom Locale Editor for an existing `locales/*.json` file.
    OpenEditCustom(String),
    /// Close the Custom Locale Editor and return to the ISO Kit Builder.
    CloseCustom,
    /// Edit the display name of the custom locale.
    CustomName(String),
    /// Change the built-in base locale that this custom locale inherits from.
    CustomBase(IsoLocale),
    /// Select a physical ISO seat (`"`, `2`, `[`, `ISO #`, …) to edit.
    CustomSeat(String),
    /// Edit the legend assigned to the currently selected physical ISO seat.
    CustomLegend(String),
    /// Reset the currently selected seat back to its inherited base legend.
    CustomClearSeat,
    /// Save the custom locale to `locales/<slug>.json` via `Edit::SetLocale` and select it.
    SaveCustom,
}

/// Interactive Custom Locale editor state (`locales/<name>.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomLocaleEditor {
    /// Display name of the custom locale (e.g. `"Romanian"`).
    pub name: String,
    /// When editing an existing file, keep its `locales/*.json` path stable.
    pub editing_path: Option<String>,
    /// Built-in ISO locale this custom locale inherits unchanged keys from.
    pub base: IsoLocale,
    /// Currently selected physical seat ID from [`ISO_SEATS`].
    pub seat: String,
    /// Current text box content for the selected seat.
    pub legend_input: String,
    /// Seat ID → custom legend overrides (only seats differing from `base`).
    pub keys: BTreeMap<String, String>,
}

impl CustomLocaleEditor {
    #[must_use]
    pub fn new_blank() -> Self {
        let seat = ISO_SEATS
            .first()
            .map_or_else(|| "`".to_owned(), |s| s.id.to_owned());
        Self {
            name: String::new(),
            editing_path: None,
            base: IsoLocale::Iso,
            seat,
            legend_input: String::new(),
            keys: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn from_existing(path: &str, file: &LocaleFile) -> Self {
        let keys: BTreeMap<String, String> = file
            .keys
            .iter()
            .map(|(k, v)| (k.to_owned(), v.clone()))
            .collect();
        let seat = keys
            .keys()
            .next()
            .cloned()
            .or_else(|| ISO_SEATS.first().map(|s| s.id.to_owned()))
            .unwrap_or_else(|| "`".to_owned());
        let legend_input = keys.get(&seat).cloned().unwrap_or_default();
        Self {
            name: file.name.clone(),
            editing_path: Some(path.to_owned()),
            base: file.base,
            seat,
            legend_input,
            keys,
        }
    }

    /// Filename stem derived from `self.name` (`"custom"` when non-ASCII or empty).
    #[must_use]
    pub fn file_stem(&self) -> String {
        let slug = slugify(&self.name);
        if slug.is_empty() {
            "custom".to_owned()
        } else {
            slug
        }
    }

    fn locale_file(&self) -> LocaleFile {
        let mut keys = NameMap::default();
        for (seat, legend) in &self.keys {
            keys.insert(seat.clone(), legend.clone());
        }
        LocaleFile {
            schema: None,
            schema_version: fusio_core::schema::SchemaVersion,
            name: self.name.trim().to_owned(),
            base: self.base,
            keys,
        }
    }

    /// Target project-relative path (`locales/<slug>.json`, or `locales/<slug>-2.json` on
    /// collision when creating a new locale).
    #[must_use]
    pub fn target_path_for(&self, project: &Project) -> String {
        if let Some(existing) = &self.editing_path {
            return existing.clone();
        }
        let stem = self.file_stem();
        let locale = self.locale_file();
        project.locale_path(&stem, &locale)
    }

    /// The inherited legend for `seat` from `self.base`.
    #[must_use]
    pub fn base_legend<'a>(&self, seat: &'a str) -> &'a str {
        self.base
            .overrides()
            .iter()
            .find_map(|(id, legend)| (*id == seat).then_some(*legend))
            .unwrap_or(seat)
    }

    /// Effective legend on `seat` (override if set, else inherited from `self.base`).
    #[must_use]
    pub fn effective_legend<'a>(&'a self, seat: &'a str) -> &'a str {
        self.keys
            .get(seat)
            .map_or_else(|| self.base_legend(seat), String::as_str)
    }

    pub fn select_seat(&mut self, seat: String) {
        if iso_seat(&seat).is_some() {
            self.legend_input = self.keys.get(&seat).cloned().unwrap_or_default();
            self.seat = seat;
        }
    }

    pub fn set_base(&mut self, base: IsoLocale) {
        self.base = base;
        self.keys.retain(|seat, legend| {
            let inherited = base
                .overrides()
                .iter()
                .find_map(|(id, leg)| (*id == seat.as_str()).then_some(*leg))
                .unwrap_or(seat.as_str());
            legend != inherited
        });
        self.legend_input = self.keys.get(&self.seat).cloned().unwrap_or_default();
    }

    pub fn set_legend(&mut self, value: String) {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed == self.base_legend(&self.seat) {
            self.keys.remove(&self.seat);
        } else {
            self.keys.insert(self.seat.clone(), trimmed.to_owned());
        }
        self.legend_input = value;
    }

    pub fn clear_seat(&mut self) {
        self.keys.remove(&self.seat);
        self.legend_input.clear();
    }

    /// Validate a candidate legend string for immediate inline feedback.
    #[must_use]
    pub fn legend_warning(
        legend: &str,
        keyset_legends: &NameMap<LegendEntry>,
    ) -> Option<&'static str> {
        let trimmed = legend.trim();
        if trimmed.is_empty() {
            return None;
        }
        if is_valid_legend(trimmed, keyset_legends) {
            return None;
        }
        if trimmed.starts_with(standard::KEY) {
            return Some("Use key:<base> [shifted] [altgr], e.g. key:ă Ă or key:2 \" @");
        }
        if trimmed.starts_with(standard::TEXT) {
            return Some("Enter a label after text:, e.g. text:Ș");
        }
        Some("Not a built-in legend — use key:<base> [shifted] [altgr] or text:<label>.")
    }

    /// Every overridden seat whose legend is invalid, with its diagnostic message.
    #[must_use]
    pub fn invalid_seats(
        &self,
        keyset_legends: &NameMap<LegendEntry>,
    ) -> BTreeMap<String, &'static str> {
        self.keys
            .iter()
            .filter_map(|(seat, legend)| {
                Self::legend_warning(legend, keyset_legends).map(|warn| (seat.clone(), warn))
            })
            .collect()
    }

    /// Validate display name, generated filename stem, and every seat override.
    pub fn validate(&self, keyset_legends: &NameMap<LegendEntry>) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err("enter a name for the custom locale".to_owned());
        }
        if self.editing_path.is_none() {
            let stem = self.file_stem();
            if fusio_core::files::unfit(&stem).is_some() {
                return Err(format!(
                    "locale filename '{stem}' is reserved or invalid — choose another name"
                ));
            }
        }
        for (seat, legend) in &self.keys {
            if let Some(warn) = Self::legend_warning(legend, keyset_legends) {
                return Err(format!("seat {seat}: {warn}"));
            }
        }
        Ok(())
    }

    /// Build the `(path, LocaleFile)` ready for [`Edit::SetLocale`].
    pub fn build(&self, project: &Project) -> Result<(String, LocaleFile), String> {
        self.validate(keyset_legends(project))?;
        let path = self.target_path_for(project);
        Ok((path, self.locale_file()))
    }
}

struct DraftStamp {
    keyset: Weak<Keyset>,
    custom_locales: Vec<(String, Option<Weak<LocaleFile>>)>,
}

impl DraftStamp {
    fn capture(studio: &Studio, custom_paths: &BTreeSet<String>) -> Self {
        let draft = studio.project.now();
        let custom_locales = custom_paths
            .iter()
            .map(|path| (path.clone(), draft.locales.get(path).map(Arc::downgrade)))
            .collect();
        Self {
            keyset: Arc::downgrade(&studio.keyset),
            custom_locales,
        }
    }

    fn matches(&self, studio: &Studio, custom_paths: &BTreeSet<String>) -> bool {
        if !same_arc(&self.keyset, &studio.keyset) {
            return false;
        }
        if self.custom_locales.len() != custom_paths.len() {
            return false;
        }
        let draft = studio.project.now();
        self.custom_locales.iter().zip(custom_paths.iter()).all(
            |((cached_path, cached_file), path)| {
                if cached_path != path {
                    return false;
                }
                match (cached_file, draft.locales.get(path)) {
                    (None, None) => true,
                    (Some(weak), Some(arc)) => same_arc(weak, arc),
                    _ => false,
                }
            },
        )
    }
}

fn same_arc<T>(weak: &Weak<T>, arc: &Arc<T>) -> bool {
    weak.upgrade().is_some_and(|live| Arc::ptr_eq(&live, arc))
}

struct PlanKey {
    stamp: DraftStamp,
    selected: BTreeSet<IsoLocale>,
    full: bool,
    iso_mods: IsoMods,
    only_missing: bool,
    into_kit: Option<String>,
    kit_name: String,
}

impl PlanKey {
    fn capture(iso: &IsoBuilder, studio: &Studio) -> Self {
        Self {
            stamp: DraftStamp::capture(studio, &iso.custom_paths),
            selected: iso.selected.clone(),
            full: iso.full,
            iso_mods: iso.iso_mods,
            only_missing: iso.only_missing,
            into_kit: studio.kit_builder.into_kit.clone(),
            kit_name: iso.kit_name.clone(),
        }
    }

    fn matches(&self, iso: &IsoBuilder, studio: &Studio) -> bool {
        self.full == iso.full
            && self.iso_mods == iso.iso_mods
            && self.only_missing == iso.only_missing
            && self.into_kit == studio.kit_builder.into_kit
            && self.kit_name == iso.kit_name
            && self.selected == iso.selected
            && self.stamp.matches(studio, &iso.custom_paths)
    }
}

struct DeltasKey {
    stamp: DraftStamp,
    selected: BTreeSet<IsoLocale>,
    iso_mods: IsoMods,
    only_missing: bool,
    into_kit: Option<String>,
}

impl DeltasKey {
    fn capture(iso: &IsoBuilder, studio: &Studio) -> Self {
        Self {
            stamp: DraftStamp::capture(studio, &iso.custom_paths),
            selected: iso.selected.clone(),
            iso_mods: iso.iso_mods,
            only_missing: iso.only_missing,
            into_kit: studio.kit_builder.into_kit.clone(),
        }
    }

    fn matches(&self, iso: &IsoBuilder, studio: &Studio) -> bool {
        self.iso_mods == iso.iso_mods
            && self.only_missing == iso.only_missing
            && self.into_kit == studio.kit_builder.into_kit
            && self.selected == iso.selected
            && self.stamp.matches(studio, &iso.custom_paths)
    }
}

type LocaleDeltaMap = BTreeMap<IsoLocale, (usize, usize)>;

#[derive(Default)]
struct IsoCache {
    plan: Option<(PlanKey, Option<IsoPlan>)>,
    deltas: Option<(DeltasKey, LocaleDeltaMap)>,
    #[cfg(test)]
    plan_computations: usize,
    #[cfg(test)]
    deltas_computations: usize,
}

/// State of the Studio ISO & International Kit Builder panel.
pub struct IsoBuilder {
    /// Selected built-in ISO locales (multi-select).
    pub selected: BTreeSet<IsoLocale>,
    /// Selected custom project locale paths (`locales/*.json`).
    pub custom_paths: BTreeSet<String>,
    /// `false` = deduplicated add-on kit, `true` = full standalone 88-key ISO kit (single locale).
    pub full: bool,
    /// Physical ISO conversion keys to include in add-on mode.
    pub iso_mods: IsoMods,
    /// Deduplicate against caps already supplied by the project's existing kits.
    pub only_missing: bool,
    /// Optional kit display name when creating a new kit (`""` uses auto-suggested title).
    pub kit_name: String,
    /// Whether to also add localized `TklIso` board placement(s) referencing the new kit.
    pub add_placements: bool,
    /// When `Some`, the panel displays the interactive Custom Locale Editor.
    pub custom_editor: Option<CustomLocaleEditor>,
    cache: RefCell<IsoCache>,
}

impl fmt::Debug for IsoBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IsoBuilder")
            .field("selected", &self.selected)
            .field("custom_paths", &self.custom_paths)
            .field("full", &self.full)
            .field("iso_mods", &self.iso_mods)
            .field("only_missing", &self.only_missing)
            .field("kit_name", &self.kit_name)
            .field("add_placements", &self.add_placements)
            .field("custom_editor", &self.custom_editor)
            .finish_non_exhaustive()
    }
}

impl Clone for IsoBuilder {
    fn clone(&self) -> Self {
        Self {
            selected: self.selected.clone(),
            custom_paths: self.custom_paths.clone(),
            full: self.full,
            iso_mods: self.iso_mods,
            only_missing: self.only_missing,
            kit_name: self.kit_name.clone(),
            add_placements: self.add_placements,
            custom_editor: self.custom_editor.clone(),
            cache: RefCell::new(IsoCache::default()),
        }
    }
}

impl PartialEq for IsoBuilder {
    fn eq(&self, other: &Self) -> bool {
        self.selected == other.selected
            && self.custom_paths == other.custom_paths
            && self.full == other.full
            && self.iso_mods == other.iso_mods
            && self.only_missing == other.only_missing
            && self.kit_name == other.kit_name
            && self.add_placements == other.add_placements
            && self.custom_editor == other.custom_editor
    }
}

impl Eq for IsoBuilder {}

impl Default for IsoBuilder {
    fn default() -> Self {
        Self {
            selected: BTreeSet::new(),
            custom_paths: BTreeSet::new(),
            full: false,
            iso_mods: IsoMods::Basic,
            only_missing: true,
            kit_name: String::new(),
            add_placements: true,
            custom_editor: None,
            cache: RefCell::new(IsoCache::default()),
        }
    }
}

impl IsoBuilder {
    #[must_use]
    pub fn total_selected(&self) -> usize {
        self.selected.len() + self.custom_paths.len()
    }

    #[must_use]
    pub fn has_selection(&self) -> bool {
        self.total_selected() > 0
    }

    #[must_use]
    pub fn has_bundle(&self, bundle: IsoBundle) -> bool {
        bundle.locales().iter().all(|l| self.selected.contains(l))
    }

    pub fn toggle_bundle(&mut self, bundle: IsoBundle) {
        if self.has_bundle(bundle) {
            for locale in bundle.locales() {
                self.selected.remove(locale);
            }
        } else {
            for &locale in bundle.locales() {
                self.selected.insert(locale);
            }
        }
        if self.total_selected() != 1 {
            self.full = false;
        }
    }

    pub fn toggle_locale(&mut self, locale: IsoLocale) {
        if !self.selected.remove(&locale) {
            self.selected.insert(locale);
        }
        if self.total_selected() != 1 {
            self.full = false;
        }
    }

    pub fn toggle_custom(&mut self, path: String) {
        if !self.custom_paths.remove(&path) {
            self.custom_paths.insert(path);
        }
        if self.total_selected() != 1 {
            self.full = false;
        }
    }

    /// Resolve all currently selected built-in and custom locales in deterministic display order.
    #[must_use]
    pub fn resolved(&self, draft: &ProjectDraft) -> Vec<(LocaleRef, ResolvedLocale)> {
        let mut out = Vec::new();
        for &locale in IsoLocale::ALL {
            if self.selected.contains(&locale) {
                out.push((LocaleRef::Builtin(locale), ResolvedLocale::builtin(locale)));
            }
        }
        for path in &self.custom_paths {
            if let Some(file) = draft.locales.get(path)
                && let Ok(resolved) = ResolvedLocale::from_file(file, path)
            {
                out.push((LocaleRef::File(path.clone()), resolved));
            }
        }
        out
    }

    /// Compute the live [`IsoPlan`] for the current selection against `studio.keyset` (cached).
    #[must_use]
    pub fn plan(&self, studio: &Studio) -> Option<IsoPlan> {
        {
            let cache = self.cache.borrow();
            if let Some((key, cached)) = &cache.plan
                && key.matches(self, studio)
            {
                return cached.clone();
            }
        }
        let resolved: Vec<ResolvedLocale> = self
            .resolved(studio.project.now())
            .into_iter()
            .map(|(_, loc)| loc)
            .collect();
        let computed = if resolved.is_empty() {
            None
        } else {
            let full = self.full && resolved.len() == 1;
            let name = (!self.kit_name.trim().is_empty()).then(|| self.kit_name.trim().to_owned());
            let legends = studio.kit_builder.legend_options(&studio.keyset);
            kitting::plan_iso_kit_with_legends(
                &studio.keyset,
                resolved,
                full,
                self.iso_mods,
                self.only_missing && !full,
                name,
                legends,
            )
            .ok()
        };
        let mut cache = self.cache.borrow_mut();
        #[cfg(test)]
        {
            cache.plan_computations += 1;
        }
        cache.plan = Some((PlanKey::capture(self, studio), computed.clone()));
        computed
    }

    fn ensure_deltas(&self, studio: &Studio) {
        {
            let cache = self.cache.borrow();
            if let Some((key, _)) = &cache.deltas
                && key.matches(self, studio)
            {
                return;
            }
        }
        let selected_resolved: Vec<ResolvedLocale> = self
            .resolved(studio.project.now())
            .into_iter()
            .map(|(_, loc)| loc)
            .collect();
        let candidates: Vec<ResolvedLocale> = IsoLocale::ALL
            .iter()
            .copied()
            .map(ResolvedLocale::builtin)
            .collect();
        let legends = studio.kit_builder.legend_options(&studio.keyset);
        let counts = kitting::iso_locale_deltas_with_legends(
            &studio.keyset,
            &selected_resolved,
            &candidates,
            self.iso_mods,
            self.only_missing,
            legends,
        );
        let map: BTreeMap<IsoLocale, (usize, usize)> =
            IsoLocale::ALL.iter().copied().zip(counts).collect();
        let mut cache = self.cache.borrow_mut();
        #[cfg(test)]
        {
            cache.deltas_computations += 1;
        }
        cache.deltas = Some((DeltasKey::capture(self, studio), map));
    }

    /// Cached `(added, shared)` cap counts for a single built-in ISO locale.
    #[must_use]
    pub fn locale_delta(&self, studio: &Studio, locale: IsoLocale) -> (usize, usize) {
        self.ensure_deltas(studio);
        self.cache
            .borrow()
            .deltas
            .as_ref()
            .and_then(|(_, map)| map.get(&locale).copied())
            .unwrap_or((0, 0))
    }

    /// Cached `(added, shared)` cap counts for every built-in ISO locale in [`IsoLocale::ALL`].
    #[cfg(test)]
    #[must_use]
    pub fn locale_deltas(&self, studio: &Studio) -> LocaleDeltaMap {
        self.ensure_deltas(studio);
        self.cache
            .borrow()
            .deltas
            .as_ref()
            .map(|(_, map)| map.clone())
            .unwrap_or_default()
    }
}

/// Send a message into the ISO Kit Builder.
pub fn tell(message: Message) -> app::Message {
    app::Message::InIso(message)
}

/// The project's custom legends map (`keyset.json` → `legends`), or an empty map when no keyset is
/// loaded.
#[must_use]
pub fn keyset_legends(project: &Project) -> &NameMap<LegendEntry> {
    static EMPTY: OnceLock<NameMap<LegendEntry>> = OnceLock::new();
    project
        .now()
        .keyset
        .as_deref()
        .map_or_else(|| EMPTY.get_or_init(NameMap::default), |k| &k.legends)
}

fn is_standard_legend(id: &str) -> bool {
    static NAMES: OnceLock<HashSet<String>> = OnceLock::new();
    NAMES
        .get_or_init(|| standard::names().into_iter().map(|n| n.name).collect())
        .contains(id)
}

/// Check whether `legend` is a known standard legend, a project custom legend, or a valid
/// `text:` / `key:` literal.
#[must_use]
pub fn is_valid_legend(legend: &str, keyset_legends: &NameMap<LegendEntry>) -> bool {
    if let Some(rest) = legend.strip_prefix(standard::TEXT) {
        return !rest.trim().is_empty();
    }
    if let Some(rest) = legend.strip_prefix(standard::KEY) {
        return standard::parse_key_spec(rest).is_some() || is_standard_legend(rest);
    }
    is_standard_legend(legend)
        || is_standard_legend(standard::own_name(legend))
        || keyset_legends.contains(legend)
}

fn slugify(name: &str) -> String {
    let raw: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let mut compact = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch == '-' {
            if !prev_dash && !compact.is_empty() {
                compact.push('-');
            }
            prev_dash = true;
        } else {
            compact.push(ch);
            prev_dash = false;
        }
    }
    compact.trim_end_matches('-').to_owned()
}

impl Studio {
    /// Handle a message for the ISO & International Kit Builder or Custom Locale Editor.
    pub fn in_iso(&mut self, message: Message) {
        match message {
            Message::Open => {
                self.iso.custom_editor = None;
                // Drop stale custom_paths or shared destination kit if the project changed.
                let draft = self.project.now();
                self.iso
                    .custom_paths
                    .retain(|p| draft.locales.contains_key(p));
                self.kit_builder.prune(&self.keyset, draft);
                self.panel = Some(Panel::AddKit(AddKitTab::RegionalIso));
            }
            Message::Bundle(bundle) => self.iso.toggle_bundle(bundle),
            Message::ToggleLocale(locale) => self.iso.toggle_locale(locale),
            Message::ToggleCustom(path) => self.iso.toggle_custom(path),
            Message::ClearSelection => {
                self.iso.selected.clear();
                self.iso.custom_paths.clear();
                self.iso.full = false;
            }
            Message::FullMode(full) => {
                self.iso.full = full && self.iso.total_selected() == 1;
            }
            Message::Mods(mods) => self.iso.iso_mods = mods,
            Message::OnlyMissing(only) => self.iso.only_missing = only,
            Message::KitName(name) => self.iso.kit_name = name,
            Message::Destination(into_kit) => self.kit_builder.into_kit = into_kit,
            Message::AddPlacements(add) => self.iso.add_placements = add,
            Message::Commit => self.commit_iso_kit(),

            Message::OpenNewCustom => {
                self.iso.custom_editor = Some(CustomLocaleEditor::new_blank());
                self.pending_focus = Some(CUSTOM_NAME_ID);
            }
            Message::OpenEditCustom(path) => {
                if let Some(file) = self.project.now().locales.get(&path) {
                    self.iso.custom_editor = Some(CustomLocaleEditor::from_existing(&path, file));
                    self.pending_focus = Some(CUSTOM_LEGEND_ID);
                }
            }
            Message::CloseCustom => {
                self.iso.custom_editor = None;
            }
            Message::CustomName(name) => {
                if let Some(ed) = &mut self.iso.custom_editor {
                    ed.name = name;
                }
            }
            Message::CustomBase(base) => {
                if let Some(ed) = &mut self.iso.custom_editor {
                    ed.set_base(base);
                }
            }
            Message::CustomSeat(seat) => {
                if let Some(ed) = &mut self.iso.custom_editor {
                    ed.select_seat(seat);
                }
                self.pending_focus = Some(CUSTOM_LEGEND_ID);
            }
            Message::CustomLegend(value) => {
                if let Some(ed) = &mut self.iso.custom_editor {
                    ed.set_legend(value);
                }
            }
            Message::CustomClearSeat => {
                if let Some(ed) = &mut self.iso.custom_editor {
                    ed.clear_seat();
                }
            }
            Message::SaveCustom => self.save_custom_locale(),
        }
    }

    fn commit_iso_kit(&mut self) {
        let resolved_pairs = self.iso.resolved(self.project.now());
        if resolved_pairs.is_empty() {
            self.refused = Some("pick at least one ISO locale first".to_owned());
            return;
        }
        let Some(plan) = self.iso.plan(self) else {
            self.refused = Some("could not build ISO kit from selected locales".to_owned());
            return;
        };
        if plan.kit.keys.is_empty() {
            self.refused = Some(
                "all caps for the selected ISO locales are already in your set — uncheck Only missing caps to add duplicates"
                    .to_owned(),
            );
            return;
        }
        let dest = match &self.kit_builder.into_kit {
            Some(id) if self.keyset.kit(id).is_some() => IsoDestination::IntoKit(id.clone()),
            _ => IsoDestination::NewKit {
                name: self.iso.kit_name.clone(),
            },
        };
        let placement_locales: Vec<LocaleRef> = if self.iso.add_placements {
            resolved_pairs.into_iter().map(|(r, _)| r).collect()
        } else {
            Vec::new()
        };
        let (target_id, edit) =
            kitting::apply_iso_kit_edit(&self.keyset, &plan, dest, &placement_locales);
        if self.edited(false, |_| edit) {
            self.panel = None;
            self.iso.kit_name.clear();
            self.iso.selected.clear();
            self.iso.custom_paths.clear();
            self.iso.full = false;
            if let Some(kit_idx) = self.keyset.kits.iter().position(|k| k.id == target_id) {
                self.show_kit(kit_idx);
            }
        }
    }

    fn save_custom_locale(&mut self) {
        let Some(editor) = self.iso.custom_editor.clone() else {
            return;
        };
        let (path, locale) = match editor.build(&self.project) {
            Ok(built) => built,
            Err(why) => {
                self.refused = Some(why);
                return;
            }
        };
        if self.edited(false, |_| Edit::SetLocale {
            path: path.clone(),
            locale,
        }) {
            self.iso.custom_paths.insert(path);
            if self.iso.total_selected() != 1 {
                self.iso.full = false;
            }
            self.iso.custom_editor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{copy, opened_in};
    use crate::theme::DARK;

    #[test]
    fn nordeuk_builder_adds_kit_and_localized_placements_in_one_undo_step() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let kits_before = studio.keyset.kits.len();
        let placements_before = studio.keyset.placements.len();

        studio.change(tell(Message::Open));
        assert_eq!(studio.panel, Some(Panel::AddKit(AddKitTab::RegionalIso)));

        studio.change(tell(Message::Bundle(IsoBundle::Nordeuk)));
        assert!(studio.iso.has_bundle(IsoBundle::Nordeuk));
        let plan = studio.iso.plan(&studio).expect("valid NorDeUK plan");
        assert!(plan.kit.keys.len() > 20);

        studio.change(tell(Message::Commit));
        assert_eq!(studio.refused, None);
        assert_eq!(studio.panel, None);
        assert_eq!(studio.keyset.kits.len(), kits_before + 1);
        assert_eq!(
            studio.keyset.placements.len(),
            placements_before + IsoBundle::Nordeuk.locales().len()
        );
        // Every newly added localized TKL ISO placement should have 0 missing caps!
        for board in studio.compiled.boards.iter().skip(placements_before) {
            assert_eq!(
                board.totals.missing, 0,
                "{} missing caps after NorDeUK kit",
                board.name
            );
            assert_eq!(
                board.totals.as_designed, board.totals.seats,
                "{} not 100% as-designed",
                board.name
            );
        }

        // Single Undo removes both the ISO kit and all localized placements.
        studio.change(app::Message::Undo);
        assert_eq!(studio.keyset.kits.len(), kits_before);
        assert_eq!(studio.keyset.placements.len(), placements_before);
    }

    #[test]
    fn custom_locale_editor_saves_and_builds_key_notation_kit() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let kits_before = studio.keyset.kits.len();

        studio.change(tell(Message::Open));
        studio.change(tell(Message::OpenNewCustom));
        studio.change(tell(Message::CustomName("Romanian".to_owned())));
        studio.change(tell(Message::CustomBase(IsoLocale::Iso)));
        studio.change(tell(Message::CustomSeat("[".to_owned())));
        studio.change(tell(Message::CustomLegend("key:ă Ă".to_owned())));
        studio.change(tell(Message::CustomSeat(";".to_owned())));
        studio.change(tell(Message::CustomLegend("text:Ș".to_owned())));
        studio.change(tell(Message::SaveCustom));

        assert_eq!(studio.refused, None);
        assert!(studio.iso.custom_editor.is_none());
        assert!(
            studio
                .project
                .now()
                .locales
                .contains_key("locales/romanian.json")
        );
        assert!(studio.iso.custom_paths.contains("locales/romanian.json"));

        // Commit creates a Romanian ISO kit + localized board placement with 100% coverage.
        studio.change(tell(Message::Commit));
        assert_eq!(studio.refused, None);
        assert_eq!(studio.keyset.kits.len(), kits_before + 1);
        let ro_board = studio
            .compiled
            .boards
            .iter()
            .find(|b| b.name.contains("romanian"))
            .expect("romanian placement");
        assert_eq!(ro_board.totals.missing, 0);
        assert_eq!(ro_board.totals.as_designed, ro_board.totals.seats);
    }

    #[test]
    fn add_cap_supports_key_notation_and_international_legend_search() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        // Search by non-ASCII character finds German ISO legend with exact seat row.
        let umlaut = studio.add_cap_candidates("Ä");
        assert!(
            umlaut
                .iter()
                .any(|c| c.legend.as_deref() == Some("Ä")
                    && c.row == fusio_core::profile::SculptRow::R3),
            "expected Ä R3 candidate, got: {umlaut:?}"
        );

        // `key:` dynamic stacked/AltGr syntax yields 1u candidates and commits cleanly.
        let key_cands = studio.add_cap_candidates("key:ă Ă");
        assert!(
            key_cands
                .iter()
                .any(|c| c.reason.as_deref() == Some("stacked / AltGr key")),
            "expected stacked/AltGr candidate, got: {key_cands:?}"
        );

        let before = studio.keyset.kits[0].keys.len();
        studio.change(app::Message::ToggleAddCap);
        studio.change(app::Message::AddCapLegend("key:ă Ă".to_owned()));
        studio.change(app::Message::CommitAddCap);
        assert_eq!(studio.refused, None);
        assert_eq!(studio.keyset.kits[0].keys.len(), before + 1);
        assert!(
            studio.keyset.kits[0]
                .keys
                .iter()
                .any(|k| k.legend == "key:ă Ă")
        );
    }

    #[test]
    fn wizard_iso_bundle_and_locale_messages_update_start() {
        let tmp = tempfile::tempdir().unwrap();
        let mut wiz =
            crate::wizard::Wizard::new(fusio_studio::scaffold::Start::board_first(), tmp.path());
        assert!(wiz.start.iso_locales.is_empty());

        wiz.change(crate::wizard::Message::IsoBundle(IsoBundle::Nordeuk));
        assert!(
            IsoBundle::Nordeuk
                .locales()
                .iter()
                .all(|l| wiz.start.iso_locales.contains(l))
        );

        wiz.change(crate::wizard::Message::IsoLocale(IsoLocale::Fr));
        assert!(wiz.start.iso_locales.contains(&IsoLocale::Fr));

        let outlook = wiz
            .start
            .outlook("Euro Preview")
            .expect("wizard outlook with ISO");
        // In OneBaseKit mode, ISO caps are merged directly into `base` with a localized placement.
        assert!(
            outlook.keyset.kits[0].keys.iter().any(|k| k.legend == "Ü"),
            "expected German Ü in merged base kit"
        );
        assert!(outlook.keyset.placements.iter().any(|p| p.locale.is_some()));

        // In BasePlusAddons mode, ISO caps become their own add-on kit.
        wiz.change(crate::wizard::Message::Grouping(
            fusio_studio::scaffold::KitGrouping::BasePlusAddons,
        ));
        let split_outlook = wiz
            .start
            .outlook("Euro Split")
            .expect("wizard split outlook with ISO");
        assert!(split_outlook.keyset.kits.len() >= 2);
        assert!(
            split_outlook
                .keyset
                .kits
                .iter()
                .skip(1)
                .any(|k| k.keys.iter().any(|key| key.legend == "Ü"))
        );
    }

    #[test]
    fn custom_locale_slug_collision_uses_project_locale_path_without_overwriting() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        // Save the first "Romanian" custom locale → locales/romanian.json.
        studio.change(tell(Message::Open));
        studio.change(tell(Message::OpenNewCustom));
        studio.change(tell(Message::CustomName("Romanian".to_owned())));
        studio.change(tell(Message::CustomSeat("[".to_owned())));
        studio.change(tell(Message::CustomLegend("key:ă Ă".to_owned())));
        assert_eq!(
            studio
                .iso
                .custom_editor
                .as_ref()
                .unwrap()
                .target_path_for(&studio.project),
            "locales/romanian.json"
        );
        studio.change(tell(Message::SaveCustom));
        assert_eq!(studio.refused, None);
        assert!(
            studio
                .project
                .now()
                .locales
                .contains_key("locales/romanian.json")
        );

        // Create a second new locale with the same slug: must display and save to locales/romanian-2.json
        // without clobbering locales/romanian.json.
        studio.change(tell(Message::OpenNewCustom));
        studio.change(tell(Message::CustomName("Romanian".to_owned())));
        studio.change(tell(Message::CustomSeat("[".to_owned())));
        studio.change(tell(Message::CustomLegend("key:ș Ș".to_owned())));
        let preview_path = studio
            .iso
            .custom_editor
            .as_ref()
            .unwrap()
            .target_path_for(&studio.project);
        assert_eq!(preview_path, "locales/romanian-2.json");

        studio.change(tell(Message::SaveCustom));
        assert_eq!(studio.refused, None);
        let locales = &studio.project.now().locales;
        assert_eq!(
            locales["locales/romanian.json"]
                .keys
                .get("[")
                .map(String::as_str),
            Some("key:ă Ă"),
            "original locales/romanian.json must remain intact"
        );
        assert_eq!(
            locales["locales/romanian-2.json"]
                .keys
                .get("[")
                .map(String::as_str),
            Some("key:ș Ș"),
            "second Romanian locale must be saved at locales/romanian-2.json"
        );

        // Editing an existing locale keeps its original path stable.
        studio.change(tell(Message::OpenEditCustom(
            "locales/romanian.json".to_owned(),
        )));
        assert_eq!(
            studio
                .iso
                .custom_editor
                .as_ref()
                .unwrap()
                .target_path_for(&studio.project),
            "locales/romanian.json"
        );
    }

    #[test]
    fn full_iso_board_mode_plans_and_commits_all_88_caps_on_existing_tkl_project() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let kits_before = studio.keyset.kits.len();

        studio.change(tell(Message::Open));
        studio.change(tell(Message::ToggleLocale(IsoLocale::De)));
        studio.change(tell(Message::FullMode(true)));
        assert!(studio.iso.full);
        assert!(studio.iso.only_missing);

        let plan = studio
            .iso
            .plan(&studio)
            .expect("full ISO board plan should succeed");
        assert_eq!(plan.kit.keys.len(), 88);
        assert_eq!(plan.duplicates_skipped, 0);
        assert_eq!(plan.total_before_dedupe, 88);

        studio.change(tell(Message::Commit));
        assert_eq!(studio.refused, None);
        assert_eq!(studio.keyset.kits.len(), kits_before + 1);
        let added_kit = studio.keyset.kits.last().expect("newly added full ISO kit");
        assert_eq!(added_kit.keys.len(), 88);
        assert!(added_kit.keys.iter().any(|k| k.legend == "Ü"));
    }

    #[test]
    fn iso_plan_and_deltas_cache_hits_and_invalidates_on_all_changes() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        studio.change(tell(Message::Open));
        studio.change(tell(Message::ToggleLocale(IsoLocale::SeFi)));

        let plan1 = studio.iso.plan(&studio).expect("plan 1");
        let plan2 = studio.iso.plan(&studio).expect("plan 2");
        assert_eq!(plan1, plan2);
        assert_eq!(studio.iso.cache.borrow().plan_computations, 1);

        let deltas1 = studio.iso.locale_deltas(&studio);
        for &loc in IsoLocale::ALL {
            assert_eq!(studio.iso.locale_delta(&studio, loc), deltas1[&loc]);
            let expected = kitting::iso_locale_delta(
                &studio.keyset,
                &[ResolvedLocale::builtin(IsoLocale::SeFi)],
                ResolvedLocale::builtin(loc),
                studio.iso.iso_mods,
                studio.iso.only_missing,
            );
            assert_eq!(deltas1[&loc], expected, "cached delta mismatch for {loc:?}");
        }
        assert_eq!(studio.iso.cache.borrow().deltas_computations, 1);

        // Changing kit_name invalidates plan only, NOT deltas.
        studio.change(tell(Message::KitName("Nordic Test".to_owned())));
        let renamed_plan = studio.iso.plan(&studio).expect("renamed plan");
        assert_eq!(renamed_plan.kit.name, "Nordic Test");
        assert_eq!(studio.iso.cache.borrow().plan_computations, 2);
        let _ = studio.iso.locale_delta(&studio, IsoLocale::De);
        assert_eq!(studio.iso.cache.borrow().deltas_computations, 1);

        // Changing options invalidates both.
        studio.change(tell(Message::OnlyMissing(false)));
        let un_deduped = studio.iso.plan(&studio).expect("un-deduped plan");
        assert_eq!(un_deduped.duplicates_skipped, 0);
        assert_eq!(studio.iso.cache.borrow().plan_computations, 3);
        let deltas_un_deduped = studio.iso.locale_deltas(&studio);
        assert_eq!(studio.iso.cache.borrow().deltas_computations, 2);
        assert_ne!(deltas_un_deduped[&IsoLocale::De], deltas1[&IsoLocale::De]);

        // Changing selection invalidates both.
        studio.change(tell(Message::ToggleLocale(IsoLocale::De)));
        let _ = studio.iso.plan(&studio);
        let _ = studio.iso.locale_deltas(&studio);
        assert_eq!(studio.iso.cache.borrow().plan_computations, 4);
        assert_eq!(studio.iso.cache.borrow().deltas_computations, 3);

        // Project edits (adding a kit / Undo) invalidate both via Weak<Keyset>.
        studio.change(tell(Message::OnlyMissing(true)));
        let before_commit = studio.iso.plan(&studio).expect("before commit");
        studio.change(tell(Message::Commit));
        studio.change(tell(Message::Open));
        assert!(
            studio.iso.selected.is_empty(),
            "committing ISO kit must clear selected locales"
        );
        // Re-select the same locales to verify cache invalidation after commit.
        studio.change(tell(Message::ToggleLocale(IsoLocale::SeFi)));
        studio.change(tell(Message::ToggleLocale(IsoLocale::De)));
        let after_commit = studio.iso.plan(&studio).expect("after commit");
        assert!(
            after_commit.kit.keys.len() < before_commit.kit.keys.len(),
            "committed caps must be skipped after cache invalidation"
        );
        let _ = studio.iso.locale_deltas(&studio);
        let delta_computations_after_commit = studio.iso.cache.borrow().deltas_computations;
        studio.change(app::Message::Undo);
        let after_undo = studio.iso.plan(&studio).expect("after undo");
        assert_eq!(after_undo.kit.keys.len(), before_commit.kit.keys.len());
        let _ = studio.iso.locale_deltas(&studio);
        assert_eq!(
            studio.iso.cache.borrow().deltas_computations,
            delta_computations_after_commit + 1
        );

        // Editing a selected custom locale invalidates both via Weak<LocaleFile>.
        studio.change(tell(Message::ClearSelection));
        studio.change(tell(Message::OpenNewCustom));
        studio.change(tell(Message::CustomName("TestLoc".to_owned())));
        studio.change(tell(Message::CustomSeat("[".to_owned())));
        studio.change(tell(Message::CustomLegend("key:ă Ă".to_owned())));
        studio.change(tell(Message::SaveCustom));
        let plan_a = studio.iso.plan(&studio).expect("custom plan a");
        assert!(plan_a.kit.keys.iter().any(|k| k.legend == "key:ă Ă"));

        studio.change(tell(Message::OpenEditCustom(
            "locales/testloc.json".to_owned(),
        )));
        studio.change(tell(Message::CustomSeat("[".to_owned())));
        studio.change(tell(Message::CustomLegend("key:ț Ț".to_owned())));
        studio.change(tell(Message::SaveCustom));
        let plan_b = studio.iso.plan(&studio).expect("custom plan b");
        assert!(plan_b.kit.keys.iter().any(|k| k.legend == "key:ț Ț"));
        assert!(!plan_b.kit.keys.iter().any(|k| k.legend == "key:ă Ă"));
    }

    #[test]
    fn custom_locale_validation_accepts_key_standard_custom_legends_and_slash_display_names() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        let star_legend = || LegendEntry::Items {
            items: vec![fusio_core::schema::LegendItem {
                content: fusio_core::schema::LegendContent::Text("*".to_owned()),
                size: None,
                at: fusio_core::surface::Anchor::default(),
                dx: 0.0,
                dy: 0.0,
                ink: fusio_core::surface::InkChannel::Legend,
                family: None,
                centred: false,
            }],
            inset: None,
            spacing: 0.0,
            family: None,
        };

        // Add a project custom legend to keyset.json.
        let mut custom_map = NameMap::default();
        custom_map.insert("CustomGlyph".to_owned(), star_legend());
        assert!(is_valid_legend("key:ISO #", &custom_map));
        assert!(is_valid_legend("key:ă Ă", &custom_map));
        assert!(!is_valid_legend("key:CustomGlyph", &custom_map));
        assert!(is_valid_legend("CustomGlyph", &custom_map));
        assert!(is_valid_legend("text:Ș", &custom_map));
        assert!(!is_valid_legend("text:   ", &custom_map));
        assert!(!is_valid_legend("NotARealLegend", &custom_map));
        assert!(!is_valid_legend("key:NotARealLegend", &custom_map));

        // Display names with slashes like "Swiss DE/FR" and "DE/AT" are accepted and slugified.
        let mut editor = CustomLocaleEditor::new_blank();
        editor.name = "Swiss DE/FR".to_owned();
        editor.select_seat("ISO #".to_owned());
        editor.set_legend("key:ISO #".to_owned());
        let (path, locale) = editor.build(&studio.project).expect("Swiss DE/FR builds");
        assert_eq!(path, "locales/swiss-de-fr.json");
        assert_eq!(locale.name, "Swiss DE/FR");

        editor.name = "DE/AT".to_owned();
        let (path_de_at, locale_de_at) = editor.build(&studio.project).expect("DE/AT builds");
        assert_eq!(path_de_at, "locales/de-at.json");
        assert_eq!(locale_de_at.name, "DE/AT");

        // Reserved OS filename stems (e.g. "CON") are rejected on new locales.
        editor.name = "CON".to_owned();
        let err = editor
            .build(&studio.project)
            .expect_err("reserved stem CON must be rejected");
        assert!(err.contains("con"), "unexpected error: {err}");

        // Register a project custom legend via Edit::SetLegend and verify full round-trip:
        // SaveCustom with both plain custom legend ("MyStar") and `key:<standard>` ("key:ISO #")
        // resolves cleanly in IsoBuilder and validates in Keyset::load_draft.
        assert!(studio.edited(false, |_| Edit::SetLegend {
            id: "MyStar".to_owned(),
            legend: star_legend(),
        }));
        studio.change(tell(Message::Open));
        studio.change(tell(Message::OpenNewCustom));
        studio.change(tell(Message::CustomName("Star Layout".to_owned())));
        studio.change(tell(Message::CustomSeat("[".to_owned())));
        studio.change(tell(Message::CustomLegend("MyStar".to_owned())));
        studio.change(tell(Message::CustomSeat("]".to_owned())));
        studio.change(tell(Message::CustomLegend("key:ISO #".to_owned())));
        studio.change(tell(Message::SaveCustom));
        assert!(studio.iso.custom_editor.is_none());
        assert!(studio.iso.custom_paths.contains("locales/star-layout.json"));
        let plan = studio
            .iso
            .plan(&studio)
            .expect("saved custom locale with MyStar + key:ISO # must resolve and plan");
        assert!(plan.kit.keys.iter().any(|k| k.legend == "MyStar"));
        assert!(plan.kit.keys.iter().any(|k| k.legend == "key:ISO #"));
        studio.change(tell(Message::Commit));
        let compiled = studio.project.compile().unwrap();
        assert!(
            compiled.errors.is_empty(),
            "committed custom locale kit must validate cleanly: {:?}",
            compiled.errors
        );
    }

    #[test]
    fn custom_base_prunes_matching_overrides_and_refreshes_active_input() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        studio.change(tell(Message::Open));
        studio.change(tell(Message::OpenNewCustom));
        studio.change(tell(Message::CustomBase(IsoLocale::Iso)));
        // Seat "[" set to "Ü" (matches German base) and ";" set to "text:Ș" (differs from German "Ö").
        studio.change(tell(Message::CustomSeat(";".to_owned())));
        studio.change(tell(Message::CustomLegend("text:Ș".to_owned())));
        studio.change(tell(Message::CustomSeat("[".to_owned())));
        studio.change(tell(Message::CustomLegend("Ü".to_owned())));
        {
            let ed = studio.iso.custom_editor.as_ref().unwrap();
            assert_eq!(ed.keys.get("[").map(String::as_str), Some("Ü"));
            assert_eq!(ed.keys.get(";").map(String::as_str), Some("text:Ș"));
            assert_eq!(ed.legend_input, "Ü");
        }

        // Switching base to German prunes "[" (already "Ü" in DE), keeps ";", and clears active input.
        studio.change(tell(Message::CustomBase(IsoLocale::De)));
        let ed = studio.iso.custom_editor.as_ref().unwrap();
        assert_eq!(ed.base, IsoLocale::De);
        assert!(
            !ed.keys.contains_key("["),
            "override matching new base must be pruned"
        );
        assert_eq!(ed.keys.get(";").map(String::as_str), Some("text:Ș"));
        assert_eq!(
            ed.legend_input, "",
            "active seat legend_input must refresh when pruned"
        );
    }

    #[test]
    fn custom_locale_reports_invalid_non_active_seats_and_invalid_names() {
        let folder = copy();
        let studio = opened_in(folder.path(), &DARK);
        let legends = keyset_legends(&studio.project);

        let mut editor = CustomLocaleEditor::new_blank();
        // Empty name is reported clearly.
        assert_eq!(
            editor.build(&studio.project).unwrap_err(),
            "enter a name for the custom locale"
        );

        // Give it a valid name, add an invalid legend on ";", then move active seat to "[".
        editor.name = "My Locale".to_owned();
        editor.select_seat(";".to_owned());
        editor.set_legend("BogusLegendName".to_owned());
        editor.select_seat("[".to_owned());
        editor.set_legend("key:ă Ă".to_owned());

        let invalid = editor.invalid_seats(legends);
        assert_eq!(invalid.len(), 1);
        assert!(invalid.contains_key(";"));
        assert!(!invalid.contains_key("["));

        let err = editor
            .build(&studio.project)
            .expect_err("invalid non-active seat must block build");
        assert!(
            err.starts_with("seat ;:"),
            "expected seat ; error message, got: {err}"
        );
    }

    #[test]
    fn iso_plan_and_deltas_follow_destination_kit_legend_options() {
        use fusio_core::surface::legends::Script;

        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        assert!(
            studio.keyset.kits.len() >= 2,
            "demo keyset must have at least two kits"
        );
        let first_id = studio.keyset.kits[0].id.clone();
        let second_id = studio.keyset.kits[1].id.clone();

        // Give kit 0 Katakana script and kit 1 no script.
        let mut first_opts = studio.keyset.kits[0].options.clone();
        first_opts.script = Some(Script::Katakana);
        studio.change(app::Message::Edit(Edit::SetKitLegends {
            id: first_id,
            options: first_opts,
        }));
        let mut second_opts = studio.keyset.kits[1].options.clone();
        second_opts.script = None;
        studio.change(app::Message::Edit(Edit::SetKitLegends {
            id: second_id.clone(),
            options: second_opts,
        }));

        studio.change(tell(Message::Open));
        studio.change(tell(Message::ToggleLocale(IsoLocale::De)));
        studio.change(tell(Message::FullMode(true)));

        // New-kit destination falls back to the first kit's LegendOptions.
        let plan_default = studio.iso.plan(&studio).expect("default plan");
        assert_eq!(plan_default.kit.legends.script, Some(Script::Katakana));
        let _ = studio.iso.locale_delta(&studio, IsoLocale::Fr);
        let plan_runs = studio.iso.cache.borrow().plan_computations;
        let delta_runs = studio.iso.cache.borrow().deltas_computations;

        // Switching destination to the second kit invalidates both caches and inherits its options.
        studio.change(tell(Message::Destination(Some(second_id))));
        let plan_second = studio.iso.plan(&studio).expect("second kit plan");
        assert_eq!(plan_second.kit.legends.script, None);
        let _ = studio.iso.locale_delta(&studio, IsoLocale::Fr);
        assert_eq!(studio.iso.cache.borrow().plan_computations, plan_runs + 1);
        assert_eq!(
            studio.iso.cache.borrow().deltas_computations,
            delta_runs + 1
        );
    }
}
