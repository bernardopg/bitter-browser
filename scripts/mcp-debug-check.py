"""Check diagnostics against a deliberately broken loopback page, without an LLM."""

import argparse
import os
import re
import runpy
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

bench = runpy.run_path(str(Path(__file__).with_name("agent-benchmark.py")))


RESPONSES = {
    "healthy": (200, "response-✓"),
    "broken": (503, "fixture-offline"),
    "xhr": (200, "xhr-result"),
}


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path[1:] in RESPONSES:
            status, text = RESPONSES[self.path[1:]]
            body = text.encode()
            self.send_response(status)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(
            b"""<!doctype html>
        <title>Debug fixture</title><script>
        const xhr = new Promise(resolve => {
          const request = new XMLHttpRequest();
          request.open("GET", "/xhr");
          request.onload = () => resolve(request.responseText);
          request.send();
        });
        Promise.all([fetch("/healthy").then(r => r.text()),
                     fetch("/broken").then(r => r.text()), xhr]).then(values => {
          document.title = values.join("/");
          console.error('fixture-console');
          throw new Error('fixture-exception');
        });
        </script>"""
        )


def check(base, directory, launcher):
    command = [
        str(launcher.resolve()),
        "agent",
        "mcp",
        "--headless",
        "--temporary",
        "--own",
    ]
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
            script="document.title === 'response-✓/fixture-offline/xhr-result'",
            timeout_ms=5000,
        )
        call("wait", network_idle=True, timeout_ms=5000)
        console = call("console")
        network = call("network")
        checks = {
            "console.error": "[error] fixture-console" in console,
            "uncaught rejection": "fixture-exception" in console,
        }
        for path, (status, expected) in RESPONSES.items():
            match = re.search(
                rf"^#(\d+) GET {re.escape(base + path)}\s+{status}\b",
                network,
                re.MULTILINE,
            )
            checks[f"GET /{path} {status}"] = bool(match)
            body = call("body", id=int(match[1])) if match else ""
            checks[f"body /{path}"] = f"\n{expected}\n" in body
        for name, ok in checks.items():
            print("PASS" if ok else "FAIL", name)
        if not all(checks.values()):
            raise SystemExit(1)
    finally:
        server.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("launcher", type=Path)
    args = parser.parse_args()
    with (
        ThreadingHTTPServer(("127.0.0.1", 0), Page) as http,
        tempfile.TemporaryDirectory() as tmp,
    ):
        threading.Thread(target=http.serve_forever, daemon=True).start()
        try:
            check(f"http://127.0.0.1:{http.server_port}/", tmp, args.launcher)
        finally:
            http.shutdown()
