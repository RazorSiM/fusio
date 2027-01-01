//! What the kits cover of QMK's keyboards, counted beside the window and again after every change of
//! the kits.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use fusio_core::files;
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::survey::{Family, Survey};
use fusio_core::profile::bottom_row::Rows;
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::survey::Keyboards;
use fusio_studio::audit::Audit;
use fusio_studio::compiled::{MissingCap, key_for};
use fusio_studio::edit::Edit;
use fusio_studio::keyboards::origin;
use fusio_studio::kitting;

use crate::app::Studio;
use crate::boards;

/// How long nothing has to change before it is counted again.
const PAUSE: Duration = Duration::from_millis(400);

/// Where a report goes, in the project's folder.
const REPORT: &str = "coverage.json";

/// What a count is of: the mark of the kits, the scoped kit IDs (empty = all kits), the keyset,
/// and the archive. As long as that is held, no other one can be at the same place in memory.
#[derive(Debug, Clone)]
pub struct State {
    mark: u64,
    scope: BTreeSet<String>,
    keyset: Arc<Keyset>,
    archive: Arc<Archive>,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        self.mark == other.mark
            && self.scope == other.scope
            && Arc::ptr_eq(&self.archive, &other.archive)
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Count, if nothing else is to be counted by now.
    Count(State),
    /// With the keyboards as they are for these rows, for the next time.
    Counted(State, Arc<Audit>, Rows, Arc<Keyboards>),
    /// The kit that caps go to.
    Into(String),
    /// Send advised caps into a brand-new add-on kit created in one Undo step.
    TargetNewKit,
    /// Toggle a kit in the QMK Audit scope filter (empty scope = all kits).
    ToggleKit(String),
    /// Restrict the audit scope to the primary (first) kit only.
    ScopeBaseOnly,
    /// Reset the audit scope to include all kits.
    ScopeAll,
    /// Expand or collapse the interactive family drilldown drawer.
    SelectFamily(Option<Family>),
    /// Add the caps of a step to it.
    Add(usize),
    /// Add the cap at this place of the list for more keys as designed.
    AddOwn(usize),
    /// See all steps, or only the first ones.
    ShowAll(bool),
    /// See one of QMK's keyboards among those of the keyset, by the name of its layout.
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
        matches!(self, Self::Count(_) | Self::Counted(..) | Self::Exported(_))
    }
}

/// Cached near-miss entry precomputed when an audit completes.
#[derive(Debug, Clone)]
pub struct CachedNearMiss {
    pub name: String,
    pub layout: String,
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
    pub passing: Vec<(String, String)>,
}

/// What is known, and what is being found out.
#[derive(Debug, Default)]
pub struct Counting {
    /// The last count. It shows until there is a new one.
    audit: Option<(State, Arc<Audit>)>,
    /// Precomputed near-miss pills (for `views/audit.rs`).
    pub nearest: Vec<CachedNearMiss>,
    /// Precomputed per-family drilldowns (for `views/audit.rs`).
    pub family_drills: std::collections::BTreeMap<Family, CachedFamilyDrilldown>,
    /// What was asked for last.
    asked: Option<State>,
    is_running: bool,
    /// The keyboards of an archive for some rows. They take the longest.
    keyboards: Option<(Arc<Archive>, Rows, Arc<Keyboards>)>,
    pub exported: Option<Exported>,
    /// Whether all steps show, and not only the first ones.
    pub shows_all: bool,
    /// Selected kit IDs to audit; empty means all kits in the keyset.
    pub scope: BTreeSet<String>,
    /// Family currently expanded in the interactive drilldown drawer.
    pub selected_family: Option<Family>,
    /// When true, `Caps go to` creates a new compatibility add-on kit on the next add.
    pub new_kit_target: bool,
}

impl Counting {
    pub fn audit(&self) -> Option<&Arc<Audit>> {
        self.audit.as_ref().map(|(_, audit)| audit)
    }

