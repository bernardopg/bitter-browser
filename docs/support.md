# Release and support contract

Policy revision 2, from version 0.9.1 (written on 2026-12-16). It replaces
revision 1 of the 0.4 release series, which named the Arch package and the
Flatpak on x86-64 only.

Bitter Browser is an experimental, local-first desktop browser for Linux.
No release is production-ready until every
[production release gate](release-gates.md) has evidence and a sign-off.
This page says which systems the project supports, what that promise means,
and which defaults a new profile starts with. How to install on each system
is in [Distribution and desktop integration](distribution.md).

## What "supported" means

A configuration is a package channel on a distribution and an architecture.
It is **supported** when all of these hold:

1. The *Release* workflow builds its package
   (`.github/workflows/release.yml`, which calls
   `.github/workflows/packages.yml`).
2. The *Packages* workflow installs that package on a clean system of that
   distribution and architecture, checks its files and version
   (`packaging/linux/test-install.sh`), starts the browser, and the
   [sandbox probe](sandbox.md) finds every layer on every web process
   (`packaging/linux/probe-in-container.sh`). This runs every night when
   `main` has changed, on every pull request that changes how packages are
   made, and on every release ([what runs
   when](ci-release.md#what-runs-when)). A release is not published when
   one of its jobs fails.
3. The distribution keeps WebKitGTK, GTK and libadwaita up to date with
   security fixes, as a maintained release of that distribution does.

For a supported configuration the project promises that:

- a bug that is reported there is a bug of the browser, and it is fixed in
  the latest release ([security policy](../SECURITY.md));
- a release that fails there is not published.

**Built and tested, not supported** means that CI builds and checks the
configuration, but one condition above is missing; the row names which.
Reports are welcome and are fixed where the fix is the browser's, but the
project makes no promise that the configuration keeps working, and it can
leave the matrix without notice.

Everything that is in neither list is **not tested**. It may work. Nothing
in the repository checks it.

## Matrix

The state on 2026-12-16, for version 0.9.1. The evidence is the job of the
workflow named in the row; the sandbox results with their versions are in
[Sandbox and page boundaries](sandbox.md#results).

### Supported

| Channel | Distribution | Architecture | Checked by |
| --- | --- | --- | --- |
| pacman package: the signed pacman repository and the AUR packages `bitter-browser` and `bitter-browser-bin` | Arch Linux | x86-64 | *Packages*: `arch` (builds the AUR recipes and the package from them), `install` and `sandbox` on `archlinux:latest`. *Release*: `verify` installs the published package and the repository |
| The same pacman packages, from 0.9.4; the repository is `[bitter-browser-aarch64]` | Arch Linux ARM | aarch64 | *Packages*: `arch-arm` builds the packages from the same recipes, installs them and probes the sandbox. *Release*: `verify-arch-arm` installs the published package and the repository |
| `.deb` and the signed APT repository | Debian 13 | x86-64, aarch64 | *Packages*: `install` and `sandbox` on `debian:trixie`, both architectures. *Release* and *Repositories*: `verify` on both |
| `.deb` and the signed APT repository | Ubuntu 26.04 | x86-64, aarch64 | *Packages*: `install` and `sandbox` on `ubuntu:26.04`, both architectures; `smoke` runs the whole smoke test and the sandbox probe on the installed `.deb` on the Ubuntu 26.04 runner itself, with its own kernel (x86-64). *Release* and *Repositories*: `verify` (x86-64) |
| `.deb` and the signed APT repository | Linux Mint 23 | x86-64 | *Packages*: `install` and `sandbox` on the `linuxmintd/mint23-amd64` image |
| `.rpm` and the signed RPM repository | Fedora 44 | x86-64, aarch64 | *Packages*: `install` and `sandbox` on `fedora:44`, both architectures. *Release* and *Repositories*: `verify` on both |
| `.rpm` and the signed RPM repository | openSUSE Tumbleweed | x86-64, aarch64 | *Packages*: `install` and `sandbox` on `opensuse/tumbleweed`, both architectures, and an update from the published repository (x86-64). *Release* and *Repositories*: `verify` on both |
| Portable archive | openSUSE Tumbleweed | x86-64, aarch64 | *Packages*: `install` and `sandbox` on `opensuse/tumbleweed`, both architectures. *Release*: `verify` on both. It has no repository: a new release is installed by hand |

### Built and tested, not supported

| Channel | Distribution | Architecture | Checked by | Missing |
| --- | --- | --- | --- | --- |
| `.rpm` | Fedora Rawhide | x86-64 | *Packages*: `install` and `sandbox` on `fedora:rawhide` | Rawhide is Fedora's development branch and changes every day. It is an early warning for the next Fedora |
| Flatpak bundle (GNOME 51 runtime) | Any distribution with Flatpak | x86-64, aarch64 | *Packages*: `flatpak` builds the bundle offline, installs it, starts it and drives it over MCP on a loopback page, on both architectures | The sandbox inside the Flatpak is probed in CI on both architectures (SEC-01.4), and so is its file chooser portal (TEST-07.2). The [sandbox decision](sandbox.md#decision-by-configuration) keeps it test-only, particularly where the portal cannot spawn a nested sandbox. It updates from a signed repository from 0.9.4 (DIST-06.3) |
| Build from this repository | Ubuntu 26.04 (the CI runner) | x86-64 | *CI*: `test` runs the whole test suite, the smoke test and the sandbox probe; `wayland` runs the test suite and the probe on Wayland | A build for contributors, not a channel. Its libraries are whatever the build machine has |

Inside the Flatpak, the host's Flatpak portal makes the sandbox of each web
process. With a host Flatpak older than 1.16.0 that fails when the session's
environment finds the application in another installation, and WebKitGTK then
runs web processes without a sandbox of their own; see
[the sandbox](sandbox.md#inside-the-flatpak).

### Not tested

- **Other distributions with the native packages**, also those built from
  a tested one: EndeavourOS, Manjaro, CachyOS, Pop!_OS, other Ubuntu
  releases and derivatives, Fedora releases other than 44. The packages
  need glibc 2.41 or newer, GTK 4.14, libadwaita 1.6 and WebKitGTK 6.0
  2.44 or newer; a system with those may run them.
- **The portable archive** on any distribution but openSUSE Tumbleweed.
- **Ubuntu 24.04, Linux Mint 22 and Debian 12** have a glibc and a
  libadwaita too old for the native packages. The Flatpak is the way there,
  with the state of its row above.
- **The AUR package `bitter-browser-git`**, which builds the latest commit
  of `main` on the person's machine.
- **Not built at all:** AppImage (the reasons are in
  [Distribution](distribution.md#not-shipped-yet)), 32-bit systems, Windows,
  macOS and mobile systems.

## Displays

| Display | State | Checked by | Not covered |
| --- | --- | --- | --- |
| X11 | Supported | *CI*: `test` runs the test suite, the smoke test and the sandbox probe on Xvfb. Every *Packages* `sandbox` job and the `smoke` job run the installed browser on Xvfb | A desktop session (see below) |
| Wayland | Supported | *CI*: `wayland` runs the whole test suite, `scripts/wayland-check.sh` (a page loads on Wayland) and the sandbox probe on a headless Weston compositor. The smoke test runs there too | The steps of the smoke test that need real input, which it lists. Installed packages run under X11 only. Three test parts that need a seat return early and say so in the job summary |
| Broadway | Headless mode only | *CI*: `wayland` runs the sandbox probe on `gtk4-broadwayd` | Not a display for a person: headless mode uses it where Xvfb is missing, such as inside the Flatpak ([Automation](agents.md#headless-mode)) |

CI uses headless display servers only. The browser on a desktop session
(GNOME, KDE Plasma, Xfce, Cinnamon, MATE, or a Wayland compositor such as
Hyprland or Sway) is **not verified** by any job; the owner's check of five
desktop sessions is DIST-04.2.

## Architectures

x86-64 and aarch64 (64-bit ARM) are both supported where the matrix says
so. On aarch64 CI builds each package natively on GitHub's ARM runners,
installs it, probes its sandbox and drives the Flatpak. The test suite, the
smoke test and the Wayland job run on x86-64 only.

## Runtime policy

The browser uses the WebKitGTK 6.0 API with WebKitGTK 2.44 as its floor,
GTK 4.14 and libadwaita 1.6 (the feature flags in `Cargo.toml`). The native
packages use the distribution's libraries, so the distribution's updates
carry the engine's security fixes. The Flatpak uses the GNOME runtime
pinned in its manifest (`flatpak/br.com.bebitterbebetter.browser.Bitter.json`,
GNOME 51 for 0.9.1); the app and the runtime are updated together, and the
pinned runtime is moved before its security support ends.

When a supported configuration has an engine flaw without a fix that
affects the browser, the release notes name the configuration, and a
production release waits for a fix or a verified mitigation.
Browser-specific fixes go to the latest release only
([security policy](../SECURITY.md)).

## Product scope

- Included: profiles with encrypted local data, private tabs, automation
  that is off by default ([Automation](agents.md)).
- One window per profile, and one profile open at a time in a desktop
  session. A page that asks for a window gets a tab, and a split view shows
  two tabs side by side. What starting the browser again does:
  - *Without an address*, the open window comes to the front. No second
    window and no second process stays. `--profile` does not change the
    profile of a browser that is running; the profile menu does.
  - *With an address*, such as a link clicked in another program, the
    address opens in a new, selected tab of the workspace on the screen. If
    the browser is asking for the profile's password, the address waits and
    opens after it.
  - *In another desktop session* with the same directories, the profile is
    in use and the browser says so
    ([Permissions and locks](profile.md#permissions-and-locks)).
  - A browser started for automation is always a separate one. It takes no
    link from other programs.
- Not included: browser extensions, account sync and a password manager
  (EXT-01 waits for the owner's decision), and private windows (decision
  log of the [roadmap](../ROADMAP.md), 2026-12-12).
- Website data kept by the engine (cookies, site storage, cache) is
  separate for each profile and is not encrypted by the browser
  ([Profiles and local data](profile.md#what-is-not-encrypted)).
- The interface is in English and Brazilian Portuguese
  ([interface language](adr/0003-interface-language.md)); the review of the Portuguese text is
  open (UI-06.3). Web pages use the languages they provide.

## Default privacy behavior

A new profile stores settings, bookmarks, history, session state and
website data locally. Session restore, content blocking, tracking
prevention and blocking of third-party cookies start on; HTTPS-only mode
starts off (`Preferences::default` in `crates/bitter-core/src/config.rs`).
Site permissions ask first where the engine supports the request, and
remembered answers can be revoked. There is no product telemetry. The
browser's own network activity is page loads, searches sent to the chosen
search provider, and filter-list updates. See
[Profiles and local data](profile.md) and
[Security logging](security-logging.md).

## Production release

What a production release must show, per gate and per configuration of
this matrix, is in the [production release gates](release-gates.md); the
release procedure is in [CI and releases](ci-release.md). Bringing the
gates in line with this matrix is PRD-04.1.
