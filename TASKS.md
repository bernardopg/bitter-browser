# Tasks

Every open task, with its scope, subtasks, acceptance and status. This is
the only place where a task's status is true: the other planning documents
point here. Closed tasks are in
[docs/completed-tasks.md](docs/completed-tasks.md); the order of work is in
[SPRINTS.md](SPRINTS.md), the outcomes in [MILESTONES.md](MILESTONES.md)
and the reasons in [ROADMAP.md](ROADMAP.md). How to take and close a task:
[docs/task-playbook.md](docs/task-playbook.md).

## How to read a task

```
### ID — Title
Priority · Milestone · Depends · Who
Status: one of the five words below, then what exists and what is missing.
- [ ] ID.n — Subtask. Done when: the check that closes it.
```

- **IDs are stable.** Issues, branches, pull requests and commit messages
  name them. An ID is never reused; a dropped task is recorded in the
  decision log of the roadmap.
- **Status words:** *Not started*, *In progress* (with the branch or pull
  request), *Blocked* (with what blocks it), *Waiting for the owner*, *Done*.
- **Who:** *Agent* (an agent can finish it), *Owner* (needs a person,
  hardware or a reviewer), *Both* (agents prepare, the owner finishes).
- **A box is ticked only with evidence**: a merged pull request, a CI run
  or a dated record, named on the same line. A task whose boxes are all
  ticked moves to `docs/completed-tasks.md` in the same pull request.
- **One subtask is one pull request** unless the task says otherwise.

## Index

