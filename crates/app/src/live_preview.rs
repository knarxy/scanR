//! Draws the page while it is being scanned.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpainter.h");
        type QPainter = cxx_qt_lib::QPainter;
        include!("cxx-qt-lib/qsize.h");
        type QSize = cxx_qt_lib::QSize;
        include!("cxx-qt-lib/qsizef.h");
        type QSizeF = cxx_qt_lib::QSizeF;
        include!(<QtQuick/QQuickPaintedItem>);
        type QQuickPaintedItem;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QQuickPaintedItem]
        /// Width of the page divided by its height, or 0 as long as nothing has been scanned.
        #[qproperty(f64, ratio)]
        /// Limits the resolution for small pictures, in pixels. 0 shows all there is.
        #[qproperty(i32, pixels)]
        type LivePreview = super::LivePreviewRust;

        #[cxx_override]
        unsafe fn paint(self: Pin<&mut LivePreview>, painter: *mut QPainter);

        /// Shows what has arrived since the last call.
        #[qinvokable]
        fn refresh(self: Pin<&mut LivePreview>);

        #[inherit]
        fn size(self: &LivePreview) -> QSizeF;
        #[inherit]
        fn update(self: Pin<&mut LivePreview>);
        #[inherit]
        #[cxx_name = "setTextureSize"]
        fn set_texture_size(self: Pin<&mut LivePreview>, size: &QSize);
    }

    // The base class wants an item as its parent, not just any object, so the usual constructor does not fit.
    impl cxx_qt::Initialize for LivePreview {}
}

use crate::PREVIEW;
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QImage, QImageFormat, QPainterRenderHint, QRect, QSize};

/// The pixels belong to the shared preview, Qt must not free them.
extern "C" fn keep_pixels(_: *mut cxx_qt_lib::c_void) {}

#[derive(Default)]
pub struct LivePreviewRust {
    ratio: f64,
    pixels: i32,
    /// Size of the preview the texture was made for.
    size: (u32, u32),
}

impl cxx_qt::Initialize for qobject::LivePreview {
    fn initialize(self: Pin<&mut Self>) {}
}

impl qobject::LivePreview {
    fn refresh(mut self: Pin<&mut Self>) {
        let (width, height, rows) = {
            let preview = PREVIEW.lock().unwrap();
            (preview.width, preview.height, preview.rows)
        };
        let ratio = if rows == 0 { 0.0 } else { f64::from(width) / f64::from(height) };
        if *self.ratio() != ratio {
            self.as_mut().set_ratio(ratio);
        }
        if rows > 0 && self.size != (width, height) {
            self.as_mut().rust_mut().size = (width, height);
            // The picture is painted at its own size; scaling it to the window is left to the graphics card.
            let limit = if self.pixels > 0 { f64::from(self.pixels) / f64::from(width) } else { 1.0 };
            let scale = |length: u32| (f64::from(length) * limit.min(1.0)).ceil() as i32;
            self.as_mut().set_texture_size(&QSize::new(scale(width), scale(height)));
        }
        self.update();
    }

    unsafe fn paint(self: Pin<&mut Self>, painter: *mut qobject::QPainter) {
        let Some(painter) = (unsafe { painter.as_mut() }) else { return };
        let preview = PREVIEW.lock().unwrap();
        if preview.rows == 0 {
            return;
        }
        let size = self.size();
        let area = QRect::new(0, 0, size.width().round() as i32, size.height().round() as i32);
        // The image borrows the pixels and is gone before the lock is released.
        let image = unsafe {
            QImage::from_raw_parts(
                preview.pixels.as_ptr().cast(),
                preview.width as i32,
                preview.height as i32,
                QImageFormat::Format_ARGB32_Premultiplied,
                keep_pixels,
                std::ptr::null_mut(),
            )
        };
        let mut painter = unsafe { Pin::new_unchecked(painter) };
        painter.as_mut().set_render_hint(QPainterRenderHint::SmoothPixmapTransform, self.pixels > 0);
        painter.draw_image(&area, &image);
    }
}
