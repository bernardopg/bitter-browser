#!/usr/bin/env python3
"""Measures a browser's MCP server on loopback pages.

It starts the server as an MCP client would (standard input and output),
drives it through the same steps on the same pages, and reports the time
to the first page, the time per action, the size of a snapshot and the
memory of the server with every process it started.

    scripts/headless-session.sh -- python3 scripts/agent-benchmark.py \\
        --server bitter --launcher target/release/bitter-cli

    python3 scripts/agent-benchmark.py --server playwright
    python3 scripts/agent-benchmark.py --server chrome-devtools

`--server` names a profile below: the command that starts the server and
the names its tools have. `--command` replaces the command. The pages are
served by this script on 127.0.0.1 and nothing else is loaded.
"""

import argparse
import json
import os
import re
import shlex
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ARTICLE = "".join(
    f"<h2>Section {n}</h2><p>{'Pears flower early, and a late frost takes the crop. ' * 12}</p>"
    for n in range(40)
)
TABLE = "".join(
    f"<tr><td>{n}</td><td><a href='/item/{n}'>Item {n}</a></td><td><button>Buy {n}</button></td></tr>"
    for n in range(1500)
)
PAGES = {
    "/form": "<title>Form</title><main><h1>Sign up</h1><form><label>Name <input name=name></label>"
             "<label>Mail <input type=email name=mail></label><select name=plan><option>Free<option>Paid"
             "</select><button id=go type=button onclick=\"document.title='Sent'\">Send</button></form></main>",
    "/article": f"<title>Article</title><nav><a href=/form>Form</a></nav><main><h1>Pears</h1>{ARTICLE}</main>",
    "/table": f"<title>Table</title><main><h1>Items</h1><table>{TABLE}</table></main>",
}

# What the tools of each server are called, and how to start it.
PROFILES = {
    "bitter": {
        "command": "{launcher} agent mcp --headless --temporary --own",
        "navigate": ("browser_goto", lambda url: {"url": url}),
        "snapshot": ("browser_snapshot", lambda: {"max_chars": 2_000_000}),
        "evaluate": ("browser_eval", lambda script: {"script": script}),
        "screenshot": ("browser_screenshot", lambda: {}),
        "click": ("browser_click", lambda ref: {"target": ref}),
        "button": r'button "Send" \[ref=([\w.]+)\]',
        # Started with the server: the socket appears when it listens.
        "prewarm": "--prewarm",
    },
    "playwright": {
        "command": "npx -y @playwright/mcp@latest --headless --isolated",
        "navigate": ("browser_navigate", lambda url: {"url": url}),
        "snapshot": ("browser_snapshot", lambda: {}),
        "evaluate": ("browser_evaluate", lambda script: {"function": f"() => ({script})"}),
        "screenshot": ("browser_take_screenshot", lambda: {}),
        "click": ("browser_click", lambda ref: {"element": "Send button", "ref": ref, "target": ref}),
        "button": r'button "Send" \[ref=([\w.]+)\]',
    },
    "chrome-devtools": {
        "command": "npx -y chrome-devtools-mcp@latest --headless --isolated",
        # Every tool of this server names its page; the first one is 1.
        "navigate": ("navigate_page", lambda url: {"pageId": 1, "url": url}),
        "snapshot": ("take_snapshot", lambda: {"pageId": 1}),
        "evaluate": ("evaluate_script", lambda script: {"pageId": 1, "function": f"() => ({script})"}),
        "screenshot": ("take_screenshot", lambda: {"pageId": 1}),
        "click": ("click", lambda ref: {"pageId": 1, "uid": ref}),
        "button": r'uid=(\S+) button "Send"',
    },
}


