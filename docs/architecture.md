# Architecture

How Bitter Browser is put together, for a contributor who wants to know
which file to change. It describes version 0.9.1, checked against the
code on 2026-12-16. What each crate owns and who decides about it is in
[Components](components.md); where each file of a profile is, in
[Profiles and local data](profile.md); what confines each process, in
[Sandbox and page boundaries](sandbox.md).

## Crates

The Cargo workspace has five crates. An arrow is a dependency.

```text
bitter-cli ─────────► bitter-agent ◄───────── bitter-ui ──► bitter-core
 (launcher)            (automation,            (the browser)  (profile and
                        no GTK)                    │           storage, no GTK)
                                                   ▼
                                              bitter-adblock
                                              (filter lists, no GTK)
```

| Crate | Builds | Owns | Must not |
| --- | --- | --- | --- |
| `bitter-core` | a library | Profile directories and their locks (`paths.rs`), the list of profiles (`profiles.rs`), the encrypted databases (`vault.rs`, `storage.rs`), history and its search (`history.rs`), bookmarks, settings (`config.rs`), the session snapshot (`session.rs`), small records such as zoom, site permissions and the download list (`records.rs`), download names (`downloads.rs`), export and import (`backup.rs`), moving the files of earlier versions (`migrate.rs`) | Use GTK or WebKit. Its tests run without a display |
| `bitter-adblock` | a library | Converting Adblock Plus filter lists into WebKit content-blocker rules (`lib.rs`) | Download or store anything: the browser does that |
| `bitter-agent` | a library | Everything automation clients and the browser share: the control protocol (`protocol.rs`), the control directory and token (`paths.rs`), a client (`client.rs`), starting a browser (`launch.rs`), the tool list (`tools.rs`), the `bitter-cli agent` command line (`cli.rs`), the MCP server over standard input and output (`mcp.rs`) and over HTTP (`mcp_http.rs`) | Use GTK or WebKit, so a client needs none of the browser's libraries |
| `bitter-ui` | the `bitter-ui` executable | The browser: the GTK application, the window, tabs, sidebar, toolbar, preferences, the browser's own pages, navigation policy, downloads, permissions, content blocking, the keyring, the sandbox checks, the browser's side of automation, the web process extension (`src/automation/webext.c`, built by `build.rs`) | Put storage logic here that `bitter-core` can hold and test without a display |
| `bitter-cli` | the `bitter-cli` executable | Passing addresses and options to `bitter-ui`; `bitter-cli agent …` runs the command line of `bitter-agent` | Open a profile: `bitter-ui` keeps the profiles |

