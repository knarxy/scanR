//! Turns the byte stream of a scanner into a page file and a small preview, without ever holding the full image.

use crate::jpeg::Encoder;
use crate::page::{Area, BilevelWriter, Format, PageImage, SCAN_QUALITY};
use crate::sane::{Frame, Parameters};
use crate::{Error, Result};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The preview is reduced by a whole number until it is at most this high.
const PREVIEW_HEIGHT: u32 = 1300;

/// The page as far as it has been scanned, small enough to be drawn at any time.
#[derive(Default)]
pub struct Preview {
    pub width: u32,
    pub height: u32,
    /// 32 bits per pixel, `0xAARRGGBB`. Rows that are still missing are transparent.
    pub pixels: Vec<u32>,
    pub rows: u32,
}

pub type SharedPreview = Arc<Mutex<Preview>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Gray8,
    Rgb8,
    Gray16,
    Rgb16,
    Bits,
}

// Only one of these exists at a time, so its size does not matter.
#[allow(clippy::large_enum_variant)]
enum Writer {
    Jpeg(Encoder),
    Bilevel(BilevelWriter),
}

pub struct Target {
    pub path_without_extension: PathBuf,
    pub dpi: u32,
    /// Used when the scanner cannot tell the page length in advance.
    pub fallback_height: u32,
    /// Store one bit per pixel, even if the scanner delivers shades of gray.
    pub bilevel: bool,
    pub brightness: i32,
    pub contrast: i32,
}

pub struct Pipeline {
    input: Input,
    bytes_per_line: usize,
    /// A row whose end has not arrived yet.
    partial: Vec<u8>,
    row: Vec<u8>,
    bits: Vec<u8>,
    tone: Option<Box<[u8; 256]>>,
    writer: Writer,
    scaler: Scaler,
    image: PageImage,
    rows: u32,
}

impl Pipeline {
    pub fn new(params: &Parameters, target: Target, preview: SharedPreview) -> Result<Self> {
        let input = match (params.frame, params.depth) {
            (Frame::Gray, 1) => Input::Bits,
            (Frame::Gray, 8) => Input::Gray8,
            (Frame::Gray, 16) => Input::Gray16,
            (Frame::Rgb, 8) => Input::Rgb8,
            (Frame::Rgb, 16) => Input::Rgb16,
            (frame, depth) => return Err(Error::Unsupported(format!("{frame:?}, {depth} bit"))),
        };
        let width = params.pixels_per_line;
        let needed = match input {
            Input::Bits => (width as usize).div_ceil(8),
            Input::Gray8 => width as usize,
            Input::Gray16 => width as usize * 2,
            Input::Rgb8 => width as usize * 3,
            Input::Rgb16 => width as usize * 6,
        };
        if params.bytes_per_line < needed {
            return Err(Error::Scanner("the scanner reports rows that are too short".into()));
        }
        let height = params.lines.unwrap_or(target.fallback_height).max(1);
        let components = if matches!(input, Input::Rgb8 | Input::Rgb16) { 3 } else { 1 };
        let bilevel = input == Input::Bits || (target.bilevel && components == 1);
        let format = if bilevel { Format::Bilevel } else { Format::Jpeg { components } };
        let mut path = target.path_without_extension;
        path.set_extension(if bilevel { "png" } else { "jpg" });
        let writer = if bilevel {
            Writer::Bilevel(BilevelWriter::create(&path, width, height, target.dpi)?)
        } else {
            Writer::Jpeg(Encoder::create(&path, width, height, components, SCAN_QUALITY, target.dpi)?)
        };
        Ok(Self {
            input,
            bytes_per_line: params.bytes_per_line,
            partial: Vec::with_capacity(params.bytes_per_line),
            row: vec![0; width as usize * components as usize],
            bits: vec![0; if bilevel { (width as usize).div_ceil(8) } else { 0 }],
            tone: tone_curve(target.brightness, target.contrast),
            writer,
            scaler: Scaler::new(width, height, components as usize, preview),
            image: PageImage { path, width, height, dpi: target.dpi, format },
            rows: 0,
        })
    }

