//! Kit sheets: a camera's render with its row and size labels over it.
//!
//! [`KitSheets`] is a built project's side of it: which files are where, and making the sheets of
//! its cameras. [`compose`] puts one picture on another.

mod picture;

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rayon::prelude::*;
use resvg::tiny_skia::{Pixmap, PremultipliedColorU8};
use serde::Serialize;

pub use picture::Picture;

use super::overlay::{self, LegendInk};
use crate::kit::keyset::folder_of;
use crate::kit::load::names::unknown;
use crate::registry::registry;
use crate::schema::{self, KitCamera, Manifest};
use crate::{Diagnostic, FusioError, JsonPath, ValidationError, files};

registry! {
    /// How well a render is made.
    pub enum Quality ("preset") {
        /// Half the size, 8 bits, few samples.
        Preview = "preview",
        /// Full size, 16 bits.
        Final = "final",
    }
}

/// The manifest that a build leaves in a project's folder.
const MANIFEST: &str = "build/manifest.json";

/// The kit sheets of a built project, and the renders they are made of.
#[derive(Debug, Clone)]
pub struct KitSheets {
    project: PathBuf,
    manifest: Manifest,
    /// When the manifest was written.
    built: SystemTime,
}

/// What making kit sheets did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Made {
    /// The files written.
    pub written: Vec<PathBuf>,
    /// The overlays that people have edited since the build, left as they are.
    pub kept: Vec<PathBuf>,
    /// Where the overlays are now that people had edited for an earlier build.
    pub set_aside: Vec<PathBuf>,
}

impl KitSheets {
    /// The kit sheets of a project, given its folder or the `keyset.json` in it. It has to be
    /// built.
    pub fn open(project: &Path) -> Result<Self, FusioError> {
        let project = folder_of(project);
        let path = project.join(MANIFEST);
        let read = || Ok((fs::read_to_string(&path)?, fs::metadata(&path)?.modified()?));
        let (text, built) = read().map_err(|error: std::io::Error| match error.kind() {
            ErrorKind::NotFound => {
                let message = format!(
                    "{} is not built: run `fusio blender build {0}` first",
                    project.display()
                );
                Diagnostic::new(MANIFEST, "", "missing-build", message).into()
            }
            _ => FusioError::io(&path, error),
        })?;
        let mut problems = ValidationError::new();
        let manifest: Option<Manifest> = schema::read(&text, MANIFEST, &mut problems);
        let manifest = manifest.ok_or(problems)?;
        check_names(&manifest)?;
        Ok(Self {
            project: project.to_owned(),
            manifest,
            built,
        })
    }

    #[must_use]
    pub const fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The cameras of these names in their order, or all if there are none.
    pub fn cameras(&self, names: &[String]) -> Result<Vec<&KitCamera>, ValidationError> {
        let sheet = self.manifest.kit_sheet.as_ref();
        let all = sheet.map_or(&[][..], |sheet| &sheet.cameras);
        if all.is_empty() {
            let message = "the build has no kit sheet: build the whole project";
            return Err(
                Diagnostic::new(MANIFEST, "kit_sheet", "missing-kit-sheet", message).into(),
            );
        }
        if names.is_empty() {
            return Ok(all.iter().collect());
        }
        let mut problems = ValidationError::new();
        let mut cameras: Vec<&KitCamera> = Vec::new();
        for name in names {
            match all.iter().find(|camera| camera.name == *name) {
                Some(camera) if cameras.contains(&camera) => {}
                Some(camera) => cameras.push(camera),
                None => {
                    let known = all.iter().map(|camera| camera.name.as_str());
                    let message = unknown("camera", name, known);
                    problems.push(Diagnostic::new("", "", "unknown-camera", message));
                }
            }
        }
        problems.into_result(cameras)
    }

    /// A camera's render.
    #[must_use]
    pub fn render(&self, camera: &KitCamera, quality: Quality) -> PathBuf {
        self.file(&format!("{}_{quality}.png", self.stem(camera)))
    }

