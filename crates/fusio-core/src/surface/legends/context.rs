//! What legends are drawn from: the fonts, and the shapes a keyset brings of its own.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use kurbo::{Affine, BezPath, Vec2};

use super::Script;
use super::draw::Line;
use super::error::LegendError;
use super::model::{CondensedGlyph, IconName, MODIFIER_CAP, Typeface};
use super::shape::{Shape, bounds};
use super::standard::usual_face;
use super::svg::{Cell, Drawing};
use crate::profile::ProfileId;
use crate::schema::{FontFace, Fonts, Glyph, IconShape, KeysetFile};
use crate::surface::fonts::{Face, FontError, FontLibrary, MissingGlyph};
use crate::surface::icons::{BuiltinIcon, Icon};
use crate::{Diagnostic, JsonPath, ValidationError};

/// The folder of a keyset's icon files.
const ICONS: &str = "icons";

/// Everything legends are drawn from. Once made it does not change, and any number of threads can
/// draw from it.
#[derive(Debug, Clone)]
pub struct LegendContext {
    fonts: FontLibrary,
    /// The face of texts that name none.
    default_face: Typeface,
    /// Whether the keyset chose it.
    is_own_face: bool,
    /// The faces the keyset gives scripts.
    scripts: BTreeMap<Script, Typeface>,
    /// The keyset's own icons.
    icons: BTreeMap<String, Icon>,
    /// What prints instead of a font's glyph, by character.
    characters: HashMap<char, Cell>,
    /// What prints instead of a built-in icon.
    replaced: BTreeMap<BuiltinIcon, Icon>,
}

impl Default for LegendContext {
    /// The bundled fonts and the built-in icons.
    fn default() -> Self {
        Self {
            fonts: FontLibrary::new(),
            default_face: usual_face(ProfileId::default()),
            is_own_face: false,
            scripts: BTreeMap::new(),
            icons: BTreeMap::new(),
            characters: HashMap::new(),
            replaced: BTreeMap::new(),
        }
    }
}

impl LegendContext {
    /// The bundled fonts and built-in icons with a keyset's `fonts`, `icons`, `glyphs` and the
    /// files in its `icons` folder. `folder` is the keyset's, `file` its file's name in it for
    /// diagnostics.
    pub fn load(folder: &Path, file: &str, keyset: &KeysetFile) -> Result<Self, ValidationError> {
        let mut problems = ValidationError::new();
        let context = Self::load_partly(folder, file, keyset, &mut problems);
        problems.into_result(context)
    }

    /// As [`LegendContext::load`], but going on without the parts that have a problem.
    pub fn load_partly(
        folder: &Path,
        file: &str,
        keyset: &KeysetFile,
        problems: &mut ValidationError,
    ) -> Self {
        let mut loader = Loader {
            folder,
            file,
            context: Self {
                default_face: usual_face(keyset.profile),
                ..Self::default()
            },
            problems: ValidationError::new(),
        };
        loader.add_fonts(&keyset.fonts);
        for (name, shape) in keyset.icons.iter() {
            loader.add_icon(name, shape);
        }
        loader.add_icon_files(keyset);
        for (name, glyph) in keyset.glyphs.iter() {
            loader.add_glyph(name, glyph);
        }
        problems.extend(loader.problems);
        loader.context
    }

    /// Add an icon of the keyset's own.
    pub fn add_icon(&mut self, name: &str, icon: Icon) -> Result<(), LegendError> {
        let named = || name.to_owned();
        if BuiltinIcon::named(name).is_some() {
            return Err(LegendError::ReservedIconName { name: named() });
        }
        if !is_icon_name(name) {
            return Err(LegendError::BadIconName { name: named() });
        }
        if self.icons.contains_key(name) {
            return Err(LegendError::DuplicateIcon { name: named() });
        }
        self.icons.insert(named(), icon);
        Ok(())
    }

    /// Print a drawing wherever a legend has this character, or this built-in icon.
    pub fn replace(&mut self, name: &str, drawing: &Drawing) -> Result<(), LegendError> {
        let mut characters = name.chars();
        if let (Some(character), None) = (characters.next(), characters.next())
            && !character.is_control()
        {
            self.characters.insert(character, drawing.cell()?);
        } else if let Some(builtin) = BuiltinIcon::named(name) {
            let icon = drawing.icon_of_height(builtin.icon().size.height)?;
            self.replaced.insert(builtin, icon);
        } else {
            return Err(LegendError::UnknownGlyph {
                name: name.to_owned(),
            });
        }
        Ok(())
    }

    #[must_use]
    pub const fn fonts(&self) -> &FontLibrary {
        &self.fonts
    }

    /// A face, or for `None` the one of texts that name none.
    pub fn face(&self, typeface: Option<&Typeface>) -> Result<Face, FontError> {
        let typeface = typeface.unwrap_or(&self.default_face);
        let face = self.fonts.face(&typeface.family)?;
        typeface
            .weight
            .map_or_else(|| Ok(face.clone()), |weight| face.at_weight(weight))
    }

