//! What this part shows, found out and drawn beside the window's own work: one of a kind at a time,
//! and what has changed meanwhile after it, once.

use std::sync::Arc;

use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::kit::Key;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{Art, Inks, LegendEntry, NameMap};
use fusio_core::surface::atlas::PX_PER_MM;
use fusio_core::surface::novelties::{Novelty, printed_edge};
use fusio_core::surface::{Edge, InkChannel};
use fusio_core::{Diagnostic, FusioError};
use fusio_studio::artwork::Artwork;
use fusio_studio::draft::ProjectDraft;
use fusio_studio::edit::KeyRef;
use fusio_studio::specimen::{self, Atlas, Missing, Specimen};
use iced::Size;
use iced::widget::image::Handle;
use kurbo::BezPath;

use super::{Chosen, Screen, Side, Slot};
use crate::app::Studio;
use crate::jobs::Picture;

/// The size of the part of the atlas that shows, in its pixels.
const CUTOUT: [u32; 2] = [560, 288];

/// Something that is made from the project, and again when that changes.
#[derive(Debug)]
pub struct Made<T> {
    pub what: Option<Arc<T>>,
    /// Why there is none.
    pub problem: Option<String>,
    /// What it was made of.
    of: Option<Of>,
    /// Whether somebody makes it now.
    is_coming: bool,
    /// How large it may be.
    size: Size,
}

impl<T> Default for Made<T> {
    fn default() -> Self {
        Self {
            what: None,
            problem: None,
            of: None,
            is_coming: false,
            size: Size::ZERO,
        }
    }
}

/// What tells whether something has to be made again.
#[derive(Debug, Clone, PartialEq)]
pub struct Of {
    /// Counts the changes of the project.
    version: u64,
    kit: usize,
    size: Size,
    scale: f32,
    cap: Option<Cap>,
}

/// The caps that can show alone.
#[derive(Debug, Clone, PartialEq)]
pub enum Cap {
    /// One that prints a legend of the keyset's own.
    Legend(String),
    /// A key with its novelty, or a cap with one that no key wears.
    Novelty(String, Option<KeyRef>),
    Icon(String),
}

/// Everything that this part shows.
#[derive(Debug, Default)]
pub struct Drawn {
    /// The project that it is made of, and how often that has changed.
    seen: Option<(Arc<Keyset>, u64)>,
    version: u64,
    pub artwork: Made<Artwork>,
    pub scripts: Made<Sheet>,
    pub forms: Made<Sheet>,
    pub cap: Made<Shown>,
    pub atlas: Made<AtlasPart>,
}

/// Several caps beside each other.
#[derive(Debug)]
pub struct Sheet {
    pub picture: Picture,
    pub missing: Vec<Missing>,
}

/// One cap.
#[derive(Debug)]
pub struct Shown {
    pub picture: Picture,
    pub of: Cap,
    pub cap: CapSpec,
    /// The key that it is. `None`: no key is like this.
    pub key: Option<KeyRef>,
    /// The edge of its printed top, from the middle of the cap in millimetres (y to the front).
    pub edge: BezPath,
    pub inks: Inks,
    pub novelty: Option<Arc<Novelty>>,
    /// The ink that is off the printed top.
    pub past: Vec<(InkChannel, Vec<(Edge, f64)>)>,
}

/// The legend atlas, and the part of it that a novelty is in.
#[derive(Debug)]
pub struct AtlasPart {
    pub legends: usize,
    pub size_px: [u32; 2],
    pub part: Option<Handle>,
}

/// Something to find out or to draw.
#[derive(Debug, Clone)]
pub struct Job {
    of: Of,
    keyset: Arc<Keyset>,
    draft: ProjectDraft,
    what: What,
}

#[derive(Debug, Clone)]
enum What {
    Artwork(Vec<Diagnostic>),
    Scripts,
    Forms,
    Cap(Cap),
    Atlas(Option<KeyRef>),
}

#[derive(Debug, Clone)]
pub struct Done(Of, Outcome);

#[derive(Debug, Clone)]
enum Outcome {
    Artwork(Arc<Artwork>),
    Sheet(Slot, Result<Arc<Sheet>, String>),
    Cap(Result<Arc<Shown>, String>),
    Atlas(Result<Arc<AtlasPart>, String>),
}

impl<T> Made<T> {
    /// Whether it has to be made of this. Then somebody does so from now on.
    fn wants(&mut self, of: &Of) -> bool {
        let wants = !self.is_coming && self.of.as_ref() != Some(of);
        self.is_coming |= wants;
        wants
    }

    fn made(&mut self, of: Of, what: Result<Arc<T>, String>) {
        self.is_coming = false;
        self.of = Some(of);
        match what {
            Ok(what) => (self.what, self.problem) = (Some(what), None),
            // What was there before is of something else.
            Err(problem) => (self.what, self.problem) = (None, Some(problem)),
        }
    }
}

impl Drawn {
    pub fn sized(&mut self, slot: Slot, size: Size) {
        match slot {
            Slot::Scripts => self.scripts.size = size,
            Slot::Forms => self.forms.size = size,
            Slot::Cap => self.cap.size = size,
        }
    }