    /// A camera's kit sheet, made from the render of a quality.
    #[must_use]
    pub fn sheet(&self, camera: &KitCamera, quality: Quality) -> PathBuf {
        let ending = match quality {
            Quality::Preview => "kit_preview",
            Quality::Final => "kit",
        };
        self.file(&format!("{}_{ending}.png", self.stem(camera)))
    }

    /// A camera's labels, for people to edit.
    #[must_use]
    pub fn overlay(&self, camera: &KitCamera) -> PathBuf {
        self.file(&format!("overlay_{}.svg", camera.name))
    }

    /// What the files of a camera are called first.
    pub(super) fn stem(&self, camera: &KitCamera) -> String {
        format!("{}_{}", self.manifest.slug, camera.name)
    }

    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.project.join("renders").join(name)
    }

    /// A command to run on the project's camera.
    pub(super) fn command(&self, verb: &str, camera: &KitCamera) -> String {
        let project = quoted(&self.project.display().to_string());
        format!("fusio {verb} {project} --camera {}", quoted(&camera.name))
    }

    /// Make the kit sheets of some cameras, from every render that they have. Each has to have one.
    ///
    /// A camera's overlay is written anew, unless somebody has edited it since the build: then it is
    /// used as it is. One that was edited before the build may not fit it any more, so it gets
    /// another name.
    pub fn make(&self, cameras: &[&KitCamera]) -> Result<Made, FusioError> {
        let renders = |camera: &KitCamera| -> Vec<Quality> {
            let all = Quality::ALL.iter().copied();
            all.filter(|quality| self.render(camera, *quality).is_file())
                .collect()
        };
        let mut problems = ValidationError::new();
        for camera in cameras.iter().filter(|camera| renders(camera).is_empty()) {
            let message = format!(
                "camera '{}' has no render: run `{} --preset final`",
                camera.name,
                self.command("blender render", camera)
            );
            let file = self.render(camera, Quality::Final).display().to_string();
            problems.push(Diagnostic::new(file, "", "missing-render", message));
        }
        problems.into_result(())?;

        let atlas = self.project.join("build").join(&self.manifest.atlas.image);
        let mut made = Made::default();
        let mut ink = None;
        for camera in cameras {
            let file = self.overlay(camera);
            let edited = edited(&file)?;
            if edited.is_some_and(|edited| edited >= self.built) {
                made.kept.push(file);
                continue;
            }
            let ink = match &ink {
                Some(ink) => ink,
                None => ink.insert(LegendInk::read(&atlas)?),
            };
            let svg = overlay::svg(&self.manifest, camera, ink)?;
            if edited.is_some() {
                made.set_aside.push(files::set_aside(&file)?);
            }
            files::save(&file, svg.as_bytes())?;
            made.written.push(file);
        }

        let sheets: Vec<Vec<PathBuf>> = cameras
            .par_iter()
            .map(|camera| self.make_one(camera, &renders(camera)))
            .collect::<Result<_, _>>()?;
        made.written.extend(sheets.into_iter().flatten());
        Ok(made)
    }

    /// Draw a camera's overlay, and put it over some of its renders.
    fn make_one(
        &self,
        camera: &KitCamera,
        qualities: &[Quality],
    ) -> Result<Vec<PathBuf>, FusioError> {
        let file = self.overlay(camera);
        let svg = fs::read_to_string(&file).map_err(|error| FusioError::io(&file, error))?;
        let draw = |size| overlay::rasterise(&svg, &file.display().to_string(), size);
        let labels = draw(camera.size_px)?;
        let picture = file.with_extension("png");
        files::save(&picture, &overlay::png(&labels)?)?;
        let mut written = vec![picture];
        for &quality in qualities {
            let render = Picture::open(&self.render(camera, quality))?;
            let size = render.size_px();
            let smaller = (size != camera.size_px).then(|| draw(size)).transpose()?;
            let mut sheet = Vec::new();
            compose(render, smaller.as_ref().unwrap_or(&labels), &mut sheet)?;
            let path = self.sheet(camera, quality);
            files::save(&path, &sheet)?;
            written.push(path);
        }
        Ok(written)
    }
}

