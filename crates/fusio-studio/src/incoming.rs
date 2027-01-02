//! Taking a keyboard or a kit from elsewhere into a project that is there: under names that are free,
//! beside what it has, and as one change that can be taken back.

use std::collections::BTreeMap;
use std::path::Path;

use fusio_core::kit::import::Note;
use fusio_core::kit::keyset::{DEFAULT_COLOURWAY, Keyset};
use fusio_core::kit::kle::{KitImport, Kle};
use fusio_core::material::Finish;
use fusio_core::profile::bottom_row::{Place, Rows, on_seats};
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{
    FileKind, KeyEntry, KeyboardCameras, KeysetFile, KitFile, LayoutFile, LayoutRef, NameMap,
    PaletteColour, Placement, Style,
};
use fusio_core::{Diagnostic, ValidationError, files};
use kurbo::{Affine, Rect};

use crate::draft::{ProjectDraft, kit_path};
use crate::edit::{Edit, free_name};
use crate::scaffold::{folder_name, schema_link};
use crate::sheet::GAP;

/// Read a file of Keyboard Layout Editor, or the text of its Raw data tab. If that is not possible, every
/// reason in plain words.
pub fn read_kle(text: &str) -> Result<Kle, Vec<String>> {
    let problems = match Kle::read(text, "") {
        Ok(kle) => return Ok(kle),
        Err(problems) => problems,
    };
    // Other files with keys in them are easily taken for one.
    let object: Result<serde_json::Map<String, serde_json::Value>, _> = serde_json::from_str(text);
    let has = |field| {
        object
            .as_ref()
            .is_ok_and(|object| object.contains_key(field))
    };
    let is_via = object
        .as_ref()
        .ok()
        .and_then(|obj| obj.get("layouts")?.get("keymap")?.as_array())
        .is_some();
    let other = if has("seats") {
        "This is a layout of Fusio already: put the file into the folder layouts/ of the project."
    } else if has("keys") && has("schema_version") {
        "This is a kit of Fusio already: put the file into the folder kits/ of the project."
    } else if is_via {
        "This is a VIA/Vial keyboard file, which carries matrix positions rather than printed keycap legends. Choose one of Fusio's built-in boards, provide a layout.json file, or import a KLE layout with legends."
    } else if has("layouts") || has("matrix_pins") {
        "This is a QMK keyboard definition, which carries geometry rather than printed keycap legends. Choose one of Fusio's built-in boards, provide a layout.json file, or import a KLE layout with legends."
    } else {
        return Err(plain(&problems));
    };
    Err(vec![other.to_owned()])
}

// -------------------------------------------------------------------------------------- names

/// The name of a file for something of this name: `65_ansi` is in `65-ansi`.
fn file_name(name: &str) -> String {
    let name = name.replace(" LAYOUT_", "-").replace(" LAYOUT", "");
    let name = name.replace(['_', '/'], "-");
    folder_name(&name).unwrap_or_else(|_| "imported".to_owned())
}

/// Whether a project has a file here, or is about to.
fn is_taken(draft: &ProjectDraft, folder: &Path, path: &str) -> bool {
    let known = draft.files();
    // Some systems tell names apart by more than their case, and others do not.
    let is_it = |own: &String| own.to_lowercase() == path.to_lowercase();
    known.keys().any(is_it) || folder.join(path).exists()
}

/// A path in `layouts/` that no file of the project has, for a keyboard of this name.
#[must_use]
pub fn free_layout_path(draft: &ProjectDraft, folder: &Path, name: &str) -> String {
    let name = file_name(name);
    let more = (2..).map(|n| format!("layouts/{name}-{n}.json"));
    let mut paths = std::iter::once(format!("layouts/{name}.json")).chain(more);
    let free = paths.find(|path| !is_taken(draft, folder, path));
    free.unwrap_or_default()
}

