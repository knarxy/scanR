//! The scan engine behind scanR. It has no dependency on Qt, so it can be built and tested on its own.

pub mod document;
pub mod jpeg;
pub mod ocr;
pub mod page;
pub mod pdf;
pub mod pipeline;
pub mod sane;
pub mod scanner;

use std::fmt;

/// Everything that can go wrong, in categories the user interface can explain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NoDevice,
    DeviceBusy,
    AccessDenied,
    CoverOpen,
    PaperJam,
    FeederEmpty,
    Disconnected,
    Cancelled,
    /// The scanner sends an image format scanR does not handle.
    Unsupported(String),
    Scanner(String),
    Image(String),
    Ocr(String),
    Io(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// A stable identifier that the user interface maps to a translated message.
    pub fn code(&self) -> &'static str {
        match self {
            Error::NoDevice => "no-device",
            Error::DeviceBusy => "busy",
            Error::AccessDenied => "access-denied",
            Error::CoverOpen => "cover-open",
            Error::PaperJam => "jam",
            Error::FeederEmpty => "feeder-empty",
            Error::Disconnected => "disconnected",
            Error::Cancelled => "cancelled",
            Error::Unsupported(_) => "unsupported",
            Error::Scanner(_) => "scanner",
            Error::Image(_) => "image",
            Error::Ocr(_) => "ocr",
            Error::Io(_) => "io",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Error::Unsupported(s) | Error::Scanner(s) | Error::Image(s) | Error::Ocr(s) | Error::Io(s) => s,
            _ => "",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.detail() {
            "" => f.write_str(self.code()),
            detail => write!(f, "{}: {detail}", self.code()),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}
