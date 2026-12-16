# Regression audit

Every bug fix that reached `main` up to version 0.9.1, and the check that
would fail if the fix were undone (TEST-01.1, 2026-12-16). Rows with
**None** or **Partial** are the gaps that TEST-01.2 closes: a test for each,
or a line here that says why it cannot be tested.

## How the list was made

- **Sources.** Every entry under *Fixed* and *Security* in
  [CHANGELOG.md](../CHANGELOG.md) from 0.1.1 to 0.9.1 (39 entries), and
  every merged pull request whose title or branch names a fix, a bug, a
  crash or a flaky test (27 of the 148 merged pull requests).
- **Pull request.** The one that changed the code. Changelog lines written
  at release time (#11, #16, #54, #62, #102, #150, #152) were traced to
  the commit that made the change.
- **Check.** The tests that the fixing commit added or changed, found from
  the lines it added, then read to confirm they assert the fixed behavior.
  Where the commit added none, the current test suite and smoke test were
  searched for one that does.
- **State.**
  - **Covered:** the check asserts the fixed behavior and fails without the
    fix.
  - **Partial:** a check exercises the area but not the exact case that
    broke, or it caught the bug only by failing at random.
  - **CI:** the fix is to a workflow or a dependency, and the workflow or
    `cargo audit` is the check.
  - **None:** nothing would fail.

## Fixes in the browser

| # | Release | Fix | Pull request | Check | State |
| --- | --- | --- | --- | --- | --- |
| 1 | 0.9.1 | Variables that turn WebKit's sandbox off or loosen it are removed at start | #151 (7c7edb6) | *CI* step "Probe the web process sandbox" runs `scripts/sandbox-probe.py` with `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1` and needs every layer | Covered |
| 2 | 0.9.1 | Web processes no longer get the whole cache directory | #151 (7c7edb6) | `sandbox.rs::the_registry_file_is_in_a_private_directory_of_the_browser`; the probe's "no home directory" layer | Covered |
| 3 | 0.9.1 | The MCP server sends the discovery cache hints Codex requires | #151 (33e2d55) | `mcp.rs::a_modern_client_sends_its_version_with_every_request` (`cacheScope` is `private`) | Covered |
| 4 | 0.9.1 | Bounded fetch and XHR bodies are kept when WebKit discards them | #151 (c6800c1) | `agent_log.rs::discarded_resource_data_can_arrive_before_or_after_the_page_copy`, `automation.rs::the_console_the_network_and_dialogs_are_recorded` | Covered |
| 5 | 0.9.1 | A navigation result names its fields, so a title is not read as a tab ID | #151 (150bf1a) | `mcp.rs::navigation_labels_opaque_titles_inside_the_page_frame` | Covered |
| 6 | 0.9.1 | A hidden toolbar stays while the address bar has the focus | #151 (7c7edb6) | `chrome.rs::the_address_bar_holds_the_floating_toolbar` | Covered |
| 7 | 0.9.0 | Windows carry the application ID as X11 class and Wayland app ID | #143 (dcb1440) | `daily-smoke.py::Browser.start` reads the X11 class of the window with `xdotool getwindowclassname` and needs the application ID; without `set_prgname` it failed with class `bitter-ui` (2026-12-16). The Wayland app ID is not read back: the smoke test needs X11 | Covered |
| 8 | 0.9.0 | Sites opened by an IP address showed a digit as their New Tab initial | #143 (dcb1440) | `internal_pages.rs::avatars_use_the_host_initial_and_a_stable_hue` | Covered |
| 9 | 0.9.0 | The New Tab grid is centered in wide windows | #141 (d96b3ac) | None: layout only, which only a reviewed screenshot of `branding/screenshots/capture.py` shows; no deterministic test | None |
| 10 | 0.9.0 | The palette's Reload shows its shortcut in the shortcuts list | #141 (d96b3ac) | `shortcut_editor.rs::commands_that_share_a_name_are_listed_once_with_their_keys`; listing the first command of a name instead failed it: Reload Page had no keys (2026-12-16) | Covered |
| 11 | 0.9.0 | Content blocking is not ready until every updated list is compiled | #140 (6ffc6b2) | `content_blocking.rs::the_status_is_not_ready_while_a_list_is_still_being_compiled` holds the second list's compilation back and asserts the status stays *Updating* until both lists are installed | Covered |
| 12 | 0.9.0 | Frames of other sites that answer late are still read | #140 (6ffc6b2) | `automation.rs::frames_of_other_sites_that_answer_late_are_still_read`: a loopback server holds back the frame's document, so the frame misses the first greetings, and then the document of a frame inside it, so the frame's snapshot takes longer than a greeting | Covered |
| 13 | 0.9.0 | `navigate` to an address that never starts loading fails with `NavigationFailed` | #148 (a89c7a3) | `automation.rs::a_navigation_that_never_starts_loading_fails` (the engine is made to drop the load); without the check, `navigate` reported the old page and the test failed (2026-12-16) | Covered |
| 14 | 0.9.0 | The address bar shows the tab's address after its page stops responding | #136 (1cbb20d) | `browser_tests.rs::a_crashed_page_shows_a_recovery_page_and_reloads` | Covered |
| 15 | 0.9.0 | A server redirect away from the web is checked against the navigation policy | #136 (e2e29ef) | `navigation.rs::redirects_stay_on_the_web`, `browser_tests.rs::server_redirects_cannot_reach_files_browser_pages_or_other_applications` | Covered |
| 16 | 0.9.0 | Closed tabs release their web processes under automation | #138 (598fecd) | `automation.rs::a_closed_tab_releases_the_pages_its_network_log_saw` | Covered |
| 17 | 0.9.0 | Control sockets with a path longer than 107 bytes are reached | #120 (b38ccec) | `paths.rs::a_socket_with_a_long_path_is_reached_through_its_directory`, `automation.rs::a_control_directory_with_a_long_path_is_used_all_the_same` | Covered |
| 18 | 0.9.0 | `eval` of a promise that never settles reports a timeout | #113 (e98339c) | `automation.rs::input_and_scripts_change_the_page` | Covered |
| 19 | 0.9.0 | Sign-ins are kept: cookies are stored on disk per profile | #110 (14e2196) | `browser_tests.rs::cookies_are_kept_on_disk_for_the_next_start` | Covered |
| 20 | 0.9.0 | `wait --selector` and `wait --text` look inside frames | #106 (1c2f039) | `automation.rs::frames_of_other_sites_are_read_and_used_and_nothing_leaks_to_pages` | Covered |
| 21 | 0.8.0 | **Make Default** also updates `<desktop>-mimeapps.list` | #72 (f6021f3) | `default_browser.rs::registers_all_defaults_through_gio` (checks `gnome-mimeapps.list`) | Covered |
| 22 | 0.8.0 | The menu of a quick-access pin stays open when the pin is moved or removed | #71 (f8324ca) | `browser_tests.rs::a_pin_menu_stays_open_while_the_pins_are_moved_or_removed` opens a pin's menu, moves and removes pins while it is open, and checks that it stays in the sidebar until it closes | Covered |
| 23 | 0.8.0 | `serde_json` updated for RUSTSEC-2026-0649 | #85 | `cargo audit` in *CI* | CI |
| 24 | 0.7.0 | A restored or reopened History or Bookmarks tab shows its name, not its address, before it loads | #68 (a760615) | `browser_tests.rs::restored_and_reopened_internal_tabs_show_their_names_before_they_load` restores and reopens History and Bookmarks tabs saved with their addresses as titles, and checks their names while the page has not loaded | Covered |
| 25 | 0.6.2 | The release workflow gives the package build the permissions it needs | #65 | The *Release* workflow itself | CI |
| 26 | 0.6.1 | Inside the Flatpak, Preferences never claims Bitter is the default browser | #61 (020be02) | `default_browser.rs::a_sandbox_never_claims_to_be_the_default` | Covered |
| 27 | 0.6.1 | The release check of the portable archive looks in `/usr/local` | #58 (eb819ac) | *Release* job *verify* (`verify-published.sh tarball`) | CI |
| 28 | 0.5.0 | Escape restores the tab's address when an address draft is cancelled | #46 (5fbe9a8) | `daily-smoke.py::check_cancelled_address_draft` | Covered |
| 29 | 0.5.0 | Download and external-address diagnostics omit filenames, paths and raw addresses | #52 (44d79b3) | `daily-smoke.py::check` asserts that saved filenames are not in the log; `app.rs::an_external_address_that_cannot_be_opened_stays_out_of_the_log` captures the log when a window cannot take an external address | Covered |
| 30 | 0.4.0 | `url` updated for RUSTSEC-2026-0592 | #31 (5e56ad5) | `cargo audit` in *CI* | CI |
| 31 | 0.4.0 | Downloaded filter lists over 8 MiB are rejected before they are read | #24 (f276045) | `content_blocking.rs::accept_download_rejects_oversized_lists` | Covered |
| 32 | 0.4.0 | Addresses with `user:pass@` are not recorded in history | #18 (db37456) | `window.rs::recordable_uris_exclude_internal_pages_and_credentials` | Covered |
| 33 | 0.4.0 | Cycling and reordering tabs no longer panic in a workspace with no tabs | #18 (db37456) | `browser_tests.rs::tab_cycling_and_reordering_do_nothing_in_a_workspace_without_tabs`; without the guard of `reorder` it panicked (`min > max`) (2026-12-16). `cycle` no longer divides by the tab count, so it passes without its guard too: that guard is a shortcut | Covered |
| 34 | 0.3.0 | Enter in the command palette runs the highlighted command | #15 (1c26fc4) | `command_palette.rs::palette_filters_selects_and_runs_commands` | Covered |
| 35 | 0.3.0 | Error pages do not show the secure connection icon | #15 (1c26fc4), #14 (48c8f19) | `browser_tests.rs::an_error_page_does_not_show_a_secure_connection` loads an HTTPS loopback address that refuses the connection; without the error page case in `display_address` it showed `channel-secure-symbolic` and failed (2026-12-16) | Covered |
| 36 | 0.2.1 | The release `PKGBUILD` downloads the release's own archive | #12 (95e95f0) | *Packages* job "Arch packages, AUR recipes and pacman repository" builds from the source archive | CI |
| 37 | 0.2.0 | Window background and sidebar text colors in the light scheme | #8 (b5ca504) | None: colors only, which only a reviewed screenshot shows; no deterministic test | None |
| 38 | 0.2.0 | No GTK warning when the window closes with the address bar focused | #11 (d527d7c) | `suggestions.rs::closing_the_window_with_the_address_bar_focused_logs_no_warning` fails on any GLib warning or critical message logged while the window closes (`test_support::LogWatch`); without the `destroy` handler it failed on "Finalizing GtkEntry, but it still has children left" (2026-12-16) | Covered |
| 39 | 0.1.1 | Meson installs the executable and the application icon | #11 | *Packages* builds every package with `meson install` (`packaging/linux/build-stage.sh`) and starts it | CI |

## Fixes to the build, the release and the tests

These pull requests fixed a workflow or a test, not the browser. The check
is the workflow or the test itself; a flaky test is fixed when it stops
failing at random, which no single run proves.

| Pull request | Fix | Check | State |
| --- | --- | --- | --- |
| #29 | The smoke harness retries focusing the window | `daily-smoke.py` in *CI* | CI |
| #31 | Flaky WebKit tests and the `url` advisory blocked `main` | The suite in *CI*; `cargo audit` | CI |
| #58, #59 | The release checks the root tarball install and the versions in the published `.SRCINFO` | *Release* jobs *verify* and *AUR* | CI |
| #60 | The package build is required and auto-merge is limited to `main` | Branch protection, *Packages result* | CI |
| #63 | The website deploy checks the live title and runs after auto-merges | *Website* workflow | CI |
| #95 | Screenshots are PNG without an encoder that needs a sandbox | `automation_capture.rs::png_pictures_are_written_without_the_encoders_of_the_picture_library` runs again in a child process with empty data directories, where gdk-pixbuf (through glycin, as on Arch and Ubuntu 26.04) finds no encoder, as when glycin's sandbox cannot start, and asserts that a PNG is still written | Covered |
| #103 | Website files are readable whatever the umask of the build | *Website* workflow | CI |
| #131, #133 | Two flaky tests; the web processes of a test's pages end when its fixture drops | The suite in *CI* (`test_support::end_web_processes`) | CI |
| #132 | The TLS smoke step asks again when it gets no handshake | `daily-smoke.py` in *CI* | CI |
| #140 | CI flakes and the replaced start tab | `automation.rs::the_first_tab_a_program_opens_takes_over_the_unused_start_tab`, `automation.rs::a_start_tab_with_a_history_is_not_replaced` | Covered |
| #146, #147, #148 | Intermittent failures of the nested frame, automation and smoke tests | The suite and the smoke test in *CI* | CI |

## Gaps for TEST-01.2

TEST-01.2 (2026-12-16) added a check for every row that had **None** or
**Partial**, except two, and each new check failed with its fix undone.

- **None** (8 before): rows 7, 10, 13, 33, 35 and 38 now have a check.
  Rows 9 and 37 stay **None**: they are layout and colors, which only a
  reviewed screenshot of `branding/screenshots/capture.py` shows, and no
  deterministic test exists for them.
- **Partial** (6 before): rows 11, 12, 22, 24 and 29, and #95 in the
  second table. Rows 11 and 12 no longer rely on timing: the test holds
  back the second list's compilation or the frame's answer.
- New bug fixes keep this table current: the pull request template asks
  for the test that fails without the fix.
