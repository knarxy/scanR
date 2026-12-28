//! Connects the scan thread to the interface.

// One argument for each setting is the simplest form for calls from QML.
#![allow(clippy::too_many_arguments)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Looking for scanners.
        #[qproperty(bool, searching, READ, NOTIFY)]
        /// Opening the selected scanner.
        #[qproperty(bool, connecting, READ, NOTIFY)]
        /// The selected scanner answers and its abilities are known.
        #[qproperty(bool, ready, READ, NOTIFY)]
        #[qproperty(bool, scanning, READ, NOTIFY)]
        /// The scan was stopped, but the scanner has not reacted yet.
        #[qproperty(bool, stopping, READ, NOTIFY)]
        /// Between 0 and 1.
        #[qproperty(f64, progress, READ, NOTIFY)]
        #[qproperty(QString, device, READ, NOTIFY)]
        #[qproperty(QStringList, device_names, cxx_name = "deviceNames", READ, NOTIFY)]
        #[qproperty(QStringList, device_labels, cxx_name = "deviceLabels", READ, NOTIFY)]
        #[qproperty(QStringList, modes, READ, NOTIFY)]
        #[qproperty(QList_i32, resolutions, READ, NOTIFY)]
        #[qproperty(QStringList, sources, READ, NOTIFY)]
        #[qproperty(QStringList, source_kinds, cxx_name = "sourceKinds", READ, NOTIFY)]
        /// Size of the scan area in millimetres.
        #[qproperty(f64, area_width, cxx_name = "areaWidth", READ, NOTIFY)]
        #[qproperty(f64, area_height, cxx_name = "areaHeight", READ, NOTIFY)]
        type ScannerBackend = super::ScannerBackendRust;

        #[qinvokable]
        fn search(self: Pin<&mut ScannerBackend>);
        #[qinvokable]
        fn select(self: Pin<&mut ScannerBackend>, device: &QString);
        /// A width or height of 0 scans the whole area.
        #[qinvokable]
        fn scan(
            self: Pin<&mut ScannerBackend>,
            mode: &QString,
            resolution: i32,
            source: &QString,
            width: f64,
            height: f64,
            brightness: i32,
            contrast: i32,
        );
        #[qinvokable]
        fn stop(self: Pin<&mut ScannerBackend>);

        /// The search has ended and the list of devices is up to date.
        #[qsignal]
        fn searched(self: Pin<&mut ScannerBackend>);
        #[qsignal]
        #[cxx_name = "pageScanned"]
        fn page_scanned(self: Pin<&mut ScannerBackend>, path: QString, width: i32, height: i32, dpi: i32, format: QString);
        /// The live preview has changed.
        #[qsignal]
        #[cxx_name = "previewChanged"]
        fn preview_changed(self: Pin<&mut ScannerBackend>);
        #[qsignal]
        fn failed(self: Pin<&mut ScannerBackend>, code: QString, detail: QString);
    }

    impl cxx_qt::Threading for ScannerBackend {}
}

use crate::{PREVIEW, page_model, work_folder};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QString, QStringList};
use scanr_core::Error;
use scanr_core::sane::DeviceInfo;
use scanr_core::scanner::{Capabilities, ColorMode, Command, Event, Scanner, Settings, SourceKind};

#[derive(Default)]
pub struct ScannerBackendRust {
    searching: bool,
    connecting: bool,
    ready: bool,
    scanning: bool,
    stopping: bool,
    progress: f64,
    device: QString,
    device_names: QStringList,
    device_labels: QStringList,
    modes: QStringList,
    resolutions: QList<i32>,
    sources: QStringList,
    source_kinds: QStringList,
    area_width: f64,
    area_height: f64,
    scanner: Option<Scanner>,
}

/// Emits the change signal of a read-only property only if its value is different.
macro_rules! assign {
    ($object:expr, $field:ident, $changed:ident, $value:expr) => {{
        let value = $value;
        if $object.$field != value {
            $object.as_mut().rust_mut().$field = value;
            $object.as_mut().$changed();
        }
    }};
}

fn mode_code(mode: ColorMode) -> &'static str {
    match mode {
        ColorMode::Color => "color",
        ColorMode::Gray => "gray",
        ColorMode::BlackWhite => "bw",
    }
}

fn source_code(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Flatbed => "flatbed",
        SourceKind::Feeder => "feeder",
        SourceKind::DuplexFeeder => "duplex",
    }
}

fn strings<'a>(items: impl Iterator<Item = &'a str>) -> QStringList {
    items.map(QString::from).collect()
}

/// Many devices are found twice: by their own driver and through the driverless eSCL protocol. The latter
/// delivers a page only once it is complete, so the own driver comes first for the sake of the live preview.
fn sort_devices(devices: &mut [DeviceInfo]) {
    devices.sort_by_key(|d| d.name.starts_with("airscan:") || d.name.starts_with("escl:"));
}

fn device_label(device: &DeviceInfo) -> String {
    // Some backends repeat the vendor in the model name.
    let vendor = device.vendor.trim();
    let mut model = device.model.trim();
    while !vendor.is_empty() && model.get(..vendor.len()).is_some_and(|start| start.eq_ignore_ascii_case(vendor)) {
        model = model[vendor.len()..].trim_start();
    }
    // Driverless devices give the protocol as their vendor.
    if vendor == "eSCL" || vendor == "WSD" {
        return format!("{model} ({vendor})");
    }
    if vendor.is_empty() || vendor.eq_ignore_ascii_case("noname") {
        return model.to_owned();
    }
    let vendor = if vendor.len() > 3 && vendor.chars().all(|c| c.is_ascii_uppercase()) {
        vendor[..1].to_owned() + &vendor[1..].to_lowercase()
    } else {
        vendor.to_owned()
    };
    format!("{vendor} {model}")
}

