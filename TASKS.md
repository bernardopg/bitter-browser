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
| [SEC-04](#sec-04--tls-and-transport) | TLS and transport | P0 | M2 | Agent | In progress |
| [DOC-01](#doc-01--documents-that-describe-version-09) | Documents that describe version 0.9 | P0 | M2 | Agent | Not started |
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
| [TEST-01](#test-01--regression-tests-for-fixed-bugs) | Regression tests for fixed bugs | P0 | M4 | Agent | In progress |
| [SEC-08](#sec-08--secrets-telemetry-and-logging) | Secrets, telemetry and logging | P0 | M5 | Agent | In progress |
| [SEC-09](#sec-09--security-verification-and-response) | Security verification and response | P0 | M5 | Both | In progress |
| [OPS-03](#ops-03--updates-and-vulnerability-monitoring) | Updates and vulnerability monitoring | P0 | M5 | Both | In progress |
| [OPS-04](#ops-04--diagnostics-and-incident-response) | Diagnostics and incident response | P0 | M5 | Both | In progress |
| [OPS-05](#ops-05--community-and-support) | Community and support | P0 | M5 | Both | In progress |
| [UI-07](#ui-07--web-compatibility) | Web compatibility | P0 | M5 | Both | In progress |
| [EXT-01](#ext-01--extensions-and-credentials-decision) | Extensions and credentials decision | P1 | M5 | Owner | Waiting for the owner |
| [PRD-04](#prd-04--quality-gates) | Quality gates | P0 | M5 | Both | In progress |
| [DEV-03](#dev-03--architecture-of-the-native-developer-tools) | Architecture of the native developer tools | P1 | M6 | Agent | In progress |
| [DEV-08](#dev-08--panel-experience) | Panel experience | P1 | M6, M7 | Both | In progress |
| [DEV-04](#dev-04--console-panel) | Console panel | P1 | M6 | Agent | In progress |
| [DEV-05](#dev-05--network-panel) | Network panel | P1 | M6 | Agent | In progress |
| [DEV-06](#dev-06--storage-panel) | Storage panel | P1 | M7 | Agent | In progress |
| [DEV-09](#dev-09--verification-of-the-developer-tools) | Verification of the developer tools | P1 | M7 | Agent | In progress |
| [DEV-10](#dev-10--documentation-of-the-developer-tools) | Documentation of the developer tools | P1 | M7 | Agent | In progress |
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
#151; SEC-01.5 done on branch `sec/sec-01-5-displays`; SEC-01.4 written
on branch `sec/sec-01-4-flatpak` and waiting for its first CI run; .7
open).
[docs/sandbox.md](docs/sandbox.md) holds what is known. On 2026-12-12
every web process of version 0.9.0 had all ten layers (bubblewrap; user,
mount, PID and network namespaces; a seccomp filter; no new privileges; no
home directory, no profile and no direct session bus) in a build of the
repository and in the `.deb`, `.rpm`, pacman and portable packages on
x86-64 under X11, and on 2026-12-15 in CI for every native package on
x86-64 and aarch64 (SEC-01.3). On 2026-12-15 the development build had
all ten under X11, Wayland and Broadway (SEC-01.5). On 2026-12-16 the
Flatpak bundle on x86-64 had every layer of the application sandbox and
of the sandbox Flatpak makes for each web process, by hand (SEC-01.4); not
yet in CI. Found on the way, each in the document's [Findings](docs/sandbox.md#findings):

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
- [ ] **SEC-01.4 — Flatpak.** Run the probe on the installed Flatpak on
  both architectures: the application sandbox, the permissions of the
  manifest as `flatpak info --show-permissions` gives them, and what the
  web process is confined by inside it. Compare the permissions with what
  the browser needs and remove what it does not. *Done when* the report is
  in CI and every permission of the manifest has a reason in
  `docs/sandbox.md`.
  *State (2026-12-16):* written and run by hand; the box waits for the
  first run of the workflow. `scripts/sandbox-probe.py --flatpak` starts
  the installed application through `flatpak run`, checks the application
  sandbox around the browser against the host, checks each web process,
  whose sandbox Flatpak's portal makes (`flatpak-spawn --sandbox
  --expose-pids`), and compares `flatpak info --show-permissions` with the
  manifest's `finish-args`. Inside Flatpak the web process shares the
  application's user namespace with no capability, its seccomp filter is
  Flatpak's and its bus proxy has the same path as the browser's; the
  probe expects that, with the reasons in
  [Inside the Flatpak](docs/sandbox.md#inside-the-flatpak). Every
  permission has a reason there, and `--self-test` fails when one has
  none. None was removed: a feature needs each one, and the table says
  which.
  Run by hand on 2026-12-16 with the bundle built from this branch in a
  temporary user installation (Arch, Flatpak 1.18.6, GNOME 51, WebKitGTK
  2.54.4, x86-64, X11): every layer of both sandboxes; with a
  `--filesystem=home` override the probe failed on the home directory and
  on the permission, by name. The *Flatpak bundle* job of the *Packages*
  workflow now runs the probe on x86-64 and aarch64 and uploads the report
  (`sandbox-probe-flatpak-<arch>`); the box is ticked when that run passes
  on both.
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

### SEC-04 — TLS and transport

P0 · M2 · Depends: none · Agent

**Status:** In progress. Certificate failures show a blocking page with no
bypass (#8). HTTPS-only mode upgrades pages and handles redirect
downgrades, unit-tested and checked against real sites (#15). The smoke
test rejects an untrusted loopback certificate on navigation and retry,
then loads a healthy page. Missing: the subtasks below.

- [ ] **SEC-04.1 — Trusted test authority.** A disposable certificate
  authority made for each run, trusted by the browser under test and by
  nothing else. First find how WebKitGTK can be given a trust anchor for a
  test (the GIO TLS database of the session, the environment the TLS
  backend reads, or a system trust directory private to the run) and
  record what works. *Done when* the smoke test loads an `https:` page
  from a loopback server through that authority, and the developer's and
  the runner's trust stores are untouched afterwards.
- [ ] **SEC-04.2 — Invalid certificates.** With that authority: expired,
  not yet valid, wrong host, revoked where the engine checks it, and a
  chain with an unknown issuer. *Done when* each shows the blocking page
  with its own reason and the server saw no request.
- [ ] **SEC-04.3 — Mixed content.** An `https:` page that asks for an
  `http:` script, style, image, frame, `fetch` and form target. Record
  what the engine blocks, upgrades or allows, and what the address bar
  shows. *Done when* a browser test holds each result and
  [docs/navigation-policy.md](docs/navigation-policy.md) lists them.
- [ ] **SEC-04.4 — Downgrades.** A trusted `https:` page that redirects
  to `http:`, with HTTPS-only mode on and off. *Done when* a browser test
  covers both and the threat model row for the network no longer says
  "verify".

### DOC-01 — Documents that describe version 0.9

P0 · M2 · Depends: none · Agent

**Why.** Three documents still describe the browser of version 0.4 and
contradict the rest. A reviewer of the threat model (PRD-02) would review
the wrong browser.

**Status:** Not started.

- [ ] **DOC-01.1 — Support contract.** `docs/support.md` lists the Arch
  package and the Flatpak on x86-64 only, and says other native packages
  and architectures are outside the matrix, while the project builds,
  installs and tests `.deb`, `.rpm` and a portable archive on x86-64 and
  aarch64. Decide which of them are *supported* and which are *built and
  tested, not supported*, and write one matrix. *Done when* the matrix,
  the roadmap and `docs/distribution.md` agree.
- [ ] **DOC-01.2 — Threat model.** It says the browser has "one persistent
  WebKit network session shared by its workspaces" and names "the Arch or
  Flatpak path"; profiles have a session each since profiles exist. Bring
  the scope paragraph and the table up to date, and split the automation
  row, which is one cell of a thousand words. *Done when* every statement
  matches the code and names its test or task.
- [ ] **DOC-01.3 — Architecture.** `docs/architecture.md` is ten lines.
  Write the crates and their boundaries, the processes (browser, web,
  network, the automation extension), where each kind of data lives, and
  the main paths (a navigation, a download, an automation call), with a
  diagram. *Done when* a new contributor can find the file for a change
  from it.
- [ ] **DOC-01.4 — Drafts.** `docs/security-logging.md` and
  `docs/diagnostics-incident.md` are marked "(draft)". They stay drafts
  until SEC-08 and OPS-04; say so in each with the task that finishes it.
  *Done when* [docs/README.md](docs/README.md) shows their state.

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
externalized: the code has no call to `gettext`.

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

### TEST-01 — Regression tests for fixed bugs

P0 · M4 · Depends: none · Agent

**Status:** In progress. 525 tests at v0.9.0 over URL handling, settings,
storage, records, backups, filter conversion, HTTPS upgrades, the
navigation policy, failure paths, the automation protocol and the browser
window, with isolated profiles. The audit of TEST-01.1
([docs/regression-audit.md](docs/regression-audit.md)) found 8 fixes with
no test and 5 with a partial one; TEST-01.2 closes them.

- [x] **TEST-01.1 — Audit.** List every merged pull request and changelog
  entry that fixed a bug, and the test that would fail without the fix.
  *Done when* the list is in `docs/regression-audit.md`.
  *Evidence (2026-12-16):* [docs/regression-audit.md](docs/regression-audit.md)
  lists the 39 *Fixed* and *Security* entries of the changelog from 0.1.1
  to 0.9.1 with the pull request and commit that fixed each, and the 27
  merged pull requests that fixed the build, the release or a test. Of the
  39: 20 have a test that fails without the fix, 6 are checked by a
  workflow or `cargo audit`, 5 only in part and 8 by nothing.
- [ ] **TEST-01.2 — Close the gaps.** A test for each fix that has none,
  or a line saying why it cannot be tested. *Done when* the list has no
  empty row. From then on the pull request template asks for the test of
  a fix.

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

### DEV-03 — Architecture of the native developer tools

P1 · M6 · Depends: M5 closed · Agent

**Status:** In progress. Version 0.9.1 ships a first version (pull request #151, 2026-12-15): a
*Bitter DevTools* window per tab (`window/panels.rs`, Ctrl+Shift+J) with
Console, Network, Elements, Storage and Performance, reading from the
automation recorder of the tab (`AgentLog`). For an ordinary tab, capture
starts when the window opens and stops when it closes; it keeps 500
messages and 500 requests, bodies 2 MiB each and 32 MiB in all. That
answers the question below in part: the panels read the same recorder as
automation, without the web process extension, so a panel has no `mock` or
`headers`. Missing: the measurements of DEV-03.1, the record of DEV-03.2
and the design of DEV-03.3. The same pull request adds the MCP JavaScript
debugger for developers (`scripts/mcp-js-debug.py`, see
[docs/agents.md](docs/agents.md)), which is outside these tasks. One
question must be answered before any panel:
`mock` and `headers` work through a web process extension that the browser
loads only under automation, and the capture of
`window/automation_net.rs` and `automation_capture.rs` was built for
automation sessions. Where an ordinary tab's panel reads from, without
loading that extension for everyone, is not known.

- [ ] **DEV-03.1 — Vertical slice.** On a branch, a panel in the dock that
  lists the console messages and the requests of an ordinary tab, read
  from one recorder shared with automation. Measure memory and load time
  with the panel closed, open, and with 5,000 messages and 2,000 requests.
  *Done when* the measurements and the answer to the question above are
  in the pull request.
- [ ] **DEV-03.2 — Record.** `docs/adr/0002-developer-tools.md`, from the
  slice: data sources per panel; cost (capture starts when a tab's panel
  opens and stops when it closes; limits per tab and what is dropped
  first); privacy (nothing a panel shows is written to disk, private tabs
  are captured only while their own panel is open, bodies and cookies are
  never logged, clearing browsing data clears the panels); one recorder
  for automation and panels, so a panel never changes what a client
  reads; and whether messages logged before the panel opened are kept,
  with the cost of keeping them. *Done when* the record is merged with the
  measured limits.
- [ ] **DEV-03.3 — Design specification.** Typography, colors of levels
  and statuses, row heights per density, empty states and icons, in the
  brand book's terms. *Done when* it is in `branding/README.md` or the
  record.

### DEV-08 — Panel experience

P1 · M6 (DEV-08.1), M7 (the rest) · Depends: DEV-03 · Both

**Status:** In progress. Version 0.9.1 ships a first version (pull request #151, 2026-12-15): the panels open in a window of
their own, not in the dock (DEV-08.1 open), and one command, *Open Bitter
DevTools*, is in the palette and the shortcut editor with Ctrl+Shift+J,
not one per panel (DEV-08.2 open). Keyboard, screen reader and look are
not checked.

- [ ] **DEV-08.1 — Frame.** The panel lives in the dock of DEV-02 as tabs
  (Console, Network, Storage) with a button that opens the Web Inspector
  in the same dock; it remembers the last tab and its size per profile
  (`inspector.json`). *Done when* a browser test opens it, switches tabs,
  restarts and finds the same tab and size.
- [ ] **DEV-08.2 — Commands and shortcuts.** *Show Console*, *Show
  Network*, *Show Storage*, in the palette and the shortcut editor, with
  defaults that conflict with nothing (the owner picks; Ctrl+Shift+J is
  the usual one for the console). *Done when* a browser test drives each.
- [ ] **DEV-08.3 — Keyboard.** Every control reachable, lists move with
  arrows, Ctrl+F filters, Escape clears the filter. *Done when* a browser
  test covers each panel without the pointer.
- [ ] **DEV-08.4 — Screen reader.** Named rows and controls, new errors
  announced at a limited rate; covered by the check of UI-06.5, and by the
  owner's Orca review. *Done when* the check passes and the review is
  recorded.
- [ ] **DEV-08.5 — Look.** The three densities, light and dark, the
  browser's fonts and colors. *Done when* screenshots of each are reviewed.

### DEV-04 — Console panel

P1 · M6 · Depends: DEV-03, DEV-08.1 · Agent

**Status:** In progress. Version 0.9.1 ships a first version (pull request #151, 2026-12-15): repeated messages grouped, a
filter by text, source or level, *Preserve log*, *Clear*, *Copy*, and a
line that evaluates JavaScript with history. Missing against the
subtasks: a virtualized list (it is a text view), multi-line input and an
object tree, stacks with a link to the Web Inspector, saving as text, and
the tests of DEV-04.6; one browser test covers the panels today
(`native_panels_follow_their_tab_and_stop_recording`).

- [ ] **DEV-04.1 — List.** Messages with level, text, source (file and
  line), repeat count and time, in a virtualized list (`GtkListView`).
- [ ] **DEV-04.2 — Filters.** By level, by text, *Preserve log* across
  navigations, *Clear*.
- [ ] **DEV-04.3 — Input.** A line that runs an expression in the page's
  main world, with history (Up and Down) and multi-line entry
  (Shift+Enter); results as text, objects as an expandable tree.
- [ ] **DEV-04.4 — Errors.** Errors with their stack; a click on a source
  opens the Web Inspector (it cannot be sent to a line: the tooltip says
  so).
- [ ] **DEV-04.5 — Copy and save.** Copy a message, copy all, save as
  text.
- [ ] **DEV-04.6 — Tests.** Browser tests on a loopback page that logs
  every level, throws, logs before the panel opens and floods 10,000
  messages.

*Done when* the six pass their tests and screenshots in light and dark are
reviewed. Two pull requests: 04.1, 04.2 and 04.5, then 04.3 and 04.4, each
with its tests.

### DEV-05 — Network panel

P1 · M6 · Depends: DEV-03, DEV-08.1 · Agent

**Status:** In progress. Version 0.9.1 ships a first version (pull request #151, 2026-12-15): timing bars, status, method,
type and address; a filter by address or status; *Details* with headers
and a preview of text bodies; *Copy HAR*; *Preserve log*; *Clear*.
Missing: a virtualized list, filters by type, query and form parameters,
colored bodies and images, copy as `curl`, the controls of DEV-05.5, the
summary and the tests of DEV-05.7.

- [ ] **DEV-05.1 — List.** Name, method, status, type, initiator, size,
  time and a waterfall column, virtualized; failed and blocked requests
  marked.
- [ ] **DEV-05.2 — Filters.** By type (document, script, style, image,
  font, fetch and XHR, media, other), by status class and by text;
  *Preserve log*; *Clear*.
- [ ] **DEV-05.3 — Details.** Request and response headers, query and
  form parameters, timing, and the response body: text with syntax colors
  for JSON, HTML, CSS and JavaScript, images shown, up to the limit of
  DEV-03.2.
- [ ] **DEV-05.4 — Export.** HAR (the automation layer's `har.rs`) and
  copy as `curl`.
- [ ] **DEV-05.5 — Controls.** For the tab, what automation already has:
  throttling profiles, offline, and blocking a request's address from its
  menu.
- [ ] **DEV-05.6 — Summary.** Requests, transferred and total size, load
  time.
- [ ] **DEV-05.7 — Tests.** Browser tests against loopback fixtures:
  redirects, 404, blocked, throttled, a large body, a binary body, and a
  service worker if the engine reports it.

*Done when* the seven pass their tests and the panel lists the same
entries as `bitter-cli agent network` for the same page. Two pull
requests: 05.1, 05.2 and 05.6, then 05.3 to 05.5.

### DEV-06 — Storage panel

P1 · M7 · Depends: DEV-03, DEV-08.1 · Agent

**Status:** In progress. Version 0.9.1 ships a first version (pull request #151, 2026-12-15): local storage, session storage
and the cookies a page's scripts can see, read, set and remove through
`window/inspect.js`, shared with the MCP debugger's `js_inspect`.
Missing: `HttpOnly` cookies and the cookie flags, expiry, clearing site
data, and a browser test per item.

- [ ] **DEV-06.1 — Cookies.** Of the site: list, edit value and expiry,
  delete, clear; `HttpOnly`, `Secure` and `SameSite` shown.
- [ ] **DEV-06.2 — Local and session storage.** List, edit, delete,
  clear, through a script in an isolated world. A named script world used
  only through `call_async_javascript_function` loses its globals when
  each call ends (found 2026-12-06): keep no state in it.
- [ ] **DEV-06.3 — Clear site data.** With the same rules as Preferences.

*Done when* edits show in the page at once, survive a reload where the
storage does, and each item has a browser test.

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

**Status:** In progress. A first section,
[Bitter DevTools](docs/daily-browsing.md#bitter-devtools), describes the
panels of 0.9.1. The guide, screenshots and the website's guide list wait
for the finished panels.

- [ ] **DEV-10.1 — Guide.** *Developer tools*: panels, shortcuts, limits,
  what stays in the Web Inspector; changelog entries, screenshots, the
  website's guide list. *Done when* the guide is published on the website.

---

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
