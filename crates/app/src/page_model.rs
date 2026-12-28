//! The pages of the current document, as a list model for the interface, and everything that is done with them.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
    }

    unsafe extern "C++Qt" {
        include!(<QtCore/QAbstractListModel>);
        #[qobject]
        type QAbstractListModel;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(i32, count, READ, NOTIFY)]
        /// There are pages or changes that have not been saved.
        #[qproperty(bool, modified, READ, NOTIFY)]
        #[qproperty(bool, cropping, READ, NOTIFY)]
        #[qproperty(bool, exporting, READ, NOTIFY)]
        /// Finished pages of the running export.
        #[qproperty(i32, exported, READ, NOTIFY)]
        #[qproperty(i32, export_total, cxx_name = "exportTotal", READ, NOTIFY)]
        /// Installed languages for text recognition.
        #[qproperty(QStringList, languages, READ, NOTIFY)]
        type PageModel = super::PageModelRust;

        #[qinvokable]
        fn append(self: Pin<&mut PageModel>, path: &QString, width: i32, height: i32, dpi: i32, format: &QString);
        #[qinvokable]
        fn rotate(self: Pin<&mut PageModel>, row: i32, degrees: i32);
        #[qinvokable]
        fn reorder(self: Pin<&mut PageModel>, from: i32, to: i32);
        #[qinvokable]
        fn remove(self: Pin<&mut PageModel>, row: i32);
        /// Brings the last removed page back and returns its row, or -1.
        #[qinvokable]
        #[cxx_name = "undoRemove"]
        fn undo_remove(self: Pin<&mut PageModel>) -> i32;
        /// Cuts a page to an area given as fractions of the page as it is shown.
        #[qinvokable]
        fn crop(self: Pin<&mut PageModel>, row: i32, x: f64, y: f64, width: f64, height: f64);
        #[qinvokable]
        #[cxx_name = "undoCrop"]
        fn undo_crop(self: Pin<&mut PageModel>, row: i32);
        #[qinvokable]
        fn clear(self: Pin<&mut PageModel>);

        #[qinvokable]
        #[cxx_name = "loadLanguages"]
        fn load_languages(self: Pin<&mut PageModel>);
        #[qinvokable]
        #[cxx_name = "fileExists"]
        fn file_exists(self: &PageModel, folder: &QString, name: &QString) -> bool;
        #[qinvokable]
        #[cxx_name = "folderExists"]
        fn folder_exists(self: &PageModel, folder: &QString) -> bool;
        /// Saves the pages `first` to `last`. Without `languages` the PDF contains no searchable text.
        #[qinvokable]
        #[cxx_name = "exportPdf"]
        fn export_pdf(
            self: Pin<&mut PageModel>,
            folder: &QString,
            name: &QString,
            first: i32,
            last: i32,
            reduce: bool,
            languages: &QString,
        );
        #[qinvokable]
        #[cxx_name = "stopExport"]
        fn stop_export(self: Pin<&mut PageModel>);

        #[qsignal]
        fn saved(self: Pin<&mut PageModel>, path: QString, complete: bool);
        #[qsignal]
        fn failed(self: Pin<&mut PageModel>, code: QString, detail: QString);

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &PageModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &PageModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &PageModel) -> QHash_i32_QByteArray;
    }

    extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut PageModel>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut PageModel>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        unsafe fn begin_remove_rows(self: Pin<&mut PageModel>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        unsafe fn end_remove_rows(self: Pin<&mut PageModel>);
        #[inherit]
        #[cxx_name = "beginMoveRows"]
        unsafe fn begin_move_rows(
            self: Pin<&mut PageModel>,
            source: &QModelIndex,
            first: i32,
            last: i32,
            target: &QModelIndex,
            child: i32,
        ) -> bool;
        #[inherit]
        #[cxx_name = "endMoveRows"]
        unsafe fn end_move_rows(self: Pin<&mut PageModel>);
        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut PageModel>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut PageModel>);
    }

    unsafe extern "RustQt" {
        #[inherit]
        fn index(self: &PageModel, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[inherit]
        #[qsignal]
        #[cxx_name = "dataChanged"]
        fn data_changed(self: Pin<&mut PageModel>, top_left: &QModelIndex, bottom_right: &QModelIndex, roles: &QList_i32);
    }

    impl cxx_qt::Threading for PageModel {}
}