`meson.build` builds both executables with Cargo and installs them with the
desktop file, the metainfo, the GSettings schema and the icons from
`crates/bitter-ui/data/`. The packages are made from that in `packaging/`
and `flatpak/` ([Distribution](distribution.md#maintainer-guide)).

## Processes

```text
 desktop, terminal, AI agent
        │                      │
        ▼                      ▼
   bitter-cli ──exec──►   bitter-ui  ◄──── control socket ──── bitter-cli agent / MCP server
                          (the browser:     (only with           (bitter-agent; starts a
                           window, profile,  --automation)         browser when none runs)
                           policy)
                             │
            ┌────────────────┼──────────────────────┐
            ▼                ▼                      ▼
   WebKitNetworkProcess   WebKitWebProcess …    Xvfb or gtk4-broadwayd
   (HTTP, TLS, cookies,   (pages; inside         (only with --headless)
    cache; not confined)   bubblewrap, with
                           xdg-dbus-proxy;
                           + the browser's
                           extension under
                           --automation)
```

| Process | Started by | Code |
| --- | --- | --- |
| `bitter-ui` | The desktop file, `bitter-cli`, or an automation client (`bitter_agent::launch`) | `crates/bitter-ui/src/main.rs`, `app.rs`. One GTK application per D-Bus session: a second start hands its addresses to the running one |
| `WebKitWebProcess`, with `bwrap` and `xdg-dbus-proxy` | WebKitGTK, for pages | Not ours. The browser only prepares the environment (`sandbox.rs`) |
| `WebKitNetworkProcess` | WebKitGTK, for the network sessions of the browser | Not ours. The browser makes the sessions (`BitterWindow::new` and `Browser::session_for` in `window.rs`) |
| `Xvfb` or `gtk4-broadwayd` | `bitter-ui --headless` | `headless.rs` |
| `bitter-cli agent …`, the MCP server | A person, a script or an AI agent tool | `crates/bitter-agent` |

Inside `bitter-ui`, threads that are not GTK's are few: the search of the
address bar (`suggestion_worker.rs`) and, while an automation client slows
the network down, a forward proxy on loopback
(`automation/throttle.rs`).

## Startup

1. `main.rs` drops the variables that loosen WebKit's sandbox, while the
   process has one thread, and starts a private display for `--headless`.
2. `app.rs` checks that bubblewrap can make a sandbox
   (`sandbox::preflight`), reads the automation options, and reads the list
   of profiles.
3. `profile_session.rs` finds the profile's key (keyring, password or key
   file; `keyring.rs`, `profile_gate.rs`), opens its encrypted databases,
   and moves the files of earlier versions into them.
4. `window.rs` (`BitterWindow::new`) builds the window: it restores the
   session, makes the profile's WebKit network session with its own data
   and cache directories, the engine settings, site permissions, content
   blocking and downloads.
5. With `--automation`, `automation/webext.rs` installs the web process
   extension before the first page, and `automation.rs` opens the control
   socket.

## Where data lives

| Data | Kept by | Code |
| --- | --- | --- |
| History, bookmarks, settings, session, zoom, site permissions, blocking exceptions, download list | The browser, in the profile's SQLCipher databases below `$XDG_CONFIG_HOME/bitter-browser/profiles/<id>/` | `bitter-core`: `vault.rs`, `history.rs`, `bookmarks.rs`, `config.rs`, `session.rs`, `records.rs` |
| The key of a profile | The Secret Service, the person's password, or a key file | `bitter-ui/src/keyring.rs`, `profile_session.rs`; `bitter-core/src/vault.rs` |
| The list of profiles | A plain file, needed before any profile is unlocked | `bitter-core/src/profiles.rs` |
| Cookies, site storage, cache, favicons | WebKit, in the profile's web data and cache directories, not encrypted | Directories from `bitter-core/src/paths.rs`, given to WebKit in `window.rs` |
| Filter lists and compiled filters | The browser, shared by all profiles | `bitter-ui/src/content_blocking.rs` |
| The `Agent` profile and the profiles of automation sessions | The browser, in `bitter-browser/automation` of the same three directories | `bitter-ui/src/app.rs` |
| The control socket, its token and the call log | The browser, in the control directory (`$XDG_RUNTIME_DIR/bitter-browser` by default) | `bitter-agent/src/paths.rs`, `bitter-ui/src/automation.rs` |
| Window size | GSettings | `bitter-ui/src/window/window_state.rs` |
| Downloaded files | The XDG download directory, or where the person chooses | `bitter-ui/src/downloads.rs` |

The full list with every path is in
[Profiles and local data](profile.md#where-things-are).

## Main paths

### A navigation

1. Text typed in the address bar (`toolbar/omnibar.rs`,
   `window/suggestions.rs`) goes to `navigation_target` in `window.rs`,
   which makes it an address or a search and refuses schemes it does not
   load. Links from other applications enter through `external_uri`.
2. `Browser::navigate` loads it in the tab's view; the browser's own pages
   (`bitter://history`, `bitter://bookmarks`, the New Tab page) are HTML
   made by `internal_pages.rs` and loaded with `load_html`.
3. Every navigation a page starts, and every redirect, reaches the
   `decide-policy` handler in `window.rs`, which asks
   `navigation::decide` or `navigation::decide_redirect`
   ([navigation policy](navigation-policy.md)). Under automation,
   `agent_may_load` applies the session's list of hosts first.
4. The request goes through WebKit's network process. HTTPS-only mode
   (`https_only.rs`) upgrades plain HTTP; a certificate error shows a
   blocking page (`load-failed-with-tls-errors` in `window.rs`).
5. When the load finishes, the history (`bitter-core/src/history.rs`,
   not for a private tab) and the session snapshot (`session_writer.rs`)
   are written.

### A download

1. A response that is an attachment, or a type the engine cannot show,
   becomes a download (`decide_response` in `window.rs`).
2. `Downloads::track` in `downloads.rs` picks the destination: the
   download directory with a safe, unique name from
   `bitter-core/src/downloads.rs`, or a file chooser when the preference
   asks for one.
3. The row in the toolbar's list shows progress; the result is kept in the
   profile's download list, unless the tab was private.

### An automation call

1. A client (`bitter-cli agent`, the MCP server, or any program) connects
   to `agent.sock` in the control directory and sends `session.hello` with
   the token. The protocol is JSON-RPC 2.0, one message per line
   ([Automation](agents.md#the-control-protocol)).
2. `automation.rs` checks the peer's user and the token, parses the call
   (`bitter_agent::protocol::Call`) and logs its name.
3. `Browser::automate` in `window/automation.rs` runs it on the window: on
   tabs, on pages through the scripts of `automation/page.js` in a script
   world of their own, on the network through `window/automation_net.rs`
   and the web process extension.
4. The answer goes back on the same line-based connection; the MCP server
   turns it into a tool result and marks page text as data.

A new tool is added once, in `bitter-agent/src/tools.rs`, with its call in
`protocol.rs` and its handler in `window/automation.rs`; the reference
[Automation tools](agent-tools.md) is generated from that list.

## Finding the file for a change

| To change | Start in |
| --- | --- |
| Which addresses a page may open | `crates/bitter-ui/src/navigation.rs` and its tests; then [navigation-policy.md](navigation-policy.md) |
| What a profile stores, or a migration | `crates/bitter-core/src` (`vault.rs`, `storage.rs`, the store's own file) |
| A preference | `crates/bitter-core/src/config.rs` and `crates/bitter-ui/src/preferences.rs` |
| A browser page (History, Bookmarks, New Tab) | `crates/bitter-ui/src/internal_pages.rs` |
| The sidebar, tabs, workspaces, folders, pins | `crates/bitter-ui/src/sidebar/`, `window/organize.rs` |
| Split view, unloading tabs | `window/split.rs`, `window/unload.rs` |
| Permissions, pop-ups, context menu, engine settings | `crates/bitter-ui/src/webview/permissions.rs`, `window/web.rs` |
| Downloads | `crates/bitter-ui/src/downloads.rs`, `crates/bitter-core/src/downloads.rs` |
| Content blocking | `crates/bitter-ui/src/content_blocking.rs`, `crates/bitter-adblock` |
| Native Bitter DevTools | `window/inspector.rs`, `window/panels.rs`, `window/panels/network.rs`, `window/panels/debug.rs`, `window/console_panel.rs`, `window/panel_list.rs` (the lists the panels share) |
| A command or shortcut | `crates/bitter-ui/src/commands.rs`, `crates/bitter-core/src/keybindings.rs` |
| The sandbox checks | `crates/bitter-ui/src/sandbox.rs`, `scripts/sandbox-probe.py` |
| An automation tool or the MCP server | `crates/bitter-agent/src/tools.rs`, `protocol.rs`, `mcp.rs`; `crates/bitter-ui/src/window/automation*.rs` |
| Packages | `packaging/`, `flatpak/`, `.github/workflows/packages.yml` ([ci-release.md](ci-release.md)) |

Browser tests that drive the real window are in
`crates/bitter-ui/src/window/browser_tests.rs`; the scenarios on the built
or installed browser are in `scripts/daily-smoke.py`. How to run them is
in [AGENTS.md](../AGENTS.md#checks-before-every-push).
