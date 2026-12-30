//! Kit sheets for sharing online, as WebP and AVIF.
//!
//! WebP is lossless and AVIF nearly so, with 10 bits a channel and full colour resolution: stronger
//! compression smooths the plastic's grain away. The AVIF encoder is libavif's `avifenc`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process;

use image_webp::{ColorType, WebPEncoder};
use rayon::prelude::*;
use serde::Serialize;

use super::kitsheet::{KitSheets, Picture, Quality};
use crate::process::quiet;
use crate::registry::registry;
use crate::schema::KitCamera;
use crate::{Diagnostic, FusioError, ValidationError, files};

registry! {
    /// A file format for the web.
    pub enum WebFormat ("web format") {
        /// Lossless, 8 bits a channel.
        Webp = "webp",
        /// Nearly lossless, 10 bits a channel.
        Avif = "avif",
    }
}

const AVIFENC: &str = "avifenc";

/// 10 bits, a chroma value for each pixel, close to lossless, slow but not the slowest, and the
/// sRGB colour space by its numbers (BT.709 primaries, sRGB curve, BT.601 matrix, full range).
const AVIF_SETTINGS: [&str; 14] = [
    "--depth",
    "10",
    "--yuv",
    "444",
    "--qcolor",
    "97",
    "--speed",
    "4",
    "--range",
    "full",
    "--cicp",
    "1/13/6",
    "--ignore-exif",
    "--ignore-xmp",
];

/// What an export for the web did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WebFiles {
    /// The files written.
    pub written: Vec<PathBuf>,
    /// Those that are newer than their kit sheet.
    pub skipped: Vec<PathBuf>,
}

/// A file to write.
struct Job {
    sheet: PathBuf,
    out: PathBuf,
    format: WebFormat,
}

impl KitSheets {
    /// A camera's final kit sheet in a format for the web.
    #[must_use]
    pub fn web(&self, camera: &KitCamera, format: WebFormat) -> PathBuf {
        self.file(&format!("web/{}.{format}", self.stem(camera)))
    }

    /// Write the final kit sheets of some cameras in every format, all at the same time. Files that
    /// are newer than their kit sheet are left as they are.
    ///
    /// Without `avifenc` the other files are still written before the error.
    pub fn export_for_web(&self, cameras: &[&KitCamera]) -> Result<WebFiles, FusioError> {
        let mut problems = ValidationError::new();
        for camera in cameras {
            let sheet = self.sheet(camera, Quality::Final);
            if !sheet.is_file() {
                let render = if self.render(camera, Quality::Final).is_file() {
                    String::new()
                } else {
                    let command = self.command("blender render", camera);
                    format!("`{command} --preset final` and then ")
                };
                let message = format!(
                    "camera '{}' has no final kit sheet: run {render}`{}`",
                    camera.name,
                    self.command("sheet", camera)
                );
                let file = sheet.display().to_string();
                problems.push(Diagnostic::new(file, "", "missing-sheet", message));
            }
        }
        problems.into_result(())?;

        // The WebP files are first, and so are their errors: that of a missing `avifenc` only comes
        // when they are all there.
        let jobs = WebFormat::ALL.iter().flat_map(|&format| {
            cameras.iter().map(move |camera| Job {
                sheet: self.sheet(camera, Quality::Final),
                out: self.web(camera, format),
                format,
            })
        });
        let (done, jobs): (Vec<Job>, Vec<Job>) = jobs.partition(Job::is_done);
        // Each encoder gets its share of the processor.
        let encoders = jobs.iter().filter(|job| job.format == WebFormat::Avif);
        let threads = (rayon::current_num_threads() / encoders.count().max(1)).max(1);
        let results: Vec<_> = jobs.par_iter().map(|job| job.run(threads)).collect();
        // Only now, so that one that fails does not keep the others from being written.
        results.into_iter().collect::<Result<(), _>>()?;
        Ok(WebFiles {
            written: jobs.into_iter().map(|job| job.out).collect(),
            skipped: done.into_iter().map(|job| job.out).collect(),
        })
    }
}

impl Job {
    /// Whether the file is there and not older than the sheet.
    fn is_done(&self) -> bool {
        let modified = |path| fs::metadata(path).and_then(|file| file.modified());
        match (modified(&self.out), modified(&self.sheet)) {
            (Ok(out), Ok(sheet)) => out >= sheet,
            _ => false,
        }
    }

    fn run(&self, threads: usize) -> Result<(), FusioError> {
        match self.format {
            WebFormat::Webp => files::save(&self.out, &webp(Picture::open(&self.sheet)?)?),
            WebFormat::Avif => avif(&self.sheet, &self.out, threads),
        }
    }
}

/// A picture as a lossless WebP file with 8 bits a channel.
pub fn webp(mut picture: Picture) -> Result<Vec<u8>, FusioError> {
    let [width, height] = picture.size_px();
    let mut row = vec![[0; 3]; width as usize];
    let mut pixels = Vec::with_capacity(3 * row.len() * height as usize);
    for _ in 0..height {
        picture.read_row(&mut row)?;
        let values = row.as_flattened().iter();
        pixels.extend(values.map(|value| ((u32::from(*value) + 128) / 257) as u8));
    }
    let mut file = Vec::new();
    WebPEncoder::new(&mut file)
        .encode(&pixels, width, height, ColorType::Rgb8)
        .map_err(|error| FusioError::runtime(format!("could not encode a WebP: {error}")))?;
    Ok(file)
}

/// Encode a PNG file as AVIF, on so many threads.
fn avif(png: &Path, out: &Path, threads: usize) -> Result<(), FusioError> {
    let io = |error| FusioError::io(out, error);
    fs::create_dir_all(out.parent().unwrap_or(Path::new(""))).map_err(io)?;
    // It takes the file's name only when all of it is there.
    let beside = out.with_extension(format!("{}.tmp.avif", process::id()));
    let encoded = quiet(AVIFENC)
        .args(AVIF_SETTINGS)
        .args(["--jobs", &threads.to_string()])
        .arg("--")
        .args([png, &beside])
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => FusioError::runtime(format!(
                "no AVIF files were written, as `{AVIFENC}` is not installed; the WebP files are \
                 there. It comes with libavif: run in the project's devenv (`devenv shell`), or \
                 install `libavif` (on Debian and Ubuntu `libavif-bin`)"
            )),
            _ => FusioError::runtime(format!("could not run {AVIFENC}: {error}")),
        })?;
    if encoded.status.success() {
        return fs::rename(&beside, out).map_err(io);
    }
    // It may not even exist.
    let _ = fs::remove_file(&beside);
    Err(FusioError::runtime(format!(
        "{AVIFENC} could not encode {}: {}",
        png.display(),
        String::from_utf8_lossy(&encoded.stderr).trim()
    )))
}