use crate::work_folder;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QStringList, QUrl, QVariant};
use scanr_core::Error;
use scanr_core::document::{ExportOptions, Page, export_pdf};
use scanr_core::page::{Format, PageImage, Rotation, area_on_image};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone)]
struct Entry {
    /// Identifies the page while others are moved or removed around it.
    id: u32,
    page: Page,
    /// The image before it was cropped.
    uncropped: Option<PageImage>,
}

#[derive(Default)]
pub struct PageModelRust {
    count: i32,
    modified: bool,
    cropping: bool,
    exporting: bool,
    exported: i32,
    export_total: i32,
    languages: QStringList,
    entries: Vec<Entry>,
    last_id: u32,
    removed: Option<(usize, Entry)>,
    stop_export: Arc<AtomicBool>,
}

/// Role numbers and the property names of the list delegates.
const ROLES: [(i32, &str); 7] =
    [(257, "source"), (258, "turn"), (259, "imageWidth"), (260, "imageHeight"), (261, "dpi"), (262, "cropped"), (263, "pageId")];

macro_rules! assign {
    ($object:expr, $field:ident, $changed:ident, $value:expr) => {{
        let value = $value;
        if $object.$field != value {
            $object.as_mut().rust_mut().$field = value;
            $object.as_mut().$changed();
        }
    }};
}

pub fn format_code(format: Format) -> &'static str {
    match format {
        Format::Jpeg { components: 3 } => "color",
        Format::Jpeg { .. } => "gray",
        Format::Bilevel => "bw",
    }
}

fn format_from_code(code: &str) -> Format {
    match code {
        "color" => Format::Jpeg { components: 3 },
        "gray" => Format::Jpeg { components: 1 },
        _ => Format::Bilevel,
    }
}

/// The file a document is saved to. The name gets the ending `.pdf` if it does not have it yet.
fn target_file(folder: &QString, name: &QString) -> PathBuf {
    let name = name.to_string();
    let name = name.trim();
    let ending = if name.to_lowercase().ends_with(".pdf") { "" } else { ".pdf" };
    Path::new(&folder.to_string()).join(format!("{name}{ending}"))
}

impl qobject::PageModel {
    fn row(&self, row: i32) -> Option<usize> {
        usize::try_from(row).ok().filter(|&r| r < self.entries.len())
    }

    fn update_count(mut self: Pin<&mut Self>) {
        let count = self.entries.len() as i32;
        assign!(self, count, count_changed, count);
    }

    fn set_modified(mut self: Pin<&mut Self>, modified: bool) {
        assign!(self, modified, modified_changed, modified);
    }

    fn row_changed(mut self: Pin<&mut Self>, row: usize) {
        let index = self.index(row as i32, 0, &QModelIndex::default());
        self.as_mut().data_changed(&index, &index, &QList::default());
        self.set_modified(true);
    }

    fn insert(mut self: Pin<&mut Self>, row: usize, entry: Entry) {
        unsafe {
            self.as_mut().begin_insert_rows(&QModelIndex::default(), row as i32, row as i32);
            self.as_mut().rust_mut().entries.insert(row, entry);
            self.as_mut().end_insert_rows();
        }
        self.as_mut().update_count();
        self.set_modified(true);
    }

    fn append(mut self: Pin<&mut Self>, path: &QString, width: i32, height: i32, dpi: i32, format: &QString) {
        let image = PageImage {
            path: path.to_string().into(),
            width: width as u32,
            height: height as u32,
            dpi: dpi as u32,
            format: format_from_code(&format.to_string()),
        };
        let id = self.last_id + 1;
        self.as_mut().rust_mut().last_id = id;
        let row = self.entries.len();
        self.insert(row, Entry { id, page: Page { image, rotation: Rotation::None }, uncropped: None });
    }

