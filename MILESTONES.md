# Milestones

A milestone is an outcome a person can check, made of tasks from
[TASKS.md](TASKS.md) and closed by a release. The order and the reasons are
in [ROADMAP.md](ROADMAP.md); the weekly plan is in [SPRINTS.md](SPRINTS.md).

A milestone is **closed** when every exit criterion below has evidence
linked from its tasks, the release is published and its check record is
written. Release numbers are plans: a release takes the next free number
when it ships.

| Milestone | Outcome | Release | Sprints | State |
| --- | --- | --- | --- | --- |
| M1 — Hosted inspector | The Web Inspector lives in the browser's dock and window | 0.9.0 | — | Closed 2026-12-11 |
| — (no milestone) | Sandbox fixes, MCP fixes, the MCP JavaScript debugger and a first version of Bitter DevTools ([decision](ROADMAP.md#decision-log)) | 0.9.1 | 1 | Released 2026-12-16 |
| — (no milestone) | Bitter DevTools in the dock, the first DevTools extensions (DEV-11.1 to DEV-12.2) and HTTPS-only upgrades before the first request ([decision](ROADMAP.md#decision-log)) | 0.9.2 | 1 | Released 2026-12-17 |
| [M2 — Security boundaries](#m2--security-boundaries) | Sandbox and transport security verified per configuration | 0.9.3 | 1, 2 | Closed 2026-12-18 |
| [M3 — Installed packages](#m3--installed-packages) | Flatpak and native packages proven where they differ from the build | 0.9.4 | 3, 4 | Closed 2026-12-22 |
| [M4 — Display and people](#m4--display-and-people) | Wayland tests, high contrast, scaling, translatable strings | 0.10.0 | 5 to 7 | In progress |
| [M5 — Operations and candidate](#m5--operations-and-candidate) | Policies written, a candidate run through every gate | 0.11.0 | 8, 9 | Planned |
| [M6 — DevTools: Console and Network](#m6--devtools-console-and-network) | Two native panels in the dock | 0.12.0 | 10 to 13 | Planned |
| [M7 — DevTools: Storage and polish](#m7--devtools-storage-and-polish) | Storage panel, keyboard and screen reader, guide | 0.13.0 | 14, 15 | Planned |
| [M8 — DevTools extensions](#m8--devtools-extensions) | Visual inspection, recording and automation | Unassigned | Unscheduled | Planned |

## M2 — Security boundaries

**Outcome.** For every install channel and display the project supports,
a document says which sandbox layers are active and a test proves it. A
page served with a certificate from a trusted test authority loads, and
what the engine does with mixed content is recorded and tested. The
documents no longer describe the browser of version 0.4.

**Tasks.** SEC-01, SEC-04, SEC-10, DOC-01, and the first recorded update through
`apt` and `dnf` (DIST-06.1).

**Exit criteria.**

- `docs/sandbox.md` has a table of channel, architecture and display with
  the result of the sandbox probe for each, and the date and versions.
- The probe runs in CI for every configuration CI can run, and the rest
  are named with the reason and checked by hand in the release record.
- A configuration without a working web process sandbox is fixed or
  refused by the browser, and the support contract says which.
- The smoke test loads a page from a server whose certificate chains to a
  trusted test authority, and covers mixed content and a downgrade.
- `docs/support.md`, `docs/threat-model.md` and `docs/architecture.md`
  describe version 0.9 (DOC-01).
- The release workflow of 0.9.1 or later shows a package updating from 0.9.0
  through its repository on Debian, Ubuntu and Fedora.

**Not in this milestone.** The independent review of the threat model
(owner track).

## M3 — Installed packages

**Outcome.** What differs between a development build and an installed
package is tested on the package: the Flatpak's portals and private data,
the proxy, upgrade and uninstall, and the last missing package targets.

**Tasks.** TEST-07, SEC-07, UI-03, NET-01, OPS-01, DIST-06.2, DIST-07, and
the headless run of the published Flatpak (AGT follow-up, in TEST-07).

**Exit criteria.**

- A harness drives the installed Flatpak in CI on both architectures.
- Private tabs, clearing data, a download and an upload through the file
  chooser portal, and a manual proxy pass on the Flatpak.
- Upgrade from the previous release and uninstall are checked in clean
  environments for the Flatpak and the Arch package, with what stays on
  disk written down.
- openSUSE users get updates from a repository, and Arch has an aarch64
  package, or each has a written reason why not.

**Review, 2026-12-22.** Every criterion is met in the *Packages* workflow:
the *Flatpak bundle* jobs on x86-64 and aarch64 drive the installed Flatpak
(TEST-07, SEC-07, UI-03.1, NET-01), the *Verify* jobs upgrade and uninstall
the packages (OPS-01), *zypper-update* covers openSUSE (DIST-06.2) and *Arch
Linux ARM packages* covers aarch64 (DIST-07.1). The review found one gap: the
Flatpak checks installed over an older version, so nobody saw that the
bundles of 0.9.4 do not install on a new system. Since #231 the checks
install them on a system that never had the browser.

## M4 — Display and people

**Outcome.** The test suite runs on a Wayland compositor as well as on
X11. The browser is usable at 200% scale and in high contrast, every
string of the user interface can be translated, and one second language
proves it. The open questions of UI-01 and UI-02 are closed.

**Tasks.** TEST-02, UI-06, UI-01, UI-02, TEST-01.

**Exit criteria.**

- CI runs the browser tests and the smoke test on a headless Wayland
  compositor, or a written finding says what blocks it.
- Screenshots at 200% and in high contrast, light and dark, are reviewed
  and their defects fixed.
- No user-visible string is a literal in the code; a Brazilian Portuguese
  catalog is complete and shipped in every package.
- An accessibility tree check runs in the test suite for the main window,
  Preferences and the dialogs.
- The audit of bug-fix pull requests is in the repository and every gap
  it found has a test.

**Not in this milestone.** The Orca review (owner track); it uses the
result of this milestone.

## M5 — Operations and candidate

**Outcome.** The project has written, tested answers for: what is logged,
how a vulnerability is handled, how often the engine and runtime are
updated, how an incident and a rollback go, and what support a person can
expect. One release is taken through every gate, and what fails is listed.

**Tasks.** SEC-08, SEC-09, OPS-03, OPS-04, OPS-05, UI-07, EXT-01, PRD-04.

**Exit criteria.**

- A log audit shows no address, title, cookie or key in any log line, with
  a test that keeps it so.
- `SECURITY.md` and the policies name supported versions, response
  targets and the release procedure for a security fix, and one drill of
  that procedure is recorded.
- A rollback to the previous release with a profile backup is done and
  recorded.
- The compatibility matrix has a dated result for every row.
- The release check record of the candidate has one line per gate: passed
  with evidence, or blocked with the reason and the owner.

## M6 — DevTools: Console and Network

**Outcome.** A native panel in the inspector's dock shows the console and
the network activity of a tab with the browser's own look, and costs
nothing while it is closed.

**Tasks.** DEV-03, DEV-08.1, DEV-04, DEV-05.

**Exit criteria.**

- The architecture record is merged with the limits it sets measured.
- Console and Network reach the acceptance listed under DEV-04 and DEV-05.
- With the panel closed, a page costs no more memory or load time than in
  0.11.0, within noise, measured as in
  [docs/performance.md](docs/performance.md).
- The Network panel lists the same entries as `bitter-cli agent network`
  for the same page.

## M7 — DevTools: Storage and polish

**Outcome.** Cookies and web storage can be read and changed from the
panel; every panel works from the keyboard and names itself to a screen
reader; the guide is on the website.

**Tasks.** DEV-06, DEV-08.2 to DEV-08.5, DEV-09, DEV-10.

**Exit criteria.**

- Edits in the Storage panel show in the page at once.
- A ten-minute soak run with the panel open shows no growth.
- The *Developer tools* guide is published under `/docs/`.

## M8 — DevTools extensions

**Outcome.** A developer can inspect responsive layouts, reproduce a page
problem and share a trace with evidence for a regression.

**Tasks.** DEV-11 through DEV-20. No release date assigned.

**Exit criteria.** The layout, editing, device, request and storage fixtures
pass. A recorded interaction replays in a fresh profile. The offline viewer
and MCP comparison explain the same fixture, identifying unavailable data.

## Owner track

Work no agent can do. It has no sprint: each item is done when the owner
has the time, hardware or reviewer for it, and it blocks the production
release, not the milestones above. An agent prepares what it can (a
checklist, a script, a draft) and records the result the owner reports.

| Item | Task | What the owner does | Prepared by agents |
| --- | --- | --- | --- |
| Independent review of the threat model | PRD-02 | Finds a reviewer who did not write the code; records findings | The model, kept current (DOC-01) |
| Independent review of the navigation policy | SEC-02 | Same reviewer or another | The policy and its tests |
| Independent security review before production | SEC-09 | Commissions it; tracks findings to closure | Findings tracker, fixes |
| Default browser in five desktop sessions | DIST-04 | Runs the checklist on GNOME, KDE Plasma, Xfce, Cinnamon and MATE | The checklist and the isolated GIO test |
| Camera and microphone on real devices | SEC-05 | Runs the checklist with a real camera and microphone | The checklist |
| Screen reader review | UI-06.5 | Goes through the main flows with Orca | The automated accessibility check (M4) |
| Gate sign-off | PRD-04 | Signs each gate of the candidate | The candidate run (M5) |
| Flathub submission | DIST-05 | Writes and submits the manifest by hand | Upstream metadata and `docs/flathub.md` |
| Upstream WebKit reports | DEV-02.11 | Files the four drafts in `docs/upstream/webkit-inspector.md` | The drafts |
| Extensions, passwords, sync | EXT-01 | Confirms or changes "not in version 1" | The recommendation (M5) |
