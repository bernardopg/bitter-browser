# Automation benchmark

How the MCP server of Bitter Browser compares with two reference tools on
the same pages: [Playwright MCP](https://github.com/microsoft/playwright-mcp)
and [Chrome DevTools MCP](https://github.com/ChromeDevTools/chrome-devtools-mcp).
The numbers are one run on one machine. They show the order of magnitude,
not a ranking: read [What the numbers do not say](#what-the-numbers-do-not-say)
before you quote one.

## Result

Measured on 2026-12-07 on a laptop with a 12th Gen Intel Core i7-1255U
(12 threads), Arch Linux, five rounds per server.

| Measure | Bitter Browser | Playwright MCP | Chrome DevTools MCP |
| --- | ---: | ---: | ---: |
| Tools offered | 47 | 25 | 33 |
| First page, with the start (ms) | 697 | 4324 | 4485 |
| Navigate, median (ms) | 65.7 | 47.3 | 122.2 |
| Snapshot, median (ms) | 10.2 | 9.4 | 11.8 |
| Evaluate, median (ms) | 1.0 | 506.6 | 206.1 |
| Screenshot, median (ms) | 25.5 | 40.8 | 51.9 |
| Click, median (ms) | 407.5 | 506.2 | 205.9 |
| Snapshot of the form (characters) | 466 | 459 | 433 |
| Snapshot of the article (characters) | 27728 | 28918 | 28094 |
| Snapshot of the table (characters) | 255686 | 392175 | 188377 |
| Memory at the end (MiB, proportional) | 814 | 933 | 1038 |
| Processes | 13 | 12 | 12 |

Versions: Bitter Browser from this repository (release build, WebKitGTK
2.54.4, headless on its private display); `@playwright/mcp` 0.0.86 with
its own Chromium, headless and isolated; `chrome-devtools-mcp` 1.15.0 with
Google Chrome 158, headless and isolated.

## What was measured

`scripts/agent-benchmark.py` starts each server the way an MCP client
does, on standard input and output, and sends the same steps:

1. **First page.** From starting the server to the answer of the first
   navigation. It includes starting the browser.
2. **Rounds.** For each of three pages, navigate, take a snapshot,
   evaluate `document.title` and take a screenshot. Then open the form and
   click its button, and check that the page changed.
3. **Memory.** The proportional set size of the server and of every
   process it started, read from `/proc/<pid>/smaps_rollup` after the last
   round. Memory that processes share is counted once.

The pages are served by the script on 127.0.0.1: a small form, an article
of 40 sections, and a table of 1500 rows with a link and a button in each.
Nothing else is loaded.

## What the numbers do not say

- **One run.** There is no spread here. Run the script yourself, several
  times, before you rely on a difference of a few milliseconds.
- **A tool call is not the same work everywhere.** The reference servers
  took 200 to 500 ms to evaluate `document.title`, far longer than the
  expression needs. Their tools do more in one call than return a value;
  this script measures the call and does not look into what else it does.
  Bitter Browser's `eval` returns the value, and its `click` waits a
  moment to see whether the click started a navigation.
- **The click rows above are older than the script.** When these numbers
  were taken, the reference servers were clicked with an evaluated
  script. The script now has every server click the button by the
  reference of its own snapshot, with its own click tool, which is the
  fair comparison. Run it for numbers of that kind; a run of one round on
  a busy machine on 2026-12-07 confirmed that all three profiles work
  that way, and is no measurement.
- **The start includes `npx`.** The reference servers are started with
  `npx`, which looks the package up before it runs (from the local cache
  here). Their first page would be faster from an installed copy.
- **Snapshots differ in what they hold.** Each server chooses what a
  snapshot says about an element. Fewer characters means fewer tokens for
  a model, not a better or a worse description.
- **Engines differ.** WebKitGTK and Chromium do not render or run scripts
  alike, and these pages are far simpler than a real site.

## Run it

```sh
cargo build --release -p bitter-ui -p bitter-cli --locked
scripts/headless-session.sh -- python3 scripts/agent-benchmark.py \
  --server bitter --launcher "$PWD/target/release/bitter-cli"
scripts/headless-session.sh -- python3 scripts/agent-benchmark.py --server playwright
scripts/headless-session.sh -- python3 scripts/agent-benchmark.py --server chrome-devtools
```

`--rounds N` changes the number of rounds, `--json` prints the numbers,
and `--command` replaces the command of a profile, for example to use an
installed copy of a server. The reference servers need Node.js; the first
run downloads them, and Playwright MCP downloads its browser.

Each server gets a control directory of its own for the run, so no browser
of yours is reached and none is left behind.
