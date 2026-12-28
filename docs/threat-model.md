# Browser threat model

Scope revision 2, for version 0.9.1 (written on 2026-12-16). It replaces
revision 1 of the 0.4 release series. Each row names the test, script or
CI job that checks it, or the task that is still open. Where a row says
"open", nothing in the repository checks that part yet.

## Scope

**Who and where.** A person on desktop Linux, using an ordinary account
without special privileges, on a configuration of the
[support contract](support.md#matrix): the native packages on their
distributions, on x86-64 and aarch64, under X11 or Wayland. The Flatpak is
built and tested; its sandbox is checked in CI (SEC-01.4), but it is not
supported under the [sandbox decision](sandbox.md#decision-by-configuration), so the rows
below hold for it only where they say so.

**Assets.** The person's files; each profile's history, bookmarks,
settings, session, site permissions and download list; the website data
kept by the engine (cookies and sign-ins, site storage, cache); control of
the camera, microphone, location and screen; and, under automation, what a
program can do in the browser on the person's behalf.

**Profiles, workspaces and private tabs.**

- A **profile** is one person's browser. Each profile has its own
  SQLCipher databases with its own key, and its own persistent WebKit
  network session, whose cookies, site storage and cache are in
  directories of that profile alone (`BitterWindow::new` in
  `crates/bitter-ui/src/window.rs`; paths in
  [Profiles and local data](profile.md#where-things-are)). One profile is
  open in a browser at a time, and its directories are locked while it is
  (`locks_and_reopens_an_isolated_profile_with_legacy_paths`,
  `profiles_are_separate_and_can_be_created_switched_renamed_and_removed`).
- **Workspaces** are groups of tabs inside a profile. They share the
  profile's network session, so they share its cookies, site data and
  permission answers.
- **Private tabs** load in a second, ephemeral network session, made with
  the first private tab and discarded with the last
  (`Browser::session_for`;
  `private_tabs_keep_no_history_cookies_zoom_or_session_entry`).
- **Automation** uses profiles of its own, the `Agent` profile and those of
  named and temporary sessions, kept apart from the person's profiles
  ([Automation](agents.md#safety-model)).

## Boundaries

Each row names its regression tests or a manual check in the last column.
Use the exact test or smoke function name in backticks. During the test
run, `scripts/check-threat-model.py` checks the table against the compiled
workspace and smoke scenarios.

### Web content

| Boundary | Threat and assets at risk | Controls | Checked by, or open |
| --- | --- | --- | --- |
| Remote page → web process → the rest of the system | A malicious page, or code that took over a web process through a flaw of the engine, tries to read the person's files or the profile, or to talk to other applications. | WebKit runs every web process inside bubblewrap, with user, mount, PID and network namespaces, a seccomp filter, no new privileges and a bus proxy; the home directory and the profile are not in it. The browser drops the variables of the environment that would turn the sandbox off and does not start where the sandbox cannot be made (`crates/bitter-ui/src/sandbox.rs`). What a web process can still reach (devices, the display socket, a registry directory) is listed in [Sandbox and page boundaries](sandbox.md#what-a-web-process-can-still-reach). | The sandbox probe (`scripts/sandbox-probe.py`): every native package on x86-64 and aarch64 under X11 (*Packages*, `sandbox`), the installed `.deb` on the Ubuntu runner's own kernel (*Packages*, `smoke`), the development build under X11, Wayland and Broadway (*CI*, `x11` and `wayland`). `sandbox::tests` and the smoke scenario `sandbox_refusal` for a system that cannot make the sandbox. The Flatpak probe checks both layers on both architectures. Failure of the inner sandbox is outside support. |
| Remote site → WebKit's network process | A flaw in what reads the network (HTTP, TLS, cookies, cache) is used by a site. | None of the browser's. WebKitGTK does not confine its network process: it runs with the account's access and is part of the trusted base below. Engine updates are the only defense ([runtime policy](support.md#runtime-policy)). | Observed by the probe on 2026-12-12 ([The processes](sandbox.md#the-processes)). Manual check with `scripts/sandbox-probe.py` on each engine upgrade. Compare the network process section with the previous report and revisit the trusted base if isolation changes. |
| Page → navigation, new windows and other applications | A page opens local files, the browser's own pages or another application, or opens windows without a click. | The [navigation policy](navigation-policy.md): `crates/bitter-ui/src/navigation.rs` decides every navigation a page starts and every redirect; addresses typed and links from other applications are checked where they enter. | `navigation::tests` (`web_pages_cannot_reach_files_or_browser_pages`, `other_applications_need_a_click_and_a_question`, `redirects_stay_on_the_web` and others), the browser tests `a_hostile_page_cannot_reach_browser_pages_files_or_other_applications` and `window::sandbox_tests`, and the smoke scenario `page_boundaries`. Open: the independent review of the policy (SEC-02, owner). |
| Saved titles and addresses → the browser's own pages → native actions | A page supplies text that later shows in History, Bookmarks or the New Tab page, or tries to start one of their actions. | Generated pages escape every saved value, link only web and file addresses and carry a strict Content Security Policy (`crates/bitter-ui/src/internal_pages.rs`). An action runs only from the list page it belongs to, and only on a click. | `internal_pages::tests` (`hostile_profile_values_are_escaped_and_not_linked`, `every_internal_page_carries_the_strict_content_policy`, `each_list_removes_entries_through_its_own_page_only`), `only_a_list_page_may_run_its_own_internal_actions`, and the browser test `hostile_titles_and_addresses_cannot_script_internal_pages`. Closed as SEC-03 ([completed tasks](completed-tasks.md)). |
| Remote network → navigation and subresources | A network intermediary serves an untrusted certificate or attempts a secure-to-insecure downgrade. | WebKit validates certificates against the system trust store; the browser replaces a refused page with a blocking view that names the reason and has no bypass, and the site gets no request. WebKit blocks scripts, style sheets, frames and `fetch` over plain HTTP on secure pages and upgrades images; a redirect from HTTPS to HTTP is followed and shown as not secure, or, with the optional HTTPS-only mode, replaced by its HTTPS version before the plain request leaves; the mode upgrades every page that way, however it is opened, through a content filter of the engine (SEC-10). Revocation is not checked: a revoked certificate is accepted until it expires. Verified against a disposable trusted authority on loopback by `window::tls_tests` and the smoke test (SEC-04); results in [Secure connections](navigation-policy.md#secure-connections). | `window::tls_tests` and `window::https_only_tests` against a disposable authority trusted only on loopback (`scripts/test-authority.sh`): each kind of invalid certificate, mixed content, and downgrades with HTTPS-only mode off and on; `https_only::tests`; smoke scenarios `untrusted_certificate` and `trusted_authority`. Results in [Secure connections](navigation-policy.md#secure-connections). Closed as SEC-04 and SEC-10. |
| Web origin → device and notification requests | A site tries to use the location, camera, microphone or screen, or to inherit another origin's answer. | The browser asks for each supported request, remembers answers by origin, forgets an unused "Allow" after 90 days, and never remembers screen sharing. The devices themselves are inside the web process sandbox whatever a site was allowed ([sandbox](sandbox.md#what-a-web-process-can-still-reach)). | `site_permissions_persist_per_origin_and_reject_non_web_origins`, `unused_grants_expire_but_blocks_and_notifications_do_not`, the browser tests `permission_questions_show_a_bar_and_answers_are_remembered_for_the_site` and `private_tabs_do_not_remember_permission_answers`, and the smoke test. Open: real devices, native and Flatpak, Wayland and X11 (SEC-05, owner). |
| Website → download destination or upload chooser | An untrusted file name collides with local files, or a page tries to select a file the person did not choose. | The browser makes a safe, unique name inside the download directory and never replaces a file (`crates/bitter-core/src/downloads.rs`). GTK handles file selection; in the Flatpak the desktop's file chooser portal does, and grants the browser the chosen file only. | `downloads::tests` in `bitter-core` (`destinations_never_reuse_existing_names`, `server_names_become_one_visible_component`) and `files_are_saved_with_safe_unique_names_and_failures_are_listed` in `bitter-ui`; the smoke test downloads a file. On the installed Flatpak, `portal_downloads` and `portal_file_chooser` in `scripts/daily-smoke.py`: a hostile name, a place and a file chosen through the portal, and a closed chooser. |
| Remote filter list → conversion and WebKit compilation | Broken or oversized list content disables blocking or uses up resources. | Lists are downloaded in an ephemeral session, apart from the person's downloads and cookies; a list too large or without the form of a filter list is refused, and the last good one is kept (`crates/bitter-ui/src/content_blocking.rs`). The converter keeps a defined subset and skips the rest (`crates/bitter-adblock`). | `accept_download_rejects_oversized_lists`, `maintained_lists_are_downloaded_checked_kept_and_refreshed`, the `bitter-adblock` tests, and the smoke scenario `network_blocking`. Closed as NET-02. |

### The profile on disk

| Boundary | Threat and assets at risk | Controls | Checked by, or open |
| --- | --- | --- | --- |
| Disk, backup or another person at the computer → profile | Someone copies the profile's files, or opens the browser as another profile. | History, bookmarks, settings, session (with the addresses of open tabs, including the paths of local files), permissions and the download list are in SQLCipher databases, one key per profile, kept in the Secret Service, derived from a password, or (by explicit choice) in a key file ([Encryption](profile.md#encryption)). A keyring key does not protect from programs running as the user; a password does until the profile is unlocked. Website data kept by WebKit is separate per profile and not encrypted. | `a_vault_is_unreadable_without_its_key_and_holds_no_plain_text`, `unlocking_opens_encrypted_databases_and_rejects_another_key`, `changing_the_key_re_encrypts_every_database_or_none`, and the keyring tests in `crates/bitter-ui/src/keyring.rs` against a fake Secret Service. |
| Local process of another account, or an interrupted write → profile | Another account reads the profile, or a crash leaves it damaged. | Directories for the owner only (`0700`), locked while open; files read without following links and size-capped; writes made beside and renamed; versioned migrations that roll back. | `bitter-core` tests: `rejects_relative_bases_symlinks_and_non_directories`, `rejects_a_lock_symlink_without_changing_the_target`, `preserves_corrupt_and_future_snapshots`, `disk_full_rolls_back_schema_and_version_and_allows_retry`, `interrupted_save_and_external_edits_keep_the_original_and_effective_values`; the browser test `a_damaged_session_file_is_kept_and_the_browser_starts_fresh`. |

### Automation

Automation is the browser driven by a program: the `bitter-cli agent`
command line, the MCP server, or a client of the control protocol
([Automation](agents.md)). Each row is one boundary of it.

| Boundary | Threat and assets at risk | Controls | Checked by, or open |
| --- | --- | --- | --- |
| Program on this machine → control socket | A program, or another account, drives a browser it should not. | The browser listens only when started with `--automation` (or for a window the person allowed, below). The socket is in a directory of the user alone; the browser checks the peer's user and a token that is new at each start and kept in a file for its owner only. Calls are logged by name, without their content. | `automation_is_asked_for_with_its_own_options`, `only_a_peer_of_the_same_user_may_connect`, `clients_without_the_token_and_broken_requests_are_refused`, `the_directory_and_the_token_are_for_the_owner_only`, `what_clients_do_is_recorded_without_what_they_send`. |
| Client → the person's profiles and data | A client reads the person's history or sign-ins, or acts where they are signed in. | Automation opens the profile `Agent` (or one of a named or temporary session), kept in directories apart from the person's profiles, so it never opens their list of profiles or their keyring. More is granted only when the browser starts (answering sites' permission requests, local files, the browser's own pages, any upload, or one of the person's profiles; all of them with `--yolo`), never from inside a session. A client with every grant and the person's profile can do in the browser what the person can: those grants are for trusted programs only. | `automation_opens_its_own_profile_and_a_control_socket`, `sessions_have_their_own_profiles_and_temporary_ones_are_removed`, `what_the_person_grants_decides_what_a_client_may_do`, `the_window_says_what_was_granted`. |
| Client → web content | A client opens files or the browser's own pages, leaves the sites it was given, or gives pages files of the person. | A client can open only `http:` and `https:` addresses and cannot read or use the browser's own pages. A session can be limited to a list of hosts, which then holds for the links and redirects of pages too. Pages get only files of a folder named when the browser starts, checked after links are followed. Page dialogs are answered by the client's rule, or held for it, and recorded; they are not shown. Sites are refused what they ask for unless the person granted that. | `what_the_person_grants_decides_what_a_client_may_do`, `a_session_limited_to_hosts_loads_nothing_else`, `a_list_of_hosts_limits_automation_to_them_and_their_subdomains`, `typing_dragging_forms_and_uploads_work_by_script`, `dialogs_and_permission_requests_wait_for_the_answer_of_the_client`, `a_hostile_page_shows_only_what_a_person_sees_and_leads_nowhere_forbidden`. |
| Client → sign-ins | A client reads the values of cookies that sign in as the person. | Lists of cookies and of request headers give the length of a value, not the value. A person can ask for values on the command line; the MCP server never gives them, whatever its client asks. A storage state file holds sign-ins: the command line writes it for its owner only and never prints it, and the MCP server has no tool for it; the log names a call that loads one without its values. To share the sign-ins of chosen sites with the `Agent` profile, the person's open window asks, the default answer is to refuse, and only their click writes those cookies to a file for their user only, which the command loads and removes. Anything that drives that profile can then act as them on those sites. | `a_model_cannot_ask_for_what_only_the_command_line_gives`, `the_storage_state_goes_to_a_private_file_and_back_without_being_printed`, `the_storage_state_is_saved_and_loaded_into_cookies_and_local_storage`, `sign_ins_are_shared_only_after_the_person_allows_it`, `shared_sign_ins_are_the_cookies_the_sites_get`. |
| Program → the person's own open window (`attach`) | A program takes control of the window the person uses. | The browser asks in that window; the default answer is to refuse, and only the person's click on **Allow** opens a control socket for that window, in a place of its own, until the program ends it or the window closes. A program that runs as the person could answer for them with synthetic input on some desktops; it could equally read the profile's files, so this is the boundary of the user account, not a new one. | `a_window_is_attached_to_when_the_person_allows_it` and the smoke scenario `attached_window`. |
| Web page → AI agent and its client | A page gives instructions to an agent that reads it (prompt injection), reads what the client reads in its frames, or reaches the MCP server through the person's browser. | The MCP server marks page text as data, in a frame a page cannot end. Frames of other sites are read through a script world of their own and answer only for a token derived from a per-browser secret and the frame's origin, over a message port; a page can neither ask its frames this way nor hear the answers. Over HTTP the MCP server listens on 127.0.0.1 only, asks for a token that is new at each start and kept in a file for its owner, and refuses requests whose `Host` is not this machine or whose `Origin` is a page of another site (DNS rebinding). A program running as the same user can read the token. Prompt injection is reduced, not prevented: an agent that follows a page's text can still act in the `Agent` profile. | `page_content_is_marked_and_screenshots_are_images`, `page_text_is_framed_so_a_page_cannot_end_its_own_frame`, `frames_of_other_sites_are_read_and_used_and_nothing_leaks_to_pages`, `requests_without_the_token_or_from_elsewhere_are_refused`, `loopback_names_and_the_token_file`. |
| Automation's own parts on the machine | The pieces automation adds give other programs a way in, or touch the person's display. | Real pointer and key input goes only to the private display of headless mode. Its X server takes a free display number from `:99` up, as its lock file decides, never a desktop's, and accepts only clients with the browser's own cookie. Where headless mode uses Broadway instead of Xvfb, the display daemon's web side gets a Unix socket in a directory of the user alone instead of a TCP port on every address. The browser's own web process extension is loaded only under automation; it is embedded in the browser's executable and reads nothing but a rules file in the browser's private directory. While a client throttles the network, a forward proxy listens on loopback that any local program could use until throttling ends; it gives no access the program does not already have. The window is marked as automated. | `on_its_own_display_input_is_real`, `the_x_server_gets_a_number_its_lock_file_decides_and_a_cookie_of_its_own`, `the_broadway_daemon_gets_a_free_display_and_a_private_socket_for_web_clients`, `with_the_extension_rules_reach_every_request`, `the_embedded_library_is_a_shared_object`, the `throttle` tests, `the_window_says_what_was_granted`. |

## Trusted computing base

The operating system, GTK, WebKitGTK (with its network process), the
package runtime, the browser process and the account that runs it. A
compromised system, an attacker with root or with access to that account,
or an unpatched flaw of the engine that escapes its sandbox can defeat the
boundaries above. Directory permissions keep out other accounts; the
encryption of a profile does not protect it from its own account while the
key is available (see [Encryption](profile.md#encryption)).

The native packages run with the person's account and its permissions. The
Flatpak adds its application sandbox around the whole browser, as a second
layer around WebKit's. Its manifest grants the network, the IPC namespace,
the Wayland socket and X11 as a fallback, the graphics devices, PulseAudio,
the download directory and the Secret Service
(`flatpak/br.com.bebitterbebetter.browser.Bitter.json`). The reason for each
permission, and what a web process is confined by inside the Flatpak, are
in [Inside the Flatpak](sandbox.md#inside-the-flatpak) (SEC-01.4).

## Private tabs, extensions and telemetry

Private tabs write no history, session entry, zoom level or permission
answer, and the saved download list does not name their downloads
(`private_tabs_keep_no_history_cookies_zoom_or_session_entry`,
`private_tabs_do_not_remember_permission_answers`, the smoke scenario
`private_browsing`). They do not hide activity from websites, the network
or another process running as the same user while the tabs are open. On
the Flatpak they are not checked yet (SEC-07.1).

Browser extensions, a password manager and account sync are outside the
product ([support contract](support.md#product-scope)). The browser has no
product telemetry. Logging is described in
[Security logging](security-logging.md), a draft until SEC-08, and
reporting in the [security policy](../SECURITY.md).

## Review and acceptance

An independent reviewer must check this model against the navigation,
profile, WebKit and packaging implementations, including the assumptions
about internal page origin, the sandbox and portal access. Findings and
what was done with each are recorded here under PRD-02 (owner track) and in
the linked security tasks of the [task list](../TASKS.md). The review and
the runtime checks above that are still open are production release gates.
