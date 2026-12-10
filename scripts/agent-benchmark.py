#!/usr/bin/env python3
"""Measures browser MCP servers on the same loopback pages.

It starts each server as an MCP client would (standard input and output),
drives it through the same steps on the same pages, several times, and
writes every sample as JSON: the time to the first page, the time of each
action, whole tasks, the size of snapshots, the memory and processor time
of the server with every process it started, whether its screenshots show
the page, and which features its tools offer.

    cargo build --release -p bitter-ui -p bitter-cli --locked
    scripts/headless-session.sh -- python3 scripts/agent-benchmark.py \\
        --launcher target/release/bitter-cli --runs 5 --output bench.json
    python3 scripts/benchmark-report.py bench.json

`--server` picks the servers (all by default). The runs of the servers
alternate, so a machine that gets busier during the benchmark slows every
server alike. The pages are served by this script on 127.0.0.1 and
nothing else is loaded. Results are kept in docs/agent-benchmark.md.
"""

import argparse
import base64
import json
import os
import platform
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib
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
             "</select><button id=go type=button onclick=\"document.title='Sent '+"
             "document.querySelector('[name=name]').value\">Send</button></form></main>",
    "/nav": "<title>Start</title><nav><a href=/form>Form</a></nav><main><h1>Start</h1></main>",
    "/article": f"<title>Article</title><nav><a href=/form>Form</a></nav><main><h1>Pears</h1>{ARTICLE}</main>",
    "/table": f"<title>Table</title><main><h1>Items</h1><table>{TABLE}</table></main>",
    # A red square on white: a screenshot that shows the page has red in
    # its top left corner.
    "/picture": "<title>Picture</title><style>body{margin:0;background:#fff}"
                "#box{width:320px;height:320px;background:#e00000}</style><div id=box></div><p>Box</p>",
}
PAGE_ORDER = ("/form", "/article", "/table")
NAME = "Ada"


def node_tool(name):
    """An installed copy of a Node.js server, or npx when there is none."""
    found = shutil.which(name)
    return found if found else None


# What the tools of each server are called, how to start it, and how its
# snapshot names the elements the tasks use.
PROFILES = {
    "bitter": {
        "label": "Bitter Browser",
        "command": "{launcher} agent mcp --headless --temporary --own",
        "navigate": ("browser_goto", lambda url: {"url": url}),
        "snapshot": ("browser_snapshot", lambda: {"max_chars": 2_000_000}),
        "evaluate": ("browser_eval", lambda script: {"script": script}),
        "screenshot": ("browser_screenshot", lambda: {}),
        "click": ("browser_click", lambda ref: {"target": ref}),
        "fill": ("browser_fill", lambda ref, text: {"target": ref, "value": text}),
        "button": r'button "Send" \[ref=([\w.]+)\]',
        "textbox": r'textbox "Name" \[ref=([\w.]+)\]',
        "link": r'link "Form" \[ref=([\w.]+)\]',
        # Started with the server: the socket appears when it listens.
        "prewarm": "--prewarm",
    },
    "playwright": {
        "label": "Playwright MCP",
        "command": "{playwright} --headless --isolated",
        "navigate": ("browser_navigate", lambda url: {"url": url}),
        "snapshot": ("browser_snapshot", lambda: {}),
        "evaluate": ("browser_evaluate", lambda script: {"function": f"() => ({script})"}),
        "screenshot": ("browser_take_screenshot", lambda: {}),
        "click": ("browser_click", lambda ref: {"element": "the element", "ref": ref, "target": ref}),
        "fill": ("browser_type", lambda ref, text: {"element": "Name", "ref": ref, "target": ref, "text": text}),
        "button": r'button "Send" \[ref=([\w.]+)\]',
        "textbox": r'textbox "Name" \[ref=([\w.]+)\]',
        "link": r'link "Form" \[ref=([\w.]+)\]',
    },
    "chrome-devtools": {
        "label": "Chrome DevTools MCP",
        "command": "{chrome_devtools} --headless --isolated",
        # Every tool of this server names its page; the first one is 1.
        "navigate": ("navigate_page", lambda url: {"pageId": 1, "url": url}),
        "snapshot": ("take_snapshot", lambda: {"pageId": 1}),
        "evaluate": ("evaluate_script", lambda script: {"pageId": 1, "function": f"() => ({script})"}),
        "screenshot": ("take_screenshot", lambda: {"pageId": 1}),
        "click": ("click", lambda ref: {"pageId": 1, "uid": ref}),
        "fill": ("fill", lambda ref, text: {"pageId": 1, "uid": ref, "value": text}),
        "button": r'uid=(\S+) button "Send"',
        "textbox": r'uid=(\S+) textbox "Name"',
        "link": r'uid=(\S+) link "Form"',
    },
    "lightpanda": {
        "label": "Lightpanda",
        "command": "lightpanda mcp",
        "navigate": ("goto", lambda url: {"url": url}),
        "snapshot": ("tree", lambda: {}),
        "evaluate": ("evaluate", lambda script: {"script": script}),
        "screenshot": ("screenshot", lambda: {}),
        "click": ("click", lambda ref: {"backendNodeId": int(ref)}),
        "fill": ("fill", lambda ref, text: {"backendNodeId": int(ref), "value": text}),
        "button": r"(\d+) \[i\] button 'Send'",
        "textbox": r"(\d+) \[i\] textbox 'Name'",
        "link": r"(\d+) \[i\] link 'Form'",
    },
}

