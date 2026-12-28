//! Row-by-row JPEG reading and writing on top of libjpeg-turbo.

use crate::{Error, Result};
use std::ffi::{CStr, CString, c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[repr(C)]
struct RawEncoder {
    _private: [u8; 0],
}
#[repr(C)]
struct RawDecoder {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn shim_encoder_open(path: *const c_char, width: u32, height: u32, components: c_int, quality: c_int, dpi: c_int) -> *mut RawEncoder;
    fn shim_encoder_write(enc: *mut RawEncoder, rows: *const u8, stride: usize, count: u32) -> c_int;
    fn shim_encoder_close(enc: *mut RawEncoder, commit: c_int) -> c_int;
    fn shim_encoder_message(enc: *const RawEncoder) -> *const c_char;
    fn shim_decoder_open(
        path: *const c_char,
        denominator: c_int,
        gray: c_int,
        width: *mut u32,
        height: *mut u32,
        components: *mut c_int,
    ) -> *mut RawDecoder;
    fn shim_decoder_read(dec: *mut RawDecoder, row: *mut u8) -> c_int;
    fn shim_decoder_close(dec: *mut RawDecoder);
}

/// The largest width or height a JPEG file can hold.
pub const MAX_DIMENSION: u32 = 65_500;

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::Image("invalid file name".into()))
}

pub struct Encoder {
    raw: *mut RawEncoder,
    stride: usize,
}

// The encoder is only ever used by the thread that owns it.
unsafe impl Send for Encoder {}

impl Encoder {
    pub fn create(path: &Path, width: u32, height: u32, components: u8, quality: u8, dpi: u32) -> Result<Self> {
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(Error::Image(format!("unsupported image size {width} × {height}")));
        }
        let file = c_path(path)?;
        let raw = unsafe { shim_encoder_open(file.as_ptr(), width, height, components.into(), quality.into(), dpi as c_int) };
        if raw.is_null() {
            return Err(Error::Image(format!("cannot write {}", path.display())));
        }
        Ok(Self { raw, stride: width as usize * components as usize })
    }

    /// Writes one or more complete rows.
    pub fn write_rows(&mut self, rows: &[u8]) -> Result<()> {
        assert_eq!(rows.len() % self.stride, 0, "only whole rows can be written");
        let count = (rows.len() / self.stride) as u32;
        if unsafe { shim_encoder_write(self.raw, rows.as_ptr(), self.stride, count) } != 0 {
            let text = unsafe { CStr::from_ptr(shim_encoder_message(self.raw)) };
            return Err(Error::Image(text.to_string_lossy().into_owned()));
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<()> {
        let raw = std::mem::replace(&mut self.raw, std::ptr::null_mut());
        match unsafe { shim_encoder_close(raw, 1) } {
            0 => Ok(()),
            _ => Err(Error::Image("the image could not be completed".into())),
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { shim_encoder_close(self.raw, 0) };
        }
    }
}

pub struct Decoder {
    raw: *mut RawDecoder,
    pub width: u32,
    pub height: u32,
    pub components: u8,
}

unsafe impl Send for Decoder {}

impl Decoder {
    /// Opens a JPEG, reduced to 1/`denominator` (1, 2, 4 or 8) of its size.
    pub fn open(path: &Path, denominator: u8, gray: bool) -> Result<Self> {
        let file = c_path(path)?;
        let (mut width, mut height, mut components) = (0, 0, 0);
        let raw = unsafe { shim_decoder_open(file.as_ptr(), denominator.into(), gray.into(), &mut width, &mut height, &mut components) };
        if raw.is_null() {
            return Err(Error::Image(format!("cannot read {}", path.display())));
        }
        Ok(Self { raw, width, height, components: components as u8 })
    }

    pub fn stride(&self) -> usize {
        self.width as usize * self.components as usize
    }

    /// Reads the next row into `row`. Returns `false` at the end of the image.
    pub fn read_row(&mut self, row: &mut [u8]) -> Result<bool> {
        assert!(row.len() >= self.stride());
        match unsafe { shim_decoder_read(self.raw, row.as_mut_ptr()) } {
            1 => Ok(true),
            0 => Ok(false),
            _ => Err(Error::Image("damaged JPEG data".into())),
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { shim_decoder_close(self.raw) };
    }
}
