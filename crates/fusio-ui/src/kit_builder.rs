//! State and message handling for the unified 3-tab "Add a Kit" panel (`From Boards`).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Arc, Weak};

use fusio_core::kit::compose::{
    ComposeOptions, ComposeResult, ComposeTarget, KeyCategory, compose_kit,
};
use fusio_core::kit::iso::ResolvedLocale;
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::schema::{LegendOptions, LocaleRef};
use fusio_studio::draft::ProjectDraft;
use fusio_studio::keyboards::BoardFamily;
use fusio_studio::kitting::{self, IsoDestination};

use crate::app::{self, Studio};
use crate::panel::{AddKitTab, Panel};

/// Widget ID for the optional Kit Name field in the From Boards tab.
pub const BUILDER_KIT_NAME_ID: &str = "kit-builder-name";
/// Widget ID for the board search input in the From Boards tab.
pub const BUILDER_SEARCH_ID: &str = "kit-builder-search";

#[derive(Debug, Clone)]
pub enum Message {
    /// Open the unified Add a Kit panel on a specific tab.
    Open(AddKitTab),
    /// Switch active tab inside the open Add a Kit panel.
    Tab(AddKitTab),
    /// Toggle a curated board on or off in `From Boards`.
    ToggleBoard(ExampleBoard),
    /// Clear all selected boards.
    ClearBoards,
    /// Filter visible boards by family (`None` = all 64 boards).
    FamilyFilter(Option<BoardFamily>),
    /// Update the board search text.
    Search(String),
    /// Toggle one of the four functional categories (`alphas`, `mods`, `spacebars`, `numpad`).
    ToggleCategory(KeyCategory),
    /// `true` = Don't duplicate (subtract existing supply), `false` = Duplicate.
    Dedupe(bool),
    /// Force every emitted cap to a specific style (`None` = Auto).
    StyleOverride(Option<String>),
    /// Optional ISO locale applied to physical ISO targets.
    Locale(Option<LocaleRef>),
    /// Shared destination across tabs: `None` = Create a new kit, `Some(id)` = Append into kit.
    Destination(Option<String>),
    /// Optional kit display name when creating a new kit.
    KitName(String),
    /// Toggle whether selected boards are also added as placements.
    AddPlacements(bool),
    /// Atomically commit the composed kit to the project.
    Commit,
}

pub fn tell(message: Message) -> app::Message {
    app::Message::InKitBuilder(message)
}

struct PlanKey {
    keyset: Weak<Keyset>,
    custom_locale: Option<(String, Weak<fusio_core::schema::LocaleFile>)>,
    boards: BTreeSet<ExampleBoard>,
    categories: BTreeSet<KeyCategory>,
    dedupe: bool,
    style_override: Option<String>,
    locale: Option<LocaleRef>,
    into_kit: Option<String>,
    kit_name: String,
}

impl PlanKey {
    fn capture(builder: &KitBuilder, studio: &Studio) -> Self {
        let custom_locale = match &builder.locale {
            Some(LocaleRef::File(path)) => Some((
                path.clone(),
                studio
                    .project
                    .now()
                    .locales
                    .get(path)
                    .map_or_else(Weak::new, Arc::downgrade),
            )),
            _ => None,
        };
        Self {
            keyset: Arc::downgrade(&studio.keyset),
            custom_locale,
            boards: builder.boards.clone(),
            categories: builder.categories.clone(),
            dedupe: builder.dedupe,
            style_override: builder.style_override.clone(),
            locale: builder.locale.clone(),
            into_kit: builder.into_kit.clone(),
            kit_name: builder.kit_name.clone(),
        }
    }

    fn matches(&self, builder: &KitBuilder, studio: &Studio) -> bool {
        let keyset_ok = self
            .keyset
            .upgrade()
            .is_some_and(|live| Arc::ptr_eq(&live, &studio.keyset));
        if !keyset_ok
            || self.boards != builder.boards
            || self.categories != builder.categories
            || self.dedupe != builder.dedupe
            || self.style_override != builder.style_override
            || self.locale != builder.locale
            || self.into_kit != builder.into_kit
            || self.kit_name != builder.kit_name
        {
            return false;
        }
        match (&self.custom_locale, &builder.locale) {
            (Some((p1, weak)), Some(LocaleRef::File(p2))) if p1 == p2 => {
                match (weak.upgrade(), studio.project.now().locales.get(p2)) {
                    (Some(live), Some(arc)) => Arc::ptr_eq(&live, arc),
                    (None, None) => true,
                    _ => false,
                }
            }
            (None, Some(LocaleRef::File(_)))
            | (Some(_), None | Some(LocaleRef::Builtin(_) | LocaleRef::File(_))) => false,
            _ => true,
        }
    }
}