/// What is wrong with a path for a new layout, if anything is.
#[must_use]
pub fn unfit_layout_path(draft: &ProjectDraft, folder: &Path, path: &str) -> Option<String> {
    let Some(inside) = path.strip_prefix("layouts/") else {
        return Some("layouts belong into the folder layouts/".to_owned());
    };
    let Some(name) = inside.strip_suffix(".json") else {
        return Some("the file's name has to end with .json".to_owned());
    };
    if let Some(why) = name.split('/').find_map(files::unfit) {
        return Some(format!("no file can have this name: {why}"));
    }
    let message = format!("{path} is there already: choose another name");
    is_taken(draft, folder, path).then_some(message)
}

/// The id for a kit of this name: one that no kit of the keyset and no file has.
fn free_kit_id(draft: &ProjectDraft, folder: &Path, name: &str) -> String {
    let name = file_name(name);
    let more = (2..).map(|n| format!("{name}-{n}"));
    let mut ids = std::iter::once(name.clone()).chain(more);
    let free = ids.find(|id| !is_taken(draft, folder, &kit_path(id)));
    free.unwrap_or_default()
}

/// The `$schema` of a new file, if the keyset has one in the same place.
fn schema_of(draft: &ProjectDraft, kind: FileKind) -> Option<String> {
    let own = draft.keyset.as_ref()?.schema.as_deref()?;
    (own == schema_link(FileKind::Keyset)).then(|| schema_link(kind))
}

// ---------------------------------------------------------------------------------- a keyboard

/// The change that puts a layout into a file of the project. With `is_placed`, a keyboard of the
/// keyset has it, which takes caps from all kits. The name of that keyboard is the second.
#[must_use]
pub fn add_layout(
    draft: &ProjectDraft,
    layout: &LayoutFile,
    path: &str,
    is_placed: bool,
) -> (Edit, Option<String>) {
    let mut layout = layout.clone();
    layout.schema = schema_of(draft, FileKind::Layout);
    let file = Edit::SetLayout {
        path: path.to_owned(),
        layout,
    };
    let Some(keyset) = draft.keyset.as_ref().filter(|_| is_placed) else {
        return (file, None);
    };
    let name = Path::new(path).file_stem().unwrap_or_default();
    let name = name.to_string_lossy();
    let name = free_name(&name, "-", keyset.placements.names());
    let placement = Placement {
        layout: LayoutRef::File(path.to_owned()),
        locale: None,
        kits: keyset.kits.iter().map(|kit| kit.kit.clone()).collect(),
        fill: None,
        swap: NameMap::default(),
        camera: KeyboardCameras::default(),
        case: None,
    };
    let place = Edit::SetPlacement {
        name: name.clone(),
        placement,
    };
    (for_all_colourways(vec![place, file]), Some(name))
}

/// Several changes that have nothing to do with the colourway that somebody looks at.
fn for_all_colourways(edits: Vec<Edit>) -> Edit {
    Edit::InColourway {
        name: DEFAULT_COLOURWAY.to_owned(),
        edit: Box::new(Edit::Several(edits)),
    }
}

/// Where the project has the same seats already: a file of it.
#[must_use]
pub fn same_layout<'a>(draft: &'a ProjectDraft, layout: &LayoutFile) -> Option<&'a str> {
    let is_same = |own: &LayoutFile| {
        own.seats == layout.seats
            && own
                .typing_angle_deg
                .total_cmp(&layout.typing_angle_deg)
                .is_eq()
    };
    let mut layouts = draft.layouts.iter();
    let same = layouts.find(|(_, own)| is_same(own));
    same.map(|(path, _)| path.as_str())
}

// ---------------------------------------------------------------------------------------- a kit

/// A kit that is ready to be added.
#[derive(Debug, Clone, PartialEq)]
pub struct NewKit {
    pub id: String,
    pub kit: KitFile,
    pub edit: Edit,
    /// The colours and styles that come with it. The others are the keyset's own.
    pub colours: Vec<String>,
    pub styles: Vec<String>,
    /// What was changed on it so that it fits the keyset, in plain words.
    pub adapted: Vec<String>,
}

