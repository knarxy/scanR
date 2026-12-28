//! A small PDF writer for scanned pages.
//!
//! Images are copied into the PDF exactly as they are stored, without decoding them. Pages go straight to
//! the output, so the size of the document does not matter for memory use.

use crate::page::{Format, PageImage, Rotation};
use crate::{Error, Result};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// A recognised word, placed on the upright page. All values are fractions of the page width or height.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub x: f64,
    pub width: f64,
    /// Top and bottom edge of the text line, so that all words of a line get the same size.
    pub top: f64,
    pub bottom: f64,
}

const CATALOG: usize = 1;
const PAGES: usize = 2;
const FONTS: usize = 3;
const CODES_PER_FONT: usize = 255;

pub struct PdfWriter<W: Write> {
    out: W,
    position: u64,
    /// Byte offset of every object, index 0 is object 1.
    offsets: Vec<u64>,
    pages: Vec<usize>,
    /// Characters of the invisible text layer in the order of their first use.
    characters: Vec<char>,
    codes: HashMap<char, usize>,
}

impl<W: Write> PdfWriter<W> {
    pub fn new(out: W) -> Result<Self> {
        let mut writer = Self { out, position: 0, offsets: vec![0; 3], pages: Vec::new(), characters: Vec::new(), codes: HashMap::new() };
        writer.raw(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(writer)
    }

    fn raw(&mut self, data: &[u8]) -> Result<()> {
        self.out.write_all(data)?;
        self.position += data.len() as u64;
        Ok(())
    }

    fn reserve(&mut self) -> usize {
        self.offsets.push(0);
        self.offsets.len()
    }

    fn object(&mut self, id: usize, body: &str) -> Result<()> {
        self.offsets[id - 1] = self.position;
        self.raw(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes())
    }

    fn stream(&mut self, id: usize, dict: &str, data: &[u8]) -> Result<()> {
        self.offsets[id - 1] = self.position;
        self.raw(format!("{id} 0 obj\n<<{dict}/Length {}>>\nstream\n", data.len()).as_bytes())?;
        self.raw(data)?;
        self.raw(b"\nendstream\nendobj\n")
    }

    fn compressed(&mut self, id: usize, dict: &str, data: &[u8]) -> Result<()> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data)?;
        self.stream(id, &format!("{dict}/Filter/FlateDecode"), &encoder.finish()?)
    }

    pub fn add_page(&mut self, image: &PageImage, rotation: Rotation, words: &[Word]) -> Result<()> {
        let (page, content, picture) = (self.reserve(), self.reserve(), self.reserve());
        self.image(picture, image)?;

        let (w, h) = image.size_in_points();
        let (page_w, page_h) = if rotation.swaps_sides() { (h, w) } else { (w, h) };
        // Rotating the image instead of the page keeps the text layer upright.
        let matrix = match rotation {
            Rotation::None => [w, 0.0, 0.0, h, 0.0, 0.0],
            Rotation::Right => [0.0, -w, h, 0.0, 0.0, w],
            Rotation::Half => [-w, 0.0, 0.0, -h, w, h],
            Rotation::Left => [0.0, w, -h, 0.0, h, 0.0],
        };
        let mut code = String::from("q ");
        for value in matrix {
            write!(code, "{value:.3} ").unwrap();
        }
        code.push_str("cm /I Do Q\n");
        self.text_layer(&mut code, words, page_w, page_h);
        self.compressed(content, "", code.as_bytes())?;
        self.object(
            page,
            &format!(
                "<</Type/Page/Parent {PAGES} 0 R/MediaBox[0 0 {page_w:.3} {page_h:.3}]/Contents {content} 0 R\
                 /Resources<</XObject<</I {picture} 0 R>>/Font {FONTS} 0 R>>>>"
            ),
        )?;
        self.pages.push(page);
        Ok(())
    }

    fn text_layer(&mut self, code: &mut String, words: &[Word], page_w: f64, page_h: f64) {
        if words.is_empty() {
            return;
        }
        code.push_str("BT 3 Tr\n");
        for word in words {
            let count = word.text.chars().count();
            let size = (word.bottom - word.top) * page_h;
            let width = word.width * page_w;
            if count == 0 || size <= 0.0 || width <= 0.0 {
                continue;
            }
            // Every character is half as wide as the font size. Stretching makes the word fit its image.
            let stretch = width / (count as f64 * size * 0.5) * 100.0;
            // The line box includes descenders, the baseline lies about a fifth above its lower edge.
            let baseline = page_h * (1.0 - word.bottom) + size * 0.2;
            write!(code, "{stretch:.2} Tz 1 0 0 1 {:.2} {baseline:.2} Tm ", word.x * page_w).unwrap();
            let mut font = usize::MAX;
            for character in word.text.chars().chain([' ']) {
                let index = self.code_of(character);
                if index / CODES_PER_FONT != font {
                    if font != usize::MAX {
                        code.push_str("> Tj ");
                    }
                    font = index / CODES_PER_FONT;
                    write!(code, "/F{font} {size:.2} Tf <").unwrap();
                }
                write!(code, "{:02X}", index % CODES_PER_FONT + 1).unwrap();
            }
            code.push_str("> Tj\n");
        }
        code.push_str("ET\n");
    }

    fn code_of(&mut self, character: char) -> usize {
        *self.codes.entry(character).or_insert_with(|| {
            self.characters.push(character);
            self.characters.len() - 1
        })
    }

    fn image(&mut self, id: usize, image: &PageImage) -> Result<()> {
        let size = format!("/Type/XObject/Subtype/Image/Width {}/Height {}", image.width, image.height);
        match image.format {
            Format::Jpeg { components } => {
                let mut file = File::open(&image.path)?;
                let length = file.metadata()?.len();
                let space = if components == 3 { "/DeviceRGB" } else { "/DeviceGray" };
                self.offsets[id - 1] = self.position;
                self.raw(
                    format!("{id} 0 obj\n<<{size}/ColorSpace{space}/BitsPerComponent 8/Filter/DCTDecode/Length {length}>>\nstream\n")
                        .as_bytes(),
                )?;
                let copied = std::io::copy(&mut file, &mut self.out)?;
                self.position += copied;
                if copied != length {
                    return Err(Error::Io("a page file changed while it was read".into()));
                }
                self.raw(b"\nendstream\nendobj\n")
            }
            Format::Bilevel => {
                let data = png_data(&image.path)?;
                self.stream(
                    id,
                    &format!(
                        "{size}/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/FlateDecode\
                         /DecodeParms<</Predictor 15/Colors 1/BitsPerComponent 1/Columns {}>>",
                        image.width
                    ),
                    &data,
                )
            }
        }
    }

    /// Writes the font objects. The fonts have empty glyphs, they only carry the meaning of the text layer.
    fn fonts(&mut self) -> Result<()> {
        let characters = std::mem::take(&mut self.characters);
        if characters.is_empty() {
            return self.object(FONTS, "<<>>");
        }
        let (glyph, procs, encoding) = (self.reserve(), self.reserve(), self.reserve());
        self.stream(glyph, "", b"500 0 d0")?;
        let names: Vec<String> = (1..=CODES_PER_FONT).map(|i| format!("/g{i}")).collect();
        let entries: String = names.iter().map(|n| format!("{n} {glyph} 0 R")).collect();
        self.object(procs, &format!("<<{entries}>>"))?;
        self.object(encoding, &format!("<</Type/Encoding/Differences[1 {}]>>", names.concat()))?;
        let mut list = String::new();
        for (number, characters) in characters.chunks(CODES_PER_FONT).enumerate() {
            let (font, map) = (self.reserve(), self.reserve());
            self.compressed(map, "", unicode_map(characters).as_bytes())?;
            let last = characters.len();
            let widths = "500 ".repeat(last);
            self.object(
                font,
                &format!(
                    "<</Type/Font/Subtype/Type3/FontBBox[0 -200 500 800]/FontMatrix[.001 0 0 .001 0 0]/FirstChar 1/LastChar {last}\
                     /Widths[{widths}]/CharProcs {procs} 0 R/Encoding {encoding} 0 R/Resources<<>>/ToUnicode {map} 0 R>>"
                ),
            )?;
            write!(list, "/F{number} {font} 0 R").unwrap();
        }
        self.object(FONTS, &format!("<<{list}>>"))
    }

    pub fn finish(mut self, title: &str) -> Result<W> {
        self.fonts()?;
        let kids: String = self.pages.iter().map(|p| format!("{p} 0 R ")).collect();
        self.object(PAGES, &format!("<</Type/Pages/Count {}/Kids[{kids}]>>", self.pages.len()))?;
        self.object(CATALOG, &format!("<</Type/Catalog/Pages {PAGES} 0 R/ViewerPreferences<</DisplayDocTitle true>>>>"))?;
        let info = self.reserve();
        self.object(
            info,
            &format!("<</Title {}/Creator(scanR)/Producer(scanR)/CreationDate({})>>", text_string(title), pdf_date(SystemTime::now())),
        )?;
        let start = self.position;
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", self.offsets.len() + 1);
        for offset in &self.offsets {
            writeln!(table, "{offset:010} 00000 n ").unwrap();
        }
        write!(table, "trailer\n<</Size {}/Root {CATALOG} 0 R/Info {info} 0 R>>\nstartxref\n{start}\n%%EOF\n", self.offsets.len() + 1)
            .unwrap();
        self.raw(table.as_bytes())?;
        self.out.flush()?;
        Ok(self.out)
    }
}