    /// The name of a bundled face for standard legends. `None`, which is the face of texts that name
    /// none, if the keyset has one of its own, or if it is that one.
    pub(super) fn bundled_unless_own(&self, bundled: Typeface) -> Option<Typeface> {
        (!self.is_own_face && bundled != self.default_face).then_some(bundled)
    }

    /// The face the keyset gives a script's sublegends, if it does.
    #[must_use]
    pub fn script_face(&self, script: Script) -> Option<&Typeface> {
        self.scripts.get(&script)
    }

    /// The type size of modifiers' words in a face, in millimetres.
    pub fn modifier_size(&self, typeface: Option<&Typeface>) -> Result<f64, FontError> {
        Ok(self.face(typeface)?.type_size(MODIFIER_CAP))
    }

    /// An icon as this keyset prints it.
    pub fn icon(&self, icon: &IconName) -> Result<&Icon, LegendError> {
        match icon {
            IconName::Builtin(icon) => Ok(self.replaced.get(icon).unwrap_or_else(|| icon.icon())),
            IconName::Custom(name) => {
                self.icons
                    .get(name)
                    .ok_or_else(|| LegendError::UnknownIcon {
                        name: name.clone(),
                        known: BuiltinIcon::ALL
                            .iter()
                            .map(ToString::to_string)
                            .chain(self.icons.keys().cloned())
                            .collect(),
                    })
            }
        }
    }

    /// A line of text as this keyset prints it, from its origin on the baseline: the face's glyphs,
    /// and the keyset's own shapes for the characters that have them.
    pub fn line(
        &self,
        face: &Face,
        text: &str,
        size: f64,
        spacing: f64,
    ) -> Result<Line, FontError> {
        let cap = face.metrics().cap * size;
        let mut pen = Vec2::ZERO;
        let mut letters = BezPath::new();
        let mut line = Line::default();
        for character in text.chars() {
            let (ink, advance) = if let Some(own) = self.characters.get(&character) {
                let place = Affine::translate(pen) * Affine::scale(cap);
                line.shapes
                    .extend(own.shapes.iter().map(|shape| shape.transformed(place)));
                (Some(own.ink.scale_from_origin(cap)), own.advance * cap)
            } else {
                let glyph = face
                    .glyph(character)
                    .map_err(|_| self.missing_glyphs(face, text))?;
                let place = Affine::translate(pen) * Affine::scale(size);
                letters.extend(glyph.outline.iter().map(|element| place * element));
                (
                    glyph.ink.map(|ink| ink.scale_from_origin(size)),
                    glyph.advance * size,
                )
            };
            if let Some(ink) = ink {
                let ink = ink + pen;
                line.ink = Some(line.ink.map_or(ink, |whole| whole.union(ink)));
            }
            pen.x += advance + spacing;
        }
        if !letters.is_empty() {
            line.shapes.push(letters.into());
        }
        Ok(line)
    }

    /// A condensed glyph, from its origin on the baseline. A shape of the keyset's own for the
    /// character prints as it is.
    pub fn condensed(&self, face: &Face, glyph: &CondensedGlyph) -> Result<Line, FontError> {
        if self.characters.contains_key(&glyph.character) {
            return self.line(face, &glyph.character.to_string(), glyph.size, 0.0);
        }
        let outline = face.condensed(glyph.character, &glyph.how)?;
        let shapes: Vec<Shape> = vec![(Affine::scale(glyph.size) * outline).into()];
        Ok(Line {
            ink: bounds(&shapes),
            shapes,
        })
    }

    /// The characters of a text that neither the face nor the keyset has.
    fn missing_glyphs(&self, face: &Face, text: &str) -> FontError {
        let mut missing: Vec<MissingGlyph> = Vec::new();
        for character in text.chars() {
            let known = face.has(character)
                || self.characters.contains_key(&character)
                || missing.iter().any(|m| m.character == character);
            if !known {
                missing.push(MissingGlyph {
                    character,
                    texts: vec![text.to_owned()],
                });
            }
        }
        FontError::MissingGlyphs {
            family: face.family().to_owned(),
            missing,
        }
    }
}

/// Whether an icon of a keyset's own can have a name.
pub(crate) fn is_icon_name(name: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(is_plain)
}

/// Reads what a keyset brings, noting every problem.
struct Loader<'a> {
    folder: &'a Path,
    file: &'a str,
    context: LegendContext,
    problems: ValidationError,
}