    /// Count whatever has changed since the last time.
    fn follow(&mut self, keyset: &Arc<Keyset>, assets: u64) {
        let is_same = |(own, of): &(Arc<Keyset>, u64)| Arc::ptr_eq(own, keyset) && *of == assets;
        if !self.seen.as_ref().is_some_and(is_same) {
            self.version += 1;
            self.seen = Some((Arc::clone(keyset), assets));
        }
    }
}

impl Studio {
    /// Something that this part shows and that is not as it should be, if nobody makes it yet.
    pub fn next_in_legends(&mut self) -> Option<Job> {
        let is_typography = self.legends.screen == Screen::Typography;
        let cap = self.shown_cap();
        let wearer = match &cap {
            Some(Cap::Novelty(_, key)) => key.clone(),
            _ => None,
        };
        // What takes longest says least while something is dragged: the atlas, and the list of all
        // artwork, for which every file of it is read.
        let is_live = self.project.history().is_live();
        let drawn = &mut self.legends.drawn;
        drawn.follow(&self.keyset, self.assets);
        let of = |size: Size, cap: Option<Cap>| Of {
            version: drawn.version,
            kit: self.kit,
            size,
            scale: self.scale,
            cap,
        };
        let plain = Of {
            kit: 0,
            ..of(Size::ZERO, None)
        };
        let of_scripts = of(drawn.scripts.size, None);
        let of_forms = of(drawn.forms.size, None);
        let of_cap = of(drawn.cap.size, cap.clone());
        let of_atlas = Of {
            cap: cap.clone().filter(|_| wearer.is_some()),
            ..plain.clone()
        };
        let fits = |of: &Of| of.size.width > 1.0 && of.size.height > 1.0;
        let waits = is_live && drawn.artwork.what.is_some();
        let (of, what) = if !waits && drawn.artwork.wants(&plain) {
            (plain, What::Artwork(self.compiled.errors.clone()))
        } else if let Some(cap) = cap.filter(|_| fits(&of_cap) && drawn.cap.wants(&of_cap)) {
            (of_cap, What::Cap(cap))
        } else if is_typography && fits(&of_scripts) && drawn.scripts.wants(&of_scripts) {
            (of_scripts, What::Scripts)
        } else if is_typography && fits(&of_forms) && drawn.forms.wants(&of_forms) {
            (of_forms, What::Forms)
        } else if !is_live && drawn.atlas.wants(&of_atlas) {
            (of_atlas, What::Atlas(wearer))
        } else {
            return None;
        };
        Some(Job {
            of,
            what,
            keyset: Arc::clone(&self.keyset),
            draft: self.project.now().clone(),
        })
    }

    /// The cap that shows alone.
    fn shown_cap(&self) -> Option<Cap> {
        match self.legends.screen {
            Screen::Custom => self.own_legend().map(|(id, _)| Cap::Legend(id.to_owned())),
            Screen::Typography => {
                let legend = self
                    .own_legend()
                    .filter(|_| self.legends.side == Side::Custom);
                legend.map(|(id, _)| Cap::Legend(id.to_owned()))
            }
            Screen::Novelties => Some(match self.own_art()? {
                Chosen::Novelty(name) => Cap::Novelty(name, self.art_keys().into_iter().next()),
                Chosen::Icon(name) => Cap::Icon(name),
            }),
        }
    }

    pub fn made_for_legends(&mut self, Done(of, outcome): Done) {
        let drawn = &mut self.legends.drawn;
        match outcome {
            Outcome::Artwork(artwork) => drawn.artwork.made(of, Ok(artwork)),
            Outcome::Sheet(Slot::Scripts, sheet) => drawn.scripts.made(of, sheet),
            Outcome::Sheet(_, sheet) => drawn.forms.made(of, sheet),
            Outcome::Cap(cap) => drawn.cap.made(of, cap),
            Outcome::Atlas(atlas) => drawn.atlas.made(of, atlas),
        }
    }
}

impl Job {
    pub fn run(self) -> Done {
        let Self {
            of,
            keyset,
            draft,
            what,
        } = self;
        let none = NameMap::<LegendEntry>::default();
        let own = draft.keyset.as_ref().map_or(&none, |file| &file.legends);
        let outcome = match what {
            What::Artwork(errors) => {
                Outcome::Artwork(Arc::new(Artwork::of(&keyset, &draft, &errors)))
            }
            What::Scripts => {
                let specimen = specimen::scripts(&keyset, own, of.kit);
                Outcome::Sheet(Slot::Scripts, sheet(specimen, &of))
            }
            What::Forms => {
                let specimen = specimen::forms(&keyset, own, of.kit);
                Outcome::Sheet(Slot::Forms, sheet(specimen, &of))
            }
            What::Cap(cap) => {
                let shown = Shown::draw(&keyset, &draft, cap, &of);
                Outcome::Cap(shown.map(Arc::new))
            }
            What::Atlas(key) => Outcome::Atlas(AtlasPart::of(&keyset, key.as_ref()).map(Arc::new)),
        };
        Done(of, outcome)
    }
}

