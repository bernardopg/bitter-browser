# Performance and soak

How Bitter Browser's startup, navigation, memory and long runs are measured.
Every measurement here can be repeated with the scripts of this
repository, on loopback pages only. The numbers are from one machine;
compare runs on the same machine, not across machines.

## What is measured, and how

| Measure | Script | What it does |
| --- | --- | --- |
| Startup with 0, 50 and 100 saved tabs | `scripts/daily-smoke.py --benchmark-samples N` | Starts the browser N times per session size; reports the time until the window is visible, the browser process's RSS and how many saved pages were requested at launch (only the selected one should be). |
| Navigation, memory and processes over a long run | `scripts/soak.py` | Drives a headless browser with a temporary profile through cycles of opening tabs, navigating, going back and closing them for a set time. Times each navigation and, after each cycle, reads the memory and processes of the browser, its web and network processes and their sandboxes. |
| The automation server against other tools | `scripts/agent-benchmark.py` | See [Automation benchmark](agent-benchmark.md). |

### The soak test

```sh
cargo build --release -p bitter-ui -p bitter-cli --locked
scripts/headless-session.sh -- python3 scripts/soak.py \
    target/release/bitter-cli --minutes 10 --report soak.json
```

Each cycle opens 8 tabs (`--tabs`) on loopback pages with 12 images, a
list of 400 items and a script that keeps 250,000 numbers alive, goes to
two more pages in the last tab and back, and closes the 8 tabs. After the
first 5 cycles (`--warm-up`) the run fails when:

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

Navigation times are measured around each `bitter-cli agent` command, so
they include starting that command (a few milliseconds) and waiting for
the page to load.

## Results

Measured on 2026-12-10 with the release build of that day (WebKitGTK
2.54.4, GTK 4.24.2, libadwaita 1.10.0), on a laptop with a 12th Gen Intel
Core i7-1255U (12 threads, 38.8 GiB), Arch Linux, kernel 7.3.7. The
machine was busy with other builds and tests (load average 14 to 18), so
the times are higher than on an idle machine.

Soak test, 10 minutes, 159 cycles:

| Measure | Value |
| --- | ---: |
| Browser start, headless (ms) | 706 |
| Open a tab and load its page, median / 95th percentile (ms), 1272 times | 388 / 627 |
| Navigate in a tab, median / 95th percentile (ms), 318 times | 152 / 227 |
| Back, median / 95th percentile (ms), 159 times | 114 / 171 |
| Memory after the warm-up / at the end / at most (MiB, summed RSS) | 1159 / 1636 / 2113 |
| Memory growth per cycle after the warm-up (MiB) | 0.24 |
| Processes after the warm-up / at the end | 36 / 38 |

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
