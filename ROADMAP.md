# Roadmap

Where Bitter Browser is, where it goes next and why in that order. This
file holds direction and decisions only. The other planning documents hold
the rest, and each fact lives in one of them:

| Document | Holds | Changes when |
| --- | --- | --- |
| [ROADMAP.md](ROADMAP.md) | Goal, priorities, phases, decision log | A priority or a decision changes |
| [MILESTONES.md](MILESTONES.md) | Each milestone's outcome, tasks, exit criteria and release | A milestone is planned, changed or closed |
| [SPRINTS.md](SPRINTS.md) | The weekly plan and the sprint in progress | Every sprint, and when a pull request merges |
| [TASKS.md](TASKS.md) | Every open task: scope, subtasks, acceptance, status | A task's status or scope changes |
| [BACKLOG.md](BACKLOG.md) | Work that is not scheduled, and engine limits | An idea is recorded, promoted or dropped |
| [docs/completed-tasks.md](docs/completed-tasks.md) | Closed tasks with their evidence | A task closes |
| [docs/task-playbook.md](docs/task-playbook.md) | How to take, do and close a task | The way of working changes |

## Goal

A Linux web browser (GTK 4, libadwaita, WebKitGTK 6) that a person can use
every day and that a program or an AI agent can drive, released as
**production** only when every gate in
[docs/release-gates.md](docs/release-gates.md) has evidence. Until then
every release is experimental, and the documentation says so.

## State on 2026-12-12 (v0.9.0)

| Area | State |
| --- | --- |
| Browsing | Profiles, tabs in five workspaces with folders and pins, split view, memory saver, layout densities and Zen Mode, private tabs, session restore, address suggestions, find, zoom per site, full screen, downloads and uploads, pop-ups as tabs, a hosted Web Inspector, editable shortcuts, a New Tab page, printing. |
| Privacy and security | Per-site permissions with expiry, ad and tracker blocking, HTTPS-only mode, tracking prevention, third-party cookie policy, a written and enforced navigation policy, clearing browsing data. No sandbox review and no independent review yet. |
| Data | Profiles with SQLCipher-encrypted databases, keys in the system keyring or behind a password, locked XDG directories, versioned migrations. Website data kept by WebKit is separate per profile and not encrypted. |
| Packaging | Offline Flatpak, `.deb`, `.rpm` and a portable archive for x86-64 and aarch64, a signed pacman repository, three AUR packages, signed APT, RPM and Flatpak repositories, signed tags, SBOMs, checksums and provenance attestations. |
| Verification | v0.9.0 passed 525 automated tests at 91.90% line coverage, with coverage floors per crate and an Xvfb smoke test in CI. No Wayland run. |
| Automation | Complete (AGT-01 to AGT-19): control socket, `bitter-cli agent`, MCP server over standard input and output and over HTTP, headless mode. |
| Developer tools | WebKit's Web Inspector hosted in the browser's own dock and window (DEV-02). No native panels. |

Scope is the [support contract](docs/support.md#matrix) (revision 2,
2026-12-16): the native packages on Arch Linux, Debian 13, Ubuntu 26.04,
Linux Mint 23 and Fedora 44 and the portable archive on openSUSE
Tumbleweed, on x86-64 and aarch64 where they are built, under X11 and
Wayland. The Flatpak and Fedora Rawhide are built and tested but not
supported. No production readiness or security audit is implied.

## Priorities

1. **Close P0 before starting new P1 features.** Most open tasks are P0, and
   most of those are one or two verifications away from done; each one left open
   keeps a release gate unsigned.
2. **Security evidence first.** Keep the [sandbox matrix](docs/sandbox.md)
   current whenever a package, runtime or permission changes. SEC-09
   still requires independent review.
3. **Verify the packages people install**, not only the development build:
   Flatpak, portals, upgrade and uninstall.
4. **Accessibility and localization before the release candidate.** String
   externalization touches most of the user interface; every feature added
   before it makes it larger.
5. **Features after that**: the native developer tools, in a reduced scope.

