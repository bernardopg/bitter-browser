# Browser threat model

Scope revision 1 for the 0.4 release series. The target is a desktop Linux user
browsing with an ordinary, unprivileged account on the Arch or Flatpak path.
Assets include the user's local files, browsing history, bookmarks, session
state, cookies, site permissions and control of device access. The browser has
one persistent WebKit network session shared by its workspaces. Workspaces
organize tabs and share the same site data and permission decisions.

| Boundary | Threat and assets at risk | Current controls and verification needed |
| --- | --- | --- |
| Remote page or popup → web process → native UI | A malicious page tries to reach another origin's data, local files or native commands. | WebKit enforces web origins and supplies the web-process sandbox. Native navigation and popup policy govern dispatch and related tabs. Verify isolation and the effective package permissions on both display backends (SEC-01, SEC-02). |
| Saved web titles and URLs → generated internal pages → native actions | A page supplies text that later renders in history or bookmarks, or attempts to invoke a native history action. | Generated pages escape saved text and attributes. The history deletion handler checks the internal history source. Validate internal page isolation and the action boundary in the actual browser (SEC-03). |
| Remote network → navigation and subresources | A network intermediary serves an untrusted certificate or attempts a secure-to-insecure downgrade. | WebKit validates certificates and the browser provides a blocking error view. Optional HTTPS-only mode upgrades HTTP. Verify valid and invalid chains, downgrade behavior and mixed content (SEC-04). |
| Web origin → device and notification requests | A site tries to capture location, camera, mic or screen data, or inherit another origin's consent. | The browser mediates supported requests, remembers supported decisions by origin and never remembers screen-sharing consent. Verify denial, revocation and origin separation (SEC-05). |
| Website → download destination or upload chooser | An untrusted filename collides with local files, or a page tries to select a file the user did not authorize. | The browser sanitizes proposed download names and avoids overwriting existing files. GTK handles file selection. Verify the Flatpak portal path and its grants (UI-03). |
| Remote filter list → local conversion and WebKit compilation | Broken or oversized list content disables blocking or consumes resources. | The browser caps downloaded files before conversion and keeps compiled filters. Verify network rules and site exceptions with controlled fixtures (NET-02). |
| Disk, backup or another person at the computer → profile | Someone copies the profile's files, or opens the browser as another profile. | History, bookmarks, settings, session, permissions and the download list are in SQLCipher databases, one key per profile, kept in the Secret Service, derived from a password, or (by explicit choice) in a key file. A keyring key does not protect from programs running as the user; a password does until the profile is unlocked. Website data kept by WebKit is separate per profile and not encrypted. Tests check that the files hold no readable address and reject other keys. |
| Automation client → control socket → browser | A local program drives the browser to read pages, act on sites where it is signed in, or reach the person's data. A web page gives instructions to an AI agent that reads it (prompt injection). | Automation is off unless the browser was started with `--automation`, and then uses the separate profile `Agent`. That profile, and those of named and temporary sessions, are kept in directories apart from the person's profiles, so an automated browser never opens the person's list of profiles or their keyring. A storage state file holds cookies that sign in as the person: the command line writes it for its owner only, never prints its content, and the MCP server has no tool for it; the browser's log names a call that loads one without its values. The person can grant more when starting it: answering sites' permission requests, local files, the browser's own pages, any upload, or one of their own profiles (all of them with `--yolo`). A client with every grant and the person's profile can do in the browser what the person can, so those grants are for trusted programs only; they cannot be added from inside a session. A program can also ask to control the person's own open window (`attach`): the browser then asks in that window, the default answer is to refuse, and only the person's click on **Allow** opens a control socket for that window, in a place of its own, until the program ends it or the window closes. A program that runs as the person could answer that question for them with synthetic input on some desktops; it could equally read the profile's files, so this is the same boundary as the user account, not a new one. The socket is in an owner-only directory; the browser checks the peer's user and a per-session token. A client can open only `http:` and `https:` addresses and cannot read or use the browser's own pages; a session can also be limited to a list of hosts, which then holds for the links and redirects of pages too. A client can give pages only files of a folder named when the browser starts, checked after links are followed. Real pointer and key input is sent only to the private display of headless mode, never to a display a person uses. Where headless mode uses GTK's Broadway display instead of Xvfb, the display daemon's web side, which could show and drive the window, is given a Unix socket in a directory of the user alone instead of the TCP port it would otherwise open on every network address. Page dialogs are answered by a rule and recorded, not shown. Under automation, and only then, the browser loads its own extension into the web processes to apply the client's network rules; it is part of the browser's executable and reads nothing but a rules file in the browser's private directory. While a client throttles the network, the browser runs a forward proxy on loopback that any local program could use until throttling ends; it gives no access the program does not have already. The window is marked, and calls are logged by name without content. To read and use frames of other sites, each frame runs the page script in a script world of its own and answers the document above it only for a token derived from a per-browser secret and the frame's own origin, delivered with that origin as the only allowed receiver, with answers over a message port; a page can neither ask its frames this way nor hear what they answer. The MCP server marks page text as data. Over HTTP it listens on 127.0.0.1 only, asks for a token that is new at each start and kept in a file for its owner, and refuses requests whose `Host` is not this machine or whose `Origin` is a page of another site, so a web page cannot reach it through the person's browser (DNS rebinding). A program running as the same user can read the token: the boundary is the user account, as for the profile. Prompt injection is reduced, not prevented: an agent that follows a page's text can still act in the `Agent` profile ([Automation](agents.md), AGT-01). |
| Local process or interrupted write → profile | A separate OS account reads private browsing data, or an interrupted operation corrupts it. | Owner-only profile directories, profile locking, SQLite migrations and atomic settings/session writes address these risks. Inspect filesystem and recovery guarantees in [Profiles and local data](profile.md). |

The trusted computing base includes the OS, GTK, WebKitGTK, the package runtime,
the native browser process and the profile's OS account. A compromised OS,
an attacker with root or access to that account, and an unpatched engine escape
can defeat these boundaries. Profile ownership controls access by other OS
users. The profile provides no encryption against account compromise. The
Flatpak app sandbox and WebKit process sandbox are separate layers. Flatpak's
manifest grants network access and the download directory, among other runtime
permissions. Native Arch builds run with the desktop account's permissions.
Review effective access during SEC-01.

Private tabs use a second, ephemeral WebKit network session that is discarded
with the last private tab; they write no history, session entry, zoom level
or permission answer, and the saved download list does not name their
downloads. They do not hide activity from websites, the network or another
process running as the same user while the tabs are open. Navigations that
pages start are limited by the [navigation policy](navigation-policy.md).
Browser extensions, a password manager and account sync are outside scope. The browser provides no product telemetry. Diagnostic handling
and reporting are described in [Security logging](security-logging.md) and the
[security policy](../SECURITY.md).

## Review and acceptance

An independent reviewer must check this model against the navigation, profile,
WebKit and packaging implementations, including the assumptions about internal
page origin, sandbox and portal access. Record findings and dispositions under
PRD-02 and the linked security tasks in the [roadmap](../TASKS.md). Runtime
verification and review remain production release gates.
