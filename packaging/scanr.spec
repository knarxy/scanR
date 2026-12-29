# Used by build-package.sh, which has already built the program and put all files into %%{stage}.
%global debug_package %{nil}

Name:           scanr
Version:        %{app_version}
Release:        1%{?dist}
Summary:        Small, fast document scanner for KDE Plasma
License:        GPL-3.0-or-later AND LGPL-3.0-or-later AND (MIT OR Apache-2.0)
URL:            https://github.com/knarxy/scanR

Requires:       hicolor-icon-theme
Requires:       kf6-kirigami%{?_isa}
Requires:       kf6-qqc2-desktop-style%{?_isa}
Requires:       qt6-qtsvg%{?_isa}
Recommends:     plasma-breeze-qt6%{?_isa}
Recommends:     qt6-qtwayland%{?_isa}
Recommends:     sane-backends-drivers-scanners%{?_isa}
Recommends:     tesseract

%description
scanR scans paper documents through SANE with a live preview, lets you sort,
rotate, crop and delete the pages, and saves them as PDF. The PDF can be made
searchable with text recognition.

%install
cp -a %{stage}/. %{buildroot}

%files
%license %{_datadir}/licenses/scanr
%{_bindir}/scanr
%{_datadir}/applications/scanr.desktop
%{_datadir}/icons/hicolor/scalable/apps/scanr.svg