impl qobject::ScannerBackend {
    fn send(mut self: Pin<&mut Self>, command: Command) {
        if self.scanner.is_none() {
            let thread = self.qt_thread();
            let scanner = Scanner::spawn(work_folder().into(), PREVIEW.clone(), move |event| {
                // Fails only while the program is ending.
                let _ = thread.queue(move |backend| backend.handle(event));
            });
            self.as_mut().rust_mut().scanner = Some(scanner);
        }
        if let Some(scanner) = &self.scanner {
            scanner.send(command);
        }
    }

    fn search(mut self: Pin<&mut Self>) {
        if self.searching || self.scanning {
            return;
        }
        assign!(self, searching, searching_changed, true);
        self.send(Command::FindDevices);
    }

    fn select(mut self: Pin<&mut Self>, device: &QString) {
        if self.scanning {
            return;
        }
        assign!(self, ready, ready_changed, false);
        assign!(self, connecting, connecting_changed, true);
        assign!(self, device, device_changed, device.clone());
        self.send(Command::Select(device.to_string()));
    }

    fn scan(
        mut self: Pin<&mut Self>,
        mode: &QString,
        resolution: i32,
        source: &QString,
        width: f64,
        height: f64,
        brightness: i32,
        contrast: i32,
    ) {
        if !self.ready || self.scanning {
            return;
        }
        let mode = mode.to_string();
        let settings = Settings {
            mode: ColorMode::ALL.into_iter().find(|m| mode_code(*m) == mode).unwrap_or(ColorMode::Color),
            resolution: resolution.clamp(1, 9600) as u32,
            source: Some(source.to_string()).filter(|s| !s.is_empty()),
            size: (width > 0.0 && height > 0.0).then_some((width, height)),
            brightness,
            contrast,
        };
        assign!(self, progress, progress_changed, 0.0);
        assign!(self, scanning, scanning_changed, true);
        self.send(Command::Scan(settings));
    }

    fn stop(mut self: Pin<&mut Self>) {
        if self.scanning
            && let Some(scanner) = &self.scanner
        {
            scanner.cancel();
            assign!(self, stopping, stopping_changed, true);
        }
    }

    fn report(self: Pin<&mut Self>, error: &Error) {
        if *error != Error::Cancelled {
            self.failed(error.code().into(), error.detail().into());
        }
    }

    fn handle(mut self: Pin<&mut Self>, event: Event) {
        match event {
            Event::Devices(result) => {
                let mut devices = result.unwrap_or_default();
                sort_devices(&mut devices);
                let labels: Vec<_> = devices.iter().map(device_label).collect();
                assign!(self, device_labels, device_labels_changed, strings(labels.iter().map(String::as_str)));
                assign!(self, device_names, device_names_changed, strings(devices.iter().map(|d| d.name.as_str())));
                assign!(self, searching, searching_changed, false);
                if devices.is_empty() {
                    self.as_mut().report(&Error::NoDevice);
                }
                self.searched();
            }
            Event::Selected(Ok(capabilities)) => {
                self.as_mut().describe(&capabilities);
                assign!(self, connecting, connecting_changed, false);
                assign!(self, ready, ready_changed, true);
            }
            Event::Selected(Err(error)) => {
                assign!(self, connecting, connecting_changed, false);
                self.report(&error);
            }
            Event::Progress(progress) => {
                assign!(self, progress, progress_changed, progress);
                self.preview_changed();
            }
            Event::Page(image) => {
                let format = QString::from(page_model::format_code(image.format));
                let path = QString::from(&*image.path.to_string_lossy());
                self.page_scanned(path, image.width as i32, image.height as i32, image.dpi as i32, format);
            }
            Event::Finished(result) => {
                assign!(self, stopping, stopping_changed, false);
                assign!(self, scanning, scanning_changed, false);
                if let Err(error) = result {
                    if error == Error::NoDevice {
                        assign!(self, ready, ready_changed, false);
                    }
                    self.report(&error);
                }
            }
        }
    }

    fn describe(mut self: Pin<&mut Self>, capabilities: &Capabilities) {
        assign!(self, modes, modes_changed, strings(capabilities.modes.iter().map(|&m| mode_code(m))));
        assign!(self, resolutions, resolutions_changed, capabilities.resolutions.iter().map(|&r| r as i32).collect());
        assign!(self, source_kinds, source_kinds_changed, strings(capabilities.sources.iter().map(|s| source_code(s.kind))));
        assign!(self, sources, sources_changed, strings(capabilities.sources.iter().map(|s| s.name.as_str())));
        assign!(self, area_width, area_width_changed, capabilities.width);
        assign!(self, area_height, area_height_changed, capabilities.height);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, vendor: &str, model: &str) -> DeviceInfo {
        DeviceInfo { name: name.into(), vendor: vendor.into(), model: model.into() }
    }

    #[test]
    fn labels_do_not_repeat_the_vendor() {
        assert_eq!(device_label(&device("pixma:1", "CANON", "Canon PIXMA MG3600 Series")), "Canon PIXMA MG3600 Series");
        assert_eq!(
            device_label(&device("airscan:e0", "eSCL", "Canon MG3600 Bonjour service (USB)")),
            "Canon MG3600 Bonjour service (USB) (eSCL)"
        );
        assert_eq!(device_label(&device("epson2:1", "Epson", "GT-1500")), "Epson GT-1500");
        assert_eq!(device_label(&device("x:1", "HP", "HP Scanjet")), "HP Scanjet");
    }

    #[test]
    fn own_drivers_come_first() {
        let mut devices = [device("airscan:e0", "", ""), device("pixma:1", "", "")];
        sort_devices(&mut devices);
        assert_eq!(devices[0].name, "pixma:1");
    }
}
