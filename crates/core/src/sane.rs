//! Safe wrapper around the parts of the SANE API that scanR needs.
//!
//! SANE is not thread safe. All calls have to come from the one thread that owns the [`Sane`] value,
//! which the types enforce by being neither `Send` nor `Sync`.

use crate::{Error, Result};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::marker::PhantomData;

mod ffi {
    use super::*;

    #[repr(C)]
    pub struct Device {
        pub name: *const c_char,
        pub vendor: *const c_char,
        pub model: *const c_char,
        pub kind: *const c_char,
    }

    #[repr(C)]
    pub struct Range {
        pub min: c_int,
        pub max: c_int,
        pub quant: c_int,
    }

    #[repr(C)]
    pub union Constraint {
        pub strings: *const *const c_char,
        pub words: *const c_int,
        pub range: *const Range,
    }

    #[repr(C)]
    pub struct OptionDescriptor {
        pub name: *const c_char,
        pub title: *const c_char,
        pub desc: *const c_char,
        pub kind: c_int,
        pub unit: c_int,
        pub size: c_int,
        pub cap: c_int,
        pub constraint_kind: c_int,
        pub constraint: Constraint,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct Parameters {
        pub format: c_int,
        pub last_frame: c_int,
        pub bytes_per_line: c_int,
        pub pixels_per_line: c_int,
        pub lines: c_int,
        pub depth: c_int,
    }

    unsafe extern "C" {
        pub fn sane_init(version: *mut c_int, authorize: *const c_void) -> c_int;
        pub fn sane_exit();
        pub fn sane_get_devices(list: *mut *const *const Device, local_only: c_int) -> c_int;
        pub fn sane_open(name: *const c_char, handle: *mut *mut c_void) -> c_int;
        pub fn sane_close(handle: *mut c_void);
        pub fn sane_get_option_descriptor(handle: *mut c_void, option: c_int) -> *const OptionDescriptor;
        pub fn sane_control_option(handle: *mut c_void, option: c_int, action: c_int, value: *mut c_void, info: *mut c_int) -> c_int;
        pub fn sane_get_parameters(handle: *mut c_void, params: *mut Parameters) -> c_int;
        pub fn sane_start(handle: *mut c_void) -> c_int;
        pub fn sane_read(handle: *mut c_void, data: *mut u8, max: c_int, len: *mut c_int) -> c_int;
        pub fn sane_cancel(handle: *mut c_void);
        pub fn sane_strstatus(status: c_int) -> *const c_char;
    }
}

const STATUS_GOOD: c_int = 0;
const STATUS_EOF: c_int = 5;
const ACTION_GET: c_int = 0;
const ACTION_SET: c_int = 1;
const CAP_SOFT_SELECT: c_int = 1;
const CAP_INACTIVE: c_int = 1 << 5;
const FIXED_ONE: f64 = 65536.0;

fn text(ptr: *const c_char) -> String {
    if ptr.is_null() { String::new() } else { unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned() }
}

fn check(status: c_int) -> Result<()> {
    Err(match status {
        STATUS_GOOD => return Ok(()),
        2 => Error::Cancelled,
        3 => Error::DeviceBusy,
        // Backends report a vanished device as "invalid" when opening it.
        4 => Error::Scanner(text(unsafe { ffi::sane_strstatus(status) })),
        6 => Error::PaperJam,
        7 => Error::FeederEmpty,
        8 => Error::CoverOpen,
        9 => Error::Disconnected,
        11 => Error::AccessDenied,
        _ => Error::Scanner(text(unsafe { ffi::sane_strstatus(status) })),
    })
}

/// Unloads SANE with all its drivers when it is dropped.
///
/// Libraries used by the drivers (libxml2, for example) register functions that clean up when a thread ends.
/// If the drivers are unloaded before that, the ending thread jumps into code that is gone and the program
/// crashes. So this has to be dropped after the thread that used SANE has ended.
#[must_use]
pub struct Unload(());

impl Drop for Unload {
    fn drop(&mut self) {
        unsafe { ffi::sane_exit() };
    }
}

/// The initialised SANE library. It must stay on its thread and must not be used after [`Unload`] was dropped.
#[derive(Clone)]
pub struct Sane {
    _not_send: PhantomData<*const ()>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub vendor: String,
    pub model: String,
}

impl Sane {
    pub fn init() -> Result<(Self, Unload)> {
        let mut version = 0;
        check(unsafe { ffi::sane_init(&mut version, std::ptr::null()) })?;
        Ok((Self { _not_send: PhantomData }, Unload(())))
    }

    /// Searches for scanners. This can take several seconds because backends also ask the network.
    pub fn devices(&self) -> Result<Vec<DeviceInfo>> {
        let mut list = std::ptr::null();
        check(unsafe { ffi::sane_get_devices(&mut list, 0) })?;
        let mut found = Vec::new();
        if list.is_null() {
            return Ok(found);
        }
        let mut entry = list;
        while let Some(device) = unsafe { (*entry).as_ref() } {
            found.push(DeviceInfo { name: text(device.name), vendor: text(device.vendor), model: text(device.model) });
            entry = unsafe { entry.add(1) };
        }
        Ok(found)
    }

