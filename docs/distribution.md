# Distribution and desktop integration

Every release is built, tested and published by the *Release* workflow
(`.github/workflows/release.yml`), which calls the *Packages* workflow
(`.github/workflows/packages.yml`). This page lists the install channels, the
supported systems, how the browser integrates with each desktop, and what a
maintainer needs to keep the pipeline running.

Application ID: `br.com.bebitterbebetter.browser.Bitter`
(website: <https://browser.bebitterbebetter.com.br/>).

## Channels

| Channel | Package | Built on | Updates |
| --- | --- | --- | --- |
| One-line installer | picks the native package below and sets up its repository | — | with the system, as below |
| AUR | `bitter-browser` (from source), `bitter-browser-bin` (prebuilt), `bitter-browser-git` (main) | Arch Linux, Arch Linux ARM | AUR helper (`yay`, `paru`) |
| pacman repository | `bitter-browser` for `x86_64` and, from 0.9.4, `aarch64`, signed | Arch Linux, Arch Linux ARM | `pacman -Syu` |
| APT repository | `bitter-browser` for `amd64` and `arm64`, signed | Debian 13 | `apt upgrade` |
| RPM repository | `bitter-browser` for `x86_64` and `aarch64`, signed | Fedora 44 | `dnf upgrade` |
| `.deb` | `bitter-browser_X.Y.Z-1_amd64.deb`, `…_arm64.deb` | Debian 13 | `apt upgrade`: the package adds the APT repository |
| `.rpm` | `bitter-browser-X.Y.Z-1.fc44.x86_64.rpm`, `….aarch64.rpm` and `.src.rpm` | Fedora 44 | `dnf upgrade`: the package adds the RPM repository |
| Flatpak repository | `br.com.bebitterbebetter.browser.Bitter` for `x86_64` and `aarch64`, signed, from 0.9.4 | GNOME 51 runtime | `flatpak update` |
| Flatpak bundle | `bitter-browser-X.Y.Z-x86_64.flatpak`, `…-aarch64.flatpak` | GNOME 51 runtime | `flatpak update`: from 0.9.4 the bundle names the Flatpak repository |
| Portable archive | `bitter-browser-X.Y.Z-linux-x86_64.tar.xz`, `…-linux-aarch64.tar.xz` | Debian 13 | download the new release |
| Source | `bitter-browser-X.Y.Z.tar.gz` | — | — |

Every release asset has a SHA-256 checksum in `bitter-browser-X.Y.Z-sha256.txt`
and a GitHub build provenance attestation. The release also carries an SPDX
SBOM, the release `PKGBUILD`, `install.sh` and the pacman signing key. From
0.9.4, a `.flatpak-build.txt` file beside each Flatpak
bundle names [what it was built with](#what-a-flatpak-bundle-was-built-with).

## Supported systems

The native packages use the distribution's GTK 4 (4.14 or newer), libadwaita
(1.6 or newer) and WebKitGTK 6.0 (2.44 or newer), and need glibc 2.41 or newer
for the prebuilt binaries. The `.deb`, the `.rpm`, the Flatpak bundle and the
portable archive are built for x86-64 and, since version 0.8.0, for 64-bit
ARM (aarch64). The Arch Linux packages and the pacman repository are for
both from 0.9.4.

Which of these the project supports, what "supported" promises, and the
CI job behind each row is the [support contract](support.md#matrix). This
table repeats its state and adds the channel to choose.

| Distribution | Recommended channel | State in the support contract |
| --- | --- | --- |
| Arch Linux (x86-64) | pacman repository, or the AUR's `bitter-browser` or `bitter-browser-bin` | Supported |
| Arch Linux ARM (aarch64) | the same, from 0.9.4 | Supported from 0.9.4 |
| Debian 13 (trixie) | APT repository | Supported, x86-64 and aarch64 |
| Ubuntu 26.04 LTS | APT repository | Supported, x86-64 and aarch64; the installed `.deb` also passes the whole smoke test in CI |
| Linux Mint 23 | APT repository | Supported, x86-64 |
| Fedora 44 | RPM repository | Supported, x86-64 and aarch64 |
| openSUSE Tumbleweed | RPM repository | Supported, x86-64 and aarch64 |
| Fedora Rawhide | RPM repository | Built and tested, not supported |
| Any distribution with Flatpak | Flatpak | Built and tested, outside release support under the [sandbox decision](sandbox.md#decision-by-configuration); its sandbox is checked in CI (SEC-01.4) |
| Ubuntu 24.04, Linux Mint 22, Debian 12 | Flatpak | Their libadwaita and glibc are too old for the native packages; the Flatpak row applies |
| EndeavourOS, Manjaro, CachyOS, Pop!_OS, other releases of Ubuntu and Fedora, other distributions | the native package of the distribution they follow, or Flatpak | Not tested |

## Install

### One-line installer

```sh
curl -fsSL https://browser.bebitterbebetter.com.br/install.sh | sh
```

The installer is `scripts/install.sh`; read it before you pipe it to `sh`. It
detects Debian/Ubuntu, Fedora, openSUSE Tumbleweed and Arch and installs the
native package; on other systems it installs the portable archive into `~/.local`. It downloads
from the GitHub release and checks each file against the release checksum
file before it installs anything.

After that, the browser updates with the rest of the system:

- **Debian and Ubuntu**: the `.deb` adds the [APT repository](#debian-ubuntu-and-linux-mint).
- **Fedora**: the `.rpm` adds the [RPM repository](#fedora), and the
  installer trusts its key, so the first update asks nothing.
- **openSUSE Tumbleweed**: the same `.rpm` and [repository](#opensuse-tumbleweed),
  for `zypper`. The installer removes the portable copy that it installed in
  the same place up to 0.9.3; the profile stays.
- **Arch Linux**: the installer checks the fingerprint of the
  [pacman signing key](#arch-linux-pacman-repository), trusts it, and adds
  the repository to `/etc/pacman.conf`.

`--uninstall` removes the package together with its repository and, on Arch
Linux, the key.

```sh
sh install.sh --method flatpak          # deb, rpm, pacman, tarball or flatpak
sh install.sh --version 0.9.0           # a specific release
sh install.sh --method tarball --uninstall
sh install.sh --dry-run                 # fetch release metadata and print the commands
```

### Arch Linux: AUR

```sh
yay -S bitter-browser        # builds the release from source
yay -S bitter-browser-bin    # the prebuilt portable binary, no Rust toolchain needed
yay -S bitter-browser-git    # the latest commit on main
```

`paru`, `pikaur` and `makepkg -si` work the same way. The three packages
conflict with each other.

### Arch Linux: pacman repository

The one-line installer sets this up. By hand: the release workflow signs the
package and the repository database with the *Bitter Browser Packages* key
(`A22A FBDC DAA1 4B69 5822  8038 CAEA 8702 9C2D 9818`, also in
`packaging/arch/bitter-browser-packages.asc`).

```sh
curl -fsSL https://github.com/bernardopg/bitter-browser/releases/latest/download/bitter-browser-packages.asc \
  | sudo pacman-key --add -
sudo pacman-key --lsign-key A22AFBDCDAA14B6958228038CAEA87029C2D9818
printf '\n[bitter-browser]\nSigLevel = PackageRequired DatabaseRequired\nServer = https://github.com/bernardopg/bitter-browser/releases/latest/download\n' \
  | sudo tee -a /etc/pacman.conf
sudo pacman -Syu bitter-browser
```

On Arch Linux ARM the repository is `[bitter-browser-aarch64]`: write that
name in the third command. The key and the address are the same. It starts
with 0.9.4.

Compare the fingerprint `pacman-key` prints with the one above before you sign
the key.

### Debian, Ubuntu and Linux Mint

The native package depends on `ca-certificates` so a minimal installation
with `--no-install-recommends` has a trust store for HTTPS and APT.

The signed APT repository has the latest release for `amd64` and `arm64`:

```sh
sudo curl -fsSLo /usr/share/keyrings/bitter-browser.gpg \
  https://browser.bebitterbebetter.com.br/packages/bitter-browser-repositories.gpg
printf 'Types: deb\nURIs: https://browser.bebitterbebetter.com.br/packages/apt/%s/\nSuites: ./\nSigned-By: /usr/share/keyrings/bitter-browser.gpg\n' \
  "$(dpkg --print-architecture)" | sudo tee /etc/apt/sources.list.d/bitter-browser.sources
sudo apt update
sudo apt install bitter-browser
```

Or install a downloaded package:

```sh
sudo apt install ./bitter-browser_0.9.0-1_amd64.deb
```

From 0.9.0 on, the package adds the same repository when it is installed:
it puts the key in `/usr/share/keyrings/bitter-browser.gpg` and the source in
`/etc/apt/sources.list.d/bitter-browser.sources`, so `apt upgrade` updates
the browser. Removing the package removes both. To keep the package without
updates, add the line `Enabled: no` to the source file; upgrades leave the
file as it is.

The key is *Bitter Browser Repositories*
(`5F0A ED1C 11FD 7036 45D9  7EFE AB96 D0B8 9DFC 79E5`, also in
`packaging/linux/bitter-browser-repositories.asc`).

APT installs the library dependencies. The package registers the browser for
the `x-www-browser` and `gnome-www-browser` alternatives with priority 40, so
it does not replace a browser you already chose:
`sudo update-alternatives --config x-www-browser` selects it.

### Fedora

The signed RPM repository has the latest release for `x86_64` and `aarch64`:

```sh
sudo curl -fsSLo /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser \
  https://browser.bebitterbebetter.com.br/packages/bitter-browser-repositories.asc
printf '[bitter-browser]\nname=Bitter Browser\nbaseurl=https://browser.bebitterbebetter.com.br/packages/rpm/\ngpgcheck=1\nrepo_gpgcheck=1\ngpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser\n' \
  | sudo tee /etc/yum.repos.d/bitter-browser.repo
sudo dnf install bitter-browser
```

DNF shows the key's fingerprint and asks to trust it once; compare it with
the one under [Debian, Ubuntu and Linux Mint](#debian-ubuntu-and-linux-mint).
Or install a downloaded package:

```sh
sudo dnf install ./bitter-browser-0.9.0-1.fc44.x86_64.rpm
```

From 0.9.0 on, the package adds the same repository
(`/etc/yum.repos.d/bitter-browser.repo` and the key in
`/etc/pki/rpm-gpg/`), so `dnf upgrade` updates the browser; the first update
asks to trust the key, unless the one-line installer already did. Set
`enabled=0` in the repository file to turn the updates off; upgrades keep
the change. The packages in the repository are signed; the ones attached to
the GitHub release are not, and have a different checksum.

`packaging/rpm/bitter-browser.spec` builds the same package from source with
`rpmbuild`. An empty Cargo cache requires network access during
`%prep` to fetch the crates pinned in `Cargo.lock`.

### openSUSE Tumbleweed

The RPM repository of [Fedora](#fedora) also serves Tumbleweed, for `x86_64`
and `aarch64`. The one-line installer sets it up. By hand:

```sh
sudo rpm --import https://browser.bebitterbebetter.com.br/packages/bitter-browser-repositories.asc
sudo zypper addrepo --refresh --gpgcheck-strict \
  https://browser.bebitterbebetter.com.br/packages/rpm/ bitter-browser
sudo zypper install bitter-browser
```

`zypper dup` then updates the browser with the rest of the system. From
0.9.4 on, a package that you install by hand gives `zypper` the repository
(`/etc/zypp/repos.d/bitter-browser.repo`) and its key, which `zypper` asks to
trust at the first update.

It is the package built on Fedora 44, not a second build. It asks for
libraries and not for packages, so Tumbleweed's own satisfy it, and CI
installs it there and probes the sandbox on every change. Tumbleweed changes
every day: if a library it needs changes its version, `zypper` refuses the
update instead of breaking the browser, and that CI job fails. openSUSE Leap
and Slowroll were not tried; the installer uses the portable archive there.

### Flatpak

From 0.9.4 there is a signed repository, and `flatpak
update` updates the browser with your other Flatpaks:

```sh
flatpak install --user https://browser.bebitterbebetter.com.br/packages/bitter-browser.flatpakref
flatpak run br.com.bebitterbebetter.browser.Bitter
```

The bundle of a release installs the same application and names the same
repository, so it updates too:

```sh
flatpak install --user ./bitter-browser-X.Y.Z-x86_64.flatpak
```

The bundles of 0.9.4 are an exception: without a signature of their own,
they install only over an older version. Install 0.9.4 from the repository.

**If you have the Flatpak of 0.9.3 or older**, it names no repository. Run
the one-line installer with `--method flatpak` once. By hand, uninstall it
and install from the address above; your profile stays. If you install a
newer bundle over it instead, Flatpak keeps the old setting that updates
need no signature. Turn the check on:

```sh
flatpak remote-modify --user --gpg-verify \
  "$(flatpak info --user --show-origin br.com.bebitterbebetter.browser.Bitter)"
```

The GNOME runtime comes from Flathub. Bitter Browser is not on Flathub yet;
see [Flathub](#flathub).

### Portable archive

```sh
tar -xJf bitter-browser-0.9.0-linux-x86_64.tar.xz
./bitter-browser-0.9.0-linux-x86_64/install.sh          # ~/.local
sudo ./bitter-browser-0.9.0-linux-x86_64/install.sh     # /usr/local
```

`install.sh` stops and names the packages to install when a library is
missing. `--uninstall` removes the files it installed.

### Verify a download

```sh
sha256sum -c --ignore-missing bitter-browser-0.9.0-sha256.txt
gh attestation verify bitter-browser_0.9.0-1_amd64.deb --repo bernardopg/bitter-browser
```

## Uninstall

`sh install.sh --uninstall` removes what the installer put in, with the
repository and its key; add `--method` for another channel than your
system's own. By hand:

| Installed as | Command | Stays until you remove it |
| --- | --- | --- |
| `.deb` | `sudo apt purge bitter-browser` | APT's copy of the package list, until the next `apt update`. With `apt remove`, also the package's name in `dpkg -l` (`rc`) |
| `.rpm` | `sudo dnf remove bitter-browser` | The key, once you or DNF accepted it: `sudo rpmkeys --delete 5f0aed1c11fd703645d97efeab96d0b89dfc79e5`. DNF's cache in `/var/cache/libdnf5/`. The repository file as `bitter-browser.repo.rpmsave`, if you changed it |
| `.rpm` on openSUSE | `sudo zypper remove bitter-browser` | The key, as above, and with a package before 0.9.4 the repository: `sudo zypper removerepo bitter-browser` |
| pacman | `sudo pacman -R bitter-browser` | The `[bitter-browser]` section (`[bitter-browser-aarch64]` on ARM) of `/etc/pacman.conf`, the key (`sudo pacman-key --delete A22AFBDCDAA14B6958228038CAEA87029C2D9818`) and `/var/lib/pacman/sync/bitter-browser*.db*` |
| AUR | `sudo pacman -R` with the package's name | Your AUR helper's build directory |
| Portable archive | `./install.sh --uninstall`, with the `--prefix` of the install | Empty shared directories below the prefix, such as `share/man` |
| Flatpak | `flatpak uninstall --user br.com.bebitterbebetter.browser.Bitter` | The GNOME runtime, which other applications may use (`flatpak uninstall --unused` removes it if none does), and the Flathub remote |

Uninstalling never touches your data: profiles, website data, caches,
downloads, the keys in the system keyring, and your choice of default
browser in `~/.config/mimeapps.list`, which the desktop ignores when the
browser is gone. A new install finds the profiles again.

To delete the profiles too, close the browser first. **This cannot be
undone**: history, bookmarks and settings are gone, also from backups of
these directories once the keys are deleted. [Export](backup.md) what you
want to keep.

```sh
# Native packages and the portable archive
rm -r ~/.config/bitter-browser ~/.local/share/bitter-browser ~/.local/share/bitter-ui \
  ~/.cache/bitter-browser ~/.cache/bitter-ui
# Flatpak
flatpak uninstall --user --delete-data br.com.bebitterbebetter.browser.Bitter
# The keys of every profile of every install, in the system keyring
secret-tool clear application br.com.bebitterbebetter.browser.Bitter
```

[Profiles and local data](profile.md) lists what each directory holds. The
*Packages* workflow checks each removal on every build
(`packaging/linux/test-uninstall.sh` and `test-uninstall-flatpak.sh`).

## Desktop integration

Every native package installs the same files (`meson.build`):

| File | Purpose |
| --- | --- |
| `/usr/share/applications/br.com.bebitterbebetter.browser.Bitter.desktop` | Menu entry, `WebBrowser` category, `http`, `https` and HTML MIME types, `StartupWMClass` for docks |
| `/usr/share/icons/hicolor/{16..512}/apps/…png`, `scalable/apps/…svg` | Icons for menus, docks and window switchers on every desktop |
| `/usr/share/metainfo/br.com.bebitterbebetter.browser.Bitter.metainfo.xml` | Listing in GNOME Software and KDE Discover |
| `/usr/share/glib-2.0/schemas/…gschema.xml` | Window size and maximized state |
| `/usr/share/xfce4/helpers/bitter-browser.desktop` | Xfce *Default Applications* web browser entry |
| `/usr/share/licenses/bitter-browser/LICENSE` | License (Debian: `/usr/share/doc/bitter-browser/copyright`) |

Package triggers refresh the desktop database, icon cache and GSettings
schemas after install and removal.

### Make Bitter Browser the default browser

In the browser: **Preferences > General > System > Default browser > Make
Default**. It registers the browser for `http`, `https`, `text/html` and
`application/xhtml+xml` in `~/.config/mimeapps.list`. It also updates
existing overrides for the active desktop and keeps other handlers as
fallbacks. It then runs `xdg-settings` for additional desktop settings.
In the Flatpak the row points to the system settings instead, because the
sandbox cannot change them.

From a terminal on any desktop:

```sh
xdg-settings set default-web-browser br.com.bebitterbebetter.browser.Bitter.desktop
xdg-settings get default-web-browser
```

| Desktop | Where to choose it | Stored in |
| --- | --- | --- |
| GNOME | Settings > Apps > Default Apps > Web | `mimeapps.list` |
| KDE Plasma | System Settings > Default Applications > Web browser | `kdeglobals` and `mimeapps.list` |
| Xfce | Settings > Default Applications > Internet > Web Browser | exo helpers and `mimeapps.list` |
| Cinnamon | System Settings > Preferred Applications > Web | `mimeapps.list` |
| MATE | Preferred Applications > Internet > Web Browser | `mimeapps.list` |
| Budgie, Hyprland, Sway and others | `xdg-settings` (above) or `handlr` | `mimeapps.list` |

On Debian-based systems, `sudo update-alternatives --config x-www-browser`
also chooses the browser for programs that call `x-www-browser` or
`sensible-browser`.

## Upgrading from com.bitterbrowser.Browser

Before 0.6.0 the application ID was `com.bitterbrowser.Browser`. The domain
`bitterbrowser.com` belongs to another product, so the ID moved to a domain
the project controls.

- Native packages: the browser profile (`~/.config/bitter-browser`,
  `~/.local/share/bitter-browser`) is unchanged. The saved window size resets
  once. Choose the browser as default again if it was the default.
- Flatpak: the profile moves with the ID. Remove the old app and copy its
  data before the first start of the new one:

  ```sh
  flatpak uninstall --user com.bitterbrowser.Browser
  mkdir -p ~/.var/app/br.com.bebitterbebetter.browser.Bitter
  cp -a ~/.var/app/com.bitterbrowser.Browser/. ~/.var/app/br.com.bebitterbebetter.browser.Bitter/
  ```

The metainfo lists the old ID in `<provides>` and `<replaces>`, so software
centers treat the new ID as its successor.

## Maintainer guide

### APT, RPM and Flatpak repositories

The APT, RPM and Flatpak repositories live on the website, under
`https://browser.bebitterbebetter.com.br/packages/`:

| Path | Content |
| --- | --- |
| `apt/amd64/`, `apt/arm64/` | Flat APT repositories (`Suites: ./`): `InRelease`, `Release`, `Release.gpg`, `Packages` and the `.deb` in `pool/` |
| `rpm/` | One RPM repository for `x86_64` and `aarch64`, with signed packages and a signed `repodata/repomd.xml` |
| `flatpak/`, `bitter-browser.flatpakref` | An OSTree repository with the commit of each architecture's release bundle, and the file that installs from it |
| `bitter-browser-repositories.asc`, `.gpg` | The public key, armored and binary |
| `snapshots/X.Y.Z/` | The same tree for each of the last three releases, to roll back to |

The *Repositories* workflow (`.github/workflows/repositories.yml`) publishes
them. The *Release* workflow calls it after the GitHub release is published,
and it can republish a release by hand:

```sh
gh workflow run repositories.yml -f tag=v0.9.0
```

It runs `packaging/linux/publish-repositories.sh`, which:

1. downloads the `.deb`, `.rpm` and `.flatpak` assets and checks their
   attestations;
2. checks that the signing key is the one in
   `packaging/linux/bitter-browser-repositories.asc`, the key the packages
   trust;
3. builds the tree with `packaging/linux/build-update-repositories.sh`,
   which checks each package against the release checksums and signs the
   indexes and the RPMs; `packaging/linux/build-flatpak-repository.sh`
   imports the bundles, signs their commits and the summary, and writes the
   `.flatpakref`;
4. checks every signature, with `gpgv` and by pulling the Flatpak commits
   with the check on;
5. uploads the tree to `snapshots/X.Y.Z/` and to `packages/` with
   `rsync --delay-updates`, so new indexes appear only after all the files
   they name;
6. compares what the website serves with what it built.

The workflow then installs from the repositories on Debian 13, Ubuntu 26.04,
Fedora 44 and openSUSE Tumbleweed
(`packaging/linux/verify-published.sh apt-repo|dnf-repo|zypper-repo`), and
from the `.flatpakref` on both architectures, where it also updates the
bundle of the release before, once that one names the repository.
The website deploy (`scripts/deploy-site.sh`) never touches `packages/`.

To publish from a workstation, run the script on Debian or Ubuntu with
`apt-utils`, `createrepo-c`, `rpm`, `gnupg`, `flatpak`, `ostree` and `rsync`. It reads the key
and the website settings from `.env`:

```sh
sh packaging/linux/publish-repositories.sh 0.9.0                 # download, build, upload
sh packaging/linux/publish-repositories.sh 0.9.0 --no-upload --output /tmp/packages
```

To roll back, copy a snapshot over the live tree on the server, for example
`rsync -a --delete --exclude=/snapshots/ packages/snapshots/0.9.0/ packages/`.

The packages trust the key in `packaging/linux/`: `build-deb.sh` puts it in
the `.deb` with a source list that `postinst` copies to
`/etc/apt/sources.list.d/` and `postrm` removes, and the RPM spec installs
`/etc/yum.repos.d/bitter-browser.repo` and the key in `/etc/pki/rpm-gpg/`;
its `%post` copies the repository for `zypper` where `/etc/zypp/repos.d/`
exists, and `%postun` removes the copy.
`packaging/linux/test-install.sh` checks these files in every install test.

### aarch64 packaging

The pipeline has native ARM jobs for Debian packages, Fedora RPMs, portable
archives and Flatpak bundles, on GitHub's hosted ARM runners. The
packages are installed on Debian, Ubuntu, Fedora and openSUSE images of
that architecture. Version 0.8.0 is the first
release that carries them. The installer selects the host architecture.
AppImage remains blocked by the sandbox requirements described below.

[Arch Linux ARM](https://archlinuxarm.org/) is a distribution of its own,
with its own packages and signing key. On 2026-12-22 its repositories had
the WebKitGTK, GTK, libadwaita and Rust versions of Arch Linux, with an
older glibc (2.43) and GCC. It publishes no container image, and packages
for people are not built in someone else's, so
`packaging/arch/alarm-image.sh` makes one on the runner: `pacstrap`
installs the distribution's packages, each checked against the key in
`packaging/arch/archlinuxarm-builder.asc`
([its fingerprint](https://archlinuxarm.org/about/package-signing) is
`68B3 537F 39A3 13B3 E574  D067 7719 3F15 2BDB E6A6`). The package is then
built there from the same recipe as on x86-64.

GitHub release assets are one flat list, so the two architectures cannot
both have a `bitter-browser.db`; the aarch64 repository is
`[bitter-browser-aarch64]`.

### Distribution validation on 2026-12-05

| Check | Result |
| --- | --- |
| v0.7.0 published package checksums and attestations | All 17 checksums matched. The Debian and Fedora packages used for the repository tests passed GitHub attestation verification. |
| Published installer and AUR | The site returned the published v0.7.0 script. The three AUR recipes reported v0.7.0. The release workflow installed packages on seven distribution images. |
| Published installs in clean containers | Debian 13 installed the .deb, Fedora 44 installed the RPM, and openSUSE Tumbleweed installed the portable archive. Arch installed via the latest pacman repository with both signatures required. |
| Updated portable installer on openSUSE Tumbleweed | Dry run left the install prefix untouched. Installation from the real release produced a working `--version` command, and uninstall removed the binary. |
| Default browser registration | An isolated GIO subprocess resolved Bitter Browser as the default for HTTP, HTTPS, HTML and XHTML. The GNOME-specific file retained its comments, the previous browser as a fallback, and unrelated MIME associations. Desktop-session verification remains open. |
| Rust workspace | 306 tests passed with the updated headless wrapper. The prior 400 ms delay in the bookmarks import test failed in both the full suite and in isolation, and the test now waits for the WebKit title. One run timed out while reopening a private tab on loopback. That test then passed in isolation and in the full rerun. Clippy passed. |
| Line coverage | 90.09% across the workspace and 85.60% for `bitter-ui`. The `bitter-ui` floor rose from 85.4% to 85.6%. The coverage run reused the pinned OpenSSL 3.6.3 static build after the vendored rebuild stalled in the make jobserver. |
| Local smoke test on Arch, WebKitGTK 2.54.4 | The first two attachment downloads completed. The loopback server saw the request for `/archive.zip`, and no archive file was created. An isolated probe reproduced that result with both the current debug binary and the published v0.7.0 binary. The updated headless wrapper started the GTK portal without activating the Hyprland backend. |
| Signed update repositories in clean containers | APT on Debian 13, DNF on Fedora 44 and Zypper on openSUSE Tumbleweed installed v0.6.2 and upgraded to v0.7.0 with the same disposable signing key. All three ran the new binary to verify its version. |
| ARM installer selection | A controlled shell fixture selected an arm64 Debian asset, downloaded only metadata in dry run and stopped before invoking APT for a modified package or a duplicate checksum. The arm64 Debian image returned `exec format error` on the local x86-64 Docker host. |

### Pipeline

The *Packages* workflow runs every night, from the *Release* workflow and on
pull requests. A pull request that changes how packages are made runs every
job below; one that changes only code builds and drives the x86-64 Flatpak;
one that changes only documentation, the website or the brand book builds
nothing ([what runs when](ci-release.md#what-runs-when)). The final
*Packages result* job is a required check for `main`. The jobs:

1. **source**: validates the desktop file, the metainfo and every packaging
   script (`shellcheck`), and makes the source archive with `git archive`.
2. **linux** (Debian 13 container): builds from the source archive
   (`packaging/linux/build-stage.sh`), then makes the `.deb`
   (`packaging/debian/build-deb.sh`, checked with `lintian`) and the portable
   archive (`packaging/linux/build-tarball.sh`).
3. **rpm** (Fedora 44 container): `packaging/rpm/build-rpm.sh` builds the spec
   from the source archive and runs `rpmlint`.
4. **arch** (Arch container): `packaging/arch/build-arch.sh` pins the release
   checksums into the three AUR recipes, builds `bitter-browser` and
   `bitter-browser-bin` with `makepkg`, runs `namcap`, writes each `.SRCINFO`
   and installs both packages. On a release, `packaging/arch/make-repo.sh`
   signs the package and builds the signed pacman repository. **arch-arm**
   does the same on an ARM runner, in the image of
   `packaging/arch/alarm-image.sh`, and then what **verify-arch** does.
5. **flatpak**: builds the bundle with the network off
   (`packaging/linux/build-flatpak.sh`; see
   [below](#what-a-flatpak-bundle-was-built-with)), installs it, checks the version,
   drives it over MCP from inside its sandbox and with
   `scripts/daily-smoke.py --flatpak` from outside it, and checks the
   application sandbox, the sandbox of each web process and the installed
   permissions against the manifest with `scripts/sandbox-probe.py
   --flatpak`; see [Sandbox and page boundaries](sandbox.md#inside-the-flatpak).
   Before it installs the bundle, the job installs the one of the previous
   release and uses it; the new one must open that profile.
   `packaging/linux/test-flatpak-update.sh` serves both from a repository
   signed for the test: `flatpak update` must take the older bundle to the
   newer one, and must refuse another key. It also signs the new bundle as a
   release does and installs it on a system without the browser. The bundle
   the job keeps has no signature; the *Release* workflow signs it.
6. **verify-linux**, **verify-rpm** and **verify-arch** start as soon as
   their own artifacts are ready. Each distribution and architecture
   installs once with `test-install.sh`. From that image,
   `packaging/linux/probe-in-container.sh` checks the web process sandbox
   as an unprivileged user, then runs `test-uninstall.sh` in a separate,
   normally confined container: `scripts/install.sh --uninstall`, after which
   nothing of the package, the repository or its key may stay. See [Sandbox and page boundaries](sandbox.md).
7. **upgrade**: installs the previous release on Debian 13, Fedora 44 and
   Arch, uses it (two pages, a bookmark, a cookie, open tabs), upgrades to
   the package of the run and checks that it opens the same profile
   (`packaging/linux/upgrade-in-container.sh`). The previous release is the
   newest one with a lower version. Try it with two directories of
   published packages; the old one also needs that release's source
   archive, and an Arch package goes in a `pkg` directory:

   ```sh
   packaging/linux/upgrade-in-container.sh debian:trixie deb 0.9.2 old 0.9.3 new
   ```

8. **smoke**: installs the `.deb` on Ubuntu 26.04 and drives the installed
   browser with `scripts/daily-smoke.py`, then runs the sandbox probe on
   the runner itself, where Ubuntu's own limits on user namespaces apply.

The *Release* workflow then publishes the GitHub release with all assets,
checksums, SBOM and attestations; installs the published release with the
one-line installer and the pacman repository on each distribution
(`packaging/linux/verify-published.sh`); and only then pushes the three
recipes to the AUR with
[`KSXGitHub/github-actions-deploy-aur`](https://github.com/KSXGitHub/github-actions-deploy-aur),
which regenerates `.SRCINFO`. The first push creates each AUR package.
The AUR step is its own workflow, `.github/workflows/aur.yml`: it takes the
recipes from the tag and the checksums from the published, attested assets.
To publish an existing release again (for example after an AUR outage), run
`gh workflow run aur.yml -f tag=vX.Y.Z`.

Building locally needs Docker; for example, the `.deb`:

```sh
docker run --rm -v "$PWD:/src:ro" -v "$PWD/out:/out" debian:trixie sh -c '
  cp -a /src /work && cd /work && sh packaging/linux/install-build-deps.sh &&
  . /root/.cargo/env && sh packaging/linux/build-stage.sh /out/stage &&
  sh packaging/debian/build-deb.sh 0.9.0 /out/stage /out'
```

### What a Flatpak bundle was built with

`packaging/linux/build-flatpak.sh` fetches the sources of the manifest
first. It then builds in a network namespace that has no network, so a
source that the manifest does not name stops the build. Beside the bundle
it writes `bitter-browser-X.Y.Z-ARCH.flatpak-build.txt`: the bundle's
checksum and the Flathub commits of the GNOME runtime, the GNOME SDK and
the SDK's Rust extension, which holds the compiler. The *Release* workflow
publishes and attests the file with the other assets.

The bundle itself also names the runtime and SDK commits, in 0.9.3 too, but
not the one of the Rust extension:

```sh
flatpak run --command=grep br.com.bebitterbebetter.browser.Bitter -- '-commit"' /app/manifest.json
```

The runtime a person runs with comes from Flathub and moves on with its
updates; the commit in the file is the one the build used.

Only the Flatpak is built this way. The Arch recipes fetch the crates in
`prepare()` and then tell Cargo to stay offline. The `.deb`, `.rpm` and
portable recipes also run `cargo fetch --locked` before compilation and
set `CARGO_NET_OFFLINE=true` from the build phase onward. This controls
Cargo only. Flatpak additionally restricts the build environment itself.

### Secrets

The release needs these repository secrets (Settings > Secrets and
variables > Actions). The owner keeps the values in `.env` at the repository
root, which git ignores; `.env.example` lists the names.

| Secret | Value | Used by |
| --- | --- | --- |
| `AUR_USERNAME` | AUR account name | AUR job |
| `AUR_EMAIL` | AUR commit email | AUR job |
| `AUR_SSH_PRIVATE_KEY` | Private SSH key registered on the AUR account | AUR job |
| `PACMAN_GPG_PRIVATE_KEY` | Armored secret key of *Bitter Browser Packages* | arch and arch-arm jobs (`make-repo.sh`) |
| `PACMAN_GPG_FINGERPRINT` | `A22AFBDCDAA14B6958228038CAEA87029C2D9818` | arch and arch-arm jobs |
| `REPOSITORY_GPG_PRIVATE_KEY` | Armored secret key of *Bitter Browser Repositories* | *Repositories* workflow |
| `REPOSITORY_GPG_FINGERPRINT` | `5F0AED1C11FD703645D97EFEAB96D0B89DFC79E5` | *Repositories* workflow |
| `REPOSITORY_GPG_PASSPHRASE` | Passphrase of that key | *Repositories* workflow |
| `SITE_SSH_PRIVATE_KEY`, `SITE_SSH_KNOWN_HOSTS` | Hostinger SSH key and the server's host keys | *Website* and *Repositories* workflows |

The *Website* and *Repositories* workflows also read the repository variables `SITE_SSH_HOST`,
`SITE_SSH_PORT`, `SITE_SSH_USER` and `SITE_REMOTE_DIR`.

The owner keeps both signing keys, their passphrase and their revocation
certificates in `.env` and in the password manager as well.

The pacman key expires on 2029-11-23. To rotate it, generate a new ed25519
signing key, replace `packaging/arch/bitter-browser-packages.asc`, update both
secrets and `.env`, and announce the new fingerprint in the release notes. If
the key leaks, import the revocation certificate kept in `.env`, publish the
revoked public key, and rotate.

The repository key expires on 2029-12-10. Rotate it before then, in two
releases, so installed copies never meet an index signed by a key they do
not trust: first ship packages that trust both keys (both in
`/usr/share/keyrings/bitter-browser.gpg` and in the RPM key file), then
switch the repository to the new key once that release is out. Extending the
expiry date (`gpg --quick-set-expire`) and shipping the refreshed public key
in a release is simpler while the key is safe.

### Version bump

`scripts/check-version.py` also checks `packaging/arch-bin/PKGBUILD` and
`packaging/rpm/bitter-browser.spec`. Bump them with the other version files
(see [CI, coverage and releases](ci-release.md#releases)).

### Flathub

Not submitted yet (DIST-05). Flathub forbids AI-written manifests and
AI-opened submissions, so the owner submits the app by hand following
[docs/flathub.md](flathub.md).

### Not shipped yet

| Channel | Status |
| --- | --- |
| AppImage | Blocked. WebKitGTK 6.0 starts its helper processes from a path compiled into the library and always confines them with bubblewrap. A relocatable AppImage needs a private mount namespace (host `bwrap`) to keep that sandbox, which Ubuntu 24.04+ restricts with AppArmor. Shipping it with the sandbox off is not acceptable for a browser. |
| Flathub | Owner submission (above). |
| COPR, openSUSE Build Service, Launchpad PPA | Not planned: the APT and RPM repositories above already update Debian, Ubuntu, Fedora and openSUSE Tumbleweed. |
| Snap Store | Not planned before Flathub; the GNOME snap extension would need its own WebKitGTK 6.0. |
