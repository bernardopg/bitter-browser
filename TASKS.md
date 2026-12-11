# Production readiness roadmap

This is the tracked roadmap for bringing the current experimental Linux browser to an explicitly defined production release. Unchecked items are work to do, not promises of existing functionality; their status lines describe what already exists. Use GitHub issues for discussion and assignment; link issues and PRs to the stable task IDs below. A task is complete only when its acceptance evidence is linked from the issue or PR. Split large tasks into smaller issues as needed; do not treat this file as an automatically synchronized issue tracker.

## Release baseline (v0.9.0, 2026-12-11)

Status lines under each task say what exists today and what is still missing.
`[x]` marks tasks whose acceptance work is implemented and tested, with the
evidence in the linked pull requests. Everything else stays open, even when
most of it works, until its remaining gaps are closed.

| Area | State |
| --- | --- |
| Browsing | Profiles, tabs in two workspaces with folders that can be customized and pinned, quick-access pins, a split view, a memory saver that unloads idle tabs, layout densities with a sidebar and a toolbar that hide (Zen Mode), private tabs, session restore, address suggestions, find, zoom per site, full screen, downloads and uploads, pop-ups as tabs with `window.opener`, context menu, a Web Inspector docked in the tab or in its own window, keyboard shortcuts that can be changed, a New Tab page of the person's own sites, printing. |
| Privacy and security | Per-site permissions, ad and tracker blocking (built-in list, EasyList, EasyPrivacy), HTTPS-only mode, tracking prevention, third-party cookie policy, permission expiry, a written navigation policy, clearing browsing data. No independent security review yet. |
| Data | Profiles with SQLCipher-encrypted databases (history, bookmarks, settings, session, site settings, zoom and download records), keys in the system keyring or behind a password, locked XDG directories, versioned migrations, and a checked move of the plain files of earlier versions. Website data kept by WebKit is separate per profile and not encrypted. |
| Packaging | Offline Flatpak, Debian and RPM packages and a portable archive for x86-64 and aarch64, a signed pacman repository and three AUR packages. The release workflow installs the native packages on the distribution images of both architectures. Releases include signed tags, SBOMs, checksums and provenance attestations. Signed APT and RPM repositories on the project site carry every release since 2026-12-11; the packages add them from 0.9.0 on. |
| Verification | v0.9.0 passed 525 automated tests and reached 91.90% line coverage. The suite includes browser tests on temporary profiles. CI enforces a coverage floor per crate and runs a separate Xvfb smoke test against loopback fixtures. |
| Automation | Complete for scripts and AI agents (AGT-01 to AGT-14): a control socket with a documented protocol, `bitter-cli agent` with one command per tool, an MCP server over standard input and output and over HTTP, and a headless mode, in profiles kept apart from the person's. Page reading, real input, dialogs, downloads, console, network, screenshots, PDF, traces, emulation, performance, named sessions, storage state and consent in the window (`attach`). What the engine does not allow is in the [limits](docs/agents.md#limits). |
| Not started | Engine and sandbox review (SEC-01), independent reviews of the threat model and the navigation policy, screen-reader review and localization, private windows, extensions decision. |

Scope is Linux x86-64 and aarch64, Wayland and X11, and the documented
install channels. No production readiness or security audit is implied.

Details: [Profiles and local data](docs/profile.md),
[Daily browsing](docs/daily-browsing.md), [Automation](docs/agents.md),
[CI and releases](docs/ci-release.md). The same guides are on the website
under <https://browser.bebitterbebetter.com.br/docs/>.

### Recommended next work

0. DIST-04 and DIST-07: the five desktop-session checks of the default
   browser and Arch packages for aarch64. Distribution stays first (owner
   decision, 2026-11-24).
