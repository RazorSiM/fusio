//! What a keyset's legends are drawn from, going on without the parts that have problems.

use std::collections::BTreeSet;
use std::mem;
use std::path::Path;

use super::names::is_within;
use super::partly::Lost;
use crate::schema::{Glyph, KeysetFile, LegendContent, LegendEntry, LegendItem, NameMap};
use crate::surface::icons::BuiltinIcon;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::error::LegendError;
use crate::surface::legends::model::IconName;
use crate::surface::legends::svg::Drawing;
use crate::surface::{Anchor, InkChannel};
use crate::{Diagnostic, JsonPath, ValidationError, files};

/// The fonts, icons and glyphs that legends are drawn from, and the keyset's own legends.
///
/// What has a problem is reported once and left out. Whatever would print it prints something
/// harmless instead, so that it is not a problem again.
pub struct Sources {
    pub context: LegendContext,
    pub entries: NameMap<LegendEntry>,
    /// The ones of those that could not be read, and print nothing.
    pub unread: BTreeSet<String>,
    /// Whether texts that name no face are set as the keyset wants. If not, which glyphs they lack
    /// and how far they reach says nothing.
    pub type_known: bool,
    /// Faces declared in `fonts.faces` that failed to load, so consumers do not emit cascade
    /// `unknown-font` diagnostics for them.
    pub unread_faces: BTreeSet<String>,
    /// Whether the `fonts` section itself had structural errors.
    pub fonts_lost: bool,
}

/// The faces and icons that have a problem.
#[derive(Default)]
struct Unread {
    faces: BTreeSet<String>,
    icons: BTreeSet<String>,
    /// Whether the face of texts that name none is one of them.
    default_face: bool,
}

/// Read what a keyset's file, `file` in `folder`, names of these. `lost` is what could not be read
/// of the file itself.
pub fn read(
    folder: &Path,
    file: &str,
    mut keyset: KeysetFile,
    lost: &Lost,
    problems: &mut ValidationError,
) -> Sources {
    let mut unread = Unread::default();
    unread.icons.extend(lost.names("icons").map(str::to_owned));
    for name in lost.names("glyphs").filter(|name| is_character(name)) {
        keyset.glyphs.insert(name, stand_in_glyph());
    }
    let outside = paths_outside(file, &keyset);
    unread.leave_out(file, &mut keyset, &outside);
    problems.extend(outside);
    let mut found = ValidationError::new();
    let mut context = LegendContext::load_partly(folder, file, &keyset, &mut found);
    for character in unread.leave_out(file, &mut keyset, &found) {
        // This fails for a control character only, which nothing prints.
        let _ = print_stand_in(&mut context, &character);
    }
    problems.extend(found);

    let fonts_lost = lost.any_of("fonts");
    let no_face = |name: &str| {
        unread.faces.contains(name) || (fonts_lost && context.fonts().face(name).is_err())
    };
    let no_icon = |name: &str| {
        (lost.field("icons") || unread.icons.contains(name))
            && context.icon(&IconName::from(name)).is_err()
    };
    let entries = keyset.legends.into_iter();
    let mut entries: NameMap<_> = entries
        .map(|(id, entry)| (id, without_unread(entry, &no_face, &no_icon)))
        .collect();
    for id in lost.names("legends") {
        entries.insert(id, blank());
    }
    let unread_legends = lost.names("legends").map(str::to_owned).collect();
    Sources {
        type_known: !(unread.default_face || fonts_lost || lost.field("glyphs")),
        unread_faces: unread.faces,
        fonts_lost,
        entries,
        unread: unread_legends,
        context,
    }
}

// -------------------------------------------------------------------------------------- paths

/// The code of a path that leaves the keyset's folder.
pub const OUTSIDE: &str = "path-outside-project";

/// What is wrong with a path that leaves the keyset's folder.
pub fn leads_outside(path: &str) -> Option<String> {
    files::leads_outside(path).then(|| {
        format!(
            "'{path}' leads out of the keyset's folder: copy the file into it and name it from \
             there"
        )
    })
}

/// The fonts and glyphs that the keyset names outside its folder.
fn paths_outside(file: &str, keyset: &KeysetFile) -> ValidationError {
    let root = JsonPath::root();
    let faces = keyset.fonts.faces.iter();
    let faces = faces.map(|(name, face)| {
        let path = root.key("fonts").key("faces").key(name);
        (path, face.file.as_str())
    });
    let glyphs = keyset.glyphs.iter();
    let glyphs = glyphs.filter_map(|(name, glyph)| match glyph {
        Glyph::File(file) => Some((root.key("glyphs").key(name), file.as_str())),
        Glyph::Path { .. } => None,
    });
    let mut problems = ValidationError::new();
    problems.extend(faces.chain(glyphs).filter_map(|(path, wanted)| {
        let message = leads_outside(wanted)?;
        Some(Diagnostic::new(file, path.key("file"), OUTSIDE, message))
    }));
    problems
}

