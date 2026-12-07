# ADR 0001: How programs drive the browser

- **Status:** accepted
- **Date:** 2026-12-07
- **Task:** AGT-02

## Context

Scripts and AI agents need to drive Bitter Browser: open pages, read them,
act on them, and look at the console and the network. Bitter Browser uses
WebKitGTK 6, which does not speak the Chrome DevTools protocol that most
automation tools are written for. There were four ways to go:

1. **A native control interface**: a protocol of the browser's own, with
   a command line and an MCP server as its clients.
2. **WebKit's automation session with WebDriver**: the browser implements
   WebKit's automation interface, and the engine's `WebKitWebDriver`
   program speaks WebDriver to clients.
3. **WebKit's remote inspector protocol**: clients speak the protocol of
   the Web Inspector to the engine's inspector server.
4. **A translation layer** for the part of the Chrome DevTools protocol
   that Puppeteer and Playwright clients use.

Whatever is chosen must keep the browser's own rules in force: automation
is off unless the person turns it on, it uses a profile apart from the
person's, a client opens web addresses only, and the navigation policy
holds for it ([Safety model](../agents.md#safety-model)).

## What was measured

Measured on 2026-12-07 with WebKitGTK 2.54.4 on Arch Linux, on a loopback
page, in the project's headless session. The WebDriver column is
`WebKitWebDriver` driving the engine's own `MiniBrowser --automation`. The
inspector column is `MiniBrowser` with `WEBKIT_INSPECTOR_HTTP_SERVER`. The
native column is this browser's control interface, covered by its browser
tests and the smoke test.

Of the remote inspector only the connection was run. The rest of its
column says what its protocol defines, by the name of the domain; no
command of those domains was sent in this run.

| Need | Native interface | WebDriver (classic) | Remote inspector |
| --- | --- | --- | --- |
| Start a session | Yes | Yes | Yes: lists a `WebPage` target and upgrades to a WebSocket |
| Navigate, tabs, window size | Yes | Yes (200) | Defined (`Page`, `Target`); not run |
| Find, click, type | Yes; real input in headless mode | Yes (200) | No input commands; scripts only |
| Evaluate a script | Yes | Yes (200) | Defined (`Runtime`); not run |
| Screenshot of the viewport and of an element | Yes; PNG, JPEG, WebP, full page | Yes (200), PNG | Defined (`Page`); not run |
| Roles and names of elements | Yes: one snapshot of the whole page with references | One element at a time (`computedrole`, `computedlabel`: 200) | Defined per node (`DOM`); not run |
| Cookies | Yes | Yes (200) | Defined (`Page`); not run |
| Print to PDF | Yes | No: `POST /print` answers 404 `unknown command` | Not defined |
| Console messages | Yes | No: `/log` answers 404 `unknown command` | Defined (`Console`); not run |
| Network list, bodies, blocking, made-up answers, extra headers | Yes | No: WebDriver classic has no network commands | Defined (`Network`); not run |
| Permissions of sites | Yes, with a grant | No: `/permissions` answers 404 | Not defined |
| WebDriver BiDi | — | No: a session that asks for `webSocketUrl` fails with `session not created` | — |
| Who may connect | The same user, with a token from an owner-only file | Anyone who reaches the driver's port; its options name `Host` and `Origin` checks | Anyone who reaches the port: the WebSocket upgrade asked for nothing |
| The browser's own rules (separate profile, refused addresses, navigation policy, grants) | In one place, under test | Outside the browser's control: the driver sends commands to the engine | Outside the browser's control |
| Extra process and port | None: a Unix socket | `WebKitWebDriver` and a TCP port | A TCP port in the browser |

The exact answers of the WebDriver run:

- New session with `webSocketUrl: true`: 500 `session not created`,
  "Failed to match capabilities". The driver's help names a `WebDriverBiDi`
  log channel "when enabled": this build does not have it.
- Navigate, title, find element, click, send keys, execute script,
  viewport and element screenshots, computed role and label, cookies,
  window rectangle, new tab, page source: 200.
- `POST /print`, `GET /log/types`, `POST /log`, `POST /permissions`: 404
  `unknown command`.

The remote inspector run listed one target (`/socket/1/1/WebPage`),
upgraded the connection to a WebSocket with no token and no check of the
origin, and answered a `Target` command. Its protocol is the Web
Inspector's own: it has no version a client can rely on, and it changes
with the engine.

## Decision

**The browser keeps its native control interface** (JSON-RPC 2.0 on a Unix
socket), with `bitter-cli agent` and the MCP server as its clients. It is
described in [the guide](../agents.md#the-control-protocol).

**WebDriver is not offered now.** It would add clients, such as Selenium
and the WebDriver mode of other tools, but:

- It covers less than the native interface: no PDF, no console, no
  network, no permissions, no snapshot of a whole page, and no BiDi in
  the engine build that distributions ship.
- The driver talks to the engine, not to the browser. The rules that make
  automation safe here (the separate profile, the refused addresses, the
  grants, the mark on the window, the log of calls) would have to be made
  again around it, or would not hold.
- It needs a second program and a TCP port, where the native interface
  needs neither.

It can be added later beside the native interface, for clients that need
it, if those costs become worth paying. The conditions are below.

**The remote inspector is not offered to clients.** It accepts any
connection to its port, its protocol is not stable, and it reaches
everything in the page with no rule of the browser in between. The Web
Inspector itself stays what it is: a tool the person opens.

**No translation of the Chrome DevTools protocol.** Puppeteer and
Playwright clients expect Chromium's targets, sessions, isolated worlds
and network events in detail. A layer that answered enough of that on
WebKit would be a large, permanent work that breaks with each release of
those clients, and it would still be judged by what it lacks. Programs
written for those tools are better served by the MCP server, which is how
agents reach browsers today, and by the command line.

## Consequences

- One protocol to keep, test and document, and the browser's rules in one
  place. The protocol has a version number, and a client that speaks
  another one is refused with a reason.
- Clients must be written for this browser, or use MCP. The MCP server
  speaks the handshake revisions and the stateless revision, over standard
  input and output and over HTTP, and was run against the reference client
  ([how](../agents.md#checked-with-the-mcp-inspector)).
- What the engine gives only to code inside its processes had to be built:
  a web process extension for network rules, input through the display
  server in headless mode, and scripts in a world of their own for
  reading and input ([Design decisions](../agents.md#design-decisions)).
- What Chrome's tools have and WebKit does not is listed, not imitated
  ([Limits](../agents.md#limits)).

## When to look again

- WebKitGTK ships WebDriver BiDi in the builds distributions carry. BiDi
  has network, console and script events, which is most of what classic
  WebDriver lacks. Run the probe again then.
- A client that many people use can speak only WebDriver.
- The engine gets an automation interface that lets the embedding browser
  decide each command, so the browser's rules can hold through it.