fn utf16_hex(text: &str) -> String {
    text.encode_utf16().map(|unit| format!("{unit:04X}")).collect()
}

fn text_string(text: &str) -> String {
    format!("<FEFF{}>", utf16_hex(text))
}

fn unicode_map(characters: &[char]) -> String {
    let mut map = String::from(
        "/CIDInit/ProcSet findresource begin 12 dict begin begincmap/CIDSystemInfo<</Registry(Adobe)/Ordering(UCS)/Supplement 0>>def\n\
         /CMapName/Adobe-Identity-UCS def/CMapType 2 def\n1 begincodespacerange<00><FF>endcodespacerange\n",
    );
    // At most 100 entries are allowed in one block.
    for (block, part) in characters.chunks(100).enumerate() {
        writeln!(map, "{} beginbfchar", part.len()).unwrap();
        for (i, c) in part.iter().enumerate() {
            writeln!(map, "<{:02X}><{}>", block * 100 + i + 1, utf16_hex(&c.to_string())).unwrap();
        }
        map.push_str("endbfchar\n");
    }
    map.push_str("endcmap CMapName currentdict/CMap defineresource pop end end\n");
    map
}

/// Collects the compressed image data of a PNG file. PDF understands it as it is.
fn png_data(path: &Path) -> Result<Vec<u8>> {
    let mut file = BufReader::new(File::open(path)?);
    file.seek(SeekFrom::Start(8))?;
    let mut data = Vec::new();
    loop {
        let mut head = [0u8; 8];
        file.read_exact(&mut head)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        match &head[4..] {
            b"IDAT" => {
                (&mut file).take(length.into()).read_to_end(&mut data)?;
                file.seek_relative(4)?;
            }
            b"IEND" => return Ok(data),
            _ => file.seek_relative(i64::from(length) + 4)?,
        }
    }
}

fn pdf_date(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (year, month, day) = civil_date((seconds / 86_400) as i64);
    let (h, m, s) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    format!("D:{year:04}{month:02}{day:02}{h:02}{m:02}{s:02}Z")
}

/// Gregorian date from days since 1970, after Howard Hinnant's `civil_from_days`.
fn civil_date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_correct() {
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert_eq!(civil_date(19_782), (2024, 2, 29));
        assert_eq!(civil_date(20_815), (2026, 12, 28));
    }

    #[test]
    fn characters_outside_the_basic_plane_use_surrogates() {
        assert_eq!(text_string("ä𝄞"), "<FEFF00E4D834DD1E>");
    }
}