    pub fn open(&self, name: &str) -> Result<Handle> {
        let name = CString::new(name).map_err(|_| Error::NoDevice)?;
        let mut raw = std::ptr::null_mut();
        check(unsafe { ffi::sane_open(name.as_ptr(), &mut raw) })?;
        Ok(Handle { raw })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Constraint {
    None,
    Range { min: f64, max: f64 },
    Numbers(Vec<f64>),
    Strings(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Fixed,
    String,
    Button,
    Group,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OptionInfo {
    index: c_int,
    pub name: String,
    pub kind: Kind,
    /// Geometry options are given in millimetres by most backends and in pixels by a few.
    pub in_pixels: bool,
    pub usable: bool,
    size: usize,
    pub constraint: Constraint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Gray,
    Rgb,
    /// One of three separate colour passes.
    SingleColor,
}

#[derive(Debug, Clone, Copy)]
pub struct Parameters {
    pub frame: Frame,
    pub bytes_per_line: usize,
    pub pixels_per_line: u32,
    /// `None` if the device only knows the length once the page is through.
    pub lines: Option<u32>,
    pub depth: u8,
}

/// An opened scanner.
pub struct Handle {
    raw: *mut c_void,
}

impl Handle {
    pub fn options(&self) -> Vec<OptionInfo> {
        let mut options = Vec::new();
        // Option 0 holds the number of options; the descriptors end with a null pointer.
        for index in 1.. {
            let Some(raw) = (unsafe { ffi::sane_get_option_descriptor(self.raw, index).as_ref() }) else { break };
            let kind = match raw.kind {
                0 => Kind::Bool,
                1 => Kind::Int,
                2 => Kind::Fixed,
                3 => Kind::String,
                4 => Kind::Button,
                _ => Kind::Group,
            };
            let number = |word: c_int| if kind == Kind::Fixed { f64::from(word) / FIXED_ONE } else { f64::from(word) };
            let constraint = unsafe {
                match raw.constraint_kind {
                    1 if !raw.constraint.range.is_null() => {
                        let range = &*raw.constraint.range;
                        Constraint::Range { min: number(range.min), max: number(range.max) }
                    }
                    2 if !raw.constraint.words.is_null() => {
                        let words = raw.constraint.words;
                        Constraint::Numbers((1..=*words as usize).map(|i| number(*words.add(i))).collect())
                    }
                    3 if !raw.constraint.strings.is_null() => {
                        let mut entry = raw.constraint.strings;
                        let mut strings = Vec::new();
                        while !(*entry).is_null() {
                            strings.push(text(*entry));
                            entry = entry.add(1);
                        }
                        Constraint::Strings(strings)
                    }
                    _ => Constraint::None,
                }
            };
            options.push(OptionInfo {
                index,
                name: text(raw.name),
                kind,
                in_pixels: raw.unit == 1,
                usable: raw.cap & CAP_INACTIVE == 0 && raw.cap & CAP_SOFT_SELECT != 0,
                size: raw.size.max(0) as usize,
                constraint,
            });
        }
        options
    }

    pub fn option(&self, name: &str) -> Option<OptionInfo> {
        self.options().into_iter().find(|o| o.name == name && o.usable)
    }

    fn control(&self, option: &OptionInfo, action: c_int, value: *mut c_void) -> Result<()> {
        let mut info = 0;
        check(unsafe { ffi::sane_control_option(self.raw, option.index, action, value, &mut info) })
    }

    pub fn set_number(&self, option: &OptionInfo, value: f64) -> Result<()> {
        let word = match option.kind {
            Kind::Fixed => (value * FIXED_ONE).round() as c_int,
            Kind::Int | Kind::Bool => value.round() as c_int,
            _ => return Err(Error::Scanner(format!("{} is not a number", option.name))),
        };
        // Some options are arrays; a single value then applies to every element.
        let mut words = vec![word; (option.size / size_of::<c_int>()).max(1)];
        self.control(option, ACTION_SET, words.as_mut_ptr().cast())
    }

    pub fn set_string(&self, option: &OptionInfo, value: &str) -> Result<()> {
        let mut buffer = vec![0u8; option.size.max(value.len() + 1)];
        buffer[..value.len()].copy_from_slice(value.as_bytes());
        self.control(option, ACTION_SET, buffer.as_mut_ptr().cast())
    }

    pub fn string(&self, option: &OptionInfo) -> Result<String> {
        let mut buffer = vec![0u8; option.size + 1];
        self.control(option, ACTION_GET, buffer.as_mut_ptr().cast())?;
        Ok(CStr::from_bytes_until_nul(&buffer).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
    }

    pub fn start(&self) -> Result<()> {
        check(unsafe { ffi::sane_start(self.raw) })
    }

    pub fn parameters(&self) -> Result<Parameters> {
        let mut raw = ffi::Parameters::default();
        check(unsafe { ffi::sane_get_parameters(self.raw, &mut raw) })?;
        let frame = match raw.format {
            0 => Frame::Gray,
            1 => Frame::Rgb,
            2..=4 => Frame::SingleColor,
            other => return Err(Error::Unsupported(format!("frame type {other}"))),
        };
        if raw.pixels_per_line <= 0 || raw.bytes_per_line <= 0 {
            return Err(Error::Scanner("the scanner reports an empty image".into()));
        }
        Ok(Parameters {
            frame,
            bytes_per_line: raw.bytes_per_line as usize,
            pixels_per_line: raw.pixels_per_line as u32,
            lines: u32::try_from(raw.lines).ok().filter(|&l| l > 0),
            depth: raw.depth as u8,
        })
    }

    /// Reads image data. Returns the number of bytes, or `None` at the end of the page.
    pub fn read(&self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let mut len = 0;
        let max = c_int::try_from(buffer.len()).unwrap_or(c_int::MAX);
        match unsafe { ffi::sane_read(self.raw, buffer.as_mut_ptr(), max, &mut len) } {
            STATUS_EOF => Ok(None),
            status => check(status).map(|()| Some(len.max(0) as usize)),
        }
    }

    /// Ends the current scan. SANE requires this after the last page as well.
    pub fn cancel(&self) {
        unsafe { ffi::sane_cancel(self.raw) };
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { ffi::sane_close(self.raw) };
    }
}