# Features, and the tools that offer each in every server.
FEATURES = {
    "Navigate, back and forward": {
        "bitter": ["browser_back"], "playwright": ["browser_navigate_back"],
        "chrome-devtools": ["navigate_page"], "lightpanda": []},
    "Accessibility snapshot with references": {
        "bitter": ["browser_snapshot"], "playwright": ["browser_snapshot"],
        "chrome-devtools": ["take_snapshot"], "lightpanda": ["tree"]},
    "Click, type, fill forms, select": {
        "bitter": ["browser_fill_form"], "playwright": ["browser_fill_form"],
        "chrome-devtools": ["fill_form"], "lightpanda": ["fill", "selectOption"]},
    "Page as Markdown or text": {
        "bitter": ["browser_read"], "playwright": [], "chrome-devtools": [], "lightpanda": ["markdown"]},
    "Structured data extraction": {
        "bitter": ["browser_extract"], "playwright": [], "chrome-devtools": [],
        "lightpanda": ["extract"]},
    "Tabs": {
        "bitter": ["browser_tabs"], "playwright": ["browser_tabs"],
        "chrome-devtools": ["list_pages"], "lightpanda": []},
    "Console messages": {
        "bitter": ["browser_console"], "playwright": ["browser_console_messages"],
        "chrome-devtools": ["list_console_messages"], "lightpanda": ["consoleLogs"]},
    "Network log with bodies": {
        "bitter": ["browser_body"], "playwright": ["browser_network_request"],
        "chrome-devtools": ["get_network_request"], "lightpanda": []},
    "Block, mock or redirect requests": {
        "bitter": ["browser_mock"], "playwright": [], "chrome-devtools": [], "lightpanda": []},
    "Cookies": {
        "bitter": ["browser_cookies"], "playwright": [], "chrome-devtools": [],
        "lightpanda": ["getCookies"]},
    "File upload": {
        "bitter": ["browser_upload"], "playwright": ["browser_file_upload"],
        "chrome-devtools": ["upload_file"], "lightpanda": []},
    "Dialogs": {
        "bitter": ["browser_dialogs"], "playwright": ["browser_handle_dialog"],
        "chrome-devtools": ["handle_dialog"], "lightpanda": []},
    "Device and network emulation": {
        "bitter": ["browser_emulate"], "playwright": ["browser_emulate_media"],
        "chrome-devtools": ["emulate"], "lightpanda": []},
    "PDF of a page": {
        "bitter": ["browser_pdf"], "playwright": [], "chrome-devtools": [], "lightpanda": []},
    "Performance metrics and traces": {
        "bitter": ["browser_perf"], "playwright": [],
        "chrome-devtools": ["performance_start_trace"], "lightpanda": []},
    "Video of the session": {
        "bitter": ["browser_video"], "playwright": [], "chrome-devtools": ["screencast_start"],
        "lightpanda": []},
    "Accessibility audit": {
        "bitter": ["browser_audit"], "playwright": [], "chrome-devtools": ["lighthouse_audit"],
        "lightpanda": []},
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
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


def process_tree(root):
    """The pids of a process and everything it started that still runs."""
    children = {}
    for entry in Path("/proc").iterdir():
        if entry.name.isdigit():
            try:
                fields = (entry / "stat").read_text().rsplit(")", 1)[1].split()
                children.setdefault(int(fields[1]), []).append(int(entry.name))
            except (OSError, IndexError, ValueError):
                pass
    found, queue = [], [root]
    while queue:
        pid = queue.pop()
        found.append(pid)
        queue.extend(children.get(pid, []))
    return found


def tree_pss_kb(pids):
    """The proportional set size of processes: memory they share is
    counted once, so browsers with many processes compare fairly."""
    total, count = 0, 0
    for pid in pids:
        try:
            rollup = Path(f"/proc/{pid}/smaps_rollup").read_text()
        except OSError:
            continue
        for line in rollup.splitlines():
            if line.startswith("Pss:"):
                total += int(line.split()[1])
                count += 1
                break
    return total, count


def tree_cpu_seconds(pids):
    """Processor time of processes, with that of their ended children."""
    ticks = os.sysconf("SC_CLK_TCK")
    total = 0
    for pid in pids:
        try:
            fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
        except OSError:
            continue
        # utime, stime, cutime, cstime: fields 14 to 17 of stat.
        total += sum(int(value) for value in fields[11:15])
    return total / ticks


class Server:
    """An MCP server on standard input and output."""

    def __init__(self, command, env, directory):
        # In a directory of its own: some servers write files where they
        # are started.
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.DEVNULL, env=env, text=True, cwd=directory)
        self.next = 0
        self.peak_kb = 0
        self.sampling = True
        self.sampler = threading.Thread(target=self.sample, daemon=True)
        self.sampler.start()

    def sample(self):
        while self.sampling and self.process.poll() is None:
            kb, _ = tree_pss_kb(process_tree(self.process.pid))
            self.peak_kb = max(self.peak_kb, kb)
            time.sleep(0.1)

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
            raise RuntimeError(f"{tool}: {text_of(result)[:300]}")
        return result

    def close(self):
        self.sampling = False
        try:
            self.process.stdin.close()
            self.process.wait(timeout=20)
        except (OSError, subprocess.TimeoutExpired):
            self.process.kill()
            self.process.wait()