| Task | Title | Priority | Milestone | Who | Status |
| --- | --- | --- | --- | --- | --- |
| [SEC-01](#sec-01--engine-and-sandbox-review) | Engine and sandbox review | P0 | M2 | Agent | In progress |
| [DIST-06](#dist-06--package-repositories-and-updates) | Package repositories and updates | P0 | M2, M3 | Agent | In progress |
| [TEST-07](#test-07--harness-for-the-installed-flatpak) | Harness for the installed Flatpak | P0 | M3 | Agent | In progress |
| [SEC-07](#sec-07--private-tabs-and-data-clearing) | Private tabs and data clearing | P0 | M3 | Agent | In progress |
| [UI-03](#ui-03--downloads-and-uploads) | Downloads and uploads | P0 | M3 | Agent | In progress |
| [NET-01](#net-01--network-ownership) | Network ownership | P1 | M3 | Agent | In progress |
| [OPS-01](#ops-01--reproducible-packaging) | Reproducible packaging | P0 | M3 | Agent | In progress |
| [DIST-07](#dist-07--arch-linux-on-aarch64) | Arch Linux on aarch64 | P0 | M3 | Agent | In progress |
| [UI-06](#ui-06--accessibility-and-localization) | Accessibility and localization | P0 | M4 | Both | In progress |
| [UI-01](#ui-01--navigation-correctness) | Navigation correctness | P0 | M4 | Agent | In progress |
| [UI-02](#ui-02--tabs-and-workspaces) | Tabs and workspaces | P0 | M4 | Agent | In progress |
| [SEC-08](#sec-08--secrets-telemetry-and-logging) | Secrets, telemetry and logging | P0 | M5 | Agent | In progress |
| [SEC-09](#sec-09--security-verification-and-response) | Security verification and response | P0 | M5 | Both | In progress |
| [OPS-03](#ops-03--updates-and-vulnerability-monitoring) | Updates and vulnerability monitoring | P0 | M5 | Both | In progress |
| [OPS-04](#ops-04--diagnostics-and-incident-response) | Diagnostics and incident response | P0 | M5 | Both | In progress |
| [OPS-05](#ops-05--community-and-support) | Community and support | P0 | M5 | Both | In progress |
| [UI-07](#ui-07--web-compatibility) | Web compatibility | P0 | M5 | Both | In progress |
| [EXT-01](#ext-01--extensions-and-credentials-decision) | Extensions and credentials decision | P1 | M5 | Owner | Waiting for the owner |
| [PRD-04](#prd-04--quality-gates) | Quality gates | P0 | M5 | Both | In progress |
| [DEV-08](#dev-08--panel-experience) | Panel experience | P1 | M6, M7 | Both | In progress |
| [DEV-04](#dev-04--console-panel) | Console panel | P1 | M6 | Agent | Awaiting the owner's screenshot review |
| [DEV-05](#dev-05--network-panel) | Network panel | P1 | M6 | Agent | In progress |
| [DEV-09](#dev-09--verification-of-the-developer-tools) | Verification of the developer tools | P1 | M7 | Agent | In progress |
| [DEV-10](#dev-10--documentation-of-the-developer-tools) | Documentation of the developer tools | P1 | M7 | Agent | In progress |
| [DEV-11](#dev-11--elements-and-layout) | Elements and layout | P0 | M8 | Agent | In progress |
| [DEV-12](#dev-12--css-editor) | CSS editor | P0 | M8 | Agent | Not started |
| [DEV-13](#dev-13--device-mode) | Device mode | P0 | M8 | Agent | Not started |
| [DEV-14](#dev-14--request-editor) | Request editor | P0 | M8 | Agent | Not started |
| [DEV-15](#dev-15--changes-and-overrides) | Changes and overrides | P1 | M8 | Agent | Not started |
| [DEV-16](#dev-16--advanced-storage) | Advanced storage | P1 | M8 | Agent | Not started |
| [DEV-17](#dev-17--performance-recording) | Performance recording | P1 | M8 | Agent | Not started |
| [DEV-18](#dev-18--trace-viewer) | Trace viewer | P1 | M8 | Agent | Not started |
| [DEV-19](#dev-19--test-recorder) | Test recorder | P2 | M8 | Agent | Not started |
| [DEV-20](#dev-20--mcp-diagnostics) | MCP diagnostics | P2 | M8 | Agent | Not started |
| [PRD-02](#prd-02--threat-model-review) | Threat model review | P0 | Owner track | Owner | Waiting for the owner |
| [SEC-02](#sec-02--navigation-policy-review) | Navigation policy review | P0 | Owner track | Owner | Waiting for the owner |
| [SEC-05](#sec-05--permissions-and-device-access) | Permissions and device access | P0 | Owner track | Both | Waiting for the owner |
| [DIST-04](#dist-04--desktop-integration-and-default-browser) | Desktop integration and default browser | P0 | Owner track | Both | Waiting for the owner |
| [DIST-05](#dist-05--flathub) | Flathub | P0 | Owner track | Owner | Waiting for the owner |

---

## M2 — Security boundaries

### SEC-01 — Engine and sandbox review

P0 · M2 · Depends: none · Agent

**Why.** WebKit confines its web and network processes with bubblewrap,
seccomp and a D-Bus proxy on native installs, and inside the Flatpak the
application sandbox is a second layer. Nobody has checked which of these
are active in each package the project ships. The threat model names this
task as the place where that is verified.

**Status:** In progress (SEC-01.1, .2, .3 and .6 merged in pull request
#151; SEC-01.5 done on branch `sec/sec-01-5-displays`; SEC-01.4 done on
branch `sec/sec-01-4-flatpak`; .7 open).
[docs/sandbox.md](docs/sandbox.md) holds what is known. On 2026-12-12
every web process of version 0.9.0 had all ten layers (bubblewrap; user,
mount, PID and network namespaces; a seccomp filter; no new privileges; no
home directory, no profile and no direct session bus) in a build of the
repository and in the `.deb`, `.rpm`, pacman and portable packages on
x86-64 under X11, and on 2026-12-15 in CI for every native package on
x86-64 and aarch64 (SEC-01.3). On 2026-12-15 the development build had
all ten under X11, Wayland and Broadway (SEC-01.5). On 2026-12-16 the
Flatpak bundle on x86-64 had every layer of the application sandbox and
of the sandbox Flatpak makes for each web process, and in CI on x86-64
and aarch64 (SEC-01.4). The
[support contract](docs/support.md#matrix) lists the Flatpak as built and
tested, not supported, until SEC-01.7 (DOC-01.1, 2026-12-16).
Found on the way, each in the document's [Findings](docs/sandbox.md#findings):

- A variable in the environment turned WebKit's sandbox off: fixed
  (SEC-01.6).
- Where bubblewrap cannot make namespaces, the browser ended with status
  -5 and no message: fixed (SEC-01.6).
- A web process got the whole cache directory of the account, read and
  write: fixed, it gets a registry directory of the browser's own. A
  report upstream is left for SEC-01.7.
- WebKitGTK's network process is not confined at all, and a web process
  has the sound, camera and graphics devices: stated in the document and
  the threat model; not the browser's to change.
- Inside the Flatpak, `--talk-name=org.freedesktop.secrets` reaches every
  item of an unlocked keyring, and a locale the runtime lacks stops every
  web process from starting: both in `BACKLOG.md` (SEC-01.4).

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
  first row of [Results](docs/sandbox.md#results) (WebKitGTK 2.54.4,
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
  attempt, and [What a page can reach](docs/sandbox.md#what-a-page-can-reach)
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
  namespaces (see [docs/sandbox.md](docs/sandbox.md#running-the-checks)).
  *Pitfall found:* the first form ran the install as root with
  `systempaths=unconfined` and the packages' scripts changed kernel
  settings of the host; see the warning in
  [docs/sandbox.md](docs/sandbox.md#running-the-checks).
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
  [Inside the Flatpak](docs/sandbox.md#inside-the-flatpak); reports
  `sandbox-probe-flatpak-<arch>`. None was removed: a feature needs each
  one. The first CI run, on `ubuntu-24.04-arm` with host Flatpak 1.14.6,
  found web processes without a sandbox of their own: before Flatpak
  1.16.0 the portal looks for the application with its own environment
  and WebKitGTK then starts web processes unconfined, with only a warning
  in the log. The probe fails on that, and it is in
  [Findings](docs/sandbox.md#findings) and `BACKLOG.md`, with the owner's
  decision on what the browser should do open there.
- [x] **SEC-01.5 — Displays.** Repeat the probe under X11 (Xvfb), a
  Wayland compositor and Broadway (headless without Xvfb). *Done when*
  each has a row, or a reason why it cannot be run in CI and a line in the
  release record checklist instead.
  *Evidence (2026-12-15):* the three rows of 2026-12-15 in
  [Results](docs/sandbox.md#results): the development build with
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
- [ ] **SEC-01.7 — Document and decide.** `docs/sandbox.md`: the table of
  channel, architecture and display with the result, date and versions;
  the layers and what each protects; the Flatpak permissions with
  reasons. Each configuration is *supported*, *fixed* or *refused*, and
  `docs/support.md` and `docs/threat-model.md` say the same. *Done when*
  the document is published and the threat model no longer says "review
  during SEC-01".

### DIST-06 — Package repositories and updates

P0 · M2 (update check), M3 (the rest) · Depends: none · Agent

**Status:** In progress. Signed [APT and RPM
repositories](docs/distribution.md#apt-and-rpm-repositories) are live at
`browser.bebitterbebetter.com.br/packages/`, signed with the *Bitter
Browser Repositories* key; the *Repositories* workflow publishes each
release and installs from them on Debian, Ubuntu and Fedora (#142). The
`.deb` and `.rpm` add the repositories from 0.9.0 on.

- [ ] **DIST-06.1 — First real update.** 0.9.0 is the first release whose
  packages add the repository, so the next release is the first that can
  prove an update. *Done when* the release workflow of that release shows
  `apt` and `dnf` taking a machine from 0.9.0 to it, and the run is
  linked here.
  *State (2026-12-16):* 0.9.1's *Release* workflow only reinstalled the
  package through its repository, so the box stays open. By hand, with
  `packaging/linux/verify-published.sh apt-update|dnf-update 0.9.1 0.9.0`
  in containers on x86-64, `apt-get upgrade` took Debian 13 and Ubuntu
  26.04 from 0.9.0-1 to 0.9.1-1 through the signed repository, and
  `dnf upgrade` took Fedora 44 from 0.9.0-1 to 0.9.1-1. The *verify* job
  now runs those three checks against the previous tag, so the next
  release's run closes this box.
- [ ] **DIST-06.2 — openSUSE.** The RPM carries no repository file for
  openSUSE, and openSUSE is installed from the portable archive in CI.
  Decide between a `zypper` repository built from the same RPM and
  staying with the archive and the installer; implement it or write the
  reason in `docs/distribution.md`. *Done when* an openSUSE install in CI
  updates from a repository, or the document says why it does not.
- [ ] **DIST-06.3 — Flatpak repository.** A signed OSTree repository on
  the website with a `.flatpakref`, so the Flatpak updates before the app
  is on Flathub. *Done when* `flatpak update` takes an installed bundle to
  the next release in CI.

---

## M3 — Installed packages

### TEST-07 — Harness for the installed Flatpak

P0 · M3 · Depends: SEC-01.4 · Agent

**Why.** SEC-07, UI-03, NET-01 and the automation follow-up all miss the
same thing: a check on the Flatpak. Today the *Packages* workflow builds
the bundle offline, installs it and starts it; nothing drives it.

**Status:** In progress. For TEST-07.3, pull request #151 adds
`scripts/flatpak-mcp-launcher.sh` and records a local run of the installed
Flatpak's MCP server over stdio
([docs/assets/benchmark/2026-12-15/debug-retest.json](docs/assets/benchmark/2026-12-15/debug-retest.json));
it does not run in CI yet, so the box stays open.

- [ ] **TEST-07.1 — Drive the Flatpak.** Find how the smoke scenarios can
  drive the browser inside the Flatpak: the automation socket reached from
  inside the sandbox (`flatpak run --command=`), or from outside through a
  shared directory. This also answers the open automation limit "reaching
  a browser inside Flatpak from a program outside it". *Done when* one
  scenario of `scripts/daily-smoke.py` passes against the installed bundle
  in CI on both architectures.
- [ ] **TEST-07.2 — Portals in the test session.** The file chooser goes
  through `xdg-desktop-portal`; give the headless session a portal backend
  that a test can answer, without touching the desktop's own portals (see
  the rules of `scripts/headless-session.sh`). *Done when* a test picks a
  file through the portal and the desktop is intact after the run.
- [ ] **TEST-07.3 — Headless Flatpak.** Run the published bundle with
  `--automation --headless` and the MCP server against it. *Done when* the
  run is in CI and the line under [Limits](docs/agents.md#limits) is
  removed or rewritten.

### SEC-07 — Private tabs and data clearing

P0 · M3 · Depends: TEST-07.1 · Agent

**Status:** In progress. Clearing history, cookies and site data, cache
and downloads by time range, with a smoke test for history and cookies
(#15). WebKitGTK cannot select cookies by age, so ranged clears remove the
cookies of sites visited in the range. Private tabs use a separate
ephemeral engine session discarded with the last private tab, and keep no
history, session entry, zoom level, permission answer or saved download
record; browser tests and the smoke test cover isolation, restart and the
cookie jars. Private windows are not part of the product (roadmap,
2026-12-12).

- [ ] **SEC-07.1 — On the Flatpak.** Run the private tab and the clearing
  scenarios on the installed Flatpak, and list every path under
  `~/.var/app/` the browser writes, before and after a private tab and
  after clearing everything. *Done when* the scenarios pass in CI and
  [docs/profile.md](docs/profile.md) names the Flatpak paths.
- [ ] **SEC-07.2 — What clearing leaves.** After *Clear everything*, list
  what is still on disk in a native profile (engine caches, service worker
  storage, HSTS, favicon database, media keys) and clear or document each.
  *Done when* a browser test checks the list.

### UI-03 — Downloads and uploads

P0 · M3 · Depends: TEST-07.2 · Agent

**Status:** In progress. Destination choice, unique names, overwrite
protection, progress, cancel, failure reporting, a persistent list and
uploads (#10, #14).

- [ ] **UI-03.1 — Portal paths.** On the Flatpak: a download to a
  directory chosen through the portal, an upload of a file chosen through
  it, a download to the default directory, and a file name with path
  separators and control characters. *Done when* each passes in CI and the
  threat model row for downloads no longer says "verify".

### NET-01 — Network ownership

P1 · M3 · Depends: TEST-07.1 · Agent

**Status:** In progress. WebKit owns networking. Preferences choose the
system proxy settings, no proxy, or a manual `http`, `https` or `socks`
proxy with exceptions, validated before use and without stored
credentials; private tabs follow it. A browser test routes ordinary and
private tabs through a loopback proxy and checks the exception list and
"No proxy".

- [ ] **NET-01.1 — Proxy on the Flatpak.** The manual proxy and "No proxy"
  on the installed Flatpak. *Done when* the scenario passes in CI.
- [ ] **NET-01.2 — System proxy.** Where the system setting comes from on
  each desktop (GSettings, the portal, the environment) and which of them
  the browser follows, native and Flatpak. *Done when* a test covers the
  sources a test can set and `docs/daily-browsing.md` names the rest.

### OPS-01 — Reproducible packaging

P0 · M3 · Depends: none · Agent

**Status:** In progress. Offline Flatpak and Arch builds in CI, installed
and used from release assets (#11, #12). The release workflow installs
every native package on its distributions.

- [ ] **OPS-01.1 — Upgrade.** In clean environments, install the previous
  release, use it (a profile with history, bookmarks and a session), then
  upgrade to the candidate: Flatpak, pacman, `.deb`, `.rpm`. *Done when*
  the profile opens with its data after each upgrade, in CI.
- [ ] **OPS-01.2 — Uninstall.** Remove each package and list what stays:
  files of the package, the repository file and key, the profile. *Done
  when* nothing of the package stays, and `docs/distribution.md` says what
  stays on purpose and how to remove it.
- [ ] **OPS-01.3 — Provenance.** Record the Flatpak runtime and SDK
  commits a release was built with, and check the build needs no network
  after the sources are fetched. *Done when* the release record template
  has the lines and a CI job builds with the network off.

### DIST-07 — Arch Linux on aarch64

P0 · M3 · Depends: none · Agent

**Status:** In progress. [Native ARM
jobs](docs/distribution.md#aarch64-packaging) build Debian, RPM, portable
and Flatpak packages on hosted ARM runners and install them on Debian,
Ubuntu, Fedora and openSUSE on every pull request; v0.8.0 is the first
release with them. An AppImage is not part of this task (roadmap,
2026-12-12; reasons in [docs/distribution.md](docs/distribution.md)).

- [ ] **DIST-07.1 — Arch Linux ARM.** Arch Linux ARM is a separate
  distribution with its own repositories. Find whether its WebKitGTK 6.0
  and toolchain build the package on a hosted ARM runner; then either add
  `aarch64` to the AUR recipes and the pacman repository, or record why
  not. *Done when* an aarch64 package installs in CI, or the reason is in
  `docs/distribution.md` and the task closes as *not shipped*.

---

## M4 — Display and people

### UI-06 — Accessibility and localization

P0 · M4 · Depends: none · Both

**Status:** In progress. The sidebar exposes named tab rows and close
buttons and a busy state during loading. Every command has a main menu or
palette entry, the tab menu opens from the keyboard (Menu or Shift+F10),
keyboard focus is visible on tab rows, and a Keyboard Shortcuts dialog
lists every shortcut from the table that registers them. No string is
externalized: the code has no call to `gettext`. For UI-06.4, secondary
text uses the `.secondary-text` class instead of libadwaita's
`.dim-label` and measures at least 5.04:1 in the light and the dark style
(#179); tests in `crates/bitter-ui/src/contrast.rs`
fail below 4.5:1. The screenshots at 200% and with high contrast are
still to do.

- [ ] **UI-06.1 — Localization design.** Choose the mechanism (gettext
  with the application's domain, as GTK and libadwaita use) for Rust
  code, the internal pages (`bitter://`), the desktop file and the
  metainfo, and how every package installs the catalogs. Short record in
  `docs/adr/`. *Done when* one string of each kind is translated end to
  end in a package built in CI.
- [ ] **UI-06.2 — Externalize strings.** Every user-visible string goes
  through the catalog: one crate or one area of the window per pull
  request. A test fails on a new literal in a widget label, tooltip or
  dialog. *Done when* the template (`.pot`) is generated in CI and the
  test passes.
- [ ] **UI-06.3 — Brazilian Portuguese.** A complete `pt_BR` catalog,
  reviewed by the owner, and a browser test that starts the browser in
  that locale. *Done when* the catalog is complete and shipped in every
  package.
- [ ] **UI-06.4 — High contrast and scale.** Screenshots of the main
  window, Preferences, the dialogs and the internal pages at 100% and
  200%, light and dark, with and without high contrast; fix what breaks.
  *Done when* the screenshots are reviewed in the pull request and the
  capture script can repeat them.
- [ ] **UI-06.5 — Accessibility tree check.** A test that walks the
  accessibility tree of the main window, Preferences and each dialog and
  fails on a control without a name or a role. *Done when* it runs in the
  suite and the gaps it finds are fixed.
- [ ] **UI-06.6 — Orca review (owner).** The main flows with the screen
  reader on Wayland and X11, from a checklist an agent writes. *Done
  when* the result is recorded here with the date and environment.

### UI-01 — Navigation correctness

P0 · M4 · Depends: none · Agent

**Status:** In progress. Address and search interpretation, back, forward,
reload, stop, redirects, error pages and focus are implemented and covered
by unit and smoke tests (#8, #10). [Daily browsing](docs/daily-browsing.md)
specifies focus and cancellation. The status never said what is missing.

- [ ] **UI-01.1 — Closing audit.** Go through the task's list (address and
  search interpretation, back, forward, reload, redirects, title and
  address updates, loading errors, HTTP error pages, focus, cancellation)
  and name the test for each, on loopback pages. Add the tests that are
  missing; HTTP error pages (4xx and 5xx with and without a body) and a
  navigation cancelled by another are the likely gaps. *Done when* a table
  of behavior and test is in the pull request and the suite passes.

### UI-02 — Tabs and workspaces

P0 · M4 · Depends: none · Agent

**Status:** In progress. Workspaces, reorder, background tabs,
close-last-tab, reopen, pop-ups as related tabs, duplicate, mute, move,
bulk close, folders, pins, unloading, split view, layout densities and Zen
Mode are implemented with browser tests and smoke scenarios (see
[Daily browsing](docs/daily-browsing.md)). The browser has one window per
profile, which is now the product's contract (roadmap, 2026-12-12).

- [ ] **UI-02.1 — Contract and closing audit.** Write "one window per
  profile" into `docs/support.md`, and what a second launch and a link
  from another program do. Then the same audit as UI-01.1 for the task's
  list: close-last-tab, reorder, background tabs, pop-ups, workspace
  switch and keyboard behavior. *Done when* the table of behavior and
  test is in the pull request.

---

## M5 — Operations and candidate

### SEC-08 — Secrets, telemetry and logging

P0 · M5 · Depends: none · Agent

**Status:** In progress. No product telemetry exists.
`docs/security-logging.md` is a draft grounded in the code. Stored browser
data is encrypted per profile with SQLCipher; the key is in the Secret
Service, derived from a password or, by explicit choice, in a key file,
with the unavailable, locked and lost-key cases tested. Keys never reach
logs.

- [ ] **SEC-08.1 — Log audit.** Read every log call (`tracing`, standard
  error, the automation audit log) and classify what it can print. Remove
  or redact addresses, titles, cookie values, header values, file paths
  under the home directory and key material. *Done when* a test runs a
  browsing session at the most verbose level and finds none of the
  session's addresses, titles or secrets in the output.
- [ ] **SEC-08.2 — Policy.** Finish `docs/security-logging.md`: what is
  logged at each level, where, for how long, and that nothing leaves the
  machine. *Done when* the "(draft)" is gone and the website publishes it.

### SEC-09 — Security verification and response

P0 · M5 · Depends: SEC-01, SEC-04, SEC-08 · Both

**Status:** In progress. Private vulnerability reporting, `cargo audit`,
CodeQL and dependency review run in CI (#5).

- [ ] **SEC-09.1 — Procedure.** In `SECURITY.md` and
  `docs/ci-release.md`: supported versions, how a report is acknowledged
  and triaged, severity, response targets the owner accepts, a private fix
  branch, a coordinated release and the advisory. *Done when* the owner
  approves the targets.
- [ ] **SEC-09.2 — Drill.** Run the procedure once on a made-up finding,
  from a private report to a patch release on a fork or a draft release.
  *Done when* the record of the drill, with the time each step took, is
  in `release-checks/`.
- [ ] **SEC-09.3 — Threat-model regression.** One table that maps every
  row of the threat model to the tests that hold it, checked in CI so a
  renamed test breaks it. *Done when* no row is without a test or a named
  manual check.
- [ ] **SEC-09.4 — Independent review (owner).** A reviewer who did not
  write the code reviews the security-relevant parts. *Done when* the
  findings are tracked to closure.

### OPS-03 — Updates and vulnerability monitoring

P0 · M5 · Depends: SEC-09.1 · Both

**Status:** In progress. Dependabot covers Cargo and Actions; the Flatpak
runtime and WebKitGTK are updated by hand. No cadence or response target.

- [ ] **OPS-03.1 — Watch what Dependabot does not.** A scheduled workflow
  that compares the Flatpak runtime of the manifest and the WebKitGTK of
  each supported distribution with the newest security release, and opens
  an issue when one is behind. *Done when* it runs weekly and its first
  report is linked.
- [ ] **OPS-03.2 — Cadence.** Write how soon after an engine or runtime
  security release the project ships, and what happens when a distribution
  is late. *Done when* it is in `docs/support.md` with the owner's
  approval.

### OPS-04 — Diagnostics and incident response

P0 · M5 · Depends: SEC-08 · Both

**Status:** In progress. `docs/diagnostics-incident.md` is a draft
grounded in current behavior and `SECURITY.md`.

- [ ] **OPS-04.1 — Diagnostics bundle.** What a person attaches to a bug
  report: `bitter-ui --debug-info` plus a log at a chosen level, checked
  by SEC-08.1 to hold no browsing data. *Done when* the bug template asks
  for it and a test checks its content.
- [ ] **OPS-04.2 — Rollback.** Go back from a release to the previous one
  on each channel with a profile that the newer version migrated: what
  works, what needs the backup. *Done when* the steps are in the document
  and were run once, recorded in `release-checks/`.
- [ ] **OPS-04.3 — Ownership.** Who answers a report and how fast, as the
  owner decides. *Done when* the "(draft)" is gone.

### OPS-05 — Community and support

P0 · M5 · Depends: none · Both

**Status:** In progress. Install, usage, profile, automation, release and
security documents are kept current with each change and published on the
website under `/docs/`. No support or triage policy.

- [ ] **OPS-05.1 — Link and command check.** A CI job that checks every
  link of the Markdown files and the built website, and runs the install
  commands the documents show against the published release. *Done when*
  it is a required check for documentation changes.
- [ ] **OPS-05.2 — Support and triage policy.** Labels, what a report
  needs, what is answered and when, what is out of scope. *Done when* it
  is in `CONTRIBUTING.md` or `docs/support.md` with the owner's approval.

### UI-07 — Web compatibility

P0 · M5 · Depends: none · Both

**Status:** In progress. YouTube playback and Media Source codecs were
checked by hand (#15). The [compatibility
matrix](docs/web-compatibility.md) records local evidence and manual
scenarios. The smoke test exercises form submission and a 303 redirect.

- [ ] **UI-07.1 — Local fixtures.** Loopback fixtures for what has only
  manual coverage and can be made local: audio and video playback with
  seek and full screen from local files, a sign-in pop-up flow with
  `postMessage`, storage, service workers, clipboard, WebSocket. *Done
  when* each has a browser test and a row in the matrix.
- [ ] **UI-07.2 — Unsupported APIs.** A fixture page that probes common
  web APIs and a table of those WebKitGTK does not have. *Done when* the
  table is in the matrix with the engine version.
- [ ] **UI-07.3 — Real-site run (owner).** The manual column of the
  matrix, with test accounts, once per candidate. *Done when* every row
  has a dated result.

### EXT-01 — Extensions and credentials decision

P1 · M5 · Depends: none · Owner

**Status:** Waiting for the owner. Recommended: record "extensions, a
password manager, sync and accounts are not in version 1", as
`docs/support.md` and the threat model already assume, and close.

- [ ] **EXT-01.1 — Record the decision.** *Done when* the owner's answer
  is in the decision log of the roadmap.

### PRD-04 — Quality gates

P0 · M5 · Depends: M2 to M4 · Both

**Status:** In progress. The [production release
gates](docs/release-gates.md) define evidence and blocking criteria.
Missing: a candidate taken through them, and sign-off.

- [ ] **PRD-04.1 — Bring the gates up to date.** The gates name "Arch and
  Flatpak"; align them with the support matrix of DOC-01.1 and with the
  checks that became automatic since (sandbox probe, upgrade, Wayland).
  *Done when* each gate names its command or its manual checklist.
- [ ] **PRD-04.2 — Candidate run.** Take one release through every gate
  and write the result per gate in its release check record. *Done when*
  each gate is *passed* with evidence or *blocked* with the reason.
- [ ] **PRD-04.3 — Sign-off (owner).** *Done when* the owner signs each
  gate or names what blocks it.

---

## M6 and M7 — Bitter DevTools

Native panels drawn with GTK and libadwaita for the everyday tasks, in the
dock that DEV-02 built, on top of what the automation layer already
records. WebKit's Web Inspector stays for elements and styles, the
debugger, timelines and layers. Scope reduced on 2026-12-12: no Page panel
and no IndexedDB (both in the [backlog](BACKLOG.md)).

### DEV-08 — Panel experience

P1 · M6 (DEV-08.1), M7 (the rest) · Depends: DEV-03 · Both

**Status:** In progress. DEV-08.1 is done (branch
`dev/dev-08-1-panel-frame`, 2026-12-16): the panels live in the tab's
dock, on the inspector's side and at its size, as text tabs (Console,
Network, Storage, and the Elements and Performance pages of 0.9.1) with a
*Web Inspector* button that hands the dock to the inspector and a close
button; `inspector.json` keeps the last tab, and the dock's size per side
serves both. Empty lists, a filter that hides every row, storage that
cannot be read and pages of the browser show the brand book's empty
states. DEV-08.2 is done (branch `dev/dev-08-2-panel-commands`,
2026-12-16): *Show Console* (Ctrl+Shift+J), *Show Network*
(Ctrl+Shift+E) and *Show Storage* (Shift+F9) open the dock on their
panel and move the focus into it, from the palette, the shortcut editor
and their keys; *Open Bitter DevTools* stays, without a key, for the
panel shown last. The keys are proposed defaults that take no key of the
browser, GTK, WebKit or the Web Inspector; Network and Storage follow
Firefox. The owner may change them. Keyboard and screen reader checks
remain open. DEV-08.5 has a visual review on `dev/dev-08-5-panel-finish`
with `BITTER_PANEL_SHOTS` (2026-12-17). Whether Elements and
Performance stay as tabs is left to DEV-08.5 and the owner: the design
names three panels, and the Web Inspector covers both.

- [x] **DEV-08.1 — Frame.** The panel lives in the dock of DEV-02 as tabs
  (Console, Network, Storage) with a button that opens the Web Inspector
  in the same dock; it remembers the last tab and its size per profile
  (`inspector.json`). *Done when* a browser test opens it, switches tabs,
  restarts and finds the same tab and size. Done on 2026-12-16:
  `window::panels::tests::the_panels_dock_and_keep_their_tab_and_size_after_a_restart`.
- [x] **DEV-08.2 — Commands and shortcuts.** *Show Console*, *Show
  Network*, *Show Storage*, in the palette and the shortcut editor, with
  defaults that conflict with nothing (the owner picks; Ctrl+Shift+J is
  the usual one for the console). *Done when* a browser test drives each.
  Done on 2026-12-16:
  `window::panels::tests::each_panel_opens_from_the_palette_and_from_its_shortcut`
  (palette and real keys through X Test) and
  `commands::tests::default_shortcuts_collide_with_nothing`.
- [ ] **DEV-08.3 — Keyboard.** Every control reachable, lists move with
  arrows, Ctrl+F filters, Escape clears the filter. *Done when* a browser
  test covers each panel without the pointer.
- [ ] **DEV-08.4 — Screen reader.** Named rows and controls, new errors
  announced at a limited rate; covered by the check of UI-06.5, and by the
  owner's Orca review. *Done when* the check passes and the review is
  recorded.
- [ ] **DEV-08.5 — Look.** The three densities, light and dark, the
  browser's fonts and colors. *Done when* screenshots of each are reviewed.
  Review set prepared 2026-12-17: run `native_panels_follow_their_tab_and_stop_recording`
  with `BITTER_PANEL_SHOTS` pointing at an existing directory in the X11
  headless session (1440×1000). Compare Console, Network, Storage, Rules,
  Layout and Performance at each density. Check the active panel, column
  alignment, box colors and selected event. Owner review pending.

### DEV-04 — Console panel

P1 · M6 · Depends: DEV-03, DEV-08.1 · Agent

**Status:** Awaiting the owner's screenshot review. Every subtask is
done and tested; the task closes when the owner has reviewed the
screenshots in light and dark (*Done when*).
DEV-04.1, DEV-04.2 and DEV-04.5 (branch `dev/dev-04-console-list`,
2026-12-16): the Console is a virtualized
`GtkListView` (`window/console_panel.rs`, on the shared list of
`window/panel_list.rs`) with the level's icon and color, source, time
and repeat count per row, a level menu and a text filter, *Preserve log*,
*Clear*, *Copy Message* (Ctrl+C and the row's menu), *Copy All* and *Save
as Text*. The panel keeps its place in the recorder by message numbers
(`Buffer::since`), so *Clear* and the input line no longer change what an
automation client reads ([ADR 0002](docs/adr/0002-developer-tools.md#findings),
finding 1, fixed for the console). With 10,000 messages the recorder
keeps the newest 500 and the list says how many it dropped; on
2026-12-16, in a debug build on a busy machine (load average about 21),
the last message showed 0.3 to 3.5 s after the navigation began, the list
scrolled to its first row in 18 to 323 ms and to its last in 7 to 25 ms,
and a refresh that replaces all 500 rows took a median of 18 to 50 ms
(`ten_thousand_messages_keep_the_console_responsive` prints them).
DEV-04.3, DEV-04.4 and DEV-04.6 (branch `dev/dev-04-console-input`,
2026-12-16): the input line is a text view (Enter runs, Shift+Enter
starts a new line, Up and Down go through 100 commands). An expression
runs as a function body in the page's main world, after a script world
of its own compiled it without running it, so the page never sees an
error event for a command that is no expression; its value stays in the
page (`window/console_tree.js`), and opening its line asks the page for
its properties, a DOM node's getters included. Other commands, such as
`let x = 1`, run as scripts and their declarations last. Both work on a
page whose content security policy forbids `eval`. Uncaught errors and
rejections carry their stack (`automation/console.js`), shown when the
row opens; a click on a source opens the Web Inspector, and its tooltip
says it cannot be sent to the line. *Clear Browsing Data* empties the
open panels and their recorders, console and network (ADR 0002, finding
2, fixed).

- [x] **DEV-04.1 — List.** Messages with level, text, source (file and
  line), repeat count and time, in a virtualized list (`GtkListView`).
  Done on 2026-12-16:
  `window::console_panel::tests::the_console_lists_every_level_and_preserves_the_log`
  and `ten_thousand_messages_keep_the_console_responsive`.
- [x] **DEV-04.2 — Filters.** By level, by text, *Preserve log* across
  navigations, *Clear*. Done on 2026-12-16:
  `window::console_panel::tests::clear_filters_copy_and_save_leave_the_recorder_alone`
  (filters, *Clear* leaves the recorder alone) and
  `the_console_lists_every_level_and_preserves_the_log` (*Preserve log*).
- [x] **DEV-04.3 — Input.** A line that runs an expression in the page's
  main world, with history (Up and Down) and multi-line entry
  (Shift+Enter); results as text, objects as an expandable tree.
  Since DEV-04.2 its commands and results stay in the panel.
  Done on 2026-12-16:
  `window::console_panel::tests::the_input_line_runs_commands_and_shows_objects_as_a_tree`
  and `the_history_goes_back_and_returns_to_the_draft`.
- [x] **DEV-04.4 — Errors.** Errors with their stack; a click on a source
  opens the Web Inspector (it cannot be sent to a line: the tooltip says
  so). Done on 2026-12-16:
  `window::console_panel::tests::errors_show_their_stack_and_open_the_web_inspector`.
- [x] **DEV-04.5 — Copy and save.** Copy a message, copy all, save as
  text. Done on 2026-12-16:
  `window::console_panel::tests::clear_filters_copy_and_save_leave_the_recorder_alone`.
- [x] **DEV-04.6 — Tests.** Browser tests on a loopback page that logs
  every level, throws, logs before the panel opens and floods 10,000
  messages. Done on 2026-12-16: the browser tests of
  `window::console_panel` (every level, logged before the panel opened
  and *Preserve log*:
  `the_console_lists_every_level_and_preserves_the_log`; a throw and a
  rejection: `errors_show_their_stack_and_open_the_web_inspector`; the
  flood: `ten_thousand_messages_keep_the_console_responsive`) and
  `clearing_browsing_data_empties_the_open_panels`.

*Done when* the six pass their tests and screenshots in light and dark are
reviewed. Two pull requests: 04.1, 04.2 and 04.5, then 04.3 and 04.4, each
with its tests.

### DEV-05 — Network panel

P1 · M6 · Depends: DEV-03, DEV-08.1 · Agent

**Status:** In progress: the seven subtasks are done (pull request #185,
branch `dev/dev-05-network-list`, and branch `dev/dev-05-network-details`,
2026-12-16), and the task waits for one rule of ADR 0002 that DEV-04.6
brings: clearing browsing data must empty the recorders of open panels
(finding 2) before DEV-04 and DEV-05 close. `window/panels/network.rs`
reads the tab's recorder and lists the same entries as `page.network`
(`bitter-cli agent network`) for the same page: a `GtkColumnView` with
name, method, status, type, initiator, size, time and waterfall columns;
filters by type, status class and text; *Preserve log*, and *Clear* that
hides entries in the panel only; the summary line. *Details*
(`network/details.rs`) has four pages: *Headers* (with the redirects the
recorder now keeps for each request; secret headers masked), *Payload*
(query string, and the form fields or body the page reported),
*Response* (text up to the 2 MiB of DEV-03.2, syntax colors on the first
512 KiB from a lexer of its own in `network/highlight.rs`, in the accent
and success colors of the style, measured at 6.1 and 5.3:1 in light and
10.0 and 11.2:1 in dark; JSON formatted; an image as a picture; a message
for a binary or larger body) and *Timing* (the phases of the page's own
timing entries). The row menu copies a request as `curl`
(`network/export.rs`, quoted for a POSIX shell, without cookies and
authorization unless the person chooses the item that says it includes
them), copies its address, and blocks or unblocks it; *Export* saves or
copies HAR through `bitter_agent::har`, which now also writes the request
body and the redirect. *Offline*, the throttling profiles and the blocked
addresses call automation's own functions (`Browser::set_offline`,
`set_throttling`, `set_blocked`), so they hold for the whole window as
automation's do (decision log, 2026-12-16); the panel shows limits a
program set. Engine limits found: a request a filter blocks before it
starts, and a service worker's own requests, are never reported
(`BACKLOG.md`). `scripts/devtools-bench.py` still times the old text
rendering of the network; DEV-09.1 measures the list.

- [x] **DEV-05.1 — List.** Name, method, status, type, initiator, size,
  time and a waterfall column, virtualized; failed and blocked requests
  marked. Done on 2026-12-16:
  `window::panels::network::tests::the_network_panel_lists_types_and_statuses_and_filters_them`
  and
  `window::panels::network::tests::the_panel_lists_what_automation_reads_and_clears_only_itself`
  (blocked).
- [x] **DEV-05.2 — Filters.** By type (document, script, style, image,
  font, fetch and XHR, media, other), by status class and by text;
  *Preserve log*; *Clear*. Done on 2026-12-16: the first test above for
  the filters,
  `window::panels::network::tests::preserve_log_keeps_requests_and_a_closed_panel_stops_the_page_reports`
  and the second test above for *Preserve log* and *Clear*.
- [x] **DEV-05.3 — Details.** Request and response headers, query and
  form parameters, timing, and the response body: text with syntax colors
  for JSON, HTML, CSS and JavaScript, images shown, up to the limit of
  DEV-03.2. Done on 2026-12-16:
  `window::panels::network::tests::details_show_headers_parameters_bodies_and_timing`,
  `window::panels::network::tests::syntax_colors_are_readable_in_light_and_dark`
  and the unit tests of `window::panels::network::details` and
  `window::panels::network::highlight`.
- [x] **DEV-05.4 — Export.** HAR (the automation layer's `har.rs`) and
  copy as `curl`. Done on 2026-12-16:
  `details_show_headers_parameters_bodies_and_timing` (HAR, `curl` with
  and without secrets, the words of the menu),
  `window::panels::network::export::tests::a_curl_command_leaves_secrets_out_unless_asked`,
  `window::panels::network::export::tests::quotes_survive_a_shell` and
  `har::tests::requests_become_har_entries`.
- [x] **DEV-05.5 — Controls.** What automation already has: throttling
  profiles, offline, and blocking a request's address from its menu. For
  the window, shared with automation (decision log, 2026-12-16). Done on
  2026-12-16:
  `window::panels::network::tests::the_panel_sets_the_window_network_conditions`.
- [x] **DEV-05.6 — Summary.** Requests, transferred and total size, load
  time. Done on 2026-12-16:
  `window::panels::network::tests::statuses_rows_and_the_summary_read_the_recorder`
  and the summary checks of
  `the_network_panel_lists_types_and_statuses_and_filters_them`.
- [x] **DEV-05.7 — Tests.** Browser tests against loopback fixtures:
  redirects, 404, blocked, throttled, a large body, a binary body, and a
  service worker if the engine reports it. Done on 2026-12-16: redirects,
  404, a large body (958 kB of JSON, shown in 0.4 s), one over the limit
  and a binary body in `details_show_headers_parameters_bodies_and_timing`;
  blocked and throttled in `the_panel_sets_the_window_network_conditions`
  and `the_panel_lists_what_automation_reads_and_clears_only_itself`; the
  service worker in
  `window::panels::network::tests::a_service_worker_and_what_the_engine_reports`,
  which records what WebKitGTK 2.54.5 reports: the worker's script and the
  page's requests it answers, not the worker's own requests.

*Done when* the seven pass their tests and the panel lists the same
entries as `bitter-cli agent network` for the same page. Two pull
requests: 05.1, 05.2 and 05.6, then 05.3 to 05.5.

### DEV-09 — Verification of the developer tools

P1 · M7 · Depends: DEV-04 to DEV-08 · Agent

**Status:** In progress. Measured so far: round trips of the MCP
debugger's inspection tools over stdio
([docs/assets/benchmark/2026-12-15/devtools.json](docs/assets/benchmark/2026-12-15/devtools.json)).
The smoke scenario, the soak run and the closed-panel measurement are not
done.

- [ ] **DEV-09.1 — Smoke and soak.** A smoke scenario that opens every
  panel on the fixture page; a ten-minute soak run with the panel open
  (`scripts/soak.py`) without growth; the closed-panel measurement of
  DEV-03.1 repeated on the finished panels; coverage floors raised. *Done
  when* the measurements are in
  [docs/performance.md](docs/performance.md).

### DEV-10 — Documentation of the developer tools

P1 · M7 · Depends: DEV-09 · Agent

**Status:** In progress. The [illustrated guide](docs/developer-tools.md),
six panel screenshots and site navigation are prepared on
`docs/dev-10-1-developer-tools` (2026-12-17). Final verification and
publication are pending.

- [ ] **DEV-10.1 — Guide.** *Developer tools*: panels, shortcuts, limits,
  what stays in the Web Inspector; changelog entries, screenshots, the
  website's guide list. *Done when* the guide is published on the website.

---

## DevTools extensions

For each visible change, include a guide example and review real light and
dark captures in a wide and narrow dock. Test on local fixtures.

### DEV-11 — Elements and layout

P0 · M8 · Depends: DEV-08.1 · Agent

**Status:** In progress. `dev/dev-11-2-layout-overlay` adds a persistent overlay to the layout map of DEV-11.1. DOM editing follows separately.

- [x] **DEV-11.1 — Layout map.** Grid and Flexbox show measured item positions, dimensions, gaps and alignment. Verified 2026-12-17: `layout_map_tracks_grid_spans_and_reversed_flex_items` covers spans, gap hit testing, reversed items and switching to an ordinary element. [Guide and captures](docs/developer-tools.md#compare-document-order-with-layout).
- [x] **DEV-11.2 — Persistent overlay.** Named areas, numbered grid lines and flex axes follow scroll and resize, and clear on toggle, navigation and dock close without changing page layout. Verified 2026-12-17: `overlay_follows_layout_without_touching_the_document` and light/dark captures with bottom and right docks. [Examples and limits](docs/developer-tools.md#inspect-the-layout-on-the-page).
- [ ] **DEV-11.3 — DOM editing.** Done when creating, moving, editing and deleting nodes updates the tree, preserves a valid selection and supports undo on the fixture.

### DEV-12 — CSS editor

P0 · M8 · Depends: DEV-08.1 · Agent

**Status:** Not started.

- [ ] **DEV-12.1 — Cascade.** Show inheritance and specificity; toggle a declaration and restore its original priority. Check the computed winner after each edit.
- [ ] **DEV-12.2 — Color.** Preview, sample, cancel and apply a color, preserving alpha. Test cancellation and an unavailable sampler.
- [ ] **DEV-12.3 — States.** Verify hover, active and focus previews and reset; document engine limits and offer Inspector where necessary.

### DEV-13 — Device mode

P0 · M8 · Depends: DEV-08.1 · Agent

**Status:** Not started.

- [ ] **DEV-13.1 — Responsive viewport.** Presets, custom sizes and rotation must match measured viewport and media queries and restore the original tab on exit.
- [ ] **DEV-13.2 — Device options.** Reuse emulation for touch, scale and color scheme. Test isolation across tabs and distinguish reported scale from rendered pixels.

### DEV-14 — Request editor

P0 · M8 · Depends: DEV-05.3 · Agent

**Status:** Not started.

- [ ] **DEV-14.1 — Edit and resend.** Edit method, URL, headers and body. A loopback test verifies one explicit send, a separate result, no send on cancel and no copied credentials by default.

### DEV-15 — Changes and overrides

P1 · M8 · Depends: DEV-12.1 · Agent

**Status:** Not started.

- [ ] **DEV-15.1 — Changes.** Compare, copy and revert CSS edits, including shorthand and important declarations. Verify a clean diff after revert.
- [ ] **DEV-15.2 — Overrides.** Opt-in local CSS and script replacements survive reload only for the chosen origin. Test disable, removal and private mode isolation.

### DEV-16 — Advanced storage

P1 · M8 · Depends: DEV-06 · Agent

**Status:** Not started.

- [ ] **DEV-16.1 — IndexedDB.** Browse databases, stores and paged records read-only. Test empty data, large values and origin changes.
- [ ] **DEV-16.2 — Cache and workers.** List cache entries and worker registrations. Verify refresh and clearing site data against two origins.

### DEV-17 — Performance recording

P1 · M8 · Depends: DEV-08.1 · Agent

**Status:** Not started.

- [ ] **DEV-17.1 — Capture.** Reuse start/stop measurements for a selectable time range, requests and paint markers. Verify timestamps and bounded memory on a long recording.
- [ ] **DEV-17.2 — Engine capabilities.** Record which CPU, frame and heap data WebKitGTK exposes. Verify supported views or explicit Inspector fallbacks; never substitute resource bars for CPU samples.

### DEV-18 — Trace viewer

P1 · M8 · Depends: existing `browser.trace` · Agent

**Status:** Not started.

- [ ] **DEV-18.1 — Action snapshots.** Capture bounded, redacted before/after DOM snapshots. Verify that form secrets are absent from exports.
- [ ] **DEV-18.2 — Viewer.** Select actions and compare screenshots, DOM, requests and logs offline. Open a legacy trace and a trace with a missing image.

### DEV-19 — Test recorder

P2 · M8 · Depends: DEV-18.1 · Agent

**Status:** Not started.

- [ ] **DEV-19.1 — Recording.** Start, pause and stop on one tab. Check that paused input and private values are excluded.
- [ ] **DEV-19.2 — Generation.** Export a runnable test with stable locators, retrying assertions and a visual checkpoint. Replay on a fresh profile and report a deliberate mismatch.

### DEV-20 — MCP diagnostics

P2 · M8 · Depends: DEV-17.1 · Agent

**Status:** Not started.

- [ ] **DEV-20.1 — Findings.** Correlate slow resources, layout shifts and rendering delays with recorded events. Check evidence links and missing-data results on controlled fixtures.
- [ ] **DEV-20.2 — Comparisons.** Compare two compatible captures via MCP. Verify deltas, reject incomparable inputs and document the result schema.

## Owner track

These wait for a person, a device or an independent reviewer. See
[MILESTONES.md](MILESTONES.md#owner-track).

### PRD-02 — Threat model review

P0 · Owner track · Depends: DOC-01.2, SEC-01 · Owner

**Status:** Waiting for the owner. [The threat model](docs/threat-model.md)
records boundaries, threats and verification.

- [ ] **PRD-02.1 — Independent review.** A reviewer who did not write the
  code checks the model against the navigation, profile, WebKit and
  packaging implementations. *Done when* the findings and what was done
  with each are recorded in the document.

### SEC-02 — Navigation policy review

P0 · Owner track · Depends: none · Owner

**Status:** Waiting for the owner. The [navigation
policy](docs/navigation-policy.md) is written and enforced: typed and
external addresses accept only `http`, `https` and `file` (#8); a page
cannot navigate to `file:` or `bitter:` addresses, malformed and
script-like schemes are refused, other schemes (`mailto:`, `tel:`) ask
first and need a click; pages cannot open windows without a user gesture
(#15); downloads use safe names (#10). A unit suite covers malformed
addresses, a browser test runs a hostile page, and another follows
redirect chains to every refused kind of address.

- [ ] **SEC-02.1 — Independent review.** *Done when* the findings and
  what was done with each are recorded in the policy.

### SEC-05 — Permissions and device access

P0 · Owner track · Depends: none · Both

**Status:** Waiting for the owner. Per-origin consent bar, persistence,
revocation from the address bar and Preferences, device lists only for
allowed sites, screen sharing never remembered (#15); the smoke test
grants and remembers notifications, a stored denial and independent
decisions across ports. An unused "Allow" for location, camera, microphone
or the clipboard is forgotten after 90 days, each use renews it, and
Preferences shows the days left.

- [ ] **SEC-05.1 — Checklist (agent).** Steps for camera, microphone and
  screen sharing on a real device, native and Flatpak, Wayland and X11:
  ask, allow, deny, revoke, unplug during a call. *Done when* the
  checklist is in the release record template.
- [ ] **SEC-05.2 — Run it (owner).** *Done when* the result is recorded
  here with the date and environment.

### DIST-04 — Desktop integration and default browser

P0 · Owner track · Depends: none · Both

**Status:** Waiting for the owner. Packages ship the desktop file, icons
in every size, metainfo, the Xfce helper and the Preferences action. An
isolated real GIO test covers default registration for HTTP, HTTPS, HTML
and XHTML, including preservation of unrelated associations. Inside the
Flatpak the row points to the system settings (#61).

- [ ] **DIST-04.1 — Per-desktop test (agent).** In containers with each
  desktop's own tools installed and `XDG_CURRENT_DESKTOP` set, check what
  `xdg-settings` and each desktop's configuration report after *Make
  Default*: GNOME, KDE Plasma, Xfce, Cinnamon and MATE. *Done when* the
  job runs in CI and names what a container cannot show.
- [ ] **DIST-04.2 — Five sessions (owner).** In a real session of each
  desktop: make it the default, open a link from another program, check
  the desktop's own settings page. *Done when* the five results are
  recorded here with the date and versions.

### DIST-05 — Flathub

P0 · Owner track · Depends: DIST-04, a release without known Flatpak
bugs (M3) · Owner

**Status:** Waiting for the owner; postponed on 2026-11-25. Upstream
metadata, app ID, domain, the verification file on the website and the
step-by-step guide ([docs/flathub.md](docs/flathub.md)) are ready. Flathub
forbids AI-written manifests and AI-opened or automated submissions:
agents do not write the Flathub manifest or open the submission.

- [ ] **DIST-05.1 — Submit (owner).** *Done when* the app is on Flathub
  and verified.
