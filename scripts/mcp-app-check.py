"""Compile TypeScript, then debug it through Bitter's real stdio server."""

import asyncio
import json
import runpy
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def benchmark(client, folder):
    """Time validated calls on the warm static application, including stdio."""
    probes = {
        "Elements": ("js_inspect", {"panel": "Elements", "selector": "#go"}, "BUTTON"),
        "Storage": ("js_inspect", {"panel": "Storage"}, "local"),
        "Performance": ("js_inspect", {"panel": "Performance"}, "app.js"),
        "Console": ("js_log", {"panel": "Console"}, "messages"),
        "Network": ("js_log", {"panel": "Network"}, "app.js"),
        "Tabs": ("js_tabs", {}, "index.html"),
    }
    samples = {name: [] for name in probes}
    for _ in range(20):
        for name, (tool, args, marker) in probes.items():
            start = time.perf_counter()
            result = await client.call_tool(tool, args)
            elapsed = (time.perf_counter() - start) * 1000
            assert not result.isError and marker in str(result.structuredContent)
            samples[name].append(round(elapsed, 3))
    folder.mkdir(exist_ok=True, parents=True)
    (folder / "devtools.json").write_text(json.dumps(samples, indent=2) + "\n")
    chart = runpy.run_path(str(Path(__file__).with_name("benchmark-report.py")))[
        "svg_chart"
    ]
    panels = [
        (label, {k: measure(v) for k, v in samples.items()})
        for label, measure in [
            ("Median", statistics.median),
            ("95th percentile", lambda v: sorted(v)[18]),
        ]
    ]
    svg = chart(
        "Bitter DevTools · MCP round trips",
        "20 calls per operation · warm local page · x86-64 Linux · independent scales",
        panels,
        list(samples),
        {k: k for k in samples},
        "ms",
        {k: ("#2463b8", "#82b9ff") for k in samples},
    )
    (folder / "devtools.svg").write_text(svg)


async def compile_app(root, inline, updated=False):
    text = """type Identifier = number;
function launch(n: number) {
  const x: Identifier = n + 1;
  document.title = String(x);
}
document.querySelector("button")!.onclick = () => launch(41);
"""
    if updated:
        text = (
            text.replace("type Identifier = number;", "var generation = 2;")
            .replace(": Identifier", ": number")
            .replace("n + 1", "n + 2")
        )
    (root / "app.ts").write_text(text)
    await asyncio.to_thread(
        subprocess.run,
        [
            "tsc",
            "--target",
            "es2022",
            "--inlineSourceMap" if inline else "--sourceMap",
            "--inlineSources",
            "app.ts",
        ],
        cwd=root,
        check=True,
    )
    (root / "app.ts").unlink()


