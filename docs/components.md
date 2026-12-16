# Component inventory and ownership

The Bitter Browser maintainers own release, compatibility and dependency
decisions for this workspace. Report a functional problem in the project
tracker. Use the [private reporting channel](../SECURITY.md) for security issues.
The [support contract](support.md) defines the release targets.

| Crate | Responsibility and entry points | Decision |
| --- | --- | --- |
| `bitter-core` | Profile startup and locking, SQLite history/bookmarks, settings, sessions and site records | Maintain. Schema changes require migration and recovery tests. |
| `bitter-ui` | Desktop application, address bar, tab/workspace sidebar, native preferences and dialogs, generated history/bookmarks pages, WebKit signals | Maintain. Verify UI changes against the real browser. |
| `bitter-cli` | Installed launcher and argument handling, including `--profile`. Delegates to the desktop application's profiles and running instance; `bitter-cli agent` runs the automation command line of `bitter-agent` | Maintain the launcher contract of CLI-01 (closed) and AGT-12. |
| `bitter-agent` | Automation without GTK: control protocol, client, launcher, `bitter-cli agent` command line and MCP server. The browser's side is in `bitter-ui` (`automation.rs`, `window/automation.rs`, `automation/page.js`) | Maintain. A protocol change raises `PROTOCOL_VERSION`; new tools go in the one tool list. Track in AGT-01 to AGT-14. |
| `bitter-adblock` | Converts supported filter-list rules for WebKit. Browser owns list download, cache and installation | Maintain the supported rule subset. NET-02 owns lifecycle and offline tests. |

## Runtime and dependencies

GTK 4 owns native widgets and file selection. Libadwaita supplies the window,
dialogs and preferences. WebKitGTK owns page rendering, network transport, web
storage and web-process isolation. WebKit's network session uses the
platform proxy and resolver defaults unless Preferences selects no proxy or a
manual one. Bitter Browser has no DNS setting. The browser applies cookie preferences and HTTPS-only navigation
through WebKit. Web Inspector is the supported developer tool. Its runtime follows the package policy in the
support contract. Meson installs the binaries, desktop registration, GSettings
schema and icons. The packages in `packaging/` and `flatpak/` own the
distribution boundary ([architecture](architecture.md)).

The Rust manifests record direct ownership. GTK bindings, tracing, URL parsing,
UUIDs and futures connect the desktop application to its runtime. The storage
crate uses SQLCipher, built into it through rusqlite, TOML and Serde for settings and records,
and OS path, file and locking primitives for the profile. Filter rules use
Serde JSON and are compiled by WebKit. The launcher depends only on `bitter-agent`, whose
dependencies are Serde, Serde JSON and `url`. The checked-in lockfile records transitive versions. Follow the
[dependency and release workflow](ci-release.md) for audit and packaging changes.

## Local state and entry points

The native application owns the profile lock, settings, SQLite databases,
session snapshot, zoom, site permissions and download records. WebKit owns
cookies, origin storage and network cache. GTK/GSettings stores window geometry
and the OS or portal owns access to user-selected files. The
[profile inventory](profile.md) lists location and lifecycle for each store.

Desktop launches and the CLI enter the same GTK application. The address bar,
keyboard shortcuts, sidebar, toolbar and command palette dispatch browsing
actions. Preferences control effective runtime policies. History and bookmarks
read the local databases. Web-origin permissions, downloads and uploads pass
through native handlers. Each profile has its own WebKit network session and its own SQLCipher
databases for history, bookmarks and the profile's documents; the key comes
from the Secret Service, a password or a key file. Private tabs load in a
separate, ephemeral WebKit network session. Product
decisions on extensions, account sync and stored credentials follow the
support contract and their roadmap tasks.
