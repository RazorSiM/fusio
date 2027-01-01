//! What a project's files come to: its caps, its keyboards, and all that is wrong.

use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::kit::kit::{Key, usual_homing, usual_shape};
use fusio_core::layout::coverage::{Coverage, SeatStatus, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{KeyEntry, KeyHoming, LegendOptions};
use fusio_core::{Diagnostic, FusioError, manifest};

use crate::draft::ProjectDraft;
use crate::seats::fit;

/// A draft, loaded.
#[derive(Debug, Clone, Default)]
pub struct Compiled {
    /// Without what has problems. `None` if there is nothing to show.
    pub keyset: Option<Arc<Keyset>>,
    /// What `fusio validate` says is wrong, in its order.
    pub errors: Vec<Diagnostic>,
    /// What is right, and still worth a look.
    pub advisories: Vec<Advisory>,
    /// The keyset's keyboards, in its order.
    pub boards: Vec<Board>,
    pub looks: Looks,
    /// The files that it is made from.
    of: Option<ProjectDraft>,
    /// What is wrong with the keyboards. `None`: something else is wrong, so nobody has looked.
    unfit: Option<Vec<Diagnostic>>,
}

/// What tells whether pictures of a keyset have to be drawn again. Moving a key changes none of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looks {
    /// Of every key, kit by kit: equal ones look the same.
    pub keys: Vec<Vec<u64>>,
    /// Of all keyboards together.
    pub boards: u64,
}

impl Looks {
    /// Fonts, icons and novelties are files that nothing here says anything about: whoever reads them
    /// again has to draw everything again.
    #[must_use]
    pub fn of(keyset: &Keyset) -> Self {
        let mut forms: HashMap<usize, u64> = HashMap::new();
        let mut look = |key: &Key| {
            // Keys that print the same share it, and it is long to write.
            let form = Arc::as_ptr(&key.form).addr();
            let form = *forms
                .entry(form)
                .or_insert_with(|| hash(format!("{:?}", key.form)));
            let inks = key.inks();
            let inks = [&inks.legend, &inks.sub, &inks.sub2].map(|ink| ink.colour.hex);
            let cap = (key.cap, key.style.cap.hex, key.style.cap.finish);
            hash(format!("{cap:?} {} {inks:?} {form}", key.rotation_deg))
        };
        let kits = keyset.kits.iter();
        let keys: Vec<Vec<u64>> = kits
            .map(|kit| kit.keys.iter().map(&mut look).collect())
            .collect();
        let legends: Vec<&str> = keyset.keys().map(|(_, key)| &*key.legend).collect();
        let placed = (
            &keyset.placements,
            &keyset.backdrop,
            keyset.margin,
            keyset.bottom_row,
        );
        Self {
            boards: hash(format!("{placed:?} {keys:?} {legends:?}")),
            keys,
        }
    }

    /// What the picture of one of its keyboards looks like: equal ones are the same picture. These
    /// have to be the looks of this keyset.
    #[must_use]
    pub fn of_board(&self, keyset: &Keyset, placement: &Placement) -> u64 {
        let swaps = placement.swap.iter().map(|(_, kit)| *kit);
        let kits: BTreeSet<usize> = placement.kits.iter().copied().chain(swaps).collect();
        let kits = kits.into_iter().filter_map(|kit| {
            let legends = keyset.kits.get(kit)?.keys.iter().map(|key| &*key.legend);
            Some((
                &keyset.kits[kit].options,
                self.keys.get(kit)?,
                legends.collect::<Vec<_>>(),
            ))
        });
        let kits: Vec<_> = kits.collect();
        let round = (&keyset.backdrop, keyset.margin, keyset.bottom_row);
        hash(format!("{placement:?} {round:?} {kits:?}"))
    }
}

fn hash(text: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// A keyboard that wears the caps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// The name of its placement.
    pub name: String,
    /// The name of its layout. `None` if that has problems.
    pub layout: Option<String>,
    /// How its seats fare in pictures. One without a cap is a problem.
    pub totals: Totals,
    /// How the kits fit it, as `fusio coverage` says.
    pub fit: Totals,
    pub missing: Vec<MissingCap>,
}

/// A cap that a keyboard needs and no kit has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingCap {
    pub cap: CapSpec,
    pub legend: String,
    /// How many of it.
    pub count: usize,
    /// The seats that want it.
    pub seats: Vec<String>,
}

/// A cap on a seat that is sculpted for another row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advisory {
    /// The name of the placement.
    pub board: String,
    pub seat: String,
    pub needs: CapSpec,
    pub has: CapSpec,
    pub legend: String,
}

impl Advisory {
    /// Its code in reports.
    pub const CODE: &'static str = "wrong-row";
}