/// The change that adds a kit with its colours and styles, below the others on the sheet. What is there
/// stays as it is: a colour or a style that the keyset has already is that one, and what only has the
/// name of another gets a name of its own.
#[must_use]
pub fn add_kit(
    draft: &ProjectDraft,
    folder: &Path,
    keyset: &Keyset,
    import: &KitImport,
    name: &str,
) -> Option<NewKit> {
    let file = draft.keyset.as_deref()?;
    let mut kit = import.kit.clone();
    kit.schema = schema_of(draft, FileKind::Kit);
    let kits = || keyset.kits.iter();
    kit.name = free_name(name.trim(), " ", kits().map(|kit| &*kit.name));
    let adapted = adapt(&mut kit, keyset.rows());
    let mut edits = Vec::new();
    let (names, colours) = add_colours(file, import, &mut edits);
    let styles = add_styles(file, import, &names, &mut kit, &mut edits);
    let id = free_kit_id(draft, folder, name);
    let own = bounds(&kit);
    let others = kits().map(|kit| kit.bounds() + kit.at.to_vec2());
    let others = others.reduce(|a, b| a.union(b));
    let at = others.map_or([-own.x0, -own.y0], |others| {
        [others.x0 - own.x0, others.y1 + GAP - own.y0]
    });
    let add = Edit::AddKit {
        id: id.clone(),
        kit: kit.clone(),
        at,
    };
    // The whole step is called after its first change.
    edits.insert(0, add);
    Some(NewKit {
        id,
        kit,
        edit: for_all_colourways(edits),
        colours,
        styles,
        adapted,
    })
}

/// What the keyset calls the colours of an import, and which of them are new.
fn add_colours(
    keyset: &KeysetFile,
    import: &KitImport,
    edits: &mut Vec<Edit>,
) -> (BTreeMap<String, String>, Vec<String>) {
    let mut names = BTreeMap::new();
    let mut new: Vec<String> = Vec::new();
    for (name, colour) in import.palette.iter() {
        let is_same =
            |own: &PaletteColour| own.hex == colour.hex && own.finish == Finish::default();
        let own = keyset.palette.iter().find(|(_, own)| is_same(own));
        let add = || {
            // Colourways can have colours that the keyset itself has not.
            let others = keyset.colourways.iter();
            let others = others.flat_map(|(_, colourway)| colourway.palette.names());
            let taken = keyset.palette.names().chain(others);
            let free = free_name(name, "-", taken.chain(new.iter().map(String::as_str)));
            new.push(free.clone());
            edits.push(Edit::SetColour {
                name: free.clone(),
                colour: colour.clone(),
            });
            free
        };
        let own = own.map_or_else(add, |(own, _)| own.to_owned());
        names.insert(name.to_owned(), own);
    }
    (names, new)
}

/// Give the keys of a kit the keyset's styles, and add those that it has not. Returns their names.
fn add_styles(
    keyset: &KeysetFile,
    import: &KitImport,
    colours: &BTreeMap<String, String>,
    kit: &mut KitFile,
    edits: &mut Vec<Edit>,
) -> Vec<String> {
    let of = |name: &String| colours.get(name).unwrap_or(name).clone();
    let mut names: BTreeMap<&str, String> = BTreeMap::new();
    let mut new: Vec<String> = Vec::new();
    for (name, style) in import.styles.iter() {
        let style = Style {
            cap: of(&style.cap),
            legend: of(&style.legend),
            sub: style.sub.as_ref().map(of),
            sub2: style.sub2.as_ref().map(of),
            process: style.process.clone(),
        };
        let own = keyset.styles.iter().find(|(_, own)| **own == style);
        let add = || {
            let taken = keyset.styles.names().chain(new.iter().map(String::as_str));
            let free = free_name(name, "-", taken);
            new.push(free.clone());
            edits.push(Edit::SetStyle {
                name: free.clone(),
                style,
            });
            free
        };
        let own = own.map_or_else(add, |(own, _)| own.to_owned());
        names.insert(name, own);
    }
    for key in &mut kit.keys {
        if let Some(own) = names.get(key.style.as_str()) {
            key.style.clone_from(own);
        }
    }
    new
}