/// What there is to say if there is no cap to show anything on.
const NO_STYLE: &str = "There is no style for caps yet. Add one in Kits & Colours.";

fn sheet(specimen: Specimen, of: &Of) -> Result<Arc<Sheet>, String> {
    if specimen.keyset.kits.is_empty() {
        return Err(NO_STYLE.to_owned());
    }
    let picture = draw(&specimen.keyset, of).map_err(|error| error.to_string())?;
    Ok(Arc::new(Sheet {
        picture,
        missing: specimen.missing,
    }))
}

/// Draw caps as large as there is room for them.
fn draw(keyset: &Keyset, of: &Of) -> Result<Picture, FusioError> {
    let kits = keyset.kits.iter();
    let boxes = kits.map(|kit| kit.bounds() + kit.at.to_vec2());
    let area = boxes.reduce(|a, b| a.union(b)).unwrap_or_default();
    let area = area.inflate(keyset.margin, keyset.margin);
    let unit = keyset.profile.profile().unit;
    // Fusio draws whole tenths of a millimetre.
    let size_mm = [area.width(), area.height()].map(|side| (side * unit * 10.0).ceil() / 10.0);
    let px_per_mm = Picture::scale_for(size_mm, of.size, of.scale);
    Picture::draw_sheet(keyset, px_per_mm, (of.version, 0))
}

impl Shown {
    fn draw(keyset: &Keyset, draft: &ProjectDraft, of: Cap, at: &Of) -> Result<Self, String> {
        let (key, on, on_key) = match &of {
            Cap::Legend(id) => {
                let on = key_with_legend(keyset, draft, at.kit, id);
                let key = on.as_ref().and_then(|on| key_of(keyset, on)).cloned();
                let key = key.or_else(|| specimen::printing(keyset, at.kit, id));
                (key, on, None)
            }
            Cap::Icon(name) => (specimen::with_icon(keyset, at.kit, name), None, None),
            Cap::Novelty(_, Some(on)) => {
                let key = key_of(keyset, on).cloned();
                let entry = draft.kits.get(&on.kit).and_then(|kit| kit.keys.get(on.key));
                (
                    key,
                    Some(on.clone()),
                    entry.and_then(|entry| entry.art.clone()),
                )
            }
            Cap::Novelty(name, None) => {
                // As long as nothing of it can be printed, the cap shows where it will be.
                let key = match Novelty::load(name, &keyset.folder, &keyset.palette) {
                    Ok(novelty) => specimen::wearing(keyset, at.kit, novelty),
                    Err(_) => specimen::blank(keyset, at.kit),
                };
                (key, None, Some(Art::from(name.clone())))
            }
        };
        let why = if keyset.styles.is_empty() {
            NO_STYLE
        } else {
            "It cannot be drawn as long as something is wrong with it."
        };
        let key = key.ok_or(why)?;
        let picture =
            draw(&specimen::alone(keyset, &key), at).map_err(|error| error.to_string())?;
        let top = key.cap.top_rect();
        let corner = kurbo::Affine::translate((top.x0, -top.y1));
        let novelty = key.art.as_ref().map(|art| Arc::clone(&art.novelty));
        let past = novelty.as_ref().zip(on_key.as_ref());
        Ok(Self {
            picture,
            of,
            cap: key.cap,
            edge: corner * printed_edge(&key.cap),
            inks: key.inks().clone(),
            past: past.map_or_else(Vec::new, |(novelty, art)| novelty.overflow(&key.cap, art)),
            novelty,
            key: on,
        })
    }
}

fn key_of<'a>(keyset: &'a Keyset, at: &KeyRef) -> Option<&'a Key> {
    let mut keys = keyset.kit(&at.kit)?.keys.iter();
    keys.find(|key| key.index == at.key)
}

/// A key that prints a legend, of this kit if one of it does.
fn key_with_legend(keyset: &Keyset, draft: &ProjectDraft, kit: usize, id: &str) -> Option<KeyRef> {
    let keys = fusio_studio::typography::keys_with(id, draft);
    let own = keyset.kits.get(kit).map(|kit| &*kit.id);
    let in_kit = keys.iter().find(|at| Some(&*at.kit) == own);
    in_kit.or_else(|| keys.first()).cloned()
}

impl AtlasPart {
    fn of(keyset: &Keyset, key: Option<&KeyRef>) -> Result<Self, String> {
        let atlas = Atlas::of(keyset).map_err(|error| error.to_string())?;
        let part = key.and_then(|key| atlas.around(key, CUTOUT));
        let part = part.map(|part| {
            let [width, height] = part.size_px;
            Handle::from_rgba(width, height, part.rgba)
        });
        Ok(Self {
            legends: atlas.legends,
            size_px: atlas.size_px,
            part,
        })
    }

    /// What there is to say about its image.
    pub fn about(&self) -> String {
        let [width, height] = self.size_px;
        format!("{width} × {height} px · {PX_PER_MM} px/mm")
    }
}
