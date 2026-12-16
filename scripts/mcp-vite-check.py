"""Debug a Vite dev server through Bitter's real stdio server, across HMR.

Usage: mcp-vite-check.py BITTER_CLI VITE_BIN

Vite serves TypeScript modules as JavaScript under their .ts paths, with
inline source maps, and replaces a module in the running page at a new
URL (`counter.ts?t=...`) when its file changes. The breakpoint must follow
the original line into the new module without a page load."""

import asyncio
import sys
import tempfile
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

PORT = "5181"

COUNTER = """type Step = number;
export function bump(n: number): number {
  const x: Step = n + 1;
  return x;
}
"""

# The type line becomes code: generated lines shift by one, the original
# line of `return x` stays line 4.
UPDATED = """export const generation = 2;
export function bump(n: number): number {
  const x: number = n + 2;
  return x;
}
"""

MAIN = """import { bump } from "./counter";
declare global { interface Window { persisted?: number } }
window.persisted ??= 17;
let current = bump;
console.log("main ready");
document.querySelector("#go")!.addEventListener("click", () => {
  document.title = String(current(41));
});
if (import.meta.hot) {
  import.meta.hot.accept("./counter", (next) => { if (next) current = next.bump; });
}
"""


async def check(root, cli, vite):
    write_app(root)
    params = StdioServerParameters(
        command=str(Path(__file__).resolve().with_name("mcp-js-debug.sh")),
        args=[
            cli,
            str(root),
            "--server",
            PORT,
            vite,
            str(root),
            "--port",
            PORT,
            "--strictPort",
            "--host",
            "127.0.0.1",
            "--clearScreen",
            "false",
        ],
    )
    async with stdio_client(params) as streams, ClientSession(*streams) as client:
        await client.initialize()

        async def call(tool, **args):
            reply = await client.call_tool(tool, args)
            assert not reply.isError, (tool, args, reply.content)
            print(tool, str(reply.structuredContent)[:300], flush=True)
            return reply.structuredContent

        counter = "src/counter.ts::src/counter.ts"
        main = "src/main.ts::src/main.ts"
        listed = await call("js_sources")
        assert counter in listed["sources"] and main in listed["sources"], listed
        assert "n + 1" in (await call("js_source", source=counter))["lines"][2]["text"]
        # The served module is JavaScript: the type annotation is gone.
        served = (await call("js_source", source="src/counter.ts"))["lines"]
        assert not any("Step" in line["text"] for line in served), served
        point = await call("js_breakpoint", source=counter, line=4)
        assert point["generated"][:2] == ["src/counter.ts", 3], point

        log = await call("js_log", panel="Console")
        ready = next(m for m in log["messages"] if "main ready" in m["text"])
        assert ready["original"]["source"] == main, ready
        assert ready["original"]["line"] == 5, ready

        await call("js_evaluate", expression="window.marker = 'kept'")
        click = "void setTimeout(()=>document.querySelector('#go').click(),0)"
        await call("js_evaluate", expression=click)
        frame = (await call("js_stack"))["frames"][0]
        assert frame["source"] == counter and frame["line"] == 4, frame
        assert frame["generated"]["line"] == 3, frame
        assert (await call("js_evaluate", expression="x"))["value"] == 42
        await call("js_continue")
        assert (await call("js_evaluate", expression="document.title"))["value"] == "42"

        before = (await call("js_sources"))["generation"]
        (root / "src/counter.ts").write_text(UPDATED)
        for _ in range(100):
            state = await call("js_sources")
            text = (await call("js_source", source=counter))["lines"][2]["text"]
            if state["generation"] > before and "n + 2" in text:
                break
            await asyncio.sleep(0.1)
        else:
            raise AssertionError("Vite's update never reached the debugger")
        assert (await call("js_evaluate", expression="window.marker"))[
            "value"
        ] == "kept"

        await call("js_evaluate", expression=click)
        state = await call("js_stack")
        if not state["paused"]:
            state = await call("js_stack")
        frame = state["frames"][0]
        assert frame["source"] == counter and frame["line"] == 4, frame
        assert frame["generated"]["line"] == 4, frame
        assert (await call("js_evaluate", expression="x"))["value"] == 43
        await call("js_breakpoint", source=counter, line=4, remove=True)
        await call("js_continue")
        assert (
            await call(
                "js_evaluate",
                expression="[window.persisted, window.marker, document.title]",
            )
        )["value"] == [17, "kept", "43"]
        updates = [
            r["url"]
            for r in (await call("js_log", panel="Network"))["requests"]
            if "/src/counter.ts?" in r["url"]
        ]
        assert updates, "Vite did not load the module at a new URL"
        print("PASS Vite HMR without navigation", updates[-1])


def write_app(root):
    (root / "src").mkdir()
    (root / "index.html").write_text(
        '<!doctype html><title>Ready</title><button id="go">Go</button>'
        '<script type="module" src="/src/main.ts"></script>\n'
    )
    (root / "src/counter.ts").write_text(COUNTER)
    (root / "src/main.ts").write_text(MAIN)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        asyncio.run(
            check(
                Path(tmp),
                str(Path(sys.argv[1]).resolve()),
                str(Path(sys.argv[2]).resolve()),
            )
        )
