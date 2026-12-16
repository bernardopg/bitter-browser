#!/usr/bin/env python3
"""What the Bitter DevTools panels cost an ordinary tab (DEV-03.1).

Runs the measurement `window::panels::tests::devtools_cost` of bitter-ui
once per scenario and run, each in a process of its own, and reports the
median, the lowest and the highest value of each measure. The measurement
drives the real browser window on a temporary profile and a loopback
page; nothing leaves the machine. Automation cannot measure this: a tab
under automation records always, and the question is what an ordinary
tab pays.

Scenarios:

    closed-plain   panel closed, a page that logs 20 messages and makes
                   20 requests
    open-plain     the same page with the panel open before it loads
    closed-flood   panel closed, a page that logs 5,000 messages and
                   makes 2,000 requests
    open-flood     the same page with the panel open before it loads

Run it in the headless session, from the repository root:

    scripts/headless-session.sh -- python3 scripts/devtools-bench.py \\
        --runs 5 --report devtools-bench.json

It builds bitter-ui and its tests in release mode first (`--no-build`
skips that). Measurements taken while the machine is busy are noisy: the
load average is recorded before each run, and `--max-load` waits for a
quieter machine. The results are kept in docs/adr/0002-developer-tools.md.
"""

import argparse
import datetime
import json
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEST = "window::panels::tests::devtools_cost"
SCENARIOS = ["closed-plain", "open-plain", "closed-flood", "open-flood"]


def machine():
    cpu = "unknown"
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                cpu = line.split(":", 1)[1].strip()
                break
    except OSError:
        pass
    memory = "unknown"
    try:
        kib = int(Path("/proc/meminfo").read_text().split()[1])
        memory = f"{kib / 1024 / 1024:.1f} GiB"
    except (OSError, ValueError, IndexError):
        pass
    return {"cpu": cpu, "threads": os.cpu_count(), "memory": memory, "kernel": platform.release()}


def cargo(*words, env=None, capture=False):
    return subprocess.run(
        ["cargo", *words], cwd=ROOT, env=env, check=True, text=True,
        capture_output=capture,
    )


def measures(result):
    """The numbers of one run, by name; memory in MiB."""
    mib = lambda kb: kb / 1024  # noqa: E731
    found = {
        "load_ms": result["load_ms"],
        "load_stall_ms": result["load_stall_ms"],
        "settle_stall_ms": result["settle_stall_ms"],
        "browser_panel_mib": mib(result["browser_kb"]["opened"] - result["browser_kb"]["before"]),
        "browser_page_mib": mib(result["browser_kb"]["after"] - result["browser_kb"]["opened"]),
        "browser_growth_mib": mib(result["browser_kb"]["after"] - result["browser_kb"]["before"]),
        "web_mib": mib(result["web_kb"]["after"]),
        "web_page_mib": mib(result["web_kb"]["after"] - result["web_kb"]["opened"]),
        "web_growth_mib": mib(result["web_kb"]["after"] - result["web_kb"]["before"]),
        "network_mib": mib(result["network_kb"]["after"]),
    }
    for name, value in result.get("render_ms", {}).items():
        found[f"render_{name}_ms"] = value
    return found


def summary(values):
    return {
        "median": round(statistics.median(values), 2),
        "min": round(min(values), 2),
        "max": round(max(values), 2),
        "runs": len(values),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--runs", type=int, default=5, help="runs of each scenario (default 5)")
    parser.add_argument("--scenarios", default=",".join(SCENARIOS),
                        help="comma-separated scenarios (default: all four)")
    parser.add_argument("--no-build", action="store_true", help="use the release build that exists")
    parser.add_argument("--max-load", type=float,
                        help="before each run, wait (up to 10 minutes) until the 1-minute load average is below this")
    parser.add_argument("--report", type=Path, help="write the runs and the summary as JSON to this file")
    args = parser.parse_args()
    scenarios = [name for name in args.scenarios.split(",") if name]
    for name in scenarios:
        if name not in SCENARIOS:
            parser.error(f"unknown scenario {name}; known: {', '.join(SCENARIOS)}")
    if not os.environ.get("DBUS_SESSION_BUS_ADDRESS") or not (
            os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")):
        parser.error("run it in the headless session: scripts/headless-session.sh -- python3 "
                     "scripts/devtools-bench.py")

    if not args.no_build:
        cargo("build", "--release", "-p", "bitter-ui", "--locked")
        cargo("test", "--release", "-p", "bitter-ui", "--locked", "--no-run")
    info = subprocess.run([str(ROOT / "target/release/bitter-ui"), "--debug-info"],
                          capture_output=True, text=True, timeout=10)
    versions = {}
    if info.returncode == 0:
        versions = dict(line.rsplit(" ", 1) for line in info.stdout.splitlines() if " " in line)

    result = {
        "date": datetime.date.today().isoformat(),
        "machine": machine(),
        "versions": versions,
        "settings": {"runs": args.runs, "scenarios": scenarios},
        "runs": [],
    }
    with tempfile.TemporaryDirectory(prefix="devtools-bench-") as folder:
        output = Path(folder) / "result.jsonl"
        for run in range(args.runs):
            # Each round starts with another scenario, so a slow moment of
            # the machine does not fall on one scenario only.
            order = scenarios[run % len(scenarios):] + scenarios[:run % len(scenarios)]
            for scenario in order:
                if args.max_load is not None:
                    deadline = time.monotonic() + 600
                    while os.getloadavg()[0] >= args.max_load and time.monotonic() < deadline:
                        time.sleep(5)
                load = [round(value, 2) for value in os.getloadavg()]
                output.unlink(missing_ok=True)
                env = os.environ | {
                    "BITTER_DEVTOOLS_SCENARIO": scenario,
                    "BITTER_DEVTOOLS_REPORT": str(output),
                }
                done = subprocess.run(
                    ["cargo", "test", "--release", "-p", "bitter-ui", "--locked", "--bin", "bitter-ui",
                     "--", "--ignored", "--exact", TEST, "--test-threads=1"],
                    cwd=ROOT, env=env, capture_output=True, text=True, timeout=600,
                )
                if done.returncode != 0 or not output.exists():
                    print(done.stdout[-4000:], done.stderr[-4000:], sep="\n", file=sys.stderr)
                    sys.exit(f"{scenario} (run {run + 1}) failed")
                entry = json.loads(output.read_text().splitlines()[-1])
                entry["load_average"] = load
                entry["run"] = run + 1
                result["runs"].append(entry)
                print(json.dumps({"run": run + 1, "scenario": scenario, "load_average": load,
                                  **{k: round(v, 1) for k, v in measures(entry).items()}}), flush=True)

    table = {}
    for scenario in scenarios:
        entries = [entry for entry in result["runs"] if entry["scenario"] == scenario]
        names = {}
        for entry in entries:
            for name, value in measures(entry).items():
                names.setdefault(name, []).append(value)
        table[scenario] = {name: summary(values) for name, values in names.items()}
        if "kept" in entries[-1]:
            table[scenario]["kept"] = entries[-1]["kept"]
        table[scenario]["served"] = entries[-1]["served"]
        table[scenario]["load_average"] = summary([entry["load_average"][0] for entry in entries])
    result["summary"] = table
    print(json.dumps({key: value for key, value in result.items() if key != "runs"}, indent=2))
    if args.report:
        args.report.write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
