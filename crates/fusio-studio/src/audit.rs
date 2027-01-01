//! How many of QMK's keyboards the kits fit, for people who watch the number while they work.
//!
//! The numbers are those of `fusio coverage --qmk`. Finding them takes about a second, of which most
//! goes into reading the keyboards. These stay the same as long as the archive and the rows of the
//! caps do, so keep them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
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
    /// Whether this audit covers a strict subset of the keyset's kits.
    pub is_subset: bool,
}

/// Drilldown breakdown for a single keyboard family inside an [`Audit`].
#[derive(Debug, Clone)]
pub struct FamilyDrilldown<'a> {
    pub family: Family,
    pub total: usize,
    pub fitting: usize,
    pub as_designed: usize,
    pub could_fit: usize,
    /// Most frequent missing cap across non-fitting boards in this family: `(cap, legend, board_count)`.
    pub top_blocker: Option<(CapSpec, String, usize)>,
    /// Near-miss boards (1..=3 missing caps) in this family, fewest missing first.
    pub near_misses: Vec<(&'a KeyboardReport, usize)>,
    /// Sample passing boards in this family.
    pub passing: Vec<&'a KeyboardReport>,
}

impl Audit {
    /// Look at all of these keyboards, which are those of the archive for the keyset's rows.
    #[must_use]
    pub fn new(keyset: &Keyset, archive: &Arc<Archive>, keyboards: &Keyboards) -> Self {
        Self::new_scoped(keyset, None, archive, keyboards)
    }

    /// Look at all of these keyboards using only the selected kit IDs (or all kits when `kit_ids`
    /// is `None` or empty).
    #[must_use]
    pub fn new_scoped(
        keyset: &Keyset,
        kit_ids: Option<&BTreeSet<String>>,
        archive: &Arc<Archive>,
        keyboards: &Keyboards,
    ) -> Self {
        let filtered;
        let active: &Keyset = match kit_ids {
            Some(ids) if !ids.is_empty() => {
                let mut cloned = keyset.clone();
                cloned.kits.retain(|kit| ids.contains(&kit.id));
                filtered = cloned;
                &filtered
            }
            _ => keyset,
        };
        let name = |kit: &fusio_core::kit::kit::Kit| match &*kit.name {
            "" => kit.id.clone(),
            name => name.to_owned(),
        };
        let is_subset = active.kits.len() < keyset.kits.len();
        Self {
            survey: Survey::new(active, &keyboards.keyboards, &keyboards.standard),
            archive: Arc::clone(archive),
            kits: active.kits.iter().map(name).collect(),
            is_subset,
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
        self.nearest_with_caps(most)
            .into_iter()
            .map(|(report, lacks, _)| (report, lacks))
            .collect()
    }

    /// Like [`Self::nearest`], also returning the exact missing caps for each near-miss keyboard.
    #[must_use]
    pub fn nearest_with_caps(&self, most: usize) -> Vec<(&KeyboardReport, usize, Vec<NeededCap>)> {
        let by_name: HashMap<&str, &KeyboardReport> = self
            .survey
            .keyboards
            .iter()
            .map(|r| (r.name.as_str(), r))
            .collect();
        let mut nearest: Vec<_> = (1..=JUST_MISSED).map(|_| Vec::new()).collect();
        for miss in &self.survey.near_misses {
            let Some(first) = miss.keyboards.first() else {
                continue;
            };
            let Some(&report) = by_name.get(first.as_str()) else {
                continue;
            };
            let lacks = count(&miss.lacks);
            if let Some(same) = lacks.checked_sub(1).and_then(|i| nearest.get_mut(i))
                && same.len() < most
            {
                same.push((report, lacks, miss.lacks.clone()));
            }
        }
        nearest.into_iter().flatten().take(most).collect()
    }

    /// Interactive drilldown for a single keyboard family: top blocker cap, near-miss boards, and
    /// sample passing boards.
    #[must_use]
    pub fn family_drilldown(
        &self,
        family: Family,
        most_near: usize,
        most_passing: usize,
    ) -> FamilyDrilldown<'_> {
        let share = self.survey.families.iter().find(|f| f.family == family);
        let (total, fitting, as_designed, could_fit) = share.map_or((0, 0, 0, 0), |s| {
            (s.keyboards, s.fitting(), s.as_designed, s.could_fit)
        });
        let mut blockers: BTreeMap<(CapSpec, String), usize> = BTreeMap::new();
        let mut near_misses: Vec<(&KeyboardReport, usize)> = Vec::new();
        let mut passing: Vec<&KeyboardReport> = Vec::new();

        for report in self.survey.keyboards.iter().filter(|r| r.family == family) {
            if report.status.fits() {
                if passing.len() < most_passing {
                    passing.push(report);
                }
                continue;
            }
            let lacks_total = count(&report.lacks);
            if lacks_total > 0 && lacks_total <= JUST_MISSED && report.unknown == 0 {
                near_misses.push((report, lacks_total));
            }
            let mut seen_on_board: BTreeSet<(CapSpec, &str)> = BTreeSet::new();
            for cap in &report.lacks {
                if seen_on_board.insert((cap.cap, cap.legend.as_str())) {
                    *blockers.entry((cap.cap, cap.legend.clone())).or_insert(0) += 1;
                }
            }
        }
        near_misses.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.name.cmp(&b.0.name)));
        near_misses.truncate(most_near);
        let top_blocker = blockers
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|((cap, legend), n)| (cap, legend, n));

        FamilyDrilldown {
            family,
            total,
            fitting,
            as_designed,
            could_fit,
            top_blocker,
            near_misses,
            passing,
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use fusio_core::layout::survey::{BoardStatus, FamilyShare, Totals};

    #[test]
    fn family_drilldown_deduplicates_top_blocker_per_board() {
        let cap: CapSpec = "cherry R4 1.25u".parse().unwrap();
        let report = KeyboardReport {
            name: "board/one".to_owned(),
            layout: "LAYOUT".to_owned(),
            family: Family::Sixty,
            status: BoardStatus::Missing,
            lacks: vec![
                NeededCap {
                    cap,
                    legend: "Alt".to_owned(),
                    or: vec!["Win".to_owned()],
                    count: 1,
                },
                NeededCap {
                    cap,
                    legend: "Alt".to_owned(),
                    or: vec!["Ctrl".to_owned()],
                    count: 1,
                },
            ],
            unknown: 0,
            guessed: false,
            wrong_row: Vec::new(),
            could_fit: Vec::new(),
        };
        let survey = Survey {
            totals: Totals {
                keyboards: 1,
                ..Totals::default()
            },
            families: vec![FamilyShare {
                family: Family::Sixty,
                keyboards: 1,
                as_designed: 0,
                could_fit: 0,
                wrong_row: 0,
            }],
            standard: Vec::new(),
            near_misses: Vec::new(),
            advice: Vec::new(),
            own_legends: Vec::new(),
            keyboards: vec![report],
            unchecked: Vec::new(),
        };
        let archive = Arc::new(Archive::from_files("deadbeef", "2026-01-01", []));
        let audit = Audit {
            survey,
            archive,
            kits: vec!["Base".to_owned()],
            is_subset: false,
        };
        let drill = audit.family_drilldown(Family::Sixty, 5, 3);
        assert_eq!(drill.top_blocker, Some((cap, "Alt".to_owned(), 1)));
    }
}