class Pages(BaseHTTPRequestHandler):
    def do_GET(self):
        body = PAGES.get(self.path.split("?")[0])
        if body is None:
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        data = ("<!doctype html><html lang=en><meta charset=utf-8>" + body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


class Server:
    """An MCP server on standard input and output."""

    def __init__(self, command, env, directory):
        # In a directory of its own: some servers write files where they
        # are started.
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.DEVNULL, env=env, text=True, cwd=directory)
        self.next = 0

    def request(self, method, params=None, timeout=180):
        self.next += 1
        message = {"jsonrpc": "2.0", "id": self.next, "method": method}
        if params is not None:
            message["params"] = params
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            line = self.process.stdout.readline()
            if not line:
                raise RuntimeError(f"The server ended during {method}")
            try:
                answer = json.loads(line)
            except json.JSONDecodeError:
                continue
            if answer.get("id") == self.next:
                if "error" in answer:
                    raise RuntimeError(f"{method}: {answer['error']}")
                return answer["result"]
        raise RuntimeError(f"No answer to {method}")

    def notify(self, method):
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", "method": method}) + "\n")
        self.process.stdin.flush()

    def call(self, tool, arguments):
        result = self.request("tools/call", {"name": tool, "arguments": arguments})
        if result.get("isError"):
            raise RuntimeError(f"{tool}: {result['content']}")
        return result

    def memory_kb(self):
        """The memory of the server and everything it started.

        The proportional set size: memory that processes share is counted
        once, so browsers with many processes compare fairly."""
        children = {}
        for entry in Path("/proc").iterdir():
            if entry.name.isdigit():
                try:
                    fields = (entry / "stat").read_text().rsplit(")", 1)[1].split()
                    children.setdefault(int(fields[1]), []).append(int(entry.name))
                except (OSError, IndexError, ValueError):
                    pass
        total, count, queue = 0, 0, [self.process.pid]
        while queue:
            pid = queue.pop()
            queue.extend(children.get(pid, []))
            try:
                rollup = Path(f"/proc/{pid}/smaps_rollup").read_text()
            except OSError:
                continue
            for line in rollup.splitlines():
                if line.startswith("Pss:"):
                    total += int(line.split()[1])
                    count += 1
        return total, count

    def close(self):
        try:
            self.process.stdin.close()
            self.process.wait(timeout=20)
        except (OSError, subprocess.TimeoutExpired):
            self.process.kill()
            self.process.wait()


def text_of(result):
    return "".join(part.get("text", "") for part in result.get("content", []))


def measure(profile, command, base, rounds, env, directory):
    started = time.monotonic()
    server = Server(command, env, directory)
    try:
        server.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                      "clientInfo": {"name": "agent-benchmark", "version": "1"}})
        server.notify("notifications/initialized")
        tools = {tool["name"] for tool in server.request("tools/list")["tools"]}
        for step in ("navigate", "snapshot", "evaluate", "screenshot", "click"):
            assert profile[step][0] in tools, f"The server has no tool {profile[step][0]}"

        def timed(step, *arguments):
            tool, make = profile[step]
            before = time.monotonic()
            result = server.call(tool, make(*arguments))
            return (time.monotonic() - before) * 1000, result

        # The first page includes starting the browser.
        timed("navigate", f"{base}/form")
        first_page_ms = (time.monotonic() - started) * 1000

        times = {name: [] for name in ("navigate", "snapshot", "evaluate", "screenshot", "click")}
        sizes = {}
        for _ in range(rounds):
            for path in ("/form", "/article", "/table"):
                took, _ = timed("navigate", base + path)
                times["navigate"].append(took)
                took, snapshot = timed("snapshot")
                times["snapshot"].append(took)
                sizes[path] = len(text_of(snapshot))
                took, value = timed("evaluate", "document.title")
                times["evaluate"].append(took)
                assert path[1:].lower() in text_of(value).lower(), (path, text_of(value))
                took, _ = timed("screenshot")
                times["screenshot"].append(took)
            timed("navigate", f"{base}/form")
            # Each server clicks the button by the reference of its own
            # snapshot, with its own click tool.
            _, seen = timed("snapshot")
            found = re.search(profile["button"], text_of(seen))
            assert found, f"No reference of the button in the snapshot: {text_of(seen)[:400]}"
            took, _ = timed("click", found.group(1))
            times["click"].append(took)
            _, title = timed("evaluate", "document.title")
            assert "Sent" in text_of(title), text_of(title)
        memory_kb, processes = server.memory_kb()
        return {
            "tools": len(tools),
            "first_page_ms": round(first_page_ms),
            "median_ms": {name: round(statistics.median(values), 1) for name, values in times.items()},
            "snapshot_chars": sizes,
            "memory_mb": round(memory_kb / 1024),
            "processes": processes,
        }
    finally:
        server.close()


