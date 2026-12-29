#!/bin/sh
# Tests scanR and builds a package for the distribution this runs on: Fedora, Debian, Ubuntu or Arch Linux.
# The package is written to the folder "packages". The script installs everything it needs as root, so it is
# meant for a container:
#
#     podman run --rm -v "$PWD:/src" -w /src registry.fedoraproject.org/fedora:45 packaging/build-package.sh
set -eu
cd "$(dirname "$0")/.."
. /etc/os-release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
summary="Small, fast document scanner for KDE Plasma"
homepage="https://github.com/knarxy/scanR"
maintainer="knarxy <30794369+knarxy@users.noreply.github.com>"
stage=$(mktemp -d)
chmod 755 "$stage"
mkdir -p packages

case "$ID" in
fedora)
    dnf -q -y install rust cargo mold gcc-c++ sane-backends-devel libjpeg-turbo-devel qt6-qtbase-devel \
        qt6-qtdeclarative-devel rpm-build poppler-utils tesseract tesseract-langpack-eng
    ;;
debian | ubuntu)
    export DEBIAN_FRONTEND=noninteractive
    apt-get -qq update
    apt-get -qq -y install --no-install-recommends ca-certificates curl mold g++ libsane-dev libjpeg-dev qt6-base-dev \
        qt6-declarative-dev qt6-declarative-dev-tools dpkg-dev poppler-utils tesseract-ocr tesseract-ocr-eng >/dev/null
    # Debian's own Rust is too old for some libraries.
    if [ "$ID" = debian ]; then
        curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal
        PATH="$HOME/.cargo/bin:$PATH"
    else
        apt-get -qq -y install --no-install-recommends cargo >/dev/null
    fi
    ;;
arch)
    pacman -Syu --noconfirm --needed --noprogressbar base-devel rust mold sane libjpeg-turbo qt6-base \
        qt6-declarative poppler tesseract tesseract-data-eng >/dev/null
    ;;
*)
    echo "There are no packages for $PRETTY_NAME." >&2
    exit 1
    ;;
esac

cargo test --release --locked
cargo build --release --locked

# Private parts of Qt change with every minor version. A package that uses them would stop working then.
if nm -D --undefined-only target/release/scanr | grep PRIVATE_API; then
    echo "scanR must not use private parts of Qt." >&2
    exit 1
fi

install -Dm755 target/release/scanr "$stage/usr/bin/scanr"
install -Dm644 packaging/scanr.desktop "$stage/usr/share/applications/scanr.desktop"
install -Dm644 crates/app/icons/scanr.svg "$stage/usr/share/icons/hicolor/scalable/apps/scanr.svg"

# The licences of scanR, its icons and the Rust libraries that are part of the program.
if [ "$ID" = debian ] || [ "$ID" = ubuntu ]; then licenses=/usr/share/doc/scanr; else licenses=/usr/share/licenses/scanr; fi
install -Dm644 LICENSE "$stage$licenses/LICENSE"
install -Dm644 crates/app/icons/LICENSE "$stage$licenses/LICENSE.icons"
cargo tree --locked -p scanr -e normal --prefix none -f '{p}|{l}' | sed 's/ (\*)$//' | sort -u | grep -v '^scanr' |
    while IFS='|' read -r crate license; do
        name=${crate%% *}
        number=$(echo "$crate" | sed 's/^[^ ]* v\([^ ]*\).*/\1/')
        printf '==== %s %s: %s ====\n\n' "$name" "$number" "$license"
        cat "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$name-$number"/LICEN[CS]E* 2>/dev/null || true
    done >"$stage$licenses/LICENSE.libraries"

case "$ID" in
fedora)
    rpmbuild --quiet -bb packaging/scanr.spec --define "app_version $version" --define "stage $stage" --define "_rpmdir $stage.rpm"
    mv "$stage".rpm/*/*.rpm "packages/scanr-fedora-$VERSION_ID.x86_64.rpm"
    ;;
debian | ubuntu)
    # dpkg-shlibdeps finds the packages of the shared libraries. It insists on a source package around it.
    mkdir -p "$stage.deb/debian" "$stage/DEBIAN"
    echo "Source: scanr" >"$stage.deb/debian/control"
    libraries=$(cd "$stage.deb" && dpkg-shlibdeps -O "$stage/usr/bin/scanr" | sed -n 's/^shlibs:Depends=//p')
    cat >"$stage/DEBIAN/control" <<EOF
Package: scanr
Version: $version~$ID$VERSION_ID
Architecture: amd64
Maintainer: $maintainer
Section: graphics
Priority: optional
Homepage: $homepage
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Depends: $libraries, qml6-module-org-kde-kirigami, qml6-module-org-kde-desktop, qml6-module-qtcore, qml6-module-qtquick-controls, qml6-module-qtquick-dialogs, qml6-module-qtquick-layouts, qt6-svg-plugins
Recommends: kde-style-breeze, qt6-wayland, tesseract-ocr
Description: $summary
 scanR scans paper documents through SANE with a live preview, lets you sort,
 rotate, crop and delete the pages, and saves them as PDF. The PDF can be made
 searchable with text recognition.
EOF
    dpkg-deb --root-owner-group --build "$stage" "packages/scanr-$ID-$VERSION_ID.amd64.deb"
    ;;
arch)
    # makepkg refuses to run as root.
    mkdir "$stage.arch"
    cp packaging/PKGBUILD "$stage.arch"
    chown -R nobody "$stage.arch"
    (cd "$stage.arch" && runuser -u nobody -- env app_version="$version" stage="$stage" PACKAGER="$maintainer" PKGEXT=.pkg.tar.zst makepkg --nodeps)
    mv "$stage".arch/*.pkg.tar.zst packages/scanr-arch.x86_64.pkg.tar.zst
    ;;
esac
ls -l packages
