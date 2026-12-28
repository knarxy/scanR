//! Text recognition with the installed Tesseract program.
//!
//! Running it as a separate process keeps its considerable memory use out of scanR and allows it to be
//! stopped at any time.

use crate::page::{PageImage, Rotation};
use crate::pdf::Word;
use crate::{Error, Result};
use std::io::{ErrorKind, Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// More resolution than this makes recognition slower but not better.
const MAX_DPI: u32 = 300;
/// Words Tesseract is this unsure about are usually specks and lines, not text.
const MIN_CONFIDENCE: f64 = 20.0;

fn start_error(e: std::io::Error) -> Error {
    match e.kind() {
        ErrorKind::NotFound => Error::Ocr("not-installed".into()),
        _ => Error::Ocr(e.to_string()),
    }
}

/// The installed languages as Tesseract codes such as `deu` or `eng`. Empty if Tesseract is missing.
pub fn languages() -> Vec<String> {
    let Ok(output) = Command::new("tesseract").arg("--list-langs").stdin(Stdio::null()).output() else { return Vec::new() };
    let mut found: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1) // headline
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "osd" && *l != "equ")
        .map(Into::into)
        .collect();
    found.sort();
    found
}

/// Reads the text of a page. `languages` holds Tesseract codes joined with `+`.
pub fn recognize(image: &PageImage, rotation: Rotation, languages: &str, cancel: &AtomicBool) -> Result<Vec<Word>> {
    let gray = image.load_gray(rotation, MAX_DPI)?;
    let mut child = Command::new("nice")
        .args(["-n", "10", "tesseract", "stdin", "stdout", "-l", languages, "--dpi", &gray.dpi.to_string()])
        .args(["-c", "tessedit_create_tsv=1"])
        // Several pages are read at once, additional threads per page only get in each other's way.
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(start_error)?;
    let (mut input, mut output, mut messages) = (child.stdin.take().unwrap(), child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let (width, height) = (f64::from(gray.width), f64::from(gray.height));

    std::thread::scope(|scope| {
        scope.spawn(move || {
            // A failed write only means that Tesseract has ended early, its exit code tells more.
            let _ = write!(input, "P5\n{} {}\n255\n", gray.width, gray.height).and_then(|()| input.write_all(&gray.pixels));
        });
        let table = scope.spawn(move || {
            let mut text = Vec::new();
            let _ = output.read_to_end(&mut text);
            text
        });
        let errors = scope.spawn(move || {
            let mut text = Vec::new();
            let _ = messages.read_to_end(&mut text);
            text
        });
        let status = loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Cancelled);
            }
            match child.try_wait()? {
                Some(status) => break status,
                None => std::thread::sleep(Duration::from_millis(30)),
            }
        };
        let table = table.join().unwrap_or_default();
        if !status.success() {
            if status.code() == Some(127) {
                return Err(Error::Ocr("not-installed".into()));
            }
            let errors = String::from_utf8_lossy(&errors.join().unwrap_or_default()).trim().to_owned();
            return Err(Error::Ocr(errors));
        }
        Ok(parse_table(&String::from_utf8_lossy(&table), width, height))
    })
}

/// Reads Tesseract's TSV output. Level 4 rows describe text lines, level 5 rows the words in them.
fn parse_table(table: &str, width: f64, height: f64) -> Vec<Word> {
    let mut words = Vec::new();
    let mut line = (0.0, 0.0);
    for row in table.lines() {
        let fields: Vec<&str> = row.splitn(12, '\t').collect();
        if fields.len() < 12 {
            continue;
        }
        let number = |i: usize| fields[i].parse::<f64>().unwrap_or(0.0);
        let (left, top, w, h) = (number(6), number(7), number(8), number(9));
        match fields[0] {
            "4" => line = (top, top + h),
            "5" => {
                let text = fields[11].trim();
                if text.is_empty() || number(10) < MIN_CONFIDENCE {
                    continue;
                }
                // On skewed pages the line box is much taller than its words. Then the word itself is the better guide.
                let (line_top, line_bottom) = if line.1 - line.0 > 2.5 * h { (top, top + h) } else { line };
                words.push(Word {
                    text: text.into(),
                    x: left / width,
                    width: w / width,
                    top: line_top / height,
                    bottom: line_bottom / height,
                });
            }
            _ => {}
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_becomes_words_on_lines() {
        let table = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                     4\t1\t1\t1\t1\t0\t100\t200\t500\t40\t-1\t\n\
                     5\t1\t1\t1\t1\t1\t100\t210\t200\t30\t96.1\tGrüße\n\
                     5\t1\t1\t1\t1\t2\t320\t205\t100\t30\t3.0\t|~\n\
                     5\t1\t1\t1\t1\t3\t450\t205\t150\t30\t91.0\taus Köln\n";
        let words = parse_table(table, 1000.0, 1000.0);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0], Word { text: "Grüße".into(), x: 0.1, width: 0.2, top: 0.2, bottom: 0.24 });
        assert_eq!(words[1].text, "aus Köln");
    }
}
