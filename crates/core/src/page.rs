//! Scanned pages on disk and the few image operations scanR performs on them.
//!
//! All operations work row by row, so their memory use does not depend on the scan resolution.

use crate::jpeg::{Decoder, Encoder};
use crate::{Error, Result};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

/// Quality used for scans. High enough that re-reading the page shows no visible loss.
pub const SCAN_QUALITY: u8 = 90;
const REDUCED_QUALITY: u8 = 65;
pub const REDUCED_DPI: u32 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Baseline JPEG with one (gray) or three (colour) components.
    Jpeg { components: u8 },
    /// PNG with one bit per pixel, for black and white scans.
    Bilevel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageImage {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub format: Format,
}

/// Clockwise rotation applied when a page is shown or exported. The image file itself stays as scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rotation {
    #[default]
    None,
    Right,
    Half,
    Left,
}

impl Rotation {
    pub fn from_degrees(degrees: i32) -> Self {
        match degrees.rem_euclid(360) / 90 {
            1 => Rotation::Right,
            2 => Rotation::Half,
            3 => Rotation::Left,
            _ => Rotation::None,
        }
    }

    pub fn degrees(self) -> i32 {
        self as i32 * 90
    }

    pub fn swaps_sides(self) -> bool {
        matches!(self, Rotation::Right | Rotation::Left)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Translates a selection made on the rotated page, given as fractions of its size, to pixels of the stored image.
pub fn area_on_image(image: &PageImage, rotation: Rotation, x: f64, y: f64, width: f64, height: f64) -> Area {
    let (x, y, w, h) = match rotation {
        Rotation::None => (x, y, width, height),
        Rotation::Right => (y, 1.0 - x - width, height, width),
        Rotation::Half => (1.0 - x - width, 1.0 - y - height, width, height),
        Rotation::Left => (1.0 - y - height, x, height, width),
    };
    let span = |start: f64, len: f64, max: u32| {
        let from = (start * f64::from(max)).round().clamp(0.0, f64::from(max - 1)) as u32;
        let to = ((start + len) * f64::from(max)).round().clamp(f64::from(from + 1), f64::from(max)) as u32;
        (from, to - from)
    };
    let (x, width) = span(x, w, image.width);
    let (y, height) = span(y, h, image.height);
    Area { x, y, width, height }
}

/// Writes black and white images as PNG. A set bit is white.
pub struct BilevelWriter {
    stream: png::StreamWriter<'static, BufWriter<File>>,
}

fn png_error(e: png::EncodingError) -> Error {
    Error::Image(e.to_string())
}

impl BilevelWriter {
    pub fn create(path: &Path, width: u32, height: u32, dpi: u32) -> Result<Self> {
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::One);
        let per_metre = (f64::from(dpi) / 0.0254).round() as u32;
        encoder.set_pixel_dims(Some(png::PixelDimensions { xppu: per_metre, yppu: per_metre, unit: png::Unit::Meter }));
        let stream = encoder.write_header().and_then(png::Writer::into_stream_writer).map_err(png_error)?;
        Ok(Self { stream })
    }

    pub fn write_row(&mut self, row: &[u8]) -> Result<()> {
        Ok(self.stream.write_all(row)?)
    }

    pub fn finish(self) -> Result<()> {
        self.stream.finish().map_err(png_error)
    }
}

type BilevelReader = png::Reader<BufReader<File>>;

fn open_bilevel(path: &Path) -> Result<BilevelReader> {
    png::Decoder::new(BufReader::new(File::open(path)?)).read_info().map_err(|e| Error::Image(e.to_string()))
}

fn next_bilevel_row(reader: &mut BilevelReader) -> Result<&[u8]> {
    match reader.next_row() {
        Ok(Some(row)) => Ok(row.data()),
        Ok(None) => Err(Error::Image("the image ends early".into())),
        Err(e) => Err(Error::Image(e.to_string())),
    }
}

/// An 8-bit grayscale image in memory, only used to hand a page to the text recognition.
pub struct Gray {
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub pixels: Vec<u8>,
}

impl PageImage {
    pub fn extension(&self) -> &'static str {
        match self.format {
            Format::Jpeg { .. } => "jpg",
            Format::Bilevel => "png",
        }
    }

    /// Page size in PDF points (1/72 inch), before rotation.
    pub fn size_in_points(&self) -> (f64, f64) {
        let scale = 72.0 / f64::from(self.dpi);
        (f64::from(self.width) * scale, f64::from(self.height) * scale)
    }

    /// Copies `area` into a new file.
    pub fn crop(&self, area: Area, target: &Path) -> Result<PageImage> {
        if area.width == 0 || area.height == 0 || area.x + area.width > self.width || area.y + area.height > self.height {
            return Err(Error::Image("the selection lies outside the page".into()));
        }
        match self.format {
            Format::Jpeg { components } => {
                let mut source = Decoder::open(&self.path, 1, components == 1)?;
                let mut out = Encoder::create(target, area.width, area.height, components, SCAN_QUALITY, self.dpi)?;
                let mut row = vec![0; source.stride()];
                let (from, len) = (area.x as usize * components as usize, area.width as usize * components as usize);
                for y in 0..area.y + area.height {
                    if !source.read_row(&mut row)? {
                        return Err(Error::Image("the image ends early".into()));
                    }
                    if y >= area.y {
                        out.write_rows(&row[from..from + len])?;
                    }
                }
                out.finish()?;
            }
            Format::Bilevel => {
                let mut source = open_bilevel(&self.path)?;
                let mut out = BilevelWriter::create(target, area.width, area.height, self.dpi)?;
                let mut cut = vec![0u8; area.width.div_ceil(8) as usize];
                for y in 0..area.y + area.height {
                    let row = next_bilevel_row(&mut source)?;
                    if y < area.y {
                        continue;
                    }
                    cut.fill(0);
                    for i in 0..area.width as usize {
                        let bit = area.x as usize + i;
                        if row[bit / 8] & (0x80 >> (bit % 8)) != 0 {
                            cut[i / 8] |= 0x80 >> (i % 8);
                        }
                    }
                    out.write_row(&cut)?;
                }
                out.finish()?;
            }
        }
        Ok(PageImage { path: target.into(), width: area.width, height: area.height, ..self.clone() })
    }

