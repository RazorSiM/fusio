//! QMK's keyboards, for the parts of the studio that need them. They are read once, and fetched only
//! when somebody asks for that.

use std::sync::Arc;

use fusio_core::qmk::archive::{Archive, Cache, Event};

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
    /// Whoever needs QMK's keyboards sends [`Message::Read`] when it opens, and looks at
    /// `studio.qmk`. The part that shows is told by [`Studio::qmk_came`].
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
                if self.qmk.archive().is_some() {
                    self.qmk_came();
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