#[derive(Default)]
struct BuilderCache {
    plan: Option<(PlanKey, Option<Result<ComposeResult, String>>)>,
}

/// Persistent state for the unified 3-tab Add a Kit panel.
pub struct KitBuilder {
    pub boards: BTreeSet<ExampleBoard>,
    pub family_filter: Option<BoardFamily>,
    pub search: String,
    pub categories: BTreeSet<KeyCategory>,
    pub dedupe: bool,
    pub style_override: Option<String>,
    pub locale: Option<LocaleRef>,
    /// Shared destination across all three Add a Kit tabs (`From Boards`, `Regional ISO`, `Presets`).
    pub into_kit: Option<String>,
    pub kit_name: String,
    pub add_placements: bool,
    cache: RefCell<BuilderCache>,
}

impl fmt::Debug for KitBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KitBuilder")
            .field("boards", &self.boards)
            .field("family_filter", &self.family_filter)
            .field("search", &self.search)
            .field("categories", &self.categories)
            .field("dedupe", &self.dedupe)
            .field("style_override", &self.style_override)
            .field("locale", &self.locale)
            .field("into_kit", &self.into_kit)
            .field("kit_name", &self.kit_name)
            .field("add_placements", &self.add_placements)
            .finish_non_exhaustive()
    }
}

impl Clone for KitBuilder {
    fn clone(&self) -> Self {
        Self {
            boards: self.boards.clone(),
            family_filter: self.family_filter,
            search: self.search.clone(),
            categories: self.categories.clone(),
            dedupe: self.dedupe,
            style_override: self.style_override.clone(),
            locale: self.locale.clone(),
            into_kit: self.into_kit.clone(),
            kit_name: self.kit_name.clone(),
            add_placements: self.add_placements,
            cache: RefCell::new(BuilderCache::default()),
        }
    }
}

impl PartialEq for KitBuilder {
    fn eq(&self, other: &Self) -> bool {
        self.boards == other.boards
            && self.family_filter == other.family_filter
            && self.search == other.search
            && self.categories == other.categories
            && self.dedupe == other.dedupe
            && self.style_override == other.style_override
            && self.locale == other.locale
            && self.into_kit == other.into_kit
            && self.kit_name == other.kit_name
            && self.add_placements == other.add_placements
    }
}

impl Eq for KitBuilder {}

impl Default for KitBuilder {
    fn default() -> Self {
        Self {
            boards: BTreeSet::new(),
            family_filter: None,
            search: String::new(),
            categories: KeyCategory::ALL.iter().copied().collect(),
            dedupe: true,
            style_override: None,
            locale: None,
            into_kit: None,
            kit_name: String::new(),
            add_placements: false,
            cache: RefCell::new(BuilderCache::default()),
        }
    }
}

impl KitBuilder {
    /// Drop stale destination kit, style override, or custom locale references after project edits/undo.
    pub fn prune(&mut self, keyset: &Keyset, draft: &ProjectDraft) {
        if let Some(id) = &self.into_kit
            && keyset.kit(id).is_none()
        {
            self.into_kit = None;
        }
        if let Some(style) = &self.style_override
            && !keyset.styles.iter().any(|s| s.name == *style)
        {
            self.style_override = None;
        }
        if let Some(LocaleRef::File(path)) = &self.locale
            && !draft.locales.contains_key(path)
        {
            self.locale = None;
        }
    }

    /// Legend options inherited when composing or previewing a kit: the destination kit's
    /// options when appending, else the keyset's first kit, else defaults.
    #[must_use]
    pub fn legend_options(&self, keyset: &Keyset) -> LegendOptions {
        self.into_kit
            .as_deref()
            .and_then(|id| keyset.kit(id))
            .or_else(|| keyset.kits.first())
            .map(|k| k.options.clone())
            .unwrap_or_default()
    }