    /// Writes a smaller version for e-mail: about 150 dpi with stronger compression.
    /// Black and white pages are tiny already and are returned unchanged.
    pub fn reduce(&self, target: &Path) -> Result<PageImage> {
        let Format::Jpeg { components } = self.format else { return Ok(self.clone()) };
        let denominator = [8, 4, 2].into_iter().find(|d| self.dpi / d >= REDUCED_DPI).unwrap_or(1);
        let mut source = Decoder::open(&self.path, denominator as u8, components == 1)?;
        // Rounding in the decoder must not change the physical page size noticeably.
        let dpi = self.dpi / denominator;
        let mut out = Encoder::create(target, source.width, source.height, components, REDUCED_QUALITY, dpi)?;
        let mut row = vec![0; source.stride()];
        while source.read_row(&mut row)? {
            out.write_rows(&row)?;
        }
        out.finish()?;
        Ok(PageImage { path: target.into(), width: source.width, height: source.height, dpi, format: self.format })
    }

    /// Loads the page upright in grayscale. Resolutions above `max_dpi` are halved until they fit.
    pub fn load_gray(&self, rotation: Rotation, max_dpi: u32) -> Result<Gray> {
        let (width, height, dpi, pixels) = match self.format {
            Format::Jpeg { .. } => {
                let denominator = [1, 2, 4, 8].into_iter().find(|d| self.dpi / d <= max_dpi).unwrap_or(8);
                let mut source = Decoder::open(&self.path, denominator as u8, true)?;
                let (w, h) = (source.width as usize, source.height as usize);
                let mut pixels = vec![0u8; w * h];
                for row in pixels.chunks_exact_mut(w) {
                    source.read_row(row)?;
                }
                (w, h, self.dpi / denominator, pixels)
            }
            Format::Bilevel => {
                let mut source = open_bilevel(&self.path)?;
                let (w, h) = (self.width as usize, self.height as usize);
                let mut pixels = vec![0u8; w * h];
                for out in pixels.chunks_exact_mut(w) {
                    let row = next_bilevel_row(&mut source)?;
                    for (x, p) in out.iter_mut().enumerate() {
                        *p = if row[x / 8] & (0x80 >> (x % 8)) != 0 { 255 } else { 0 };
                    }
                }
                (w, h, self.dpi, pixels)
            }
        };
        let (width, height, pixels) = rotate(width, height, pixels, rotation);
        Ok(Gray { width: width as u32, height: height as u32, dpi, pixels })
    }
}

fn rotate(w: usize, h: usize, pixels: Vec<u8>, rotation: Rotation) -> (usize, usize, Vec<u8>) {
    match rotation {
        Rotation::None => (w, h, pixels),
        Rotation::Half => (w, h, pixels.into_iter().rev().collect()),
        Rotation::Right => {
            let mut out = vec![0; pixels.len()];
            for (y, row) in pixels.chunks_exact(w).enumerate() {
                for (x, &p) in row.iter().enumerate() {
                    out[x * h + (h - 1 - y)] = p;
                }
            }
            (h, w, out)
        }
        Rotation::Left => {
            let mut out = vec![0; pixels.len()];
            for (y, row) in pixels.chunks_exact(w).enumerate() {
                for (x, &p) in row.iter().enumerate() {
                    out[(w - 1 - x) * h + y] = p;
                }
            }
            (h, w, out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32) -> PageImage {
        PageImage { path: PathBuf::new(), width, height, dpi: 300, format: Format::Bilevel }
    }

    #[test]
    fn selections_follow_the_rotation() {
        // The top left quarter-by-half of the page as the user sees it.
        let at = |r| area_on_image(&image(400, 800), r, 0.0, 0.0, 0.25, 0.5);
        assert_eq!(at(Rotation::None), Area { x: 0, y: 0, width: 100, height: 400 });
        assert_eq!(at(Rotation::Right), Area { x: 0, y: 600, width: 200, height: 200 });
        assert_eq!(at(Rotation::Half), Area { x: 300, y: 400, width: 100, height: 400 });
        assert_eq!(at(Rotation::Left), Area { x: 200, y: 0, width: 200, height: 200 });
    }

    #[test]
    fn selections_never_leave_the_page() {
        let area = area_on_image(&image(100, 100), Rotation::None, 0.999, -0.5, 4.0, 0.2);
        assert!(area.width >= 1 && area.height >= 1);
        assert!(area.x + area.width <= 100 && area.y + area.height <= 100);
    }

    #[test]
    fn rotation_moves_pixels_clockwise() {
        // 1 2 3
        // 4 5 6
        let source = vec![1, 2, 3, 4, 5, 6];
        assert_eq!(rotate(3, 2, source.clone(), Rotation::Right), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(rotate(3, 2, source.clone(), Rotation::Half), (3, 2, vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(rotate(3, 2, source, Rotation::Left), (2, 3, vec![3, 6, 2, 5, 1, 4]));
    }

    #[test]
    fn degrees_wrap_around() {
        assert_eq!(Rotation::from_degrees(-90), Rotation::Left);
        assert_eq!(Rotation::from_degrees(450), Rotation::Right);
        assert_eq!(Rotation::Half.degrees(), 180);
    }
}
