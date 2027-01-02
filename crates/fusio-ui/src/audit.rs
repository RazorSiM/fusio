//! What the kits cover of the built-in curated keyboards, computed synchronously whenever the kits
//! or audit scope change.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Weak};

use fusio_core::files;
use fusio_core::kit::iso::{IsoBundle, IsoLocale, ResolvedLocale};
use fusio_core::kit::keyset::PlacementLayout;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::survey::{Family, Survey};
use fusio_core::schema::LocaleRef;
use fusio_studio::audit::Audit;
use fusio_studio::compiled::MissingCap;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::edit::Edit;
use fusio_studio::kitting;

use crate::app::Studio;
use crate::boards;

/// Where a report goes, in the project's folder.
const REPORT: &str = "coverage.json";

/// Optional ISO locale filter applied to physical ISO boards during the Compatibility Audit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AuditLocale {
    #[default]
    None,
    Bundle(IsoBundle),
    Builtin(IsoLocale),
    Custom(String),
}

impl AuditLocale {
    /// Resolve this filter into concrete [`ResolvedLocale`]s.
    #[must_use]
    pub fn resolve(&self, draft: &ProjectDraft) -> Vec<ResolvedLocale> {
        match self {
            Self::None => Vec::new(),
            Self::Bundle(bundle) => bundle
                .locales()
                .iter()
                .copied()
                .map(ResolvedLocale::builtin)
                .collect(),
            Self::Builtin(locale) => vec![ResolvedLocale::builtin(*locale)],
            Self::Custom(path) => draft
                .locales
                .get(path)
                .and_then(|file| ResolvedLocale::from_file(file, path).ok())
                .into_iter()
                .collect(),
        }
    }

    /// Human-readable label for badges and selectors.
    #[must_use]
    pub fn label(&self, draft: &ProjectDraft) -> String {
        match self {
            Self::None => "US-ISO (default)".to_owned(),
            Self::Bundle(bundle) => bundle.title().to_owned(),
            Self::Builtin(locale) => format!("{} — {}", locale.code(), locale.title()),
            Self::Custom(path) => draft
                .locales
                .get(path)
                .filter(|file| !file.name.trim().is_empty())
                .map_or_else(|| path.clone(), |file| file.name.clone()),
        }
    }
}

/// What a count is of: the mark of the kits, the scoped kit IDs (empty = all kits), the
/// active ISO locale filter, and a weak pointer to any active custom locale file so edits to
/// `locales/*.json` invalidate the cached audit immediately.
#[derive(Debug, Clone)]
pub struct State {
    mark: u64,
    scope: BTreeSet<String>,
    locale: AuditLocale,
    custom_locale: Option<Weak<fusio_core::schema::LocaleFile>>,
}

impl State {
    fn matches(&self, other: &Self) -> bool {
        if self.mark != other.mark || self.scope != other.scope || self.locale != other.locale {
            return false;
        }
        match (&self.custom_locale, &other.custom_locale) {
            (Some(a), Some(b)) => match (a.upgrade(), b.upgrade()) {
                (Some(a), Some(b)) => Arc::ptr_eq(&a, &b),
                (None, None) => true,
                _ => false,
            },
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The kit that caps go to.
    Into(String),
    /// Send advised caps into a brand-new add-on kit created in one Undo step.
    TargetNewKit,
    /// Toggle a kit in the Compatibility Audit scope filter (empty scope = all kits).
    ToggleKit(String),
    /// Restrict the audit scope to the primary (first) kit only.
    ScopeBaseOnly,
    /// Reset the audit scope to include all kits.
    ScopeAll,
    /// Apply an ISO locale or bundle filter to physical ISO boards during the audit.
    SetLocale(AuditLocale),
    /// Expand or collapse the interactive family drilldown drawer.
    SelectFamily(Option<Family>),
    /// Add the caps of a step to it.
    Add(usize),
    /// Add the cap at this place of the list for more keys as designed.
    AddOwn(usize),
    /// See all steps, or only the first ones.
    ShowAll(bool),
    /// Open or add one of the built-in keyboards by its slug (optionally with a locale suffix).
    Open(String),
    Export(Over),
    Exported(Exported),
    /// Leave the file as it is.
    KeepOld,
}

/// What to do about a report that is there already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Ask,
    Write,
    /// Give the new one another name.
    Beside,
}

/// What came of writing a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exported {
    /// There is another one, and nobody has said what to do about it.
    Asks,
    Written(String),
    Failed(String),
}

