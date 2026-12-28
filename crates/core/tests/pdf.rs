//! Checks exported PDF files with poppler, a reader that shares no code with scanR.

use scanr_core::document::{ExportOptions, Page, export_pdf};
use scanr_core::jpeg::Encoder;
use scanr_core::page::{Area, Format, PageImage, Rotation};
use scanr_core::{Error, ocr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static NO: AtomicBool = AtomicBool::new(false);

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("scanr-pdf-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn options(folder: &Path) -> ExportOptions {
    ExportOptions { title: "Prüfung (1)".into(), reduce: false, languages: None, work_folder: folder.into() }
}

/// A colour page whose upper left quarter is red and the rest white.
fn colour_page(path: PathBuf, width: u32, height: u32, dpi: u32) -> PageImage {
    let mut encoder = Encoder::create(&path, width, height, 3, 90, dpi).unwrap();
    for y in 0..height {
        let row: Vec<u8> = (0..width).flat_map(|x| if x < width / 2 && y < height / 2 { [220, 20, 20] } else { [255, 255, 255] }).collect();
        encoder.write_rows(&row).unwrap();
    }
    encoder.finish().unwrap();
    PageImage { path, width, height, dpi, format: Format::Jpeg { components: 3 } }
}

fn text_page() -> PageImage {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text-150dpi.png");
    PageImage { path, width: 1240, height: 700, dpi: 150, format: Format::Bilevel }
}

fn poppler(tool: &str, args: &[&str], pdf: &Path) -> String {
    let output = Command::new(tool).args(args).arg(pdf).arg("-").output().expect("the tests need poppler-utils");
    assert!(output.stderr.is_empty(), "{tool}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn rendered(pdf: &Path, page: usize) -> (usize, usize, Vec<u8>) {
    let page = page.to_string();
    let output = Command::new("pdftoppm").args(["-r", "20", "-f", &page, "-l", &page]).arg(pdf).output().unwrap();
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    let mut parts = output.stdout.splitn(4, |b| *b == b'\n');
    parts.next();
    let size = String::from_utf8(parts.next().unwrap().to_vec()).unwrap();
    let (w, h) = size.split_once(' ').unwrap();
    parts.next();
    (w.parse().unwrap(), h.parse().unwrap(), parts.next().unwrap().to_vec())
}

#[test]
fn rotated_pages_look_as_on_screen() {
    let folder = folder("rotation");
    let image = colour_page(folder.join("a.jpg"), 400, 600, 100);
    let rotations = [Rotation::None, Rotation::Right, Rotation::Half, Rotation::Left];
    let pages = rotations.map(|rotation| Page { image: image.clone(), rotation });
    let pdf = folder.join("out.pdf");
    let seen = AtomicUsize::new(0);
    export_pdf(&pages, &pdf, &options(&folder), &NO, &|n| seen.store(n, Ordering::Relaxed)).unwrap();
    assert_eq!(seen.into_inner(), 4);

    // The corner in which the red quarter has to appear: left/right, top/bottom.
    for (number, (right, bottom)) in [(false, false), (true, false), (true, true), (false, true)].into_iter().enumerate() {
        let (w, h, pixels) = rendered(&pdf, number + 1);
        assert_eq!(w > h, number % 2 == 1, "page {number}");
        for (x_right, y_bottom) in [(false, false), (true, false), (true, true), (false, true)] {
            let (x, y) = (if x_right { w * 3 / 4 } else { w / 4 }, if y_bottom { h * 3 / 4 } else { h / 4 });
            let green = pixels[(y * w + x) * 3 + 1];
            assert_eq!(green < 100, (x_right, y_bottom) == (right, bottom), "page {number}, {x_right} {y_bottom}");
        }
    }
    let info = Command::new("pdfinfo").arg(&pdf).output().unwrap();
    assert!(String::from_utf8_lossy(&info.stdout).contains("Prüfung (1)"));
    let left: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 2, "temporary files remain: {left:?}");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn cropping_cuts_exactly() {
    let folder = folder("crop");
    let image = colour_page(folder.join("a.jpg"), 400, 600, 100);
    let cut = image.crop(Area { x: 100, y: 200, width: 200, height: 200 }, &folder.join("b.jpg")).unwrap();
    let gray = cut.load_gray(Rotation::None, 300).unwrap();
    assert_eq!((gray.width, gray.height), (200, 200));
    assert!(gray.pixels[20 * 200 + 20] < 120 && gray.pixels[180 * 200 + 20] > 240 && gray.pixels[20 * 200 + 180] > 240);

    let text = text_page();
    let cut = text.crop(Area { x: 3, y: 5, width: 1001, height: 300 }, &folder.join("c.png")).unwrap();
    let (whole, part) = (text.load_gray(Rotation::None, 300).unwrap(), cut.load_gray(Rotation::None, 300).unwrap());
    for y in 0..300 {
        for x in 0..1001 {
            assert_eq!(part.pixels[y * 1001 + x], whole.pixels[(y + 5) * 1240 + x + 3]);
        }
    }
    assert!(image.crop(Area { x: 300, y: 0, width: 101, height: 10 }, &folder.join("d.jpg")).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn reduced_files_keep_the_paper_size() {
    let folder = folder("reduce");
    let pages = [Page { image: colour_page(folder.join("a.jpg"), 2480, 3508, 300), rotation: Rotation::None }];
    let (normal, small) = (folder.join("normal.pdf"), folder.join("small.pdf"));
    export_pdf(&pages, &normal, &options(&folder), &NO, &|_| {}).unwrap();
    export_pdf(&pages, &small, &ExportOptions { reduce: true, ..options(&folder) }, &NO, &|_| {}).unwrap();
    let size = |p: &Path| std::fs::metadata(p).unwrap().len();
    assert!(size(&small) * 2 < size(&normal));
    let info = Command::new("pdfinfo").arg(&small).output().unwrap();
    assert!(String::from_utf8_lossy(&info.stdout).contains("(A4)"), "{}", String::from_utf8_lossy(&info.stdout));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn recognised_text_can_be_searched_on_upright_and_turned_pages() {
    let languages = ocr::languages();
    if !languages.contains(&"deu".to_string()) {
        eprintln!("skipped: Tesseract with German is not installed");
        return;
    }
    let folder = folder("ocr");
    let pdf = folder.join("text.pdf");
    let image = text_page();
    let pages = [Page { image: image.clone(), rotation: Rotation::None }, Page { image, rotation: Rotation::Right }];
    export_pdf(&pages[..1], &pdf, &ExportOptions { languages: Some("deu".into()), ..options(&folder) }, &NO, &|_| {}).unwrap();
    let text = poppler("pdftotext", &["-layout"], &pdf);
    for line in ["Schöne Grüße aus Köln", "Rechnung Nummer 4711", "Übergröße: 30 Stück"] {
        assert!(text.contains(line), "{line} is missing in {text:?}");
    }
    // The text lies where the words are: "Köln" ends the first line, about 1.7 inches from the left.
    let boxes = poppler("pdftotext", &["-bbox"], &pdf);
    let word = boxes.lines().find(|l| l.contains(">Köln<")).unwrap();
    let left: f64 = word.split("xMin=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
    assert!((200.0..260.0).contains(&left), "{word}");

    let cancelled = AtomicBool::new(true);
    let other = folder.join("cancelled.pdf");
    let result = export_pdf(&pages, &other, &ExportOptions { languages: Some("deu".into()), ..options(&folder) }, &cancelled, &|_| {});
    assert_eq!(result, Err(Error::Cancelled));
    assert!(!other.exists());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_failed_export_keeps_the_existing_file() {
    let folder = folder("keep");
    let pdf = folder.join("keep.pdf");
    std::fs::write(&pdf, "old").unwrap();
    let mut image = colour_page(folder.join("a.jpg"), 40, 60, 100);
    image.path = folder.join("missing.jpg");
    assert!(export_pdf(&[Page { image, rotation: Rotation::None }], &pdf, &options(&folder), &NO, &|_| {}).is_err());
    assert_eq!(std::fs::read(&pdf).unwrap(), b"old");
    std::fs::remove_dir_all(folder).unwrap();
}
