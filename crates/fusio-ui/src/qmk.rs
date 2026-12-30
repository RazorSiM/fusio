//! QMK's keyboards, for the parts of the studio that need them. They are read once, and fetched only
//! when somebody asks for that.

use std::sync::Arc;

use fusio_core::qmk::archive::{Archive, Cache, Event};
use fusio_studio::catalogue::Catalogue;

use crate::app::Studio;

/// What there is of QMK's repository.
#[derive(Debug, Clone, Default)]
pub enum Qmk {
    /// Nobody has looked yet.
    #[default]
    Unasked,
    /// It has to be fetched, which nobody has asked for.
    Absent,
    /// It is being read, or fetched if this says from where.
    Coming(Option<String>),
    Here(Arc<Archive>),
    Failed(String),
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Read it, if it is on this computer.
    Read,
    /// Fetch what QMK has today.
    Fetch,
    Came(Qmk),
    /// They can be searched.
    Listed(Arc<Catalogue>),
}

impl Qmk {
    pub fn archive(&self) -> Option<&Arc<Archive>> {
        match self {
            Self::Here(archive) => Some(archive),
            _ => None,
        }
    }
}

impl Studio {
    /// Have QMK's keyboards listed, for whoever shows them, if they are on this computer. It happens
    /// once for all, beside the window. `studio.qmk` says how far that is, and `studio.catalogue` has
    /// them.
    pub fn list_qmk(&mut self) {
        if matches!(self.qmk, Qmk::Unasked) {
            self.in_qmk(Message::Read);
        }
        let Some(archive) = self.qmk.archive() else {
            return;
        };
        let last = self.listing.as_ref();
        if last.is_some_and(|last| Arc::ptr_eq(last, archive)) {
            return;
        }
        let archive = Arc::clone(archive);
        self.listing = Some(Arc::clone(&archive));
        self.later(move |tell| {
            let catalogue = Arc::new(Catalogue::new(archive));
            tell(crate::app::Message::InQmk(Message::Listed(catalogue)));
        });
    }

    pub fn in_qmk(&mut self, message: Message) {
        let is_coming = matches!(self.qmk, Qmk::Coming(_));
        match message {
            Message::Read if matches!(self.qmk, Qmk::Unasked | Qmk::Failed(_)) => {
                self.qmk = Qmk::Coming(None);
                self.later(|tell| tell(crate::app::Message::InQmk(Message::Came(read()))));
            }
            Message::Fetch if !is_coming => {
                self.qmk = Qmk::Coming(None);
                self.later(|tell| {
                    let fetched = Cache::of_this_system().and_then(|cache| {
                        cache.open(true, &mut |event| {
                            let Event::Fetching { address, megabytes } = event;
                            let news = Some(format!("{megabytes} MB from {address}"));
                            let news = Message::Came(Qmk::Coming(news));
                            tell(crate::app::Message::InQmk(news));
                        })
                    });
                    tell(crate::app::Message::InQmk(Message::Came(came(fetched))));
                });
            }
            Message::Came(qmk) => {
                self.qmk = qmk;
                // Otherwise they are listed when somebody wants to see them.
                if self.import.is_open {
                    self.list_qmk();
                }
            }
            Message::Listed(catalogue) => {
                let last = self.listing.as_ref();
                // Newer ones may have come meanwhile.
                if last.is_some_and(|last| Arc::ptr_eq(last, catalogue.archive())) {
                    let is_first = self.catalogue.replace(catalogue).is_none();
                    self.import_listed(is_first);
                }
            }
            Message::Read | Message::Fetch => {}
        }
    }
}

fn read() -> Qmk {
    match Cache::of_this_system() {
        Ok(cache) if cache.file().is_file() => came(cache.open(false, &mut |_| {})),
        Ok(_) => Qmk::Absent,
        Err(error) => Qmk::Failed(error.to_string()),
    }
}

fn came(archive: Result<Archive, fusio_core::FusioError>) -> Qmk {
    match archive {
        Ok(archive) => Qmk::Here(Arc::new(archive)),
        Err(error) => Qmk::Failed(error.to_string()),
    }
}
