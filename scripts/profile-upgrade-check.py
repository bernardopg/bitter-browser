#!/usr/bin/env python3
"""Checks that a profile survives an upgrade of the installed browser
(OPS-01.1, docs/distribution.md).

    profile-upgrade-check.py seed   --home DIR (BINARY | --flatpak [APP_ID])
    ... upgrade the package ...
    profile-upgrade-check.py verify --home DIR (BINARY | --flatpak [APP_ID])

`seed` uses the installed version as a person does: it opens two pages,
bookmarks one, gets a cookie and quits. `verify` starts the version that is
installed now on the same home directory and checks that the tabs come
back, that the selected one loads with its cookie, and that history and
bookmarks are there. It fails when both runs had the same version, because
then nothing was upgraded.

DIR is the home directory of these runs and nothing else; it must not hold
a real profile. Run it in scripts/headless-session.sh. Pages are on
loopback only.
"""

import argparse
import json
import os
import pwd
import re
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import ClassVar

APP_ID = "br.com.bebitterbebetter.browser.Bitter"
STATE = "profile-upgrade-check.json"
COOKIE = "kept=over-the-upgrade"
# The page that is bookmarked, and the one left open and selected.
BOOKMARKED, SELECTED = "/bookmarked-page", "/selected-page"


class Page(BaseHTTPRequestHandler):
    # (path, Cookie header) of every request.
    seen: ClassVar[list] = []

    def do_GET(self):
        self.seen.append((self.path, self.headers.get("Cookie", "")))
        known = self.path in (BOOKMARKED, SELECTED)
        body = f"<!doctype html><title>Page {self.path[1:]}</title><p>Kept" if known else ""
        self.send_response(200 if known else 404)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        if known:
            self.send_header("Set-Cookie", f"{COOKIE}; Max-Age=864000; Path=/")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body.encode())

    def log_message(self, *_args):
        pass


def environment(home, flatpak):
    env = os.environ | {
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(home / ".config"),
        "XDG_DATA_HOME": str(home / ".local/share"),
        "XDG_CACHE_HOME": str(home / ".cache"),
        "GSK_RENDERER": "cairo",
        "GTK_A11Y": "none",
        "GSETTINGS_BACKEND": "keyfile",
        "BITTER_OFFLINE_FILTER_LISTS": "1",
        "BITTER_BROWSER_KEY_STORAGE": "file",
    }
    env.setdefault("GDK_BACKEND", "x11")
    if flatpak:
        # The installation stays where it is; only the data moves. A locale
        # the runtime does not have breaks flatpak-spawn (docs/sandbox.md).
        account = pwd.getpwuid(os.getuid()).pw_dir
        env["FLATPAK_USER_DIR"] = os.environ.get("FLATPAK_USER_DIR") \
            or os.path.join(account, ".local/share/flatpak")
        env["LC_ALL"] = "C.UTF-8"
    return env


class Browser:
    def __init__(self, command, home, flatpak):
        self.command, self.flatpak = command, flatpak
        self.env = environment(home, flatpak)
        self.log = home / "browser.log"
        self.process = None

    def run(self, *args, check=False):
        return subprocess.run([*self.command, *args], env=self.env, capture_output=True, text=True,
                              timeout=30, check=check)

    def version(self):
        return self.run("--version", check=True).stdout.strip()

    def start(self, *args):
        with self.log.open("wb") as log:
            self.process = subprocess.Popen([*self.command, *args], env=self.env, stdout=log, stderr=log)

    def inspect(self, what):
        """One part of the profile, or None while it cannot be read."""
        done = self.run("--inspect-profile", what)
        return json.loads(done.stdout) if done.returncode == 0 and done.stdout.strip() else None

    def action(self, name):
        """Runs a window action, as its keyboard shortcut does."""
        subprocess.run(["gdbus", "call", "--session", "--dest", APP_ID, "--object-path",
                        "/" + APP_ID.replace(".", "/") + "/window/1", "--method",
                        "org.gtk.Actions.Activate", name, "[]", "{}"],
                       env=self.env, check=True, capture_output=True, text=True, timeout=10)

    def wait(self, check, message, timeout=40):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.process.poll() is not None:
                raise AssertionError(f"The browser exited with status {self.process.returncode}")
            if check():
                return
            time.sleep(0.2)
        raise AssertionError(message)

    def quit(self):
        subprocess.run(["gapplication", "action", APP_ID, "quit"], env=self.env, check=True, timeout=10)
        status = self.process.wait(timeout=20)
        assert status == 0, f"The browser exited with status {status}"

    def end(self):
        if self.process and self.process.poll() is None:
            if self.flatpak:
                subprocess.run(["flatpak", "kill", self.flatpak], env=self.env, capture_output=True,
                               timeout=10, check=False)
            self.process.kill()
            self.process.wait(timeout=5)


