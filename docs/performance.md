# Performance and soak

How Bitter Browser's startup, navigation, memory and long runs are measured.
Every measurement here can be repeated with the scripts of this
repository, on loopback pages only. The numbers are from one machine;
compare runs on the same machine, not across machines.

## What is measured, and how

| Measure | Script | What it does |
| --- | --- | --- |
| Startup with 0, 50 and 100 saved tabs | `scripts/daily-smoke.py --benchmark-samples N` | Starts the browser N times per session size; reports the time until the window is visible, the browser process's RSS and how many saved pages were requested at launch (only the selected one should be). |
| Navigation, page tools, memory and processes over a long run | `scripts/soak.py` | Drives a headless browser with a temporary profile through cycles of opening tabs on several sites, navigating, going back, using the page tools and closing the tabs for a set time. Times each call and, after each cycle, reads the memory and processes of the browser, its web and network processes and their sandboxes. |
| The automation server against other tools | `scripts/agent-benchmark.py` | See [Automation benchmark](agent-benchmark.md). |
| What the Bitter DevTools panels cost a tab: memory and load time with the panel closed and open, on a plain page and on one with 5,000 messages and 2,000 requests | `scripts/devtools-bench.py` | Runs the measurement `window::panels::tests::devtools_cost` on the real window, one process per run; results and method in [ADR 0002](adr/0002-developer-tools.md#what-was-measured). |

### The soak test

```sh
cargo build --release -p bitter-ui -p bitter-cli --locked
scripts/headless-session.sh -- python3 scripts/soak.py \
    target/release/bitter-cli --minutes 10 --report soak.json
```

Each cycle opens 8 tabs (`--tabs`) spread over 4 loopback sites
(`--sites`: 127.0.0.1 to 127.0.0.4), on pages with a form, 12 images, a
list of 400 items, a request by script and a script that keeps 250,000
numbers alive. It goes to two more pages in the last tab and back, uses
`snapshot`, `read`, `eval`, `screenshot`, `pdf`, `fill`, `click`,
`console` and `network` there, and closes the 8 tabs. After the first 5
cycles (`--warm-up`) the run fails when:

- memory grows by more than 2 MiB per cycle (`--max-growth`), measured as
  the least-squares slope of the total over the cycles;
- more than 2 processes are left at the end than after the warm-up
  (`--max-process-growth`);
- more than one tab is open at the end, or any command fails.

Memory is the sum of the RSS of every process in the browser's tree, as
`bitter-cli agent memory` reports it. Memory that processes share is
counted once for each, so the total is higher than what the system loses;
use it to compare runs, not as the browser's footprint. A web process
ends a few seconds after its tab closes, so the totals right after a
cycle include processes that are about to end.

Times are measured around each `bitter-cli agent` command, so they
include starting that command (a few milliseconds) and, for navigations,
waiting for the page to load.

## Results

Measured on 2026-12-10 with the release build of that day (WebKitGTK
2.54.4, GTK 4.24.2, libadwaita 1.10.0), on a laptop with a 12th Gen Intel
Core i7-1255U (12 threads, 38.8 GiB), Arch Linux, kernel 7.3.7. The
machine was also doing other work (load average 6 to 9), so the times are
higher than on an idle machine.

Soak test, 10 minutes, 193 cycles over 4 sites, with the page tools:

| Measure | Value |
| --- | ---: |
| Browser start, headless (ms) | 603 |
| Open a tab and load its page, median / 95th percentile (ms), 1544 times | 207 / 429 |
| Navigate in a tab, median / 95th percentile (ms), 386 times | 257 / 440 |
| Back, median / 95th percentile (ms) | 82 / 117 |
| Snapshot / read / eval, median (ms) | 21 / 13 / 4 |
| Screenshot / PDF, median (ms) | 46 / 142 |
| Fill / click, median (ms) | 37 / 127 |
| Console / network, median (ms) | 2 / 3 |
| Memory after the warm-up / at the end / at most (MiB, summed RSS) | 2489 / 2242 / 2887 |
| Memory growth per cycle after the warm-up (MiB) | −0.48 |
| Processes after the warm-up / at the end | 62 / 60 |

The totals are higher than in a run on one site because WebKit keeps a
web process, with its sandbox, for each site it saw (see
[Known engine behavior](#known-engine-behavior)); they settle during the
warm-up and do not grow after it.

An earlier run on the same day, with one site and no page tools, before
the changes below: 159 cycles, a tab opened in 388 ms (median), memory
growth 0.24 MiB per cycle, 36 to 38 processes.

## Regressions found

- **Closed tabs kept their web processes in automation (fixed
  2026-12-10).** The first soak run, before the fix, grew from 153 to 441
  processes and from 6 to 17 GiB in two minutes. In a browser started for
  automation, the network log kept each request's engine resource, and
  the resource's handlers kept the log and the request: the cycle kept
  every closed page, and its web process, alive. The handlers now hold
  them weakly. The test
  `window::automation::tests::a_closed_tab_releases_the_pages_its_network_log_saw`
  fails without the fix. Tabs in the ordinary window were not affected:
  their web processes end within seconds of closing.
- **Every temporary profile downloaded and compiled the filter lists
  (fixed 2026-12-10).** The compiled lists were kept in each profile's
  cache, so a profile of `--temporary`, which is new at every start,
  downloaded EasyList and EasyPrivacy and compiled their 120,000 rules
  again: more than 10 seconds of processor time and about 200 MB while
  the first pages loaded. The lists and their compiled form are now
  shared by every profile.
- **The unused start tab of an automation profile kept a web process
  (fixed 2026-12-10).** The first tab a program opened was a second tab
  next to the new tab page, whose web process and five sandbox
  processes stayed for the whole session. The first tab now takes over
  the start tab and ends its process.

## Known engine behavior

- **WebKit keeps the process of each site a tab leaves.** When a tab goes
  from one site to another, WebKitGTK 2.54 keeps the web process of the
  site it left, with its sandbox, for a later visit: one tab that visits
  eight sites has nine web processes, and a visit to one of those sites
  again reuses its process. Turning the back and forward cache off or
  choosing another cache model does not change it, and the WebKitGTK
  API offers no setting for it; a plain WebKitGTK program does the same.
  The processes are bounded and reused, so the soak test, which spreads
  its tabs over four sites, sees their number settle after the warm-up.