// ----------------------------------------------------------------------- without what is unread

impl Unread {
    /// Take the faces, icons and glyphs that have a problem out of a keyset. Characters get a
    /// stand-in for their glyph; they are what this returns.
    fn leave_out(
        &mut self,
        file: &str,
        keyset: &mut KeysetFile,
        found: &ValidationError,
    ) -> Vec<String> {
        let any = |of: &dyn Fn(&Diagnostic) -> bool| found.diagnostics.iter().any(of);
        let bad = |path: &JsonPath| any(&|p| p.file == file && is_within(&p.path, path));
        let (root, fonts) = (JsonPath::root(), JsonPath::root().key("fonts"));

        keep(&mut keyset.fonts.faces, |name| {
            let bad = bad(&fonts.key("faces").key(name));
            if bad {
                self.faces.insert(name.to_owned());
            }
            !bad
        });
        if let Some(name) = &keyset.fonts.default
            && (self.faces.contains(name) || bad(&fonts.key("default")))
        {
            keyset.fonts.default = None;
            self.default_face = true;
        }
        keyset.fonts.scripts.retain(|script, name| {
            !self.faces.contains(name) && !bad(&fonts.key("scripts").key(script.as_str()))
        });
        keep(&mut keyset.icons, |name| {
            let bad = bad(&root.key("icons").key(name));
            if bad {
                self.icons.insert(name.to_owned());
            }
            !bad
        });
        let files = found.diagnostics.iter().map(|p| p.file.as_str());
        self.icons
            .extend(files.filter_map(icon_of).map(str::to_owned));

        let mut characters = Vec::new();
        let glyphs = mem::take(&mut keyset.glyphs).into_iter();
        let glyphs = glyphs.filter_map(|(name, glyph)| {
            let bad_file = matches!(&glyph, Glyph::File(own) if any(&|p| p.file == *own));
            if !bad_file && !bad(&root.key("glyphs").key(&name)) {
                return Some((name, glyph));
            }
            is_character(&name).then(|| {
                characters.push(name.clone());
                (name, stand_in_glyph())
            })
        });
        keyset.glyphs = glyphs.collect();
        characters
    }
}

/// The name of the icon in a file, if it is one of the icons folder.
fn icon_of(file: &str) -> Option<&str> {
    file.strip_prefix("icons/")?.strip_suffix(".svg")
}

/// Keep the entries whose name passes.
fn keep<T>(entries: &mut NameMap<T>, mut passes: impl FnMut(&str) -> bool) {
    let all = mem::take(entries).into_iter();
    *entries = all.filter(|(name, _)| passes(name)).collect();
}

/// Whether a glyph is that of a character, not of an icon.
fn is_character(name: &str) -> bool {
    name.chars().count() == 1
}

/// A square and its view box, for a character whose own shape could not be read.
const STAND_IN: (&str, [f64; 4]) = ("M0 0H1V1H0Z", [0.0, 0.0, 1.0, 1.0]);

fn stand_in_glyph() -> Glyph {
    let (path, view_box) = STAND_IN;
    Glyph::Path {
        path: path.to_owned(),
        view_box,
    }
}

fn print_stand_in(context: &mut LegendContext, character: &str) -> Result<(), LegendError> {
    let (path, view_box) = STAND_IN;
    context.replace(character, &Drawing::from_path(path, view_box)?)
}

/// A legend that prints nothing.
fn blank() -> LegendEntry {
    LegendEntry::Items {
        items: Vec::new(),
        inset: None,
        spacing: 0.0,
        family: None,
    }
}

/// A legend with a speck in place of each item that is drawn from something unread.
fn without_unread(
    entry: LegendEntry,
    no_face: &impl Fn(&str) -> bool,
    no_icon: &impl Fn(&str) -> bool,
) -> LegendEntry {
    let lacks = |item: &LegendItem, no_family: bool| match &item.content {
        LegendContent::Text(_) => item.family.as_deref().map_or(no_family, no_face),
        LegendContent::Icon(name) => no_icon(name),
    };
    let speck = || LegendItem {
        content: LegendContent::Icon(BuiltinIcon::ALL[0].to_string()),
        size: Some(1e-3),
        at: Anchor::default(),
        dx: 0.0,
        dy: 0.0,
        ink: InkChannel::default(),
        family: None,
        centred: false,
    };
    let without = |items: Vec<LegendItem>, no_family: bool| {
        let items = items.into_iter();
        let items = items.map(|item| {
            if lacks(&item, no_family) {
                speck()
            } else {
                item
            }
        });
        items.collect()
    };
    match entry {
        LegendEntry::Items {
            items,
            inset,
            spacing,
            family,
        } => {
            let no_family = family.as_deref().is_some_and(no_face);
            LegendEntry::Items {
                items: without(items, no_family),
                inset,
                spacing,
                family: family.filter(|_| !no_family),
            }
        }
        LegendEntry::Extended { base, add } => LegendEntry::Extended {
            base,
            add: without(add, false),
        },
    }
}