    fn rotate(mut self: Pin<&mut Self>, row: i32, degrees: i32) {
        let Some(row) = self.row(row) else { return };
        {
            let mut this = self.as_mut().rust_mut();
            let page = &mut this.entries[row].page;
            page.rotation = Rotation::from_degrees(page.rotation.degrees() + degrees);
        }
        self.row_changed(row);
    }

    fn reorder(mut self: Pin<&mut Self>, from: i32, to: i32) {
        let (Some(from), Some(to)) = (self.row(from), self.row(to)) else { return };
        if from == to {
            return;
        }
        // Qt expects the row in front of which the page is inserted, counted before it is taken out.
        let child = if to > from { to + 1 } else { to } as i32;
        let root = QModelIndex::default();
        unsafe {
            if self.as_mut().begin_move_rows(&root, from as i32, from as i32, &root, child) {
                let mut this = self.as_mut().rust_mut();
                let entry = this.entries.remove(from);
                this.entries.insert(to, entry);
                self.as_mut().end_move_rows();
            }
        }
        self.set_modified(true);
    }

    fn remove(mut self: Pin<&mut Self>, row: i32) {
        let Some(row) = self.row(row) else { return };
        unsafe {
            self.as_mut().begin_remove_rows(&QModelIndex::default(), row as i32, row as i32);
            let entry = self.as_mut().rust_mut().entries.remove(row);
            self.as_mut().rust_mut().removed = Some((row, entry));
            self.as_mut().end_remove_rows();
        }
        self.as_mut().update_count();
        let any = !self.entries.is_empty();
        self.set_modified(any);
    }

    fn undo_remove(mut self: Pin<&mut Self>) -> i32 {
        let Some((row, entry)) = self.as_mut().rust_mut().removed.take() else { return -1 };
        let row = row.min(self.entries.len());
        self.insert(row, entry);
        row as i32
    }

