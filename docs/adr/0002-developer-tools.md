# ADR 0002: Where Bitter DevTools reads from, and what it costs

- **Status:** accepted
- **Date:** 2026-12-16
- **Task:** DEV-03 (DEV-03.1 measurements, DEV-03.2 this record; the
  design of DEV-03.3 is in the brand book,
  [Bitter DevTools](../../branding/README.md#bitter-devtools))

## Context

Version 0.9.1 shipped *Bitter DevTools* (pull request #151): native
Console, Network, Elements, Storage and Performance panels for one tab,
opened with Ctrl+Shift+J (`crates/bitter-ui/src/window/panels.rs`). The
Web Inspector stays for elements and styles in depth, the debugger,
timelines and layers.

The automation layer already recorded console messages and requests of
the tabs a client drives (`webview/agent_log.rs`, ADR 0001). Its network
rules (`mock`, `headers`) and the console messages the engine writes
itself work through a web process extension that the browser loads only
under automation. Two questions had to be answered before the panels are
built out (DEV-04, DEV-05, DEV-06):

1. Where does the panel of an ordinary tab read from, without loading that
   extension for everyone?
2. What does that cost a tab, with the panel closed and open, and with a
   page that floods it?

## The slice

The 0.9.1 panels are the slice of DEV-03.1. They read an ordinary tab's
console and requests from the same recorder automation reads: each tab
has at most one `AgentLog` (`TabView::diagnostics`), made by
`Browser::start_diagnostics` (`window/automation.rs`). The panel calls it
when it opens; automation calls it through `agent_watch` when a client
first touches the tab. Whichever comes first creates the recorder, and
the other uses it.

The panels of the slice lived in a window of their own, not in the dock
of DEV-02. Where the panel is drawn does not change where its data comes
from, so the slice answers both questions. DEV-08.1 moved them into the
dock (2026-12-16), and the closed-panel measurement is repeated on the
finished panels in DEV-09.1.

## Data sources per panel

| Panel | Reads from | Runs in | When |
| --- | --- | --- | --- |
| Console, messages | `automation/console.js`: wraps `console.log`, `info`, `warn`, `error` and `debug` and listens for uncaught errors and rejections, in the page's own world, in every frame; each message is posted to the script message handler `bitterAgentConsole` and pushed into the recorder | Web process (script), browser process (recorder) | Added as a user script at document start when the panel opens, and run once in the document already shown |
| Console, engine messages | The web process extension's `ENGINE_CONSOLE` messages: failed loads, content security policy and other messages no script sees | Web process extension | **Only under automation.** An ordinary tab's panel does not show them; the Web Inspector does |
| Console, input line | A command that is an expression runs as the body of a function (`WebView::call_async_javascript_function`) in the page's main world, after the script world `bitter-console-check` compiled it without running it; any other command, such as `let x = 1`, runs as a script with `WebView::evaluate_javascript`. `window/console_tree.js` describes the value and keeps each object in a store on the page's window, under `Symbol.for("bitter.devtools.console")`, the newest 5,000 at most; opening an object's line asks the page for its properties | Web process | On Enter, and when a line of the tree opens. *Clear* and closing the panels empty the store; a navigation drops it with the page |
| Network, list and timing | `WebView::resource-load-started`, then the resource's `finished` and `failed` signals: method, address, request and response headers, status, MIME type, announced size, start and duration | Browser process | While the recorder records |
| Network, bodies | `WebResource::data` when a request finishes (2 MiB at most); for `fetch` and `XMLHttpRequest`, also a copy the page script reads from a clone of the response and posts in Base64, because WebKitGTK can discard a subresource's data before `data` runs | Browser process; web process for the copy | While the recorder records |
| Network, request bodies | `console.js` reports what the page's `fetch`, `XMLHttpRequest`, `sendBeacon` and form posts send (64 KiB each, passwords left out) | Web process | While the recorder records |
| Network, HAR | `bitter_agent::har::document` over the recorder's entries | Browser process | On *Export* |
| Storage, cookies | The `CookieManager` of the tab's network session: every cookie whose domain covers the page's host, `HttpOnly` ones included; changes with `add_cookie` and `delete_cookie` | Network process | When the panel is shown, on *Refresh*, after each change and when the page has loaded; nothing is recorded |
| Storage, local and session storage | `window/inspect.js` in the script world `bitter-inspection`, as below | Web process | As for cookies |
| Storage, *Clear Site Data* | The `WebsiteDataManager` of the tab's network session: the cookies and the types of the preferences' *Cookies and site data* (`hooks::SITE_DATA`) of each site whose name covers the page's host | Network process | After the person confirms |
| Elements, Performance | `window/inspect.js`, run with `evaluate_javascript` in the script world `bitter-inspection`, shared with the MCP debugger's `js_inspect` | Web process | On *Refresh*, *Set* or *Remove*; nothing is recorded |

Without the extension an ordinary tab's panel has no `mock`, no extra
headers and no engine console messages. Blocking, offline mode and
throttling do not need the extension (content filters and a proxy of the
browser's own), so DEV-05.5 can offer them.

## Cost

**When capture runs.** For an ordinary tab, capture starts when the
tab's panel opens and stops when it closes: `start_diagnostics` sets the
tab's `recording` flag and adds the console script; closing the panel
clears the flag, removes the script and empties the recorder. The signal
handlers stay connected and return at once while the flag is off. A tab
under automation records from the moment a client touches it until the
browser exits, panel or not.

**Limits per tab** (`webview/agent_log.rs`):

| What | Limit | What goes first |
| --- | --- | --- |
| Console messages | 500 | The oldest; the panel shows how many were dropped |
| Requests | 500 | The oldest; counted the same way |
| Text of a message, an address, a header value or a source | 2,000 characters (the page script already cuts a message at 4,000) | The rest of the text |
| One kept response body | 2 MiB | A larger body is not kept |
| All kept bodies of a tab | 32 MiB | The bodies of the oldest requests |
| Reported request bodies | 500 entries of 64 KiB | The oldest |
| Network text on screen | 512 KiB per refresh | The rest; the panel asks for a filter |

While a panel page is visible, it rebuilds its text from the recorder
every 300 ms and replaces the text view only when the text changed.

## What was measured

`scripts/devtools-bench.py` runs the measurement
`window::panels::tests::devtools_cost` once per scenario and run, each in
a process of its own, on the real browser window with a temporary
profile, in the headless session. Automation cannot measure this: a tab
under automation always records, and the question is what an ordinary
tab pays. The fixture page is served on a loopback address; its *plain*
form logs 20 messages and makes 20 `fetch` requests, its *flood* form logs
5,000 messages and makes 2,000 requests (50 at a time). The page sets its
title when every request has been answered.

- **Load** is the time from the navigation to that title.
- **Browser** and **web** are the growth of the resident memory (RSS) of
  the browser process and of the web process, from before the panel
  opened to two seconds after the load, with the panel showing the
  console. *Of it, the panel* is the growth when the panel opened, before
  the load.
- **Stall** is the longest time the browser's main loop went without
  running a 10 ms timer during the load.
- **Refresh** is the median time to rebuild the panel's text from full
  buffers (500 messages, 500 requests).

Machine: 12th Gen Intel Core i7-1255U (12 threads), 38.8 GiB, Arch Linux,
kernel 7.3.8, Bitter Browser 0.9.1 release build, WebKitGTK 2.54.5, GTK
4.24.2, libadwaita 1.10.0, X11 (Xvfb) headless session. Two series of 7
runs of each scenario on 2026-12-16, with other builds running on the
machine: the 1-minute load average was 17 to 23 in the first series
(median 18.5) and 19 to 29 in the second (median 27). Medians, with the
lowest and highest run in brackets; memory from the first series, which
the second matched within 1.5 MiB.

| Scenario | Load, series 1 (ms) | Load, series 2 (ms) | Browser (MiB) | Of it, the panel | Web (MiB) | Stall, series 1 (ms) |
| --- | --- | --- | --- | --- | --- | --- |
| Panel closed, plain page | 46 [38–100] | 47 [35–100] | 12.9 [11.5–13.3] | — | 9.8 [8.9–10.0] | 30 [23–36] |
| Panel open, plain page | 63 [46–156] | 50 [39–62] | 35.3 [33.9–36.8] | 21.9 | 19.5 [19.4–20.5] | 34 [23–63] |
| Panel closed, flood | 1,509 [1,198–1,858] | 2,008 [1,470–3,090] | 12.1 [11.9–14.1] | — | 22.7 [19.5–23.7] | 20 [18–25] |
| Panel open, flood | 1,744 [1,408–2,617] | 2,414 [1,541–4,163] | 42.6 [40.7–43.8] | 21.8 | 38.8 [37.2–39.9] | 28 [24–50] |

With the flood and the panel open the recorder held 500 messages (4,500
dropped), 500 requests (1,501 dropped of the 2,001, the page included)
and 93,000 bytes of bodies. Refreshing the panel from those full buffers
took 0.30 ms for the console text (0.35 ms with the comparison against
the text view), 0.48 ms for the network list and 1.26 ms with *Details*;
filling an empty text view took 1.08 ms. With the plain page each took
under 0.1 ms.

What the numbers say:

- **Opening the panel** costs about 22 MiB in the browser process (a
  window with five pages) and about 7 MiB in the web process, before the
  page does anything.
- **Capture itself** costs, for the flood, about 9 MiB more in the
  browser process (20.8 against 12.1 MiB of growth after the panel
  opened) and about 9 MiB more in the web process (31.3 against 22.7),
  and 16 to 20 % more load time (+235 ms and +406 ms in the two series).
  For the plain page it is under 0.5 MiB in the browser, about 2 MiB in
  the web process, and the load time difference is within the noise.
- **Memory is bounded.** 5,000 messages and 2,000 requests leave 500 of
  each; the browser process grew by the same amount in every run.
- **The list is not slow at these limits.** A refresh costs at most
  1.3 ms every 300 ms. The longest stall of the main loop during a load
  was 63 ms with the panel open in the first series and 65 ms in the
  second, against 36 and 84 ms with it closed: no stall of the panel
  stands out from the noise of the machine. The cost of the text view
  grows with what it holds, so raising the limits needs the virtualized
  lists of DEV-04.1 and DEV-05.1 first.
- **Load times are noisy** on a busy machine: the spread within a series
  is as large as the difference between the series. The memory numbers
  are not.

To measure again:

```sh
scripts/headless-session.sh -- python3 scripts/devtools-bench.py \
    --runs 7 --report devtools-bench.json
```

The raw results of both series are in
[docs/assets/benchmark/2026-12-16/](../assets/benchmark/2026-12-16/).

## Privacy

| Rule | Today |
| --- | --- |
| Nothing a panel shows is written to disk | Holds: the recorder is in memory only; *Copy* and *Copy as HAR* write to the clipboard when the person asks, and *Save as HAR…* (DEV-05.4) writes only the file the person picks, with credential headers masked |
| Private tabs are captured only while their own panel is open | Holds, as for every ordinary tab: nothing records a tab without a panel unless a client drives it |
| Bodies and cookies are never logged | Holds: nothing in the recorder goes to the browser's log; `Cookie`, `Set-Cookie`, `Authorization` and the other headers of `protocol::secret_header` are shown and exported as `[redacted]`. Bodies, addresses and console text can still hold secrets, and the guide says so |
| Clearing browsing data clears the panels | Holds since DEV-04.6 (2026-12-16): *Clear Browsing Data* empties the open panels and the recorders they read, console and network (finding 2) |

A page can tell that a panel is open: the console script wraps the
console methods and `fetch` in the page's own world and marks the window
with `__bitterAgentConsole`. Automation has the same trait (ADR 0001).
After the input line described an object, the page can also find the
store of the tree on its window, and opening a line of the tree reads the
object's properties, getters included, which runs the page's code, as
the Web Inspector's console does.

## One recorder

Automation and panels read the same `AgentLog`, so a client and a panel
on the same tab see the same entries, and a tab never records twice. Two
things a panel does change what a client reads (finding 1): *Clear*
empties the shared buffers, and the input line writes its commands and
results into the console buffer as messages of the levels `›` and `‹`.
The other way, a client that attaches to a tab empties the recorder, so
that it never reads what was logged before (`agent_watch`); the panel
loses those entries too. That rule protects the person and stays.

## Messages logged before the panel opened

They are not kept. The console script runs once in the document that is
shown when the panel opens, so it sees what the page logs from then on;
the guide tells the person to reload to see what a page logs while
loading. Keeping them would mean recording every tab all the time. The
measurement puts a price on that: for each tab, the console script in
every frame, and with a busy page about 9 MiB in the browser process,
9 MiB in its web process and 16 to 20 % of load time, all paid by people
who never open the panel.

## Decision

**The panels read the automation recorder, one per tab, fed by WebKit's
signals and a script in the page, without the web process extension.**
Capture starts when a tab's panel opens and stops when it closes; a tab
under automation records as before. The limits stay as they are: 500
messages and 500 requests per tab, oldest first out, 2,000 characters
per text, bodies 2 MiB each and 32 MiB per tab, oldest first out.
Messages logged before the panel opened are not kept.

The panels keep these rules, which the console and network panels must
meet before DEV-04 and DEV-05 close:

- A panel never changes what an automation client reads: *Clear* and the
  input line act on the panel's view, not on the shared recorder
  (finding 1).
- Nothing a panel shows is written to disk, and credential headers are
  redacted on screen and in exports.
- Clearing browsing data empties the recorders of the open panels
  (finding 2).
- Closing a tab's panel ends its capture, also in the document on screen
  (finding 3).

Alternatives considered:

1. **Record every tab all the time**, to keep messages logged before the
   panel opened. Rejected: every tab pays the measured cost of capture,
   and a person who never opens the panels gets a script in every page.
2. **Load the web process extension in every tab**, for the engine's own
   console messages, `mock` and extra headers in panels. Rejected: it puts
   the browser's code into every web process for a feature few people
   open, and widens what the sandbox of the web process has to trust. The
   Web Inspector shows engine messages.
3. **Read the Web Inspector's data.** WebKitGTK gives the embedding
   program no way to read the inspector's console or network data, and
   the remote inspector protocol was rejected in ADR 0001 (no access
   control, no stable protocol).
4. **A recorder of the panels apart from automation's.** Rejected: two
   copies of the same data when both watch a tab, twice the cost, and
   two sets of limits that drift apart.

## Consequences

- One recorder to bound and test. The limits above are what the console
  and network panels (DEV-04, DEV-05) list, filter and export.
- Panels of ordinary tabs have no engine console messages, `mock` or
  extra headers; the guide points to the Web Inspector for the first and
  to automation for the others.
- The current panel rebuilds a text view; at these limits that is cheap.
  The virtualized lists of DEV-04.1 and DEV-05.1 are needed for keyboard
  and screen reader use, and before any limit is raised.

## Findings

Found by the slice on 2026-12-16 and left to the tasks that own them:

1. **A panel changes what a client reads.** *Clear* empties the shared
   buffers, and the input line's commands and results are written into
   the console buffer. *Clear* should hide entries in the panel only (a
   mark of where the panel was cleared), and the input's lines should stay
   in the panel. Owners: DEV-04.2 and DEV-04.3 for the console, DEV-05.2
   for the network. **Fixed for the console** on 2026-12-16 (DEV-04.1,
   DEV-04.2): the recorder numbers every message it was given
   (`Buffer::pushed`, `Buffer::since`), the Console keeps its own list
   and its place by those numbers, and *Clear* and a navigation without
   *Preserve log* move the panel's mark. The input line's commands and
   results go into the panel's list only. The browser test
   `clear_filters_copy_and_save_leave_the_recorder_alone` checks both on
   a tab under automation.
2. **Clearing browsing data does not clear the panels.** Owner: DEV-04
   and DEV-05, with a browser test in DEV-04.6. **Fixed** on 2026-12-16
   (DEV-04.6): *Clear Browsing Data* empties the recorder of every tab
   whose panels are open, console, network and request bodies, and the
   Console's own list. A tab without open panels keeps its recorder: an
   ordinary tab's is already empty, and a tab under automation answers to
   its client. The browser test
   `clearing_browsing_data_empties_the_open_panels` checks it.
3. **Capture does not stop in the document already shown.** Closing the
   panel removes the console script for the next documents, but the one
   on screen keeps its wrapped console and `fetch`: it still copies every
   `fetch` response it receives and posts it to the browser, which drops
   it, until the tab navigates. Not measured; owner: DEV-05.
4. **The panel window costs about 22 MiB.** In the dock it costs less:
   measured again on 2026-12-16 after DEV-08.1, on the same machine and
   versions with a 1-minute load average of 7.5 to 16 (median about 9),
   opening the panels grew the browser process by 14.6 MiB (median of 5
   runs, 10.7 to 15.8) with the plain page and with the flood, against
   21.9 and 21.8 MiB for the window. Load times, stalls, the web process
   and the limits behaved as in the table above
   ([raw results](../assets/benchmark/2026-12-16/devtools-cost-dock.json)).
   Measured again on the finished panels in DEV-09.1.

## When to look again

- WebKitGTK gives the embedding program the engine's console messages or
  network events without a web process extension.
- A panel needs more than the limits above, such as a console that keeps
  10,000 messages.
- A panel changes what it draws, such as the virtualized lists of
  DEV-04.1 and DEV-05.1: run `scripts/devtools-bench.py` again and update
  the table. The move into the dock (DEV-08.1) was measured in finding 4.
