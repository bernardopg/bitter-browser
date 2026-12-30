# Completed tasks

The record of every task that is done, with the evidence that closed it.
[TASKS.md](../TASKS.md) holds only open work; a task moves here, with its
final status line, in the pull request that closes it. Entries are kept as
they were written, so a statement such as "the browser has a single window"
describes the day the task closed. Newer tasks are added at the end of
their section.

Until 2026-12-12 these entries were part of `TASKS.md`. Three of them
(REL-01, NET-02 and TEST-03) carried a status line that still began with
"Partial" although the gaps it named were closed in the same text; the word
was corrected to "Done" when they were moved here.

## M2 — Security boundaries

### SEC-01 — Engine and sandbox review

P0 · M2 · Depends: none · Agent

**Status:** Completed on 2026-12-18. [Sandbox and page boundaries](sandbox.md)
records the decisions, limitations, permissions and results. The native
matrix includes all twelve artifacts from Packages run 49677012022.
The Flatpak remains test-only. A passing configuration requires both
sandboxes and does not establish portal support.

- [x] **SEC-01.1 — Spike and probe.** Find how to observe the sandbox of a
  running browser from outside, on the development machine (Arch, native):
  the helper processes and their parents, `Seccomp` and `NoNewPrivs` in
  `/proc/PID/status`, the namespaces in `/proc/PID/ns` against the
  browser's, the mounts the web process sees, and the D-Bus proxy. Write
  it as `scripts/sandbox-probe.py`, which starts the browser on a loopback
  page in the headless session and prints one JSON report. *Done when* the
  report for the development build is in the pull request with the
  WebKitGTK and bubblewrap versions, and the script fails when a layer is
  missing.
  *Evidence (2026-12-12):* the report of the development build is the
  first row of [Results](sandbox.md#results) (WebKitGTK 2.54.4,
  bubblewrap 0.13.1, every layer). `--self-test` removes each layer from a
  made-up process tree and the probe fails by its name; two negative
  controls on the real browser are recorded in the same section. The *CI*
  workflow runs the self-test and the probe on every pull request.