    pub fn progress(&self) -> f64 {
        f64::from(self.rows) / f64::from(self.image.height)
    }

    /// Accepts the next bytes in whatever portions the scanner delivers them.
    pub fn push(&mut self, mut data: &[u8]) -> Result<()> {
        if !self.partial.is_empty() {
            let missing = self.bytes_per_line - self.partial.len();
            let (head, rest) = data.split_at(missing.min(data.len()));
            self.partial.extend_from_slice(head);
            data = rest;
            if self.partial.len() < self.bytes_per_line {
                return Ok(());
            }
            let row = std::mem::take(&mut self.partial);
            let result = self.process(&row);
            self.partial = row;
            self.partial.clear();
            result?;
        }
        let mut rows = data.chunks_exact(self.bytes_per_line);
        for row in &mut rows {
            self.process(row)?;
        }
        self.partial.extend_from_slice(rows.remainder());
        Ok(())
    }

    fn process(&mut self, raw: &[u8]) -> Result<()> {
        if self.rows == self.image.height {
            return Ok(()); // A few devices send more rows than announced.
        }
        match self.input {
            Input::Gray8 | Input::Rgb8 => {
                let len = self.row.len();
                self.row.copy_from_slice(&raw[..len]);
            }
            Input::Gray16 | Input::Rgb16 => {
                for (out, sample) in self.row.iter_mut().zip(raw.as_chunks::<2>().0) {
                    *out = (u16::from_ne_bytes(*sample) >> 8) as u8;
                }
            }
            Input::Bits => {
                for (x, out) in self.row.iter_mut().enumerate() {
                    *out = if raw[x / 8] & (0x80 >> (x % 8)) != 0 { 0 } else { 255 };
                }
            }
        }
        if let (Some(tone), true) = (&self.tone, self.input != Input::Bits) {
            for value in &mut self.row {
                *value = tone[*value as usize];
            }
        }
        self.emit()
    }

    /// Stores the prepared row and adds it to the preview.
    fn emit(&mut self) -> Result<()> {
        match &mut self.writer {
            Writer::Jpeg(encoder) => encoder.write_rows(&self.row)?,
            Writer::Bilevel(png) => {
                self.bits.fill(0);
                for (x, value) in self.row.iter_mut().enumerate() {
                    if *value >= 128 {
                        self.bits[x / 8] |= 0x80 >> (x % 8);
                        *value = 255;
                    } else {
                        *value = 0;
                    }
                }
                png.write_row(&self.bits)?;
            }
        }
        self.scaler.add(&self.row);
        self.rows += 1;
        Ok(())
    }

    /// Completes the page. If fewer rows arrived than announced, the page is cut to what is there.
    pub fn finish(mut self) -> Result<PageImage> {
        let rows = self.rows;
        if rows == 0 {
            return Err(Error::Scanner("the scanner sent no image".into()));
        }
        if rows < self.image.height {
            self.row.fill(255);
            while self.rows < self.image.height {
                self.emit()?;
            }
        }
        match self.writer {
            Writer::Jpeg(encoder) => encoder.finish()?,
            Writer::Bilevel(png) => png.finish()?,
        }
        if rows == self.image.height {
            return Ok(self.image);
        }
        let whole = self.image;
        let mut name = whole.path.file_stem().unwrap_or_default().to_owned();
        name.push("-cut.");
        name.push(whole.extension());
        let cut = whole.crop(Area { x: 0, y: 0, width: whole.width, height: rows }, &whole.path.with_file_name(name))?;
        std::fs::remove_file(&whole.path)?;
        Ok(cut)
    }

    /// Removes the unfinished file after an error or when the scan was cancelled.
    pub fn discard(self) {
        let path = self.image.path.clone();
        drop(self);
        let _ = std::fs::remove_file(path);
    }
}

