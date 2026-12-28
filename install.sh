#!/bin/sh
# Builds scanR and installs it for the current user, without root. "./install.sh remove" takes it away again.
set -e
cd "$(dirname "$0")"
bin="$HOME/.local/bin/scanr"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
entry="$data/applications/scanr.desktop"
icon="$data/icons/hicolor/scalable/apps/scanr.svg"

# The start menu and the icon list of GTK remember icons, so they have to be told about a change.
refresh_icons() {
    theme="$data/icons/hicolor"
    [ -d "$theme" ] && touch "$theme"
    if [ -f "$theme/icon-theme.cache" ] && command -v gtk-update-icon-cache >/dev/null; then
        gtk-update-icon-cache -q -t -f "$theme" || true
    fi
    if command -v kbuildsycoca6 >/dev/null; then kbuildsycoca6 >/dev/null 2>&1 || true; fi
    if command -v dbus-send >/dev/null; then
        dbus-send --session --type=signal /KIconLoader org.kde.KIconLoader.iconChanged int32:0 2>/dev/null || true
    fi
}

if [ "$1" = remove ]; then
    rm -f "$bin" "$entry" "$icon" "$data/scanr/neutral.colors"
    refresh_icons
    echo "scanR was removed. Your settings are still in ${XDG_CONFIG_HOME:-$HOME/.config}/scanR."
    exit
fi

cargo build --release
install -Dm755 target/release/scanr "$bin"
install -Dm644 crates/app/icons/scanr.svg "$icon"
install -Dm644 packaging/scanr.desktop "$entry"
# The menu does not know ~/.local/bin on every system, so the entry gets the full path.
sed -i "s|^Exec=.*|Exec=\"$bin\"|" "$entry"
refresh_icons
echo "scanR was installed: $bin"