/// Make a kit's caps those of the keyset. Its file may be about caps of another profile, or say nothing.
fn adapt(kit: &mut KitFile, rows: Rows) -> Vec<String> {
    let mut said = Vec::new();
    let own = kit.profile.take();
    let name = |profile: ProfileId| match profile {
        ProfileId::Cherry => "Cherry",
        ProfileId::Sa => "SA",
    };
    if let Some(own) = own.filter(|own| *own != rows.profile) {
        said.push(format!(
            "The file is about {} caps. Here they are {} caps, as in all of the keyset.",
            name(own),
            name(rows.profile)
        ));
    }
    let numbers = rows.profile.profile();
    let mut moved = 0;
    for key in &mut kit.keys {
        let near = match key.row {
            SculptRow::R0 => SculptRow::R1,
            _ => SculptRow::R4,
        };
        if numbers.row(key.row).is_none() {
            key.row = near;
            moved += 1;
        }
    }
    if moved > 0 {
        said.push(format!(
            "{moved} keys have a row that {} caps do not have. They have the nearest one now.",
            name(rows.profile)
        ));
    }
    if own != Some(rows.profile) {
        let places = kit.keys.iter().map(|key| Place {
            rect: rect(key),
            turn: Affine::rotate_about(key.rotation_deg.to_radians(), rect(key).center()),
            row: key.row,
        });
        let sculpted = on_seats(rows, &places.collect::<Vec<_>>());
        for (key, row) in kit.keys.iter_mut().zip(sculpted) {
            key.row = row;
        }
    }
    // Wherever it lies, an L-shaped Enter has one row.
    for key in &mut kit.keys {
        if let Some(shape) = key.shape.and_then(|shape| numbers.l_shape(shape)) {
            key.row = shape.row;
        }
    }
    said
}

fn rect(key: &KeyEntry) -> Rect {
    Rect::new(key.x, key.y, key.x + key.w, key.y + key.h)
}

/// The box round all keys of a kit, as they are turned.
fn bounds(kit: &KitFile) -> Rect {
    let boxes = kit.keys.iter().map(|key| {
        let rect = rect(key);
        let turn = Affine::rotate_about(key.rotation_deg.to_radians(), rect.center());
        turn.transform_rect_bbox(rect)
    });
    boxes.reduce(|a, b| a.union(b)).unwrap_or_default()
}

/// A kit of the keyset that has the same keys, whatever their styles are called there.
#[must_use]
pub fn same_kit<'a>(draft: &'a ProjectDraft, import: &KitImport) -> Option<&'a str> {
    let caps = |kit: &KitFile| {
        let keys = kit.keys.iter().cloned();
        let keys = keys.map(|key| KeyEntry {
            // These depend on the keyset.
            style: String::new(),
            row: SculptRow::R1,
            ..key
        });
        keys.collect::<Vec<_>>()
    };
    let new = caps(&import.kit);
    let mut kits = draft.kits.iter();
    let same = kits.find(|(_, own)| own.legends == import.kit.legends && caps(own) == new);
    same.map(|(id, _)| id.as_str())
}

// --------------------------------------------------------------------------------- what is said

/// Something about an import that is worth a look, for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    /// The code of its notes, as the command line prints it.
    pub code: &'static str,
    /// Whether somebody should look at it, and does not only have to know.
    pub is_warning: bool,
    pub words: String,
}