/// Brightness and contrast, both from -100 to 100, as a lookup table.
fn tone_curve(brightness: i32, contrast: i32) -> Option<Box<[u8; 256]>> {
    if brightness == 0 && contrast == 0 {
        return None;
    }
    let contrast = f64::from(contrast.clamp(-100, 100));
    let slope = if contrast > 0.0 { 1.0 + contrast / 50.0 } else { 1.0 + contrast / 125.0 };
    let shift = f64::from(brightness.clamp(-100, 100)) * 1.27;
    let mut table = Box::new([0u8; 256]);
    for (value, out) in table.iter_mut().enumerate() {
        *out = ((value as f64 - 127.5) * slope + 127.5 + shift).round().clamp(0.0, 255.0) as u8;
    }
    Some(table)
}

/// Averages blocks of pixels into the preview.
struct Scaler {
    preview: SharedPreview,
    factor: usize,
    components: usize,
    width: usize,
    sums: Vec<u32>,
    collected: usize,
    line: Vec<u32>,
}

impl Scaler {
    fn new(width: u32, height: u32, components: usize, preview: SharedPreview) -> Self {
        let factor = height.div_ceil(PREVIEW_HEIGHT).max(1).min(width);
        let (w, h) = (width / factor, (height / factor).max(1));
        {
            let mut p = preview.lock().unwrap();
            p.width = w;
            p.height = h;
            p.rows = 0;
            p.pixels.clear();
            p.pixels.resize(w as usize * h as usize, 0);
        }
        Self {
            preview,
            factor: factor as usize,
            components,
            width: w as usize,
            sums: vec![0; w as usize * components],
            collected: 0,
            line: vec![0; w as usize],
        }
    }