    /// Boards currently visible under the active search query or family filter.
    #[must_use]
    pub fn visible_boards(&self) -> Vec<ExampleBoard> {
        if !self.search.trim().is_empty() {
            fusio_studio::keyboards::search(&self.search)
                .into_iter()
                .map(|(board, _)| board)
                .collect()
        } else if let Some(family) = self.family_filter {
            family.boards()
        } else {
            ExampleBoard::ALL.to_vec()
        }
    }

    /// Selected boards ordered deterministically by [`ExampleBoard::ALL`].
    #[must_use]
    pub fn ordered_boards(&self) -> Vec<ExampleBoard> {
        ExampleBoard::ALL
            .iter()
            .copied()
            .filter(|b| self.boards.contains(b))
            .collect()
    }

    /// Resolve the optional ISO locale override against `draft`.
    fn resolve_locales(&self, draft: &ProjectDraft) -> Vec<ResolvedLocale> {
        match &self.locale {
            None => Vec::new(),
            Some(LocaleRef::Builtin(loc)) => vec![ResolvedLocale::builtin(*loc)],
            Some(LocaleRef::File(path)) => draft
                .locales
                .get(path)
                .and_then(|file| ResolvedLocale::from_file(file, path).ok())
                .into_iter()
                .collect(),
        }
    }

    /// Compute the live [`ComposeResult`] for the current selection (cached).
    /// Returns `None` when no boards or no categories are selected.
    #[must_use]
    pub fn plan(&self, studio: &Studio) -> Option<Result<ComposeResult, String>> {
        {
            let cache = self.cache.borrow();
            if let Some((key, cached)) = &cache.plan
                && key.matches(self, studio)
            {
                return cached.clone();
            }
        }
        let computed = self.compute(studio);
        let mut cache = self.cache.borrow_mut();
        cache.plan = Some((PlanKey::capture(self, studio), computed.clone()));
        computed
    }

    fn compute(&self, studio: &Studio) -> Option<Result<ComposeResult, String>> {
        if self.boards.is_empty() || self.categories.is_empty() {
            return None;
        }
        let rows = studio.keyset.rows();
        let legends = self.legend_options(&studio.keyset);
        let mut targets = Vec::with_capacity(self.boards.len());
        for board in self.ordered_boards() {
            match ComposeTarget::example(board, rows) {
                Ok(t) => targets.push(t),
                Err(err) => return Some(Err(err.to_string())),
            }
        }
        let locales = self.resolve_locales(studio.project.now());
        let name = (!self.kit_name.trim().is_empty()).then(|| self.kit_name.trim().to_owned());
        let res = compose_kit(ComposeOptions {
            name,
            targets,
            locales,
            rows,
            categories: self.categories.clone(),
            dedupe: self.dedupe && !studio.keyset.kits.is_empty(),
            existing: Some(&studio.keyset),
            style_override: self.style_override.clone(),
            legends,
        })
        .map_err(|e| e.to_string());
        Some(res)
    }
}

impl Studio {
    pub fn in_kit_builder(&mut self, message: Message) {
        match message {
            Message::Open(tab) | Message::Tab(tab) => {
                self.iso.custom_editor = None;
                self.kit_builder.prune(&self.keyset, self.project.now());
                if tab == AddKitTab::RegionalIso {
                    self.iso
                        .custom_paths
                        .retain(|p| self.project.now().locales.contains_key(p));
                }
                self.panel = Some(Panel::AddKit(tab));
            }
            Message::ToggleBoard(board) => {
                if !self.kit_builder.boards.remove(&board) {
                    self.kit_builder.boards.insert(board);
                }
            }
            Message::ClearBoards => self.kit_builder.boards.clear(),
            Message::FamilyFilter(family) => {
                self.kit_builder.family_filter = family;
                self.kit_builder.search.clear();
            }
            Message::Search(text) => {
                if !text.trim().is_empty() {
                    self.kit_builder.family_filter = None;
                }
                self.kit_builder.search = text;
            }
            Message::ToggleCategory(cat) => {
                if !self.kit_builder.categories.remove(&cat) {
                    self.kit_builder.categories.insert(cat);
                }
            }
            Message::Dedupe(dedupe) => self.kit_builder.dedupe = dedupe,
            Message::StyleOverride(style) => self.kit_builder.style_override = style,
            Message::Locale(locale) => self.kit_builder.locale = locale,
            Message::Destination(dest) => self.kit_builder.into_kit = dest,
            Message::KitName(name) => self.kit_builder.kit_name = name,
            Message::AddPlacements(add) => self.kit_builder.add_placements = add,
            Message::Commit => self.commit_composed_kit(),
        }
    }