- [x] **SEC-01.2 — Hostile local page.** A browser test and a smoke
  scenario with a page loaded from `file:` and one from loopback that try
  to read files outside their directory (frame, `fetch`, `XMLHttpRequest`,
  a link, a download), to open the browser's own pages and to reach a
  loopback port. Record what the engine allows and what the navigation
  policy refuses. *Done when* each attempt has an expected result in the
  test and a row in `docs/sandbox.md`.
  *Evidence (2026-12-12):* `window::sandbox_tests` (two browser tests) and
  `page_boundaries` in `scripts/daily-smoke.py` hold a result for every
  attempt, and [What a page can reach](sandbox.md#what-a-page-can-reach)
  has the rows. The suite passed with 527 tests and the smoke test passed
  on the development machine. What the engine allows a local page: a
  script from any file runs, any file can be shown in a frame or in the
  tab without being read, and requests to loopback are sent.
- [x] **SEC-01.3 — Every native package.** Run the probe on the installed
  `.deb`, `.rpm`, pacman and portable packages, x86-64 and aarch64, in the
  *Packages* workflow. The install jobs run in containers, where the
  sandbox needs the two options above: decide per job between those
  options and the runner itself, and say which was used. Check Ubuntu
  24.04 and later on its own, where AppArmor restricts unprivileged user
  namespaces. *Done when* the workflow publishes one report per job and
  fails on a missing layer.
  *State (2026-12-12):* written and run by hand; the box waits for the
  first run of the workflow. `packaging/linux/probe-in-container.sh`
  installs a package in a container with the usual confinement, then runs
  the probe as a user that is not root in a container with the two
  options; the new *sandbox* job of the *Packages* workflow runs it for
  every native package on both architectures, puts the report in the job
  summary, uploads it, and is part of the required *Packages result*. The
  *smoke* job probes the installed `.deb` on the Ubuntu runner itself, for
  the AppArmor case. Run by hand with the released 0.9.0 packages on
  Debian 13, Ubuntu 26.04, Linux Mint 23, Fedora 44, Arch and openSUSE
  Tumbleweed, x86-64: every layer on each. Not run anywhere yet: aarch64,
  Fedora Rawhide, and a real Ubuntu kernel, whose AppArmor limits on user
  namespaces may also stop bubblewrap inside a container on the runner;
  the first run shows it.
  *Evidence (2026-12-15):* the *Packages* run of pull request #151
  (https://github.com/bernardopg/bitter-browser/actions/runs/49677012022) passed the *sandbox* job for all eleven packages and
  distributions, x86-64 and aarch64, including Fedora Rawhide and Ubuntu
  26.04 and 24.04 runners, each with its report uploaded as an artifact.
  The run before it failed on every job with `bwrap: Failed to make /
  slave: Permission denied`: the probe fails when a sandbox cannot be
  made. That came from Docker's AppArmor profile on the Ubuntu runners;
  the container now runs with `apparmor=unconfined`, still as a user that
  is not root, and the runner lifts Ubuntu's limit on unprivileged user
  namespaces (see [docs/sandbox.md](sandbox.md#running-the-checks)).
  *Pitfall found:* the first form ran the install as root with
  `systempaths=unconfined` and the packages' scripts changed kernel
  settings of the host; see the warning in
  [docs/sandbox.md](sandbox.md#running-the-checks).
- [x] **SEC-01.4 — Flatpak.** Run the probe on the installed Flatpak on
  both architectures: the application sandbox, the permissions of the
  manifest as `flatpak info --show-permissions` gives them, and what the
  web process is confined by inside it. Compare the permissions with what
  the browser needs and remove what it does not. *Done when* the report is
  in CI and every permission of the manifest has a reason in
  `docs/sandbox.md`.
  *Evidence (2026-12-16):* the *Flatpak bundle* jobs of *Packages* run
  [49741368120](https://github.com/bernardopg/bitter-browser/actions/runs/49741368120)
  (commit 54d679d) passed the probe on x86-64 (`ubuntu-26.04`, Flatpak
  1.16.6) and aarch64 (`ubuntu-26.04-arm`): every layer of the application
  sandbox and of each web process, and the installed permissions equal the
  manifest's, each with a reason in
  [Inside the Flatpak](sandbox.md#inside-the-flatpak); reports
  `sandbox-probe-flatpak-<arch>`. None was removed: a feature needs each
  one. The first CI run, on `ubuntu-24.04-arm` with host Flatpak 1.14.6,
  found web processes without a sandbox of their own: before Flatpak
  1.16.0 the portal looks for the application with its own environment
  and WebKitGTK then starts web processes unconfined, with only a warning
  in the log. The probe fails on that, and it is in
  [Findings](sandbox.md#findings) and `BACKLOG.md`, with the owner's
  decision on what the browser should do open there.
- [x] **SEC-01.5 — Displays.** Repeat the probe under X11 (Xvfb), a
  Wayland compositor and Broadway (headless without Xvfb). *Done when*
  each has a row, or a reason why it cannot be run in CI and a line in the
  release record checklist instead.
  *Evidence (2026-12-15):* the three rows of 2026-12-15 in
  [Results](sandbox.md#results): the development build with
  WebKitGTK 2.54.5, bubblewrap 0.13.1 and GTK 4.24.2 had every layer on
  every web process under Xvfb, Weston 15.0.1 (headless) and
  `gtk4-broadwayd`. All three run in CI, so no release checklist line is
  needed: X11 in *Rust checks and coverage*, Wayland and Broadway in
  *Tests on Wayland*. `scripts/headless-session.sh --broadway` is new;
  the probe links the session's Wayland or Broadway socket into the
  browser's runtime directory, and reports whether a web process can
  reach the display's socket: yes under X11 and Wayland, no under
  Broadway.
- [x] **SEC-01.6 — Failure behavior.** Find what happens when the sandbox
  cannot start (no user namespaces, no `bwrap`): the browser must show
  why and load no page, never run a page unconfined. *Done when* a test
  starts the browser in such an environment and checks the message and
  that no page loaded.
  *Evidence (2026-12-12):* `crates/bitter-ui/src/sandbox.rs` tries
  bubblewrap before a profile is opened; `sandbox::tests` and the smoke
  scenario `sandbox_refusal` check the message, the exit status and that
  no profile was opened, with a `bwrap` that refuses. Against the real
  thing, by hand: where the system forbids new namespaces the browser
  ended with status 1 and bubblewrap's own reason (before: status -5 and
  nothing). The same module drops the two variables that loosen WebKit's
  sandbox; *CI* runs the probe with the switch set and expects every
  layer. Not covered: a system with no `bwrap` on the search path, where
  the check is left to WebKit.
- [x] **SEC-01.7 — Document and decide.** `docs/sandbox.md`: the table of
  channel, architecture and display with the result, date and versions;
  the layers and what each protects; the Flatpak permissions with
  reasons. Each configuration is *supported*, *fixed* or *refused*, and
  `docs/support.md` and `docs/threat-model.md` say the same. *Done when*
  the document is published and the threat model no longer says "review
  during SEC-01".

  *Evidence (2026-12-18).* All 24 web processes in the twelve native
  reports passed every layer. The local 0.9.2 build also passed the ten checks
  on each of two web processes under each of X11, Wayland and Broadway.
  Versioned rows and channel decisions appear
  in the sandbox guide included by the website builder. The support and
  threat model guides link to that decision.

## M3 — Installed packages

### OPS-01 — Reproducible packaging

P0 · M3 · Depends: none · Agent

**Status:** Done; closed on 2026-12-22. Every native package is built in CI,
installed from the release assets (#11, #12), upgraded from the previous
release with a profile in use (OPS-01.1, #209) and removed without leaving
anything of its own (OPS-01.2, #214). The Flatpak is built with the network
off, and each release says what it was built with (OPS-01.3). The `.deb`,
`.rpm` and portable builds still download their crates while they build
([BACKLOG.md](../BACKLOG.md#distribution)).

- [x] **OPS-01.1 — Upgrade.** In clean environments, install the previous
  release, use it (a profile with history, bookmarks and a session), then
  upgrade to the candidate: Flatpak, pacman, `.deb`, `.rpm`. *Done when*
  the profile opens with its data after each upgrade, in CI. *Evidence:*
  the jobs *Upgrade the deb / rpm / pacman* (Debian 13, Fedora 44, Arch;
  `packaging/linux/upgrade-in-container.sh`) and the steps "Use the
  previous release" and "Open the profile of the previous release" of the
  *Flatpak bundle* jobs, all with `scripts/profile-upgrade-check.py`. The
  profile key is in a file there, not in a keyring.
- [x] **OPS-01.2 — Uninstall.** Remove each package and list what stays:
  files of the package, the repository file and key, the profile. *Done
  when* nothing of the package stays, and `docs/distribution.md` says what
  stays on purpose and how to remove it.
  *Evidence:* the *Verify* jobs of *Packages* run
  `packaging/linux/test-uninstall.sh` for the `.deb`, `.rpm`, pacman and
  portable packages, and the *Flatpak bundle* jobs
  `test-uninstall-flatpak.sh`; both run `scripts/install.sh --uninstall`
  and then look for anything with the package's name. What stays on purpose
  is in [Uninstall](distribution.md#uninstall). Version 0.9.3 failed
  the check (2026-12-22): a license directory, the RPM key and pacman's
  database stayed, and other repositories could be lost from
  `/etc/pacman.conf`.
- [x] **OPS-01.3 — Provenance.** Record the Flatpak runtime and SDK
  commits a release was built with, and check the build needs no network
  after the sources are fetched. *Done when* the release record template
  has the lines and a CI job builds with the network off.
  *Evidence:* `packaging/linux/build-flatpak.sh`, which the *Flatpak
  bundle* jobs run on x86-64 and aarch64: it fetches the sources, builds in
  a network namespace without a network, and writes the commits of the GNOME
  runtime, the GNOME SDK and the Rust extension to a `.flatpak-build.txt`
  file that the release publishes and attests. With no source fetched the
  build fails, and with a network the script refuses to build (checked on
  2026-12-22). The record template is *Release check records* in
  [AGENTS.md](../AGENTS.md#release-check-records); the record of 0.9.3 has
  the lines, read from its published bundles.

### SEC-07 — Private tabs and data clearing

P0 · M3 · Depends: TEST-07.1 · Agent

**Status:** Done; closed on 2026-12-22. Clearing history, cookies and site data, cache
and downloads by time range, with a smoke test for history and cookies
(#15). WebKitGTK cannot select cookies by age, so ranged clears remove the
cookies of sites visited in the range. Private tabs use a separate
ephemeral engine session discarded with the last private tab, and keep no
history, session entry, zoom level, permission answer or saved download
record; browser tests and the smoke test cover isolation, restart and the
cookie jars. Private windows are not part of the product (roadmap,
2026-12-12).

- [x] **SEC-07.1 — On the Flatpak.** Run the private tab and the clearing
  scenarios on the installed Flatpak, and list every path under
  `~/.var/app/` the browser writes, before and after a private tab and
  after clearing everything. *Done when* the scenarios pass in CI and
  [docs/profile.md](profile.md) names the Flatpak paths. *Evidence:*
  the scenarios `private_browsing` and `data_on_disk` of
  `scripts/daily-smoke.py --flatpak`, in the *Flatpak bundle* jobs on both
  architectures; the paths are under
  [In the Flatpak](profile.md#in-the-flatpak).
- [x] **SEC-07.2 — What clearing leaves.** After *Clear everything*, list
  what is still on disk in a native profile (engine caches, service worker
  storage, HSTS, favicon database, media keys) and clear or document each.
  *Done when* a browser test checks the list. Known from SEC-07.1
  (2026-12-22): the icon database keeps page addresses, and the `origin`
  file of a site's storage directory keeps the site's address.
  *Evidence:* `window/clearing_tests.rs`: `clearing_leaves_no_site_on_disk`
  visits two HTTPS sites that store in ten places, clears for all time and
  for the last hour, and finds no file that names them and no file outside
  [What clearing leaves](profile.md#what-clearing-leaves). It failed with
  each of the five fixes undone (2026-12-22): icons, HSTS, the disk cache
  for a range, tracking prevention for a range, and the storage directory
  of an open site. `data_on_disk` checks the same on the Flatpak without
  exceptions. Media keys: WebKitGTK writes only a salt, as encrypted media
  is not available.

### NET-01 — Network ownership

P1 · M3 · Depends: TEST-07.1 · Agent

**Status:** Done; closed on 2026-12-22. WebKit owns networking. Preferences choose the
system proxy settings, no proxy, or a manual `http`, `https` or `socks`
proxy with exceptions, validated before use and without stored
credentials; private tabs follow it. A browser test routes ordinary and
private tabs through a loopback proxy and checks the exception list and
"No proxy".

- [x] **NET-01.1 — Proxy on the Flatpak.** The manual proxy and "No proxy"
  on the installed Flatpak. *Done when* the scenario passes in CI.
  *Evidence:* `proxy_modes` in `scripts/daily-smoke.py --flatpak`, in the
  *Flatpak bundle* jobs: a manual proxy carries ordinary and private tabs,
  loopback included, a listed host goes past it, and "No proxy" leaves the
  stored address unused.
- [x] **NET-01.2 — System proxy.** Where the system setting comes from on
  each desktop (GSettings, the portal, the environment) and which of them
  the browser follows, native and Flatpak. *Done when* a test covers the
  sources a test can set and `docs/daily-browsing.md` names the rest.
  Seen on 2026-12-22: in the Flatpak, "System settings" did not follow
  `http_proxy`, although the variable reaches the sandbox, while the guide
  says that the mode follows the environment.
  *Evidence:* `system_proxy` in `scripts/daily-smoke.py`: natively, in the
  smoke jobs of *CI* and *Packages*, the variables with `no_proxy`, the GNOME
  settings, which win over the variables and are followed while the browser
  runs, and the Plasma settings; on the Flatpak, in the *Flatpak bundle*
  jobs, the session's variables through the desktop portal. The Flatpak does
  not follow a variable of its own because GLib asks the portal there, and
  the portal has the session's environment. The browser keeps that: the
  other resolver (`GIO_USE_PROXY_RESOLVER=libproxy`) also offers a direct
  connection after the proxy, which would go past a proxy that fails. The table of sources is in
  [Daily browsing](daily-browsing.md#what-system-settings-follows).

### TEST-07 — Harness for the installed Flatpak

P0 · M3 · Depends: SEC-01.4 · Agent

**Why.** SEC-07, UI-03, NET-01 and the automation follow-up all miss the
same thing: a check on the Flatpak.

**Status:** Done; closed on 2026-12-22. The *Packages* workflow builds the
bundle offline, installs it and drives it on x86-64 and aarch64, from inside
its sandbox (`scripts/mcp-debug-check.py` through
`scripts/flatpak-mcp-launcher.sh`, over stdio, headless on the Broadway
display) and from outside it (TEST-07.1), with real windows and a file
chooser that the test answers (TEST-07.2). It also drives the published
bundle of the previous release headless (TEST-07.3).

- [x] **TEST-07.1 — Drive the Flatpak.** Find how the smoke scenarios can
  drive the browser inside the Flatpak: the automation socket reached from
  inside the sandbox (`flatpak run --command=`), or from outside through a
  shared directory. This also answers the open automation limit "reaching
  a browser inside Flatpak from a program outside it". *Done when* one
  scenario of `scripts/daily-smoke.py` passes against the installed bundle
  in CI on both architectures. *Evidence:* the step "Drive the installed
  bundle from outside its sandbox" of the *Flatpak bundle* jobs (x86-64
  and aarch64) runs the scenario `agent_automation` with
  `scripts/daily-smoke.py --flatpak`. It reaches the browser from outside
  through the part of the runtime directory that Flatpak shares. The first
  runs found two bugs: the browser refused every client outside its PID
  namespace (#206), and web processes could not load the network extension.
- [x] **TEST-07.2 — Portals in the test session.** The file chooser goes
  through `xdg-desktop-portal`; give the headless session a portal backend
  that a test can answer, without touching the desktop's own portals (see
  the rules of `scripts/headless-session.sh`). *Done when* a test picks a
  file through the portal and the desktop is intact after the run.
  *Evidence:* `scripts/headless-session.sh --portals` gives the session a
  file chooser that a test answers (`scripts/portal-backend.py`), and the
  scenario `portal_file_chooser` of `scripts/daily-smoke.py --flatpak`, in
  the *Flatpak bundle* jobs, cancels one chooser and then picks a file the
  sandbox cannot read; the page reads all of it. On a desktop with its own
  portals running (Arch, 2026-12-22), after the runs no portal unit had
  failed and `/run/user/UID/doc` was still mounted.
- [x] **TEST-07.3 — Headless Flatpak.** Run the published bundle with
  `--automation --headless` and the MCP server against it. *Done when* the
  run is in CI and the line under [Limits](agents.md#limits) is
  removed or rewritten.
  *Evidence:* the step "Drive the published bundle headless over MCP" of the
  *Flatpak bundle* jobs, on both architectures, with the previous release.
  `agent mcp --headless` starts the browser with `--automation --headless`
  in the same sandbox, opens a loopback page and reads its console, requests
  and response bodies. The job *Run the published Flatpak* of the *Release*
  workflow repeats it, and the scenarios of TEST-07.1 and TEST-07.2, with
  the bundle just published; its first run is the next release. The line
  under [Limits](agents.md#limits) is rewritten.

### DIST-06 — Package repositories and updates

P0 · M2 (update check), M3 (the rest) · Depends: none · Agent

**Status:** Done; closed on 2026-12-22. Signed [APT and RPM
repositories](distribution.md#apt-rpm-and-flatpak-repositories) are live at
`browser.bebitterbebetter.com.br/packages/`, signed with the *Bitter
Browser Repositories* key; the *Repositories* workflow publishes each
release and installs from them on Debian, Ubuntu, Fedora and openSUSE. The
`.deb` and `.rpm` add the repositories from 0.9.0 on.

- [x] **DIST-06.1 — First real update.** 0.9.0 is the first release whose
  packages add the repository, so the next release is the first that can
  prove an update. *Done when* the release workflow of that release shows
  `apt` and `dnf` taking a machine from 0.9.0 to it, and the run is
  linked here.
  *State (2026-12-16):* 0.9.1's *Release* workflow only reinstalled the
  package through its repository, so the box stays open. By hand, with
  `packaging/linux/verify-published.sh apt-update|dnf-update 0.9.1 0.9.0`
  in containers on x86-64, `apt-get upgrade` took Debian 13 and Ubuntu
  26.04 from 0.9.0-1 to 0.9.1-1 through the signed repository, and
  `dnf upgrade` took Fedora 44 from 0.9.0-1 to 0.9.1-1.

  *Evidence (2026-12-17).* The [0.9.2 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/49992313237)
  upgraded 0.9.1 through the signed repositories on Debian 13, Ubuntu
  26.04 and Fedora 44. A workflow run starting from 0.9.0 is still missing.

  *Evidence (2026-12-18).* Local containers upgraded from 0.9.0 to 0.9.2
  through the published repositories on all three distributions. The
  release matrix now checks both 0.9.0 and the preceding version.

  *Done on 2026-12-18.* The [0.9.3 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/50395900536)
  took 0.9.0 to 0.9.3 through the signed repositories: `apt-get upgrade`
  on [Debian 13](https://github.com/bernardopg/bitter-browser/actions/runs/50395900536/job/155498027267) and
  [Ubuntu 26.04](https://github.com/bernardopg/bitter-browser/actions/runs/50395900536/job/155498026580), and `dnf upgrade` on
  [Fedora 44](https://github.com/bernardopg/bitter-browser/actions/runs/50395900536/job/155498027910). The same run upgraded 0.9.2 on all
  three.

- [x] **DIST-06.2 — openSUSE.** The RPM carries no repository file for
  openSUSE, and openSUSE is installed from the portable archive in CI.
  Decide between a `zypper` repository built from the same RPM and
  staying with the archive and the installer; implement it or write the
  reason in `docs/distribution.md`. *Done when* an openSUSE install in CI
  updates from a repository, or the document says why it does not.
  *Evidence:* the RPM built on Fedora and its signed repository serve
  Tumbleweed. *Packages* installs the package there and probes its sandbox on
  both architectures, and the job *Update from the published repository*
  takes the release before the latest one to the latest with `zypper dup`
  (0.9.2 to 0.9.3 on 2026-12-22).
- [x] **DIST-06.3 — Flatpak repository.** A signed OSTree repository on
  the website with a `.flatpakref`, so the Flatpak updates before the app
  is on Flathub. *Done when* `flatpak update` takes an installed bundle to
  the next release in CI.
  *Evidence:* `packaging/linux/test-flatpak-update.sh`, in the *Flatpak
  bundle* jobs of *Packages*, installs the bundle of the previous release as
  one that names a signed repository; `flatpak update` takes it to the bundle
  of the run, and a repository signed with another key changes nothing. The
  *Repositories* workflow publishes the repository with each release and
  installs from it; its first run is the next release, and the first update
  between two published releases the one after that.
  *Corrected after 0.9.4 (2026-12-22):* the repository worked, but a system
  without the browser refused the bundle of the release itself, because only
  the repository's commit was signed. The checks had always installed the
  bundle over an older one. The *Release* workflow now signs the bundles and
  installs each from nothing before it publishes.

### DIST-07 — Arch Linux on aarch64

P0 · M3 · Depends: none · Agent

**Status:** Done; closed on 2026-12-22. [Native ARM
jobs](distribution.md#aarch64-packaging) build Debian, RPM, portable
and Flatpak packages on hosted ARM runners and install them on Debian,
Ubuntu, Fedora and openSUSE on every pull request; v0.8.0 is the first
release with them. An AppImage is not part of this task (roadmap,
2026-12-12; reasons in [docs/distribution.md](distribution.md)).

- [x] **DIST-07.1 — Arch Linux ARM.** Arch Linux ARM is a separate
  distribution with its own repositories. Find whether its WebKitGTK 6.0
  and toolchain build the package on a hosted ARM runner; then either add
  `aarch64` to the AUR recipes and the pacman repository, or record why
  not. *Done when* an aarch64 package installs in CI, or the reason is in
  `docs/distribution.md` and the task closes as *not shipped*.

  *Evidence:* the job *Arch Linux ARM packages and pacman repository* of
  *Packages* makes an image from the distribution's signed packages, builds
  `bitter-browser` and `bitter-browser-bin` from the AUR recipes, installs
  both, probes the sandbox of the installed browser and removes it. The
  repository is `[bitter-browser-aarch64]`
  ([why](distribution.md#aarch64-packaging)). The *Release* workflow
  installs the published package and the repository in the job *Install the
  published release on Arch Linux ARM*; its first run is the next release.

## M4 — Daily browsing

### UI-01 — Navigation correctness

P0 · M4 · Depends: none · Agent

**Status:** Done; closed on 2026-12-24. Address and search interpretation, back, forward,
reload, stop, redirects, titles and addresses set by scripts, error pages,
focus and cancellation are implemented, and each has a test (#8, #10 and
the audit below). [Daily browsing](daily-browsing.md) specifies focus
and cancellation.

- [x] **UI-01.1 — Closing audit.** Go through the task's list (address and
  search interpretation, back, forward, reload, redirects, title and
  address updates, loading errors, HTTP error pages, focus, cancellation)
  and name the test for each, on loopback pages. Add the tests that are
  missing; HTTP error pages (4xx and 5xx with and without a body) and a
  navigation cancelled by another are the likely gaps. *Done when* a table
  of behavior and test is in the pull request and the suite passes.

  *Done on 2026-12-24.* The table is in the pull request, and the tests that
  were missing are in `crates/bitter-ui/src/window/navigation_tests.rs`.
  They found four defects, fixed in the same pull request: a page could ask
  for a permission in the name of the site the person was on the way to, an
  error answer without a body left the window blank, *Back* inside a page
  that uses the history API left the tab with the wrong address, and a load
  stopped in its first moment never ended.

### UI-02 — Tabs and workspaces

P0 · M4 · Depends: none · Agent

**Status:** Done; closed on 2026-12-24. Workspaces, reorder, background
tabs, close-last-tab, reopen, pop-ups as related tabs, duplicate, mute,
move, bulk close, folders, pins, unloading, split view, layout densities
and Zen Mode are implemented with browser tests and smoke scenarios (see
[Daily browsing](daily-browsing.md)). The browser has one window per
profile ([support contract](support.md#product-scope)).

- [x] **UI-02.1 — Contract and closing audit.** Write "one window per
  profile" into `docs/support.md`, and what a second launch and a link
  from another program do. Then the same audit as UI-01.1 for the task's
  list: close-last-tab, reorder, background tabs, pop-ups, workspace
  switch and keyboard behavior. *Done when* the table of behavior and
  test is in the pull request.

  *Done on 2026-12-24.* The contract is in [the support
  contract](support.md#product-scope) and the table is in the pull
  request. The tests that were missing are in
  `crates/bitter-ui/src/window/tab_tests.rs`, and the smoke test starts the
  browser a second time with and without an address. The audit found two
  defects, fixed in the same pull request: a link from another program was
  lost while the browser asked for the profile's password, and an arrow key
  in the tab list moved the keyboard to the page after one step.

- [x] **UI-02.2 — Compact sidebar and dialogs.** Verified on
  `ui/ui-02-sidebar` (2026-12-18). Keep workspace names available as
  tooltips, group split tabs without losing either tab's controls, and put
  the current avatar and Preferences in the footer. Store the optional
  picture in the profile vault. Keep the palette inside the main window,
  window controls on the right and external links legible in About.
  *Done when* the desktop checks cover a restored pair, switching panes,
  setting and removing a photo and opening the palette on Hyprland.

  *Evidence (2026-12-18).* X11 sessions with temporary profiles covered
  a restored split, PNG selection and persistence after restart, and the
  change from Portuguese to English after restart. The vault test also
  checks removal. The About link was checked with the Dux icon theme.
  The palette tests checked the parent window on X11 and headless Weston.
  On the owner's Hyprland session with Dux icons, an isolated profile
  migrated from two workspaces to five. Alt+1 through Alt+5 selected the
  corresponding workspace. The palette, About, Profiles and Preferences
  stayed in the same window on the same compositor workspace. Checked the
  private tab, History, Bookmarks and Downloads actions, changed pins with
  the context menu, restarted to check persistence and restored defaults.
  Daily smoke passed. The final workspace run passed 639 tests, skipped
  two and found one assertion expecting a raw internal URI. Updated that
  expectation to the localized title and reran all seven suggestion tests
  successfully. The regression test also checks that saved data is unchanged.

### UI-08 — Restored window clipping on X11

Completed on 2026-12-29. [Reproduction and results](../BUGS.md#ui-08--restored-windows-clipped-on-nvidia-390)
cover a GeForce GTX 460 running driver 390.157 on Xfce.

- [x] Select Cairo before GTK starts on affected local X11 displays.
  The renderer selection test covers explicit overrides, other drivers,
  secondary GPUs, missing system information, Wayland and forwarded X11.
- [x] Check the workspace numbers, profile avatar and page edges in full
  desktop captures after restoring, leaving fullscreen and reopening the
  installed package with no renderer override.

## M5 — Operations

### OPS-06 — Faster checks

P1 · M5 · Depends: none · Agent

**Status:** Done; closed on 2026-12-22 (#225). Owner request: the checks
made development slow. [What runs when](ci-release.md#what-runs-when)
says what each kind of change runs.

- [x] **OPS-06.1 — Run each check once, where it can find something.** Look at
  where the workflows spend their time and remove what is repeated or
  waits. No check may be lost: what a pull request no longer runs must run
  every night and before a release. *Done when* the runs of a pull request
  before and after are measured. Done on 2026-12-22:
  a pull request that changes code went from 14 to about 6 minutes, and
  from 107 to about 23 machine minutes; the 25 machine minutes of the same
  checks on `main` after the merge are gone. Before: the runs of #224
  (Packages 51196555474, CodeQL 51196555499). After: CI 51203563254, CodeQL
  51205397406 and Packages 51205394389.

## P0 — Linux distribution (priority)

- [x] **DIST-01 — Native packages and AUR.** `.deb`, `.rpm`, portable `.tar.xz` with installer, AUR `bitter-browser`, `bitter-browser-bin` and `bitter-browser-git`, built from the source archive and installed on Debian, Ubuntu, Mint, Fedora, Arch and openSUSE in CI. Depends: OPS-02.
  *Status:* The [v0.7.0 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/46318867404) passed the install matrix and the AUR publication for [#68](https://github.com/bernardopg/bitter-browser/pull/68). All three AUR recipes were confirmed on 2026-12-05.
- [x] **DIST-02 — Signed pacman repository.** Serve `[bitter-browser]` from the latest release, signed with the *Bitter Browser Packages* key; verify the documented setup in CI after each release. Depends: DIST-01.
  *Status:* The [v0.7.0 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/46318867404) passed the published repository check. A clean Arch container installed v0.7.0 with both database and package signatures required on 2026-12-05.
- [x] **DIST-03 — One-line installer.** `curl -fsSL https://browser.bebitterbebetter.com.br/install.sh | sh` with checksum verification, per-distribution method, uninstall and dry run. Depends: DIST-01, DIST-08.
  *Status:* The [v0.7.0 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/46318867404) installed from the published script. The live site returned the identical script on 2026-12-05. Verification now also covers dry run and uninstall for native and portable methods.
- [x] **DIST-08 — Project website.** `browser.bebitterbebetter.com.br` with the brand, downloads, `install.sh` redirect and the Flathub verification file; keep the owner's main site deploy from deleting it. Depends: BRAND-01.
  *Status:* Done; closed on 2026-12-12. Live since 2026-11-24 (`site/`, *Website* workflow): landing page, install commands, `install.sh` redirect, brand page with media kit and brand book PDF, no third-party requests. Since v0.8.0 the usage guides of `docs/` are published under `/docs/`, written from the Markdown files by `scripts/build-site-docs.py` at each deploy. The Flathub verification file is `site/.well-known/org.flathub.VerifiedApps.txt`; its token comes with the submission (DIST-05). The owner's main site deploy keeps `public_html/browser` since bernardopg/BeBitter#159 was merged.
- [x] **BRAND-01 — Visual identity.** Logo, icon set, typography, palette, slogan and media kit applied to the app icon, metainfo branding colors, README and website. Depends: none.
  *Status:* [Brand book](../branding/README.md); every asset is generated by `branding/build.py`. The GitHub social preview image must be uploaded by hand in the repository settings.

## P0 — Define the product and release gates

- [x] **PRD-01 — Product contract.** Decide target users, supported Linux distributions/architectures, display servers, WebKitGTK minimum and update policy, accessibility targets, privacy defaults, and explicitly unsupported features. Publish a versioned support matrix and release criteria. Depends: none.
  *Status:* Policy revision 1 is published in [Release and support contract](support.md).
- [x] **PRD-03 — Inventory and ownership.** Audit each workspace crate, dependency, runtime, data store and UI entry point; identify owner/maintainer and choose implement, defer or remove for every placeholder. Ensure claims in README and settings match actual capabilities. Depends: PRD-01.
  *Status:* [Component inventory](components.md) records maintainers, runtime and storage owners, entry points and decisions about deferred components.
- [x] **DOC-01 — Documents that describe version 0.9.** The support contract, the threat model and the architecture described version 0.4 and contradicted the rest. DOC-01.1 support contract with one matrix; DOC-01.2 threat model whose every statement names its test or task, with the automation row split; DOC-01.3 architecture from which a contributor finds the file for a change; DOC-01.4 the two drafts marked with the task that finishes each. Depends: none.
  *Status:* Done; closed on 2026-12-16 (branch `doc/doc-01-contracts`). DOC-01.1: [support.md](support.md) revision 2 defines *supported* (the release builds the package, *Packages* installs it on that distribution and architecture and the sandbox probe finds every layer, the distribution patches its libraries) and gives the matrix with the CI job behind each row: native packages on Arch Linux, Debian 13, Ubuntu 26.04, Linux Mint 23 and Fedora 44 and the portable archive on openSUSE Tumbleweed are supported; Fedora Rawhide, the Flatpak and the development build are built and tested, not supported; X11 and Wayland are supported displays, desktop sessions not verified. The roadmap's scope line, its decision log (2026-12-16) and the table of [distribution.md](distribution.md#supported-systems) say the same; README, the release notes template and the website no longer name Ubuntu 25.10, Fedora 43 or Arch derivatives. DOC-01.2: [threat-model.md](threat-model.md) revision 2: one network session per profile, workspaces inside a profile, private tabs in an ephemeral session; the sandbox row says what CI checks today (native packages on x86-64 and aarch64, the development build on X11, Wayland and Broadway); SEC-03 and NET-02 rows name their tests instead of "verify"; the automation row is seven rows, each with its tests. Every test named in it exists in the code on that date. DOC-01.3: [architecture.md](architecture.md) has the crates and what each must not do, the processes with a diagram, startup, where data lives, the paths of a navigation, a download and an automation call, and a table from a change to its file. DOC-01.4: both drafts open with their state and the subtasks that end it, and [README.md](README.md) shows it. Left to other tasks: the Flatpak's row (SEC-01.4, SEC-01.7), the network row (SEC-04, pull request #161), the portal path of downloads (UI-03.1), the release gates (PRD-04.1) and the independent review (PRD-02).

## P0 — Browser security and privacy

- [x] **SEC-03 — Internal pages.** Audit `bitter://` and `load_html` origins, data-to-HTML escaping, links, CSP and privilege boundaries; run isolated browser regressions with hostile titles/URLs and show that web pages cannot access privileged resources. Depends: SEC-02.
  *Status:* Internal pages escape titles and addresses, carry a Content Security Policy without network, frame, form or `<base>` access, and are reachable from internal pages only. Unit tests check the policy on every page; browser tests show that stored titles with markup do not run and that a web page cannot trigger the delete and edit actions of History and Bookmarks (#8, #14).
- [x] **SEC-06 — Privacy controls.** Implement and test settings actually offered to users, including cookie/storage policy, tracker/ad blocking and HTTPS-only mode; otherwise remove or clearly mark controls as unavailable. Prove blocking behavior against deterministic local fixtures, not just configuration flags. Depends: PRD-03, SEC-02.
  *Status:* Content blocking, HTTPS-only, tracking prevention and third-party cookie settings work; element hiding is proven against a local fixture (#15). The smoke test checks network blocking and site exceptions on loopback. A browser test proves the cookie policy with two loopback sites: a third-party cookie is stored only when the preference allows it, and first-party cookies are kept in both modes.

- [x] **SEC-04 — TLS and transport.** A disposable certificate authority trusted by the browser under test and by nothing else (SEC-04.1); expired, not yet valid, wrong host, revoked and unknown-issuer certificates (SEC-04.2); mixed content on a secure page (SEC-04.3); a secure page that redirects to plain HTTP, with HTTPS-only mode on and off (SEC-04.4). Depends: none.
  *Status:* Done; closed on 2026-12-16 (branch `sec/sec-04-tls-and-mixed-content`), measured with WebKitGTK 2.54.5, glib-networking 2.90.1 and GnuTLS 3.8.14. **SEC-04.1:** WebKitGTK 6 has no trust anchor for a network session, and GnuTLS reads no environment variable for one, so `scripts/test-authority.sh` makes an authority per run and runs its command in a private mount namespace where it is the only anchor at every system trust location (bubblewrap where it nests, otherwise passwordless `sudo` and `unshare`, as on Ubuntu runners; the sudo path was also run in Arch and Ubuntu 26.04 containers on 2026-12-16). The smoke scenario `trusted_authority` loads a loopback `https:` page signed by it, then checks that the system's TLS client refuses the same server and that every file at the system trust locations is unchanged (local run on 2026-12-16; the *CI* smoke step runs it). **SEC-04.2:** `window::tls_tests::invalid_certificates_are_blocked_with_their_own_reason` shows "Secure connection failed" with its own reason for expired, not yet valid and wrong-host certificates and one reason, an untrusted authority, for self-signed and unknown-issuer ones, with no request reaching the server; the page now names the reason. The engine does not check revocation: `revocation_is_not_checked_by_the_engine` loads a certificate that names a revocation list and an OCSP responder, and neither is asked. The engine sometimes reports a refused handshake on a second attempt as a cancelled connection, so the test gives each attempt a window of its own and allows three (*Engine limits* in `BACKLOG.md`). **SEC-04.3:** `mixed_content_on_a_secure_page` holds each result, listed in [Secure connections](navigation-policy.md#mixed-content): scripts, style sheets, frames and `fetch` blocked, images from the page's host upgraded, images from IP addresses blocked, loopback images allowed, and a form to `http:` sent, after which the address bar says not secure. **SEC-04.4:** `a_secure_page_that_redirects_to_plain_http` covers both modes; it found that HTTPS-only mode replaced the downgrade only after the plain request was sent, fixed in the same branch by deciding the redirect before it leaves; the same late upgrade of typed addresses and links is recorded in `BACKLOG.md`. The network row of the [threat model](threat-model.md) states the verified controls.
- [x] **SEC-10 — HTTPS-only mode before the first request.** With HTTPS-only mode on, no plain HTTP request for a page leaves the browser before the upgrade, whichever way the page is opened: a typed address, a suggestion of the address bar, a bookmark or history entry, a link or script of a page, a form (its data sent over HTTPS), Back and Forward, a restored tab, a page sent by another application, a new tab or window a page opens, and automation (SEC-10.1). What the mode does when the secure version fails or sends the browser back to HTTP, and the local hosts it leaves alone, stay as they were. Depends: SEC-04.
  *Status:* Done; closed on 2026-12-16 (branch `sec/https-only-first-request`, on top of SEC-04), measured with WebKitGTK 2.54.5. **SEC-10.1:** the browser's navigation policy cannot do it: WebKitGTK reports a frame's navigation exactly as the page's own (same type, same addresses, no frame), and reports the start of a load only after the request was sent, with the previous address for a navigation the page started. The upgrade is now the engine's: a content filter (`https_only::filter_rules`) turns every top document asked for over plain HTTP into its HTTPS version in the web process, before the request, and blocks one on a port other than 80, which the engine does not upgrade and the browser then asks for over HTTPS itself; local hosts and the hosts the user chose to open over HTTP are exceptions. Navigations wait for the filter while it is compiled, after start or when the mode is turned on. `window::https_only_tests` holds every way of opening a page in four browser tests through a loopback proxy that records each request; with the change reverted, each of them sent a plain request first, and a script on a page that had been upgraded loaded the plain page. The same tests hold the question for a site without a secure version, the plain page after it, local hosts and a frame of a public site on a local page, which stays the engine's. For a site that sends HTTPS back to HTTP, the browser now sees the second redirect after the engine has followed it over HTTPS, so `window::tls_tests::a_secure_page_that_redirects_to_plain_http` allows that HTTPS request to be sent again until the browser stops the load (up to three times on a CI runner on 2026-12-16; the test accepts up to nine, well below the engine's redirect limit of 20); no plain request leaves.

## P0 — Data safety and reliability

- [x] **DATA-01 — Profile model.** Define profile paths, permissions, locking, XDG/Flatpak behavior and multi-instance semantics; replace silent path-creation failures and literal `~` fallbacks with explicit, tested errors. Verify isolated temporary profiles and concurrent launches. Depends: PRD-01.
  *Status:* Locked owner-only XDG profile, explicit errors and concurrent launch behavior (#8). See docs/profile.md.
- [x] **DATA-02 — Storage lifecycle.** Add versioned SQLite schema migrations and rollback/recovery strategy for history/bookmarks; test empty, old, corrupted, read-only and disk-full databases without touching real user profiles. Depends: DATA-01.
  *Status:* Versioned SQLite migrations with rollback and tests on legacy, corrupted, newer-version, read-only and disk-full databases (#8).
- [x] **DATA-03 — Configuration integrity.** Validate and migrate configuration; handle malformed/partial/unknown data, atomic saves and failed writes visibly without silently destroying user settings. Test interrupted writes and restarts. Depends: DATA-01.
  *Status:* Validated configuration with atomic saves, external edit detection and tested failure paths (#8, #15).
- [x] **DATA-04 — Session restore.** Specify tab/workspace state and private-session exclusions, then implement atomic persistence, clean shutdown and crash recovery; test corrupted session files, concurrent changes and restart. Depends: DATA-01, UI-02.
  *Status:* Atomic session snapshots, crash recovery and lazy restore, with smoke tests (#8). No private sessions exist to exclude. Since profiles, the session is a document in the profile's encrypted vault and also holds folders and pins.
- [x] **DATA-05 — Backup and import/export.** Define portable bookmark/history backup format and conflict policy; implement validation, safe recovery and user confirmation; test malicious and oversized input. Depends: DATA-02.
  *Status:* [Backup, export and import](backup.md): bookmarks as a Netscape HTML file and a versioned JSON backup of bookmarks and history, from Preferences. Imports are validated, size-capped (32 MiB, 100,000 records per list), transactional and confirmed by the user first; existing bookmarks are kept and history is merged. Unit tests cover hostile, oversized and malformed input; a browser test covers the round trip between two profiles.
- [x] **REL-01 — Failure handling.** Replace silent degraded states with actionable UI, preserve data on failure, handle web-process crashes and restart/recovery, and test offline, process termination and storage failures. Depends: DATA-01–03.
  *Status:* Done. Web process crashes, network and certificate failures show recovery pages; storage failures show actionable toasts (#8, #10). A page that fails while offline says so and reloads when the connection returns. Browser tests cover the crash and reload, the offline retry, a profile directory that cannot be written and a full disk: with the history, bookmark and session databases unable to grow, each failed write shows its toast, the page and the data saved before stay intact, and writes succeed again once there is space.

## P0 — Core browsing behavior

- [x] **UI-03 — Downloads and uploads.** Destination choice, unique names, overwrite protection, progress, cancel, failure reporting, a persistent list and uploads, also through the desktop's file chooser on the Flatpak. Depends: TEST-07.2.
  *Status:* Done; closed on 2026-12-22. The behavior came with #10 and #14. UI-03.1: `scripts/daily-smoke.py --flatpak`, in the *Flatpak bundle* jobs on x86-64 and aarch64, drives the installed bundle with a file chooser that the test answers. `portal_downloads` saves to the download directory without asking, gives a name with path separators, a new line, an escape character and DEL one safe name inside it, and, with "ask where to save", cancels one download and saves others to a directory the sandbox cannot read, once over a file the person chose to replace; no other file appears there. `portal_file_chooser` gives a page a file the sandbox cannot read, and nothing when the chooser is closed. No change to the browser was needed. Not covered: whether the grant of a file saved this way outlasts the desktop session, which decides if the download list can still open it.
- [x] **UI-04 — Bookmarks and history.** Complete CRUD, search, delete/clear, escaping and error states; prove persistence and timestamp/FTS behavior on real temporary SQLite databases. Depends: DATA-02, SEC-03.
  *Status:* History and bookmarks with search and filters, clearing history, and deleting single entries from their own pages; only those pages can trigger deletion (#8, #14, #15, #30). The address bar star shows and toggles the bookmark of the current page. The Edit Bookmark dialog changes the title and the address, from the page (Ctrl+Shift+D) or from the Bookmarks list, without taking another bookmark's address. Bookmarks and history can be exported and imported. Browser tests cover hostile sources, the edit rules and the import round trip.
- [x] **UI-05 — Settings and browser identity.** Replace the placeholder settings page with accessible controls tied to effective persisted behavior; show security state and errors accurately, including unavailable controls. Depends: DATA-03, SEC-06.
  *Status:* Preferences in four pages tied to effective behavior, with save errors, a site panel showing connection state, and a display test (#8, #15).

## P1 — Networking and optional product capabilities

- [x] **NET-02 — Content blocking lifecycle.** If included in v1, integrate `bitter-adblock` with requests, define filter provenance, refresh, integrity, failure and resource limits; test rules and allowlists. Otherwise defer transparently and remove false UI claims. Depends: SEC-06.
  *Status:* Done. `bitter-adblock` converts lists, the browser downloads them over HTTPS in an ephemeral session, validates the format, rejects lists over the 8 MiB size limit, keeps the previous lists on failure, caps rules at 150,000 and refreshes every four days, with a per-site exception (#15). The smoke test proves the cached list blocks requests and that a per-site exception can be enabled and revoked without affecting a different host. A unit test serves both lists from a loopback server: they are downloaded, saved and compiled, and their rule blocks a page's script; fresh lists are not fetched again; an error page, an oversized list and an unreachable site each fail the update while the saved lists keep blocking; and stale lists are fetched again, replacing the old rules. easylist.to publishes no signature, so integrity means the HTTPS transport, the format check and the size limit ([Daily browsing](daily-browsing.md#privacy)).
- [x] **DEV-01 — Developer tools.** Decide whether to expose WebKit inspector or implement additional tools; gate access appropriately and test opening, closing and production defaults. Remove placeholder claims. Depends: PRD-03.
  *Status:* WebKit inspector behind F12, Ctrl+Shift+I, Ctrl+Shift+C (picker) and Inspect Element, on by default and switchable in preferences, docked in the tab or in the browser's own window (DEV-02), with a browser test and a smoke scenario. `bitter-devtools` is not used; native panels are DEV-03 to DEV-10.
- [x] **CLI-01 — Command-line contract.** Either implement documented URI, profile, help, version and error semantics or remove the placeholder from shipped packages. Test invalid arguments and running-instance handling. Depends: DATA-01, PRD-03.
  *Status:* The [single-profile launcher contract](daily-browsing.md#command-line-and-default-browser) specifies file and URL inputs. The CI smoke verifies unknown-option rejection and handoff through the installed launcher to the running application.

## P1 — Developer tools: hosted inspector and Bitter DevTools

- [x] **DEV-02 — Host the Web Inspector in the browser's dock and window.** Depends: DEV-01, #143.
  *Status:* Done (M1). #145 hosts the inspector in a dock of each tab (a `GtkPaned`) under the page or beside it, keeps the side and the size in the profile document `inspector.json`, gives it the browser's own window, and adds the lifecycle rules and the *Move Inspector to the Other Side* command, with a browser test, a smoke scenario and the guide. Since #143, Ctrl+Shift+C starts the picker and every window's X11 class matches the desktop file. DEV-02.8: the dock was reviewed in Comfortable, Compact and Ultra Compact, light and dark (a hairline, no double borders), and the product screenshots now include it (`devtools-dark`, on the website, the README and the metainfo). DEV-02.11: the four reports are drafted with reduced cases in [docs/upstream/webkit-inspector.md](upstream/webkit-inspector.md) for the owner to file.
  *Spike findings (WebKitGTK 2.54):* the browser may parent the inspector's view by handling `attach`, `detach` and `open-window`, and `open-window` follows `detach`. A second `attach` while docked comes from a dock button, and the signal does not say which side, so the dock has two sides and the inspector's left and right buttons both dock it on the right. Right after the inspector leaves the tab, WebKit ignores `attach` for a moment while `can-attach` stays false, so the browser asks again. WebKit docks only beside a page with room for both, and opens the window otherwise. When a `GtkPaned` changes orientation, it keeps the end child's size through the first layout, so the share is applied a frame later.
  - **DEV-02.1 — Spike.** Prototype on a branch; answer the questions of Sprint 1 with screenshots and the WebKitGTK version. If the view cannot be hosted, fall back to WebKit's dock and restore its size by the means the spike finds, and keep DEV-02.3 to DEV-02.8 for what still applies. *Done when* the decision and its evidence are in the pull request and this task.
  - **DEV-02.2 — Dock container.** A `GtkPaned` per tab view holds the page and the inspector; the page keeps its minimum size (at least 200 px) and the inspector its own (at least 120 px); the handle uses the browser's separator style; the inspector leaves the pane when it closes, so a closed inspector costs no space. *Done when* opening, resizing by the handle and closing work on a loopback page, and a browser test checks the sizes.
  - **DEV-02.3 — Side dock.** Docked at the bottom or on the right; the inspector's own dock buttons and a command (*Dock Inspector at the Side* / *at the Bottom*) switch it. *Done when* both docks and the switch work from the inspector's buttons and the palette, with a browser test.
  - **DEV-02.4 — Remembered layout.** The side and the size (as a share of the tab view, so it fits other window sizes) are saved in the profile (`inspector.json`, a versioned record like the other profile documents) and used for every tab of the profile. *Done when* a browser test closes and reopens the inspector and restarts the profile, and the size and side come back.
  - **DEV-02.5 — Inspector window.** The inspector's own window is the browser's: an `adw::Window` with a header bar (title "Web Inspector", the site as subtitle, buttons to dock it at the bottom or the side), the app icon and application ID, its size saved in the profile, closed with its tab. *Done when* moving the inspector to its window and back works from both its own buttons and the header bar, the title follows navigation, and the window closes with its tab or the browser.
  - **DEV-02.6 — Lifecycle.** Each tab keeps its own inspector state; switching tabs shows the right dock or window; the memory saver never unloads a tab whose inspector is open; a web process crash closes the inspector cleanly; split view shows the inspector of the pane in use; private tabs and Zen Mode keep the dock; full screen of the page hides the dock and brings it back. *Done when* browser tests cover tab switch, unload, split view, private tab, crash and full screen.
  - **DEV-02.7 — Keyboard and commands.** F12 and Ctrl+Shift+I toggle the dock or the window, Ctrl+Shift+C picks (both presses as in #143), Escape in the inspector stays the inspector's; the dock commands are in the palette and the shortcut editor; focus returns to the page when the inspector closes. *Done when* a browser test drives each shortcut and the focus is checked.
  - **DEV-02.8 — Look.** The dock's frame, handle and corners follow the content area in light and dark and in Comfortable, Compact and Ultra Compact; no double borders with the page or the sidebar. *Done when* screenshots of each combination are in the pull request and reviewed.
  - **DEV-02.9 — Verification.** Unit tests of the layout record; browser tests listed above; a smoke scenario that opens the dock, resizes it, moves it to the side and to its window and back, and restarts; coverage floors raised. *Done when* the full suite and the smoke test pass in CI and locally.
  - **DEV-02.10 — Documentation.** The *Web Inspector* section of [Daily browsing](daily-browsing.md), the changelog, the product screenshots with the dock, and DEV-01's status. *Done when* the docs match the behavior and the website shows them.
  - **DEV-02.11 — Upstream.** Draft WebKit bug reports with reduced cases for: a setter for the docked height, a call that starts the element picker, the GTK font of the inspector's form controls, and the empty `console.table` row; the owner files them. *Done when* the drafts are attached to the DEV-02 issue.
- [x] **DEV-03 — Architecture of the native developer tools.** A vertical slice measured, the record of where the panels read from and what they cost, and the design specification. Depends: M5 closed.
  *Status:* Done; closed on 2026-12-16 (pull request #162, branch `dev/dev-03-slice-and-record`, and branch `dev/dev-03-3-design-spec`). The 0.9.1 panels (`window/panels.rs`, Ctrl+Shift+J) read an ordinary tab from the automation recorder (`AgentLog`), fed by WebKit's signals and a script in the page, without the web process extension; capture starts when the tab's panel opens and stops when it closes. [ADR 0002](adr/0002-developer-tools.md) records the data sources, the limits (500 messages and 500 requests per tab, bodies 2 MiB each and 32 MiB in all, oldest first out) and the measurements of `scripts/devtools-bench.py`: memory stays bounded under 5,000 messages and 2,000 requests, the panel window costs about 22 MiB, and capture of a flood costs about 9 MiB in each of the browser and web processes and 16 to 20 % of load time. The design specification is the section [Bitter DevTools](../branding/README.md#bitter-devtools) of the brand book: system fonts with monospace for data and no dimmed text, libadwaita's named colors for levels and statuses with an icon and a word beside every color, WCAG ratios measured in light and dark against the list, the toolbar and selected rows of all nine accent colors, rows of 32, 28 and 24 px for the three densities, the empty state of each panel, and the Adwaita icon of each level, status and action. Left to other tasks: the panels still live in a window of their own (DEV-08.1); the record's findings (a panel's *Clear* and input line change what an automation client reads, clearing browsing data does not clear the panels, the document on screen keeps copying `fetch` responses after its panel closes) belong to DEV-04 and DEV-05; telling a blocked request from a failed one belongs to DEV-05.1.
  - **DEV-03.1 — Vertical slice.** On a branch, a panel in the dock that lists the console messages and the requests of an ordinary tab, read from one recorder shared with automation. Measure memory and load time with the panel closed, open, and with 5,000 messages and 2,000 requests. *Done when* the measurements and the answer to the question above are in the pull request. Done on 2026-12-16: `scripts/devtools-bench.py` runs `window::panels::tests::devtools_cost`, two series of 7 runs of each scenario recorded in [docs/assets/benchmark/2026-12-16/](assets/benchmark/2026-12-16/) and in ADR 0002, which answers the question. Measured on the panel window of 0.9.1, not in the dock (see the decision log of the roadmap).
  - **DEV-03.2 — Record.** `docs/adr/0002-developer-tools.md`, from the slice: data sources per panel; cost; privacy; one recorder for automation and panels; and whether messages logged before the panel opened are kept, with the cost of keeping them. *Done when* the record is merged with the measured limits. Done on 2026-12-16: [docs/adr/0002-developer-tools.md](adr/0002-developer-tools.md).
  - **DEV-03.3 — Design specification.** Typography, colors of levels and statuses, row heights per density, empty states and icons, in the brand book's terms. *Done when* it is in `branding/README.md` or the record. Done on 2026-12-16: [branding/README.md#bitter-devtools](../branding/README.md#bitter-devtools), linked from ADR 0002; colors resolved by GTK from libadwaita 1.10.0 in light and dark in the headless session, ratios computed with the WCAG 2.2 formula, icon names checked in adwaita-icon-theme 51.0.
- [x] **DEV-06 — Storage panel.** The site's cookies with their flags, its local and session storage, and *Clear Site Data*, in the Storage panel of Bitter DevTools. Depends: DEV-03, DEV-08.1.
  *Status:* Done; closed on 2026-12-16 (branch `dev/dev-06-storage-panel`). The panel (`window/storage_panel.rs`) is a `GtkColumnView` with rows of 32, 28 and 24 px per density. Cookies come from the cookie manager of the tab's network session, so `HttpOnly` cookies show too, with domain, path, expiry, `HttpOnly`, `Secure` and `SameSite`; the site's cookies are those whose domain covers the page's host, as the preferences' *Clear Browsing Data* matches them. Local and session storage are read and changed by `window/inspect.js` (shared with the MCP debugger's `js_inspect`, which keeps its output) in the isolated world `bitter-inspection`, which keeps no state between calls. *Clear Site Data* asks first, then removes the cookies and the data types of the preferences' *Cookies and site data* (`hooks::SITE_DATA`) of the sites whose name covers the page's host. The panel reads again when its page finishes loading. Version 0.9.1 had shipped a first version (pull request #151, 2026-12-15) that read only what scripts can see.
  - **DEV-06.1 — Cookies.** Of the site: list, edit value and expiry, delete, clear; `HttpOnly`, `Secure` and `SameSite` shown. Done on 2026-12-16: `window::storage_panel::tests::the_storage_panel_lists_edits_deletes_and_clears_the_sites_cookies` (an `HttpOnly` cookie set by the server shows with its flags; a new value and expiry reach `document.cookie`, and an `HttpOnly` cookie's new value the next request's `Cookie` header; an expiry in the past ends a cookie; delete one; clear all).
  - **DEV-06.2 — Local and session storage.** List, edit, delete, clear, through a script in an isolated world. A named script world used only through `call_async_javascript_function` loses its globals when each call ends (found 2026-12-06): keep no state in it. Done on 2026-12-16: `window::storage_panel::tests::local_and_session_storage_edits_show_in_the_page_and_survive_a_reload` (edits show in the page at once and survive a reload in the same tab, for both areas; delete; clear).
  - **DEV-06.3 — Clear site data.** With the same rules as Preferences. Done on 2026-12-16: `window::storage_panel::tests::clear_site_data_asks_and_empties_this_site_only` (*Cancel* keeps everything; *Clear Site Data* empties the cookies, local and session storage of `127.0.0.1`, and `localhost` keeps its own).

- [x] **DEV-11 — Elements and layout.** M8 · Depends: DEV-08.1. [Guide and captures](developer-tools.md).
  - DEV-11.1: Grid spans, gaps and reversed Flexbox items verified 2026-12-17 by `layout_map_tracks_grid_spans_and_reversed_flex_items` (#196).
  - DEV-11.2: Named grid areas and flex axes on scroll, resize and cleanup verified 2026-12-17 by `overlay_follows_layout_without_touching_the_document` (#197).
  - DEV-11.3: Create, edit, move, delete and undo with a valid selection verified 2026-12-17 by `dom_edits_keep_selection_and_undo_the_same_nodes`.

### DEV-16 — Advanced storage

P1 · M8 · Depends: DEV-06 · Agent

**Status:** Done. The Storage panel reads IndexedDB, Cache Storage and service workers in the top frame. The guide covers limits and clearing.

- [x] **DEV-16.1 — IndexedDB.** Browse databases, stores and paged records read-only. Test empty data, large values and origin changes.
  On 2026-12-18, `indexed_pages_are_bounded_and_reset_on_navigation` verified 26 large records, paging and navigation to an empty origin.
- [x] **DEV-16.2 — Cache and workers.** List cache entries and worker registrations. Verify refresh and clearing site data against two origins.
  *Verified 2026-12-28.* `cache_entries_and_workers_refresh_and_clear_only_for_this_site` checks two hosts, redaction, refresh, confirmed clearing and revisiting both origins. It also checks the selected control and refresh button in the side dock.

## P1 — Agent automation: MCP, CLI and headless

- [x] **AGT-01 — Scope, consent and threat model.** Decide which profiles an agent may drive (default: a separate, ephemeral agent profile; the daily profile only after explicit consent in the window, per session), what an agent may never do (read saved keys, open `bitter://` pages with actions, read `file:` addresses outside granted roots, answer permission questions for the person), and how the window shows that an agent is in control. Extend [the threat model](threat-model.md) with the agent as an actor, prompt injection from page content, and a local process that connects to the control interface. Depends: PRD-02.
  *Status:* Done; rules accepted by the owner on 2026-12-07 with one change: the person can grant more, up to everything ("yolo mode"). Defaults: automation is off unless the browser starts with `--automation`; it uses a separate profile, `Agent`; a client opens `http:` and `https:` addresses only; sites are refused what they ask permission for; the window is marked; calls are logged by name without content. Grants, given at start and never from inside the session: `permissions`, `files`, `browser-pages`, `uploads`, `profile`, or all of them with `--yolo` ([Grants](agents.md#grants-and-yolo-mode)). The threat model has the boundary. Consent in the window (`attach`) and temporary profiles came with AGT-13.
- [x] **AGT-02 — Automation architecture decision.** Record in an ADR the choice between a native control interface, WebKit's automation session with WebDriver (classic and BiDi), WebKit's remote inspector protocol, and a translation layer for the subset of the Chrome DevTools protocol that Puppeteer and Playwright clients need. Measure what each one can do on WebKitGTK 6 for input, snapshots, network, console and screenshots before choosing. Depends: AGT-01.
  *Status:* Done: [ADR 0001](adr/0001-automation-interface.md). The browser keeps its native control interface, with the command line and the MCP server as its clients. WebDriver, the remote inspector and a DevTools protocol layer are not offered, for the reasons the record gives. It holds what was measured on WebKitGTK 2.54.4: WebDriver classic drives navigation, input, scripts, screenshots and cookies, has no PDF, console, network or permission commands, and no BiDi in this build; the remote inspector accepts any connection to its port. The record says when to look again.
- [x] **AGT-03 — Control interface.** A versioned, documented JSON-RPC interface on a Unix socket in the private runtime directory, with peer credential checks, a per-session token, one controller per profile and an audit log without page content. It reaches a running window or starts one. Tests cover refused peers, a wrong token, concurrent clients and a browser that exits in the middle of a call. Depends: AGT-02, DATA-01.
  *Status:* Done ([protocol](agents.md#the-control-protocol)). JSON-RPC 2.0, one message per line, on a Unix socket in an owner-only directory, with a peer user check, a per-session token, a protocol version, size limits and a record of connections and calls in a file (`agent-audit.log`: time, client, method and outcome, never parameters). One profile has one browser, and a call whose client left is given up. Several clients of the same user may be connected; a client that asks to be the only one (`exclusive` in `session.hello`, `mcp --exclusive`) is, and others get the error `busy` ([Several clients](agents.md#several-clients)). A browser that stops closes every connection, so a client in a call learns it at once. Tests cover a wrong token, another protocol version, broken and oversized requests, a second browser in the same place, concurrent clients, an exclusive client, a browser that stops in the middle of a call and removal of the socket at exit. A browser that was started without `--automation` is reached with `attach`, after the person's consent in its window (AGT-13).
- [x] **AGT-04 — Headless mode.** `bitter-browser --headless` runs without a window on a machine with no display or desktop session, with the web process sandbox on. Evaluate a private compositor, an offscreen surface and the WPE WebKit headless backend; pick one and document the limits (GPU, media, clipboard, portals). Viewport size, device scale, color scheme, locale, time zone and user agent are settable. Works in a container and in CI. Depends: AGT-02, SEC-01.
  *Status:* Done ([Headless mode](agents.md#headless-mode)). `bitter-ui --automation --headless` runs on a private display that the browser starts and the kernel stops with it, with the web process sandbox on. With Xvfb it is an X server without a screen, with real input and the window size a client asks for. Without Xvfb, as inside the Flatpak package, it is GTK's Broadway display, whose web side gets a private Unix socket instead of a TCP port; there input is made by script and the window keeps GTK's size. The page area, user agent, color scheme, languages, pixel ratio, touch, geolocation and reduced motion are set with `emulate`, the time zone when the browser starts. It was run in a Docker container without display, session bus or Xvfb, with the two options the sandbox needs, and the smoke test runs it in continuous integration. A private Wayland compositor, an offscreen surface and WPE WebKit were weighed and not taken, for the reasons in the guide. It was also run inside the sandbox of the Flatpak runtime the package uses, where PNG pictures, traces and PDF work. The guide lists the limits for graphics, pictures, the clipboard, sound, portals and the time zone. Not included: a run of the published Flatpak package, and a time zone that changes during a session.
- [x] **AGT-05 — Page reading for agents.** A snapshot of the page as an accessibility tree with stable element references, in the main frame and in frames; the page as Markdown and as plain text, with links and a main-content mode; a structured extract against a JSON schema; and a marker that separates page content from browser output, so a client can treat it as untrusted. Size limits and paging for large pages. Depends: AGT-03.
  *Status:* Done. `snapshot` gives the page as a tree with element references that stay valid while the element is in the page, including frames of the same site, frames of other sites (whose references carry the frame's name, such as `f1.e3`, and work with the input commands) and open shadow roots; `read` gives Markdown, plain text or HTML, of the whole page or of its main content only (`--main`); `extract` fills a JSON schema from selectors, structured data, `itemprop` attributes and meta tags, with typed values and a list of what is missing ([Commands](agents.md#commands)). `snapshot` and `read` have a size limit, say when they cut and go on from an `offset`. Password values are never read, and the MCP server marks page text as data. `read` as Markdown and text takes the frames' content in, and `extract` reads inside the frame a property names.
- [x] **AGT-06 — Navigation, tabs and waiting.** Open, list, select and close tabs and workspaces; navigate, go back and forward, reload and stop; wait for a load state, a selector, text, a network idle period or a script condition, each with a timeout and a clear error; handle `alert`, `confirm`, `prompt` and `beforeunload` dialogs, file choosers, downloads and pop-ups. The navigation policy (SEC-02) applies to agents without exception. Depends: AGT-03, SEC-02.
  *Status:* Done for the first version ([Automation](agents.md)). Tabs are listed, opened in either workspace, selected and closed, and a workspace is shown; go to an address, back, forward, reload and stop, each waiting for the page; wait for the load, a selector, a text, a script condition or an idle network, with a timeout and a clear error. `alert`, `confirm`, `prompt` and `beforeunload` dialogs are answered by a rule the client sets, and listed; a file chooser is cancelled and recorded (files are given with the upload call of AGT-07); downloads go to the download directory and are listed; a window a page opens is a tab that names its opener. Addresses other than `http:` and `https:` are refused, and the navigation policy decides what pages may open. Browser tests cover each of these and the smoke test covers a download. Permission requests of sites are answered by a rule the client sets (with the grant `permissions`) and listed, and downloads can be cancelled. With the grant `files`, downloads are saved to a directory the client names.
- [x] **AGT-07 — Input and forms.** Click, double click, hover, drag, scroll, type, press keys and key chords, select options, check boxes, fill a whole form in one call and upload files from granted roots, addressed by snapshot reference, selector, text or coordinates. Input goes through the engine as real events, with automatic scrolling into view and actionability checks (visible, enabled, not covered). Depends: AGT-05.
  *Status:* Done ([Automation](agents.md)). Click, double click, hover, drag, scroll, type, press keys and key chords, fill, select options, check boxes, fill a whole form in one call and upload files from a granted folder, addressed by snapshot reference, CSS selector or coordinates, with scrolling into view and checks that the element is visible, enabled and not covered. In headless mode, where the display is the browser's own, pointer and key input goes through the display server (X Test), so pages get trusted events, `:hover` and user gestures; with a window on a person's screen the same commands are carried out by a script in the page, because real input would take the person's pointer and keyboard. Browser tests cover both ways. An element is also addressed by the text a person sees (`text=Sign in`). `fill-form` reaches into frames of other sites, and a drag by script works inside one of them.
- [x] **AGT-08 — Scripts, console and network.** Evaluate a script in the page or in an isolated world and return JSON; read console messages and uncaught errors with their source positions; list requests and responses with status, headers, timing and size, read a body on request, and export a HAR file. Block, mock or change requests by pattern, set extra headers, cookies and offline mode, and throttle the network. Depends: AGT-03, AGT-02.
  *Status:* Done ([Automation](agents.md)). `eval` runs an expression or a function in the page or in an isolated world and returns JSON. `console` lists messages and uncaught errors with their source position. `network` lists requests with number, method, status, type, size, time and, on request, headers; `body` reads a response body; `har` exports HAR 1.2. `block` and `offline` use a content filter; `throttle` slows the session through a loopback proxy of the browser; cookies are listed, set and deleted. `mock` and `headers` hold for every request, the engine's own loads included, through a web process extension that the browser embeds and loads only under automation (it falls back to a page script when the extension cannot be installed). `network --bodies` shows what the page sent with its own requests and `--timing` the time of each phase. `redirect` sends matching requests to another address. Not included: changing the body or the method of a request, which the engine gives no way to.
- [x] **AGT-09 — Screenshots, PDF, recording and emulation.** Screenshot of the viewport, the full page or one element, in PNG, JPEG and WebP; print to PDF; a recording of a session as video or as a trace with snapshots per step; device emulation (viewport, scale, touch, user agent, color scheme, reduced motion, geolocation, locale, time zone). Depends: AGT-04.
  *Status:* Done as far as WebKitGTK allows ([Automation](agents.md)). Screenshot of the part on screen, the full page or one element, in PNG, JPEG and WebP (WebP needs the system's loader); the page as a PDF; a trace of a session with each call, its outcome and a picture per step, saved as a folder with a viewer. Emulation: the page area's size, user agent, color scheme and languages are real engine settings; the time zone is set when the browser starts; the pixel ratio, touch and geolocation are answers to the page's scripts, and reduced motion is both a desktop setting and an answer to scripts. Not included: a video recording, and touch or scale that change how the engine itself behaves.
- [x] **AGT-10 — Performance and audits.** Start and stop a performance trace and report the Core Web Vitals with the elements and requests behind them; CPU and network throttling; memory and tab counts; an accessibility audit from the same tree as AGT-05. Document which Chrome trace insights have no WebKit equivalent. Depends: AGT-08.
  *Status:* Done as far as WebKitGTK allows ([Automation](agents.md)). `perf` reports time to first byte, first and largest contentful paint with its element, DOM content loaded, load, request counts and sizes and the slowest and largest requests, for the page as it is or after a clean reload; `throttle` slows the network; `memory` reports the browser's and its helper processes' memory and the tab counts; `audit` checks accessibility with the roles and names of the snapshot. `perf --record start` and `stop` record what the page does in between: the pauses of the page's thread, measured by the browser because the engine reports no long tasks, the requests and the nodes added. The guide lists what Chrome's trace has and WebKit does not: layout shift, interaction to next paint, CPU profiles and CPU throttling.
- [x] **AGT-11 — MCP server.** `bitter-browser mcp` serves the tools of AGT-05 to AGT-10 over stdio and over streamable HTTP on loopback with a token, following the current MCP specification: tool schemas with annotations (read-only, destructive, open-world), resources for snapshots, screenshots, console and network logs, prompts for common tasks, progress and cancellation, and structured errors a model can act on. Tool groups can be turned on and off (`--caps`), with a read-only mode and an allowlist and blocklist of origins. Configuration examples for Claude Code, Codex, Cursor and VS Code. Depends: AGT-05–AGT-10.
  *Status:* Done ([MCP server](agents.md#mcp-server)). `bitter-cli agent mcp` serves the tools over standard input and output and, with `--http PORT`, over Streamable HTTP on loopback with a token and `Host` and `Origin` checks. It speaks the handshake revisions (2024-11-05 to 2025-11-25) and the stateless revision 2026-07-28, with tool annotations, tool groups (`--caps`, `--read-only`), resources for the tabs, the snapshot, the Markdown, the console, the network list and a screenshot, prompts for reading, filling, debugging and auditing a page, progress messages and cancellation, structured errors and configuration examples. A session can be limited to a list of hosts (`--hosts`) or kept away from one (`--block-hosts`). It was run against the reference client of the MCP Inspector on both transports. Over HTTP a call with a progress token is answered as an event stream, four requests are served at once, and a client that closes its connection cancels its call, in the server and in the browser. Resources can be subscribed to over standard input and output. The host lists also take origins (`https://example.org:8443`). Not included: a stream the server opens without a request over HTTP, so no subscriptions there.
- [x] **AGT-12 — Command-line interface.** One command for every tool, for people, scripts and agents without MCP: `bitter-browser open`, `tabs`, `snapshot`, `markdown`, `click`, `fill`, `eval`, `screenshot`, `pdf`, `network`, `console`, `wait` and a one-shot `fetch URL --dump markdown|html|text|snapshot`. Output is text for people and `--json` for programs, with stable exit codes, `--profile`, `--headless`, `--timeout`, shell completions and a man page. It extends the launcher contract of CLI-01 without breaking it. Depends: AGT-03, AGT-04, CLI-01.
  *Status:* Done. `bitter-cli agent` has one command per tool plus `start`, `stop`, `status`, `fetch` and `mcp`, with text output, `--json`, and exit codes 0 to 3 ([Commands](agents.md#commands)). `agent` as the first word is the only change to the launcher contract. A session and its profile are chosen with `--session`, `--temporary` and `--profile`. `completions bash|zsh|fish` and `man` print the completion scripts and the manual page; both are written from the list of commands, kept in the repository under a test, and installed by every package. The page-stop tool is `stop-loading`, because `stop` closes the browser.
- [x] **AGT-13 — Sessions, profiles and state for agents.** Named agent sessions with isolated, ephemeral or kept profiles; save and load storage state (cookies and web storage) as a file with owner-only permissions; run several isolated contexts at once; attach to a running window after consent; close everything on exit, also after a crash of the client. Secrets never appear in tool output or logs. Depends: AGT-01, AGT-03, SEC-07.
  *Status:* Done. Named sessions (`--session NAME`), each with its own browser, profile and control socket, run side by side and are listed by `sessions`; the profiles of automation are kept apart from the person's, so both browsers run at the same time; `start --temporary` uses a profile that is removed at the end, also after a browser was killed (the next start clears it); `start --owner PID` ends the browser with the client, also after a crash, and the browser an MCP server starts ends with it by default (`--keep` leaves it); `state save` and `state load` keep cookies and local storage in a file for its owner only, whose content is never printed or logged ([Sessions and profiles](agents.md#sessions-and-profiles)). lists of cookies and request headers give the length of a secret value, not the value, and the MCP server never gives it; `attach` asks the person in the open browser window; only their answer **Allow** lets a program control that window, with `--attached`, until the program ends it or the window closes. The storage state also holds session storage. Not included: IndexedDB in the storage state.
- [x] **AGT-14 — Tests, coverage and documentation.** Unit tests for the protocol and every tool; browser tests on loopback fixtures for each tool group, in a window and headless; a conformance run of the MCP server with the reference client and the MCP inspector; CLI tests of output, exit codes and errors; hostile fixtures for prompt injection, oversized pages and forbidden addresses; a benchmark against the reference tools on the same fixtures (start time, memory, time per action, snapshot size). Coverage floors for the new crates in `scripts/coverage-floors.json`. A guide `docs/agents.md`, a tool reference generated from the schemas, and packaging of the new binaries in every format. Depends: AGT-03–AGT-13, TEST-04.
  *Status:* Done. Unit tests for the protocol, client, launcher, command line and MCP server (both transports) against a stand-in browser; browser tests on loopback pages for every call, in a window and with real input on a private display; a smoke scenario with the real headless browser, the command line and the MCP server over both transports, with a frame of another site, a second session and the record of calls, and one where a program asks to control a person's window and is refused and then allowed; a run of the MCP server against the reference client of the MCP Inspector on both transports, as a script and a job of continuous integration ([how](agents.md#checked-with-the-mcp-inspector)); hostile fixtures: a page with hidden orders and links to forbidden addresses, a page of over a million characters, a script value too large to return, and a page that prints the end of its own data frame; a [benchmark](agent-benchmark.md) against Playwright MCP and Chrome DevTools MCP on the same pages (`scripts/agent-benchmark.py`); coverage floors for `bitter-agent` and `bitter-ui`; the guide [Automation](agents.md), the [tool reference](agent-tools.md) written from the tool schemas and kept up to date by a test, shell completions and a manual page in every package.
- [x] **AGT-15 — Waiting for text inside frames.** `wait --text` (`browser_wait` with `text`) looks only at the main frame, while `snapshot` and the input commands reach frames of other sites. A form embedded from another site, such as a HubSpot form, never matches and the call ends with `timeout` although the text is on screen. Search frames as `snapshot` does, and say in the result which frame matched. Depends: AGT-05, AGT-06.
  *Status:* Done. A selector or a text is looked for in the page, its frames of the same site and, as `snapshot` does, its frames of other sites up to three levels deep; the result's `frame` names the frame that matched (`f1`, `f1.f1`) or is null for the page. Found on 2026-12-08 with `browser_wait {"text": "Repository URL"}` on a page whose form is a frame of `js-eu1.hsforms.net`: a 20 s timeout, then `snapshot` showed the text under `f1.*` references.
- [x] **AGT-16 — One session per MCP client.** Every `bitter-cli agent mcp` without `--session` drives the default session, so two agents at once (two editor windows, two harnesses) share tabs, the tab on screen and the network and console lists, and one can navigate the other's tab away. Give each server its own session unless one is named: a session per client, or `mcp --session auto`, ended with the server, with the shared default kept as an option. Document it for the MCP hub configurations. Depends: AGT-13.
  *Status:* Done with client contexts instead of a browser per client: a session of its own would start a second browser (a second cold start) with a profile that has none of the sign-ins. Each MCP server works in a context of its own in the one browser: it lists and uses only the tabs it opened and their pop-ups, its first `goto` opens a tab, and its tabs close when it ends; `mcp --shared` keeps the old behavior. Browser-wide settings (dialog, permission and network rules, emulation, cookies) stay shared and are documented as such. Found on 2026-12-08: two stdio servers opened example.org and example.com in the same browser and listed each other's tabs.
- [x] **AGT-17 — Faster first call.** The browser starts at the first tool call, which then took 11.7 to 12.9 s headless (open a page), against about 2 s for Playwright MCP to answer and open a page on the same machine. Measure where the time goes (Xvfb, profile unlock, WebKit processes, filter lists), cut what can wait until after the first page, and offer `mcp --prewarm` to start the browser with the server. Add the cold start to the benchmark. Depends: AGT-04, AGT-14.
  *Status:* Done. On 2026-12-09 the first call took 1.6 to 1.9 s with the owner's `Agent` profile and 0.6 s with a new one, not the 12 s of 2026-12-08, which could not be reproduced. The log now notes each startup step (`RUST_LOG=bitter_ui=debug`): about 0.65 s go to the toolkit before the browser's own code runs (most of it the desktop's icon themes) and 0.6 s to showing the first window. What was cut: the `Agent` profile no longer reopens the tabs of its last run, whose pages loaded before the first call; `mcp --prewarm` starts the browser with the server (first call 0.3 s instead of 1.8 s); and a server that is restarted at once no longer loses the browser that was closing: a browser whose owner ended stays while other clients are connected. The benchmark measures the prewarmed start. Measured on 2026-12-08 on v0.8.0 (Arch, x86-64).
- [x] **AGT-18 — Friendlier tool inputs.** `browser_fill_form` takes `fields` as a flat list of target, value, target, value; a client that sends `[{"target": "...", "value": "..."}]`, the shape Playwright MCP uses, gets `fields must be a list of texts`. Accept both shapes. `bitter-cli agent mcp --help` answers "`mcp` does not take --help"; every agent command should print its usage with `--help`. Depends: AGT-11, AGT-12.
  *Status:* Done. `fields` takes the flat list or objects with a `target` (or `ref` or `selector`) and a `value` that may be a text, a number or true or false, and the tool schema says so. Every agent command prints its usage and arguments with `--help`, `-h` or after `help`, without reaching the browser. Found on 2026-12-08 while setting the browser up as an MCP server for every agent harness on the owner's machine.
- [x] **AGT-19 — Sign-ins for the Agent profile.** An agent that has to act where the person is signed in (a package registry, a cloud console) gets a profile with no sign-ins, and with `--profile` only while the person's own browser is closed. Offer a way, with consent in the window, to copy the cookies of chosen sites from one of the person's profiles into the `Agent` profile, kept in its encrypted storage, and a way to sign in once in a visible `Agent` window that the headless sessions then reuse. Depends: AGT-01, AGT-13, SEC-07.
  *Status:* Done. `bitter-cli agent sign-ins HOSTS` asks in the person's open window (default answer: refuse) and, on their click, copies the cookies those sites get into the `Agent` profile (or a named session's) through a file for the user only, which the command loads and removes; values are never printed. A visible `Agent` window (`agent start`, sign in, `stop`) covers sites that keep a sign-in in local storage, which headless sessions then reuse. Building it found that no profile kept its cookies on disk (WebKitGTK needs a file for them), fixed in #110. Owner request of 2026-12-08: Bitter Browser should take the place of Chrome DevTools MCP for agents, which drives the person's signed-in Chrome.

## P0 — Verification and observability

- [x] **TEST-03 — Security integration.** Automate hostile local origins, redirects, certificate failures, permission requests and crafted saved content; record actual browser/engine versions, results and limits. Depends: SEC-01–06.
  *Status:* Done. Browser tests automate a hostile local page (navigation to `bitter:` actions, `file:`, external schemes), hostile stored titles on internal pages, a permission request with denial, and crafted import files; the smoke test covers certificate failure, permission origin isolation and pop-ups. A browser test follows redirect chains from a loopback server to every refused kind of address (`file:`, `bitter:` actions, `mailto:`, `about:`, `vbscript:`, `javascript:`, `data:`); it found that a redirect was checked against its own target and that the tab kept a refused address, which trying again or restoring the session would then open, both fixed. Each smoke run records the WebKitGTK, GTK and libadwaita versions (`bitter-ui --debug-info`) in its output and in the CI job summary.
- [x] **TEST-04 — Coverage policy.** Measure per-crate and workspace line/branch coverage with documented exclusions; establish evidence-based ratcheting targets after a baseline and enforce no unjustified regressions. Coverage cannot substitute for TEST-02/03. Depends: TEST-01.
  *Status:* [Coverage policy](coverage.md): line coverage is measured per crate and for the workspace in CI (90.06% on 2026-11-29, up from 50.63% that day and a 40.24% baseline on 2026-11-19), floors per crate are enforced by `scripts/check-coverage.py`, and the exclusion list with reasons is in `scripts/coverage-floors.json`. Branch coverage needs a nightly toolchain and is documented as not measured.
- [x] **TEST-05 — Continuous integration.** Run formatting, lint, unit/integration, coverage, workflow validation, CodeQL and dependency checks on protected PRs; test artifacts and caching safely for untrusted forks. Document required check ownership and failure response. Depends: TEST-01–04.
  *Status:* Formatting, Clippy, `cargo audit`, coverage, the display and smoke tests, CodeQL, dependency review and vendored source checks run on every PR and gate auto-merge (#5, #9, #11).
- [x] **TEST-06 — Performance and soak.** Define hardware and repeatable startup, navigation, memory, tab-count and long-running benchmarks; investigate regressions and publish reproducible measurements. Depends: PRD-04.
  *Status:* [Performance and soak](performance.md) defines the measurements, the machine they ran on and the results. The smoke harness measures startup and memory with 0, 50 and 100 saved tabs (#8). `scripts/soak.py` drives a headless browser through cycles of opening, navigating and closing tabs for a set time and fails on memory growth, processes left behind or failed commands. Its first run found that closed tabs kept their web processes in automation (441 processes and 17 GiB after two minutes); fixed with a regression test. A 10-minute run then grew 0.24 MiB per cycle with 36 to 38 processes.
- [x] **TEST-01 — Regression tests for fixed bugs.** List every merged pull request and changelog entry that fixed a bug and the test that would fail without the fix (TEST-01.1); add a test for each fix that has none, or a line saying why it cannot be tested, and make the pull request template ask for the test of a fix (TEST-01.2). Depends: none.
  *Status:* Done; closed on 2026-12-16. [docs/regression-audit.md](regression-audit.md) lists the 39 *Fixed* and *Security* entries of the changelog from 0.1.1 to 0.9.1 with the pull request and commit of each fix and its check, and the 27 pull requests that fixed the build, the release or a test ([#156](https://github.com/bernardopg/bitter-browser/pull/156)). The audit found 8 fixes with no check and 6 with a partial one. TEST-01.2 added a check for 12 of them, and each new check failed with its fix undone (2026-12-16): rows 7, 10, 13, 33, 35 and 38, and rows 11, 12, 22, 24 and 29 and #95, where rows 11 and 12 now hold back the second filter list or the frame's answer instead of relying on timing. Rows 9 (New Tab grid centering) and 37 (light scheme colors) stay without a test: they are layout and colors, which only a reviewed screenshot shows, and the audit says so. `.github/PULL_REQUEST_TEMPLATE.md` asks for the test that fails without a fix. The tests run in *CI* and *Tests on Wayland*.
- [x] **TEST-02 — GUI automation on Wayland.** A Wayland mode for the headless session (TEST-02.1), and the browser tests and the smoke test in that mode in CI, with the tests that depend on X11 named and skipped with the reason (TEST-02.2). Depends: none.
  *Status:* Done; closed on 2026-12-16. `scripts/headless-session.sh --wayland` starts Weston's headless backend with the kiosk shell, its socket in the private runtime directory, unsets `DISPLAY` and sets `GDK_BACKEND=wayland`; `scripts/wayland-check.sh` loads a loopback page there and checks that the browser process is on Wayland ([#153](https://github.com/bernardopg/bitter-browser/pull/153), 2026-12-15). The *CI* job *Tests on Wayland* runs `cargo test --workspace` in that mode on Ubuntu 26.04 and is a required check of `main`; locally (Arch, Weston 15.0.1, WebKitGTK 2.54.5) the workspace passed there with 534 tests. Weston's headless backend has no seat, so three parts return early through `test_support::skipped_on_wayland` and print why: `on_its_own_display_input_is_real` and `layout_shifts_long_tasks_and_slow_interactions_are_measured` (real input goes through X Test), and the touch emulation half of `script_input_counts_as_a_gesture_hovers_in_css_and_taps_on_a_touch_screen` (without a pointer the page already reports a coarse one). *Finding:* the smoke test does not run on Wayland. `scripts/daily-smoke.py` finds the window with `xdotool search`, focuses it, and types, clicks and presses keys through `xdotool` and the X Test extension. Wayland has no protocol for a client to find another client's window or to inject input into it; Weston's headless backend offers neither a virtual keyboard nor a virtual pointer, so `wtype` has nothing to talk to, and `ydotool` needs `/dev/uinput`, which a runner and a test session must not open. Moving the smoke scenarios to Wayland means driving them through the automation socket instead of the X11 window, as `scripts/wayland-check.sh` does for one page. *Follow-up (2026-12-16):* the smoke test now also runs on Wayland, in the same CI job (step *Smoke test on Wayland*). It opens addresses through the window action `open_uri` and runs commands (Reload, Pin, Split View, Focus Other Split Pane, Close Other Tabs) through the window's actions on the session bus (`org.gtk.Actions`), and `agent_automation` drives a window on Weston instead of a headless display, where input is made by script. The engine versions, `untrusted_certificate`, `trusted_authority`, `page_boundaries`, `sandbox_refusal`, `split_view`, the pin of `sidebar_organization` and `agent_automation` run; 9 steps print `skipped on Wayland:` with their reason: `run_flow`, `window_geometry`, `dialogs_and_persistence`, `web_platform`, `network_blocking`, `private_browsing`, `attached_window`, the folder of `sidebar_organization` and the click of `split_view`. Locally (Arch, Weston 15.0.1 from the extracted package, WebKitGTK 2.54.5) the run passed on Wayland and on X11. The same change gives the step *Test the workspace on Wayland* `shell: bash`: without `pipefail` the step took the exit status of `tee`, so a failed test did not fail the job.

## P0 — Distribution and operations

- [x] **OPS-02 — Release pipeline and provenance.** Automate version consistency, clean build, SBOM, checksums and provenance/attestation; publish artifacts only from a protected reviewed tag with minimal permissions. Verify downloads and rollback procedure. Depends: OPS-01, TEST-05.
  *Status:* Signed protected tags, version checks, SBOM, checksums, provenance attestations and post-publish verification (#11, #12).

- [x] **DIST-09 — Trust store on minimal Debian systems.** The package must
  require `ca-certificates`, and the installed bundle must be nonempty
  even with `--no-install-recommends`. On 2026-12-28, Debian 13 amd64
  installed the package and trust store together. The uninstall check
  preserved a disposable profile. See [the regression](../BUGS.md).
- [x] **DIST-10 — Cargo offline during native builds.** Fetch the locked
  dependency set before compiling. From compilation through installation
  and validation, keep Cargo offline. On 2026-12-28 Debian 13 built the
  portable archive and Debian package. Fedora 44 built the binary and
  source RPMs. The RPM log recorded the fetch in preparation and the
  offline setting in build, installation and checks. Empty caches still
  need network access during preparation. See [distribution](distribution.md).
