"""Exercise Codex's MCP client on loopback without submitting a model turn."""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


def relay(command):
    """Diagnostic only. Make discovery unavailable so Codex tries initialize."""
    with subprocess.Popen(command, stdin=subprocess.PIPE, text=True) as child:
        for line in sys.stdin:
            message = json.loads(line)
            if message.get("method") == "server/discover":
                print(
                    json.dumps(
                        {
                            "jsonrpc": "2.0",
                            "id": message["id"],
                            "error": {"code": -32601, "message": "Method not found"},
                        }
                    ),
                    flush=True,
                )
            else:
                print(line, end="", file=child.stdin, flush=True)
        child.stdin.close()


def probe(process, url):
    def rpc(index, method, **params):
        request = {"id": index, "method": method, "params": params}
        print(json.dumps(request), file=process.stdin, flush=True)
        for line in process.stdout:
            response = json.loads(line)
            if response.get("id") == index:
                if "error" in response:
                    raise RuntimeError(response["error"]["message"])
                return response["result"]
        raise RuntimeError(f"Codex closed during {method}")

    rpc(
        1,
        "initialize",
        clientInfo={"name": "bitter-check", "version": "1"},
        capabilities={"experimentalApi": True},
    )
    print('{"method":"initialized"}', file=process.stdin, flush=True)
    thread = rpc(2, "thread/start", ephemeral=True)["thread"]["id"]
    servers = rpc(3, "mcpServerStatus/list")["data"]
    server = next(item for item in servers if item["name"] == "bitter-browser")
    print(len(server["tools"]), "tools")

    def call(index, tool, args):
        result = rpc(
            index,
            "mcpServer/tool/call",
            threadId=thread,
            server="bitter-browser",
            tool=tool,
            arguments=args,
        )
        if result.get("isError"):
            raise RuntimeError(f"{tool} failed")
        return result["content"][0]["text"]

    for index, (tool, args, expected) in enumerate(
        [
            ("browser_goto", {"url": url}, "Local fixture"),
            ("browser_eval", {"script": "6*7"}, "\n42\n"),
        ],
        4,
    ):
        if expected not in call(index, tool, args):
            raise RuntimeError(f"{tool} returned unexpected content")
        print("PASS", tool)
    call(6, "browser_wait", {"network_idle": True, "timeout_ms": 10000})
    network = call(7, "browser_network", {})
    match = re.search(
        rf"^#(\d+) GET {re.escape(url)}payload\s+200\b", network, re.MULTILINE
    )
    if not match or "\nhello-codex\n" not in call(
        8, "browser_body", {"id": int(match[1])}
    ):
        raise RuntimeError("Codex did not receive the expected fetch body")
    print("PASS browser_network and browser_body")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    parser.add_argument(
        "--legacy", action="store_true", help="simulate a server without discovery"
    )
    args = parser.parse_args()
    command = [
        str(args.launcher.resolve()),
        "agent",
        "mcp",
        "--headless",
        "--temporary",
        "--own",
    ]
    if args.legacy:
        command = [sys.executable, str(Path(__file__).resolve()), "--relay", *command]
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        home = root / "codex"
        home.mkdir()
        env = os.environ | {
            "HOME": directory,
            "CODEX_HOME": str(home),
            "GH_CONFIG_DIR": directory,
            "BITTER_AGENT_DIR": directory,
        }
        subprocess.run(
            ["codex", "mcp", "add", "bitter-browser", "--", *command],
            cwd=root,
            env=env,
            check=True,
        )
        site = root / "site"
        site.mkdir()
        (site / "index.html").write_text(
            "<title>Local fixture</title><script>fetch('/payload').then(r => r.text())</script>"
        )
        (site / "payload").write_text("hello-codex")
        with ThreadingHTTPServer(
            ("127.0.0.1", 0), lambda *a: SimpleHTTPRequestHandler(*a, directory=site)
        ) as http:
            threading.Thread(target=http.serve_forever, daemon=True).start()
            try:
                with subprocess.Popen(
                    ["codex", "app-server"],
                    cwd=root,
                    env=env,
                    stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE,
                    text=True,
                ) as proc:
                    probe(proc, f"http://127.0.0.1:{http.server_port}/")
            finally:
                http.shutdown()


if __name__ == "__main__":
    if sys.argv[1:2] == ["--relay"]:
        relay(sys.argv[2:])
    else:
        main()
