//! How many of the built-in curated keyboards a keyset's kits fit, computed synchronously offline.

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::survey::Survey;

/// How many of the built-in curated keyboards the kits fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    pub fitting: usize,
    /// Total number of built-in curated keyboards checked.
    pub keyboards: usize,
}

impl Reach {
    /// So many of a hundred, rounded.
    #[must_use]
    pub fn percent(&self) -> usize {
        (self.fitting * 100 + self.keyboards / 2)
            .checked_div(self.keyboards)
            .unwrap_or_default()
    }
}

/// Compute how many built-in curated keyboards `keyset`'s kits fit.
#[must_use]
pub fn reach(keyset: &Keyset) -> Reach {
    let survey = Survey::curated(keyset, None, &[]);
    Reach {
        fitting: survey.totals.fitting(),
        keyboards: survey.totals.keyboards,
    }
}