    fn commit_composed_kit(&mut self) {
        if self.keyset.styles.is_empty() {
            self.refused = Some("add a style before composing a kit".to_owned());
            return;
        }
        let Some(result) = self.kit_builder.plan(self) else {
            self.refused = Some(
                if self.kit_builder.boards.is_empty() {
                    "select at least one keyboard layout"
                } else {
                    "enable at least one key category"
                }
                .to_owned(),
            );
            return;
        };
        let built = match result {
            Ok(built) => built,
            Err(why) => {
                self.refused = Some(why);
                return;
            }
        };
        if built.kit.keys.is_empty() {
            self.refused = Some(if built.total_before_dedupe == 0 {
                "the selected boards have no keys in the enabled categories".to_owned()
            } else {
                format!(
                    "all {} caps are already in your set — switch to Duplicate to add them anyway",
                    built.duplicates_skipped
                )
            });
            return;
        }

        let destination = match &self.kit_builder.into_kit {
            Some(id) if self.keyset.kit(id).is_some() => IsoDestination::IntoKit(id.clone()),
            _ => IsoDestination::NewKit {
                name: self.kit_builder.kit_name.clone(),
            },
        };
        let target_boards = if self.kit_builder.add_placements {
            self.kit_builder.ordered_boards()
        } else {
            Vec::new()
        };
        let locale_ref = self.kit_builder.locale.as_ref();
        let (target_id, edit) = kitting::apply_composed_kit_edit(
            &self.keyset,
            built.kit,
            destination,
            &target_boards,
            locale_ref,
        );
        if self.edited(false, |_| edit) {
            self.kit_builder.kit_name.clear();
            self.kit_builder.boards.clear();
            self.panel = None;
            if let Some(idx) = self.keyset.kits.iter().position(|k| k.id == target_id) {
                self.show_kit(idx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{self, AuditLocale};
    use crate::boards;
    use crate::testing::{copy, opened_in};
    use crate::theme::DARK;
    use fusio_core::kit::iso::{IsoBundle, IsoLocale};
    use fusio_studio::keyboards::search;

    #[test]
    fn from_boards_composes_deduped_and_duplicate_kits_with_categories_and_undo() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let kits_before = studio.keyset.kits.len();
        let placements_before = studio.keyset.placements.len();

        studio.change(tell(Message::Open(AddKitTab::FromBoards)));
        assert_eq!(studio.panel, Some(Panel::AddKit(AddKitTab::FromBoards)));

        // Select 60-split-7u and filter to Spacebars only with forced accent style.
        studio.change(tell(Message::ToggleBoard(ExampleBoard::SixtySplit7u)));
        for cat in [KeyCategory::Alphas, KeyCategory::Mods, KeyCategory::Numpad] {
            studio.change(tell(Message::ToggleCategory(cat)));
        }
        studio.change(tell(Message::StyleOverride(Some("accent".to_owned()))));
        studio.change(tell(Message::Dedupe(false)));
        studio.change(tell(Message::AddPlacements(true)));

        let plan = studio
            .kit_builder
            .plan(&studio)
            .expect("plan")
            .expect("valid compose result");
        assert_eq!(plan.kit.keys.len(), 2);
        assert!(plan.kit.keys.iter().all(|k| k.style == "accent"));

        studio.change(tell(Message::Commit));
        assert_eq!(studio.refused, None);
        assert_eq!(studio.panel, None);
        assert_eq!(studio.keyset.kits.len(), kits_before + 1);
        assert_eq!(studio.keyset.placements.len(), placements_before + 1);

        // Undo removes both kit and placement atomically.
        studio.change(app::Message::Undo);
        assert_eq!(studio.keyset.kits.len(), kits_before);
        assert_eq!(studio.keyset.placements.len(), placements_before);
    }

    #[test]
    fn from_boards_tab_switches_cleanly_and_blocks_sheet_hotkeys_while_typing() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        for tab in [
            AddKitTab::FromBoards,
            AddKitTab::RegionalIso,
            AddKitTab::Presets,
            AddKitTab::FromBoards,
        ] {
            studio.change(tell(Message::Tab(tab)));
            assert_eq!(studio.panel, Some(Panel::AddKit(tab)));
            assert!(!studio.keys_are_for_sheet());
        }

        // Typing into search or kit name must keep keys out of the sheet.
        studio.change(tell(Message::Search("split".to_owned())));
        assert_eq!(studio.kit_builder.search, "split");
        studio.change(tell(Message::KitName("My Custom Kit".to_owned())));
        assert_eq!(studio.kit_builder.kit_name, "My Custom Kit");
        assert!(!studio.keys_are_for_sheet());
    }

    #[test]
    fn wizard_search_and_family_filter_expose_all_64_boards() {
        let folder = copy();
        let mut wizard =
            crate::wizard::Wizard::new(fusio_studio::scaffold::Start::board_first(), folder.path());
        wizard.change(crate::wizard::Message::BoardFamily(Some(
            BoardFamily::Split,
        )));
        assert_eq!(wizard.board_family, Some(BoardFamily::Split));
        assert!(
            BoardFamily::Split
                .boards()
                .contains(&ExampleBoard::SplitThumb76)
        );

        wizard.change(crate::wizard::Message::BoardSearch(
            "60-split-7u".to_owned(),
        ));
        let hits: Vec<ExampleBoard> = search(&wizard.board_search)
            .into_iter()
            .map(|(b, _)| b)
            .collect();
        assert!(hits.contains(&ExampleBoard::SixtySplit7u));
    }

    #[test]
    fn audit_locale_filter_and_one_click_localized_board_add() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        studio.change(app::Message::Go(app::Tab::Boards));
        studio.change(boards::tell(boards::Message::See(boards::View::Audit)));

        // Switching to German ISO synchronously recomputes audit with DE ISO boards.
        studio.change(boards::tell(boards::Message::InAudit(
            audit::Message::SetLocale(AuditLocale::Builtin(IsoLocale::De)),
        )));
        studio.count_again();
        let de_audit = studio.boards.counting.audit().expect("de audit");
        assert_eq!(de_audit.locales, vec![IsoLocale::De.title()]);

        // Switching to NorDeUK bundle resolves all 5 locales synchronously.
        studio.change(boards::tell(boards::Message::InAudit(
            audit::Message::SetLocale(AuditLocale::Bundle(IsoBundle::Nordeuk)),
        )));
        studio.count_again();
        let nordeuk_audit = studio.boards.counting.audit().expect("nordeuk audit");
        assert_eq!(
            nordeuk_audit.locales.len(),
            IsoBundle::Nordeuk.locales().len()
        );

        // 1-click Open on a localized ISO board adds a placement with locale set.
        let before = studio.keyset.placements.len();
        studio.change(boards::tell(boards::Message::InAudit(
            audit::Message::Open("tkl-iso (German ISO)".to_owned()),
        )));
        assert_eq!(studio.keyset.placements.len(), before + 1);
        let (added_name, _) = studio.own_board().expect("chosen board");
        let added = studio
            .project
            .now()
            .keyset
            .as_deref()
            .and_then(|ks| ks.placements.get(added_name))
            .expect("placement in draft");
        assert_eq!(added.locale, Some(LocaleRef::Builtin(IsoLocale::De)));
    }

    #[test]
    fn family_selection_clears_search_and_search_clears_family_in_wizard_and_from_boards() {
        let folder = copy();
        let mut wizard =
            crate::wizard::Wizard::new(fusio_studio::scaffold::Start::board_first(), folder.path());
        wizard.change(crate::wizard::Message::BoardSearch("ergo".to_owned()));
        assert_eq!(wizard.board_search, "ergo");
        wizard.change(crate::wizard::Message::BoardFamily(Some(
            BoardFamily::Split,
        )));
        assert_eq!(wizard.board_search, "");
        assert_eq!(wizard.visible_boards(), BoardFamily::Split.boards());
        wizard.change(crate::wizard::Message::BoardSearch(
            "60-split-7u".to_owned(),
        ));
        assert_eq!(wizard.board_family, None);
        assert!(
            wizard
                .visible_boards()
                .contains(&ExampleBoard::SixtySplit7u)
        );

        let mut studio = opened_in(folder.path(), &DARK);
        studio.change(tell(Message::Search("ergo".to_owned())));
        studio.change(tell(Message::FamilyFilter(Some(BoardFamily::Split))));
        assert_eq!(studio.kit_builder.search, "");
        assert_eq!(
            studio.kit_builder.visible_boards(),
            BoardFamily::Split.boards()
        );
        studio.change(tell(Message::Search("60-split-7u".to_owned())));
        assert_eq!(studio.kit_builder.family_filter, None);
        assert!(
            studio
                .kit_builder
                .visible_boards()
                .contains(&ExampleBoard::SixtySplit7u)
        );
    }

    #[test]
    fn add_kit_shares_destination_and_clears_selection_on_commit() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        // Selecting a destination in From Boards carries through Regional ISO and Presets.
        let dest = studio.keyset.kits[0].id.clone();
        studio.change(tell(Message::Open(AddKitTab::FromBoards)));
        studio.change(tell(Message::Destination(Some(dest.clone()))));
        studio.change(tell(Message::Tab(AddKitTab::RegionalIso)));
        assert_eq!(studio.kit_builder.into_kit.as_deref(), Some(dest.as_str()));

        // Selecting None in Regional ISO updates the shared destination for From Boards & Presets.
        studio.change(app::Message::InIso(crate::iso::Message::Destination(None)));
        assert_eq!(studio.kit_builder.into_kit, None);

        // Committing From Boards clears selected boards.
        studio.change(tell(Message::Tab(AddKitTab::FromBoards)));
        studio.change(tell(Message::ToggleBoard(ExampleBoard::SixtySplit7u)));
        studio.change(tell(Message::Dedupe(false)));
        studio.change(tell(Message::Commit));
        assert_eq!(studio.refused, None);
        assert!(studio.kit_builder.boards.is_empty());

        // Committing Regional ISO clears selected locales/custom_paths/full.
        studio.change(tell(Message::Open(AddKitTab::RegionalIso)));
        studio.change(app::Message::InIso(crate::iso::Message::ToggleLocale(
            IsoLocale::De,
        )));
        studio.change(app::Message::InIso(crate::iso::Message::FullMode(true)));
        studio.change(app::Message::InIso(crate::iso::Message::Commit));
        assert_eq!(studio.refused, None);
        assert!(studio.iso.selected.is_empty());
        assert!(studio.iso.custom_paths.is_empty());
        assert!(!studio.iso.full);
    }

