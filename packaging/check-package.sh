#!/bin/sh
# Installs the package for this distribution from the folder "packages" and starts scanR without a screen. Shows
# whether the package names all it needs. Run it in a fresh container, like build-package.sh.
set -eu
cd "$(dirname "$0")/.."
. /etc/os-release
case "$ID" in
fedora) dnf -q -y install "./packages/scanr-fedora-$VERSION_ID.x86_64.rpm" ;;
debian | ubuntu)
    apt-get -qq update
    DEBIAN_FRONTEND=noninteractive apt-get -qq -y install "./packages/scanr-$ID-$VERSION_ID.amd64.deb" >/dev/null
    ;;
arch) pacman -Syu --noconfirm --noprogressbar >/dev/null && pacman -U --noconfirm --noprogressbar packages/scanr-arch.x86_64.pkg.tar.zst >/dev/null ;;
esac

# Only drivers that need no hardware, so that the search for scanners ends at once.
export HOME="$(mktemp -d)" LANG=C.UTF-8 QT_QPA_PLATFORM=offscreen SANE_CONFIG_DIR="$(mktemp -d)"
echo test >"$SANE_CONFIG_DIR/dll.conf"
export XDG_RUNTIME_DIR="$HOME"
status=0
timeout 8 scanr >"$HOME/log" 2>&1 || status=$?
cat "$HOME/log"
# 124: it was still running when the time was up.
if [ "$status" != 124 ] || grep -q -E 'qrc:/|QQml|is not installed|cannot' "$HOME/log"; then
    echo "scanR did not start properly (status $status)." >&2
    exit 1
fi
echo "scanR runs on $PRETTY_NAME."
