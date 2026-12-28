//! Runs the whole engine against SANE's virtual test scanner. Every case is a process of its own, because
//! the test scanner reads its behaviour from a configuration file when the library starts.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Case {
    folder: PathBuf,
}

impl Case {
    fn new(name: &str, config: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("scanr-engine-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("dll.conf"), "test\n").unwrap();
        std::fs::write(folder.join("test.conf"), format!("number_of_devices 1\nbr_x 200\nbr_y 200\n{config}\n")).unwrap();
        Self { folder }
    }

    fn pdf(&self) -> PathBuf {
        self.folder.join("result.pdf")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_scanr-cli"))
            .env("SANE_CONFIG_DIR", &self.folder)
            .env("TMPDIR", &self.folder)
            .args(args)
            .output()
            .unwrap()
    }

    fn scan(&self, args: &[&str]) -> Output {
        let pdf = self.pdf();
        self.run(&[&["scan", "test:0", pdf.to_str().unwrap()], args].concat())
    }

    fn scan_ok(&self, args: &[&str]) -> Vec<Vec<String>> {
        let output = self.scan(args);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        images(&self.pdf())
    }

    /// Nothing may be left in the working folder, whatever happened.
    fn assert_clean(&self) {
        let left: Vec<_> = std::fs::read_dir(self.folder.join("scanr-cli")).map(|d| d.flatten().collect()).unwrap_or_default();
        assert!(left.is_empty(), "{left:?}");
        assert!(!self.pdf().exists());
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Width, height, colour space, components, bits and encoding of all images, as an independent program sees them.
fn images(pdf: &Path) -> Vec<Vec<String>> {
    let output = Command::new("pdfimages").arg("-list").arg(pdf).output().expect("the tests need poppler-utils");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(2)
        .map(|l| l.split_whitespace().skip(3).take(6).map(Into::into).collect())
        .collect()
}

#[test]
fn lists_and_describes_the_scanner() {
    let case = Case::new("info", "");
    assert!(String::from_utf8_lossy(&case.run(&["list"]).stdout).contains("test:0"));
    let info = String::from_utf8_lossy(&case.run(&["info", "test:0"]).stdout).into_owned();
    for expected in ["Color", "Gray", "BlackWhite", "Feeder", "width: 200.0", "600"] {
        assert!(info.contains(expected), "{expected} is missing in {info}");
    }
}

#[test]
fn scans_all_modes() {
    let case = Case::new("modes", "test-picture \"Color pattern\"");
    assert_eq!(case.scan_ok(&["--dpi", "100", "--size", "127x127"]), [["500", "500", "rgb", "3", "8", "jpeg"]]);
    assert_eq!(case.scan_ok(&["--dpi", "100", "--size", "127x127", "--mode", "gray"]), [["500", "500", "gray", "1", "8", "jpeg"]]);
    assert_eq!(case.scan_ok(&["--dpi", "100", "--size", "127x127", "--mode", "bw"]), [["500", "500", "gray", "1", "1", "image"]]);
}

#[test]
fn reads_all_pages_of_a_feeder() {
    let case = Case::new("feeder", "");
    let pages = case.scan_ok(&["--dpi", "75", "--source", "Automatic Document Feeder"]);
    assert_eq!(pages.len(), 10);
}

#[test]
fn copes_with_unknown_length_and_tiny_reads() {
    let case = Case::new("hand", "hand-scanner true\nread-limit true\nread-limit-size 7");
    let pages = case.scan_ok(&["--dpi", "50", "--mode", "gray"]);
    assert_eq!(pages.len(), 1);
}

#[test]
fn sixteen_bit_defaults_are_reduced() {
    let case = Case::new("deep", "depth 16");
    assert_eq!(case.scan_ok(&["--dpi", "75", "--mode", "gray"])[0][4], "8");
}

#[test]
fn errors_are_named_and_leave_nothing_behind() {
    for (status, code) in [
        ("SANE_STATUS_JAMMED", "jam"),
        ("SANE_STATUS_COVER_OPEN", "cover-open"),
        ("SANE_STATUS_IO_ERROR", "disconnected"),
        ("SANE_STATUS_DEVICE_BUSY", "busy"),
        ("SANE_STATUS_ACCESS_DENIED", "access-denied"),
    ] {
        let case = Case::new(code, &format!("read-status-code \"{status}\""));
        let output = case.scan(&["--dpi", "50"]);
        assert!(!output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stderr).lines().last(), Some(code));
        case.assert_clean();
    }
}

#[test]
fn a_missing_scanner_is_reported() {
    let case = Case::new("missing", "");
    let output = case.run(&["info", "test:7"]);
    assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), "no-device");
}

/// Drivers must not be unloaded while the scan thread still has something of theirs to clean up.
#[test]
fn ends_cleanly_with_drivers_that_clean_up_after_the_thread() {
    let case = Case::new("cleanup", "");
    std::fs::write(case.folder.join("dll.conf"), "cleaner\n").unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/thread_cleanup_driver.c");
    let built =
        Command::new("cc").args(["-shared", "-fPIC", "-o"]).arg(case.folder.join("libsane-cleaner.so.1")).arg(source).status().unwrap();
    assert!(built.success());
    let output = Command::new(env!("CARGO_BIN_EXE_scanr-cli"))
        .env("SANE_CONFIG_DIR", &case.folder)
        .env("LD_LIBRARY_PATH", &case.folder)
        .env("TMPDIR", &case.folder)
        .arg("list")
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?} {}", output.status, String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "cleaner:0\tExample Cleaner\n");
}