def measure_prewarmed(profile, command, base, env, directory):
    """The first page of a server that started its browser with itself.

    The time to the browser's socket is the cold start of the browser; the
    first page after it is what a client that connects later waits for.
    """
    started = time.monotonic()
    server = Server(command + [profile["prewarm"]], env, directory)
    try:
        socket = Path(directory) / "agent.sock"
        while not socket.exists():
            if time.monotonic() - started > 60:
                raise AssertionError("The prewarmed browser never listened")
            time.sleep(0.01)
        browser_start_ms = (time.monotonic() - started) * 1000
        server.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                      "clientInfo": {"name": "agent-benchmark", "version": "1"}})
        server.notify("notifications/initialized")
        tool, make = profile["navigate"]
        before = time.monotonic()
        server.call(tool, make(f"{base}/form"))
        return {
            "browser_start_ms": round(browser_start_ms),
            "first_page_prewarmed_ms": round((time.monotonic() - before) * 1000),
        }
    finally:
        server.close()


def table(results):
    names = list(results)
    rows = [
        ("Tools offered", lambda r: r["tools"]),
        ("First page, with the start (ms)", lambda r: r["first_page_ms"]),
        ("Browser start with `--prewarm` (ms)", lambda r: r.get("browser_start_ms", "—")),
        ("First page after a prewarmed start (ms)", lambda r: r.get("first_page_prewarmed_ms", "—")),
        ("Navigate, median (ms)", lambda r: r["median_ms"]["navigate"]),
        ("Snapshot, median (ms)", lambda r: r["median_ms"]["snapshot"]),
        ("Evaluate, median (ms)", lambda r: r["median_ms"]["evaluate"]),
        ("Screenshot, median (ms)", lambda r: r["median_ms"]["screenshot"]),
        ("Click, median (ms)", lambda r: r["median_ms"]["click"]),
        ("Snapshot of the form (characters)", lambda r: r["snapshot_chars"]["/form"]),
        ("Snapshot of the article (characters)", lambda r: r["snapshot_chars"]["/article"]),
        ("Snapshot of the table (characters)", lambda r: r["snapshot_chars"]["/table"]),
        ("Memory at the end (MiB, proportional)", lambda r: r["memory_mb"]),
        ("Processes", lambda r: r["processes"]),
    ]
    lines = ["| Measure | " + " | ".join(names) + " |", "| --- |" + " ---: |" * len(names)]
    for label, value in rows:
        lines.append(f"| {label} | " + " | ".join(str(value(results[name])) for name in names) + " |")
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--server", action="append", choices=sorted(PROFILES), required=True,
                        help="The server to measure; give it again to compare several")
    parser.add_argument("--command", help="The command that starts the server, instead of the profile's")
    parser.add_argument("--launcher", default="bitter-cli", help="The bitter-cli to use for the bitter profile")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--json", action="store_true", help="Print the numbers as JSON")
    args = parser.parse_args()

    pages = ThreadingHTTPServer(("127.0.0.1", 0), Pages)
    threading.Thread(target=pages.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{pages.server_port}"
    results = {}
    for name in args.server:
        profile = PROFILES[name]
        command = shlex.split(args.command or profile["command"].format(launcher=args.launcher))
        with tempfile.TemporaryDirectory(prefix="bb-", dir="/tmp") as control:
            # A control directory of its own: no browser of the person is
            # reached, and none is left.
            env = os.environ | {"BITTER_AGENT_DIR": control}
            print(f"Measuring {name}: {' '.join(command)}", file=sys.stderr)
            results[name] = measure(profile, command, base, args.rounds, env, control)
        if "prewarm" in profile:
            with tempfile.TemporaryDirectory(prefix="bb-", dir="/tmp") as control:
                env = os.environ | {"BITTER_AGENT_DIR": control}
                results[name] |= measure_prewarmed(profile, command, base, env, control)
    print(json.dumps(results, indent=2) if args.json else table(results))


if __name__ == "__main__":
    main()