impl Message {
    pub fn is_passive(&self) -> bool {
        matches!(self, Self::Exported(_))
    }
}

/// Cached near-miss entry precomputed when an audit completes.
#[derive(Debug, Clone)]
pub struct CachedNearMiss {
    pub name: String,
    pub lacks: usize,
    pub caps: Vec<fusio_core::layout::survey::NeededCap>,
}

/// Cached family drilldown summary precomputed when an audit completes.
#[derive(Debug, Clone)]
pub struct CachedFamilyDrilldown {
    pub total: usize,
    pub fitting: usize,
    pub top_blocker: Option<(fusio_core::profile::spec::CapSpec, String, usize)>,
    pub near_misses: Vec<CachedNearMiss>,
    pub passing: Vec<String>,
}

/// Cached synchronous audit state.
#[derive(Debug, Default)]
pub struct Counting {
    audit: Option<(State, Arc<Audit>)>,
    /// Precomputed near-miss pills (for `views/audit.rs`).
    pub nearest: Vec<CachedNearMiss>,
    /// Precomputed per-family drilldowns (for `views/audit.rs`).
    pub family_drills: std::collections::BTreeMap<Family, CachedFamilyDrilldown>,
    pub exported: Option<Exported>,
    /// Whether all steps show, and not only the first ones.
    pub shows_all: bool,
    /// Selected kit IDs to audit; empty means all kits in the keyset.
    pub scope: BTreeSet<String>,
    /// Optional ISO locale filter applied to physical ISO boards.
    pub locale: AuditLocale,
    /// Family currently expanded in the interactive drilldown drawer.
    pub selected_family: Option<Family>,
    /// When true, `Caps go to` creates a new compatibility add-on kit on the next add.
    pub new_kit_target: bool,
}

impl Counting {
    pub fn audit(&self) -> Option<&Arc<Audit>> {
        self.audit.as_ref().map(|(_, audit)| audit)
    }

    /// Whether `kit_id` is included in the current audit scope.
    pub fn includes_kit(&self, kit_id: &str) -> bool {
        self.scope.is_empty() || self.scope.contains(kit_id)
    }
}

fn tell(message: Message) -> crate::app::Message {
    boards::tell(boards::Message::InAudit(message))
}

impl Studio {
    pub fn in_audit(&mut self, message: Message) {
        match message {
            Message::Into(kit) => {
                self.boards.counting.new_kit_target = false;
                self.boards.kit = Some(kit);
            }
            Message::TargetNewKit => {
                self.boards.counting.new_kit_target = true;
            }
            Message::ToggleKit(id) => self.toggle_audit_kit(&id),
            Message::ScopeBaseOnly => {
                if let Some(first) = self.keyset.kits.first() {
                    let mut scope = BTreeSet::new();
                    scope.insert(first.id.clone());
                    if self.keyset.kits.len() <= 1 {
                        scope.clear();
                    }
                    self.boards.counting.scope = scope;
                }
            }
            Message::ScopeAll => {
                self.boards.counting.scope.clear();
            }
            Message::SetLocale(locale) => {
                self.boards.counting.locale = locale;
            }
            Message::SelectFamily(family) => {
                let current = self.boards.counting.selected_family;
                self.boards.counting.selected_family =
                    if current == family { None } else { family };
            }
            Message::Add(step) => self.add_advised(|survey| {
                let step = survey.advice.get(step)?;
                Some(step.add.iter().map(Into::into).collect())
            }),
            Message::AddOwn(place) => {
                self.add_advised(|survey| Some(vec![survey.own_legends.get(place)?.into()]));
            }
            Message::ShowAll(shows_all) => self.boards.counting.shows_all = shows_all,
            Message::Open(name) => self.open_near(&name),
            Message::Export(over) => self.export_audit(over),
            Message::Exported(exported) => self.boards.counting.exported = Some(exported),
            Message::KeepOld => self.boards.counting.exported = None,
        }
    }

