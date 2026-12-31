//! What the kits cover of QMK's keyboards, counted beside the window and again after every change of
//! the kits.

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use fusio_core::files;
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::survey::Survey;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::survey::Keyboards;
use fusio_studio::audit::Audit;
use fusio_studio::compiled::MissingCap;
use fusio_studio::keyboards::origin;

use crate::app::Studio;
use crate::boards;

/// How long nothing has to change before it is counted again.
const PAUSE: Duration = Duration::from_millis(400);

/// Where a report goes, in the project's folder.
const REPORT: &str = "coverage.json";

/// What a count is of: the mark of the kits, the keyset that has them, and the archive. As long as that
/// is held, no other one can be at the same place in memory.
#[derive(Debug, Clone)]
pub struct State {
    mark: u64,
    keyset: Arc<Keyset>,
    archive: Arc<Archive>,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        self.mark == other.mark && Arc::ptr_eq(&self.archive, &other.archive)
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

/// What is known, and what is being found out.
#[derive(Debug, Default)]
pub struct Counting {
    /// The last count. It shows until there is a new one.
    audit: Option<(State, Arc<Audit>)>,
    /// What was asked for last.
    asked: Option<State>,
    is_running: bool,
    /// The keyboards of an archive for some rows. They take the longest.
    keyboards: Option<(Arc<Archive>, Rows, Arc<Keyboards>)>,
    pub exported: Option<Exported>,
    /// Whether all steps show, and not only the first ones.
    pub shows_all: bool,
}

impl Counting {
    pub fn audit(&self) -> Option<&Arc<Audit>> {
        self.audit.as_ref().map(|(_, audit)| audit)
    }

    /// Whether the kits have changed since the last count.
    pub fn is_old(&self) -> bool {
        self.audit.as_ref().map(|(state, _)| state) != self.asked.as_ref()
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
                counting.audit = Some((state, audit));
                if !is_last {
                    self.count();
                }
            }
            Message::Into(kit) => self.boards.kit = Some(kit),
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

    /// Ask for a count if what it would be of has changed. While something is dragged it waits.
    pub fn count_again(&mut self) {
        if self.project.history().is_live() {
            return;
        }
        let Some((archive, mark)) = self.to_count() else {
            return;
        };
        let state = State {
            mark,
            keyset: Arc::clone(&self.keyset),
            archive: Arc::clone(archive),
        };
        let counting = &mut self.boards.counting;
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
                keyset, archive, ..
            } = &state;
            let keyboards = known.unwrap_or_else(|| Arc::new(Keyboards::new(archive, rows)));
            let audit = Arc::new(Audit::new(keyset, archive, &keyboards));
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

    /// Add caps that the audit names to the kit that is chosen for them.
    fn add_advised(&mut self, caps: impl FnOnce(&Survey) -> Option<Vec<MissingCap>>) {
        // A second click would add the same again.
        if self.boards.counting.is_old() {
            return;
        }
        let audit = self.boards.counting.audit();
        let caps = audit.and_then(|audit| caps(&audit.survey));
        let kit = self.kit_for_audit().map(str::to_owned);
        if let Some((caps, kit)) = caps.zip(kit) {
            self.add_caps(&kit, &caps);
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
