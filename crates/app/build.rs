use cxx_qt_build::{CxxQtBuilder, QmlModule};
use std::path::Path;

fn files(folder: &str, extension: &str) -> Vec<String> {
    println!("cargo:rerun-if-changed={folder}");
    let mut found: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == extension))
        .map(|path| path.to_str().unwrap().to_owned())
        .collect();
    found.sort();
    found
}

/// Lists the interface, icons and translations as Qt resources below `:/scanr/`.
///
/// The QML files are not given to [`QmlModule`], because it would compile them to code that only runs with the
/// exact minor version of Qt it was built with. This way the program survives updates of Qt.
fn resources() -> String {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let mut entries = String::new();
    for file in [files("qml", "qml"), files("icons", "svg"), files("i18n", "qm")].concat() {
        println!("cargo:rerun-if-changed={file}");
        entries += &format!("<file alias=\"{file}\">{root}/{file}</file>\n");
    }
    let qrc = Path::new(&std::env::var("OUT_DIR").unwrap()).join("scanr.qrc");
    std::fs::write(&qrc, format!("<RCC><qresource prefix=\"/scanr\">\n{entries}</qresource></RCC>\n")).unwrap();
    qrc.to_str().unwrap().to_owned()
}

fn main() {
    println!("cargo:rerun-if-changed=cpp/application.cpp");
    CxxQtBuilder::new_qml_module(QmlModule::new("org.scanr"))
        .qt_module("Quick")
        .qt_module("QuickControls2")
        .qt_module("Widgets")
        .files(["src/live_preview.rs", "src/page_model.rs", "src/scanner_backend.rs"])
        .cpp_file("cpp/application.cpp")
        .qrc(resources())
        .build();
}
