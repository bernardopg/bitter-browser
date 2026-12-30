# Backlog

Work that is known and not scheduled, and what the engine does not allow.
Nothing here has a sprint. The scheduled work is in [TASKS.md](TASKS.md).

## Rules

- **Recording an idea is cheap.** One line: what, and why someone wanted
  it. No acceptance criteria yet.
- **Promotion.** An item becomes a task when a milestone needs it or the
  owner asks for it. Give it the next free ID of its area in `TASKS.md`,
  write its acceptance, put it in a sprint, and remove it from here, in
  one pull request. Changing priorities also needs a line in the decision
  log of [ROADMAP.md](ROADMAP.md).
- **Dropping.** Remove the line and say why in the pull request.
- **Engine limits are not tasks.** They move only when WebKitGTK changes;
  check them again at each new WebKitGTK minor version.

## Browser

- Investigate intermittent GDK `gdk_frame_timings_submitted()` warnings
  during UI-08 testing on GTK 4.24.2, Cairo and X11. Two runs logged a
  duplicate frame submission on 2026-12-29. The clipping stayed fixed.
- A second window for a profile (moving a tab to a new window). Left out
  of UI-02 on 2026-12-12: the product has one window per profile.
- Private windows. The support contract excludes them; private tabs cover
  the use.
- Localization beyond English and Brazilian Portuguese, and a way for
  translators to contribute, after UI-06.
- Extensions, a password manager, sync and accounts: waiting for EXT-01,
  recommended "not in version 1".
- A DNS setting (DNS over HTTPS). The browser has none; WebKit uses the
  system resolver.
- Downloads saved through the Flatpak's file chooser, after the desktop
  session ends: the download list keeps the path the document portal gave
  (`/run/user/UID/doc/…`). If the grant does not last, the list says
  "Deleted" for a file that is where the person put it, and cannot open it.
  Not checked yet; from the review of UI-03.1 (2026-12-22).

## Distribution

- Investigate the Fedora 44 linker diagnostics from DIST-10 on
  2026-12-28. LTO dropped assembler options and warned about an OpenSSL
  deallocation during inlining. Both packaged binaries had an RW
  `GNU_STACK` segment. Check a normal release build before changing flags.
  The RPM linter also flagged the existing `font(:lang=en)` requirement.

- Review the yanked `field-offset` 0.3.7 pin reported by `cargo audit`
  on 2026-12-28. Update the lockfile and Flatpak sources together once
  a compatible replacement has been verified.

- Snap Store: not before Flathub; the GNOME snap extension would need its
  own WebKitGTK 6.0.
- COPR, openSUSE Build Service, Launchpad PPA: not planned while the
  project's own APT and RPM repositories update Debian, Ubuntu and Fedora.
- openSUSE in CI depends on `cdn.opensuse.org`: `zypper refresh` failed on
  one file of the Tumbleweed repository in three runs in a row on
  2026-12-22 (time-outs, then a 403), and in several runs since 2026-12-16,
  while the same file came at once from another network. Since then the
  openSUSE jobs do not block pull requests (`continue-on-error` in
  `packages.yml`); they still block a release. They passed in the runs of
  pull request #224 on the same day. Give the checks a second
  server to fall back to, then make them block again.