    fn toggle_audit_kit(&mut self, id: &str) {
        let all_ids: BTreeSet<String> = self.keyset.kits.iter().map(|k| k.id.clone()).collect();
        if !all_ids.contains(id) {
            return;
        }
        let scope = &mut self.boards.counting.scope;
        if scope.is_empty() {
            if all_ids.len() > 1 {
                *scope = all_ids;
                scope.remove(id);
            }
            return;
        }
        if scope.contains(id) {
            if scope.len() > 1 {
                scope.remove(id);
            }
        } else {
            scope.insert(id.to_owned());
        }
        if scope.len() >= all_ids.len() {
            scope.clear();
        }
    }

    /// Recompute the curated compatibility audit synchronously whenever `(mark, scope)` changes.
    pub fn count_again(&mut self) {
        if self.project.history().is_live() {
            return;
        }
        let Some(mark) = self.boards.mark else {
            return;
        };
        let valid_ids: BTreeSet<&str> = self.keyset.kits.iter().map(|k| k.id.as_str()).collect();
        let draft = self.project.now();
        let counting = &mut self.boards.counting;
        counting.scope.retain(|id| valid_ids.contains(id.as_str()));
        if counting.scope.len() >= valid_ids.len() {
            counting.scope.clear();
        }
        if let AuditLocale::Custom(path) = &counting.locale
            && !draft.locales.contains_key(path)
        {
            counting.locale = AuditLocale::None;
        }
        let custom_locale = match &counting.locale {
            AuditLocale::Custom(path) => draft.locales.get(path).map(Arc::downgrade),
            _ => None,
        };
        let state = State {
            mark,
            scope: counting.scope.clone(),
            locale: counting.locale.clone(),
            custom_locale,
        };
        if counting
            .audit
            .as_ref()
            .is_some_and(|(old, _)| old.matches(&state))
        {
            return;
        }
        let scope_ref = (!state.scope.is_empty()).then_some(&state.scope);
        let locales = state.locale.resolve(draft);
        let audit = Arc::new(Audit::new_scoped(&self.keyset, scope_ref, &locales));
        if !matches!(counting.exported, Some(Exported::Asks)) {
            counting.exported = None;
        }
        counting.nearest = audit
            .nearest_with_caps(8)
            .into_iter()
            .map(|(report, lacks, caps)| CachedNearMiss {
                name: report.name.clone(),
                lacks,
                caps,
            })
            .collect();
        counting.family_drills = audit
            .survey
            .families
            .iter()
            .map(|share| {
                let d = audit.family_drilldown(share.family, 5, 3);
                (
                    share.family,
                    CachedFamilyDrilldown {
                        total: d.total,
                        fitting: d.fitting,
                        top_blocker: d.top_blocker,
                        near_misses: d
                            .near_misses
                            .into_iter()
                            .map(|(r, lacks)| CachedNearMiss {
                                name: r.name.clone(),
                                lacks,
                                caps: r.lacks.clone(),
                            })
                            .collect(),
                        passing: d.passing.into_iter().map(|r| r.name.clone()).collect(),
                    },
                )
            })
            .collect();
        counting.audit = Some((state, audit));
    }

    /// The kit that caps go to for the Compatibility Audit.
    pub fn kit_for_audit(&self) -> Option<&str> {
        let kits = &self.keyset.kits;
        let chosen = self.boards.kit.as_ref();
        let chosen = chosen.and_then(|id| kits.iter().find(|kit| kit.id == *id));
        let kit = chosen.or_else(|| kits.get(self.kit)).or(kits.first());
        kit.map(|kit| &*kit.id)
    }

    /// Add caps that the audit names to the kit that is chosen for them, or create a new add-on kit
    /// in one Undo step when `new_kit_target` is selected.
    fn add_advised(&mut self, caps: impl FnOnce(&Survey) -> Option<Vec<MissingCap>>) {
        let audit = self.boards.counting.audit();
        let Some(caps) = audit.and_then(|audit| caps(&audit.survey)) else {
            return;
        };
        if caps.is_empty() {
            return;
        }
        if self.boards.counting.new_kit_target {
            self.add_advised_into_new_kit(&caps);
            return;
        }
        let kit = self.kit_for_audit().map(str::to_owned);
        if let Some(kit) = kit {
            let added = self.add_caps(&kit, &caps);
            if added && !self.boards.counting.scope.is_empty() {
                self.boards.counting.scope.insert(kit);
                if self.boards.counting.scope.len() >= self.keyset.kits.len() {
                    self.boards.counting.scope.clear();
                }
            }
        }
    }