0. DEV-02: the hosted Web Inspector, for 0.9.0 (owner decision,
   2026-12-11). The native developer tools (DEV-03 to DEV-10) follow after
   0.9.0; see [Developer tools](#p1--developer-tools-hosted-inspector-and-bitter-devtools).
1. PRD-02 and PRD-04: an independent review of the threat model and a run
   of the release gates on a candidate; without them none of the P0 gates
   can be signed off.
2. TEST-03 with SEC-04 and SEC-05: a disposable local CA, invalid
   certificates, mixed content, and permission denial and origin changes in
   the smoke test.
3. NET-02 is done: filter list updates are tested against a loopback
   server. Keep the remaining coverage behavior-driven.
4. UI-06: keyboard and screen reader review of the new bars, panels and
   pages, and externalized strings.
5. UI-07: a compatibility matrix with sign-in pop-ups, video calls and media
   sites, now that the platform features exist.
6. Automation follow-ups, now that AGT-01 to AGT-19 are done and the
   limits of WebKitGTK were worked around one by one (December 2026,
   pull requests #113 to #130). What is left, each described under
   [Limits](docs/agents.md#limits):
   - Input in a person's window is made by script (`event.isTrusted` is
     false), and a window let in with `attach` has no real input, no
     network rules for the engine's own requests and no grants. Both
     follow from driving a window on the person's own display.
   - A mocked document's `location` still says `bitter-mock:`, and a site
     with a strict `connect-src` can refuse a mocked answer.
   - No CPU profile, flame chart, CPU throttling or heap snapshot: WebKit
     gives no equivalent.
   - A drag by script stays inside one document (real input crosses
     frames); throttling slows connections, not single requests on a
     kept-open connection.
   - Headless mode without Xvfb (Broadway) has no real input.
   - A run of the published Flatpak package headless, and reaching a
     browser inside Flatpak from a program outside it.
   - Tests that fail only on a loaded machine or CI runner. A full
     `bitter-ui` test run kept every page's web process: 177 processes
     and about 11 GB at once. Since #133 fixtures end them (60 processes,
     3.3 GB), and views created outside the fixtures still keep theirs.

## P0 — Linux distribution (priority)

Decided on 2026-11-24 as the top priority. Details and status:
[Distribution and desktop integration](docs/distribution.md).

- [x] **DIST-01 — Native packages and AUR.** `.deb`, `.rpm`, portable `.tar.xz` with installer, AUR `bitter-browser`, `bitter-browser-bin` and `bitter-browser-git`, built from the source archive and installed on Debian, Ubuntu, Mint, Fedora, Arch and openSUSE in CI. Depends: OPS-02.
  *Status:* The [v0.7.0 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/46318867404) passed the install matrix and the AUR publication for [#68](https://github.com/bernardopg/bitter-browser/pull/68). All three AUR recipes were confirmed on 2026-12-05.
- [x] **DIST-02 — Signed pacman repository.** Serve `[bitter-browser]` from the latest release, signed with the *Bitter Browser Packages* key; verify the documented setup in CI after each release. Depends: DIST-01.
  *Status:* The [v0.7.0 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/46318867404) passed the published repository check. A clean Arch container installed v0.7.0 with both database and package signatures required on 2026-12-05.
- [x] **DIST-03 — One-line installer.** `curl -fsSL https://browser.bebitterbebetter.com.br/install.sh | sh` with checksum verification, per-distribution method, uninstall and dry run. Depends: DIST-01, DIST-08.
  *Status:* The [v0.7.0 release workflow](https://github.com/bernardopg/bitter-browser/actions/runs/46318867404) installed from the published script. The live site returned the identical script on 2026-12-05. Verification now also covers dry run and uninstall for native and portable methods.
- [ ] **DIST-04 — Desktop integration and default browser.** Desktop file, icons in every size, metainfo, Xfce helper, Debian alternatives, and a Preferences action that makes the browser the default on GNOME, KDE Plasma, Xfce, Cinnamon and MATE. Depends: none.
  *Status:* Packages ship the desktop integration. An isolated real GIO test covers default registration for HTTP, HTTPS, HTML and XHTML, including preservation of unrelated associations. The five desktop-session checks remain open.
- [ ] **DIST-05 — Flathub (owner, postponed).** The owner writes the Flathub manifest by hand and submits it (Flathub forbids AI-written manifests and AI-opened submissions), discloses AI use, then verifies the app ID with the token on `browser.bebitterbebetter.com.br`. Depends: DIST-04, a release without known Flatpak bugs.
  *Status:* Postponed by the owner on 2026-11-25. Upstream metadata, app ID, domain and the step-by-step guide ([docs/flathub.md](docs/flathub.md)) are ready.
- [ ] **DIST-06 — APT, DNF and openSUSE repositories.** Automatic updates for `.deb` and `.rpm` users through COPR, the openSUSE Build Service or signed repositories on the project site. Depends: DIST-01.
  *Status:* Signed [APT and RPM repositories](docs/distribution.md#apt-and-rpm-repositories) are live at `browser.bebitterbebetter.com.br/packages/` with v0.8.0, signed with the *Bitter Browser Repositories* key; the *Repositories* workflow publishes each release and installs from them on Debian, Ubuntu and Fedora (#142). The `.deb` and `.rpm` add the repositories from 0.9.0 on, and the installer adds the pacman repository. v0.9.0 is the first release whose packages add them. Open: checking an update from 0.9.0 to the next release through `apt` and `dnf`, and openSUSE, which has no repository file in the RPM yet.
- [ ] **DIST-07 — AppImage and aarch64.** An AppImage that keeps WebKit's bubblewrap sandbox (private mount namespace for the helper path, AppArmor on Ubuntu 24.04+), and arm64 builds of every format on GitHub's arm64 runners. Depends: DIST-01.
  *Status:* [Native ARM jobs](docs/distribution.md#aarch64-packaging) build Debian, RPM, portable and Flatpak packages on hosted ARM runners and install them on Debian, Ubuntu, Fedora and openSUSE on every pull request; v0.8.0 is the first release with them. Arch ARM packaging and an AppImage that preserves the sandbox remain open.
- [ ] **DIST-08 — Project website.** `browser.bebitterbebetter.com.br` with the brand, downloads, `install.sh` redirect and the Flathub verification file; keep the owner's main site deploy from deleting it. Depends: BRAND-01.
  *Status:* Live since 2026-11-24 (`site/`, *Website* workflow): landing page, install commands, `install.sh` redirect, brand page with media kit and brand book PDF, no third-party requests. Since v0.8.0 the usage guides of `docs/` are published under `/docs/`, written from the Markdown files by `scripts/build-site-docs.py` at each deploy. BeBitter's deploy must exclude `public_html/browser` (bernardopg/BeBitter#159).
- [x] **BRAND-01 — Visual identity.** Logo, icon set, typography, palette, slogan and media kit applied to the app icon, metainfo branding colors, README and website. Depends: none.
  *Status:* [Brand book](branding/README.md); every asset is generated by `branding/build.py`. The GitHub social preview image must be uploaded by hand in the repository settings.

## P0 — Define the product and release gates

- [x] **PRD-01 — Product contract.** Decide target users, supported Linux distributions/architectures, display servers, WebKitGTK minimum and update policy, accessibility targets, privacy defaults, and explicitly unsupported features. Publish a versioned support matrix and release criteria. Depends: none.
  *Status:* Policy revision 1 is published in [Release and support contract](docs/support.md).
- [ ] **PRD-02 — Threat model.** Map untrusted pages, extensions if supported, internal pages, native processes, profiles and filesystem; document trust boundaries, attackers, security assumptions, abuse cases and residual risk. Have it independently reviewed. Depends: PRD-01.
  *Status:* [Scope revision 1](docs/threat-model.md) records boundaries, threats and verification. Independent review remains open.
- [x] **PRD-03 — Inventory and ownership.** Audit each workspace crate, dependency, runtime, data store and UI entry point; identify owner/maintainer and choose implement, defer or remove for every placeholder. Ensure claims in README and settings match actual capabilities. Depends: PRD-01.
  *Status:* [Component inventory](docs/components.md) records maintainers, runtime and storage owners, entry points and decisions about deferred components.
- [ ] **PRD-04 — Quality gates.** Define measurable security, functional, compatibility, accessibility, performance, recovery and support gates; include test environments, evidence, sign-off owner and explicit release blocker policy. No gate may be satisfied solely by a coverage percentage. Depends: PRD-01, PRD-02.
  *Status:* The [production release gates](docs/release-gates.md) define evidence and release blocking criteria. Candidate execution and independent sign-off remain open.

## P0 — Browser security and privacy

- [ ] **SEC-01 — Engine and sandbox review.** Verify WebKitGTK process isolation and sandbox behavior on every supported packaging/display configuration; document actual runtime permissions and test a hostile local page against filesystem/network boundaries. Fix or block configurations that violate PRD-02. Depends: PRD-02.
  *Status:* Not started. WebKit runs its default web process sandbox; no review per packaging and display configuration.
- [ ] **SEC-02 — Navigation and origin policy.** Specify and enforce scheme allowlists, external protocol handling, new windows/popups, redirects and downloads; regression-test malformed URLs, `file:`, custom schemes and dangerous navigation paths. Depends: PRD-02.
  *Status:* Partial. The [navigation policy](docs/navigation-policy.md) is written and enforced: typed and external addresses accept only `http`, `https` and `file` (#8); a page cannot navigate to `file:` or `bitter:` addresses, malformed and script-like schemes are refused, and other schemes (`mailto:`, `tel:`) ask first and need a click; pages cannot open windows without a user gesture (#15); downloads use safe names (#10). A unit suite covers malformed addresses and a browser test runs a hostile page. Missing: an independent review of the policy.
- [x] **SEC-03 — Internal pages.** Audit `bitter://` and `load_html` origins, data-to-HTML escaping, links, CSP and privilege boundaries; run isolated browser regressions with hostile titles/URLs and show that web pages cannot access privileged resources. Depends: SEC-02.
  *Status:* Internal pages escape titles and addresses, carry a Content Security Policy without network, frame, form or `<base>` access, and are reachable from internal pages only. Unit tests check the policy on every page; browser tests show that stored titles with markup do not run and that a web page cannot trigger the delete and edit actions of History and Bookmarks (#8, #14).
- [ ] **SEC-04 — TLS and transport.** Verify certificate error handling, mixed content, HTTPS-only behavior and redirect downgrade handling; never silently bypass certificate errors. Test with disposable local CA and invalid certificates. Depends: PRD-02.
  *Status:* Partial. Certificate failures show a blocking page with no bypass (#8). HTTPS-only mode upgrades pages and handles redirect downgrades, unit-tested and checked against real sites (#15). The smoke test rejects an untrusted loopback certificate on navigation and retry, then loads a healthy page. Missing: a trusted local CA and mixed content verification.

- [ ] **SEC-05 — Permissions and device access.** Define explicit per-origin consent, persistence, revocation and safe defaults for location, camera, microphone, clipboard, notifications and related WebKit requests; test denial, expiry and origin changes. Depends: PRD-02.
  *Status:* Partial. Per-origin consent bar, persistence, revocation from the address bar and preferences, device lists only for allowed sites, screen sharing never remembered (#15); the smoke test grants and remembers notifications, a stored denial and independent decisions across ports. Expiry: an unused "Allow" for location, camera, microphone or the clipboard is forgotten after 90 days, each use renews it, and Preferences shows the days left; blocks and notification answers are kept. Missing: camera and microphone on real devices.
- [x] **SEC-06 — Privacy controls.** Implement and test settings actually offered to users, including cookie/storage policy, tracker/ad blocking and HTTPS-only mode; otherwise remove or clearly mark controls as unavailable. Prove blocking behavior against deterministic local fixtures, not just configuration flags. Depends: PRD-03, SEC-02.
  *Status:* Content blocking, HTTPS-only, tracking prevention and third-party cookie settings work; element hiding is proven against a local fixture (#15). The smoke test checks network blocking and site exceptions on loopback. A browser test proves the cookie policy with two loopback sites: a third-party cookie is stored only when the preference allows it, and first-party cookies are kept in both modes.
- [ ] **SEC-07 — Private profiles and data clearing.** Define private-session isolation and lifecycle, storage/cookie/cache/history clearing and user-visible scope; test persistence, restart and isolation on both supported installation methods. Depends: DATA-01.
  *Status:* Partial. Clearing history, cookies and site data, cache and downloads by time range, with a smoke test for history and cookies (#15). WebKitGTK cannot select cookies by age, so ranged clears remove the cookies of sites visited in the range. Private tabs use a separate ephemeral engine session discarded with the last private tab, and keep no history, session entry, zoom level, permission answer or saved download record; browser tests and the smoke test cover isolation, restart and the cookie jars ([Daily browsing](docs/daily-browsing.md#private-tabs)). Missing: a check on the Flatpak installation, and private windows. Profiles are separate: each has its own encrypted databases and its own website data directories.
- [ ] **SEC-08 — Secrets, telemetry and logging.** Define data collection policy; avoid collecting credentials or browsing history in logs/crash reports; protect any stored secrets using an appropriate OS secret service, with denial/unavailable behavior tested. No production telemetry without an explicit user-facing policy. Depends: PRD-02.
  *Status:* Partial. No product telemetry is implemented; `docs/security-logging.md` is a draft policy grounded in current code behavior. Missing: a formal log redaction/audit pass, user-facing policy/consent if telemetry is ever added, and secret-service design/tests for any future stored secrets. Stored browser data is encrypted per profile with SQLCipher; the key is kept in the OS Secret Service, derived from a password, or (by explicit choice) in a key file, with the unavailable, locked and lost-key cases tested ([Profiles and local data](docs/profile.md#encryption)). Keys never reach logs.
- [ ] **SEC-09 — Security verification and response.** Establish supported-version, vulnerability disclosure, triage, fix and coordinated-release procedures; perform dependency audit, focused independent security review and threat-model regression before release. Track findings through closure. Depends: SEC-01–08.
  *Status:* Partial. Private vulnerability reporting, `cargo audit`, CodeQL and dependency review run in CI (#5). No release triage procedure or independent review.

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
  *Status:* [Backup, export and import](docs/backup.md): bookmarks as a Netscape HTML file and a versioned JSON backup of bookmarks and history, from Preferences. Imports are validated, size-capped (32 MiB, 100,000 records per list), transactional and confirmed by the user first; existing bookmarks are kept and history is merged. Unit tests cover hostile, oversized and malformed input; a browser test covers the round trip between two profiles.
- [x] **REL-01 — Failure handling.** Replace silent degraded states with actionable UI, preserve data on failure, handle web-process crashes and restart/recovery, and test offline, process termination and storage failures. Depends: DATA-01–03.
  *Status:* Partial. Web process crashes, network and certificate failures show recovery pages; storage failures show actionable toasts (#8, #10). A page that fails while offline says so and reloads when the connection returns. Browser tests cover the crash and reload, the offline retry, a profile directory that cannot be written and a full disk: with the history, bookmark and session databases unable to grow, each failed write shows its toast, the page and the data saved before stay intact, and writes succeed again once there is space.

## P0 — Core browsing behavior

- [ ] **UI-01 — Navigation correctness.** Test address/search interpretation, back/forward/reload, redirects, page title/URL updates, loading errors and HTTP error pages; implement predictable focus, state and cancellation behavior. Depends: SEC-02.
  *Status:* Partial. Address and search interpretation, back, forward, reload, stop, redirects, error pages and focus are implemented and covered by unit and smoke tests (#8, #10). [Daily browsing](docs/daily-browsing.md) specifies focus and cancellation. The smoke test checks restoring the active address when the draft has no suggestions.
- [ ] **UI-02 — Tabs, windows and workspaces.** Specify ownership and lifecycle; implement and test close-last-tab, reorder, background tabs, new window, popup, workspace switch and keyboard behavior without losing state. Depends: PRD-01.
  *Status:* Partial. Workspaces, reorder, background tabs, close-last-tab, reopen and pop-ups as related tabs, with smoke tests (#8, #15). The browser has a single window. The smoke test covers closing the last tab, reopening it in place and preserving the other workspace. Tabs can be duplicated, muted, moved to the other workspace and closed in bulk from a tab menu, and selected with Ctrl+1 to Ctrl+9; browser tests cover these, the tab limits and lazy session restore. Tabs can be grouped in sidebar folders per workspace and sites pinned to a quick-access grid; both are saved in the encrypted session and restored, with browser tests and a smoke scenario. Tabs can be unloaded to save memory, by hand or after an idle time the person chooses, and load again with their back and forward history; browser tests check that the engine view is freed, and that the tab on screen and pages with typed text stay loaded. Two tabs of a workspace can be shown side by side in a split view, from the tab menu or Ctrl+Alt+S, with the pane in use driving the toolbar; it is saved with the session, and browser tests cover the panes, closing and unloading its tabs, full screen and the restart path, with a smoke scenario for the keyboard, the pointer and the restart ([Daily browsing](docs/daily-browsing.md#split-view)).
  Quick-access pins support emoji, favicons and hostname initials. Tab folders support custom names, emoji and colors, pinning across restarts, and opening all tabs at once. Browser tests exercise the appearance dialogs and the encrypted restart path with ordinary tab restoration enabled and disabled.
  Layout preferences offer Comfortable, Compact and Ultra Compact densities, a sidebar and a toolbar that hide until the pointer reaches their window edge (together: Zen Mode, Ctrl+Alt+Z), and optional toolbar buttons. Unit tests cover the floating panels, browser tests cover the saved layout and Zen Mode, and [Daily browsing](docs/daily-browsing.md#layout-and-zen-mode) documents them.
- [ ] **UI-03 — Downloads and uploads.** Implement explicit destination selection, overwrite and cancellation handling, progress, failure reporting and safe file-opening behavior; test Flatpak portal paths and untrusted filenames. Depends: SEC-02, DATA-01.
  *Status:* Partial. Destination choice, unique names, overwrite protection, progress, cancel, failure reporting, a persistent list and uploads (#10, #14). Missing: tests under the Flatpak file chooser portal.
- [x] **UI-04 — Bookmarks and history.** Complete CRUD, search, delete/clear, escaping and error states; prove persistence and timestamp/FTS behavior on real temporary SQLite databases. Depends: DATA-02, SEC-03.
  *Status:* History and bookmarks with search and filters, clearing history, and deleting single entries from their own pages; only those pages can trigger deletion (#8, #14, #15, #30). The address bar star shows and toggles the bookmark of the current page. The Edit Bookmark dialog changes the title and the address, from the page (Ctrl+Shift+D) or from the Bookmarks list, without taking another bookmark's address. Bookmarks and history can be exported and imported. Browser tests cover hostile sources, the edit rules and the import round trip.
- [x] **UI-05 — Settings and browser identity.** Replace the placeholder settings page with accessible controls tied to effective persisted behavior; show security state and errors accurately, including unavailable controls. Depends: DATA-03, SEC-06.
  *Status:* Preferences in four pages tied to effective behavior, with save errors, a site panel showing connection state, and a display test (#8, #15).
- [ ] **UI-06 — Accessibility and localization.** Meet agreed keyboard-only, screen-reader, focus, high-contrast and scaling requirements; externalize strings and test at least the supported locales. Record manual and automated evidence. Depends: PRD-01.
  *Status:* The sidebar exposes named tab rows and close buttons and a busy state during loading. Every command has a main menu or palette entry, the tab menu opens from the keyboard (Menu or Shift+F10), keyboard focus is visible on tab rows, and a Keyboard Shortcuts dialog lists every shortcut from the same table that registers them. Screen-reader review, high contrast, scaling and localization remain open.
- [ ] **UI-07 — Web compatibility.** Establish representative local fixtures and a maintained real-site compatibility matrix, including forms, media, downloads, authentication flows and common web APIs. Test privacy/security controls and document unsupported APIs without collecting real credentials. Depends: PRD-04.
  *Status:* Partial. YouTube playback and Media Source codecs were checked by hand (#15). The [compatibility matrix](docs/web-compatibility.md) records local evidence and manual scenarios. The smoke test exercises form submission and a 303 redirect.

## P1 — Networking and optional product capabilities

- [ ] **NET-01 — Network ownership.** Define WebKit ownership of proxy, DNS, TLS and cookie behavior; implement only policies actually enforceable by the engine, document exceptions and test proxy/offline behavior. Depends: PRD-03, SEC-04.
  *Status:* Partial. WebKit owns networking. Preferences choose the system proxy settings, no proxy, or a manual `http`, `https` or `socks` proxy with exceptions, validated before use and without stored credentials; private tabs follow it. A browser test routes ordinary and private tabs through a loopback proxy and checks the exception list and "No proxy". DNS, TLS and cookie ownership stay with WebKit. Missing: verification on the Flatpak package and of system proxy settings on each desktop.
- [x] **NET-02 — Content blocking lifecycle.** If included in v1, integrate `bitter-adblock` with requests, define filter provenance, refresh, integrity, failure and resource limits; test rules and allowlists. Otherwise defer transparently and remove false UI claims. Depends: SEC-06.
  *Status:* Partial. `bitter-adblock` converts lists, the browser downloads them over HTTPS in an ephemeral session, validates the format, rejects lists over the 8 MiB size limit, keeps the previous lists on failure, caps rules at 150,000 and refreshes every four days, with a per-site exception (#15). The smoke test proves the cached list blocks requests and that a per-site exception can be enabled and revoked without affecting a different host. A unit test serves both lists from a loopback server: they are downloaded, saved and compiled, and their rule blocks a page's script; fresh lists are not fetched again; an error page, an oversized list and an unreachable site each fail the update while the saved lists keep blocking; and stale lists are fetched again, replacing the old rules. easylist.to publishes no signature, so integrity means the HTTPS transport, the format check and the size limit ([Daily browsing](docs/daily-browsing.md#privacy)).
- [x] **DEV-01 — Developer tools.** Decide whether to expose WebKit inspector or implement additional tools; gate access appropriately and test opening, closing and production defaults. Remove placeholder claims. Depends: PRD-03.
  *Status:* WebKit inspector behind F12, Ctrl+Shift+I, Ctrl+Shift+C (picker) and Inspect Element, on by default and switchable in preferences, docked in the tab or in the browser's own window (DEV-02), with a browser test and a smoke scenario. `bitter-devtools` is not used; native panels are DEV-03 to DEV-10.
- [x] **CLI-01 — Command-line contract.** Either implement documented URI, profile, help, version and error semantics or remove the placeholder from shipped packages. Test invalid arguments and running-instance handling. Depends: DATA-01, PRD-03.
  *Status:* The [single-profile launcher contract](docs/daily-browsing.md#command-line-and-default-browser) specifies file and URL inputs. The CI smoke verifies unknown-option rejection and handoff through the installed launcher to the running application.
- [ ] **EXT-01 — Extensions and credentials decision.** Explicitly decide support for extensions, password management, sync and account features; exclude them from v1 unless threat model, privacy design, consent and maintenance capacity are approved. Depends: PRD-01, PRD-02.
  *Status:* Not decided.

## P1 — Developer tools: hosted inspector and Bitter DevTools

Decided by the owner on 2026-12-11, after the review of the Web Inspector
in #143. That review found every panel of WebKit's inspector working, and
these limits of WebKitGTK 2.54 that the browser cannot change from outside:

- The inspector's page is WebKit's own (a `WebKitWebViewBase` without a
  user content manager): no style, font or string of it can be changed.
  Its form controls use the GTK font size, larger than the rest of it, and
  its strings follow the system language, while the browser is in English.
- The public API has no setter for the docked height, which goes back to
  its default each time the inspector closes, and no call to start the
  element picker (#143 hands the key press to the inspector instead).
- A `console.table` logged before the inspector opened shows an empty row.

Two layers answer this. **Layer 1** (DEV-02) hosts WebKit's inspector in
the browser's own dock and window, which the browser draws, sizes and
remembers. **Layer 2** (DEV-03 to DEV-10) adds native panels drawn with
GTK and libadwaita for the everyday tasks (console, network, storage,
page), built on what the automation layer already records; the Web
Inspector stays for the deep work (elements and styles, debugger,
timelines, layers).

### Roadmap

| Milestone | Release | Scope | Sprints | Target window |
| --- | --- | --- | --- | --- |
| **M1 — Hosted inspector** | 0.9.0 | DEV-02 | 1 to 3 | 2026-12-14 to 2027-01-03 |
| **M2 — DevTools foundation, Console and Network** | 0.10.0 | DEV-03 to DEV-05, DEV-08 (frame) | 4 to 8 | 2027-01-04 to 2027-02-07 |
| **M3 — Storage, Page and polish** | 0.11.0 | DEV-06, DEV-07, DEV-08 (rest), DEV-09, DEV-10 | 9 to 12 | 2027-02-08 to 2027-03-07 |

Sprints last one week. The windows are targets for planning, not promises:
a milestone ships when its acceptance evidence is linked, and a release is
not held for it. M2 starts only after 0.9.0 is out.

### Milestones and acceptance

- **M1 — Hosted inspector (0.9.0).** The Web Inspector opens in a dock that
  belongs to the browser, at the bottom or the side, with a handle in the
  browser's style, and keeps its size and side per profile across closing
  and restarts. Its own window has a libadwaita header bar, an English
  title naming the site, the app icon and a remembered size. F12,
  Ctrl+Shift+I and Ctrl+Shift+C keep working, also in split view, private
  tabs and Zen Mode. Browser tests, a smoke scenario and screenshots in
  light and dark are the evidence.
- **M2 — DevTools foundation, Console and Network (0.10.0).** An ADR fixes
  the architecture; a native DevTools panel shares the dock with the
  inspector; the Console and Network panels reach the acceptance listed
  under DEV-04 and DEV-05; with the panel closed, a page costs no more
  memory or time than before (measured).
- **M3 — Storage, Page and polish (0.11.0).** Storage and Page panels,
  keyboard and screen-reader review of every panel, documentation,
  screenshots, and the soak test with the panel open.

### Sprints

**Sprint 1 (2026-12-14 to 2026-12-20) — M1: spike and dock.**
- DEV-02.1 spike, recorded in the pull request: what the `attach`,
  `detach`, `open-window` and `closed` signals allow, whether the browser
  may parent `WebInspector::web_view()` itself, what the inspector's own
  dock buttons (bottom, side, window) emit, and whether its drag of the
  top edge still works in a dock of the browser. Decide between hosting
  the view and keeping WebKit's dock with the size restored; write the
  answer into DEV-02.
- DEV-02.2 the dock container (bottom).
- DEV-02.4 the profile record of size and side.

**Sprint 2 (2026-12-21 to 2026-12-27) — M1: side, window and lifecycle.**
- DEV-02.3 the side dock and switching between the two docks.
- DEV-02.5 the inspector window.
- DEV-02.6 lifecycle across tabs, split view, private tabs, unloading,
  web process crashes, full screen and Zen Mode.
- DEV-02.7 keyboard and commands.

**Sprint 3 (2026-12-28 to 2027-01-03) — M1: finish and verify.**
- DEV-02.8 the look in light and dark and in the three densities.
- DEV-02.9 tests and smoke scenario; DEV-02.10 documentation and
  screenshots; DEV-02.11 upstream reports. M1 review, then 0.9.0.

**Sprint 4 (2027-01-04 to 2027-01-10) — M2: architecture.**
- DEV-03 the ADR, the data sources and their cost, the privacy rules, the
  design specification of the panels.
- DEV-08.1 the panel frame in the dock: its tabs, the button that opens
  the Web Inspector, the commands and shortcuts.

**Sprints 5 and 6 (2027-01-11 to 2027-01-24) — M2: Console.**
- DEV-04.1 to DEV-04.6.

**Sprints 7 and 8 (2027-01-25 to 2027-02-07) — M2: Network.**
- DEV-05.1 to DEV-05.7. M2 review and measurements, then 0.10.0.

**Sprints 9 and 10 (2027-02-08 to 2027-02-21) — M3: Storage and Page.**
- DEV-06.1 to DEV-06.4; DEV-07.1 to DEV-07.5.

**Sprints 11 and 12 (2027-02-22 to 2027-03-07) — M3: polish and release.**
- DEV-08.2 to DEV-08.5, DEV-09, DEV-10. M3 review, then 0.11.0.

### Layer 1 — Hosted inspector

- [x] **DEV-02 — Host the Web Inspector in the browser's dock and window.** Depends: DEV-01, #143.
  *Status:* Done (M1). #145 hosts the inspector in a dock of each tab (a `GtkPaned`) under the page or beside it, keeps the side and the size in the profile document `inspector.json`, gives it the browser's own window, and adds the lifecycle rules and the *Move Inspector to the Other Side* command, with a browser test, a smoke scenario and the guide. Since #143, Ctrl+Shift+C starts the picker and every window's X11 class matches the desktop file. DEV-02.8: the dock was reviewed in Comfortable, Compact and Ultra Compact, light and dark (a hairline, no double borders), and the product screenshots now include it (`devtools-dark`, on the website, the README and the metainfo). DEV-02.11: the four reports are drafted with reduced cases in [docs/upstream/webkit-inspector.md](docs/upstream/webkit-inspector.md) for the owner to file.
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
  - **DEV-02.10 — Documentation.** The *Web Inspector* section of [Daily browsing](docs/daily-browsing.md), the changelog, the product screenshots with the dock, and DEV-01's status. *Done when* the docs match the behavior and the website shows them.
  - **DEV-02.11 — Upstream.** Draft WebKit bug reports with reduced cases for: a setter for the docked height, a call that starts the element picker, the GTK font of the inspector's form controls, and the empty `console.table` row; the owner files them. *Done when* the drafts are attached to the DEV-02 issue.

### Layer 2 — Bitter DevTools (native panels)

- [ ] **DEV-03 — Architecture of the native developer tools (ADR).** Depends: DEV-02.
  An ADR in `docs/adr/` that decides:
  - **Data sources.** What each panel reads and from where: the console and network capture of the automation layer (`window/automation_net.rs`, `automation_capture.rs`, the engine's own console messages), cookies through WebKit's cookie manager, storage through scripts in an isolated world, performance and memory as the `perf` and `memory` tools read them.
  - **Cost.** Capture starts for a tab when its panel opens and stops when it closes. Limits per tab (for example 5,000 console messages, 2,000 requests, response bodies up to 2 MiB kept in memory only) and what is dropped first.
  - **Privacy.** Nothing a panel shows is written to disk; private tabs are never captured unless their own panel is open; response bodies and cookies are never logged; clearing browsing data clears the panels.
  - **Sharing with automation.** One recorder serves both, so an automation client and the panel see the same entries, and the panel never changes what a client reads.
  - **Design.** A specification in the brand book's terms: typography, colors of levels and statuses, row heights per density, empty states, icons.
  *Done when* the ADR is merged and its limits are measured on a loopback page.
- [ ] **DEV-04 — Console panel.** Depends: DEV-03, DEV-08.1.
  - **DEV-04.1** A list of messages with level, text, source (file and line), count of repeats and time; virtualized (`GtkListView`) for thousands of rows.
  - **DEV-04.2** Filters by level, a text filter, *Preserve log* across navigations, *Clear*.
  - **DEV-04.3** An input line that runs an expression in the page (main world, as the person asked) with history (Up and Down) and multi-line entry (Shift+Enter); results as text, and objects as an expandable JSON tree.
  - **DEV-04.4** Errors with their stack; a click on a source opens the Web Inspector (it cannot be sent to a line: say so in the tooltip).
  - **DEV-04.5** Copy a message, copy all, save as text.
  - **DEV-04.6** Browser tests on a loopback page that logs every level, throws, logs before the panel opens and floods 10,000 messages.
  *Done when* the six items pass their tests and screenshots in light and dark are reviewed.
- [ ] **DEV-05 — Network panel.** Depends: DEV-03, DEV-08.1.
  - **DEV-05.1** A virtualized list: name, method, status, type, initiator, size, time, and a waterfall column; failed and blocked requests marked.
  - **DEV-05.2** Filters by type (document, script, style, image, font, fetch/XHR, media, other), by status class and by text; *Preserve log*; *Clear*.
  - **DEV-05.3** Details of a request: request and response headers, query and form parameters, timing, and the response body (text with syntax colors for JSON, HTML, CSS and JavaScript; images shown; up to 2 MiB).
  - **DEV-05.4** Export as HAR (the automation layer's `har.rs`) and copy as `curl`.
  - **DEV-05.5** Controls the automation layer already has, for the tab: throttling profiles, offline, and blocking a request's address from its menu.
  - **DEV-05.6** A summary bar: requests, transferred and total size, load time.
  - **DEV-05.7** Browser tests against loopback fixtures: redirects, 404, blocked, throttled, a large body, a binary body, a service worker if the engine reports it.
  *Done when* the seven items pass their tests and the panel shows the same entries as `bitter-cli agent network` for the same page.
- [ ] **DEV-06 — Storage panel.** Depends: DEV-03, DEV-08.1.
  - **DEV-06.1** Cookies of the site: list, edit value and expiry, delete, clear; flags (`HttpOnly`, `Secure`, `SameSite`) shown.
  - **DEV-06.2** Local and session storage: list, edit, delete, clear, through a script in an isolated world.
  - **DEV-06.3** IndexedDB: databases, stores and records, read only.
  - **DEV-06.4** *Clear site data* with the same rules as Preferences; browser tests for each.
  *Done when* edits show in the page at once and survive a reload where the storage does.
- [ ] **DEV-07 — Page panel.** Depends: DEV-03, DEV-08.1.
  - **DEV-07.1** Site information: address, connection and certificate, permissions granted (from the site panel).
  - **DEV-07.2** Performance: navigation timing, LCP, CLS and the long tasks the `perf` tool reads.
  - **DEV-07.3** Memory: the web process's memory as the `memory` tool reads it, with a refresh.
  - **DEV-07.4** Emulation for the tab: viewport size, device scale, color scheme, reduced motion, touch, as the `emulate` tool does; reset.
  - **DEV-07.5** Screenshot of the visible area or the full page to a file.
  *Done when* each item has a browser test on a loopback page.
- [ ] **DEV-08 — Panel experience.** Depends: DEV-02.
  - **DEV-08.1** The panel lives in the dock of DEV-02 as tabs (Console, Network, Storage, Page) with a button that opens the Web Inspector in the same dock; it remembers the last tab and its size per profile.
  - **DEV-08.2** Commands and shortcuts: *Show Console*, *Show Network*, *Show Storage*, *Show Page*, editable in the shortcut editor (defaults to be decided without conflicts, for example Ctrl+Shift+J for the console).
  - **DEV-08.3** Keyboard: every control reachable, lists move with arrows, Ctrl+F filters, Escape clears the filter.
  - **DEV-08.4** Screen reader: named rows and controls, announced new errors (rate limited); a review with Orca recorded in UI-06.
  - **DEV-08.5** Densities, light and dark, and the browser's fonts; no inspector-like gray: the panels use the browser's colors.
  *Done when* the five items have screenshots and the Orca review is recorded.
- [ ] **DEV-09 — Verification of the developer tools.** Depends: DEV-04 to DEV-08.
  Browser tests per panel (listed above); a smoke scenario that opens every panel on the fixture page; a measurement that a tab costs no more memory and load time with the panel closed than without it (within noise), and the cost with it open; a 10-minute soak run with the panel open (`scripts/soak.py`) without growth; coverage floors raised. *Done when* the measurements are in [Performance and soak](docs/performance.md).
- [ ] **DEV-10 — Documentation and release of the developer tools.** Depends: DEV-09.
  A *Developer tools* guide (panels, shortcuts, limits, what stays in the Web Inspector), changelog entries per release, screenshots, the website's guide list, and DEV-01 updated. *Done when* the guide is published on the website.

### Backlog (not scheduled)

- Highlight an element in the page from the native panels (an overlay drawn by a script in an isolated world), and an element picker of the browser's own that opens the Web Inspector on the chosen element.
- A *Sources* list of the page's scripts and styles, read only, with a search across them.
- Console messages of service workers and other workers, if the engine reports them.
- Network: replay a request, edit and resend, request blocking rules kept per site.
- Storage: Cache Storage and service worker registrations.
- Performance: a frame timeline and CPU profiles, if a future WebKitGTK exposes them (today it does not; see [Limits](docs/agents.md#limits)).
- Localization of the panels with the rest of the browser (UI-06).
- Remote inspection of a page in another Bitter Browser profile or a headless session.
- Upstream API proposals to WebKitGTK from DEV-02.11, and adopting them when they land.

## P1 — Agent automation: MCP, CLI and headless

Requested by the owner on 2026-12-06: Bitter Browser as a complete browser
for development with AI agents, at the level of the main tools in this
field. The references are [Chrome DevTools MCP](https://github.com/ChromeDevTools/chrome-devtools-mcp)
(input, navigation, emulation, network, console and performance tools over
the DevTools protocol), [Playwright MCP](https://github.com/microsoft/playwright-mcp)
(actions on an accessibility snapshot with element references, storage
state, PDF and tracing), [Lightpanda](https://github.com/lightpanda-io/browser)
(a fast headless browser with page-to-Markdown output and a built-in MCP
server) and the act, extract and observe tools of Stagehand and Browserbase.

Bitter Browser uses WebKitGTK, which does not speak the Chrome DevTools
protocol. The plan is a native control interface with an MCP server and a
CLI on top of it; AGT-02 decides how much protocol compatibility is worth
adding. All fourteen tasks are done and were released in v0.8.0
([Automation](docs/agents.md)); each task says what it covers and what the
engine does not allow. None of this may weaken the browser for the person
using it: automation is off until the person turns it on.

- [x] **AGT-01 — Scope, consent and threat model.** Decide which profiles an agent may drive (default: a separate, ephemeral agent profile; the daily profile only after explicit consent in the window, per session), what an agent may never do (read saved keys, open `bitter://` pages with actions, read `file:` addresses outside granted roots, answer permission questions for the person), and how the window shows that an agent is in control. Extend [the threat model](docs/threat-model.md) with the agent as an actor, prompt injection from page content, and a local process that connects to the control interface. Depends: PRD-02.
  *Status:* Done; rules accepted by the owner on 2026-12-07 with one change: the person can grant more, up to everything ("yolo mode"). Defaults: automation is off unless the browser starts with `--automation`; it uses a separate profile, `Agent`; a client opens `http:` and `https:` addresses only; sites are refused what they ask permission for; the window is marked; calls are logged by name without content. Grants, given at start and never from inside the session: `permissions`, `files`, `browser-pages`, `uploads`, `profile`, or all of them with `--yolo` ([Grants](docs/agents.md#grants-and-yolo-mode)). The threat model has the boundary. Consent in the window (`attach`) and temporary profiles came with AGT-13.
- [x] **AGT-02 — Automation architecture decision.** Record in an ADR the choice between a native control interface, WebKit's automation session with WebDriver (classic and BiDi), WebKit's remote inspector protocol, and a translation layer for the subset of the Chrome DevTools protocol that Puppeteer and Playwright clients need. Measure what each one can do on WebKitGTK 6 for input, snapshots, network, console and screenshots before choosing. Depends: AGT-01.
  *Status:* Done: [ADR 0001](docs/adr/0001-automation-interface.md). The browser keeps its native control interface, with the command line and the MCP server as its clients. WebDriver, the remote inspector and a DevTools protocol layer are not offered, for the reasons the record gives. It holds what was measured on WebKitGTK 2.54.4: WebDriver classic drives navigation, input, scripts, screenshots and cookies, has no PDF, console, network or permission commands, and no BiDi in this build; the remote inspector accepts any connection to its port. The record says when to look again.
- [x] **AGT-03 — Control interface.** A versioned, documented JSON-RPC interface on a Unix socket in the private runtime directory, with peer credential checks, a per-session token, one controller per profile and an audit log without page content. It reaches a running window or starts one. Tests cover refused peers, a wrong token, concurrent clients and a browser that exits in the middle of a call. Depends: AGT-02, DATA-01.
  *Status:* Done ([protocol](docs/agents.md#the-control-protocol)). JSON-RPC 2.0, one message per line, on a Unix socket in an owner-only directory, with a peer user check, a per-session token, a protocol version, size limits and a record of connections and calls in a file (`agent-audit.log`: time, client, method and outcome, never parameters). One profile has one browser, and a call whose client left is given up. Several clients of the same user may be connected; a client that asks to be the only one (`exclusive` in `session.hello`, `mcp --exclusive`) is, and others get the error `busy` ([Several clients](docs/agents.md#several-clients)). A browser that stops closes every connection, so a client in a call learns it at once. Tests cover a wrong token, another protocol version, broken and oversized requests, a second browser in the same place, concurrent clients, an exclusive client, a browser that stops in the middle of a call and removal of the socket at exit. A browser that was started without `--automation` is reached with `attach`, after the person's consent in its window (AGT-13).
- [x] **AGT-04 — Headless mode.** `bitter-browser --headless` runs without a window on a machine with no display or desktop session, with the web process sandbox on. Evaluate a private compositor, an offscreen surface and the WPE WebKit headless backend; pick one and document the limits (GPU, media, clipboard, portals). Viewport size, device scale, color scheme, locale, time zone and user agent are settable. Works in a container and in CI. Depends: AGT-02, SEC-01.
  *Status:* Done ([Headless mode](docs/agents.md#headless-mode)). `bitter-ui --automation --headless` runs on a private display that the browser starts and the kernel stops with it, with the web process sandbox on. With Xvfb it is an X server without a screen, with real input and the window size a client asks for. Without Xvfb, as inside the Flatpak package, it is GTK's Broadway display, whose web side gets a private Unix socket instead of a TCP port; there input is made by script and the window keeps GTK's size. The page area, user agent, color scheme, languages, pixel ratio, touch, geolocation and reduced motion are set with `emulate`, the time zone when the browser starts. It was run in a Docker container without display, session bus or Xvfb, with the two options the sandbox needs, and the smoke test runs it in continuous integration. A private Wayland compositor, an offscreen surface and WPE WebKit were weighed and not taken, for the reasons in the guide. It was also run inside the sandbox of the Flatpak runtime the package uses, where PNG pictures, traces and PDF work. The guide lists the limits for graphics, pictures, the clipboard, sound, portals and the time zone. Not included: a run of the published Flatpak package, and a time zone that changes during a session.
- [x] **AGT-05 — Page reading for agents.** A snapshot of the page as an accessibility tree with stable element references, in the main frame and in frames; the page as Markdown and as plain text, with links and a main-content mode; a structured extract against a JSON schema; and a marker that separates page content from browser output, so a client can treat it as untrusted. Size limits and paging for large pages. Depends: AGT-03.
  *Status:* Done. `snapshot` gives the page as a tree with element references that stay valid while the element is in the page, including frames of the same site, frames of other sites (whose references carry the frame's name, such as `f1.e3`, and work with the input commands) and open shadow roots; `read` gives Markdown, plain text or HTML, of the whole page or of its main content only (`--main`); `extract` fills a JSON schema from selectors, structured data, `itemprop` attributes and meta tags, with typed values and a list of what is missing ([Commands](docs/agents.md#commands)). `snapshot` and `read` have a size limit, say when they cut and go on from an `offset`. Password values are never read, and the MCP server marks page text as data. `read` as Markdown and text takes the frames' content in, and `extract` reads inside the frame a property names.
- [x] **AGT-06 — Navigation, tabs and waiting.** Open, list, select and close tabs and workspaces; navigate, go back and forward, reload and stop; wait for a load state, a selector, text, a network idle period or a script condition, each with a timeout and a clear error; handle `alert`, `confirm`, `prompt` and `beforeunload` dialogs, file choosers, downloads and pop-ups. The navigation policy (SEC-02) applies to agents without exception. Depends: AGT-03, SEC-02.
  *Status:* Done for the first version ([Automation](docs/agents.md)). Tabs are listed, opened in either workspace, selected and closed, and a workspace is shown; go to an address, back, forward, reload and stop, each waiting for the page; wait for the load, a selector, a text, a script condition or an idle network, with a timeout and a clear error. `alert`, `confirm`, `prompt` and `beforeunload` dialogs are answered by a rule the client sets, and listed; a file chooser is cancelled and recorded (files are given with the upload call of AGT-07); downloads go to the download directory and are listed; a window a page opens is a tab that names its opener. Addresses other than `http:` and `https:` are refused, and the navigation policy decides what pages may open. Browser tests cover each of these and the smoke test covers a download. Permission requests of sites are answered by a rule the client sets (with the grant `permissions`) and listed, and downloads can be cancelled. With the grant `files`, downloads are saved to a directory the client names.
- [x] **AGT-07 — Input and forms.** Click, double click, hover, drag, scroll, type, press keys and key chords, select options, check boxes, fill a whole form in one call and upload files from granted roots, addressed by snapshot reference, selector, text or coordinates. Input goes through the engine as real events, with automatic scrolling into view and actionability checks (visible, enabled, not covered). Depends: AGT-05.
  *Status:* Done ([Automation](docs/agents.md)). Click, double click, hover, drag, scroll, type, press keys and key chords, fill, select options, check boxes, fill a whole form in one call and upload files from a granted folder, addressed by snapshot reference, CSS selector or coordinates, with scrolling into view and checks that the element is visible, enabled and not covered. In headless mode, where the display is the browser's own, pointer and key input goes through the display server (X Test), so pages get trusted events, `:hover` and user gestures; with a window on a person's screen the same commands are carried out by a script in the page, because real input would take the person's pointer and keyboard. Browser tests cover both ways. An element is also addressed by the text a person sees (`text=Sign in`). `fill-form` reaches into frames of other sites, and a drag by script works inside one of them.
- [x] **AGT-08 — Scripts, console and network.** Evaluate a script in the page or in an isolated world and return JSON; read console messages and uncaught errors with their source positions; list requests and responses with status, headers, timing and size, read a body on request, and export a HAR file. Block, mock or change requests by pattern, set extra headers, cookies and offline mode, and throttle the network. Depends: AGT-03, AGT-02.
  *Status:* Done ([Automation](docs/agents.md)). `eval` runs an expression or a function in the page or in an isolated world and returns JSON. `console` lists messages and uncaught errors with their source position. `network` lists requests with number, method, status, type, size, time and, on request, headers; `body` reads a response body; `har` exports HAR 1.2. `block` and `offline` use a content filter; `throttle` slows the session through a loopback proxy of the browser; cookies are listed, set and deleted. `mock` and `headers` hold for every request, the engine's own loads included, through a web process extension that the browser embeds and loads only under automation (it falls back to a page script when the extension cannot be installed). `network --bodies` shows what the page sent with its own requests and `--timing` the time of each phase. `redirect` sends matching requests to another address. Not included: changing the body or the method of a request, which the engine gives no way to.
- [x] **AGT-09 — Screenshots, PDF, recording and emulation.** Screenshot of the viewport, the full page or one element, in PNG, JPEG and WebP; print to PDF; a recording of a session as video or as a trace with snapshots per step; device emulation (viewport, scale, touch, user agent, color scheme, reduced motion, geolocation, locale, time zone). Depends: AGT-04.
  *Status:* Done as far as WebKitGTK allows ([Automation](docs/agents.md)). Screenshot of the part on screen, the full page or one element, in PNG, JPEG and WebP (WebP needs the system's loader); the page as a PDF; a trace of a session with each call, its outcome and a picture per step, saved as a folder with a viewer. Emulation: the page area's size, user agent, color scheme and languages are real engine settings; the time zone is set when the browser starts; the pixel ratio, touch and geolocation are answers to the page's scripts, and reduced motion is both a desktop setting and an answer to scripts. Not included: a video recording, and touch or scale that change how the engine itself behaves.
- [x] **AGT-10 — Performance and audits.** Start and stop a performance trace and report the Core Web Vitals with the elements and requests behind them; CPU and network throttling; memory and tab counts; an accessibility audit from the same tree as AGT-05. Document which Chrome trace insights have no WebKit equivalent. Depends: AGT-08.
  *Status:* Done as far as WebKitGTK allows ([Automation](docs/agents.md)). `perf` reports time to first byte, first and largest contentful paint with its element, DOM content loaded, load, request counts and sizes and the slowest and largest requests, for the page as it is or after a clean reload; `throttle` slows the network; `memory` reports the browser's and its helper processes' memory and the tab counts; `audit` checks accessibility with the roles and names of the snapshot. `perf --record start` and `stop` record what the page does in between: the pauses of the page's thread, measured by the browser because the engine reports no long tasks, the requests and the nodes added. The guide lists what Chrome's trace has and WebKit does not: layout shift, interaction to next paint, CPU profiles and CPU throttling.
- [x] **AGT-11 — MCP server.** `bitter-browser mcp` serves the tools of AGT-05 to AGT-10 over stdio and over streamable HTTP on loopback with a token, following the current MCP specification: tool schemas with annotations (read-only, destructive, open-world), resources for snapshots, screenshots, console and network logs, prompts for common tasks, progress and cancellation, and structured errors a model can act on. Tool groups can be turned on and off (`--caps`), with a read-only mode and an allowlist and blocklist of origins. Configuration examples for Claude Code, Codex, Cursor and VS Code. Depends: AGT-05–AGT-10.
  *Status:* Done ([MCP server](docs/agents.md#mcp-server)). `bitter-cli agent mcp` serves the tools over standard input and output and, with `--http PORT`, over Streamable HTTP on loopback with a token and `Host` and `Origin` checks. It speaks the handshake revisions (2024-11-05 to 2025-11-25) and the stateless revision 2026-07-28, with tool annotations, tool groups (`--caps`, `--read-only`), resources for the tabs, the snapshot, the Markdown, the console, the network list and a screenshot, prompts for reading, filling, debugging and auditing a page, progress messages and cancellation, structured errors and configuration examples. A session can be limited to a list of hosts (`--hosts`) or kept away from one (`--block-hosts`). It was run against the reference client of the MCP Inspector on both transports. Over HTTP a call with a progress token is answered as an event stream, four requests are served at once, and a client that closes its connection cancels its call, in the server and in the browser. Resources can be subscribed to over standard input and output. The host lists also take origins (`https://example.org:8443`). Not included: a stream the server opens without a request over HTTP, so no subscriptions there.
- [x] **AGT-12 — Command-line interface.** One command for every tool, for people, scripts and agents without MCP: `bitter-browser open`, `tabs`, `snapshot`, `markdown`, `click`, `fill`, `eval`, `screenshot`, `pdf`, `network`, `console`, `wait` and a one-shot `fetch URL --dump markdown|html|text|snapshot`. Output is text for people and `--json` for programs, with stable exit codes, `--profile`, `--headless`, `--timeout`, shell completions and a man page. It extends the launcher contract of CLI-01 without breaking it. Depends: AGT-03, AGT-04, CLI-01.
  *Status:* Done. `bitter-cli agent` has one command per tool plus `start`, `stop`, `status`, `fetch` and `mcp`, with text output, `--json`, and exit codes 0 to 3 ([Commands](docs/agents.md#commands)). `agent` as the first word is the only change to the launcher contract. A session and its profile are chosen with `--session`, `--temporary` and `--profile`. `completions bash|zsh|fish` and `man` print the completion scripts and the manual page; both are written from the list of commands, kept in the repository under a test, and installed by every package. The page-stop tool is `stop-loading`, because `stop` closes the browser.
- [x] **AGT-13 — Sessions, profiles and state for agents.** Named agent sessions with isolated, ephemeral or kept profiles; save and load storage state (cookies and web storage) as a file with owner-only permissions; run several isolated contexts at once; attach to a running window after consent; close everything on exit, also after a crash of the client. Secrets never appear in tool output or logs. Depends: AGT-01, AGT-03, SEC-07.
  *Status:* Done. Named sessions (`--session NAME`), each with its own browser, profile and control socket, run side by side and are listed by `sessions`; the profiles of automation are kept apart from the person's, so both browsers run at the same time; `start --temporary` uses a profile that is removed at the end, also after a browser was killed (the next start clears it); `start --owner PID` ends the browser with the client, also after a crash, and the browser an MCP server starts ends with it by default (`--keep` leaves it); `state save` and `state load` keep cookies and local storage in a file for its owner only, whose content is never printed or logged ([Sessions and profiles](docs/agents.md#sessions-and-profiles)). lists of cookies and request headers give the length of a secret value, not the value, and the MCP server never gives it; `attach` asks the person in the open browser window; only their answer **Allow** lets a program control that window, with `--attached`, until the program ends it or the window closes. The storage state also holds session storage. Not included: IndexedDB in the storage state.
- [x] **AGT-14 — Tests, coverage and documentation.** Unit tests for the protocol and every tool; browser tests on loopback fixtures for each tool group, in a window and headless; a conformance run of the MCP server with the reference client and the MCP inspector; CLI tests of output, exit codes and errors; hostile fixtures for prompt injection, oversized pages and forbidden addresses; a benchmark against the reference tools on the same fixtures (start time, memory, time per action, snapshot size). Coverage floors for the new crates in `scripts/coverage-floors.json`. A guide `docs/agents.md`, a tool reference generated from the schemas, and packaging of the new binaries in every format. Depends: AGT-03–AGT-13, TEST-04.
  *Status:* Done. Unit tests for the protocol, client, launcher, command line and MCP server (both transports) against a stand-in browser; browser tests on loopback pages for every call, in a window and with real input on a private display; a smoke scenario with the real headless browser, the command line and the MCP server over both transports, with a frame of another site, a second session and the record of calls, and one where a program asks to control a person's window and is refused and then allowed; a run of the MCP server against the reference client of the MCP Inspector on both transports, as a script and a job of continuous integration ([how](docs/agents.md#checked-with-the-mcp-inspector)); hostile fixtures: a page with hidden orders and links to forbidden addresses, a page of over a million characters, a script value too large to return, and a page that prints the end of its own data frame; a [benchmark](docs/agent-benchmark.md) against Playwright MCP and Chrome DevTools MCP on the same pages (`scripts/agent-benchmark.py`); coverage floors for `bitter-agent` and `bitter-ui`; the guide [Automation](docs/agents.md), the [tool reference](docs/agent-tools.md) written from the tool schemas and kept up to date by a test, shell completions and a manual page in every package.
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

What stays open after these tasks, because WebKitGTK gives no way to do
it or because it needs the published package: changing the method or the
body of a request, IndexedDB in the storage state, a time zone that
changes during a session, a video recording, layout shift and interaction
to next paint, CPU profiles and CPU throttling, resource subscriptions
over HTTP, and a headless run of the published Flatpak package.

## P0 — Verification and observability

- [ ] **TEST-01 — Unit and integration suite.** Add behavior-driven tests for URL handling, settings, data paths, storage and failure paths; isolate HOME/XDG and use temporary databases. Add regression tests for every confirmed bug. Depends: DATA-01–03, UI-01.
  *Status:* Partial. 475 tests over URL handling, settings, storage, records, backups, filter conversion, HTTPS upgrades, the navigation policy, failure paths, the automation protocol with its command line and MCP server, and the browser window itself (tabs, workspaces, private tabs, session, bookmarks, zoom, permissions, downloads, proxy, cookies, clearing data), with isolated profiles. Not every past bug has a regression test.
- [ ] **TEST-02 — GUI automation.** Establish reproducible isolated Wayland/X11 or virtual-display tests for launch, tabs, keyboard, internal pages, permissions and crash recovery using local fixtures. Do not use a real browsing profile. Depends: UI-01–06.
  *Status:* Partial. The Xvfb smoke test covers launch, tabs, workspaces, keyboard, internal pages, permissions, pop-ups, crash recovery, downloads and dialogs (#8, #10, #14, #15). Browser tests in the unit test binary drive the real window through its commands and actions on a temporary profile. No Wayland run.
- [x] **TEST-03 — Security integration.** Automate hostile local origins, redirects, certificate failures, permission requests and crafted saved content; record actual browser/engine versions, results and limits. Depends: SEC-01–06.
  *Status:* Partial. Browser tests automate a hostile local page (navigation to `bitter:` actions, `file:`, external schemes), hostile stored titles on internal pages, a permission request with denial, and crafted import files; the smoke test covers certificate failure, permission origin isolation and pop-ups. A browser test follows redirect chains from a loopback server to every refused kind of address (`file:`, `bitter:` actions, `mailto:`, `about:`, `vbscript:`, `javascript:`, `data:`); it found that a redirect was checked against its own target and that the tab kept a refused address, which trying again or restoring the session would then open, both fixed. Each smoke run records the WebKitGTK, GTK and libadwaita versions (`bitter-ui --debug-info`) in its output and in the CI job summary.
- [x] **TEST-04 — Coverage policy.** Measure per-crate and workspace line/branch coverage with documented exclusions; establish evidence-based ratcheting targets after a baseline and enforce no unjustified regressions. Coverage cannot substitute for TEST-02/03. Depends: TEST-01.
  *Status:* [Coverage policy](docs/coverage.md): line coverage is measured per crate and for the workspace in CI (90.06% on 2026-11-29, up from 50.63% that day and a 40.24% baseline on 2026-11-19), floors per crate are enforced by `scripts/check-coverage.py`, and the exclusion list with reasons is in `scripts/coverage-floors.json`. Branch coverage needs a nightly toolchain and is documented as not measured.
- [x] **TEST-05 — Continuous integration.** Run formatting, lint, unit/integration, coverage, workflow validation, CodeQL and dependency checks on protected PRs; test artifacts and caching safely for untrusted forks. Document required check ownership and failure response. Depends: TEST-01–04.
  *Status:* Formatting, Clippy, `cargo audit`, coverage, the display and smoke tests, CodeQL, dependency review and vendored source checks run on every PR and gate auto-merge (#5, #9, #11).
- [x] **TEST-06 — Performance and soak.** Define hardware and repeatable startup, navigation, memory, tab-count and long-running benchmarks; investigate regressions and publish reproducible measurements. Depends: PRD-04.
  *Status:* [Performance and soak](docs/performance.md) defines the measurements, the machine they ran on and the results. The smoke harness measures startup and memory with 0, 50 and 100 saved tabs (#8). `scripts/soak.py` drives a headless browser through cycles of opening, navigating and closing tabs for a set time and fails on memory growth, processes left behind or failed commands. Its first run found that closed tabs kept their web processes in automation (441 processes and 17 GiB after two minutes); fixed with a regression test. A 10-minute run then grew 0.24 MiB per cycle with 36 to 38 processes.

## P0 — Distribution and operations

- [ ] **OPS-01 — Reproducible packaging.** Build and install Flatpak and Arch packages in clean environments; verify runtime/SDK provenance, locked dependencies, icons, desktop registration, portals, upgrade and uninstall. Remove build-time network assumptions or document and mitigate them. Depends: PRD-01, DATA-01.
  *Status:* Partial. Offline Flatpak and Arch builds in CI, installed and used from release assets (#11, #12). Missing: upgrade and uninstall checks in clean environments.
- [x] **OPS-02 — Release pipeline and provenance.** Automate version consistency, clean build, SBOM, checksums and provenance/attestation; publish artifacts only from a protected reviewed tag with minimal permissions. Verify downloads and rollback procedure. Depends: OPS-01, TEST-05.
  *Status:* Signed protected tags, version checks, SBOM, checksums, provenance attestations and post-publish verification (#11, #12).
- [ ] **OPS-03 — Updates and vulnerability monitoring.** Define supported WebKit/OS/Flatpak runtime update cadence and response SLA; track sources not covered by Dependabot, validate compatibility and exercise emergency security releases. Depends: PRD-01, SEC-09.
  *Status:* Partial. Dependabot covers Cargo and Actions; the Flatpak runtime and WebKitGTK are updated by hand. No cadence or response target.
- [ ] **OPS-04 — Diagnostics and incident response.** Document privacy-preserving diagnostics, reproducible bug reports, crash handling, triage, maintainer ownership and security incident escalation; test recovery and release rollback. Depends: SEC-08, REL-01.
  *Status:* Partial. `docs/diagnostics-incident.md` is an initial draft grounded in current behavior and `SECURITY.md`. Missing: maintainer ownership/rotation, support/severity response targets, privacy-reviewed diagnostics bundle format, and tested rollback/incident drills.
- [ ] **OPS-05 — Community and support.** Keep installation, known limitations, compatibility, accessibility, security and contribution docs accurate; define maintenance capacity, issue triage and support expectations. Test published links and package instructions. Depends: PRD-01.
  *Status:* Partial. Install, usage, profile, automation, release and security docs are kept current with each change and are published on the website under `/docs/`. No support or triage policy.

## Release sequence

1. Complete PRD-01–04 and establish owners, scope and threat model. Create linked issues and identify dependencies before implementation.
2. Complete P0 security, data and browsing work alongside regression tests; no privacy or security control is advertised before it is effective and verified.
3. Finish GUI/security integration, packaging and independent security review. Record accepted exceptions with an owner and expiry; any unmet P0 gate blocks production.
4. Run a documented beta on supported configurations, resolve release blockers, then approve and publish a signed/attested production release only when PRD-04 gates are met. Keep rollback and security updates operational afterward.