- AppImage: blocked, not planned. WebKitGTK confines its helpers with
  bubblewrap at a compiled-in path; a relocatable AppImage would need a
  private mount namespace, which Ubuntu 24.04 and later restrict, and the
  project ships no browser with the sandbox off
  ([docs/distribution.md](docs/distribution.md#not-shipped-yet)).
- The GitHub social preview image, uploaded by hand in the repository
  settings (owner).
- The Flatpak's keyring: keep the profile key through the Secret portal
  (`org.freedesktop.portal.Secret`) instead of the Secret Service, so the
  manifest can drop `--talk-name=org.freedesktop.secrets`, which reaches
  every item of an unlocked keyring. Found in SEC-01.4 on 2026-12-16; it
  changes where existing Flatpak profiles keep their key.
- Vendor locked Rust crates in the RPM source package for builders
  without network access during preparation (mock and COPR). The build
  phase now runs Cargo offline.
- The Flatpak in a locale its runtime lacks: `flatpak-spawn` reads its
  arguments as ASCII, refuses the `PS1` that Flatpak sets (it holds a
  character outside ASCII and WebKit passes the environment on), and no
  web process starts. Seen on 2026-12-16 in a test installation without
  the Locale extension (SEC-01.4); the browser could drop `PS1` before
  WebKit starts.
- The Flatpak's web processes without a sandbox of their own: when
  `flatpak-spawn --sandbox` fails, WebKitGTK only prints "flatpak-spawn
  --sandbox is not usable" and starts every web process inside the
  application sandbox only, where it sees the profile and the session bus.
  With host Flatpak 1.14 this happens when the session's environment finds
  the application in another installation than the browser was started
  from; Flatpak 1.16.0 fixed that cause. Seen on 2026-12-16 on the
  `ubuntu-24.04-arm` runner and reproduced in an Ubuntu 24.04 container
  (SEC-01.4, [docs/sandbox.md](docs/sandbox.md#inside-the-flatpak)).
  Open question for the owner: what should the browser do when its web
  processes have no sandbox: refuse to start, refuse to load web pages,
  warn and go on, or only log it? Proposal, not implemented: the browser
  can tell at start by running WebKit's own test (`flatpak-spawn --sandbox
  --directory=/ --sandbox-expose-path-ro-try=/this_path_doesnt_exist
  echo`) when `/.flatpak-info` exists, or afterwards by comparing the mount
  namespace of a web process with its own (the processes share a PID
  namespace through `--expose-pids`). Also whether the support contract
  should name a minimum host Flatpak.

## Developer tools

Left out of M6 and M7 on 2026-12-12, or never scheduled:

- **Page panel** (was DEV-07): site information, navigation timing and
  Core Web Vitals, memory, emulation for the tab, a screenshot to a file.
  The site panel and the `perf`, `memory`, `emulate` and `screenshot`
  tools already give these; the cheap part would be commands in the
  palette (*Take Screenshot*, *Emulate Device*).
- Native IndexedDB, caches and worker registrations moved to DEV-16.
- Highlight an element in the page from the native panels, and an element
  picker of the browser's own that opens the Web Inspector on the chosen
  element.
- *Elements* does not show the inside of frames, shadow trees and
  `<template>` elements, and follows a page's own changes only on *Refresh*.
- A *Sources* list of the page's scripts and styles, read only, with a
  search across them.
- Console messages of service workers and other workers, if the engine
  reports them.
- Network: blocking rules kept per site. Editing and resending moved to DEV-14.
- Frame and CPU profiling feasibility moved to DEV-17.2.
- Remote inspection of a page in another profile or a headless session.
- The test `statuses_rows_and_the_summary_read_the_recorder` formats sizes
  twice and compares them. It failed once on a desktop in Portuguese
  (2026-12-24, "1.5 kB" and "1,5 kB"), probably because GTK set the locale
  on another thread in between. CI runs in English and does not show it.
- Adopting the upstream API proposals of DEV-02.11 when they land (a
  setter for the docked height, a call that starts the element picker).

## Automation

Follow-ups after AGT-01 to AGT-19. Each is described under
[Limits](docs/agents.md#limits).

- Input in a person's window is made by script (`event.isTrusted` is
  false), and a window let in with `attach` has no real input, no network
  rules for the engine's own requests and no grants. Both follow from
  driving a window on the person's own display.
- A mocked document's `location` still says `bitter-mock:`, and a site
  with a strict `connect-src` can refuse a mocked answer.
- A drag by script stays inside one document (real input crosses frames);
  throttling slows connections, not single requests on a kept-open
  connection.
- Headless mode without Xvfb (Broadway) has no real input.
- The smoke test on Wayland skips 9 steps that need real input (typing in
  the address bar, a dialog or the command palette, clicks, the key that
  allows `attach`). Weston's headless backend has no seat; covering them
  needs an input path there (a virtual seat) or a way to drive the
  browser's own interface that is not a page.
- IndexedDB in the storage state.
- A time zone that changes during a session.
- Resource subscriptions over HTTP (a stream the MCP server opens without
  a request).
- Tests that fail only on a loaded machine or CI runner. A full
  `bitter-ui` test run kept every page's web process: 177 processes and
  about 11 GB at once. Since #133 fixtures end them (60 processes,
  3.3 GB); views created outside the fixtures still keep theirs.

- Tests that wait for a loopback page failed now and then on 2026-12-12
  while the machine was busy with other work (containers, a backup), and
  passed in the next run:
  `window::automation::tests::tabs_are_listed_opened_selected_navigated_and_closed`
  and `what_the_person_grants_decides_what_a_client_may_do` (the page "did
  not load", with "WebKit encountered an internal error" from
  `WebLoaderStrategy::internallyFailedLoadTimerFired`),
  `window::customize::tests::the_new_tab_grid_is_arranged_kept_in_the_profile_and_can_be_another_page`
  and `window::browser_tests::server_redirects_cannot_reach_files_browser_pages_or_other_applications`.
  Not looked into further.
- WebKit's network process ends with a segmentation fault now and then
  during the test suite (16 times on 2026-12-11 and 2026-12-12 in the
  system's crash records), in `WTF::String::isolatedCopy` called from a
  GIO signal handler of WebKitGTK 2.54.4. The tests pass all the same. A
  reduced case and a report upstream are missing.

- The test binary aborts at exit now and then, after `test result: ok`:
  `exit()` releases a static object of WebKitGTK, which ends with
  `SIGABRT`. Seen in 2 of 10 filtered runs on 2026-12-16
  (`WTF::RunLoop::TimerBase::~TimerBase`) and with the same shape of stack
  in 1 of 2 runs of a quarter of the suite on 2026-12-22 (2.54.5). The
  object and the test that creates it are not known.
- `window::browser_tests::bookmarks_and_history_are_exported_and_imported_through_files`
  found the bookmarks page empty after 20 seconds (address `""`, no title)
  three times in CI on 2026-12-22, on X11 and on Wayland, and never in about
  400 runs on the development machine. #232 fixes the likely cause: a page
  that was written again while it still loaded. If it does not come back by
  release 0.10.0, remove this line.
- The smoke test failed 9 of 15 times on the development machine on
  2026-12-22 at `archive.zip`, the third download that `run_flow` starts
  from the address bar: the file never arrives. It fails with and without
  the change under test and has not failed in CI. The address is typed
  right after the second download ends, so look first at whether the end of
  a download resets an address bar that a person is typing in.
- `headless::tests::a_real_xvfb_takes_its_lock_file_and_removes_it_when_it_stops`
  failed once in *Tests on Wayland* on 2026-12-22 (run 51095231422): the
  lock file still named the stopped server. Not reproduced in 777 starts on
  the development machine, 259 of them on one busy processor core. Such a
  file keeps a display number from being used by the browser again.
- On the Broadway display, `emulate` can leave the page 32 pixels high: in
  the Flatpak on 2026-12-22, asking for 800x600 gave 782x32, while 600x400
  gave 558x400. The window has no exact size there, but such a page is
  useless.
- In the Flatpak, a second `bitter-cli agent start --headless` fails while
  a browser started the same way runs: "The display daemon gtk4-broadwayd
  did not start". Reproduced on 2026-12-22. The directory of the display is
  named after the browser's process ID (`bitter-browser-broadway-<pid>` in
  `crates/bitter-ui/src/headless.rs`). Flatpak shares the runtime directory
  between the application's instances, while each has process IDs of its
  own, so both browsers are number 3. The failed start also removes the
  directory of the first. Temporary profiles are named the same way
  (`automation/temporary/<pid>`), so they probably collide too; that part
  was read from the code only. Both need a name that is unique across
  instances.

## Engine limits

What WebKitGTK 2.54 gives no way to do. Not tasks; check again when the
engine's minor version changes.

- The dock has no flame chart, CPU throttling or compositor frame trace.
  CPU samples and heap summaries are documented in
  [the profiler guide](docs/developer-tools.md#what-the-profiler-measures).
- Two things in the accessibility tree that the browser cannot name. Each
  `WebKitWebView` holds an empty text view of the engine without a name. The
  scrolled windows inside libadwaita's `AdwAlertDialog` and `AdwStatusPage`
  take the focus with the role `generic`, for which GTK gives no name. The
  accessibility check sets both aside (WebKitGTK 2.54, GTK 4.24.2,
  2026-12-24).
- A request a content filter blocks before it starts is never reported
  (no `resource-load-started`), so the Network panel and automation cannot
  list it; a block after a redirect fails with `WebKitPolicyError` and is
  listed as *Blocked*. Requests to a restricted port are not reported
  either (2.54.5, 2026-12-16).
- GTK's GPU renderers cut the top row of pixels off the letters at some
  fractional font sizes (Inter and Adwaita Sans at 13.4 to 13.7 px,
  Adwaita Mono at 12.1 to 12.2 and 15.9 to 16.3 px); cairo does not. The
  developer tools use whole pixels. Not reported to GTK yet (GTK 4.24.2,
  2026-12-22).
- A `<select>` with a background keeps the engine's light box behind the
  page's text color. `webview/selects.rs` draws such lists from the page's
  style instead; it does not reach lists in shadow trees (2.54.5,
  2026-12-22).
- A service worker's own requests are not reported. A request of the
  page that the worker answers is listed as an ordinary request, with the
  worker's answer and nothing that says the worker gave it; the worker's
  script is listed when the page registers it (2.54.5, 2026-12-16,
  `a_service_worker_and_what_the_engine_reports`).
- No phases (DNS, connection, waiting) for a request, except what the
  page's own timing entries give: the Network panel's *Timing* has them
  for the page's own requests, not for frames or for sites that do not
  allow their timing to be read (2.54.5, 2026-12-16).
- No count of the bytes a response took on the wire: the Network panel's
  "transferred" is the length the server announced, and headers are not
  counted (2.54.5, 2026-12-16).
- The disk cache cannot be cleared for a time range. The engine reads the
  time of a cached file from an extended attribute (`user.birthtime`) that
  its files do not have, takes them as older than any range and keeps them;
  with the attribute set by hand they are removed (2.54.5, 2026-12-22). The
  browser clears the whole cache instead. Not reported to WebKit yet.
- The icon database can only be emptied, not cleared by page or time
  (2.54.5, 2026-12-22).
- The list of what a page loaded is written to the disk cache about 5
  seconds after the load, also when the cache was cleared in between
  (2.54.5, 2026-12-22).
- A persistent network session's disk cache is watched after the session
  ends, by a monitor that is never disconnected
  (`NetworkCache::dumpFileChanged`, 2.52.6 and 2.54.5). One network
  process serves every profile of a browser, and it keeps the session of
  a closed window while its web processes live. Deleting the cache in
  place lets the session write it anew, and the watch then calls into the
  cache a few seconds later: a crash once the session has ended. The
  browser moves a removed profile's cache aside instead
  (`Profile::remove_named_at`), and the tests keep each
  profile in place for the lifetime of the test process
  (`test_support::web_profile_dir`). This also protects pending bubblewrap
  mounts of `mediakeys/v1` after a window closes (2026-12-16).
- WebKitGTK 2.52.6 (Ubuntu 26.04, the CI runners) crashes the browser
  process when a Web Inspector is still opening (shown, not yet docked
  or in its window) as its page's web process is ended and the page is
  freed. The page's dispose closes the inspector, which tries to undock
  from a page that is already gone: `WebPageProxy::close`,
  `WebInspectorUIProxy::invalidate`, `closeFrontendPageAndWindow`,
  `platformDetach`, `protectedInspectedPage`, SIGSEGV in
  `WeakPtr::get`. `WebInspector::close` in between does not help: the
  reply to the pending show request opens the inspector again. The
  browser never ends a web process itself, but the tests' `Fixture` does
  when a test ends, so a test that opens the inspector waits until it has
  docked or closed. 2.54.5 does not crash. Reproduced in an Ubuntu 26.04
  container on 2026-12-16 (DEV-08.2, #190).
- No layout shift or interaction-to-next-paint report as Chrome's trace
  has them.
- No video recording of a session.
- A request's method and body cannot be changed by the engine's request
  hook; the browser rewrites them in page scripts instead (#115).
- The Web Inspector's page cannot be styled, sized or translated from
  outside, and its public API has no setter for the docked height and no
  call to start the element picker (reports drafted in
  [docs/upstream/webkit-inspector.md](docs/upstream/webkit-inspector.md)).
- Cookies cannot be selected by age, so a ranged clear removes the cookies
  of sites visited in the range.
- Branch coverage needs a nightly Rust toolchain and is not measured
  ([docs/coverage.md](docs/coverage.md)).
- No trust anchor for a network session: a test authority needs a private
  mount namespace over the system trust store (`scripts/test-authority.sh`,
  SEC-04.1).
- No certificate revocation check: neither a revocation list nor OCSP is
  asked, so a revoked certificate loads until it expires (SEC-04.2).
- Trying a refused `https:` address again is sometimes reported as a
  cancelled connection (`G_IO_ERROR_CANCELLED`) instead of a certificate
  error, and the browser then shows its general problem page without the
  reason (SEC-04.2).
- The `insecure-content-detected` signal was not emitted for any mixed
  content case, including an image loaded over plain HTTP from loopback
  (SEC-04.3).
- The navigation policy does not tell a frame's navigation from the
  page's own: same type, same addresses and no frame (SEC-10). The
  browser's own upgrades therefore live in a content filter.
- A content filter's `make-https` changes addresses on the default port
  only; HTTPS-only mode blocks the others and asks for them over HTTPS
  itself (SEC-10).
- A page opened in a tab that already shows another page starts at the
  zoom of the page before and takes its site's saved zoom only when its
  load commits: its first scripts and layout see the old zoom, and then it
  jumps. This happens on every such navigation, not only on a busy
  computer. The zoom belongs to the web view, and nothing sets it for the
  incoming page alone. Within one web process the zoom belongs to the
  frame, which the outgoing and incoming documents share. When the engine
  moves the incoming page to a new process, that process starts with the
  zoom the view has when the navigation is decided, and a later change
  reaches only the outgoing process (`WebPageProxy::setPageZoomFactor` and
  `forEachWebContentProcess` in 2.54). The browser learns of the commit
  only after the web process has started to parse the page.
  `window::zoom_tests` measures it (`--ignored`); on 2026-12-16 with
  2.54.5, 15 rounds with every CPU busy: setting the zoom at commit, as
  the browser does, gave the old zoom first in 15 of 15 on two sites and
  on one site. Setting it at the navigation policy and back after the
  decision fixed 14 of 15 on two sites, but the outgoing page had a
  `resize` event or a frame at another width in 14; on one site it fixed
  none. Setting it at the response policy fixed 15 of 15 on one site but
  changed the outgoing page, which kept the new zoom after a `204 No
  Content`; on two sites the incoming page stayed at the old zoom while
  the view reported the new one (15 of 15), and the outgoing page changed
  in 5. Tabs that load into a new view (restored, reopened, new or
  unloaded tabs) have the zoom before the load since 2026-12-16.
- Inside Flatpak, WebKitGTK cannot be told to fail when Flatpak's portal
  cannot sandbox a web process: it starts the process without a sandbox
  and prints a warning (`isFlatpakSpawnUsable` in `ProcessLauncherGLib.cpp`).

- Retest [WebKit 280885](https://bugs.webkit.org/show_bug.cgi?id=280885)
  on a processor without SSE4.1 after an engine fix. Remove the defaults
  for #247 only after clamped stores and WebAssembly rounding both pass.