/// The notes of an import in plain words, those of a kind together.
#[must_use]
pub fn told(notes: &[Note]) -> Vec<Told> {
    let mut codes: Vec<&'static str> = Vec::new();
    for note in notes {
        if !codes.contains(&note.code) {
            codes.push(note.code);
        }
    }
    let of_code = |code: &'static str| {
        let of_kind: Vec<&Note> = notes.iter().filter(|note| note.code == code).collect();
        let first = of_kind.first().map_or("", |note| &*note.message);
        let more = match of_kind.len() {
            0 | 1 => String::new(),
            2 => " One more is like that.".to_owned(),
            count => format!(" {} more are like that.", count - 1),
        };
        let more = if code == "angles-lost" && first.contains("Alice") {
            " The example boards have Alices with their angles.".to_owned()
        } else {
            more
        };
        // Whatever goes by a guess can be wrong. What is only left out cannot.
        let is_known = ["decal", "ghost-key", "halves-moved"].contains(&code);
        Told {
            code,
            is_warning: !is_known,
            words: format!("{}.{more}", sentence(first)),
        }
    };
    codes.into_iter().map(of_code).collect()
}

/// What is wrong with a kit that is about to be added, and what was changed on it.
#[must_use]
pub fn told_of_kit<'a>(
    kit: &NewKit,
    problems: impl IntoIterator<Item = &'a Diagnostic>,
) -> Vec<Told> {
    // Keys on each other are a note of the import already.
    let problems = problems
        .into_iter()
        .filter(|problem| !problem.code.contains("overlapping"));
    let problems = problems.map(|problem| Told {
        code: "problem",
        is_warning: true,
        words: format!("{}, at {}.", sentence(&problem.message), problem.path),
    });
    let adapted = kit.adapted.iter().map(|words| Told {
        code: "adapted",
        is_warning: false,
        words: words.clone(),
    });
    let brings = Told {
        code: "brings",
        is_warning: false,
        words: brings(kit),
    };
    problems.chain(adapted).chain([brings]).collect()
}

/// What comes with a kit.
fn brings(kit: &NewKit) -> String {
    let listed = |one: &str, names: &[String]| match names {
        [] => None,
        [only] => Some(format!("the {one} {only}")),
        [first @ .., last] => Some(format!("the {one}s {} and {last}", first.join(", "))),
    };
    let new = [listed("colour", &kit.colours), listed("style", &kit.styles)];
    let new: Vec<String> = new.into_iter().flatten().collect();
    if new.is_empty() {
        "It needs only colours and styles that the keyset has.".to_owned()
    } else {
        format!("It adds {} to the keyset.", new.join(", and "))
    }
}

/// Everything that is wrong with a file, each in a sentence.
#[must_use]
pub fn plain(problems: &ValidationError) -> Vec<String> {
    let messages = problems.diagnostics.iter().map(|problem| {
        let message = sentence(&problem.message);
        match problem.path.as_str() {
            "" => format!("{message}."),
            path => format!("{message}, at {path}."),
        }
    });
    messages.collect()
}

/// Why no keyboard can be made of a layout, in plain words.
#[must_use]
pub fn unusable(problems: &ValidationError) -> Vec<String> {
    let is_overlap = |problem: &&Diagnostic| problem.code == "overlapping-seats";
    let overlaps = problems.diagnostics.iter().filter(is_overlap).count();
    let mut why = Vec::new();
    if overlaps > 0 {
        let keys = match overlaps {
            1 => "One of its keys lies".to_owned(),
            count => format!("{count} of its keys lie"),
        };
        why.push(format!(
            "{keys} on another one, so no keyboard can be made of it."
        ));
        why.push("Such a layout often has several options drawn at once.".to_owned());
    }
    let mut others = problems.clone();
    others.diagnostics.retain(|problem| !is_overlap(&problem));
    why.extend(plain(&others));
    why
}

/// A message as the beginning of a sentence.
#[must_use]
pub fn sentence(message: &str) -> String {
    let message = message.trim_end_matches('.');
    let mut letters = message.chars();
    // What begins with a name in quotes stays as it is.
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
