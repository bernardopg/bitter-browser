<p align="center">
  <img src="docs/assets/banner.svg" alt="Bitter Browser: a focused, native web browser for the Linux desktop" width="100%">
</p>

<p align="center">
  <a href="https://github.com/bernardopg/bitter-browser/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/bernardopg/bitter-browser/ci.yml?branch=main&style=flat-square&label=CI&logo=githubactions&logoColor=white"></a>
  <a href="https://github.com/bernardopg/bitter-browser/actions/workflows/codeql.yml"><img alt="CodeQL" src="https://img.shields.io/github/actions/workflow/status/bernardopg/bitter-browser/codeql.yml?branch=main&style=flat-square&label=CodeQL&logo=github"></a>
  <a href="https://github.com/bernardopg/bitter-browser/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/bernardopg/bitter-browser?style=flat-square&color=8b7bff"></a>
  <a href="LICENSE"><img alt="License: MPL-2.0" src="https://img.shields.io/badge/license-MPL--2.0-4a4382?style=flat-square"></a>
  <img alt="Rust 2024 edition" src="https://img.shields.io/badge/Rust-2024_edition-dea584?style=flat-square&logo=rust&logoColor=white">
  <img alt="Platform: Linux" src="https://img.shields.io/badge/platform-Linux-2d2858?style=flat-square&logo=linux&logoColor=white">
  <a href="https://github.com/sponsors/bernardopg"><img alt="Sponsor" src="https://img.shields.io/badge/sponsor-%E2%9D%A4-ea4aaa?style=flat-square&logo=githubsponsors&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://browser.bebitterbebetter.com.br/"><b>Website</b></a> ·
  <a href="#install"><b>Install</b></a> ·
  <a href="#features"><b>Features</b></a> ·
  <a href="#for-ai-agents"><b>AI agents</b></a> ·
  <a href="#build-from-source"><b>Build</b></a> ·
  <a href="#documentation"><b>Docs</b></a> ·
  <a href="ROADMAP.md"><b>Roadmap</b></a> ·
  <a href="#support"><b>Support</b></a>
</p>

<p align="center">
  <img src="site/assets/screens/hero-1600.webp" alt="Bitter Browser in the dark color scheme reading an essay with tabs in the sidebar, and a second window showing the New Tab page" width="100%">
</p>

Bitter Browser is a web browser for the Linux desktop, built with Rust, GTK 4,
libadwaita and WebKitGTK 6. Tabs live in a vertical sidebar, split across five
workspaces, and the interface follows the GNOME design language. It is also
a browser for AI agents: Claude Code, Codex, Gemini CLI, pi and other agent
tools drive it through its MCP server, in a profile of their own.

Website and documentation: <https://browser.bebitterbebetter.com.br/>

> [!WARNING]
> Bitter Browser is **experimental** and has not had an independent security
> review. Read the [security policy](SECURITY.md) and the [roadmap](ROADMAP.md)
> before relying on it for sensitive browsing.

## Features

