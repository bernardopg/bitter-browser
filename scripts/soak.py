#!/usr/bin/env python3
"""Soak test of Bitter Browser.

Drives a headless browser with a temporary profile through cycles of
opening tabs on several loopback sites, navigating, going back, using the
page tools (snapshot, read, script, screenshot, PDF, fill, click,
console, network) and closing the tabs, for a set time. Each navigation
is timed, and after each cycle the memory of the browser and its web and
network processes is read. The run fails when memory keeps growing after
the warm-up cycles, when processes are left behind, or when a command
fails.

Run it in the headless session, with the bitter-cli next to the bitter-ui
it should start:

    cargo build --release -p bitter-ui -p bitter-cli --locked
    scripts/headless-session.sh -- python3 scripts/soak.py \\
        target/release/bitter-cli --minutes 10 --report soak.json

Results and the machine they came from are kept in docs/performance.md.
"""

import argparse
import json
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

SESSION = "soak"


class Pages(BaseHTTPRequestHandler):
    """Loopback pages with some weight: images, a long list and a script
    that keeps a few megabytes alive while the page is open."""

    def do_GET(self):
        path = self.path.split("?", 1)[0]
        if path.startswith("/image/"):
            seed = sum(path.encode())
            body = (
                '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90">'
                f'<rect width="160" height="90" fill="hsl({seed % 360},60%,55%)"/>'
                f'<circle cx="{seed % 160}" cy="45" r="30" fill="white"/></svg>'
            ).encode()
            kind = "image/svg+xml"
        else:
            images = "".join(f'<img src="/image/{path.strip("/")}-{n}.svg" alt="">' for n in range(12))
            items = "".join(f"<li>Item {n} of {path}</li>" for n in range(400))
            body = (
                f"<!doctype html><meta charset=utf-8><title>{path}</title>"
                f"<h1>{path}</h1><form><label>Name <input id=name></label>"
                "<button id=send type=button onclick=\"document.title = 'Sent ' + name.value;"
                " console.log('sent', name.value)\">Send</button></form>"
                f"{images}<ul>{items}</ul>"
                "<script>window.kept = new Array(250000).fill(0).map((_, i) => i);"
                " fetch('/image/fetched.svg');</script>"
            ).encode()
            kind = "text/html; charset=utf-8"
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


class Agent:
    def __init__(self, cli, directory):
        self.cli = cli
        # Pictures and PDFs are written where the command runs.
        self.directory = directory

    def run(self, *words, timeout=60):
        """Runs one command; returns its JSON result and its time in ms."""
        started = time.perf_counter()
        done = subprocess.run(
            [self.cli, "agent", "--session", SESSION, *words, "--json"],
            capture_output=True, text=True, timeout=timeout, cwd=self.directory,
        )
        elapsed = (time.perf_counter() - started) * 1000
        if done.returncode != 0:
            raise RuntimeError(f"{' '.join(words)} failed ({done.returncode}): {done.stdout}{done.stderr}")
        lines = [line for line in done.stdout.splitlines() if line.startswith("{")]
        return (json.loads(lines[-1]) if lines else {}), elapsed


def slope(values):
    """Least-squares growth per step of a series."""
    count = len(values)
    if count < 2:
        return 0.0
    mean_x = (count - 1) / 2
    mean_y = sum(values) / count
    num = sum((x - mean_x) * (y - mean_y) for x, y in enumerate(values))
    den = sum((x - mean_x) ** 2 for x in range(count))
    return num / den


