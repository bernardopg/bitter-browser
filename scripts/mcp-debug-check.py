"""Check diagnostics against a deliberately broken loopback page, without an LLM."""

import os
import re
import runpy
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

bench = runpy.run_path(str(Path(__file__).with_name("agent-benchmark.py")))


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        api = self.path in ("/broken", "/healthy")
        self.send_response(503 if self.path == "/broken" else 200)
        self.send_header("Content-Type", "text/plain" if api else "text/html")
        if api:
            self.send_header("Content-Length", "15")
        self.end_headers()
        self.wfile.write(
            b"fixture-offline"
            if api
            else b"""<!doctype html>
        <title>Debug fixture</title><script>
        Promise.all(["/broken", "/healthy"].map(url => fetch(url).then(r => r.text()))).then(values => {
          document.title = values.join("/");
          console.error('fixture-console');
          throw new Error('fixture-exception');
        });
        </script>"""
        )


def check(base, directory):
    command = [sys.argv[1], "agent", "mcp", "--headless", "--temporary", "--own"]
    server = bench["Server"](
        command, os.environ | {"BITTER_AGENT_DIR": directory}, directory
    )
    try:
        server.request(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "debug-check", "version": "1"},
            },
        )
        server.notify("notifications/initialized")

        def call(tool, **args):
            return bench["text_of"](server.call("browser_" + tool, args))

        call("goto", url=base)
        call(
            "wait",
            script="document.title === 'fixture-offline/fixture-offline'",
            timeout_ms=5000,
        )
        call("wait", network_idle=True, timeout_ms=5000)
        console = call("console")
        network = call("network")
        checks = {
            "console.error": "[error] fixture-console" in console,
            "uncaught rejection": "fixture-exception" in console,
        }
        for path, status in [("healthy", 200), ("broken", 503)]:
            match = re.search(
                rf"^#(\d+) GET {re.escape(base + path)}\s+{status}\b",
                network,
                re.MULTILINE,
            )
            checks[f"GET /{path} {status}"] = bool(match)
            body = call("body", id=int(match[1])) if match else ""
            checks[f"body /{path}"] = "\nfixture-offline\n" in body
        for name, ok in checks.items():
            print("PASS" if ok else "FAIL", name)
        if not all(checks.values()):
            sys.exit(1)
    finally:
        server.close()


if __name__ == "__main__":
    with (
        ThreadingHTTPServer(("127.0.0.1", 0), Page) as http,
        tempfile.TemporaryDirectory() as tmp,
    ):
        threading.Thread(target=http.serve_forever, daemon=True).start()
        try:
            check(f"http://127.0.0.1:{http.server_port}/", tmp)
        finally:
            http.shutdown()
