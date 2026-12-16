"""Debug a person's own Bitter window through the MCP debugger's --attached mode.

Run inside the headless session, with tsc on PATH:

    scripts/headless-session.sh --screen 1440x1000x24 -- \
        target/mcp-js-env/bin/python scripts/mcp-attached-check.py \
        target/debug/bitter-ui target/debug/bitter-cli [VITE_BIN]

With VITE_BIN (node_modules/.bin/vite), the tab also loads a Vite dev
server and follows a module that HMR replaces.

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
import socket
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
vite_check = runpy.run_path(str(HERE / "mcp-vite-check.py"), run_name="vite_check")
CONTROL, SHIFT, KEY_N, KEY_W = 0xFFE3, 0xFFE1, 0x006E, 0x0077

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


def raw(cli, env, *args):
    """The control socket itself, without the MCP server's filter."""
    done = subprocess.run(
        [str(cli), "agent", "--attached", *args, "--json"],
        check=False,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    return done.returncode, json.loads(done.stdout or "{}")


async def private_tab(call, client, browser, cli, base, page):
    """A private tab is neither listed nor selectable, even on screen."""
    before = (await call("js_tabs"))["tabs"]
    secret = f"{base}/index.html?secret=private"
    await asyncio.to_thread(browser.plain_key, KEY_N, CONTROL, SHIFT)
    await asyncio.sleep(1.0)
    await asyncio.to_thread(browser.enter, secret)

    def opened():
        code, listed = raw(cli, browser.env, "tabs")
        hidden = [t for t in listed.get("tabs", []) if t.get("private")]
        return hidden if code == 0 and hidden and hidden[0]["url"] == secret else None

    hidden = await asyncio.to_thread(eventually, opened, "No private tab")
    assert hidden[0]["active"], hidden
    after = (await call("js_tabs"))["tabs"]
    assert after == before, (before, after)
    assert secret not in json.dumps(after)
    refused = await client.call_tool("js_tabs", {"select": hidden[0]["id"]})
    assert refused.isError and "private" in str(refused.content), refused.content
    url = await call("js_evaluate", expression="document.URL")
    assert url["value"] == page, url
    assert (await call("js_sources"))["page"] == page
    logged = await call("js_log", panel="Network")
    assert "secret=private" not in json.dumps(logged)
    # The browser itself lets the attached program reach every tab, as its
    # question says; only this MCP server leaves private tabs out.
    code, reached = raw(
        cli, browser.env, "eval", "document.URL", "--tab", hidden[0]["id"]
    )
    print("NOTE control socket on the private tab:", code, json.dumps(reached)[:300])
    await asyncio.to_thread(browser.key, "ctrl+w")

    def closed():
        code, listed = raw(cli, browser.env, "tabs")
        return code == 0 and not any(t.get("private") for t in listed["tabs"])

    await asyncio.to_thread(eventually, closed, "The private tab stayed open")
    print("PASS private tab neither listed, selected nor read")


async def vite_hmr(call, vite, directory):
    """Follow a module that Vite's HMR replaces in the person's tab."""
    root = directory / "vite"
    root.mkdir()
    vite_check["write_app"](root)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = str(sock.getsockname()[1])
    server = await asyncio.to_thread(
        subprocess.Popen,
        [vite, str(root), "--port", port, "--strictPort", "--host", "127.0.0.1"],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    try:
        url = f"http://127.0.0.1:{port}/"
        counter = "src/counter.ts::src/counter.ts"
        main = "src/main.ts::src/main.ts"
        for _ in range(100):
            with socket.socket() as sock:
                if sock.connect_ex(("127.0.0.1", int(port))) == 0:
                    break
            await asyncio.sleep(0.1)
        await call(
            "js_evaluate", expression=f"void (location.href = {json.dumps(url)})"
        )
        for _ in range(100):
            listed = await call("js_sources")
            if listed["page"] == url and counter in listed["sources"]:
                break
            await asyncio.sleep(0.2)
        else:
            raise AssertionError(f"Vite modules not read: {listed}")
        assert main in listed["sources"], listed
        lines = (await call("js_source", source=counter))["lines"]
        assert "n + 1" in lines[2]["text"], lines
        logged = await call("js_log", panel="Console")
        ready = next(m for m in logged["messages"] if m["text"] == "main ready")
        assert ready["original"]["source"] == main, ready
        assert ready["original"]["line"] == 5, ready

        click = "document.querySelector('#go').click()"
        await call("js_evaluate", expression="window.marker = 'kept'")
        await call("js_evaluate", expression=click)
        assert (await call("js_evaluate", expression="document.title"))["value"] == "42"
        before = listed["generation"]
        (root / "src/counter.ts").write_text(vite_check["UPDATED"])
        for _ in range(100):
            listed = await call("js_sources")
            lines = (await call("js_source", source=counter))["lines"]
            if listed["generation"] > before and "n + 2" in lines[2]["text"]:
                break
            await asyncio.sleep(0.2)
        else:
            raise AssertionError("HMR never reached the debugger")
        await call("js_evaluate", expression=click)
        state = await call(
            "js_evaluate",
            expression="[window.persisted, window.marker, document.title]",
        )
        assert state["value"] == [17, "kept", "43"], state
        print("PASS Vite HMR in a personal tab")
    finally:
        os.killpg(server.pid, 15)
        await asyncio.to_thread(server.wait, 10)


async def check(binary, cli, directory, base, vite=None):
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

            await private_tab(call, client, browser, cli, base, page)
            if vite:
                await vite_hmr(call, vite, directory)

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
    vite = str(Path(sys.argv[3]).resolve()) if len(sys.argv) > 3 else None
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
                asyncio.run(check(binary, cli, directory, base, vite))
            finally:
                server.shutdown()
    print("PASS attached")


if __name__ == "__main__":
    main()