async def check(root, inline):
    (root / "index.html").write_text(
        '<title>Ready</title><button id="go">Go</button><script src="app.js"></script>'
    )
    await compile_app(root, inline)
    args = [str(Path(sys.argv[1]).resolve()), str(root)]
    if inline:
        server = """import http.server,os,sys
os.chdir(sys.argv[1])
class Site(http.server.SimpleHTTPRequestHandler):
    def do_POST(self):
        if self.path!='/api':
            self.send_error(404)
            return
        self.send_response(201)
        self.end_headers()
        self.wfile.write(b'from backend')
http.server.ThreadingHTTPServer(('127.0.0.1',8156), Site).serve_forever()
"""
        args.extend(["--server", "8156", sys.executable, "-c", server, str(root)])
    params = StdioServerParameters(
        command=str(Path(__file__).resolve().with_name("mcp-js-debug.sh")),
        args=args,
    )
    async with stdio_client(params) as streams, ClientSession(*streams) as client:
        await client.initialize()

        async def call(tool, **args):
            reply = await client.call_tool(tool, args)
            assert not reply.isError, reply.content
            print(tool, str(reply.structuredContent)[:350], flush=True)
            return reply.structuredContent

        source = "app.js::app.ts"
        assert source in (await call("js_sources"))["sources"]
        assert (
            "n: number" in (await call("js_source", source=source))["lines"][1]["text"]
        )
        first = (await call("js_tabs"))["tabs"][0]["id"]
        assert (
            await client.call_tool("js_breakpoint", {"source": source, "line": 1})
        ).isError
        point = await call("js_breakpoint", source=source, line=4)
        assert point["generated"][:2] == ["app.js", 3]
        assert (await client.call_tool("js_tabs", {"open_path": "../unknown"})).isError
        tabs = (await call("js_tabs", open_path="/"))["tabs"]
        second = next(t["id"] for t in tabs if t["id"] != first)
        await call("js_evaluate", expression="document.title='Second'")
        await call("js_tabs", select=first)
        assert (await call("js_evaluate", expression="document.title"))[
            "value"
        ] == "Ready"
        await call("js_run")
        await call(
            "js_evaluate",
            expression="void setTimeout(()=>document.querySelector('button').click(),0)",
        )
        frame = (await call("js_stack"))["frames"][0]
        assert frame["source"] == source and frame["line"] == 4
        assert frame["generated"]["line"] == 3
        assert (await client.call_tool("js_tabs", {"select": second})).isError
        assert (await call("js_evaluate", expression="x"))["value"] == 42
        await call("js_continue")
        assert (await call("js_evaluate", expression="document.title"))["value"] == "42"
        assert len((await call("js_tabs", close=second))["tabs"]) == 1
        assert (await call("js_inspect", panel="Elements", selector="#go"))[
            "element"
        ] == "BUTTON"
        style = {"panel": "Elements", "selector": "#go", "key": "color"}
        assert (await call("js_inspect", **style, action="set", value="red"))[
            "computed"
        ]["color"] == "rgb(255, 0, 0)"
        assert (await call("js_inspect", **style, action="remove"))["computed"][
            "color"
        ] != "rgb(255, 0, 0)"
        for area in ["session", "local", "cookies"]:
            storage = {"panel": "Storage", "area": area, "key": "message"}
            assert "verified" in str(
                await call("js_inspect", **storage, action="set", value="verified")
            )
            assert "verified" not in str(
                await call("js_inspect", **storage, action="remove")
            )
        assert "app.js" in str(await call("js_inspect", panel="Performance"))
        await call("js_evaluate", expression="console.info('probe')")
        assert "probe" in str(await call("js_log", panel="Console", clear=True))
        assert "probe" not in str(await call("js_log", panel="Console"))
        assert "app.js" in str(await call("js_log", panel="Network"))
        if inline:
            await call(
                "js_evaluate",
                expression="""void fetch('/api',{method:'POST'}).then(r=>r.text()).then(t=>document.title=t)""",
            )
            for _ in range(15):
                if (await call("js_evaluate", expression="document.title"))[
                    "value"
                ] == "from backend":
                    break
                await asyncio.sleep(0.1)
            else:
                raise AssertionError("Missing API response")
            log = await call("js_log", panel="Network")
            assert any(
                r["method"] == "POST"
                and r["status"] == 201
                and r["url"].endswith("/api")
                for r in log["requests"]
            )
        if not inline and len(sys.argv) > 2:
            await benchmark(client, Path(sys.argv[2]))
        # Replace the script in the live document. An emitted declaration
        # replaces the erased type and shifts generated code one line.
        before = (await call("js_sources"))["generation"]
        await compile_app(root, inline, updated=True)
        await call(
            "js_evaluate",
            expression="""void (() => {
          window.persisted = 17;
          const hot = document.createElement("script");
          hot.src = "/app.js?t=2";
          hot.onload = () => setTimeout(() => document.querySelector("#go").click(), 500);
          document.head.appendChild(hot);
        })()""",
        )
        state = await call("js_stack")
        if not state["paused"]:
            state = await call("js_stack")
        frame = state["frames"][0]
        assert frame["source"] == source and frame["line"] == 4
        assert frame["generated"]["line"] == 4
        assert (await call("js_evaluate", expression="x"))["value"] == 43
        assert (await call("js_sources"))["generation"] > before
        assert "n + 2" in (await call("js_source", source=source))["lines"][2]["text"]
        await call("js_breakpoint", source=source, line=4, remove=True)
        await call("js_continue")
        assert (
            await call("js_evaluate", expression="[window.persisted,document.title]")
        )["value"] == [17, "43"]
        print("PASS live replacement without navigation")
        print("PASS", "inline" if inline else "external")


for inline in (False, True):
    with tempfile.TemporaryDirectory() as tmp:
        asyncio.run(check(Path(tmp), inline))