def text_of(result):
    return "".join(part.get("text", "") for part in result.get("content", []))


def image_of(result):
    for part in result.get("content", []):
        if part.get("type") == "image":
            return base64.b64decode(part["data"])
    return None


def red_share(png, rows=400):
    """The share of clearly red pixels in the top rows of a PNG: the red
    square of /picture covers about a quarter of them."""
    if not png or png[:8] != b"\x89PNG\r\n\x1a\n":
        return 0.0
    position, idat, palette = 8, b"", None
    width = height = depth = kind = interlace = 0
    while position < len(png):
        length, name = struct.unpack(">I4s", png[position:position + 8])
        data = png[position + 8:position + 8 + length]
        if name == b"IHDR":
            width, height, depth, kind, _, _, interlace = struct.unpack(">IIBBBBB", data)
        elif name == b"PLTE":
            palette = [data[i:i + 3] for i in range(0, len(data), 3)]
        elif name == b"IDAT":
            idat += data
        position += 12 + length
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}.get(kind)
    if depth != 8 or interlace or channels is None:
        return 0.0
    raw = zlib.decompress(idat)
    stride = width * channels
    previous = bytearray(stride)
    red = total = 0
    for row in range(min(rows, height)):
        start = row * (stride + 1)
        method, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        for i in range(stride):
            left = line[i - channels] if i >= channels else 0
            up = previous[i]
            corner = previous[i - channels] if i >= channels else 0
            if method == 1:
                line[i] = (line[i] + left) & 255
            elif method == 2:
                line[i] = (line[i] + up) & 255
            elif method == 3:
                line[i] = (line[i] + (left + up) // 2) & 255
            elif method == 4:
                guess = left + up - corner
                pa, pb, pc = abs(guess - left), abs(guess - up), abs(guess - corner)
                line[i] = (line[i] + (left if pa <= pb and pa <= pc else up if pb <= pc else corner)) & 255
        previous = line
        for x in range(0, width, 4):
            pixel = line[x * channels:(x + 1) * channels]
            if kind == 3:
                r, g, b = palette[pixel[0]] if palette and pixel[0] < len(palette) else (0, 0, 0)
            elif kind in (0, 4):
                r = g = b = pixel[0]
            else:
                r, g, b = pixel[0], pixel[1], pixel[2]
            total += 1
            red += r > 180 and g < 80 and b < 80
    return red / total if total else 0.0


def measure(name, command, base, rounds, env, directory):
    """One run of one server: start it, then the rounds."""
    profile = PROFILES[name]
    run = {"times": {}, "failures": {}, "snapshot_chars": {}}

    def note(step, took):
        run["times"].setdefault(step, []).append(round(took, 2))

    def failed(step, error):
        run["failures"].setdefault(step, str(error)[:300])

    started = time.monotonic()
    server = Server(command, env, directory)
    try:
        server.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                      "clientInfo": {"name": "agent-benchmark", "version": "2"}})
        server.notify("notifications/initialized")
        run["tools"] = sorted(tool["name"] for tool in server.request("tools/list")["tools"])

        def timed(step, *arguments):
            tool, make = profile[step]
            before = time.monotonic()
            result = server.call(tool, make(*arguments))
            took = (time.monotonic() - before) * 1000
            note(step, took)
            return took, result

        def reference(snapshot, kind):
            found = re.search(profile[kind], text_of(snapshot))
            if not found:
                raise RuntimeError(f"no {kind} in the snapshot: {text_of(snapshot)[:300]}")
            return found.group(1)

        # The first page includes starting the browser.
        tool, make = profile["navigate"]
        server.call(tool, make(f"{base}/form"))
        run["first_page_ms"] = round((time.monotonic() - started) * 1000)

        for round_number in range(rounds):
            for path in PAGE_ORDER:
                try:
                    timed("navigate", base + path)
                    _, snapshot = timed("snapshot")
                    run["snapshot_chars"][path] = len(text_of(snapshot))
                    _, value = timed("evaluate", "document.title")
                    if path[1:].lower() not in text_of(value).lower():
                        raise RuntimeError(f"evaluate gave {text_of(value)[:200]}")
                    timed("screenshot")
                except Exception as error:  # noqa: BLE001 - counted
                    failed(path, error)
            # A whole task: open the form, find the field and the button,
            # fill the field, send, check what the page did.
            try:
                began = time.monotonic()
                timed("navigate", f"{base}/form")
                _, snapshot = timed("snapshot")
                timed("fill", reference(snapshot, "textbox"), NAME)
                timed("click", reference(snapshot, "button"))
                _, title = timed("evaluate", "document.title")
                if f"Sent {NAME}" not in text_of(title):
                    raise RuntimeError(f"the page title is {text_of(title)[:200]}")
                note("form_task", (time.monotonic() - began) * 1000)
            except Exception as error:  # noqa: BLE001
                failed("form_task", error)
            # A click that loads another page.
            try:
                timed("navigate", f"{base}/nav")
                _, snapshot = timed("snapshot")
                link = reference(snapshot, "link")
                before = time.monotonic()
                server.call(profile["click"][0], profile["click"][1](link))
                note("click_link", (time.monotonic() - before) * 1000)
                _, title = timed("evaluate", "document.title")
                if "Form" not in text_of(title):
                    raise RuntimeError(f"after the link the title is {text_of(title)[:200]}")
            except Exception as error:  # noqa: BLE001
                failed("click_link", error)
            if round_number == 0:
                try:
                    timed("navigate", f"{base}/picture")
                    _, shot = timed("screenshot")
                    run["picture_red_share"] = round(red_share(image_of(shot)), 4)
                except Exception as error:  # noqa: BLE001
                    failed("picture", error)
        pids = process_tree(server.process.pid)
        memory_kb, processes = tree_pss_kb(pids)
        run["cpu_seconds"] = round(tree_cpu_seconds(pids), 2)
        run["memory_end_mb"] = round(memory_kb / 1024, 1)
        run["memory_peak_mb"] = round(max(server.peak_kb, memory_kb) / 1024, 1)
        run["processes"] = processes
        run["wall_seconds"] = round(time.monotonic() - started, 2)
        return run
    finally:
        server.close()