The owner's work runs beside the sprints and is listed in
[MILESTONES.md](MILESTONES.md#owner-track): it needs a person, real
hardware or an independent reviewer, and no agent can do it.

## Phases

| Phase | Milestones | Outcome | Target window |
| --- | --- | --- | --- |
| A — Security boundaries | M2 | The sandbox and the transport security are verified for every configuration the project supports, and the documents state what is true today | 2026-12-14 to 2026-12-27 |
| B — Installed packages | M3 | The Flatpak and the native packages are proven where they differ from the development build | 2026-12-28 to 2027-01-10 |
| C — Display and people | M4 | The browser runs its tests on Wayland, works at high contrast and 200% scale, and its strings can be translated | 2027-01-11 to 2027-01-31 |
| D — Operations and candidate | M5 | Policies for logs, updates, incidents and support exist, and a release candidate is run through every gate | 2027-02-01 to 2027-02-14 |
| E — Developer tools | M6, M7 | Native Console, Network and Storage panels | 2027-02-15 to 2027-03-28 |

The windows are targets for planning, not promises. A milestone closes
when its exit criteria have evidence, and a release is never held for a
date. M1 (hosted inspector) closed with v0.9.0.

## What "production" still needs

Production is not one of the phases above: it needs the owner track too.
The release that carries the name needs, beyond phases A to D:

- an independent review of the threat model and the navigation policy
  (PRD-02, SEC-02) and of the security fixes (SEC-09);
- the default browser checked in five desktop sessions (DIST-04);
- camera and microphone checked on real devices (SEC-05);
- a review with the Orca screen reader (UI-06);
- the gates of [docs/release-gates.md](docs/release-gates.md) signed by the
  release owner (PRD-04).

## Decision log

Newest first. A decision is changed by adding an entry, never by editing an
old one.

| Date | Decision | Reason |
| --- | --- | --- |
| 2026-12-29 | Ship 0.9.8 with the UI-08 fix from #269. M4 stays on 0.10.0. | The owner requested a patch for clipped controls on X11 after the fix passed testing on a GTX 460 with NVIDIA 390. |
| 2026-12-28 | Ship 0.9.7 with the older CPU and profile fixes, logging changes, offline data inspection and package improvements. M4 remains scheduled for 0.10.0. | The owner requested a patch release before the Portuguese review. The fixes for #247 and #248 affect basic browsing and first launch. |
| 2026-12-24 | Version 0.9.6 comes before M4 closes, with UI-06.2, UI-06.4, UI-06.5, UI-01.1, UI-02.1 and the updated dependencies. M4 stays 0.10.0 and waits for UI-06.3, the owner's review of the Portuguese text. | Owner request for a complete bump of the project. The permission fix of UI-01.1 and the move from OpenSSL 3.6, which is out of support, should not wait for the review. |
| 2026-12-24 | UI-06.2 closes in one pull request instead of one per area, ahead of Sprint 6. The gettext template is generated from the JSON catalog and kept as a CI artifact; the JSON files stay the source. `bitter-cli agent`, answers to automation clients, logs and terminal messages of `bitter-ui` stay in English. The milestones and their order do not change. | The check that fails on new text can only be turned on when no area is left out. The catalog needs one place for all crates, `bitter-core`. A program compares the messages it gets, and a report needs messages the maintainers can search ([ADR 0003](docs/adr/0003-interface-language.md)). |
| 2026-12-22 | A pull request that changes only code no longer builds and installs the packages of every distribution. It builds and drives the x86-64 Flatpak; the other packages are checked every night, on pull requests that change how packages are made, and for every release. Checks no longer run a second time on `main` after a merge. | Owner request: the checks made development slow. One pull request took about 17 minutes and 105 machine minutes, most of it in packages that a change of the code seldom breaks, and the merge then repeated the checks on the same files. |
| 2026-12-22 | OPS-06 (faster checks), DEV-08.8 (what the review of the panels left) and SEC-08.3 (a removed profile stays removed) go ahead of release 0.9.4 in Sprint 4. The milestones and their order do not change. | Owner request: what was left for later enters 0.9.4. |
| 2026-12-22 | DEV-08.7 (every panel of Bitter DevTools on real sites) goes ahead of release 0.9.4 in Sprint 4. The rows of the panels become 22, 20 and 18 px high, below the 24 px floor the brand book had. The milestones and their order do not change. | Owner request: cut letters, large text and an untidy layout in daily use on Hyprland. The lists of other browsers' tools are as dense, and the rows also work with the keyboard. |
| 2026-12-22 | Two fixes go ahead of release 0.9.4 in Sprint 4: UI-07.4 (drop-down lists in the site's colors) and DEV-08.6 (the Elements panel shows the whole document). The milestones and their order do not change. | Owner request. Both are defects the owner met in daily use: unreadable filters on a site that Chrome shows correctly, and an Elements panel that lists a few element names instead of the page's HTML. |
| 2026-12-22 | Sprint 3 starts early, in this order: TEST-07.1, OPS-01.1, SEC-07.1, TEST-07.2, UI-03.1, then NET-01.1. OPS-01.1 (P0) comes from Sprint 4, ahead of NET-01.1 (P1); SEC-07.1 goes before TEST-07.2. The milestones and their order do not change. | Owner decision. The upgrade checks compare package versions only, so nothing shows that a profile keeps its history, bookmarks and session through an upgrade, and losing them is the worst outcome for a person on a supported package. SEC-07.1 needs only the harness of TEST-07.1, not the portal. |
| 2026-12-18 | UI-06.1 uses a JSON catalog embedded in the executable ([ADR 0003](docs/adr/0003-interface-language.md)) instead of a gettext domain, and starts in Sprint 1 instead of M4. | Owner request for English and Brazilian Portuguese now, with Crowdin as the translation source. The catalog covers Rust code and the internal pages with one lookup and needs no installed file. GTK and libadwaita keep their gettext catalogs. JSON generates no `.pot` template, so UI-06.2's acceptance needs a new check when it starts. |
| 2026-12-18 | Use the native Bitter DevTools dock for every entry point. Retire the separate WebKit frontend and its handoff button in DEV-08.1. | Owner request for a consistent interface. Native Debug filters recorded messages. Breakpoints, stepping and CPU profiling remain unavailable. |
| 2026-12-18 | Keep the Flatpak bundle test-only after SEC-01.7. | The nested sandbox depends on the portal finding the installation. Portal and update coverage remain incomplete. |
| 2026-12-17 | Release 0.9.2 ships before M2 closes, with Bitter DevTools in the dock, DEV-11.1 to DEV-12.2 and the HTTPS-only fixes of SEC-10. M2 takes 0.9.3 and M3 0.9.4; M4 stays 0.10.0. Open DEV tasks stay open against their acceptance. | Owner decision: the merged DevTools work and the HTTPS-only fixes should reach users without waiting for the rest of M2 (SEC-01.7 and the Flatpak checks). |
| 2026-12-17 | Add M8 (DEV-11 through DEV-20), starting DEV-11.1 early. Keep M2–M7 release gates and dates. | The owner requested the ten follow-ups from the DevTools comparison, starting with visual inspection. Engine-dependent profiling needs evidence before a feature commitment. |
| 2026-12-17 | Prioritize DEV-08.5 and preparation of the DEV-10.1 guide ahead of keyboard and screen reader work. Keep the verification and publication gates. | The owner asked to focus this iteration on visual finish and documentation. |
| 2026-12-16 | DEV-05.5's controls act on the window, not on the one tab: throttling, offline mode and blocked addresses set in a tab's Network panel hold for every tab of the window and are the same state automation's `network.throttle`, `network.offline` and `network.block` set. The panel says so in its tooltips and shows limits set by a program. | The task asks for what automation already has, without a second copy. Automation keeps these conditions for the window, and throttling cannot be narrower: it sends the traffic of the window's network sessions through one proxy, and the engine has no per-page proxy. |
| 2026-12-16 | Tabs on local files are saved in the session and restored, as in Firefox (owner's decision); history and pins still refuse file addresses. | The documented rule saved such a tab as a New Tab, which looked like a bug (found while running the smoke test on Wayland, PR #187). The session is inside the encrypted profile. Whether history and pins keep files is a separate decision. |
| 2026-12-16 | SEC-10 joins M2: with HTTPS-only mode on, no plain request for a page leaves before the upgrade, for every way of opening one. The upgrade moves from the browser's navigation policy into a content filter of the engine. | Found while closing SEC-04.4: the mode acted after the first plain request was sent, and a script on an upgraded page even loaded over plain HTTP. Only the engine knows whether a navigation is the page's or a frame's. |
| 2026-12-16 | Support contract revision 2 (DOC-01.1). A configuration is *supported* when the release builds its package, the *Packages* workflow installs it on a clean system of that distribution and architecture and the sandbox probe finds every layer, and the distribution keeps its libraries patched. That makes the native packages on Arch Linux (x86-64), Debian 13, Ubuntu 26.04, Fedora 44 (x86-64 and aarch64), Linux Mint 23 (x86-64) and the portable archive on openSUSE Tumbleweed supported, under X11 and Wayland. The Flatpak, supported in revision 1, becomes *built and tested, not supported* until SEC-01.4 checks its sandbox and SEC-01.7 decides; Fedora Rawhide and the development build are the same. Distributions that CI does not install on (Manjaro, Ubuntu 25.10, Fedora 43 and others named before) are *not tested*. | Revision 1 named only the Arch package and the Flatpak on x86-64, while CI builds, installs and probes five formats on two architectures. A promise must have a CI job behind it, and the Flatpak is the one channel whose sandbox nobody has checked. |
| 2026-12-16 | DEV-03.1 is closed with the slice measured in the panel window of 0.9.1, not in the dock its text names. Moving the panel into the dock stays DEV-08.1, and the measurement is repeated there and in DEV-09.1. | Where the panel is drawn does not change where its data comes from, which is what the slice had to answer; the window's own cost (about 22 MiB) is recorded in ADR 0002 so the dock can be compared with it. |
| 2026-12-15 | Release 0.9.1 ships before M2 closes, with the sandbox fixes of SEC-01, the MCP fixes for Codex and Claude, the MCP JavaScript debugger and a first version of the Bitter DevTools panels. M2 takes 0.9.2 and M3 0.9.3; M4 stays 0.10.0. The DEV tasks stay open against their acceptance; what 0.9.1 ships counts as their starting point, not as done. | Owner decision. The work was finished on branches before the reorder of 2026-12-12, and the sandbox fixes should reach users without waiting for the rest of M2. |
| 2026-12-12 | P0 closes before the native developer tools start. Reverses the order of 2026-12-11 (native tools right after 0.9.0). | Twenty-five open P0 tasks, one never started; nine weeks of P1 would leave every security gate unsigned. |
| 2026-12-12 | The native developer tools shrink: Console, Network and Storage (cookies, local and session storage). The Page panel and IndexedDB go to the backlog. | The Page panel repeats the site panel and the `perf`, `memory` and `emulate` tools; the Web Inspector already shows IndexedDB. |
| 2026-12-12 | The architecture record of the developer tools (DEV-03) is written with the first working panel, not before it. | A record written without measurements fixes limits nobody tested; the spike of DEV-02 found what a design on paper would have missed. |
| 2026-12-12 | DIST-07 no longer includes an AppImage. | Already decided in [docs/distribution.md](docs/distribution.md): WebKitGTK confines its helpers with bubblewrap at a compiled-in path, and the project ships no browser with that sandbox off. |
| 2026-12-12 | The browser has one window per profile; "new window" and "private windows" leave UI-02 and SEC-07. | The support contract already excludes private windows; tabs, workspaces, split view and private tabs cover the use. Both are in the backlog. |
| 2026-12-12 | TEST-01 is bounded: an audit of the pull requests that fixed a bug, with a regression test for each one that has none. | "A regression test for every bug" has no end and could never close. |
| 2026-12-12 | Planning is split into ROADMAP, MILESTONES, SPRINTS, TASKS and BACKLOG; closed tasks move to `docs/completed-tasks.md`. | One 450-line file mixed direction, schedule, open work and history, and its "next work" list was out of date a day after the release. |
| 2026-12-11 | The Web Inspector is hosted in the browser's dock and window (DEV-02), and native panels follow. | Review of the inspector in #143: its page cannot be styled, sized or translated from outside. |
| 2026-12-07 | Automation rules accepted: off by default, a separate `Agent` profile, grants given only at start. | AGT-01. |
| 2026-11-25 | Flathub submission postponed; the owner writes and submits the manifest by hand. | Flathub forbids AI-written manifests and automated submissions. |
| 2026-11-24 | Linux distribution is the first priority. | Owner decision. |
