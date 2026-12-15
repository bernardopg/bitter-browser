"""Exercise the WebKit debugger through an actual MCP stdio client."""

import asyncio
import sys
import tempfile
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

SOURCE = """function double(n) {
  const total = n * 2;
  return total;
}
function run(n) {
  const next = n + 1;
  const answer = double(next);
  document.title = String(answer);
}
run(19);
run(20);
try { throw new Error("fixture"); } catch { document.title += "!"; }
"""


async def main():
    with tempfile.TemporaryDirectory() as tmp:
        script = Path(tmp) / "example.js"
        script.write_text(SOURCE)
        params = StdioServerParameters(
            command=str(Path(__file__).resolve().with_name("mcp-js-debug.sh")),
            args=[str(Path(sys.argv[1]).resolve()), str(script)],
        )
        async with stdio_client(params) as streams, ClientSession(*streams) as client:
            await client.initialize()
            tools = {t.name for t in (await client.list_tools()).tools}
            assert tools == {
                "js_breakpoint",
                "js_run",
                "js_source",
                "js_sources",
                "js_tabs",
                "js_inspect",
                "js_log",
                "js_exceptions",
                "js_stack",
                "js_continue",
                "js_evaluate",
            }, tools

            async def call(tool, **args):
                result = await client.call_tool(tool, args)
                if result.isError:
                    raise RuntimeError(str(result.content))
                data = result.structuredContent
                print(tool, data, flush=True)
                return data

            assert (await client.call_tool("js_breakpoint", {"line": 999})).isError
            assert (await call("js_source", start=7, count=1))["lines"][0][
                "text"
            ].strip() == "const answer = double(next);"
            await call("js_exceptions", mode="all")
            await call("js_breakpoint", line=7, condition="next === 21")
            state = await call("js_run")
            assert state["paused"] and state["reason"] == "Breakpoint"
            assert state["frames"][0]["line"] == 7
            assert (
                await client.call_tool(
                    "js_evaluate", {"frame": 99, "expression": "next"}
                )
            ).isError
            assert (await client.call_tool("js_run", {})).isError
            assert (await call("js_evaluate", expression="next"))["value"] == 21
            await call("js_breakpoint", line=7, remove=True)
            state = await call("js_continue", action="stepInto")
            assert state["frames"][0]["function"] == "double"
            assert (await call("js_evaluate", expression="next", frame=1))[
                "value"
            ] == 21
            state = await call("js_continue", action="stepOver")
            assert state["frames"][0]["line"] == 3
            assert (await call("js_evaluate", expression="total"))["value"] == 42
            state = await call("js_continue", action="stepOut")
            assert state["frames"][0]["function"] == "run"
            state = await call("js_continue")
            if not state["paused"]:
                state = await call("js_stack")
            assert state["reason"] == "exception", state
            await call("js_exceptions", mode="none")
            assert not (await call("js_continue"))["paused"]
            assert not (await call("js_stack"))["paused"]
            assert (await call("js_evaluate", expression="document.title"))[
                "value"
            ] == "42!"
            assert (await client.call_tool("js_continue", {})).isError
            assert (await client.call_tool("js_run", {})).isError
            print("PASS breakpoint, frames, stepping and resume")


if __name__ == "__main__":
    asyncio.run(main())
