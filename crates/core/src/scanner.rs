//! The scan thread. It owns the SANE library and the opened device, and talks to the rest of the program
//! through commands and events. Nothing here ever runs on the thread that draws the interface.

use crate::page::PageImage;
use crate::pipeline::{Pipeline, SharedPreview, Target};
use crate::sane::{Constraint, DeviceInfo, Handle, Kind, Sane, Unload};
use crate::{Error, Result};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often the interface hears about progress. More would only cost CPU time.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// An unused scanner is released after this time, so that other programs can use it.
const RELEASE_AFTER: Duration = Duration::from_secs(60);
const READ_SIZE: usize = 256 * 1024;
const USUAL_RESOLUTIONS: [u32; 6] = [75, 150, 200, 300, 600, 1200];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorMode {
    Color,
    Gray,
    BlackWhite,
}

impl ColorMode {
    pub const ALL: [ColorMode; 3] = [ColorMode::Color, ColorMode::Gray, ColorMode::BlackWhite];

    /// Backends name their modes freely, for example "24bit Color", "True Gray" or "Lineart".
    fn matches(self, name: &str) -> bool {
        let name = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
        match self {
            ColorMode::Color => has(&["color", "colour"]),
            ColorMode::Gray => has(&["gray", "grey"]) && !has(&["color", "colour"]),
            ColorMode::BlackWhite => has(&["lineart", "black", "binary", "mono"]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Flatbed,
    Feeder,
    DuplexFeeder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub kind: SourceKind,
}

impl Source {
    fn new(name: &str) -> Self {
        let lower = name.to_lowercase();
        let kind = if lower.contains("duplex") {
            SourceKind::DuplexFeeder
        } else if lower.contains("adf") || lower.contains("feeder") {
            SourceKind::Feeder
        } else {
            SourceKind::Flatbed
        };
        Self { name: name.into(), kind }
    }
}

/// What the selected scanner can do.
#[derive(Debug, Clone, PartialEq)]
pub struct Capabilities {
    pub device: String,
    pub modes: Vec<ColorMode>,
    pub resolutions: Vec<u32>,
    pub sources: Vec<Source>,
    /// Size of the scan area in millimetres.
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub mode: ColorMode,
    pub resolution: u32,
    /// `None` uses the first source.
    pub source: Option<String>,
    /// Page size in millimetres. `None` scans the whole area.
    pub size: Option<(f64, f64)>,
    pub brightness: i32,
    pub contrast: i32,
}

pub enum Command {
    FindDevices,
    Select(String),
    /// Scans into files whose names start with the given path.
    Scan(Settings),
}

#[derive(Debug)]
pub enum Event {
    Devices(Result<Vec<DeviceInfo>>),
    Selected(Result<Capabilities>),
    /// Between 0 and 1. The shared preview has been updated.
    Progress(f64),
    Page(PageImage),
    /// The scan has ended. Pages that were completed before an error are kept.
    Finished(Result<()>),
}

pub struct Scanner {
    commands: Option<Sender<Command>>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<Unload>>>,
}

impl Scanner {
    /// Starts the scan thread. `events` is called on that thread. Page files are created in `folder`,
    /// and `preview` always shows the page that is being scanned.
    pub fn spawn(folder: PathBuf, preview: SharedPreview, events: impl Fn(Event) + Send + 'static) -> Self {
        let (sender, receiver) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let run = move || {
            // SANE objects must stay on this thread, so the worker is created here.
            let worker = Worker {
                folder,
                events: Box::new(events),
                cancel: worker_cancel,
                preview,
                sane: None,
                unload: None,
                device: None,
                handle: None,
                counter: 0,
                delivered: 0,
            };
            worker.run(receiver)
        };
        let thread = std::thread::Builder::new().name("scanner".into()).spawn(run).expect("cannot start a thread");
        Self { commands: Some(sender), cancel, thread: Some(thread) }
    }

    pub fn send(&self, command: Command) {
        if matches!(command, Command::Scan(_)) {
            self.cancel.store(false, Ordering::Relaxed);
        }
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.cancel();
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            // The thread hands over what unloads the drivers, because that is only safe once it has ended.
            drop(thread.join());
        }
    }
}

struct Worker {
    folder: PathBuf,
    events: Box<dyn Fn(Event) + Send>,
    cancel: Arc<AtomicBool>,
    preview: SharedPreview,
    sane: Option<Sane>,
    unload: Option<Unload>,
    device: Option<String>,
    handle: Option<Handle>,
    /// Number of the last page file.
    counter: u32,
    /// Pages completed by the current scan.
    delivered: u32,
}

impl Worker {
    fn run(mut self, commands: Receiver<Command>) -> Option<Unload> {
        loop {
            let command = if self.handle.is_some() {
                match commands.recv_timeout(RELEASE_AFTER) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) => {
                        self.handle = None;
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match commands.recv() {
                    Ok(command) => command,
                    Err(_) => break,
                }
            };
            match command {
                Command::FindDevices => {
                    // Some backends cannot list a device that is currently open.
                    self.handle = None;
                    let devices = self.find_devices();
                    (self.events)(Event::Devices(devices));
                }
                Command::Select(name) => {
                    self.handle = None;
                    self.device = Some(name);
                    let capabilities = self.open().map(|()| self.capabilities());
                    (self.events)(Event::Selected(capabilities));
                }
                Command::Scan(settings) => {
                    let result = self.scan(&settings);
                    if result.as_ref().is_err_and(|e| !matches!(e, Error::Cancelled | Error::FeederEmpty)) {
                        self.handle = None; // Start afresh next time, the device may have been unplugged.
                    }
                    (self.events)(Event::Finished(result));
                }
            }
        }
        // The device has to be closed before the drivers are unloaded.
        self.handle = None;
        self.unload.take()
    }

    fn library(&mut self) -> Result<Sane> {
        if let Some(sane) = &self.sane {
            return Ok(sane.clone());
        }
        let (sane, unload) = Sane::init()?;
        self.unload = Some(unload);
        Ok(self.sane.insert(sane).clone())
    }

    fn find_devices(&mut self) -> Result<Vec<DeviceInfo>> {
        // SANE lists webcams as well.
        let mut devices = self.library()?.devices()?;
        devices.retain(|d| !d.name.starts_with("v4l:"));
        Ok(devices)
    }

    fn open(&mut self) -> Result<()> {
        if self.handle.is_some() {
            return Ok(());
        }
        let name = self.device.clone().ok_or(Error::NoDevice)?;
        let handle = self.library()?.open(&name).map_err(|e| match e {
            Error::Scanner(_) | Error::Disconnected => Error::NoDevice,
            other => other,
        })?;
        self.handle = Some(handle);
        Ok(())
    }

    fn capabilities(&self) -> Capabilities {
        let options = self.handle.as_ref().map(Handle::options).unwrap_or_default();
        let find = |name: &str| options.iter().find(|o| o.name == name && o.usable);
        let strings = |name: &str| match find(name).map(|o| &o.constraint) {
            Some(Constraint::Strings(list)) => list.clone(),
            _ => Vec::new(),
        };
        let mode_names = strings("mode");
        let mut modes: Vec<_> = ColorMode::ALL.into_iter().filter(|m| mode_names.iter().any(|n| m.matches(n))).collect();
        if modes.is_empty() {
            modes.push(ColorMode::Color);
        }
        // Black and white can always be derived from gray.
        if modes.contains(&ColorMode::Gray) && !modes.contains(&ColorMode::BlackWhite) {
            modes.push(ColorMode::BlackWhite);
        }
        let mut resolutions: Vec<u32> = match find("resolution").map(|o| &o.constraint) {
            Some(Constraint::Numbers(list)) => list.iter().map(|&n| n as u32).filter(|&n| n >= 75).collect(),
            Some(Constraint::Range { min, max }) => {
                USUAL_RESOLUTIONS.into_iter().filter(|&r| f64::from(r) >= *min && f64::from(r) <= *max).collect()
            }
            _ => Vec::new(),
        };
        resolutions.sort_unstable();
        resolutions.dedup();
        let extent = |name: &str| match find(name) {
            Some(o) if !o.in_pixels => match o.constraint {
                Constraint::Range { max, .. } => max,
                _ => 0.0,
            },
            _ => 0.0,
        };
        Capabilities {
            device: self.device.clone().unwrap_or_default(),
            modes,
            resolutions,
            sources: strings("source").iter().map(|s| Source::new(s)).collect(),
            width: extent("br-x"),
            height: extent("br-y"),
        }
    }

    fn scan(&mut self, settings: &Settings) -> Result<()> {
        let reused = self.handle.is_some();
        self.delivered = 0;
        self.open()?;
        let result = self.scan_pages(settings);
        // A device that was switched off in the meantime fails right away. Opening it again is enough to recover.
        if reused && self.delivered == 0 && matches!(result, Err(Error::Disconnected)) && !self.cancelled() {
            self.handle = None;
            self.open()?;
            return self.scan_pages(settings);
        }
        result
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn scan_pages(&mut self, settings: &Settings) -> Result<()> {
        *self.preview.lock().unwrap() = Default::default();
        let handle = self.handle.take().ok_or(Error::NoDevice)?;
        let result = self.scan_with(&handle, settings);
        handle.cancel();
        self.handle = Some(handle);
        result
    }

    fn scan_with(&mut self, handle: &Handle, settings: &Settings) -> Result<()> {
        let setup = apply(handle, settings)?;
        loop {
            match handle.start() {
                Err(Error::FeederEmpty) if self.delivered > 0 => return Ok(()),
                other => other?,
            }
            let page = self.read_page(handle, settings, &setup)?;
            self.delivered += 1;
            (self.events)(Event::Page(page));
            if !setup.feeder {
                return Ok(());
            }
            if self.cancelled() {
                return Err(Error::Cancelled);
            }
        }
    }

    fn read_page(&mut self, handle: &Handle, settings: &Settings, setup: &Setup) -> Result<PageImage> {
        let params = handle.parameters()?;
        self.counter += 1;
        let target = Target {
            path_without_extension: self.folder.join(format!("page-{:04}", self.counter)),
            dpi: settings.resolution,
            fallback_height: setup.expected_rows,
            bilevel: settings.mode == ColorMode::BlackWhite,
            brightness: settings.brightness,
            contrast: settings.contrast,
        };
        let mut pipeline = Pipeline::new(&params, target, self.preview.clone())?;
        (self.events)(Event::Progress(0.0));
        let mut buffer = vec![0; READ_SIZE];
        let mut reported = Instant::now();
        let outcome = loop {
            if self.cancelled() {
                break Err(Error::Cancelled);
            }
            match handle.read(&mut buffer) {
                Ok(Some(len)) => {
                    if let Err(e) = pipeline.push(&buffer[..len]) {
                        break Err(e);
                    }
                }
                Ok(None) => break Ok(()),
                Err(e) => break Err(e),
            }
            if reported.elapsed() >= PROGRESS_INTERVAL {
                reported = Instant::now();
                (self.events)(Event::Progress(pipeline.progress()));
            }
        };
        match outcome {
            Ok(()) => {
                let page = pipeline.finish()?;
                (self.events)(Event::Progress(1.0));
                Ok(page)
            }
            Err(e) => {
                pipeline.discard();
                Err(e)
            }
        }
    }
}

struct Setup {
    feeder: bool,
    expected_rows: u32,
}

/// Transfers the settings to the device. The order matters: source and mode can change what else is available.
fn apply(handle: &Handle, settings: &Settings) -> Result<Setup> {
    let mut feeder = false;
    if let Some(option) = handle.option("source")
        && let Constraint::Strings(names) = &option.constraint
        && let Some(name) = settings.source.as_ref().filter(|s| names.contains(s)).or(names.first())
    {
        handle.set_string(&option, name)?;
        feeder = Source::new(name).kind != SourceKind::Flatbed;
    }
    if let Some(option) = handle.option("mode")
        && let Constraint::Strings(names) = &option.constraint
    {
        // A device without its own black and white mode scans in gray, the pipeline does the rest.
        let wanted = match settings.mode {
            ColorMode::BlackWhite => [ColorMode::BlackWhite, ColorMode::Gray],
            mode => [mode, mode],
        };
        if let Some(name) = wanted.iter().find_map(|m| names.iter().find(|n| m.matches(n))) {
            handle.set_string(&option, name)?;
        }
    }
    if let Some(option) = handle.option("depth")
        && let Constraint::Numbers(depths) = &option.constraint
        && depths.contains(&8.0)
        && settings.mode != ColorMode::BlackWhite
    {
        handle.set_number(&option, 8.0)?;
    }
    if let Some(option) = handle.option("resolution") {
        handle.set_number(&option, f64::from(settings.resolution))?;
    }
    let per_mm = f64::from(settings.resolution) / 25.4;
    let mut height_mm = 0.0;
    for (start, end, wanted) in [("tl-x", "br-x", settings.size.map(|s| s.0)), ("tl-y", "br-y", settings.size.map(|s| s.1))] {
        if let Some(option) = handle.option(start)
            && matches!(option.kind, Kind::Fixed | Kind::Int)
        {
            handle.set_number(&option, 0.0)?;
        }
        if let Some(option) = handle.option(end)
            && let Constraint::Range { max, .. } = option.constraint
        {
            let unit = if option.in_pixels { per_mm } else { 1.0 };
            let value = wanted.map_or(max, |mm| (mm * unit).min(max));
            handle.set_number(&option, value)?;
            height_mm = value / unit;
        }
    }
    let expected_rows = if height_mm > 0.0 { (height_mm * per_mm).ceil() } else { 356.0 * per_mm };
    Ok(Setup { feeder, expected_rows: (expected_rows as u32).clamp(1, crate::jpeg::MAX_DIMENSION) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_names_of_common_backends_are_understood() {
        let mode = |name: &str| ColorMode::ALL.into_iter().find(|m| m.matches(name));
        for name in ["Color", "24bit Color[Fast]", "Colour"] {
            assert_eq!(mode(name), Some(ColorMode::Color), "{name}");
        }
        for name in ["Gray", "True Gray", "Grayscale"] {
            assert_eq!(mode(name), Some(ColorMode::Gray), "{name}");
        }
        for name in ["Lineart", "Black & White", "Binary"] {
            assert_eq!(mode(name), Some(ColorMode::BlackWhite), "{name}");
        }
    }

    #[test]
    fn sources_are_recognised() {
        assert_eq!(Source::new("Flatbed").kind, SourceKind::Flatbed);
        assert_eq!(Source::new("Automatic Document Feeder").kind, SourceKind::Feeder);
        assert_eq!(Source::new("ADF Duplex").kind, SourceKind::DuplexFeeder);
    }
}
