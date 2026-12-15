"""Debug a person's own Bitter window through the MCP debugger's --attached mode.

Run inside the headless session, with tsc on PATH:

    scripts/headless-session.sh --screen 1440x1000x24 -- \
        target/mcp-js-env/bin/python scripts/mcp-attached-check.py \
        target/debug/bitter-ui target/debug/bitter-cli

The window asks first; Enter refuses. After the person allows it, the
debugger reads the tab's scripts and source maps, follows a rebuilt script
without a navigation, and its exit ends the control while the window stays
open. Private tabs and pausing stay out of reach.
"""

import asyncio
import functools
import json
import os
import runpy
import subprocess
import sys
import tempfile
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

HERE = Path(__file__).resolve().parent
smoke = runpy.run_path(str(HERE / "daily-smoke.py"), run_name="daily_smoke")
Browser, eventually = smoke["Browser"], smoke["eventually"]
TAB, RETURN = smoke["TAB"], smoke["RETURN"]

SOURCE = """type Identifier = number;
function launch(n: number) {
  const x: Identifier = n + 1;
  document.title = String(x);
  console.log("launched", x);
}
document.querySelector("button")!.onclick = () => launch(41);
"""


def compile_app(root, updated=False):
    text = SOURCE
    if updated:
        text = (
            text.replace("type Identifier = number;", "var generation = 2;")
            .replace(": Identifier", ": number")
            .replace("n + 1", "n + 2")
        )
    (root / "app.ts").write_text(text)
    subprocess.run(
        ["tsc", "--target", "es2022", "--sourceMap", "--inlineSources", "app.ts"],
        cwd=root,
        check=True,
    )
    (root / "app.ts").unlink()


class Site(SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_message(self, *args):
        pass


def listening(pid):
    """TCP ports a process listens on, from its own socket inodes."""
    inodes = set()
    for fd in Path(f"/proc/{pid}/fd").iterdir():
        target = os.readlink(fd) if fd.is_symlink() else ""
        if target.startswith("socket:["):
            inodes.add(target[8:-1])
    ports = []
    for table in ("tcp", "tcp6"):
        for row in Path(f"/proc/{pid}/net/{table}").read_text().splitlines()[1:]:
            fields = row.split()
            if fields[3] == "0A" and fields[9] in inodes:
                ports.append(int(fields[1].rsplit(":", 1)[1], 16))
    return ports


async def check(binary, cli, directory, base):
    browser = Browser(binary, directory, None)
    browser.env["BITTER_AGENT_DIR"] = str(directory / "control")
    browser.env["PATH"] = os.environ["PATH"]
    page = f"{base}/index.html"
    browser.start()
    try:
        browser.enter(page)
        eventually(lambda: browser.matching_history(page, "Ready"), "No page")

        async def press(*keys):
            # The question shows after the window received the request.
            await asyncio.sleep(2.5)
            for key in keys:
                await asyncio.to_thread(browser.plain_key, key)
                await asyncio.sleep(0.3)

        params = StdioServerParameters(
            command=str(HERE / "mcp-js-debug.sh"),
            args=[str(cli), "--attached"],
            env=browser.env,
        )
        async with stdio_client(params) as streams, ClientSession(*streams) as client:
            await client.initialize()
            names = {t.name for t in (await client.list_tools()).tools}
            assert "js_breakpoint" not in names and "js_stack" not in names, names
            assert {"js_tabs", "js_sources", "js_evaluate", "js_log"} <= names

            async def call(tool, **args):
                reply = await client.call_tool(tool, args)
                assert not reply.isError, reply.content
                print(tool, str(reply.structuredContent)[:300], flush=True)
                return reply.structuredContent

            # Enter answers the question with Refuse.
            asked, _ = await asyncio.gather(
                client.call_tool("js_tabs", {}), press(RETURN)
            )
            assert asked.isError and "refused" in str(asked.content), asked.content
            print("PASS refused by default")

            # Tab moves to Allow.
            asked, _ = await asyncio.gather(
                client.call_tool("js_tabs", {}), press(TAB, RETURN)
            )
            assert not asked.isError, asked.content
            tabs = asked.structuredContent["tabs"]
            assert [t["url"] for t in tabs if t["debugged"]] == [page], tabs
            print("PASS allowed in the window")

            assert (await client.call_tool("js_tabs", {"open_path": "/"})).isError
            assert listening(browser.process.pid) == [], "An inspector port is open"
            # Console capture begins with the first load after consent.
            await call("js_run")

            source = "app.js::app.ts"
            first = await call("js_sources")
            assert source in first["sources"] and first["page"] == page, first
            lines = (await call("js_source", source=source))["lines"]
            assert "n + 1" in lines[2]["text"], lines
            assert (await call("js_evaluate", expression="6 * 7"))["value"] == 42
            assert await call("js_inspect", panel="Elements", selector="#go")
            await call(
                "js_evaluate", expression="document.querySelector('#go').click()"
            )
            assert (await call("js_evaluate", expression="document.title"))[
                "value"
            ] == "42"
            logged = await call("js_log", panel="Console")
            assert "launched" in json.dumps(logged), logged
            original = logged["messages"][-1]["original"]
            assert original == {"source": source, "line": 5, "column": 14}, original
            network = await call("js_log", panel="Network")
            assert "app.js" in json.dumps(network), network
            print("PASS sources, evaluation, console and network")

            # A rebuild reaches the page as a new script, without navigation.
            await asyncio.to_thread(compile_app, directory / "site", True)
            await call(
                "js_evaluate",
                expression="""new Promise((done) => {
                  window.persisted = 17;
                  const hot = document.createElement("script");
                  hot.src = "/app.js?t=2";
                  hot.onload = () => done(true);
                  document.head.appendChild(hot);
                })""",
            )
            second = await call("js_sources")
            assert second["generation"] > first["generation"], second
            lines = (await call("js_source", source=source))["lines"]
            assert "n + 2" in lines[2]["text"], lines
            await call(
                "js_evaluate", expression="document.querySelector('#go').click()"
            )
            state = await call(
                "js_evaluate", expression="[window.persisted, document.title]"
            )
            assert state["value"] == [17, "43"], state
            print("PASS live source map after a rebuild")

            refused = await client.call_tool(
                "js_evaluate", {"expression": "1", "frame": 1}
            )
            assert refused.isError and "F12" in str(refused.content)

        # The server's exit ends the control; the window stays.
        done = await asyncio.to_thread(
            subprocess.run,
            [str(cli), "agent", "--attached", "tabs"],
            check=False,
            env=browser.env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        assert done.returncode == 3, (done.stdout, done.stderr)
        await asyncio.sleep(0.5)
        assert browser.process.poll() is None, "The window closed with the control"
        assert "panicked" not in browser.log.read_text()
        print("PASS control ends with the debugger, the window stays")
    finally:
        browser.stop()


def main():
    binary, cli = (Path(a).resolve() for a in sys.argv[1:3])
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        site = directory / "site"
        site.mkdir()
        (site / "index.html").write_text(
            '<title>Ready</title><button id="go">Go</button><script src="app.js"></script>'
        )
        compile_app(site)
        handler = functools.partial(Site, directory=str(site))
        with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            base = f"http://127.0.0.1:{server.server_port}"
            try:
                asyncio.run(check(binary, cli, directory, base))
            finally:
                server.shutdown()
    print("PASS attached")


if __name__ == "__main__":
    main()
