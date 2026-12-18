# Automation benchmark

## Installed package check

**15 December 2026 · Arch Linux x86-64 · Bitter Browser 0.9.0-1.**
The installed server completed 50 of 50 local form submissions. Two
problems affect development work. Codex 0.177.4 could register the
server but could not start a tool session. In a separate test the
browser saw both HTTP responses, but the body tool returned a NUL byte
for each. Start with these checks before relying on the server to
diagnose an application.

### Client compatibility

**Retest on 15 December 2026.** A native debug build and an installed
x86-64 Flatpak built from the corrected source both worked directly
with Codex CLI 0.177.4. The published 0.9.0 binaries predate these fixes.
The Codex probe used no model turn. No signed-in website or live ChatGPT connection was used.

| Client | Published 0.9.0 | Corrected source |
| --- | --- | --- |
| Codex app-server | Registration succeeded, discovery returned zero tools | 50 tools, navigation, JavaScript, network log and exact fetch body on native and Flatpak |
| Claude Code 2.1.347 | Connected | Claude Haiku 5.5 called `browser_goto` and returned the exact random title after the navigation result gained field names. |
| MCP Inspector 2.18.0 | 8/8 passed | 8/8 passed on native. Six stdio checks and two HTTP checks. |
| ChatGPT | Untested | [OpenAI's setup guide](https://help.openai.com/en/articles/12584461) describes remote MCP and Secure MCP Tunnel. |

The separate Claude Pro test used two short prompts with one navigation
each, low effort, no built-in tools and a temporary loopback browser.
The first answer mistook the opaque title for an ID. After the fix, the
second answer matched the fresh title exactly. The client reported 248
and 78 output tokens respectively. The connection check in CI uses no
model and does not repeat this subscription test.

The timing client sends `initialize` with MCP 2025-06-18. Codex first
sent `server/discover` with 2026-07-28. The original server omitted the
required cache fields. Returning `ttlMs: 0` and `cacheScope: private`
allows direct discovery without the diagnostic relay or shared caching.

### JavaScript debugger check

On 15 December 2026, Codex app-server discovered all 11 tools of
the optional debugger on x86-64 Linux. A conditional breakpoint at
line 7 skipped the first call and stopped in the second with `next`
equal to 21. Stepping into `double` and over its assignment exposed
`total` equal to 42. Resuming left the document title at `42!`.
The [Python MCP test](../scripts/mcp-js-check.py) also verifies the
caller frame, step out, removal of a breakpoint, pause on a caught
exception, and rejection of invalid lines and frames. These checks
exercise WebKit, independently of the Claude navigation test.

### Development application and native panels

**15 December 2026 · Linux x86-64 · WebKitGTK 2.54.5 · local debug build.**
The [application check](../scripts/mcp-app-check.py) compiled a TypeScript
5.9.3 fixture twice. An external map served with a static build and an
inline map served by a local backend both resolved the breakpoint to
`app.ts` line 4 from `app.js` line 3. In each case the test switched between two tabs, reloaded
the first, paused in `launch`, read `x = 42` and resumed to the title
`42`. The backend also answered a POST with HTTP 201 and the page
received the expected text. The tests inspected DOM, changed and
removed inline CSS, wrote and removed local storage, session storage
and cookies, checked resource timing and read console and network logs.

![Round-trip latency of six DevTools operations](assets/benchmark/2026-12-15/devtools.svg)

The [samples](assets/benchmark/2026-12-15/devtools.json) cover 20 rounds
of six sequential MCP stdio calls on the warm static page. Each call
had a content check. Times include the Python client, server and response
delivery. The median uses the middle pair and p95 the 19th sorted value.
The test excludes startup, compilation, model inference and time spent
paused. Other local tests ran concurrently. These numbers describe the
fixture on one machine. They do not predict large application latency.

To regenerate the samples and chart, follow the [debugger setup](agents.md#javascript-breakpoints-in-a-local-file)
and pass an output directory as the second argument to `mcp-app-check.py`.
The GTK test `native_panels_follow_their_tab_and_stop_recording` runs in
the workspace suite. It exercises [Bitter DevTools](daily-browsing.md#bitter-devtools)
against a loopback page and verifies the JSON response, filtered headers,
HAR, console evaluation, CSS and storage edits, timing and capture on close.

### Debugging a failed request

**Original package.**

A local page fetched two 15-byte plain-text responses, one HTTP 200
and one HTTP 503. It put both texts into the title, logged an error and
threw inside a promise. After the title matched and the network went
idle, the check looked up each request by URL and status and read its
body by ID. Three separate browser starts gave the same results.

| Evidence | Passed |
| --- | ---: |
| Explicit console error | 3/3 |
| Unhandled promise rejection | 3/3 |
| Request URL and HTTP status | 6/6 |
| Exact response text from `browser_body` | **0/6** |

The expected text was `fixture-offline`. The tool returned a single
NUL byte inside the page-content markers. A successful MCP response
alone would have missed the error. The 50 advertised tools include
console, network, evaluation and snapshots. The native dock supports breakpoints directly in the tab. For a local
script or build, see the [separate debugger](agents.md#javascript-breakpoints-in-a-local-file).

**Corrected build.** The new check distinguishes a UTF-8 success
response, a 503 response and a separate XHR response. It verifies each
request ID, status and text, a console error and an unhandled rejection.
Across three fresh sessions per build, the native debug build passed
24/24 checks and the installed x86-64 Flatpak passed 24/24. Each build
returned nine exact bodies. The [capture limits](agents.md#limits) apply.
The Flatpak check uses stdio from the host. The launcher and browser
share the application sandbox.

The [native debug retest](assets/benchmark/2026-12-15/debug-retest.json)
completed 50/50 form tasks over ten starts. Median first page was
1,370 ms and median form completion was 296 ms. Coverage compilation
overlapped this run. Use it for functional verification only. The
published package results below came from a different build and load.

### How long calls took in the published package

On a Core i7-1255U with WebKitGTK 2.54.5, the median time to the first
page was **789 ms** including startup. After a separate prewarm, the
median wait for the first page was **422 ms** across five starts, with
a median **536 ms** to open the socket beforehand. These intervals
start at different points. Median peak process-tree PSS was 532 MiB.

![Median and 95th percentile in milliseconds for nine operations](assets/benchmark/2026-12-15/mcp-latency.svg)

| Operation | Samples | Median (ms) | p95 (ms) |
| --- | ---: | ---: | ---: |
| First page with startup | 10 | 789 | 899 |
| Navigation | 260 | 65.1 | 224 |
| Snapshot | 250 | 5.4 | 81.5 |
| Evaluate JavaScript | 250 | 1.2 | 15.2 |
| Screenshot | 160 | 40.4 | 81.0 |
| Fill | 50 | 30.0 | 41.9 |
| Button click | 50 | 124 | 139 |
| Follow link | 50 | 109 | 118 |
| Complete form and verify title | 50 | 233 | 348 |

![Median snapshot sizes for the form, article and large table](assets/benchmark/2026-12-15/mcp-context-size.svg)

The form took 432 characters, the article 27,706 and the 1,500-row
table 177,686. Scope large reads to the elements you need. These are
characters measured with a raised snapshot limit of two million.
Token counts depend on the model.

### Reproduce the package check

Run from the source tree. The tests use temporary profiles and loopback
pages. The [original samples](assets/benchmark/2026-12-15/samples.json) cover
the timed run only. After one warm-up, the runner started ten servers
with five rounds each. Percentiles interpolate sorted samples pooled
across runs. Calls within a run share a process. The small startup
sample makes its p95 approximate. No model or internet latency is included.
The older comparison below used a different run.

```sh
cli=/usr/bin/bitter-cli
scripts/headless-session.sh -- python3 scripts/agent-benchmark.py \
  --server bitter --launcher "$cli" --runs 10 --rounds 5 --prewarm-runs 5 --output samples.json
python3 scripts/benchmark-report.py samples.json --charts charts
scripts/headless-session.sh -- scripts/mcp-inspector-check.sh "$cli"
```

For the retest, compile both binaries in the same directory. The
published 0.9.0 package fails the direct Codex and response checks.
The optional `--legacy` argument simulates a server without discovery.
A pass with that option alone is insufficient.

```sh
cargo build -p bitter-ui -p bitter-cli --locked
cli=target/debug/bitter-cli
scripts/headless-session.sh -- timeout 90 python3 scripts/mcp-debug-check.py "$cli"
scripts/headless-session.sh -- timeout 45 python3 scripts/mcp-codex-check.py "$cli"
scripts/headless-session.sh -- timeout 90 scripts/mcp-claude-check.sh "$cli"
# With the updated Flatpak installed for the current user
scripts/headless-session.sh -- timeout 120 python3 scripts/mcp-debug-check.py scripts/flatpak-mcp-launcher.sh
```

## Four-server comparison · 10 December 2026

How the MCP server of Bitter Browser compares with three other browser
servers for AI agents, on the same pages and the same steps:
[Playwright MCP](https://github.com/microsoft/playwright-mcp),
[Chrome DevTools MCP](https://github.com/ChromeDevTools/chrome-devtools-mcp)
and [Lightpanda](https://github.com/lightpanda-io/browser). Every number in this comparison comes from `scripts/agent-benchmark.py`. Run it yourself before you
quote one, and read [What the numbers do not say](#what-the-numbers-do-not-say).

## In short

- **Against Playwright MCP and Chrome DevTools MCP**, Bitter Browser is
  faster in 7 of the 9 timed steps. It starts sooner, evaluates scripts,
  fills fields and clicks several times faster, and does a whole form
  task in a fifth to a third of their time. It uses half their memory,
  half to two thirds of their processor time, the fewest processes of
  the three and the shortest snapshots, and it offers the most tools.
- **It loses two steps to Playwright MCP.** A navigation to a small page
  takes about 15 ms longer: after a page loads, Bitter Browser waits
  20 ms to see whether a script sends it on to another page, and
  Playwright MCP does not. On the table of 1500 rows it navigates four
  times faster, and its 95th percentile is a third of Playwright's.
  Screenshots take the same time, about 51 ms.
- **Lightpanda is faster and lighter than all three**, by one or two
  orders of magnitude, because it has no rendering engine. It cannot show
  a page as it looks (its screenshot of a red square has no red), and it
  offers fewer of the features below: no tabs, back and forward, file
  uploads, dialogs, emulation, network bodies, PDF or video.

## Results

Measured on 2026-12-10 on a laptop with a 12th Gen Intel Core i7-1255U
(12 threads, 38.8 GiB), Arch Linux, kernel 7.3.7, in the headless session
of `scripts/headless-session.sh`. The machine was also doing other work
(load average 3.5 to 7.4), so absolute numbers are higher than on an idle
machine. The runs of the four servers alternate, so each was measured
under the same load.

![Time per call of the four servers](assets/benchmark/benchmark-speed.svg)

| Measure | Bitter Browser | Playwright MCP | Chrome DevTools MCP | Lightpanda |
| --- | ---: | ---: | ---: | ---: |
| First page, with the start (ms) | 915 (1,043) | 1,047 (1,223) | 1,068 (1,302) | **19 (22)** |
| Navigate (ms) | 86.7 (339) | 68.8 (908) | 136 (264) | **6.5 (21.4)** |
| Snapshot (ms) | 7.7 (164) | 11.2 (547) | 10.0 (686) | **0.2 (5.0)** |
| Evaluate a script (ms) | 1.5 (24.2) | 509 (518) | 208 (221) | **0.7 (1.4)** |
| Screenshot (ms) | 51.8 (122) | 50.7 (120) | 90.9 (138) | **37.5 (79.1)** |
| Fill a field (ms) | 32.1 (41.0) | 40.9 (75.2) | 245 (304) | **0.1 (1.2)** |
| Click a button (ms) | 125 (142) | 558 (626) | 246 (274) | **0.5 (1.1)** |
| Click a link to a new page (ms) | 112 (200) | 608 (659) | 180 (254) | **4.7 (10.1)** |
| Whole form task (ms) | 268 (343) | 1,262 (1,377) | 844 (947) | **7.7 (21.2)** |

![Memory, processor time and processes of the four servers](assets/benchmark/benchmark-resources.svg)

| Measure | Bitter Browser | Playwright MCP | Chrome DevTools MCP | Lightpanda |
| --- | ---: | ---: | ---: | ---: |
| Memory at most (MiB) | 408 | 784 | 916 | **32.7** |
| Memory at the end (MiB) | 387 | 760 | 890 | **30.2** |
| Processor time for the run (s) | 9.1 | 18.9 | 15.1 | **1.0** |
| Processes | 10 | 11 | 12 | **1** |

Bitter Browser started with `bitter-cli agent mcp --prewarm` has its
browser listening 407 ms after the start, and then opens the first page
in 282 ms: what a client waits for when it calls a tool some time after
its session began.

![Snapshot size of the four servers](assets/benchmark/benchmark-snapshots.svg)

Characters of the snapshot a model reads; about four make a token.

| Measure | Bitter Browser | Playwright MCP | Chrome DevTools MCP | Lightpanda |
| --- | ---: | ---: | ---: | ---: |
| Form | 432 | 459 | 433 | **231** |
| Article | 27,706 | 28,918 | 28,094 | **27,704** |
| Table of 1500 rows | 177,686 | 392,175 | 188,377 | **103,219** |

| Measure | Bitter Browser | Playwright MCP | Chrome DevTools MCP | Lightpanda |
| --- | ---: | ---: | ---: | ---: |
| Steps that failed, in all runs | **0** | **0** | **0** | **0** |

| Feature | Bitter Browser | Playwright MCP | Chrome DevTools MCP | Lightpanda |
| --- | :---: | :---: | :---: | :---: |
| Tools offered | 50 | 25 | 37 | 40 |
| Screenshot shows the page as rendered | yes | yes | yes | no |
| Navigate, back and forward | yes | yes | yes | no |
| Accessibility snapshot with references | yes | yes | yes | yes |
| Click, type, fill forms, select | yes | yes | yes | yes |
| Page as Markdown or text | yes | no | no | yes |
| Structured data extraction | yes | no | no | yes |
| Tabs | yes | yes | yes | no |
| Console messages | yes | yes | yes | yes |
| Network log with bodies | yes | yes | yes | no |
| Block, mock or redirect requests | yes | no | no | no |
| Cookies | yes | no | no | yes |
| File upload | yes | yes | yes | no |
| Dialogs | yes | yes | yes | no |
| Device and network emulation | yes | yes | yes | no |
| PDF of a page | yes | no | no | no |
| Performance metrics and traces | yes | no | yes | no |
| Video of the session | yes | no | yes | no |
| Accessibility audit | yes | no | yes | no |

Versions: Bitter Browser 0.8.0 from this repository (release build,
WebKitGTK 2.54.4, GTK 4.24.2, libadwaita 1.10.0), headless on its private
display; `@playwright/mcp` 0.0.86 with its own Chromium, headless and
isolated; `chrome-devtools-mcp` 1.16.0 with Google Chrome 159, headless
and isolated; Lightpanda 1.1.0 nightly 13074 (`lightpanda mcp`). The
Node.js servers ran from installed copies, not through `npx`.

## What was measured

`scripts/agent-benchmark.py` starts each server the way an MCP client
does, on standard input and output, and sends the same steps:

1. **Warm-up.** One start of each server that is not measured, as on a
   computer that used it before: downloads, caches and Bitter Browser's
   compiled filter lists are in place. It waits until the server stops
   using the processor.
2. **First page.** From starting the server to the answer of the first
   navigation, browser start included.
3. **Rounds.** On a form, an article of 40 sections and a table of 1500
   rows with a link and a button in each: navigate, snapshot, evaluate
   `document.title`, screenshot. Then two whole tasks, each through the
   references of the server's own snapshot: fill the name field of the
   form and click Send, then check that the page shows the name (*whole
   form task* is the time of all five calls); and click a link to another
   page, then check that it loaded.
4. **Screenshot fidelity.** A screenshot of a page with a red square in
   the top left corner. A server whose screenshot has no red there does
   not show the page as it looks.
5. **Resources.** While the run goes on, the proportional set size of the
   server and of every process it started, read ten times a second
   (*memory at most*), and again at the end; memory that processes share
   is counted once. The processor time of all of them, with that of the
   processes that ended, and their number at the end.
6. **Features.** Which of the features in the table the server's tools
   offer, read from the list of its tools.

Each server runs 5 times with 5 rounds each, and the runs alternate
between the servers. The tables give the median and, in brackets, the
95th percentile of all samples. The pages are served by the script on
127.0.0.1, and nothing else is loaded.

## What the numbers do not say

- **A tool call is not the same work everywhere.** Each server decides
  what one call does: Playwright MCP's evaluate takes 500 ms for
  `document.title` because the call does more than return a value, and
  Chrome DevTools MCP's fill waits for the page to settle. The script
  measures the call a client makes, not what happens inside it.
- **Each server waits its own way after input.** Bitter Browser waits
  until the page has handled the click (the page tells it, and says
  whether a listener started a navigation). The others wait for their
  own signals. Most of each click is that wait.
- **Snapshots differ in what they hold.** Fewer characters means fewer
  tokens for a model, not a better description: Lightpanda's tree has no
  link addresses and no table rows.
- **Engines differ.** WebKitGTK, Chromium and Lightpanda do not render or
  run scripts alike, and these pages are far simpler than real sites.
- **One machine.** Compare runs on the same machine. The order of the
  servers says more than any single number.

## Run it

```sh
cargo build --release -p bitter-ui -p bitter-cli --locked
scripts/headless-session.sh -- python3 scripts/agent-benchmark.py \
  --launcher target/release/bitter-cli --runs 5 --rounds 5 --output bench.json
python3 scripts/benchmark-report.py bench.json --charts docs/assets/benchmark
```

`--server NAME` measures only some servers: `bitter`, `playwright`,
`chrome-devtools` or `lightpanda` (all by default). The other servers are
used from installed copies when `playwright-mcp`, `chrome-devtools-mcp`
and `lightpanda` are on the path, and through `npx` otherwise.
`benchmark-report.py` prints the tables in Markdown and writes the three
charts, which follow the reader's light or dark theme.

Each server gets a control directory of its own for the run, so no
browser of yours is reached and none is left behind.

## Earlier results

On 2026-12-07, one run on the same machine measured Bitter Browser's
click at 413 ms, its memory at 776 MiB with a second web process for the
unused start tab, and its table snapshot at 255,686 characters. The
changes of 2026-12-10 made clicks, keys and fills wait for the page
instead of fixed pauses, shared the compiled filter lists between
profiles, let the first tab take over the start tab and shortened
snapshots.