/// Load a draft. `broken` is what is wrong with files that the draft has an older version of.
pub fn compile(
    folder: &Path,
    draft: &ProjectDraft,
    broken: impl IntoIterator<Item = Diagnostic>,
) -> Result<Compiled, FusioError> {
    compile_after(folder, draft, broken, &Compiled::default())
}

/// The same for a draft that was a little different `before`, and with the same fonts and icons. Most
/// of the time goes into putting caps on the keyboards: if they wear the same ones, that is left out.
pub fn compile_after(
    folder: &Path,
    draft: &ProjectDraft,
    broken: impl IntoIterator<Item = Diagnostic>,
    before: &Compiled,
) -> Result<Compiled, FusioError> {
    let loaded = Keyset::load_draft(folder, &draft.memory()?);
    let mut errors: Vec<Diagnostic> = broken.into_iter().collect();
    // A broken file without an older version is read from disk, and tells its problems itself.
    let more = loaded.diagnostics.into_iter();
    let more: Vec<_> = more.filter(|problem| !errors.contains(problem)).collect();
    errors.extend(more);
    let mut compiled = Compiled {
        errors,
        of: Some(draft.clone()),
        ..Compiled::default()
    };
    let Some(keyset) = loaded.keyset else {
        return Ok(compiled);
    };
    let before = Some(before).filter(|before| {
        let of = before.of.as_ref().filter(|_| before.keyset.is_some());
        of.is_some_and(|of| of.wears_the_same(draft))
    });
    if compiled.errors.is_empty() {
        let unfit = before.and_then(|before| before.unfit.clone());
        let unfit = unfit.unwrap_or_else(|| {
            let checked = manifest::check_keyboards(&keyset);
            checked.map_or_else(|problems| problems.diagnostics, |()| Vec::new())
        });
        compiled.errors.clone_from(&unfit);
        compiled.unfit = Some(unfit);
    }
    if let Some(before) = before {
        compiled.boards.clone_from(&before.boards);
        compiled.advisories.clone_from(&before.advisories);
    } else {
        compiled.look_at_boards(&keyset);
    }
    compiled.looks = Looks::of(&keyset);
    compiled.keyset = Some(Arc::new(keyset));
    Ok(compiled)
}

/// The code of a seat that has no cap.
const MISSING: &str = "missing-cap";

impl Compiled {
    /// What is wrong with the files. Seats without a cap are not among it: these are told by the cap,
    /// see [`Board::missing`], because that is what can be added.
    pub fn mistakes(&self) -> impl Iterator<Item = &Diagnostic> {
        self.errors.iter().filter(|error| error.code != MISSING)
    }

    /// How many different caps the keyboards lack, each counted for every keyboard.
    #[must_use]
    pub fn missing(&self) -> usize {
        self.boards.iter().map(|board| board.missing.len()).sum()
    }

    fn look_at_boards(&mut self, keyset: &Keyset) {
        for placement in &keyset.placements {
            let mut board = Board {
                name: placement.name.clone(),
                layout: None,
                totals: Totals::default(),
                fit: Totals::default(),
                missing: Vec::new(),
            };
            if let Ok(layout) = Layout::for_placement(placement, keyset.rows()) {
                let placed = place(keyset, &layout, Some(placement));
                board.fit = fit(keyset, &placed).totals;
                let coverage = Coverage::new(&placed);
                board.totals = coverage.totals;
                board.missing = coverage.missing.into_iter().map(Into::into).collect();
                let seats = coverage.seats.into_iter();
                let wrong = seats.filter(|seat| seat.status == SeatStatus::WrongRow);
                self.advisories.extend(wrong.filter_map(|seat| {
                    let has = seat.has?;
                    Some(Advisory {
                        board: placement.name.clone(),
                        seat: seat.seat,
                        needs: seat.needs,
                        has: has.cap,
                        legend: has.legend,
                    })
                }));
                board.layout = Some(layout.name);
            }
            self.boards.push(board);
        }
    }
}

impl From<fusio_core::layout::coverage::Lacking> for MissingCap {
    fn from(lacking: fusio_core::layout::coverage::Lacking) -> Self {
        Self {
            cap: lacking.cap,
            legend: lacking.legend,
            count: lacking.count,
            seats: lacking.seats,
        }
    }
}

/// A key with this cap, in a kit that prints like this. It says no more than it has to.
#[must_use]
pub fn key_for(
    cap: &CapSpec,
    legend: &str,
    style: &str,
    options: &LegendOptions,
    at: [f64; 2],
) -> KeyEntry {
    let shape = cap.shape();
    let usual = usual_homing(cap.profile(), legend, shape, options);
    KeyEntry {
        w: cap.width(),
        h: cap.height(),
        shape: (shape != usual_shape(legend)).then_some(shape),
        homing: (cap.homing() != usual).then(|| KeyHoming::from(cap.homing())),
        window: cap.window(),
        ..KeyEntry::new(at[0], at[1], cap.row(), style, legend)
    }
}
