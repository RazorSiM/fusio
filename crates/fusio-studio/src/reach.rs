//! How many of the keyboards that people have designed a keyset's kits fit.
//!
//! These are QMK's keyboards, if they are on this computer. Trying all of them takes a part of a second,
//! so it has threads of its own: whoever draws pictures meanwhile does not wait for it.

use std::sync::{Arc, OnceLock};

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::survey::Survey;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::qmk::archive::{Archive, Cache};
use fusio_core::qmk::survey::Keyboards;
use rayon::{ThreadPool, ThreadPoolBuilder};

/// QMK's keyboards, laid out for caps with certain rows.
#[derive(Debug, Clone)]
pub struct Designs {
    archive: Arc<Archive>,
    rows: Rows,
    keyboards: Arc<Keyboards>,
}

/// Half as many threads as this computer runs at once. They stay: each new one would take memory of its
/// own that the system does not get back.
fn threads() -> Option<&'static ThreadPool> {
    static THREADS: OnceLock<Option<ThreadPool>> = OnceLock::new();
    let threads = THREADS.get_or_init(|| {
        let all = std::thread::available_parallelism().map_or(2, usize::from);
        let threads = ThreadPoolBuilder::new().num_threads(all.div_ceil(2));
        threads.build().ok()
    });
    threads.as_ref()
}

/// How many of them the kits fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    pub fitting: usize,
    /// How many there are that could be tried.
    pub keyboards: usize,
    /// The day of what QMK had.
    pub date: String,
}

impl Reach {
    /// So many of a hundred.
    #[must_use]
    pub fn percent(&self) -> usize {
        (self.fitting * 100 + self.keyboards / 2)
            .checked_div(self.keyboards)
            .unwrap_or_default()
    }
}

impl Designs {
    /// Those that are on this computer, for these rows. `None` if they have never been fetched, or cannot
    /// be read.
    #[must_use]
    pub fn on_this_computer(rows: Rows) -> Option<Self> {
        let cache = Cache::of_this_system().ok()?;
        if !cache.file().is_file() {
            return None;
        }
        let archive = cache.open(false, &mut |_| {}).ok()?;
        Self::new(Arc::new(archive), rows)
    }

    /// Those of an archive. `None` if there can be no threads for it.
    #[must_use]
    pub fn new(archive: Arc<Archive>, rows: Rows) -> Option<Self> {
        let keyboards = threads()?.install(|| Keyboards::new(&archive, rows));
        Some(Self {
            archive,
            rows,
            keyboards: Arc::new(keyboards),
        })
    }

    /// The same for caps with other rows.
    #[must_use]
    pub fn with_rows(self, rows: Rows) -> Option<Self> {
        if self.rows == rows {
            return Some(self);
        }
        // Two of them at once would take twice the memory.
        drop(self.keyboards);
        Self::new(self.archive, rows)
    }

    /// How many of them the kits of a keyset fit, whatever the legends.
    #[must_use]
    pub fn reach(&self, keyset: &Keyset) -> Reach {
        let Keyboards {
            keyboards,
            standard,
        } = &*self.keyboards;
        let survey = || Survey::new(keyset, keyboards, standard);
        let survey = threads().map_or_else(survey, |threads| threads.install(survey));
        Reach {
            fitting: survey.totals.fitting(),
            keyboards: survey.totals.keyboards,
            date: self.archive.date().to_owned(),
        }
    }
}