| | |
| --- | --- |
| **Workspaces** | *Main* and *Second* keep their own tab order and selected tab. |
| **Profiles** | Each profile has its own settings, history, bookmarks, tabs, sign-ins and site data, in encrypted databases unlocked by the system keyring or by a password. |
| **Folders and pins** | Group tabs in folders with a name, an emoji and a color, pin a folder to keep it across restarts, and keep sites one click away in a quick-access grid (Ctrl+Shift+B). |
| **Private tabs** | Ctrl+Shift+N opens a tab that keeps no history, cookies, site data or download record. |
| **Session restore** | Reopens your tabs after a normal exit or a crash, and loads only the selected tab at startup. |
| **Smart address bar** | Suggestions from local history, bookmarks and open tabs, queried off the UI thread. |
| **Navigation feedback** | Loading progress, Stop, and native error pages with *Try Again*. |
| **Tab control** | Reopen closed tabs, reorder from the keyboard, open links in the background, site icons. |
| **New Tab page** | Your sites with their icons, in the order you choose (drag, move, edit, remove, add), or the most visited; or any web address instead. |
| **Your own shortcuts** | Change, remove or restore every keyboard shortcut; conflicts are shown, and each profile keeps its own. |
| **Split view** | Two tabs side by side with a divider you can drag (Ctrl+Alt+S, or **Open in Split View** in a tab's menu); the pane in use drives the toolbar, and the pair is restored with the session. |
| **Automation** | Scripts and AI agents drive a separate `Agent` profile, beside your own browser, through `bitter-cli agent`: tabs, page snapshots with element references, Markdown, values by schema, input, the console and the network, mocked, redirected and rewritten requests, screenshots, PDF, traces, named sessions, a headless mode and an MCP server over standard input and output or HTTP. Your own window is controlled only after you allow it in the window ([guide](docs/agents.md), [tools](docs/agent-tools.md)). |
| **Memory saver** | Unload tabs by hand or after an idle time you choose; they load again with their history, and pages with typed text, sound or calls stay loaded. |
| **Downloads** | Saved to your downloads folder under safe, unique names, or where you choose, with progress, cancel and open. |
| **Layout and Zen Mode** | Comfortable, Compact and Ultra Compact densities, a sidebar and toolbar that hide until you point at the window edge (Ctrl+Alt+Z for both), and optional toolbar buttons. |
| **Page tools** | Find in page, per-site zoom, printing and full screen for the browser, videos and pages. |
| **Sign-in pop-ups** | Pages opened with `window.open` become tabs that keep `window.opener`, so "Sign in with…" and payment windows work. |
| **Site permissions** | Sites ask before using notifications, location, camera, microphone or the clipboard; answers are remembered per site and can be changed from the address bar or preferences. |
| **Content blocking** | Blocks ads and trackers with EasyList and EasyPrivacy, compiled by WebKit and refreshed every few days, with a per-site switch. |
| **HTTPS-only mode** | Loads sites over HTTPS and asks before opening a site that has no secure version. |
| **Privacy controls** | Cross-site tracking prevention, third-party cookie blocking and clearing history, cookies, cache and downloads by time range, or single pages from the History page. |
| **Context menu** | Open links and images in a new or background tab, and search the selected text. Hovered links show their address. |
| **Developer tools** | [Bitter DevTools](docs/developer-tools.md) has an editable box model, Grid and Flexbox overlays, Console, Network, Storage and Performance. F12 or Ctrl+Shift+I toggles the native dock; Ctrl+Shift+C picks an element. |
| **Desktop integration** | Opens links from other applications in the running window; `bitter-cli` launches it from scripts and terminals, with shell completions and a manual page. |
| **Native preferences** | General, appearance, privacy, permissions and advanced pages, saved immediately and atomically. |
| **Local data** | History, bookmarks, settings and the session in SQLCipher-encrypted databases with versioned migrations, in a locked XDG profile; bookmarks and history can be exported and imported. |

<table>
  <tr>
    <td width="50%"><img src="site/assets/screens/palette-1600.webp" alt="The command palette filtering tab commands over a documentation page, dark color scheme"></td>
    <td width="50%"><img src="site/assets/screens/privacy-1600.webp" alt="The Privacy page of Preferences with ad and tracker blocking turned on, light color scheme"></td>
  </tr>
  <tr>
    <td align="center"><sub>Command palette · Ctrl+K</sub></td>
    <td align="center"><sub>Privacy on by default</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="site/assets/screens/split-1600.webp" alt="Two tabs side by side in the split view, dark color scheme"></td>
    <td width="50%"><img src="site/assets/screens/devtools-1600.webp" alt="Bitter DevTools docked under a documentation page, dark color scheme"></td>
  </tr>
  <tr>
    <td align="center"><sub>Split view · Ctrl+Alt+S</sub></td>
    <td align="center"><sub>Bitter DevTools in the tab · F12</sub></td>
  </tr>
</table>

## Install

```sh
curl -fsSL https://browser.bebitterbebetter.com.br/install.sh | sh
```

The installer picks the native package for your distribution, checks its
SHA-256 checksum before installing, and sets up the signed repository, so
the browser updates with the rest of the system. Or choose a channel:

| System | Command |
| --- | --- |
| Arch Linux (AUR) | `yay -S bitter-browser` (source) or `yay -S bitter-browser-bin` (prebuilt) |
| Arch Linux, Arch Linux ARM (pacman) | the installer above, or [add the signed repository](docs/distribution.md#arch-linux-pacman-repository) by hand |
| Debian 13, Ubuntu 26.04, Linux Mint 23 | [the signed APT repository](docs/distribution.md#debian-ubuntu-and-linux-mint), or the `.deb` |
| Fedora 44 | [the signed RPM repository](docs/distribution.md#fedora), or the `.rpm` |
| openSUSE Tumbleweed | [the same RPM repository](docs/distribution.md#opensuse-tumbleweed), with `zypper` |
| Any distribution with Flatpak | `flatpak install --user ./bitter-browser-0.9.4-x86_64.flatpak` |
| Other x86-64 Linux (glibc 2.41+) | `bitter-browser-0.9.4-linux-x86_64.tar.xz`, then `./install.sh` |

The `.deb`, the `.rpm`, the Flatpak bundle and the portable archive are also
built for 64-bit ARM (`aarch64`); the installer picks the one for your
computer.

Packages are on every [release](https://github.com/bernardopg/bitter-browser/releases/latest),
with a checksum file, an SPDX SBOM and GitHub build provenance attestations:

```sh
sha256sum -c --ignore-missing bitter-browser-0.9.4-sha256.txt
gh attestation verify bitter-browser-0.9.4-x86_64.flatpak --repo bernardopg/bitter-browser
```

To make Bitter Browser your default browser, open **Preferences > General >
Default browser** or run
`xdg-settings set default-web-browser br.com.bebitterbebetter.browser.Bitter.desktop`.
[Distribution and desktop integration](docs/distribution.md) covers each
distribution and desktop (GNOME, KDE Plasma, Xfce, Cinnamon, MATE), upgrades
from the old `com.bitterbrowser.Browser` ID and uninstalling.

## For AI agents

The browser has an MCP server, `bitter-cli agent mcp`, that any MCP client
starts on its own. Add it once to your agent tool:

| Tool | Command |
| --- | --- |
| Claude Code | `claude mcp add --scope user bitter-browser -- bitter-cli agent mcp --headless --prewarm` |
| Codex | `codex mcp add bitter-browser -- bitter-cli agent mcp --headless --prewarm` |
| Gemini CLI | `gemini mcp add bitter-browser bitter-cli agent mcp --headless --prewarm` |
| pi | `pi mcp add bitter-browser -- bitter-cli agent mcp --headless --prewarm` |
| Amp | `amp mcp add bitter-browser -- bitter-cli agent mcp --headless --prewarm` |

Cursor, VS Code, Zed, OpenCode, Crush, Kiro, Windsurf, Cline, Goose,
Continue, GitHub Copilot CLI and others are in
[Set up for AI agents](docs/agent-setup.md), with clients that take only an
address (HTTP) and agents that use the command line instead of MCP. The
agent works in a separate `Agent` profile, beside your own browser; pages
load in a window without a screen, and your own window is used only after
you allow it. What the agent can do is in [Automation](docs/agents.md) and
the [tool reference](docs/agent-tools.md).

Measured on the same pages, it starts sooner than Playwright MCP and Chrome
DevTools MCP and does a whole form task in 268 ms, against 1262 ms and
844 ms, with half their memory. The method, every measure and the steps
where it loses are in the [benchmark](docs/agent-benchmark.md).

## Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| New tab · close tab · reopen closed tab | <kbd>Ctrl</kbd>+<kbd>T</kbd> · <kbd>Ctrl</kbd>+<kbd>W</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> |
| Next or previous tab | <kbd>Ctrl</kbd>+<kbd>Page Down</kbd> · <kbd>Ctrl</kbd>+<kbd>Page Up</kbd> |
| Move tab | <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>←</kbd> · <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>→</kbd> |
| Address bar · command palette | <kbd>Ctrl</kbd>+<kbd>L</kbd> · <kbd>Ctrl</kbd>+<kbd>K</kbd> |
| Back · forward · reload | <kbd>Alt</kbd>+<kbd>←</kbd> · <kbd>Alt</kbd>+<kbd>→</kbd> · <kbd>Ctrl</kbd>+<kbd>R</kbd> |
| Find · next · previous | <kbd>Ctrl</kbd>+<kbd>F</kbd> · <kbd>Ctrl</kbd>+<kbd>G</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> |
| Zoom in · out · reset | <kbd>Ctrl</kbd>+<kbd>+</kbd> · <kbd>Ctrl</kbd>+<kbd>-</kbd> · <kbd>Ctrl</kbd>+<kbd>0</kbd> |
| Full screen · downloads | <kbd>F11</kbd> · <kbd>Ctrl</kbd>+<kbd>J</kbd> |
| History · bookmarks · bookmark page | <kbd>Ctrl</kbd>+<kbd>H</kbd> · <kbd>Ctrl</kbd>+<kbd>B</kbd> · <kbd>Ctrl</kbd>+<kbd>D</kbd> |
| Split view · other pane · Zen Mode | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>S</kbd> · <kbd>Ctrl</kbd>+<kbd>F6</kbd> · <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Z</kbd> |
| Private tab · quick-access pin · mute tab | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd> · <kbd>Ctrl</kbd>+<kbd>M</kbd> |
| Bitter DevTools · pick an element | <kbd>F12</kbd> · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>C</kbd> |
| Preferences · quit | <kbd>Ctrl</kbd>+<kbd>,</kbd> · <kbd>Ctrl</kbd>+<kbd>Q</kbd> |

Every shortcut can be changed, removed or restored in the browser
(<kbd>Ctrl</kbd>+<kbd>?</kbd>), and each profile keeps its own. See
[daily browsing](docs/daily-browsing.md) for the full list.

## Build from source

**Requirements:** stable Rust with rustfmt and Clippy, GTK ≥ 4.14,
libadwaita ≥ 1.6, WebKitGTK 6 ≥ 2.44 and their development headers, and a C
compiler, `make` and `perl` (the encrypted database builds its own static
OpenSSL). Meson and Ninja are needed to install.

A build you run uses your real profile, like the installed browser: on its
first start it [moves your data into the encrypted Default profile](docs/profile.md#moving-from-an-earlier-version).
To try a build without touching your profile, give it its own directories:

```sh
env XDG_CONFIG_HOME=/tmp/bitter/config XDG_DATA_HOME=/tmp/bitter/data \
    XDG_CACHE_HOME=/tmp/bitter/cache cargo run --locked -p bitter-ui
```

```sh
cargo run --locked -p bitter-ui             # run the browser
cargo test --workspace --locked             # unit and integration tests
cargo fmt --all -- --check                  # formatting
cargo clippy --workspace --all-targets --locked
```

Install system-wide with Meson:

```sh
meson setup builddir
meson compile -C builddir
meson install -C builddir
```

This installs `bitter-ui`, the `bitter-cli` launcher, its shell completions
and its manual page.

The browser needs a graphical session. The end-to-end WebKit smoke test runs
under Xvfb and, with the steps that need real input skipped, on a headless
Weston; see [daily browsing](docs/daily-browsing.md#verification).

## Documentation

The usage guides are also on the website:
<https://browser.bebitterbebetter.com.br/docs/>.

| Guide | Covers |
| --- | --- |
| [Daily browsing](docs/daily-browsing.md) | Shortcuts, profiles, pins, folders, tabs, split view, memory saver, layout, permissions, private tabs, privacy, downloads, bookmarks, proxy, Bitter DevTools and the command line |
| [Profiles and local data](docs/profile.md) | Profiles, encrypted databases, key protection, file locations, migration and recovery |
| [Architecture](docs/architecture.md) | Crates, processes, where data lives and the main paths through the code |
| [Component inventory](docs/components.md) | Ownership, runtime dependencies, local state and entry points |
| [Release and support contract](docs/support.md) | What is supported, with the CI job behind each system; runtime policy and defaults |
| [Brand book](branding/README.md) | Logo, app icon, colors, typography, slogan, campaign assets and press kit |
| [Distribution and desktop integration](docs/distribution.md) | Install channels, supported distributions and desktops, default browser, packaging pipeline and secrets |
| [CI and releases](docs/ci-release.md) | Checks, coverage, branch cleanup and the release process |
| [Agent instructions](AGENTS.md) | Checks, tokensave, Headroom memory, branch cleanup and release check records |
| [Navigation policy](docs/navigation-policy.md) | Which addresses load, and who may ask for them |
| [Backup, export and import](docs/backup.md) | Moving bookmarks and history between browsers and computers |
| [Automation](docs/agents.md) | Driving the browser from scripts and AI agents: commands, MCP server, headless mode, protocol and limits |
| [Set up for AI agents](docs/agent-setup.md) | Installing the browser and connecting it to Claude Code, Codex, Gemini CLI, pi, Cursor, VS Code, Zed, OpenCode, Amp, Crush and other agent tools, or using it from the command line |
| [Automation tools](docs/agent-tools.md) | Every tool with its command line, MCP name, protocol method and parameters |
| [Automation benchmark](docs/agent-benchmark.md) | The MCP server measured against Playwright MCP, Chrome DevTools MCP and Lightpanda on the same pages, with charts |
| [Performance and soak](docs/performance.md) | Startup, navigation, memory and long-run measurements, and the regressions they found |
| [ADR 0001](docs/adr/0001-automation-interface.md) | Why the browser has its own control interface, with what WebDriver and the remote inspector can do on WebKitGTK |
| [Threat model](docs/threat-model.md) | Trust boundaries, threats and what is verified |
| [Web compatibility](docs/web-compatibility.md) | What was checked on local fixtures and real sites |
| [Web Inspector reports](docs/upstream/webkit-inspector.md) | Limits of WebKitGTK's inspector, drafted as reports for the WebKit project |
| [Release gates](docs/release-gates.md) | What a production release must show |
| [Coverage policy](docs/coverage.md) | How coverage is measured, the floors per crate and the exclusions |
| [Logging and telemetry](docs/security-logging.md) | What the browser logs, and that it collects nothing |
| [Diagnostics and incidents](docs/diagnostics-incident.md) | Bug reports, crashes and security incidents |
| [Flathub](docs/flathub.md) | The steps the owner follows to submit the Flatpak |
| [Changelog](CHANGELOG.md) | What changed in each release |
| [Roadmap](ROADMAP.md) | Goal, priorities and decisions |
| [Milestones](MILESTONES.md), [sprints](SPRINTS.md), [tasks](TASKS.md), [backlog](BACKLOG.md) | The plan: outcomes, the weekly order, open tasks and unscheduled work |
| [Completed tasks](docs/completed-tasks.md) | Closed tasks with their evidence |
| [Task playbook](docs/task-playbook.md) | How a task goes from the plan to a merged pull request |
| [Documentation map](docs/README.md) | Every document, its state and where a fact belongs |

## Contributing

Contributions are welcome. Read the [contributing guide](CONTRIBUTING.md) and
the [code of conduct](CODE_OF_CONDUCT.md), then open an
[issue](https://github.com/bernardopg/bitter-browser/issues) or start a
[discussion](https://github.com/bernardopg/bitter-browser/discussions) before
large changes. Report vulnerabilities privately as described in
[SECURITY.md](SECURITY.md). Project decisions follow [GOVERNANCE.md](GOVERNANCE.md).

## Support

If Bitter Browser is useful to you, consider supporting its development:

<p>
  <a href="https://github.com/sponsors/bernardopg"><img alt="GitHub Sponsors" src="https://img.shields.io/badge/GitHub_Sponsors-ea4aaa?style=for-the-badge&logo=githubsponsors&logoColor=white"></a>
  <a href="https://ko-fi.com/bernardopg"><img alt="Ko-fi" src="https://img.shields.io/badge/Ko--fi-ff5e5b?style=for-the-badge&logo=kofi&logoColor=white"></a>
  <a href="https://buymeacoffee.com/wctwom9emu"><img alt="Buy Me a Coffee" src="https://img.shields.io/badge/Buy_Me_a_Coffee-ffdd00?style=for-the-badge&logo=buymeacoffee&logoColor=black"></a>
</p>

## License

Bitter Browser is licensed under the [Mozilla Public License 2.0](LICENSE).