    fn add_advised_into_new_kit(&mut self, caps: &[MissingCap]) {
        if self.keyset.styles.is_empty() {
            self.refused = Some("add a style before adding caps".to_owned());
            return;
        }
        let (new_id, add_empty) = kitting::empty_kit_edit(&self.keyset, "Compatibility");
        let Edit::AddKit { id, mut kit, at } = add_empty else {
            return;
        };
        if let Some(first_kit) = self.keyset.kits.first() {
            kit.legends = first_kit.options.clone();
        }
        let available: Vec<&str> = self.keyset.styles.iter().map(|s| s.name.as_str()).collect();
        let mut keys = Vec::new();
        for cap in caps {
            let style = kitting::default_style_for(&cap.legend, &available);
            for _ in 0..cap.count {
                keys.push(fusio_studio::compiled::key_for(
                    &cap.cap,
                    &cap.legend,
                    &style,
                    &kit.legends,
                    [0.0, 0.0],
                ));
            }
        }
        kitting::pack_entries(&mut keys, 0.0);
        kit.keys = keys;
        if self.edited(false, |_| Edit::AddKit { id, kit, at }) {
            self.boards.kit = Some(new_id.clone());
            self.boards.counting.new_kit_target = false;
            if !self.boards.counting.scope.is_empty() {
                self.boards.counting.scope.insert(new_id);
            }
        }
    }

    fn open_near(&mut self, name: &str) {
        let (slug, suffix) = match name.split_once(" (") {
            Some((slug, rest)) => (slug, Some(rest.trim_end_matches(')'))),
            None => (name, None),
        };
        let Ok(board) = slug.parse::<ExampleBoard>() else {
            return;
        };
        let locale_ref = board
            .is_iso()
            .then(|| self.audit_locale_ref_for(suffix))
            .flatten();
        let draft_keyset = self.project.now().keyset.as_deref();
        let existing = self.keyset.placements.iter().find(|placement| {
            if placement.layout != PlacementLayout::Example(board) {
                return false;
            }
            let own_locale = draft_keyset
                .and_then(|ks| ks.placements.get(&placement.name))
                .and_then(|p| p.locale.as_ref());
            own_locale == locale_ref.as_ref()
        });
        if let Some(known) = existing {
            let name = known.name.clone();
            self.in_boards(boards::Message::Choose(name));
            self.boards.view = boards::View::Placements;
            self.boards.seek();
            return;
        }
        self.add_board_with_locale(board, locale_ref, Vec::new());
    }

    fn audit_locale_ref_for(&self, suffix: Option<&str>) -> Option<LocaleRef> {
        match &self.boards.counting.locale {
            AuditLocale::None => None,
            AuditLocale::Builtin(loc) => Some(LocaleRef::Builtin(*loc)),
            AuditLocale::Custom(path) => Some(LocaleRef::File(path.clone())),
            AuditLocale::Bundle(bundle) => suffix
                .and_then(|title| {
                    bundle
                        .locales()
                        .iter()
                        .copied()
                        .find(|loc| loc.title() == title)
                })
                .map(LocaleRef::Builtin),
        }
    }

    fn export_audit(&mut self, over: Over) {
        let Some(audit) = self.boards.counting.audit().cloned() else {
            return;
        };
        let folder = self.project.folder().to_owned();
        self.later(move |tell_all| {
            tell_all(tell(Message::Exported(write(&audit, &folder, over))));
        });
    }
}

/// Write a report into a folder. One that says the same is no reason to ask.
fn write(audit: &Audit, folder: &Path, over: Over) -> Exported {
    let text = match audit.json() {
        Ok(text) => text,
        Err(error) => return Exported::Failed(error.to_string()),
    };
    let on_disk = std::fs::read(folder.join(REPORT)).ok();
    let is_other = on_disk.is_some_and(|bytes| bytes != text.as_bytes());
    let name = match over {
        Over::Ask if is_other => return Exported::Asks,
        Over::Ask | Over::Write => REPORT.to_owned(),
        Over::Beside => {
            let mut names = (2..).map(|n| format!("coverage-{n}.json"));
            let free = names.find(|name| !folder.join(name).exists());
            free.unwrap_or_default()
        }
    };
    match files::save(&folder.join(&name), text.as_bytes()) {
        Ok(()) => Exported::Written(name),
        Err(error) => Exported::Failed(error.to_string()),
    }
}
