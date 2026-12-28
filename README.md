# scanR

A small desktop program for KDE Plasma that scans documents and saves them as PDF. It covers what
Skanpage is mostly used for and is built to stay responsive and light on slow computers.

- Scan in colour, grayscale or black and white, from the flatbed or a document feeder
- Watch the page appear while it is scanned
- Collect many pages, sort them by dragging, rotate, crop and delete them (with undo)
- Save all pages, the current page or a range as PDF, as scanned or small enough for e-mail
- Optional text recognition, so that the PDF can be searched
- English and German

## Install

Fedora packages needed to build:

    sudo dnf install rust cargo mold gcc-c++ sane-backends-devel libjpeg-turbo-devel \
        qt6-qtbase-devel qt6-qtdeclarative-devel

Then, without root:

    ./install.sh          # build and install to ~/.local
    ./install.sh remove   # remove it again

Text recognition uses Tesseract if it is installed: `sudo dnf install tesseract tesseract-langpack-deu`.

## Why it is light

- The scanner is read in its own thread. Each strip of pixels goes straight into a JPEG file, so a page
  never exists uncompressed in memory, whatever the resolution.
- The live preview is a small picture of the size of the screen, not of the scan.
- Pages on screen are decoded only as large as they are shown.
- "Normal" quality copies the scanned JPEG into the PDF as it is. Nothing is compressed twice.
- Text recognition runs only while saving, with low priority.

## How it is built

| Part | Content |
| --- | --- |
| `crates/core` | Scanner access (SANE), image processing, pages, PDF, text recognition. No Qt. Also has the test program `scanr-cli`. |
| `crates/app` | The window: QML with Kirigami and Qt Quick Controls, connected to Rust with CXX-Qt. |

`cargo test` runs all tests. They need the SANE test driver (part of sane-backends) and poppler-utils.
After changing texts in the QML files run `crates/app/i18n/update.sh`.

The program has its own neutral dark colours, icons and Breeze controls. It looks the same whatever Plasma
theme is selected. The colours are in `crates/app/data/neutral.colors`.

Scanned pages are kept in `~/.cache/scanr` until they are saved or discarded. If the program ends
unexpectedly, they stay there for seven days.

## Limits

- Very old scanners that read red, green and blue in three passes are not supported.
- Only PDF is written, no single images.

## License

GPL-3.0-or-later. Most icons in `crates/app/icons` are recoloured from KDE's Breeze icons (LGPL-3.0-or-later);
`scan.svg` and `scanr.svg` belong to scanR.