def holds(document, text):
    """Whether a part of the profile holds a value with this text."""
    return document is not None and json.dumps(text)[1:-1] in json.dumps(document)


def seed(browser, base):
    selected, bookmarked = base + SELECTED, base + BOOKMARKED
    browser.start(bookmarked)
    browser.wait(lambda: holds(browser.inspect("history"), bookmarked), "The first page is not in the history")
    browser.action("bookmark_page")
    browser.wait(lambda: holds(browser.inspect("bookmarks"), bookmarked), "The page was not bookmarked")
    # A link from another application opens in a new tab and selects it.
    browser.run(selected, check=True)
    browser.wait(lambda: holds(browser.inspect("history"), selected), "The second page is not in the history")
    browser.wait(lambda: all(holds(browser.inspect("session"), uri) for uri in (bookmarked, selected)),
                 "The session was not saved with both tabs")
    browser.quit()


def verify(browser, base):
    selected, bookmarked = base + SELECTED, base + BOOKMARKED
    Page.seen.clear()
    browser.start()
    browser.wait(lambda: any(path == SELECTED for path, _ in Page.seen),
                 "The selected tab of the last session did not load")
    cookies = next(cookies for path, cookies in Page.seen if path == SELECTED)
    assert COOKIE in cookies, f"The page was asked for without its cookie: {cookies!r}"
    for what, uris in (("history", (bookmarked, selected)), ("bookmarks", (bookmarked,)),
                       ("session", (bookmarked, selected))):
        document = browser.inspect(what)
        for uri in uris:
            assert holds(document, uri), f"{uri} is not in the {what} any more: {json.dumps(document)[:600]}"
    # A profile the new version cannot read would be put aside, and the
    # browser would start with an empty one beside it.
    browser.quit()
    for what, uri in (("history", selected), ("bookmarks", bookmarked), ("session", selected)):
        assert holds(browser.inspect(what), uri), f"{uri} left the {what} when the browser ended"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("step", choices=("seed", "verify"))
    parser.add_argument("binary", nargs="?")
    parser.add_argument("--home", type=Path, required=True)
    parser.add_argument("--flatpak", nargs="?", const=APP_ID)
    options = parser.parse_args()
    if bool(options.binary) == bool(options.flatpak):
        parser.error("name the browser's executable or --flatpak, not both")
    home = options.home.resolve()
    if home == Path(pwd.getpwuid(os.getuid()).pw_dir).resolve():
        parser.error("--home must be a directory for this check, not the account's home directory")
    state_file = home / STATE
    if options.step == "seed":
        home.mkdir(mode=0o700, parents=True, exist_ok=True)
        if any(home.iterdir()):
            parser.error(f"{home} is not empty")
        state = {"port": 0}
    elif state_file.exists():
        state = json.loads(state_file.read_text())
    else:
        parser.error(f"{home} holds no profile of a finished `seed`")
    # The saved addresses name the port, so both runs use the same one.
    server = ThreadingHTTPServer(("127.0.0.1", state["port"]), Page)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}"
    command = ["flatpak", "run", options.flatpak] if options.flatpak else [options.binary]
    browser = Browser(command, home, options.flatpak)
    try:
        version = browser.version()
        assert re.fullmatch(r"Bitter Browser \d+\.\d+\.\d+", version), version
        if options.step == "seed":
            seed(browser, base)
            state_file.write_text(json.dumps({"port": server.server_port, "version": version}))
            print(f"{version} left a profile with history, a bookmark, a cookie and two tabs")
        else:
            assert version != state["version"], f"Both runs had {version}: nothing was upgraded"
            verify(browser, base)
            print(f"{version} opened the profile of {state['version']} with its data")
        assert "panicked" not in browser.log.read_text(errors="replace")
    except (AssertionError, subprocess.SubprocessError) as problem:
        print(f"{options.step} failed: {problem}", file=sys.stderr)
        if getattr(problem, "stderr", None):
            print(problem.stderr, file=sys.stderr)
        if browser.log.exists():
            print(browser.log.read_text(errors="replace")[-4000:], file=sys.stderr)
        return 1
    finally:
        browser.end()
        server.shutdown()
    return 0


if __name__ == "__main__":
    sys.exit(main())