    /// Whether the kits have changed since the last count.
    pub fn is_old(&self) -> bool {
        self.audit.as_ref().map(|(state, _)| state) != self.asked.as_ref()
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
            Message::Count(state) if self.boards.counting.asked.as_ref() == Some(&state) => {
                self.count();
            }
            Message::Count(_) => {}
            Message::Counted(state, audit, rows, keyboards) => {
                let counting = &mut self.boards.counting;
                counting.is_running = false;
                counting.keyboards = Some((Arc::clone(&state.archive), rows, keyboards));
                let is_new = counting.audit.as_ref().is_none_or(|(old, _)| *old != state);
                if is_new && !matches!(counting.exported, Some(Exported::Asks)) {
                    // The report says what was so before.
                    counting.exported = None;
                }
                let is_last = counting.asked.as_ref() == Some(&state);
                counting.nearest = audit
                    .nearest_with_caps(8)
                    .into_iter()
                    .map(|(report, lacks, caps)| CachedNearMiss {
                        name: report.name.clone(),
                        layout: report.layout.clone(),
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
                                        layout: r.layout.clone(),
                                        lacks,
                                        caps: r.lacks.clone(),
                                    })
                                    .collect(),
                                passing: d
                                    .passing
                                    .into_iter()
                                    .map(|r| (r.name.clone(), r.layout.clone()))
                                    .collect(),
                            },
                        )
                    })
                    .collect();
                counting.audit = Some((state, audit));
                if !is_last {
                    self.count();
                }
            }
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
            Message::Open(layout) => self.open_near(&layout),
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
            // Turning off one kit from "All" selects all remaining kits (keep at least 1 active).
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

    /// Ask for a count if what it would be of has changed. While something is dragged it waits.
    pub fn count_again(&mut self) {
        if self.project.history().is_live() {
            return;
        }
        let Some((archive, mark)) = self.to_count() else {
            return;
        };
        let archive = Arc::clone(archive);
        // Keep the scope clean if kits were deleted or renamed.
        let valid_ids: BTreeSet<&str> = self.keyset.kits.iter().map(|k| k.id.as_str()).collect();
        let counting = &mut self.boards.counting;
        counting.scope.retain(|id| valid_ids.contains(id.as_str()));
        if counting.scope.len() >= valid_ids.len() {
            counting.scope.clear();
        }
        let state = State {
            mark,
            scope: counting.scope.clone(),
            keyset: Arc::clone(&self.keyset),
            archive,
        };
        if counting.asked.as_ref() == Some(&state) {
            return;
        }
        // The first one has nothing to wait for.
        let is_first = counting.asked.replace(state.clone()).is_none();
        self.later(move |tell_all| {
            if !is_first {
                thread::sleep(PAUSE);
            }
            tell_all(tell(Message::Count(state)));
        });
    }

    /// Count what was asked for last, unless that is done. The project may be another thing by now:
    /// nobody asks for a count of it before this part of the studio shows again.
    fn count(&mut self) {
        let counting = &mut self.boards.counting;
        if counting.is_running || !counting.is_old() {
            return;
        }
        let Some(state) = counting.asked.clone() else {
            return;
        };
        counting.is_running = true;
        let rows = state.keyset.rows();
        let known = counting.keyboards.take();
        let known = known.filter(|(of, own, _)| Arc::ptr_eq(of, &state.archive) && *own == rows);
        let known = known.map(|(_, _, keyboards)| keyboards);
        self.later(move |tell_all| {
            let State {
                keyset,
                archive,
                scope,
                ..
            } = &state;
            let keyboards = known.unwrap_or_else(|| Arc::new(Keyboards::new(archive, rows)));
            let scope_ref = (!scope.is_empty()).then_some(scope);
            let audit = Arc::new(Audit::new_scoped(keyset, scope_ref, archive, &keyboards));
            tell_all(tell(Message::Counted(state, audit, rows, keyboards)));
        });
    }

    /// The kit that caps go to for QMK's keyboards.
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
        // A second click would add the same again.
        if self.boards.counting.is_old() {
            return;
        }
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
            // If auditing a subset of kits and caps were added to a kit outside the scope,
            // include that kit in the scope so the recount reflects the added caps immediately.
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
                keys.push(key_for(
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

    fn open_near(&mut self, layout: &str) {
        let mut boards = self.compiled.boards.iter();
        let known = boards.find(|board| board.layout.as_deref() == Some(layout));
        if let Some(known) = known {
            let name = known.name.clone();
            self.in_boards(boards::Message::Choose(name));
            self.boards.view = boards::View::Placements;
            self.boards.seek();
            return;
        }
        let (board, layout) = origin(layout);
        let take = boards::Message::Take(board.to_owned(), layout.map(str::to_owned));
        self.in_boards(take);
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
