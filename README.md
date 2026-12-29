# scanR

A small, fast document scanner for KDE Plasma, written in Rust.

scanR scans paper documents and saves them as PDF. It covers what Skanpage is mostly used for, but stays
responsive while scanning and needs far less memory and processor time.

- Scan in colour, grayscale or black and white, from the flatbed or a document feeder
- Watch the page appear while it is scanned
- Collect many pages, then sort, rotate, crop or delete them
- Save all pages, the current page or a range as PDF
- Optional text recognition, so that the PDF can be searched
- English and German

## Performance

One A4 page in colour, compared with Skanpage 26.12:

| | Skanpage, 300 dpi | scanR, 300 dpi | Skanpage, 600 dpi | scanR, 600 dpi |
| --- | --- | --- | --- | --- |
| Longest freeze of the window | 269 ms | **40 ms** | 978 ms | **31 ms** |
| Peak memory | 211 MB | **107 MB** | 489 MB | **108 MB** |
| Processor time | 3.3 s | **1.2 s** | 11.5 s | **2.8 s** |
| Time until the page is ready | 21 s | **18 s** | 45 s | **35 s** |

Measured on one computer (Intel Core i7-8550U, Fedora 45) with a Canon MG3600. Other scanners and computers
will give other numbers.

The scan engine is written in Rust and runs in its own thread. It writes each strip of pixels straight into a
JPEG file, so a page is never held uncompressed in memory and memory use hardly depends on the resolution. The
window is made with Kirigami and connected to Rust through CXX-Qt.

## Install

On Fedora, install the packages needed to build:

    sudo dnf install rust cargo mold gcc-c++ sane-backends-devel libjpeg-turbo-devel \
        qt6-qtbase-devel qt6-qtdeclarative-devel

Then, without root:

    ./install.sh          # build and install to ~/.local
    ./install.sh remove   # remove it again

Text recognition needs Tesseract and its language data, for example
`sudo dnf install tesseract tesseract-langpack-eng`.

## Good to know

- Document feeders are supported, but have not been tested with a real device yet.
- Scanned pages are kept in `~/.cache/scanr` until they are saved or discarded.
- `cargo test` runs the tests. They need the SANE test driver (part of sane-backends) and poppler-utils.

## License

[GPL-3.0-or-later](LICENSE). Most icons in `crates/app/icons` are recoloured from KDE's Breeze icons
([LGPL-3.0-or-later](crates/app/icons/LICENSE)); `scan.svg`, `scan-dark.svg` and `scanr.svg` belong to scanR.