    #[test]
    fn presets_inherit_script_legend_options_without_misdeduping_homing_fj() {
        use fusio_core::kit::templates::KitPreset;
        use fusio_core::surface::legends::Script;
        use fusio_studio::edit::Edit;

        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);
        let base_id = studio.keyset.kits[0].id.clone();

        // Enable Katakana sublegends on the base kit (Cherry F/J become Homing::Scoop).
        let mut options = studio.keyset.kit(&base_id).unwrap().options.clone();
        options.script = Some(Script::Katakana);
        studio.change(app::Message::Edit(Edit::SetKitLegends {
            id: base_id.clone(),
            options,
        }));
        assert_eq!(
            studio.keyset.kit(&base_id).unwrap().options.script,
            Some(Script::Katakana)
        );

        let mut hhkb = KitPreset::Hhkb.kit_of(studio.keyset.rows());
        hhkb.legends = studio.kit_builder.legend_options(&studio.keyset);
        let delta = fusio_studio::kitting::dedupe_preset_keys(&studio.keyset, &hhkb);
        assert!(
            !delta
                .unique
                .iter()
                .any(|k| k.legend == "F" || k.legend == "J"),
            "F and J must deduplicate against script-enabled base kit: {:?}",
            delta.unique.iter().map(|k| &k.legend).collect::<Vec<_>>()
        );

        // In default only-missing mode, HHKB is completely covered by the base kit (no false F/J).
        studio.change(tell(Message::Open(AddKitTab::Presets)));
        studio.change(app::Message::AddPreset(KitPreset::Hhkb));
        assert!(
            studio
                .refused
                .as_deref()
                .is_some_and(|msg| msg.contains("all 60 caps in HHKB")),
            "expected already-covered refusal, got {:?}",
            studio.refused
        );

        // Switching to standalone duplicate mode creates a kit inheriting the keyset's LegendOptions.
        studio.refused = None;
        studio.change(app::Message::PresetOnlyMissing(false));
        studio.change(app::Message::AddPreset(KitPreset::Hhkb));
        assert_eq!(studio.refused, None);
        let added = studio.keyset.kits.last().unwrap();
        assert_eq!(added.options.script, Some(Script::Katakana));
    }
}