/// Check that what the manifest names stays in the project's folders. Fusio writes no other, but
/// this one may be from somebody else.
fn check_names(manifest: &Manifest) -> Result<(), ValidationError> {
    let root = JsonPath::root();
    let cameras = manifest.kit_sheet.iter().flat_map(|sheet| &sheet.cameras);
    let cameras = cameras.enumerate().map(|(index, camera)| {
        let path = root.key("kit_sheet").key("cameras").index(index);
        (path.key("name"), &camera.name)
    });
    let mut problems = ValidationError::new();
    for (path, name) in std::iter::once((root.key("slug"), &manifest.slug)).chain(cameras) {
        if let Some(why) = files::unfit(name) {
            let message = format!("'{name}' cannot name a file, and pictures need it to: {why}");
            problems.push(Diagnostic::new(MANIFEST, path, "bad-name", message));
        }
    }
    let image = &manifest.atlas.image;
    if files::leads_outside(image) {
        let message =
            format!("'{image}' leads out of the export's folder: build the project again");
        let path = root.key("atlas").key("image");
        problems.push(Diagnostic::new(
            MANIFEST,
            path,
            "path-outside-export",
            message,
        ));
    }
    problems.into_result(())
}

/// When somebody edited an overlay, if anybody did.
fn edited(overlay: &Path) -> Result<Option<SystemTime>, FusioError> {
    let read = || {
        let svg = fs::read(overlay)?;
        let is_edited = overlay::is_edited(&String::from_utf8_lossy(&svg));
        let edited = is_edited.then(|| fs::metadata(overlay)?.modified());
        edited.transpose()
    };
    match read() {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        read => read.map_err(|error| FusioError::io(overlay, error)),
    }
}

/// A word of a command line, in quotes if it needs them.
fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "-_./".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// Put an overlay of the same size over a picture and write the result as a PNG: 8 bits a channel,
/// sRGB, opaque.
///
/// The colours are mixed as they are encoded, like image editors do, and each value is rounded
/// once.
pub fn compose(mut under: Picture, over: &Pixmap, file: impl Write) -> Result<(), FusioError> {
    let [width, height] = under.size_px();
    if [over.width(), over.height()] != [width, height] {
        return Err(FusioError::runtime(format!(
            "an overlay of {} x {} px does not fit a picture of {width} x {height} px",
            over.width(),
            over.height()
        )));
    }
    let failed =
        |error: png::EncodingError| FusioError::runtime(format!("could not write a PNG: {error}"));
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().map_err(failed)?;
    let mut writer = writer.stream_writer().map_err(failed)?;
    let mut pixels = vec![[0; 3]; width as usize];
    let mut row = vec![0; 3 * width as usize];
    for over in over.pixels().chunks_exact(width as usize) {
        under.read_row(&mut pixels)?;
        let (row, _) = row.as_chunks_mut::<3>();
        for ((mixed, under), over) in row.iter_mut().zip(&pixels).zip(over) {
            *mixed = mix(*under, *over);
        }
        writer
            .write_all(row.as_flattened())
            .map_err(|error| failed(error.into()))?;
    }
    writer.finish().map_err(failed)
}

/// A pixel over another. What it covers of it is taken away, and its own colour, which is its share
/// already, is added.
fn mix(under: [u16; 3], over: PremultipliedColorU8) -> [u8; 3] {
    /// Both colours are counted in 65535ths of 255ths.
    const WHOLE: u32 = 65535;
    let bare = 255 - u32::from(over.alpha());
    let added = [over.red(), over.green(), over.blue()];
    std::array::from_fn(|channel| {
        let sum = u32::from(under[channel]) * bare + u32::from(added[channel]) * WHOLE;
        ((sum + WHOLE / 2) / WHOLE) as u8
    })
}