def warm_up(name, command, base, env, directory):
    """An unmeasured start, as on a computer that used the server before:
    downloads, caches and compiled filter lists are in place. It waits
    until the server and its browser stop working, at most 3 minutes."""
    profile = PROFILES[name]
    server = Server(command, env, directory)
    try:
        server.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                      "clientInfo": {"name": "agent-benchmark", "version": "2"}})
        server.notify("notifications/initialized")
        tool, make = profile["navigate"]
        server.call(tool, make(f"{base}/form"))
        deadline = time.monotonic() + 180
        before = tree_cpu_seconds(process_tree(server.process.pid))
        quiet = 0
        while quiet < 3 and time.monotonic() < deadline:
            time.sleep(1)
            now = tree_cpu_seconds(process_tree(server.process.pid))
            quiet = quiet + 1 if now - before < 0.1 else 0
            before = now
    finally:
        server.close()


def measure_prewarmed(command, base, env, directory):
    """The first page of a server that started its browser with itself.

    The time to the browser's socket is the cold start of the browser; the
    first page after it is what a client that connects later waits for.
    """
    started = time.monotonic()
    server = Server(command + [PROFILES["bitter"]["prewarm"]], env, directory)
    try:
        socket = Path(directory) / "agent.sock"
        while not socket.exists():
            if time.monotonic() - started > 60:
                raise AssertionError("The prewarmed browser never listened")
            time.sleep(0.01)
        browser_start_ms = (time.monotonic() - started) * 1000
        server.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                      "clientInfo": {"name": "agent-benchmark", "version": "2"}})
        server.notify("notifications/initialized")
        tool, make = PROFILES["bitter"]["navigate"]
        before = time.monotonic()
        server.call(tool, make(f"{base}/form"))
        return {"browser_start_ms": round(browser_start_ms),
                "first_page_ms": round((time.monotonic() - before) * 1000)}
    finally:
        server.close()


