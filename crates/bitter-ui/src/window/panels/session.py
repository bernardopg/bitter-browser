"""Run only after unshare creates a private network namespace. No host listener."""
import http.server
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
from urllib.parse import quote

if socket.if_nameindex() != [(1, "lo")] or os.getuid() == 0:
    sys.exit("A private network namespace is required")

binary, entry, language = sys.argv[1:]
entry = Path(entry).resolve(strict=True)
root = entry.parent


class Project(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, path):
        path = Path(super().translate_path(path)).resolve()
        if not path.is_relative_to(root) or not path.is_file():
            return str(root / ".bitter-missing")
        return str(path)

    def log_message(self, *args):
        pass


os.chdir(root)
with tempfile.TemporaryDirectory(prefix="bitter-debug-") as temp, \
        http.server.ThreadingHTTPServer(("127.0.0.1", 0), Project) as server:
    url = f"http://127.0.0.1:{server.server_port}/{quote(entry.name)}"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        address = f"127.0.0.1:{sock.getsockname()[1]}"
    env = dict(os.environ)
    for key in ("WEBKIT_INSPECTOR_SERVER", "BITTER_AGENT_DIR"):
        env.pop(key, None)
    for key in ("XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"):
        env[key] = str(Path(temp) / key)
    config = Path(env["XDG_CONFIG_HOME"]) / "bitter-browser"
    config.mkdir(parents=True)
    (config / "language").write_text(language)
    env.update(BITTER_BROWSER_KEY_STORAGE="file", BITTER_OFFLINE_FILTER_LISTS="1",
               BITTER_DEBUG_PROJECT=url, WEBKIT_INSPECTOR_HTTP_SERVER=address)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    sys.exit(subprocess.call([binary, url], env=env))