    fn crop(mut self: Pin<&mut Self>, row: i32, x: f64, y: f64, width: f64, height: f64) {
        let Some(row) = self.row(row) else { return };
        if self.cropping {
            return;
        }
        let entry = self.entries[row].clone();
        let area = area_on_image(&entry.page.image, entry.page.rotation, x, y, width, height);
        let serial = self.last_id + 1;
        self.as_mut().rust_mut().last_id = serial;
        let target = work_folder().join(format!("crop-{serial:04}.{}", entry.page.image.extension()));
        assign!(self, cropping, cropping_changed, true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let result = entry.page.image.crop(area, &target);
            let _ = thread.queue(move |mut model| {
                assign!(model, cropping, cropping_changed, false);
                match result {
                    Ok(image) => model.replace_image(entry.id, image, Some(entry.uncropped.unwrap_or(entry.page.image))),
                    Err(e) => model.report(&e),
                }
            });
        });
    }

    fn undo_crop(self: Pin<&mut Self>, row: i32) {
        let Some(row) = self.row(row) else { return };
        let entry = self.entries[row].clone();
        if let Some(image) = entry.uncropped {
            self.replace_image(entry.id, image, None);
        }
    }

    fn replace_image(mut self: Pin<&mut Self>, id: u32, image: PageImage, uncropped: Option<PageImage>) {
        let Some(row) = self.entries.iter().position(|e| e.id == id) else { return };
        {
            let mut this = self.as_mut().rust_mut();
            let entry = &mut this.entries[row];
            entry.page.image = image;
            entry.uncropped = uncropped;
        }
        self.row_changed(row);
    }

    fn clear(mut self: Pin<&mut Self>) {
        unsafe {
            self.as_mut().begin_reset_model();
            let entries = std::mem::take(&mut self.as_mut().rust_mut().entries);
            self.as_mut().rust_mut().removed = None;
            self.as_mut().end_reset_model();
            for image in entries.into_iter().flat_map(|e| [Some(e.page.image), e.uncropped]).flatten() {
                let _ = std::fs::remove_file(image.path);
            }
        }
        self.as_mut().update_count();
        self.set_modified(false);
    }

    fn load_languages(self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let languages = scanr_core::ocr::languages();
            let _ = thread.queue(move |mut model| {
                let list: QStringList = languages.iter().map(|l| QString::from(l.as_str())).collect();
                assign!(model, languages, languages_changed, list);
            });
        });
    }

    fn file_exists(&self, folder: &QString, name: &QString) -> bool {
        target_file(folder, name).exists()
    }

    fn folder_exists(&self, folder: &QString) -> bool {
        Path::new(&folder.to_string()).is_dir()
    }

    fn export_pdf(mut self: Pin<&mut Self>, folder: &QString, name: &QString, first: i32, last: i32, reduce: bool, languages: &QString) {
        let (Some(first), Some(last)) = (self.row(first), self.row(last)) else { return };
        if self.exporting || last < first {
            return;
        }
        let pages: Vec<Page> = self.entries[first..=last].iter().map(|e| e.page.clone()).collect();
        let complete = pages.len() == self.entries.len();
        let target = target_file(folder, name);
        let languages = languages.to_string();
        let options = ExportOptions {
            title: target.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            reduce,
            languages: Some(languages).filter(|l| !l.is_empty()),
            work_folder: work_folder().into(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().stop_export = stop.clone();
        assign!(self, exported, exported_changed, 0);
        assign!(self, export_total, export_total_changed, pages.len() as i32);
        assign!(self, exporting, exporting_changed, true);
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let reporter = std::sync::Mutex::new(&thread);
            let result = export_pdf(&pages, &target, &options, &stop, &|done| {
                let _ = reporter.lock().unwrap().queue(move |mut model| assign!(model, exported, exported_changed, done as i32));
            });
            let _ = thread.queue(move |mut model| {
                assign!(model, exporting, exporting_changed, false);
                match result {
                    Ok(()) => {
                        // Changes made while the export was running are not in the file.
                        let unchanged = complete
                            && model.entries.len() == pages.len()
                            && model.entries.iter().zip(&pages).all(|(entry, page)| entry.page == *page);
                        if unchanged {
                            model.as_mut().set_modified(false);
                        }
                        model.saved(QString::from(&*target.to_string_lossy()), complete);
                    }
                    Err(e) => model.report(&e),
                }
            });
        });
    }

    fn stop_export(self: Pin<&mut Self>) {
        self.stop_export.store(true, Ordering::Relaxed);
    }

    fn report(self: Pin<&mut Self>, error: &Error) {
        if *error != Error::Cancelled {
            self.failed(error.code().into(), error.detail().into());
        }
    }

    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.entries.len() as i32
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(entry) = self.row(index.row()).map(|row| &self.entries[row]) else { return QVariant::default() };
        let image = &entry.page.image;
        match ROLES.iter().find(|r| r.0 == role).map(|r| r.1) {
            Some("source") => QVariant::from(&QUrl::from_local_file(&QString::from(&*image.path.to_string_lossy()))),
            Some("turn") => QVariant::from(&entry.page.rotation.degrees()),
            Some("imageWidth") => QVariant::from(&(image.width as i32)),
            Some("imageHeight") => QVariant::from(&(image.height as i32)),
            Some("dpi") => QVariant::from(&(image.dpi as i32)),
            Some("cropped") => QVariant::from(&entry.uncropped.is_some()),
            Some("pageId") => QVariant::from(&(entry.id as i32)),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::default();
        for (role, name) in ROLES {
            names.insert(role, QByteArray::from(name));
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_get_exactly_one_ending() {
        let file = |name: &str| target_file(&"/tmp".into(), &name.into()).to_string_lossy().into_owned();
        assert_eq!(file("Brief"), "/tmp/Brief.pdf");
        assert_eq!(file(" Brief.PDF "), "/tmp/Brief.PDF");
        assert_eq!(file("Version 1.2"), "/tmp/Version 1.2.pdf");
    }

    #[test]
    fn formats_survive_the_way_through_the_interface() {
        for format in [Format::Jpeg { components: 3 }, Format::Jpeg { components: 1 }, Format::Bilevel] {
            assert_eq!(format_from_code(format_code(format)), format);
        }
    }
}