    fn add(&mut self, row: &[u8]) {
        let (factor, components) = (self.factor, self.components);
        if components == 3 {
            for (sums, block) in self.sums.as_chunks_mut::<3>().0.iter_mut().zip(row.chunks_exact(3 * factor)) {
                for pixel in block.as_chunks::<3>().0 {
                    sums[0] += u32::from(pixel[0]);
                    sums[1] += u32::from(pixel[1]);
                    sums[2] += u32::from(pixel[2]);
                }
            }
        } else {
            for (sum, block) in self.sums.iter_mut().zip(row.chunks_exact(factor)) {
                *sum += block.iter().map(|&v| u32::from(v)).sum::<u32>();
            }
        }
        self.collected += 1;
        if self.collected < factor {
            return;
        }
        let area = (factor * factor) as u32;
        for (x, out) in self.line.iter_mut().enumerate() {
            let channel = |c: usize| self.sums[x * components + c] / area;
            let (r, g, b) = if components == 3 { (channel(0), channel(1), channel(2)) } else { (channel(0), channel(0), channel(0)) };
            *out = 0xff00_0000 | r << 16 | g << 8 | b;
        }
        self.sums.fill(0);
        self.collected = 0;
        let mut preview = self.preview.lock().unwrap();
        if preview.rows < preview.height {
            let from = preview.rows as usize * self.width;
            preview.pixels[from..from + self.width].copy_from_slice(&self.line);
            preview.rows += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jpeg::Decoder;

    fn params(frame: Frame, depth: u8, width: u32, lines: Option<u32>) -> Parameters {
        let per_pixel = if frame == Frame::Rgb { 3 } else { 1 };
        // Two bytes of padding, as some scanners send them.
        let bytes_per_line = (width as usize * per_pixel * depth as usize).div_ceil(8) + 2;
        Parameters { frame, bytes_per_line, pixels_per_line: width, lines, depth }
    }

    fn target(name: &str, bilevel: bool) -> Target {
        let dir = std::env::temp_dir().join(format!("scanr-pipeline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Target { path_without_extension: dir.join(name), dpi: 100, fallback_height: 90, bilevel, brightness: 0, contrast: 0 }
    }

    fn run(p: &Parameters, t: Target, rows: u32, value: u8, portion: usize) -> (PageImage, SharedPreview) {
        let preview = SharedPreview::default();
        let mut pipeline = Pipeline::new(p, t, preview.clone()).unwrap();
        let data = vec![value; p.bytes_per_line * rows as usize];
        for part in data.chunks(portion) {
            pipeline.push(part).unwrap();
        }
        (pipeline.finish().unwrap(), preview)
    }

    #[test]
    fn colour_page_arrives_complete_in_odd_portions() {
        let p = params(Frame::Rgb, 8, 50, Some(80));
        let (page, preview) = run(&p, target("odd", false), 80, 200, 37);
        assert_eq!((page.width, page.height, page.format), (50, 80, Format::Jpeg { components: 3 }));
        let mut decoder = Decoder::open(&page.path, 1, false).unwrap();
        let mut row = vec![0; decoder.stride()];
        let mut count = 0;
        while decoder.read_row(&mut row).unwrap() {
            assert!(row.iter().all(|v| v.abs_diff(200) < 4));
            count += 1;
        }
        assert_eq!(count, 80);
        let preview = preview.lock().unwrap();
        assert_eq!((preview.width, preview.height, preview.rows), (50, 80, 80));
        assert_eq!(preview.pixels[0], 0xffc8_c8c8);
    }

    #[test]
    fn sixteen_bit_samples_keep_their_high_byte() {
        let p = params(Frame::Gray, 16, 16, Some(16));
        let (page, _) = run(&p, target("deep", false), 16, 0x80, 64);
        let mut decoder = Decoder::open(&page.path, 1, false).unwrap();
        let mut row = vec![0; decoder.stride()];
        decoder.read_row(&mut row).unwrap();
        assert!(row[0].abs_diff(0x80) < 3);
    }

    #[test]
    fn unknown_length_is_cut_to_the_received_rows() {
        let p = params(Frame::Gray, 8, 40, None);
        let (page, _) = run(&p, target("open", false), 33, 10, 100);
        assert_eq!(page.height, 33);
        assert_eq!(Decoder::open(&page.path, 1, true).unwrap().height, 33);
    }

    #[test]
    fn surplus_rows_are_ignored() {
        let p = params(Frame::Gray, 8, 40, Some(20));
        assert_eq!(run(&p, target("surplus", false), 25, 10, 100).0.height, 20);
    }

    #[test]
    fn black_and_white_uses_one_bit() {
        // In SANE a set bit means black.
        let p = params(Frame::Gray, 1, 13, Some(9));
        let (page, _) = run(&p, target("bits", false), 9, 0xff, 5);
        assert_eq!(page.format, Format::Bilevel);
        let gray = page.load_gray(Default::default(), 300).unwrap();
        assert!(gray.pixels.iter().all(|&v| v == 0));

        let p = params(Frame::Gray, 8, 13, Some(9));
        let (page, _) = run(&p, target("threshold", true), 9, 0xf0, 5);
        assert_eq!(page.format, Format::Bilevel);
        assert!(page.load_gray(Default::default(), 300).unwrap().pixels.iter().all(|&v| v == 255));
    }

    #[test]
    fn three_pass_scanners_are_refused_politely() {
        let p = params(Frame::SingleColor, 8, 10, Some(10));
        assert!(matches!(Pipeline::new(&p, target("three", false), SharedPreview::default()), Err(Error::Unsupported(_))));
    }

    #[test]
    fn neutral_tone_changes_nothing() {
        assert!(tone_curve(0, 0).is_none());
        let brighter = tone_curve(50, 0).unwrap();
        assert!(brighter[100] > 100 && brighter[255] == 255);
        let contrast = tone_curve(0, 60).unwrap();
        assert!(contrast[60] < 60 && contrast[200] > 200);
    }
}
