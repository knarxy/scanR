#!/bin/sh
# Collects new texts from the QML files and compiles the translations. Run it after changing texts.
set -e
cd "$(dirname "$0")/.."
lupdate-qt6 -locations none -no-obsolete qml -ts i18n/scanr_de.ts
lrelease-qt6 i18n/scanr_de.ts -qm i18n/scanr_de.qm
