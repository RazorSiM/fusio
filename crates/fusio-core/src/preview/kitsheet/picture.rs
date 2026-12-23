//! Reading a picture row by row, every value of it exactly.

use std::fs::File;
use std::io::{BufReader, ErrorKind};
use std::path::{Path, PathBuf};

use png::{BitDepth, ColorType, Decoder, DecodingError, Reader, Transformations};

use crate::FusioError;

/// A PNG file, read from the top.
///
/// Its values are those in the file, whatever colour space the file claims for them. All are
/// 16-bit: an 8-bit file's are times 257, which takes 255 to 65535. Alpha is left out, and a grey
/// is three equal values.
pub struct Picture {
    path: PathBuf,
    reader: Reader<BufReader<File>>,
    /// The bytes of a row as the file has them.
    row: Vec<u8>,
}

impl Picture {
    pub fn open(path: &Path) -> Result<Self, FusioError> {
        let failed = |error| failure(path, error);
        let file = File::open(path).map_err(|error| FusioError::io(path, error))?;
        let mut decoder = Decoder::new(BufReader::new(file));
        // Palettes and greys of less than 8 bits become plain 8-bit values.
        decoder.set_transformations(Transformations::EXPAND);
        let reader = decoder.read_info().map_err(failed)?;
        if reader.info().interlaced {
            return Err(FusioError::runtime(format!(
                "{}: an interlaced PNG: save it without interlacing",
                path.display()
            )));
        }
        let bytes = reader.output_line_size(reader.info().width);
        let bytes = bytes.ok_or_else(|| failed(DecodingError::LimitsExceeded))?;
        Ok(Self {
            path: path.to_owned(),
            reader,
            row: vec![0; bytes],
        })
    }

    /// Its width and height, in pixels.
    #[must_use]
    pub fn size_px(&self) -> [u32; 2] {
        self.reader.info().size().into()
    }

    /// Read the next row: red, green and blue of as many pixels as the picture is wide. There are
    /// as many rows as it is high.
    pub fn read_row(&mut self, pixels: &mut [[u16; 3]]) -> Result<(), FusioError> {
        let read = self.reader.read_row(&mut self.row);
        let read = read.map_err(|error| failure(&self.path, error))?;
        debug_assert!(read.is_some(), "a row after the last");
        let (colour, depth) = self.reader.output_color_type();
        match depth {
            BitDepth::Sixteen => unpack(&self.row, colour, pixels, u16::from_be_bytes),
            _ => unpack(&self.row, colour, pixels, |[value]| u16::from(value) * 257),
        }
        Ok(())
    }
}

/// Take a row's bytes apart into red, green and blue. A value is `N` bytes of them.
fn unpack<const N: usize>(
    row: &[u8],
    colour: ColorType,
    pixels: &mut [[u16; 3]],
    value: impl Fn([u8; N]) -> u16,
) {
    // Grey comes first and alpha last.
    let places = if colour.samples() < 3 {
        [0; 3]
    } else {
        [0, 1, 2]
    };
    let (values, _) = row.as_chunks::<N>();
    for (pixel, values) in pixels.iter_mut().zip(values.chunks_exact(colour.samples())) {
        *pixel = places.map(|place| value(values[place]));
    }
}

fn failure(path: &Path, error: DecodingError) -> FusioError {
    match error {
        DecodingError::IoError(error) if error.kind() != ErrorKind::UnexpectedEof => {
            FusioError::io(path, error)
        }
        error => FusioError::runtime(format!("{}: not a readable PNG: {error}", path.display())),
    }
}