def machine():
    cpu = "unknown"
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                cpu = line.split(":", 1)[1].strip()
                break
    except OSError:
        pass
    return {"cpu": cpu, "threads": os.cpu_count(), "kernel": platform.release(),
            "load_average_at_start": [round(value, 2) for value in os.getloadavg()]}


def versions(launcher):
    found = {}
    info = subprocess.run([str(Path(launcher).resolve().with_name("bitter-ui")), "--debug-info"],
                          capture_output=True, text=True, timeout=20)
    if info.returncode == 0:
        found["bitter"] = info.stdout.strip().replace("\n", ", ")
    for name, package in (("playwright", "@playwright/mcp"), ("chrome-devtools", "chrome-devtools-mcp")):
        tool = node_tool({"playwright": "playwright-mcp", "chrome-devtools": "chrome-devtools-mcp"}[name])
        if tool:
            manifest = Path(os.path.realpath(tool)).parent
            while manifest != manifest.parent and not (manifest / "package.json").exists():
                manifest = manifest.parent
            try:
                found[name] = f"{package} " + json.loads((manifest / "package.json").read_text())["version"]
            except (OSError, ValueError, KeyError):
                pass
    for name, command in (("chrome", ["google-chrome-stable", "--version"]),
                          ("lightpanda", ["lightpanda", "version"])):
        try:
            found[name] = subprocess.run(command, capture_output=True, text=True, timeout=20).stdout.strip()
        except OSError:
            pass
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--server", action="append", choices=sorted(PROFILES),
                        help="A server to measure; give it again for several (default: all)")
    parser.add_argument("--launcher", default="bitter-cli", help="The bitter-cli of the bitter profile")
    parser.add_argument("--runs", type=int, default=5, help="Starts of each server (default 5)")
    parser.add_argument("--rounds", type=int, default=5, help="Rounds of steps in each run (default 5)")
    parser.add_argument("--prewarm-runs", type=int, default=3,
                        help="Prewarmed starts of Bitter Browser (default 3)")
    parser.add_argument("--output", type=Path, help="Write every sample as JSON to this file")
    args = parser.parse_args()
    names = args.server or list(PROFILES)
    # The servers start in directories of their own.
    if os.sep in args.launcher:
        args.launcher = str(Path(args.launcher).resolve())

    pages = ThreadingHTTPServer(("127.0.0.1", 0), Pages)
    threading.Thread(target=pages.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{pages.server_port}"
    commands = {}
    for name in names:
        command = PROFILES[name]["command"].format(
            launcher=args.launcher,
            playwright=node_tool("playwright-mcp") or "npx -y @playwright/mcp@latest",
            chrome_devtools=node_tool("chrome-devtools-mcp") or "npx -y chrome-devtools-mcp@latest")
        commands[name] = shlex.split(command)
    results = {
        "date": time.strftime("%Y-%m-%d"),
        "machine": machine(),
        "versions": versions(args.launcher),
        "settings": {"runs": args.runs, "rounds": args.rounds},
        "servers": {name: {"label": PROFILES[name]["label"], "command": " ".join(commands[name]),
                           "runs": []} for name in names},
    }
    for name in names:
        with tempfile.TemporaryDirectory(prefix="bb-", dir="/tmp") as control:
            print(f"Warming up {name}", file=sys.stderr, flush=True)
            warm_up(name, commands[name], base, os.environ | {"BITTER_AGENT_DIR": control}, control)
    for run_number in range(args.runs):
        for name in names:
            with tempfile.TemporaryDirectory(prefix="bb-", dir="/tmp") as control:
                # A control directory of its own: no browser of the person
                # is reached, and none is left.
                env = os.environ | {"BITTER_AGENT_DIR": control}
                print(f"Run {run_number + 1}/{args.runs}: {name}", file=sys.stderr, flush=True)
                try:
                    run = measure(name, commands[name], base, args.rounds, env, control)
                except Exception as error:  # noqa: BLE001 - reported
                    run = {"error": str(error)[:500]}
                results["servers"][name]["runs"].append(run)
    if "bitter" in names:
        prewarmed = []
        for _ in range(args.prewarm_runs):
            with tempfile.TemporaryDirectory(prefix="bb-", dir="/tmp") as control:
                env = os.environ | {"BITTER_AGENT_DIR": control}
                prewarmed.append(measure_prewarmed(commands["bitter"], base, env, control))
        results["servers"]["bitter"]["prewarmed"] = prewarmed
    for name in names:
        tools = next((run["tools"] for run in results["servers"][name]["runs"] if "tools" in run), [])
        results["servers"][name]["features"] = {
            feature: any(tool in tools for tool in by_server.get(name, []))
            for feature, by_server in FEATURES.items()}
    results["machine"]["load_average_at_end"] = [round(value, 2) for value in os.getloadavg()]
    text = json.dumps(results, indent=1)
    if args.output:
        args.output.write_text(text + "\n")
    else:
        print(text)


if __name__ == "__main__":
    main()
