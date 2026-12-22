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
| [DIST-06](#dist-06--package-repositories-and-updates) | Package repositories and updates | P0 | M2, M3 | Agent | In progress |
| [TEST-07](#test-07--harness-for-the-installed-flatpak) | Harness for the installed Flatpak | P0 | M3 | Agent | In progress |
| [SEC-07](#sec-07--private-tabs-and-data-clearing) | Private tabs and data clearing | P0 | M3 | Agent | In progress |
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
| [DEV-12](#dev-12--css-editor) | CSS editor | P0 | M8 | Agent | In progress |
| [DEV-13](#dev-13--device-mode) | Device mode | P0 | M8 | Agent | Not started |
| [DEV-14](#dev-14--request-editor) | Request editor | P0 | M8 | Agent | Not started |
| [DEV-15](#dev-15--changes-and-overrides) | Changes and overrides | P1 | M8 | Agent | Not started |
| [DEV-16](#dev-16--advanced-storage) | Advanced storage | P1 | M8 | Agent | Not started |
| [DEV-17](#dev-17--performance-recording) | Performance recording | P1 | M8 | Agent | In progress |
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

### DIST-06 — Package repositories and updates

P0 · M2 (update check), M3 (the rest) · Depends: none · Agent

**Status:** In progress. Signed [APT and RPM
repositories](docs/distribution.md#apt-and-rpm-repositories) are live at
`browser.bebitterbebetter.com.br/packages/`, signed with the *Bitter
Browser Repositories* key; the *Repositories* workflow publishes each
release and installs from them on Debian, Ubuntu and Fedora (#142). The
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
same thing: a check on the Flatpak.

**Status:** In progress. The *Packages* workflow builds the bundle offline,
installs it and drives it on x86-64 and aarch64, from inside its sandbox
(`scripts/mcp-debug-check.py` through `scripts/flatpak-mcp-launcher.sh`,
over stdio, headless on the Broadway display) and from outside it
(TEST-07.1), with real windows and a file chooser that the test answers
(TEST-07.2). Open for TEST-07.3: the published bundle instead of the one
the job built, and the line under Limits.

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

- [x] **SEC-07.1 — On the Flatpak.** Run the private tab and the clearing
  scenarios on the installed Flatpak, and list every path under
  `~/.var/app/` the browser writes, before and after a private tab and
  after clearing everything. *Done when* the scenarios pass in CI and
  [docs/profile.md](docs/profile.md) names the Flatpak paths. *Evidence:*
  the scenarios `private_browsing` and `data_on_disk` of
  `scripts/daily-smoke.py --flatpak`, in the *Flatpak bundle* jobs on both
  architectures; the paths are under
  [In the Flatpak](docs/profile.md#in-the-flatpak).
- [ ] **SEC-07.2 — What clearing leaves.** After *Clear everything*, list
  what is still on disk in a native profile (engine caches, service worker
  storage, HSTS, favicon database, media keys) and clear or document each.
  *Done when* a browser test checks the list. Known from SEC-07.1
  (2026-12-22): the icon database keeps page addresses, and the `origin`
  file of a site's storage directory keeps the site's address.

### NET-01 — Network ownership

P1 · M3 · Depends: TEST-07.1 · Agent

**Status:** In progress. WebKit owns networking. Preferences choose the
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
- [ ] **NET-01.2 — System proxy.** Where the system setting comes from on
  each desktop (GSettings, the portal, the environment) and which of them
  the browser follows, native and Flatpak. *Done when* a test covers the
  sources a test can set and `docs/daily-browsing.md` names the rest.
  Seen on 2026-12-22: in the Flatpak, "System settings" did not follow
  `http_proxy`, although the variable reaches the sandbox, while the guide
  says that the mode follows the environment.

### OPS-01 — Reproducible packaging

P0 · M3 · Depends: none · Agent

**Status:** In progress. Offline Flatpak and Arch builds in CI, installed
and used from release assets (#11, #12). The release workflow installs
every native package on its distributions. Every package is upgraded from
the previous release with a profile in use (OPS-01.1), and removed without
leaving anything of its own (OPS-01.2).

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
  is in [Uninstall](docs/distribution.md#uninstall). Version 0.9.3 failed
  the check (2026-12-22): a license directory, the RPM key and pacman's
  database stayed, and other repositories could be lost from
  `/etc/pacman.conf`.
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
lists every shortcut from the table that registers them.
The [catalogs](docs/adr/0003-interface-language.md) cover the native dock,
sidebar, commands, profiles, settings, internal pages and startup errors.
On 2026-12-18 the Crowdin API returned all 953 pt-BR translations approved,
identical to the local catalog, with no per-string failures. The project
dictionary covers technical words. The catalog test checks placeholders,
and `scripts/check-locales.py` checks direct GTK labels and literal lookups.
The installed Debian package check in the Packages workflow uses
`scripts/check-installed-locale.py` to read the GTK sidebar and WebKit
Bookmarks page through AT-SPI, then checks the desktop entry and AppStream
summary. On 2026-12-18 both languages passed locally on Debian 13 and Ubuntu
26.04 after upgrading the installed 0.9.0 package to the 0.9.3 candidate.
The check first passed in CI on 2026-12-18, in the *Smoke test the
installed .deb (Ubuntu 26.04)* job of pull request #202. Engine-supplied
text is outside the catalog. UI-06.4, secondary
text uses the `.secondary-text` class instead of libadwaita's
`.dim-label` and measures at least 5.04:1 in the light and the dark style
(#179); tests in `crates/bitter-ui/src/contrast.rs`
fail below 4.5:1. The screenshots at 200% and with high contrast are
still to do.

- [x] **UI-06.1 — Localization design.** Choose the mechanism for Rust
  code, the internal pages (`bitter://`), the desktop file and the
  metainfo, and how every package installs the catalogs. Short record in
  `docs/adr/`. *Done when* one string of each kind is translated end to
  end in a package built in CI.

  *Done on 2026-12-18 (#202).* [ADR 0003](docs/adr/0003-interface-language.md)
  chooses a JSON catalog embedded in the executable for Rust code and the
  internal pages, instead of the gettext domain this subtask first named;
  GTK and libadwaita keep their own gettext catalogs, and the desktop file
  and the metainfo carry `pt_BR` entries. No package installs a catalog
  file. Evidence: `scripts/check-installed-locale.py` read "Nova aba" in
  the GTK sidebar and "Nenhum favorito ainda" on the WebKit Bookmarks
  page of the installed `.deb`, then the English text, and checked the
  desktop entry and the AppStream summary
  ([job](https://github.com/bernardopg/bitter-browser/actions/runs/50383318780/job/155445277292)).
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
records. As of 2026-12-18 all browser entry points use the native
dock. Elements includes the CSS editor. Debug shows recorder messages
by source. Debug → Sources attaches directly to the current tab. On
2026-12-18 `local_debugger_stays_on_its_tab` verified breakpoints, stepping,
CPU and memory samples, a heap snapshot and detach on X11 and Wayland
with two tabs at the same address. The optional local project mode has
a separate test in `scripts/devtools-engine-check.sh`. Its `--coverage`
mode includes the isolated test in the workspace report.

### DEV-08 — Panel experience

P1 · M6 (DEV-08.1), M7 (the rest) · Depends: DEV-03 · Both

**Status:** In progress. DEV-08.1 and DEV-08.2 have browser tests.
On 2026-12-18 the native dock replaced the WebKit frontend on F12,
Ctrl+Shift+I, the page context menu and the element picker shortcut.
On Hyprland with a temporary profile, Ctrl+Shift+C selected a button,
Elements showed its styles, Performance captured its mark and Debug
showed a logged error. Keyboard, screen reader and density audits remain.

- [x] **DEV-08.1 — Frame.** The native panels share a per-tab dock with
  size, side and last panel stored per profile. The owner requested the
  removal of the Web Inspector handoff on 2026-12-18. *Done when* a browser
  test switches panels, restarts and finds the same panel and size.
  Covered by `the_panels_dock_and_keep_their_tab_and_size_after_a_restart`.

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

### DEV-12 — CSS editor

P0 · M8 · Depends: DEV-08.1 · Agent

**Status:** In progress. Rules has declaration toggles, specificity, a parent comparison and a color editor with a page sampler. State previews remain.

- [x] **DEV-12.1 — Cascade.** Verified 2026-12-17: `rule_toggle_restores_priority_and_parent_values` checks specificity and the computed winner on disable and restore, including `!important`. [Parent comparison and limits](docs/developer-tools.md#compare-css-rules).
- [x] **DEV-12.2 — Color.** Preview, sample, cancel and apply a color, preserving alpha. Test cancellation and an unavailable sampler. Verified 2026-12-17: `color_editor_samples_visible_page_and_keeps_alpha` covers cancel, sampling a page pixel with alpha and `!important` kept, apply, and a missing capture. [Guide](docs/developer-tools.md#pick-a-color).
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

**Status:** In progress. On 2026-12-18 the WebKit test
`indexed_pages_are_bounded_and_reset_on_navigation` verified 26 large
records, paging and navigation to an empty origin.

- [x] **DEV-16.1 — IndexedDB.** Browse databases, stores and paged records read-only. Test empty data, large values and origin changes.
- [ ] **DEV-16.2 — Cache and workers.** List cache entries and worker registrations. Verify refresh and clearing site data against two origins.

### DEV-17 — Performance recording

P1 · M8 · Depends: DEV-08.1 · Agent

**Status:** In progress. Record and Stop select the entries that started
in that document interval, relative to its start. The dock shows the last
100 retained entries. `native_picker_and_performance_range_share_the_dock`
checks marks before and during the interval. Browser buffer limits and
frame measurements remain to be verified. CPU and memory recording
continues until stopped. Both frontends aggregate five-second JavaScript
batches across the whole recording. The 2026-12-18 memory run below
covers the profiler, separately from the document timeline.
On 2026-12-18 `scripts/devtools-engine-check.sh` exercised JavaScript
sampling, CPU utilization, memory categories and heap snapshots with
WebKitGTK 2.54.5 inside an isolated network namespace.

**Profiler memory check, 2026-12-18.** Native debug build, Xvfb,
WebKitGTK 2.54.5. Two overlapping runs loaded the same loopback fixture
(18 ms of JavaScript every 50 ms) with the debugger attached. Only the
profiled run recorded. Values are summed RSS in MiB for the browser and
its descendants, sampled once per second. Start and end are medians over
seconds 0–10 and 290–300. The last reading is 30 seconds after stopping
with the page and dock still open.

| Mode | Start | Peak | End | After |
| --- | ---: | ---: | ---: | ---: |
| Recording | 1125.9 | 1187.5 | 1161.7 | 1163.7 |
| Control | 1156.6 | 1158.5 | 1156.5 | 1156.6 |

RSS counts shared pages more than once. Compare changes within a run.
The runs overlapped other browser tests, so proportional and private
memory vary with other processes. A five-minute run cannot establish
a bound on WebKit memory. To repeat, install psutil, Pillow and xdotool,
build bitter-ui and run the following in separate terminals.

```sh
scripts/headless-session.sh -- python3 scripts/devtools-memory.py target/debug/bitter-ui /tmp/profile.csv
scripts/headless-session.sh -- python3 scripts/devtools-memory.py target/debug/bitter-ui /tmp/control.csv --control
```

The isolated mode also passed `BITTER_PROFILE_TEST_SECONDS=45
scripts/devtools-engine-check.sh`. The test checks that the recording is
still active and that JavaScript samples arrived before stopping.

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
