# Fedora package recipe. Builds the release source archive with Meson.
# Only preparation fetches the locked crates. For an empty Cargo cache,
# mock and COPR builds need network access enabled.
%global app_id br.com.bebitterbebetter.browser.Bitter
# The release profile builds without debug information.
%global debug_package %{nil}

Name:           bitter-browser
Version:        0.9.8
Release:        1%{?dist}
Summary:        Focused, native web browser for the Linux desktop
License:        MPL-2.0
URL:            https://browser.bebitterbebetter.com.br/
Source0:        https://github.com/bernardopg/bitter-browser/releases/download/v%{version}/%{name}-%{version}.tar.gz
ExclusiveArch:  x86_64 aarch64

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
# The database encryption (SQLCipher) builds its own static OpenSSL.
BuildRequires:  make
BuildRequires:  perl
BuildRequires:  meson
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.6
BuildRequires:  pkgconfig(webkitgtk-6.0) >= 2.44
# Videos of automated tabs (bitter-cli agent video).
BuildRequires:  pkgconfig(gstreamer-1.0)
BuildRequires:  pkgconfig(gstreamer-app-1.0)
BuildRequires:  desktop-file-utils
BuildRequires:  appstream
BuildRequires:  binutils
Requires:       hicolor-icon-theme
# GTK crashes at start without a font. It brings one on Fedora, not on
# openSUSE, where zypper then installs adwaita-fonts.
Requires:       font(:lang=en)
Recommends:     gstreamer1-plugins-good
Recommends:     gstreamer1-plugins-bad-free
Recommends:     xdg-desktop-portal
Recommends:     xdg-utils
Suggests:       hunspell-en
Suggests:       xorg-x11-server-Xvfb
Suggests:       libXtst

%description
Bitter Browser is a web browser built with Rust, GTK 4, libadwaita and
WebKitGTK. It keeps tabs in a vertical sidebar organized in five workspaces,
restores sessions, and blocks ads and trackers.

%prep
%autosetup
cargo fetch --locked

%build
export CARGO_NET_OFFLINE=true
%meson
%meson_build

%install
export CARGO_NET_OFFLINE=true
%meson_install
strip --strip-unneeded %{buildroot}%{_bindir}/bitter-ui %{buildroot}%{_bindir}/bitter-cli
# Updates through the signed RPM repository. DNF asks to trust the key on
# the first update; scripts/install.sh imports it at once.
install -Dpm644 packaging/linux/bitter-browser.repo %{buildroot}%{_sysconfdir}/yum.repos.d/bitter-browser.repo
install -Dpm644 packaging/linux/bitter-browser-repositories.asc \
    %{buildroot}%{_sysconfdir}/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser

%check
export CARGO_NET_OFFLINE=true
desktop-file-validate %{buildroot}%{_datadir}/applications/%{app_id}.desktop
appstreamcli validate --no-net %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml
%{buildroot}%{_bindir}/bitter-cli --version

# openSUSE's zypper reads its repositories from a directory of its own, which
# no package of Fedora has. autorefresh: without it zypper keeps the first
# index it read and finds no update.
%post
if [ "$1" = 1 ] && [ -d %{_sysconfdir}/zypp/repos.d ] && [ ! -e %{_sysconfdir}/zypp/repos.d/bitter-browser.repo ]; then
    { cat %{_sysconfdir}/yum.repos.d/bitter-browser.repo; echo autorefresh=1; } > %{_sysconfdir}/zypp/repos.d/bitter-browser.repo
fi

%postun
if [ "$1" = 0 ]; then rm -f %{_sysconfdir}/zypp/repos.d/bitter-browser.repo; fi

%files
%dir %{_datadir}/licenses/%{name}
%license %{_datadir}/licenses/%{name}/LICENSE
%doc README.md CHANGELOG.md
%{_bindir}/bitter-ui
%{_bindir}/bitter-cli
%config(noreplace) %{_sysconfdir}/yum.repos.d/bitter-browser.repo
%{_sysconfdir}/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
%{_datadir}/applications/%{app_id}.desktop
%{_metainfodir}/%{app_id}.metainfo.xml
%{_datadir}/glib-2.0/schemas/%{app_id}.gschema.xml
%{_datadir}/icons/hicolor/*/apps/%{app_id}*
%dir %{_datadir}/xfce4
%dir %{_datadir}/xfce4/helpers
%{_datadir}/xfce4/helpers/bitter-browser.desktop
%{_datadir}/bash-completion/completions/bitter-cli
%dir %{_datadir}/zsh
%dir %{_datadir}/zsh/site-functions
%{_datadir}/zsh/site-functions/_bitter-cli
%dir %{_datadir}/fish
%dir %{_datadir}/fish/vendor_completions.d
%{_datadir}/fish/vendor_completions.d/bitter-cli.fish
%{_mandir}/man1/bitter-cli.1*

%changelog
* Wed Dec 30 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.8-1
- Keep workspace numbers, sidebar controls and page edges visible on X11 with NVIDIA 390

* Tue Dec 29 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.7-1
- Support older x86-64 CPUs, keep both profile choices visible and inspect offline site data

* Thu Dec 24 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.6-1
- Permission requests stay with their page; high contrast, names for screen readers and the whole interface in Portuguese

* Wed Dec 23 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.5-1
- Flatpak bundles install on a system without the browser; internal pages no longer stay blank

* Tue Dec 22 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.4-1
- Signed repositories for openSUSE, Arch Linux ARM and the Flatpak; clearing data leaves no site names; automation reaches the Flatpak

* Fri Dec 18 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.3-1
- Five workspaces, sidebar shortcuts, Brazilian Portuguese and in-tab JavaScript tools

* Thu Dec 17 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.2-1
- Bitter DevTools in the dock: layout map and overlay, DOM, cascade and color editing; HTTPS-only upgrades before the first request

* Wed Dec 16 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.1-1
- Page sandbox kept on, Bitter DevTools panels and MCP fixes for Codex and Claude

* Fri Dec 11 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.9.0-1
- Docked Web Inspector, element picker, custom shortcuts, own New Tab page and signed repositories

* Mon Dec 07 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.8.0-1
- Automation for scripts and AI agents, split view, memory saver, layout density and Zen Mode

* Sun Nov 29 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.7.0-1
- Encrypted profiles, folders and pins in the sidebar, private tabs and a main menu

* Wed Nov 25 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.6.2-1
- Republishes 0.6.1, whose release workflow could not start

* Wed Nov 25 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.6.1-1
- Flatpak default browser fix, new screenshots and release pipeline fixes

* Tue Nov 24 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.6.0-1
- Native packages, default browser setting, new application ID and visual identity

* Tue Nov 24 2026 Bitter Browser Contributors <bernardopg@users.noreply.github.com> - 0.5.0-1
- See https://github.com/bernardopg/bitter-browser/blob/main/CHANGELOG.md