impl Loader<'_> {
    fn add_fonts(&mut self, fonts: &Fonts) {
        let path = JsonPath::root().key("fonts");
        for (name, face) in fonts.faces.iter() {
            self.add_face(name, face, &path.key("faces").key(name));
        }
        if let Some(name) = &fonts.default
            && let Some(face) = self.named_face(fonts, name, &path.key("default"))
        {
            self.context.default_face = face;
            self.context.is_own_face = true;
        }
        for (script, name) in &fonts.scripts {
            let path = path.key("scripts").key(script.as_str());
            if let Some(face) = self.named_face(fonts, name, &path) {
                self.context.scripts.insert(*script, face);
            }
        }
    }

    fn add_face(&mut self, name: &str, face: &FontFace, path: &JsonPath) {
        let Some(data) = self.read(&face.file, &path.key("file")) else {
            return;
        };
        let added = Face::load(name, data, face.weight);
        if let Err(error) = added.and_then(|face| self.context.fonts.add(face)) {
            let path = match error {
                FontError::Unreadable { .. } => path.key("file"),
                FontError::FixedWeight { .. } | FontError::WeightOutOfRange { .. } => {
                    path.key("weight")
                }
                _ => path.clone(),
            };
            self.problems.push(error.diagnostic(self.file, path));
        }
    }

    /// The face that the keyset names somewhere.
    fn named_face(&mut self, fonts: &Fonts, name: &str, path: &JsonPath) -> Option<Typeface> {
        match self.context.fonts.face(name) {
            Ok(_) => Some(name.to_owned().into()),
            // One that could not be loaded has been reported.
            Err(_) if fonts.faces.contains(name) => None,
            Err(error) => {
                self.problems
                    .push(error.diagnostic(self.file, path.clone()));
                None
            }
        }
    }

    /// An icon written in the keyset.
    fn add_icon(&mut self, name: &str, shape: &IconShape) {
        let path = JsonPath::root().key("icons").key(name);
        let icon = Drawing::from_path(&shape.path, shape.view_box)
            .and_then(|drawing| drawing.icon_of_height(shape.height_mm));
        let (error, path) = match icon {
            Ok(icon) => (self.context.add_icon(name, icon).err(), path),
            Err(error) => (Some(error.into()), path.key("path")),
        };
        self.problems
            .extend(error.map(|error| error.diagnostic(self.file, path)));
    }

    /// The files in the icons folder, but for those that are glyphs.
    fn add_icon_files(&mut self, keyset: &KeysetFile) {
        let glyphs = keyset.glyphs.iter().filter_map(|(_, glyph)| match glyph {
            Glyph::File(file) => Some(self.folder.join(file)),
            Glyph::Path { .. } => None,
        });
        let glyphs: Vec<PathBuf> = glyphs.collect();
        let mut files: Vec<PathBuf> = match fs::read_dir(self.folder.join(ICONS)) {
            Ok(entries) => entries
                .filter_map(|entry| Some(entry.ok()?.path()))
                .filter(|path| path.extension().is_some_and(|e| e == "svg"))
                .filter(|path| !glyphs.contains(path))
                .collect(),
            Err(_) => return, // a keyset need not have icons
        };
        files.sort();
        for path in files {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let file = format!("{ICONS}/{name}.svg");
            let icon = read_text(&path)
                .map_err(|error| unreadable(&file, "", &file, &error))
                .and_then(|svg| {
                    Drawing::from_icon_file(&svg)
                        .and_then(|drawing| drawing.icon(1.0))
                        .map_err(LegendError::from)
                        .and_then(|icon| self.context.add_icon(&name, icon))
                        .map_err(|error| error.diagnostic(&file, ""))
                });
            self.problems.extend(icon.err());
        }
    }

    fn add_glyph(&mut self, name: &str, glyph: &Glyph) {
        let path = JsonPath::root().key("glyphs").key(name);
        let (drawing, file, place) = match glyph {
            Glyph::Path {
                path: data,
                view_box,
            } => (
                Drawing::from_path(data, *view_box),
                self.file.to_owned(),
                path.key("path"),
            ),
            Glyph::File(file) => {
                let Some(svg) = self.read(file, &path.key("file")) else {
                    return;
                };
                let drawing = Drawing::from_glyph_file(&String::from_utf8_lossy(&svg));
                (drawing, file.clone(), JsonPath::root())
            }
        };
        let replaced = drawing
            .map_err(LegendError::from)
            .and_then(|drawing| self.context.replace(name, &drawing));
        if let Err(error) = replaced {
            self.problems.push(match error {
                LegendError::UnknownGlyph { .. } => error.diagnostic(self.file, path),
                _ => error.diagnostic(file, place),
            });
        }
    }

    /// Read a file the keyset names at a place in it.
    fn read(&mut self, file: &str, path: &JsonPath) -> Option<Vec<u8>> {
        match fs::read(self.folder.join(file)) {
            Ok(data) => Some(data),
            Err(error) => {
                self.problems
                    .push(unreadable(self.file, path.clone(), file, &error));
                None
            }
        }
    }
}

fn read_text(path: &Path) -> io::Result<String> {
    fs::read(path).map(|data| String::from_utf8_lossy(&data).into_owned())
}

/// The diagnostic for a file that cannot be read, at the place that names it.
fn unreadable(file: &str, path: impl Into<String>, wanted: &str, error: &io::Error) -> Diagnostic {
    let (code, message) = match error.kind() {
        io::ErrorKind::NotFound => ("missing-file", format!("there is no file '{wanted}'")),
        _ => (
            "unreadable-file",
            format!("cannot read '{wanted}': {error}"),
        ),
    };
    Diagnostic::new(file, path, code, message)
}
