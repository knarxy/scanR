//! The working folder for scanned pages and the PDF export.

use crate::page::{PageImage, Rotation};
use crate::pdf::{PdfWriter, Word};
use crate::{Error, Result, ocr};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::sync_channel;
use std::time::{Duration, SystemTime};

/// Folders left behind by a crash are kept for a while, so that the scans in them are not lost.
const KEEP_ABANDONED: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const PREFIX: &str = "session-";

/// A private folder for the pages of one running scanR. It is removed when scanR ends.
///
/// It lies in the cache folder and not in `/tmp`, because the latter is often kept in memory.
pub struct Session {
    folder: PathBuf,
    _lock: File,
}

impl Session {
    pub fn create(base: &Path) -> Result<Self> {
        fs::create_dir_all(base)?;
        remove_abandoned(base, KEEP_ABANDONED);
        for number in 0..10_000 {
            let folder = base.join(format!("{PREFIX}{}-{number}", std::process::id()));
            match fs::create_dir(&folder) {
                Ok(()) => {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700))?;
                    let lock = File::create(folder.join("lock"))?;
                    lock.try_lock().map_err(|e| Error::Io(e.to_string()))?;
                    return Ok(Self { folder, _lock: lock });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        Err(Error::Io("cannot create a working folder".into()))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn remove_abandoned(base: &Path, keep: Duration) {
    let Ok(entries) = fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let folder = entry.path();
        if !entry.file_name().to_string_lossy().starts_with(PREFIX) || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let old =
            entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age > keep));
        // A held lock means that another scanR still uses the folder.
        let unused = File::open(folder.join("lock")).is_ok_and(|f| f.try_lock().is_ok());
        if old && unused {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub image: PageImage,
    pub rotation: Rotation,
}

pub struct ExportOptions {
    pub title: String,
    /// Reduce the resolution for small files.
    pub reduce: bool,
    /// Tesseract languages joined with `+`, or `None` for a PDF without searchable text.
    pub languages: Option<String>,
    /// Folder for temporary files.
    pub work_folder: PathBuf,
}

/// Removes an unfinished file unless it was completed.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Writes the pages to a PDF file. An existing file is only replaced once the new one is complete.
/// `progress` is called with the number of finished pages.
pub fn export_pdf(
    pages: &[Page],
    target: &Path,
    options: &ExportOptions,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize) + Sync),
) -> Result<()> {
    let name = target.file_name().ok_or_else(|| Error::Io("no file name".into()))?;
    let mut hidden = std::ffi::OsString::from(".");
    hidden.push(name);
    hidden.push(format!(".{}.part", std::process::id()));
    let partial = Unfinished(target.with_file_name(hidden));
    let file = File::create(&partial.0)?;
    let mut pdf = PdfWriter::new(BufWriter::with_capacity(256 * 1024, file))?;

    let mut add = |number: usize, words: &[Word]| -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let page = &pages[number];
        if options.reduce {
            let small = options.work_folder.join(format!("reduced-{number}.jpg"));
            let _cleanup = Unfinished(small.clone());
            pdf.add_page(&page.image.reduce(&small)?, page.rotation, words)?;
        } else {
            pdf.add_page(&page.image, page.rotation, words)?;
        }
        progress(number + 1);
        Ok(())
    };

    match &options.languages {
        None => {
            for number in 0..pages.len() {
                add(number, &[])?;
            }
        }
        Some(languages) => recognize_all(pages, languages, cancel, &mut add)?,
    }
    let file = pdf.finish(&options.title)?.into_inner().map_err(|e| Error::Io(e.to_string()))?;
    file.sync_all()?;
    fs::rename(&partial.0, target)?;
    Ok(())
}

/// Recognises several pages at the same time but hands them over in order.
fn recognize_all(pages: &[Page], languages: &str, cancel: &AtomicBool, add: &mut dyn FnMut(usize, &[Word]) -> Result<()>) -> Result<()> {
    // Half of the processor threads stay free, so that the desktop remains responsive.
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4).min(pages.len());
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (sender, receiver) = sync_channel(workers);
        for _ in 0..workers {
            let (sender, next, stop) = (sender.clone(), &next, &stop);
            scope.spawn(move || {
                loop {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    let Some(page) = pages.get(number) else { break };
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let words = ocr::recognize(&page.image, page.rotation, languages, cancel);
                    if sender.send((number, words)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut waiting = std::collections::BTreeMap::new();
        let mut wanted = 0;
        let result = (|| {
            for (number, words) in &receiver {
                waiting.insert(number, words?);
                while let Some(words) = waiting.remove(&wanted) {
                    add(wanted, &words)?;
                    wanted += 1;
                }
            }
            Ok(())
        })();
        if result.is_err() {
            stop.store(true, Ordering::Relaxed);
        }
        // Lets workers that are still sending finish instead of waiting forever.
        drop(receiver);
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_clean_up_after_themselves_only() {
        let base = std::env::temp_dir().join(format!("scanr-session-{}", std::process::id()));
        let running = Session::create(&base).unwrap();
        let crashed = base.join("session-0-0");
        fs::create_dir(&crashed).unwrap();
        File::create(crashed.join("lock")).unwrap();
        let foreign = base.join("something-else");
        fs::create_dir(&foreign).unwrap();

        remove_abandoned(&base, KEEP_ABANDONED);
        assert!(crashed.exists(), "recent scans survive a crash");
        std::thread::sleep(Duration::from_millis(20));
        remove_abandoned(&base, Duration::from_millis(1));
        assert!(!crashed.exists() && foreign.exists());
        assert!(running.folder().exists(), "a running session is never removed");

        let folder = running.folder().to_owned();
        drop(running);
        assert!(!folder.exists());
        fs::remove_dir_all(base).unwrap();
    }
}
