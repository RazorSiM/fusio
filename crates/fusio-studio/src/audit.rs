//! How many of QMK's keyboards the kits fit, for people who watch the number while they work.
//!
//! The numbers are those of `fusio coverage --qmk`. Finding them takes about a second, of which most
//! goes into reading the keyboards. These stay the same as long as the archive and the rows of the
//! caps do, so keep them.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use fusio_core::FusioError;
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::survey::{Family, KeyboardReport, NeededCap, OwnLegend, Survey};
use fusio_core::profile::spec::CapSpec;
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::survey::{Keyboards, Report};
use fusio_core::schema::KeysetFile;

use crate::compiled::MissingCap;

/// The most caps that a keyboard lacks which the kits just miss.
const JUST_MISSED: usize = 3;

/// A survey with what it is of.
#[derive(Debug, Clone)]
pub struct Audit {
    pub survey: Survey,
    archive: Arc<Archive>,
    /// The names of the kits, in their order.
    pub kits: Vec<String>,
    /// How many caps they have.
    pub caps: usize,
}

impl Audit {
    /// Look at all of these keyboards, which are those of the archive for the keyset's rows.
    #[must_use]
    pub fn new(keyset: &Keyset, archive: &Arc<Archive>, keyboards: &Keyboards) -> Self {
        let kits = keyset.kits.iter();
        let name = |kit: &fusio_core::kit::kit::Kit| match &*kit.name {
            "" => kit.id.clone(),
            name => name.to_owned(),
        };
        Self {
            survey: Survey::new(keyset, &keyboards.keyboards, &keyboards.standard),
            archive: Arc::clone(archive),
            caps: kits.clone().map(|kit| kit.keys.len()).sum(),
            kits: kits.map(name).collect(),
        }
    }

    /// The day of the archive.
    #[must_use]
    pub fn date(&self) -> &str {
        self.archive.date()
    }

    /// The report as `fusio coverage --qmk --json` answers it, for a file.
    pub fn json(&self) -> Result<String, FusioError> {
        let report = Report::new(&self.archive, &self.survey);
        // The program sorts what it answers, and a file with the same in it should look the same.
        let report = serde_json::to_value(report).and_then(|report| {
            let mut text = serde_json::to_string_pretty(&report)?;
            text.push('\n');
            Ok(text)
        });
        report.map_err(|error| FusioError::runtime(error.to_string()))
    }

    /// How many keyboards lack one to three caps.
    #[must_use]
    pub fn near(&self) -> usize {
        let misses = self.survey.near_misses.iter();
        misses.map(|miss| miss.keyboards.len()).sum()
    }

    /// Some keyboards that lack the fewest caps, each with how many. They lack different ones: the
    /// first are for those that the most keyboards lack.
    #[must_use]
    pub fn nearest(&self, most: usize) -> Vec<(&KeyboardReport, usize)> {
        let misses = self.survey.near_misses.iter();
        let first = misses.filter_map(|miss| {
            let first = miss.keyboards.first()?;
            let mut all = self.survey.keyboards.iter();
            let report = all.find(|report| report.name == *first)?;
            Some((report, count(&miss.lacks)))
        });
        let mut nearest: Vec<_> = (1..=JUST_MISSED).map(|_| Vec::new()).collect();
        for (report, lacks) in first {
            if let Some(same) = nearest.get_mut(lacks - 1) {
                same.push((report, lacks));
            }
        }
        nearest.into_iter().flatten().take(most).collect()
    }

    /// How many keyboards lack nothing but this cap, once.
    #[must_use]
    pub fn lack_only(&self, cap: &CapSpec, legend: &str) -> usize {
        let mut misses = self.survey.near_misses.iter();
        let only = misses.find(|miss| {
            let [only] = &miss.lacks[..] else {
                return false;
            };
            only.count == 1 && only.cap == *cap && only.legend == legend
        });
        only.map_or(0, |miss| miss.keyboards.len())
    }
}

fn count(caps: &[NeededCap]) -> usize {
    caps.iter().map(|cap| cap.count).sum()
}

impl From<&NeededCap> for MissingCap {
    fn from(needed: &NeededCap) -> Self {
        Self {
            cap: needed.cap,
            legend: needed.legend.clone(),
            count: needed.count,
            seats: Vec::new(),
        }
    }
}

/// One of it is enough: the number of keyboards says nothing about how many each of them has.
impl From<&OwnLegend> for MissingCap {
    fn from(own: &OwnLegend) -> Self {
        Self {
            cap: own.cap,
            legend: own.legend.clone(),
            count: 1,
            seats: Vec::new(),
        }
    }
}

/// What tells whether a survey has to be made again. Colours, and where keys lie, make no difference.
#[must_use]
pub fn mark(keyset: &Keyset, own: &KeysetFile) -> u64 {
    let mut forms: HashMap<usize, u64> = HashMap::new();
    let mut hasher = DefaultHasher::new();
    let legends = (&own.legends, &own.glyphs);
    format!("{:?} {legends:?}", keyset.rows()).hash(&mut hasher);
    for kit in &keyset.kits {
        format!("{} {:?}", kit.id, kit.options).hash(&mut hasher);
        for key in &kit.keys {
            // Keys that print the same share it, and it is long to write.
            let form = forms.entry(Arc::as_ptr(&key.form).addr());
            let form = form.or_insert_with(|| {
                let mut hasher = DefaultHasher::new();
                format!("{:?}", key.form).hash(&mut hasher);
                hasher.finish()
            });
            (key.cap, &key.legend, &*form).hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// A share as people say it, `37.5%`. Only all is 100%, and only none is 0%.
#[must_use]
pub fn share(part: usize, all: usize) -> String {
    let percent = percent(part, all);
    match format!("{percent:.1}").as_str() {
        "0.0" if part > 0 => "under 0.1%".to_owned(),
        "100.0" if part < all => "99.9%".to_owned(),
        "0.0" => "0%".to_owned(),
        "100.0" => "100%".to_owned(),
        percent => format!("{percent}%"),
    }
}

/// The same in whole numbers, for many of them below each other: `37%`.
#[must_use]
pub fn whole_share(part: usize, all: usize) -> String {
    match percent(part, all).round() {
        0.0 if part > 0 => "<1%".to_owned(),
        100.0 if part < all => "99%".to_owned(),
        percent => format!("{percent}%"),
    }
}

/// The same as a number from 0 to 100.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "there are not that many keyboards"
)]
pub fn percent(part: usize, all: usize) -> f64 {
    if all == 0 {
        return 0.0;
    }
    100.0 * part as f64 / all as f64
}

/// `3,014`
#[must_use]
pub fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let first = digits.len() % 3;
    let mut text = digits[..first].to_owned();
    for (n, digit) in digits[first..].chars().enumerate() {
        if n % 3 == 0 && !text.is_empty() {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// What people call keyboards of a kind.
#[must_use]
pub fn family_name(family: Family) -> &'static str {
    match family {
        Family::Sixty => "60%",
        Family::SixtyFive => "65%",
        Family::SeventyFive => "75%",
        Family::Tkl => "TKL (80%)",
        Family::NinetySix => "96%",
        Family::FullSize => "Full size",
        Family::Forty => "40%",
        Family::Ortho => "Ortho",
        Family::Alice => "Alice",
        Family::Split => "Split",
        Family::Other => "Other shapes",
    }
}
