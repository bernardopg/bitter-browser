# Sprints

The weekly plan. A sprint is one week, Monday to Sunday, and names the
subtasks of [TASKS.md](TASKS.md) to finish in it, in the order to take
them. The outcomes they serve are in [MILESTONES.md](MILESTONES.md).

## Rules

- **Take the first unticked line of the current sprint.** Its task in
  `TASKS.md` says what to do and when it is done.
- **One line is one pull request.** Tick the line here and the subtask in
  `TASKS.md` in that pull request, with its number.
- **Sprints do not stretch.** What is not merged by Sunday moves to the
  top of the next sprint, and the log below says why. If a sprint ends
  early, start the next one.
- **A spike that fails changes the plan, not the date.** Write what was
  found in the task, re-plan the rest of the milestone here, and add a
  line to the log.
- **The dates are targets.** Nothing ships because a sprint ended.
- **Owner-track work has no sprint.** It is listed in
  [MILESTONES.md](MILESTONES.md#owner-track).

## Current sprint

**Sprint 5 — 2027-01-11 to 2027-01-17, started early on 2026-12-22 — M4:
Wayland and the localization design.**

- [x] TEST-02.1 — Headless Wayland compositor in
  `scripts/headless-session.sh`. Done early, on 2026-12-15.
- [x] TEST-02.2 — The suite on Wayland in CI. Done early, on 2026-12-16;
  the smoke test stays on X11 (finding in the task).
- [x] UI-06.1 — Localization design, one string of each kind end to end.
  Done early, on 2026-12-18 (#202).
- [x] UI-06.5 — Accessibility tree check. Done on 2026-12-24.

Additional distribution work from the backlog on 2026-12-28.
See the [verification record](.tasks/README.md).

- [x] DIST-09 — Certificate bundle on minimal Debian installations.
- [x] DIST-10 — Fetch locked crates before native builds.

Additional display regression reported on 2026-12-29.

- [x] UI-08 — Restore GTK window edges and sidebar controls on NVIDIA 390
  under X11. Verified on a GTX 460 with full desktop captures.

## Planned

**Sprint 6 — 2027-01-18 to 2027-01-24 — M4: strings.**

- [x] UI-06.2 — Externalize strings, one area per pull request:
  `bitter-core` and the launcher; the window and the sidebar; Preferences
  and dialogs; internal pages; automation messages a person sees.
  Done early, on 2026-12-24, in one pull request.
- [x] UI-06.4 — High contrast and scale. Done early, on 2026-12-24.

**Sprint 7 — 2027-01-25 to 2027-01-31 — M4: second language and audits.**

- [ ] UI-06.3 — Brazilian Portuguese.
- [x] UI-01.1 — Closing audit of navigation. Done early, on 2026-12-24.
- [x] UI-02.1 — Window contract and closing audit of tabs. Done early, on
  2026-12-24.
- [x] TEST-01.1 — Audit of bug-fix pull requests. Done early, on
  2026-12-16.
- [x] TEST-01.2 — Tests for the gaps. Done on 2026-12-16; evidence in
  `docs/completed-tasks.md` (TEST-01).
- [ ] Release 0.10.0. M4 review.

**Sprint 8 — 2027-02-01 to 2027-02-07 — M5: logs, response, updates.**

- [x] SEC-08.1 — Log audit. Verified locally 2026-12-28.
- [ ] SEC-08.2 — Logging policy.
- [ ] SEC-09.1 — Vulnerability procedure.
- [x] SEC-09.3 — Threat-model regression table. Verified locally 2026-12-28.
- [ ] OPS-03.1 — Watch the runtime and the engine.
- [ ] OPS-03.2 — Update cadence.
- [ ] OPS-05.1 — Link and command check.

**Sprint 9 — 2027-02-08 to 2027-02-14 — M5: incidents, compatibility,
candidate.**

- [x] OPS-04.1 — Diagnostics bundle. Verified locally 2026-12-28.
- [ ] OPS-04.2 — Rollback, run once.
- [ ] OPS-04.3 — Ownership.
- [ ] OPS-05.2 — Support and triage policy.
- [ ] SEC-09.2 — Drill of the vulnerability procedure.
- [x] UI-07.1 — Local compatibility fixtures. Verified locally 2026-12-28.
- [x] UI-07.2 — Unsupported APIs. Verified locally 2026-12-28.
- [x] SEC-05.1 — Device permission checklist. Verified locally 2026-12-28.
- [ ] DIST-04.1 — Per-desktop test.
- [ ] PRD-04.1 — Gates up to date.
- [ ] Release 0.11.0 as the candidate; PRD-04.2 — candidate run. M5
  review.

**Sprint 10 — 2027-02-15 to 2027-02-21 — M6: slice and record.**

- [x] DEV-03.1 — Vertical slice with measurements. Done on 2026-12-16,
  ahead of its sprint (branch `dev/dev-03-slice-and-record`):
  `scripts/devtools-bench.py` and ADR 0002.
- [x] DEV-03.2 — Architecture record. Done on 2026-12-16 (same branch):
  `docs/adr/0002-developer-tools.md`.
- [x] DEV-03.3 — Design specification. Done on 2026-12-16, ahead of its
  sprint (branch `dev/dev-03-3-design-spec`): the section
  [Bitter DevTools](branding/README.md#bitter-devtools) of the brand book.
- [x] DEV-08.1 — Panel frame. Done on 2026-12-16, ahead of its sprint
  (branch `dev/dev-08-1-panel-frame`): the browser test
  `the_panels_dock_and_keep_their_tab_and_size_after_a_restart`.

**Sprint 11 — 2027-02-22 to 2027-02-28 — M6: Console.**

- [x] DEV-04.1, DEV-04.2, DEV-04.5 — List, filters, copy and save. Done
  on 2026-12-16, ahead of its sprint (branch `dev/dev-04-console-list`):
  the browser tests of `window::console_panel`.
- [x] DEV-04.3, DEV-04.4 — Input and errors. Done on 2026-12-16, ahead
  of its sprint (branch `dev/dev-04-console-input`): the browser tests
  `the_input_line_runs_commands_and_shows_objects_as_a_tree` and
  `errors_show_their_stack_and_open_the_web_inspector`.
- [x] DEV-04.6 — Tests of the whole panel. Done on 2026-12-16, ahead of
  its sprint (branch `dev/dev-04-console-input`): the browser tests of
  `window::console_panel`, with
  `clearing_browsing_data_empties_the_open_panels`.

**Sprints 12 and 13 — 2027-03-01 to 2027-03-14 — M6: Network.**

- [x] DEV-05.1, DEV-05.2, DEV-05.6 — List, filters, summary. Done on
  2026-12-16, ahead of its sprint (branch `dev/dev-05-network-list`): the
  browser tests of `window::panels::network`.
- [x] DEV-05.3, DEV-05.4, DEV-05.5 — Details, export, controls. Done on
  2026-12-16, ahead of its sprint (branch `dev/dev-05-network-details`):
  `details_show_headers_parameters_bodies_and_timing` and
  `the_panel_sets_the_window_network_conditions` in
  `window::panels::network`.
- [x] DEV-05.7 — Tests of the whole panel. Done on 2026-12-16: the browser
  tests of `window::panels::network`, with
  `a_service_worker_and_what_the_engine_reports`.
- [ ] Release 0.12.0. M6 review with the closed-panel measurement.

**Sprints 14 and 15 — 2027-03-15 to 2027-03-28 — M7: Storage and polish.**

- [x] DEV-06.1 to DEV-06.3 — Storage panel. Done on 2026-12-16: the
  three browser tests of `window::storage_panel::tests`.
- [ ] DEV-08.2, DEV-08.3 — Commands, shortcuts and keyboard. DEV-08.2
  done on 2026-12-16, ahead of its sprint (branch
  `dev/dev-08-2-panel-commands`); DEV-08.3 open.
- [ ] DEV-08.4, DEV-08.5 — Screen reader and look.
- [ ] DEV-09.1 — Smoke, soak and measurements.
- [ ] DEV-10.1 — Guide.
- [ ] Release 0.13.0. M7 review.

**M8 — DevTools extensions, dates to be assigned.**

- [x] DEV-11.1 — Grid and Flexbox layout map. 2026-12-17: `layout_map_tracks_grid_spans_and_reversed_flex_items` and guide captures.
- [x] DEV-11.2 — Persistent overlay. 2026-12-17: `overlay_follows_layout_without_touching_the_document` and guide captures.
- [x] DEV-11.3 — DOM editing. 2026-12-17: `dom_edits_keep_selection_and_undo_the_same_nodes`.
- [x] DEV-12.1 — Cascade. 2026-12-17: `rule_toggle_restores_priority_and_parent_values`.
- [x] DEV-12.2 — Color editor. 2026-12-17: `color_editor_samples_visible_page_and_keeps_alpha`.
- [ ] DEV-12.3, DEV-13, DEV-14 — States, devices and requests.
- [x] DEV-16.1 — IndexedDB. 2026-12-18, `indexed_pages_are_bounded_and_reset_on_navigation`.
- [x] DEV-16.2 — Cache and worker inspection. Verified locally 2026-12-28.
- [x] DEV-17.2 — Engine capabilities. Verified locally 2026-12-28.
- [ ] DEV-15, DEV-17.1 and DEV-18 — Changes, performance and traces.
- [ ] DEV-19 and DEV-20 — Test generation and MCP diagnostics.

## Finished

**Sprint 1 — 2026-12-14 to 2026-12-20 — M2: the sandbox, observed.**

Goal: know, with a script that proves it, which sandbox layers confine the
browser on the development machine and in every native package.

- [x] SEC-01.1 — Spike and `scripts/sandbox-probe.py` on the development
  build. Done on 2026-12-12 (branch `sec/sec-01-sandbox`).
- [x] SEC-01.2 — Hostile local page: browser test and smoke scenario.
  Done on 2026-12-12 (same branch).
- [x] SEC-01.3 — The probe in the *Packages* workflow for every native
  package. Done on 2026-12-15 in pull request #151: all eleven *sandbox*
  jobs passed (https://github.com/bernardopg/bitter-browser/actions/runs/49677012022).
- [x] SEC-01.6 — What the browser does when the sandbox cannot start.
  Done on 2026-12-12 (same branch), with the two fixes the probe led to:
  the variables that loosen the sandbox are dropped, and web processes no
  longer get the whole cache directory.
- [x] DOC-01.1 — One support matrix. Done on 2026-12-16 (branch
  `doc/doc-01-contracts`): `docs/support.md` revision 2, the roadmap and
  `docs/distribution.md` agree.
- [x] Release 0.9.1 — [published](https://github.com/bernardopg/bitter-browser/releases/tag/v0.9.1) on 2026-12-16 (#152).
- [x] Release 0.9.2 — [published](https://github.com/bernardopg/bitter-browser/releases/tag/v0.9.2) on 2026-12-17 (#201).
- [x] DIST-06.1 — Verify the upgrade from 0.9.0 in the release workflow. Done on 2026-12-18: the [0.9.3 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/50395900536) upgraded 0.9.0 with `apt` on Debian 13 and Ubuntu 26.04 and with `dnf` on Fedora 44.
- [x] UI-02.2 — Sidebar, profile photo and in-window command palette (owner request, 2026-12-18).
- [x] UI-06.1 — Start the language selector and catalog integration (owner request, 2026-12-18). Done on 2026-12-18 in pull request #202: `scripts/check-installed-locale.py` on the installed `.deb` in CI.

**Sprint 2 — 2026-12-21 to 2026-12-27 — M2: Flatpak, displays, transport.**

- [x] SEC-01.4 — The probe on the installed Flatpak; permissions with
  reasons. Done on 2026-12-16; evidence in `TASKS.md`.
- [x] SEC-01.5 — X11, Wayland and Broadway. Done on 2026-12-15
  (branch `sec/sec-01-5-displays`): every layer on each, in CI.
- [x] SEC-01.7 — `docs/sandbox.md`, support contract and threat model.
- [x] SEC-04.1 — Trusted test authority. Done on 2026-12-16 (branch
  `sec/sec-04-tls-and-mixed-content`): `scripts/test-authority.sh` and the
  smoke scenario `trusted_authority`.
- [x] SEC-04.2 — Invalid certificates. Done on 2026-12-16 (same branch):
  `window::tls_tests`, the reason on the blocking page.
- [x] SEC-04.3 — Mixed content. Done on 2026-12-16 (same branch):
  `window::tls_tests::mixed_content_on_a_secure_page`.
- [x] SEC-04.4 — Downgrades. Done on 2026-12-16 (same branch):
  `window::tls_tests::a_secure_page_that_redirects_to_plain_http`.
- [x] SEC-10.1 — HTTPS-only mode before the first request (added on
  2026-12-16, see the decision log of the roadmap). Done on 2026-12-16
  (branch `sec/https-only-first-request`): `window::https_only_tests`.
- [x] DOC-01.2 — Threat model up to date. Done early, on 2026-12-16
  (branch `doc/doc-01-contracts`).
- [x] DOC-01.3 — Architecture. Done early, on 2026-12-16 (branch
  `doc/doc-01-contracts`).
- [x] DOC-01.4 — Drafts marked. Done early, on 2026-12-16 (branch
  `doc/doc-01-contracts`).
- [x] Release 0.9.3 — [published](https://github.com/bernardopg/bitter-browser/releases/tag/v0.9.3) on 2026-12-18 (#202), ahead of its sprint. M2 review: every exit criterion has its evidence; see [MILESTONES.md](MILESTONES.md#m2--security-boundaries).

**Sprint 3 — 2026-12-28 to 2027-01-03, started early on 2026-12-22 — M3:
drive the Flatpak, keep the profile on upgrade.**

Goal: know, from checks on the installed package, that the Flatpak browses,
keeps private data private and moves files through the portal, and that an
upgrade keeps a person's data.

- [x] TEST-07.1 — Smoke scenarios against the installed Flatpak. Done on
  2026-12-22: `daily-smoke.py --flatpak` in the *Flatpak bundle* jobs.
- [x] OPS-01.1 — Upgrade from the previous release (from Sprint 4, by the
  owner's decision of 2026-12-22). Done on 2026-12-22: the upgrade jobs and
  steps of *Packages*.
- [x] SEC-07.1 — Private tabs and clearing on the Flatpak. Done on
  2026-12-22: `data_on_disk` in the *Flatpak bundle* jobs.
- [x] TEST-07.2 — A portal backend in the test session. Done on
  2026-12-22: `portal_file_chooser` in the *Flatpak bundle* jobs.
- [x] UI-03.1 — Downloads and uploads through the portal. Done on
  2026-12-22: `portal_downloads` and `portal_file_chooser` in the *Flatpak
  bundle* jobs.
- [x] NET-01.1 — Proxy on the Flatpak. Done on 2026-12-22: `proxy_modes`
  in the *Flatpak bundle* jobs.

**Sprint 4 — 2027-01-04 to 2027-01-10, started early on 2026-12-22 — M3:
uninstall, targets.**

- [x] OPS-01.2 — Uninstall. Done on 2026-12-22: the *Verify* and *Flatpak
  bundle* jobs of *Packages*.
- [x] OPS-01.3 — Provenance and a build with the network off. Done on
  2026-12-22: the *Flatpak bundle* jobs of *Packages*. Closes OPS-01.
- [x] SEC-07.2 — What clearing leaves. Done on 2026-12-22:
  `clearing_leaves_no_site_on_disk` and `data_on_disk`. Closes SEC-07.
- [x] NET-01.2 — System proxy. Done on 2026-12-22: `system_proxy` in the
  smoke test, native and on the Flatpak. Closes NET-01.
- [x] TEST-07.3 — Headless Flatpak. Done on 2026-12-22: the published bundle
  in the *Flatpak bundle* jobs of *Packages*. Closes TEST-07.
- [x] DIST-06.2 — openSUSE. Done on 2026-12-22: the *zypper-update* job of
  *Packages*, and the RPM on Tumbleweed.
- [x] DIST-07.1 — Arch Linux ARM. Done on 2026-12-22: the *Arch Linux ARM
  packages* job of *Packages*. Closes DIST-07.
- [x] DIST-06.3 — Flatpak repository. Done on 2026-12-22: the *Flatpak
  bundle* jobs of *Packages*. Closes DIST-06.
- [x] UI-07.4 — Drop-down lists in the site's colors (owner request). Done
  on 2026-12-22: `a_list_the_page_colors_is_drawn_in_its_colors`.
- [x] DEV-08.6 — Elements shows the whole document (owner request). Done on
  2026-12-22: `elements_shows_the_whole_document_and_keeps_its_branches`.
- [x] DEV-08.7 — Every panel on real sites (owner request). Done on
  2026-12-22: a review on 16 sites and the tests its task names.
- [x] OPS-06.1 — Faster checks (owner request). Done on 2026-12-22: the
  measured runs in its task. Closes OPS-06.
- [x] DEV-08.8 — What the review of the panels left (owner request). Done on
  2026-12-22: the tests its task names.
- [x] SEC-08.3 — A removed profile stays removed (owner request). Done on
  2026-12-22: the test its task names.
- [x] Release 0.9.4. M3 review. Done on 2026-12-22 (#229): every exit
  criterion of M3 has its evidence, named in `MILESTONES.md`.

## Sprint review

At the end of a sprint, in one pull request:

1. Move unfinished lines to the next sprint.
2. Move the sprint to *Finished* and promote the next one to *Current
   sprint*.
3. Add a line to the log.
4. At the end of a milestone: check every exit criterion in
   `MILESTONES.md`, set its state, and follow the release procedure of
   [docs/ci-release.md](docs/ci-release.md).

## Log

Newest first: what a sprint finished, what moved and why.

| Sprint | Dates | Finished | Moved, and why |
| --- | --- | --- | --- |
| 4 | 2026-12-22 | Every line, on the day the sprint started: OPS-01.2, OPS-01.3, SEC-07.2, NET-01.2, TEST-07.3, DIST-06.2, DIST-07.1, DIST-06.3 and release 0.9.4, and six owner requests: UI-07.4, DEV-08.6 to DEV-08.8, OPS-06.1 and SEC-08.3. M3 closed. Sprint 5 starts early. | The Flatpak bundles of 0.9.4 do not install on a system without the browser; #231 fixes that for the next release. The AUR still has 0.9.3, because its job waits for every install check. |
| 3 | 2026-12-22 | Every line, on the day the sprint started: TEST-07.1, OPS-01.1, SEC-07.1, TEST-07.2, UI-03.1 and NET-01.1 (#205 to #213). UI-03 is closed. Sprint 4 starts early. | — |
| 2 | 2026-12-22 | Every line, all ahead of its sprint: SEC-01.4, SEC-01.5, SEC-01.7, SEC-04, SEC-10.1, DOC-01 and release 0.9.3. Sprint 3 starts early. | OPS-01.1 moves from Sprint 4 to Sprint 3, and SEC-07.1 goes before TEST-07.2, by the owner's decision ([decision log](ROADMAP.md#decision-log)). |
| 1 | 2026-12-18 | Pull request #202 merged UI-02.2, UI-06.1, SEC-01.7, breakpoints, stepping, profiling and IndexedDB in Bitter DevTools, and release 0.9.3. DIST-06.1 closed with the release workflow. M2 is closed. | UI-02.2, UI-06.1 and the DevTools debugger added to this sprint by the owner. SEC-01.7 and release 0.9.3 finished ahead of Sprint 2. One pull request held all of it, by the owner's decision. |
| 1 | 2026-12-17 | Pull requests #192 to #200 merged Bitter DevTools in the dock, DEV-08.5, DEV-10.1's guide and DEV-11.1 to DEV-12.2. | Release 0.9.2 added to this sprint by the owner; M2 moves to 0.9.3 and M3 to 0.9.4. |
| — | 2026-12-16 | DEV-03.3 of Sprint 10, ahead of its sprint: the design specification of the panels in the brand book; DEV-03 is closed (branch `dev/dev-03-3-design-spec`). | — |
| — | 2026-12-16 | DEV-03.1 and DEV-03.2 of Sprint 10, ahead of their sprint: the measurements of the panels and ADR 0002 (branch `dev/dev-03-slice-and-record`). | — |
| 1 | 2026-12-15 | Pull request #151 merged the branches of AGT-08, AGT-11, AGT-14, TEST-07.3, the MCP debugger and the first Bitter DevTools panels with SEC-01. | Release 0.9.1 added to this sprint by the owner; M2 moves to 0.9.2 and M3 to 0.9.3. |
| — | 2026-12-12 | Plan rewritten. Sprints 1 to 3 of the earlier plan (DEV-02, hosted inspector) had closed with v0.9.0 on 2026-12-11, before their window. | Sprints 4 to 12 of the earlier plan (native developer tools) became M6 and M7, after the P0 work. |