def percentile(values, share):
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, round(share * (len(ordered) - 1)))]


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
    return {
        "cpu": cpu,
        "threads": os.cpu_count(),
        "memory": memory,
        "kernel": platform.release(),
        "load_average": [round(value, 2) for value in os.getloadavg()],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("cli", type=lambda value: str(Path(value).resolve()), help="the bitter-cli to use")
    parser.add_argument("--minutes", type=float, default=10.0, help="how long to run (default 10)")
    parser.add_argument("--tabs", type=int, default=8, help="tabs opened in each cycle (default 8)")
    parser.add_argument("--sites", type=int, default=4,
                        help="loopback sites the tabs are spread over, 127.0.0.1 and up (default 4)")
    parser.add_argument("--warm-up", type=int, default=5, help="cycles left out of the growth check (default 5)")
    parser.add_argument("--max-growth", type=float, default=2.0,
                        help="allowed memory growth per cycle after the warm-up, in MiB (default 2)")
    parser.add_argument("--max-process-growth", type=int, default=2,
                        help="allowed extra processes at the end compared with after the warm-up (default 2)")
    parser.add_argument("--report", type=Path, help="write the full results as JSON to this file")
    args = parser.parse_args()
    if not os.access(args.cli, os.X_OK):
        parser.error(f"{args.cli} is not an executable bitter-cli")

    # One server for each site: the browser gives each site processes of
    # its own, and the engine keeps those of sites it saw.
    servers = [ThreadingHTTPServer(("127.0.0.1", 0), Pages)]
    port = servers[0].server_port
    for site in range(2, args.sites + 1):
        servers.append(ThreadingHTTPServer((f"127.0.0.{site}", port), Pages))
    for server in servers:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    sites = [f"http://127.0.0.{site}:{port}" for site in range(1, args.sites + 1)]
    base = sites[0]
    files = tempfile.TemporaryDirectory(prefix="soak-")
    agent = Agent(args.cli, files.name)
    result = {"machine": machine(), "settings": vars(args) | {"report": str(args.report)}}
    info = subprocess.run([str(Path(args.cli).with_name("bitter-ui")), "--debug-info"],
                          capture_output=True, text=True, timeout=10)
    if info.returncode == 0:
        result["versions"] = dict(line.rsplit(" ", 1) for line in info.stdout.splitlines())

    hosts = ",".join(f"127.0.0.{site}" for site in range(1, args.sites + 1))
    _, start_ms = agent.run("start", "--headless", "--temporary", "--hosts", hosts, timeout=120)
    cycles = []
    navigations = []  # every timed call: (command, ms)
    failure = None
    try:
        deadline = time.monotonic() + args.minutes * 60
        cycle = 0
        while time.monotonic() < deadline:
            opened = []
            for index in range(args.tabs):
                site = sites[index % len(sites)]
                tab, elapsed = agent.run("open", f"{site}/page/{cycle}-{index}")
                navigations.append(("open", elapsed))
                opened.append(tab["tab"])
            for target in (f"{base}/next/{cycle}", f"{base}/last/{cycle}"):
                _, elapsed = agent.run("goto", target)
                navigations.append(("goto", elapsed))
            _, elapsed = agent.run("back")
            navigations.append(("back", elapsed))
            # The page tools, in the tab on screen.
            for words in (("snapshot",), ("read",), ("eval", "document.title"),
                          ("screenshot",), ("pdf",), ("fill", "#name", f"cycle {cycle}"),
                          ("click", "#send"), ("console",), ("network",)):
                _, elapsed = agent.run(*words)
                navigations.append((words[0], elapsed))
            for leftover in Path(files.name).iterdir():
                leftover.unlink()
            for tab in opened:
                agent.run("close", str(tab))
            memory, _ = agent.run("memory")
            cycles.append({
                "cycle": cycle,
                "seconds": round(args.minutes * 60 - (deadline - time.monotonic()), 1),
                "total_mib": round(memory["total_kb"] / 1024, 1),
                "processes": len(memory["processes"]),
                "tabs": memory["tabs"],
                "loaded_tabs": memory["loaded_tabs"],
            })
            print(json.dumps(cycles[-1]), flush=True)
            cycle += 1
    except Exception as error:  # noqa: BLE001 - reported with the results
        failure = str(error)
    finally:
        try:
            agent.run("stop", timeout=60)
        except Exception as error:  # noqa: BLE001
            failure = failure or f"stop failed: {error}"
        for server in servers:
            server.shutdown()
        files.cleanup()

    times = {}
    for kind, elapsed in navigations:
        times.setdefault(kind, []).append(elapsed)
    result["start_ms"] = round(start_ms)
    result["call_ms"] = {
        kind: {"count": len(values), "median": round(statistics.median(values), 1),
               "p95": round(percentile(values, 0.95), 1), "max": round(max(values), 1)}
        for kind, values in times.items()
    }
    result["cycles"] = cycles
    problems = [failure] if failure else []
    measured = cycles[args.warm_up:]
    if len(measured) < 3:
        problems.append(f"only {len(cycles)} cycles ran; lengthen --minutes or lower --warm-up")
    else:
        growth = slope([entry["total_mib"] for entry in measured])
        extra = measured[-1]["processes"] - measured[0]["processes"]
        result["memory"] = {
            "after_warm_up_mib": measured[0]["total_mib"],
            "end_mib": measured[-1]["total_mib"],
            "peak_mib": max(entry["total_mib"] for entry in cycles),
            "growth_mib_per_cycle": round(growth, 2),
            "processes_after_warm_up": measured[0]["processes"],
            "processes_at_end": measured[-1]["processes"],
        }
        if growth > args.max_growth:
            problems.append(f"memory grew {growth:.2f} MiB per cycle (limit {args.max_growth})")
        if extra > args.max_process_growth:
            problems.append(f"{extra} processes were left behind (limit {args.max_process_growth})")
        if measured[-1]["tabs"] != 1:
            problems.append(f"{measured[-1]['tabs']} tabs were open at the end, not 1")
    result["problems"] = problems
    print(json.dumps({key: value for key, value in result.items() if key != "cycles"}, indent=2))
    if args.report:
        args.report.write_text(json.dumps(result, indent=2) + "\n")
    if problems:
        print("Soak test failed: " + "; ".join(problems), file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
