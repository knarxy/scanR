//! scanR: lightweight document scanning for KDE Plasma.
//!
//! The interface is written in QML (`qml/`), everything else in Rust. The scan engine lives in `scanr-core`.

mod live_preview;
mod page_model;
mod scanner_backend;

use scanr_core::document::Session;
use scanr_core::pipeline::SharedPreview;
use std::ffi::{CStr, CString, c_char, c_int};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};

/// The page that is being scanned. Written by the scan thread, drawn by [`live_preview`].
static PREVIEW: LazyLock<SharedPreview> = LazyLock::new(SharedPreview::default);

/// Where the pages of this running program are stored.
static WORK_FOLDER: OnceLock<PathBuf> = OnceLock::new();

fn work_folder() -> &'static Path {
    WORK_FOLDER.get().expect("set at the start of main")
}

const VERSION: &CStr = match CStr::from_bytes_with_nul(concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes()) {
    Ok(version) => version,
    Err(_) => unreachable!(),
};

const COLORS: &str = include_str!("../data/neutral.colors");

unsafe extern "C" {
    fn scanr_run_application(argc: c_int, argv: *mut *mut c_char, version: *const c_char, scheme: *const c_char) -> c_int;
}

fn user_folder(variable: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute()) {
        Some(folder) => folder.join("scanr"),
        None => std::env::home_dir().unwrap_or_else(std::env::temp_dir).join(fallback).join("scanr"),
    }
}

/// The window decoration is drawn by KWin, which can only read the colours from a file.
fn install_colors() -> std::io::Result<PathBuf> {
    let folder = user_folder("XDG_DATA_HOME", ".local/share");
    let file = folder.join("neutral.colors");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(COLORS) {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(&file, COLORS)?;
    }
    Ok(file)
}

fn main() {
    let session = match Session::create(&user_folder("XDG_CACHE_HOME", ".cache")) {
        Ok(session) => session,
        Err(e) => {
            eprintln!("scanr: {e}");
            std::process::exit(1);
        }
    };
    WORK_FOLDER.set(session.folder().into()).expect("set only once");
    let scheme = install_colors().map(|p| CString::new(p.as_os_str().as_bytes()).unwrap_or_default()).unwrap_or_else(|e| {
        eprintln!("scanr: cannot store the colour scheme: {e}");
        CString::default()
    });

    // Qt keeps pointers to the arguments, so they have to outlive the application.
    let arguments: Vec<CString> = std::env::args_os().filter_map(|a| CString::new(a.into_vec()).ok()).collect();
    let mut pointers: Vec<*mut c_char> = arguments.iter().map(|a| a.as_ptr().cast_mut()).chain([std::ptr::null_mut()]).collect();
    let code = unsafe { scanr_run_application(arguments.len() as c_int, pointers.as_mut_ptr(), VERSION.as_ptr(), scheme.as_ptr()) };
    drop(session);
    std::process::exit(code);
}
