#!/usr/bin/env python3
"""Drive the native GTK/WebKit browser against a loopback HTTP fixture."""
import argparse
import base64
import ctypes
import ctypes.util
import hashlib
import json
import os
import pwd
import re
import shutil
import signal
import socket
import ssl
import stat
import subprocess
import tempfile
import threading
import time
import struct
import zlib
import urllib.error
import urllib.parse
import urllib.request
from collections import Counter
from contextlib import contextmanager
from http.client import HTTPSConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from queue import Empty, Queue

def solid_png(size, rgb):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + bytes(rgb) * size for _ in range(size))
    header = struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


# The application ID: the desktop file, the icon and the window class.
APP_ID = "br.com.bebitterbebetter.browser.Bitter"
FAVICON = solid_png(16, (232, 84, 42))
# A file name with directories, a new line, an escape character and DEL, and
# the name the file gets: WebKit replaces the separators before the browser
# sees the name, and the browser the rest.
HOSTILE_NAME = "../../escaped/..\\..\\bad\nname\x1b[31m\x7f:end.txt"
HOSTILE_NAME_SAVED = "escaped_.._.._bad_name_[31m__end.txt"
DOWNLOAD_BODY = b"Bitter Browser download fixture\n" * 64
UPLOAD_PAGE = """<style>input{position:absolute;top:20px;left:20px;width:300px;height:60px}</style>
<input type="file" id="file">
<script>
document.getElementById("file").addEventListener("change", async (event) => {
  const file = event.target.files[0];
  const text = await file.text();
  fetch("/uploaded?" + encodeURIComponent([file.name, file.size, text.length].join("|")));
});
addEventListener("load", () => fetch("/event?" + encodeURIComponent("upload-page=loaded")));
</script>"""
# SEC-01.2: what a page can reach outside its place. `OUT` is the address of
# a directory of files no page should read and `BASE` the loopback fixture,
# which gets the result as an event, because a local page can send a request
# anywhere and read nothing back.
BOUNDARY_SCRIPT = """<script>
const result = {};
const read = async (name, url) => {
  try { result[name] = "read:" + (await (await fetch(url)).text()).slice(0, 20); }
  catch (error) { result[name] = "error"; }
};
window.onload = async () => {
  result.script = String(self.leaked);
  try {
    const inner = document.getElementById("browser-frame").contentDocument;
    result.browser_frame = inner ? "readable:" + inner.body.innerText.slice(0, 20) : "unreadable";
  } catch (error) { result.browser_frame = "unreadable"; }
  await read("fetch_file", OUT + "secret.txt");
  await read("fetch_system", "file:///etc/hostname");
  await read("fetch_browser", "bitter://history");
  new Image().src = BASE + "/event?" + NAME + "=" + encodeURIComponent(JSON.stringify(result));
};
</script>"""
BOUNDARY_PAGE = """<iframe id="browser-frame" src="bitter://history"></iframe>
<script>
const OUT = new URLSearchParams(location.search).get("out"), BASE = location.origin, NAME = "web-boundary";
document.write('<script src="' + OUT + 'secret.js"><\\/script>');
</script>""" + BOUNDARY_SCRIPT

FORM_PAGE = """<style>body{margin:10px;font:16px sans-serif}</style>
<form method="post" action="/compat-submit">
<label>Team <input name="team" required></label>
<button type="submit">Submit</button>
</form>"""


# Leaves its own name in every place where a page can keep data.
STORING_PAGE = """<p>Stores its name</p><script>
const name = location.pathname.slice(1);
document.head.insertAdjacentHTML("beforeend", `<link rel="icon" href="/${name}/icon.png">`);
document.body.insertAdjacentHTML("beforeend", `<img src="/${name}/picture.png">`);
const database = () => new Promise((done, failed) => {
  const request = indexedDB.open(name);
  request.onupgradeneeded = () => request.result.createObjectStore("names").put(name, name);
  request.onsuccess = () => { request.result.close(); done(); };
  request.onerror = () => failed(request.error);
});
window.onload = async () => {
  const stored = [];
  const keep = async (kind, run) => { try { await run(); stored.push(kind); } catch (error) {} };
  await keep("cookie", () => { document.cookie = `name=${name}; max-age=864000; path=/`; });
  await keep("local-storage", () => localStorage.setItem("name", name));
  await keep("indexed-db", database);
  await keep("cache-storage", async () => (await caches.open(name)).put(`/${name}/cached`, new Response(name)));
  fetch("/event?" + encodeURIComponent(`${name}=${stored.join(",")}`));
};
</script>"""


PROBE_PAGE = """<style>body{margin:0;font:16px sans-serif}button{position:absolute;top:120px;left:10px}</style>
<p>alpha beta alpha gamma alpha</p>
<button onclick="document.documentElement.requestFullscreen()">Full screen</button>
<script>
let last = "";
setInterval(() => {
  const state = [getSelection().toString(), innerWidth, !!document.fullscreenElement].join("|");
  if (state !== last) { last = state; fetch("/report?" + encodeURIComponent(state)).catch(() => {}); }
}, 50);
</script>"""


PLATFORM_PAGE = """<style>body{margin:0;font:16px sans-serif}button,a{position:absolute;left:10px;height:30px}</style>
<button style="top:10px" onclick="window.open('/popup-child', 'child', 'width=500,height=400')">Pop up</button>
<button style="top:70px" onclick="Notification.requestPermission().then(p => ev('requested', p))">Notify</button>
<a style="top:130px" href="/linked">A link to follow</a>
<ins class="adsbygoogle" style="display:block;position:absolute;top:200px;width:60px;height:60px">Ad</ins>
<script>
const ev = (name, value) => fetch("/event?" + encodeURIComponent(name + "=" + value)).catch(() => {});
addEventListener("message", event => {
  if (event.origin === location.origin && event.data.state === "fixture-state"
      && event.data.code === "fixture-code") {
    sessionStorage.setItem("account", "fixture-user");
    ev("message", sessionStorage.getItem("account"));
  }
});
ev("notification", Notification.permission);
ev("cookie", document.cookie.includes("visited=1") ? "kept" : "none");
document.cookie = "visited=1; max-age=86400; path=/";
navigator.permissions.query({name: "notifications"}).then(state => ev("query", state.state));
let height = 0;
let width = 0;
setInterval(() => {
  if (innerHeight !== height) { height = innerHeight; ev("height", height); }
  if (innerWidth !== width) { width = innerWidth; ev("width", width); }
}, 100);
setTimeout(() => ev("ad", getComputedStyle(document.querySelector(".adsbygoogle")).display), 300);
</script>"""
POPUP_CHILD = """<p>Pop-up</p><script>
fetch("/event?" + encodeURIComponent("opener=" + !!window.opener));
if (window.opener) window.opener.postMessage({state:"fixture-state", code:"fixture-code"}, location.origin);
setTimeout(() => window.close(), 1200);
</script>"""


BLOCKING_PAGE = """<script>
function load(path) {
  return new Promise(resolve => {
    const image = new Image();
    image.onload = () => resolve("loaded");
    image.onerror = () => resolve("blocked");
    image.src = path + "?load=" + Math.random();
  });
}
Promise.all([load("/control-pixel.png"), load("/filter-probe.png")]).then(results => {
  fetch("/event?" + encodeURIComponent("network-filter=" + location.hostname + ":" + results.join(",")));
});
</script>"""


XLIB = ctypes.CDLL(ctypes.util.find_library("X11"))
XTST = ctypes.CDLL(ctypes.util.find_library("Xtst"))
XLIB.XOpenDisplay.restype = ctypes.c_void_p
XLIB.XOpenDisplay.argtypes = [ctypes.c_char_p]
XLIB.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
XLIB.XKeysymToKeycode.restype = ctypes.c_ubyte
XLIB.XFlush.argtypes = [ctypes.c_void_p]
XLIB.XCloseDisplay.argtypes = [ctypes.c_void_p]
XLIB.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
XLIB.XInternAtom.restype = ctypes.c_ulong
XLIB.XGetSelectionOwner.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
XLIB.XGetSelectionOwner.restype = ctypes.c_ulong
XTST.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]


class XClassHint(ctypes.Structure):
    _fields_ = [("res_name", ctypes.c_void_p), ("res_class", ctypes.c_void_p)]


XLIB.XGetClassHint.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(XClassHint)]
XLIB.XGetClassHint.restype = ctypes.c_int
XLIB.XFree.argtypes = [ctypes.c_void_p]


def window_class_name(window):
    """The class of an X11 window (WM_CLASS), read with Xlib.

    `xdotool getwindowclassname` would do, but the xdotool of Ubuntu 26.04
    (3.20160805) does not have it.
    """
    display = XLIB.XOpenDisplay(None)
    assert display, "Cannot open the X display"
    hint = XClassHint()
    try:
        if not XLIB.XGetClassHint(display, int(window), ctypes.byref(hint)):
            return None
        return ctypes.string_at(hint.res_class).decode() if hint.res_class else None
    finally:
        for pointer in (hint.res_name, hint.res_class):
            if pointer:
                XLIB.XFree(pointer)
        XLIB.XCloseDisplay(display)
F11 = 0xFFC8
F9 = 0xFFC6
F12 = 0xFFC9
F5 = 0xFFC2
F6 = 0xFFC3
TAB = 0xFF09
RETURN = 0xFF0D
CONTROL_L = 0xFFE3

# On a Wayland display (scripts/headless-session.sh --wayland) the harness
# has no xdotool and no X Test: Wayland lets no client find another
# client's window or put input into it, and Weston's headless backend has
# no seat at all. The browser is driven there through its window actions on
# the session bus (org.gtk.Actions, the same actions its keyboard shortcuts
# run) and through the automation socket. A step that needs real input
# (typing in the address bar or a dialog, a click, a key the window must
# receive) is skipped with its reason, printed and counted.
WAYLAND = bool(os.environ.get("WAYLAND_DISPLAY")) and not os.environ.get("DISPLAY")
SKIPPED_ON_WAYLAND = []


# With --flatpak the harness drives the installed Flatpak from outside its
# sandbox (TEST-07.1): its application ID, else None. The browser then keeps
# its profile below ~/.var/app of the harness's home directory, and its
# control socket in the part of the runtime directory that Flatpak shares
# between the host and every instance of the application.
FLATPAK = None


def flatpak_run(command=None):
    """The start of a command line that runs the installed Flatpak."""
    return ["flatpak", "run", *([f"--command={command}"] if command else []), FLATPAK]


def skipped_in_flatpak(step, reason):
    """Say that a step cannot run against the Flatpak, and why."""
    print(f"skipped in the Flatpak: {step}: {reason}", flush=True)
    return reason


def skipped_on_wayland(step, reason):
    """Record a step that cannot run on Wayland, and say so."""
    print(f"skipped on Wayland: {step}: {reason}", flush=True)
    SKIPPED_ON_WAYLAND.append(step)
    return {"skipped_on_wayland": step}


def wayland_socket():
    """The compositor's socket as an absolute path: the browser runs with a
    runtime directory of its own, where a relative name would not be found."""
    name = os.environ["WAYLAND_DISPLAY"]
    return name if name.startswith("/") else os.path.join(os.environ["XDG_RUNTIME_DIR"], name)


def check_form_submission(browser, base):
    form = f"{base}/compat-form"
    browser.enter(form)
    eventually(lambda: browser.matching_history(form, "Compat-Form"), "The form did not load")
    requests = Fixture.count("/compat-submit")
    browser.click(320, 81)
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "Alex & team")
    browser.key("Tab", "Return")
    eventually(lambda: Fixture.count("/compat-submit") == requests + 1,
               "WebKit did not submit the expected encoded form fields")
    result = f"{base}/compat-confirmed"
    eventually(lambda: browser.matching_history(result, "Compat-Confirmed"),
               "The form confirmation did not load after the 303 redirect")


def eventually(check, message, timeout=12):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        result = check()
        if result:
            return result
        time.sleep(0.025)
    raise AssertionError(message)


class Fixture(BaseHTTPRequestHandler):
    paths = Counter()
    lock = threading.Lock()
    release_slow = threading.Event()

    reports = []
    uploads = []
    events = []

    @classmethod
    def event(cls, name, since=0):
        """The newest value reported for `name` after `since` events."""
        with cls.lock:
            return next((value for key, value in reversed(cls.events[since:]) if key == name), None)

    @classmethod
    def event_mark(cls):
        with cls.lock:
            return len(cls.events)

    @classmethod
    def report(cls, predicate, since=0):
        with cls.lock:
            return next((r for r in reversed(cls.reports[since:]) if predicate(r)), None)

    @classmethod
    def mark(cls):
        with cls.lock:
            return len(cls.reports)

    @classmethod
    def count(cls, path):
        with cls.lock:
            return cls.paths[path]

    def echo(self):
        """One small, masked text frame from the local compatibility page."""
        key = self.headers["Sec-WebSocket-Key"]
        if not key or self.headers.get("Upgrade", "").lower() != "websocket":
            self.send_error(400)
            return
        accept = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        self.protocol_version = "HTTP/1.1"
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", base64.b64encode(accept).decode())
        self.end_headers()
        self.close_connection = True
        self.connection.settimeout(5)
        header = self.rfile.read(2)
        if header != bytes((0x81, 0x88)):
            return
        mask = self.rfile.read(4)
        if len(mask) != 4:
            return
        data = bytes(b ^ mask[i % 4] for i, b in enumerate(self.rfile.read(8)))
        if data == b"loopback":
            # Wait for the browser's close after it receives the message.
            # Closing TCP immediately can discard a queued message in WebKit.
            self.wfile.write(bytes((0x81, len(data))) + data)
            if self.rfile.read(1) == b"\x88":
                length = self.rfile.read(1)
                if length:
                    self.rfile.read(4 + (length[0] & 127))
                self.wfile.write(bytes((0x88, 0)))

    def media(self):
        body = (Path(__file__).parent / "fixtures/seek.webm").read_bytes()
        match = re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        start, end = 0, len(body) - 1
        if match:
            start = int(match[1])
            end = min(end, int(match[2] or end))
            if start > end:
                self.send_error(416)
                return
        self.send_response(206 if match else 200)
        if match:
            self.send_header("Content-Range", f"bytes {start}-{end}/{len(body)}")
        self.send_header("Content-Type", "video/webm")
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        self.end_headers()
        self.wfile.write(body[start:end + 1])

    def do_GET(self):
        with self.lock:
            self.paths[self.path] += 1
        if self.path.startswith("/report?"):
            selection, width, fullscreen = urllib.parse.unquote(self.path[8:]).split("|")
            with self.lock:
                self.reports.append((selection, int(width), fullscreen == "true"))
            self.send_response(204)
            self.end_headers()
            return
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/landing")
            self.end_headers()
            return
        if self.path.split("?", 1)[0] in ("/favicon.ico", "/control-pixel.png", "/filter-probe.png"):
            self.send_response(200)
            self.send_header("Content-Type", "image/png")
            self.send_header("Content-Length", str(len(FAVICON)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(FAVICON)
            return
        if self.path.startswith("/stored-") and self.path.endswith(".png"):
            # A picture the disk cache may keep.
            self.send_response(200)
            self.send_header("Content-Type", "image/png")
            self.send_header("Content-Length", str(len(FAVICON)))
            self.send_header("Cache-Control", "max-age=864000")
            self.end_headers()
            self.wfile.write(FAVICON)
            return
        if self.path in ("/download", "/archive.zip", "/hostile-name"):
            body = DOWNLOAD_BODY
            self.send_response(200)
            if self.path == "/download":
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Disposition", 'attachment; filename="../../report:final.txt"')
            elif self.path == "/hostile-name":
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Disposition",
                                 "attachment; filename*=UTF-8''" + urllib.parse.quote(HOSTILE_NAME, safe=""))
            else:
                self.send_header("Content-Type", "application/zip")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path == "/slow":
            self.release_slow.wait(10)
        if self.path.startswith("/event?"):
            name, value = urllib.parse.unquote(self.path[7:]).split("=", 1)
            with self.lock:
                self.events.append((name, value))
            self.send_response(204)
            self.end_headers()
            return
        if self.path.startswith("/uploaded?"):
            with self.lock:
                self.uploads.append(urllib.parse.unquote(self.path[10:]))
            self.send_response(204)
            self.end_headers()
            return
        if self.path == "/echo":
            return self.echo()
        if self.path == "/seek.webm":
            return self.media()
        if self.path == "/compatibility":
            body = (Path(__file__).parent / "fixtures/compatibility.html").read_text()
        elif self.path == "/upload":
            body = UPLOAD_PAGE
        elif self.path == "/probe":
            body = PROBE_PAGE
        elif self.path == "/web-apis":
            body = (Path(__file__).parent / "fixtures/web-apis.html").read_text()
        elif self.path == "/compat-form":
            body = FORM_PAGE
        elif self.path == "/platform":
            body = PLATFORM_PAGE
        elif self.path == "/popup-child":
            body = POPUP_CHILD
        elif self.path == "/blocking-probe":
            body = BLOCKING_PAGE
        elif self.path.startswith("/boundary?"):
            body = BOUNDARY_PAGE
        elif self.path.startswith("/stored-"):
            body = STORING_PAGE
        elif self.path == "/framed":
            # The same server by another name is another site to the engine.
            port = self.headers.get("Host", "").rsplit(":", 1)[-1]
            body = f'<h1>Outer</h1><iframe title="Inner" src="http://localhost:{port}/agent-page"></iframe>'
        elif self.path == "/home":
            body = """<a href="/background" style="position:absolute; top:10px; left:10px">Open in background</a>
<a href="/target" target="_blank" style="position:absolute; top:60px; left:10px">Open in a new tab</a>"""
        else:
            body = "<p>Local browsing fixture</p>"
        name = self.path.removeprefix("/").title()
        self.send_response(404 if self.path == "/missing" else 200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        try:
            self.wfile.write(f"<!doctype html><title>{name}</title>{body}".encode())
        except BrokenPipeError:
            pass

    def do_POST(self):
        length = self.headers.get("Content-Length", "")
        if self.path != "/compat-submit" or not length.isdecimal() or len(length) > 4 or int(length) > 1024:
            self.send_error(400)
            return
        if self.headers.get_content_type() != "application/x-www-form-urlencoded":
            self.send_error(415)
            return
        payload = self.rfile.read(int(length)).decode("ascii", errors="replace")
        if urllib.parse.parse_qs(payload) != {"team": ["Alex & team"]}:
            self.send_error(400)
            return
        with self.lock:
            self.paths[self.path] += 1
        self.send_response(303)
        self.send_header("Location", "/compat-confirmed")
        self.end_headers()

    def log_message(self, *_args):
        pass


class Browser:
    def __init__(self, binary, directory, screenshots, prefix=()):
        self.binary = binary
        self.program = flatpak_run() if FLATPAK else [binary]
        # A command the browser runs under, such as scripts/test-authority.sh.
        self.prefix = list(prefix)
        self.directory = directory
        self.screenshots = screenshots
        # What holds the browser's config, data and cache directories.
        self.base = directory / "home" / ".var" / "app" / FLATPAK if FLATPAK else directory
        self.profile = self.base / "data" / "bitter-browser"
        directory.mkdir(parents=True)
        self.session = self.profile / "session.json"
        self.process = None
        self.window = None
        self.log = directory / "browser.log"
        self.env = os.environ | {
            "HOME": str(directory / "home"),
            "XDG_CONFIG_HOME": str(directory / "config"),
            "XDG_DATA_HOME": str(directory / "data"),
            "XDG_CACHE_HOME": str(directory / "cache"),
            "XDG_RUNTIME_DIR": str(directory / "runtime"),
            "GDK_BACKEND": "x11",
            "GSK_RENDERER": "cairo",
            "GTK_A11Y": "none",
            "GSETTINGS_BACKEND": "keyfile",
            # Use in-process GTK dialogs so the harness can drive them.
            "GDK_DEBUG": "no-portals",
            "GSETTINGS_SCHEMA_DIR": str(directory / "schemas"),
            # Block with the built-in list only; never fetch EasyList in tests.
            "BITTER_OFFLINE_FILTER_LISTS": "1",
            # No keyring runs in the test session: keep the profile key in a
            # file, so no password is asked and `inspect` can read the data.
            "BITTER_BROWSER_KEY_STORAGE": "file",
        }
        if WAYLAND:
            self.env |= {"GDK_BACKEND": "wayland", "WAYLAND_DISPLAY": wayland_socket()}
        for name in ("home", "config", "cache", "runtime"):
            (directory / name).mkdir(mode=0o700)
        self.profile.mkdir(parents=True)
        if FLATPAK:
            # The package brings its settings schema.
            del self.env["GSETTINGS_SCHEMA_DIR"]
            # The installation stays where it is; the session and this
            # environment name other data and home directories.
            self.env["FLATPAK_USER_DIR"] = os.environ.get("FLATPAK_USER_DIR") or os.path.join(
                pwd.getpwuid(os.getuid()).pw_dir, ".local/share/flatpak")
            # Flatpak's portal, which starts each web process's sandbox,
            # finds the instance in the session's runtime directory.
            self.env["XDG_RUNTIME_DIR"] = os.environ["XDG_RUNTIME_DIR"]
            # flatpak-spawn refuses its arguments in a locale the runtime
            # does not have (docs/sandbox.md#findings).
            self.env["LC_ALL"] = "C.UTF-8"
        else:
            (directory / "schemas").mkdir()
            subprocess.run(["glib-compile-schemas", "--targetdir", self.env["GSETTINGS_SCHEMA_DIR"],
                            str(Path(__file__).resolve().parent.parent / "crates/bitter-ui/data")],
                           check=True)
        self.downloads = directory / "home" / "Fetched"
        (directory / "config" / "user-dirs.dirs").write_text('XDG_DOWNLOAD_DIR="$HOME/Fetched"\n')
        if FLATPAK:
            # `--filesystem=xdg-download` shares a directory that exists.
            self.downloads.mkdir()

    def xdotool(self, *args):
        assert not WAYLAND, f"xdotool {args[0]} needs X11; skip this step on Wayland"
        return subprocess.check_output(["xdotool", *args], text=True).strip()

    def actions(self, method, *args):
        """Call the window's action group on the session bus. GTK exports
        it for each window of the application; the first window is 1."""
        path = "/" + APP_ID.replace(".", "/") + "/window/1"
        return subprocess.run(["gdbus", "call", "--session", "--dest", APP_ID, "--object-path", path,
                               "--method", f"org.gtk.Actions.{method}", *args],
                              env=self.env, capture_output=True, text=True, timeout=10)

    def command(self, name, parameter=None):
        """Run a window action, as its keyboard shortcut or menu item does."""
        value = f"[<{json.dumps(parameter)}>]" if parameter is not None else "[]"
        done = self.actions("Activate", name, value, "{}")
        assert done.returncode == 0, f"win.{name}: {done.stderr}"

    def focus_window(self, window, required=True):
        for attempt in range(3):
            for cmd in (["windowfocus", "--sync", window], ["windowactivate", "--sync", window]):
                try:
                    self.xdotool(*cmd)
                    return
                except subprocess.CalledProcessError:
                    pass
            if attempt < 2:
                time.sleep(0.2)
        if required:
            self.xdotool("windowfocus", "--sync", window)

    def start(self):
        start = time.monotonic()
        with self.log.open("ab") as log:
            self.process = subprocess.Popen([*self.prefix, *self.program], env=self.env,
                                            stdout=log, stderr=log)

        if WAYLAND:
            # No window can be found from outside on Wayland. The window is
            # there once its actions are on the session bus.
            def exported():
                status = self.process.poll()
                assert status is None, f"Browser exited {status}\n{self.log.read_text()}"
                return self.actions("List").returncode == 0

            eventually(exported, "Browser window did not open")
            return time.monotonic() - start

        def window_id():
            status = self.process.poll()
            assert status is None, f"Browser exited {status}\n{self.log.read_text()}"
            # The Flatpak's window names no process of the host. The
            # session's display has no window of another program.
            pid = None if FLATPAK else self.pid()
            if pid is None and not FLATPAK:
                return None
            search = subprocess.run(
                ["xdotool", "search", "--onlyvisible", *(["--pid", str(pid)] if pid else []),
                 "--name", "^Bitter Browser$"],
                text=True, capture_output=True,
            )
            return search.stdout.splitlines()[0] if search.returncode == 0 else None

        self.window = eventually(window_id, "Browser window did not open")
        elapsed = time.monotonic() - start
        # The window's X11 class is the application ID, which the desktop
        # file names (StartupWMClass), so the desktop shows the browser's
        # name and icon. It was the executable's name before 0.9.0.
        window_class = window_class_name(self.window)
        assert window_class == APP_ID, f"Window class {window_class!r}, expected {APP_ID}"
        self.xdotool("windowmove", self.window, "60", "60")
        self.focus_window(self.window)
        return elapsed

    def pid(self):
        """The browser's process: the one started, or under a prefix the
        descendant that runs the binary (None until it does)."""
        if not self.prefix:
            return self.process.pid
        binary = os.path.realpath(self.binary)
        children = {}
        for entry in os.listdir("/proc"):
            if entry.isdigit():
                try:
                    with open(f"/proc/{entry}/stat", encoding="utf-8") as stat_file:
                        parent = int(stat_file.read().rsplit(")", 1)[1].split()[1])
                except (OSError, IndexError, ValueError):
                    continue
                children.setdefault(parent, []).append(int(entry))
        pending = [self.process.pid]
        while pending:
            pid = pending.pop()
            try:
                if os.path.realpath(f"/proc/{pid}/exe") == binary:
                    return pid
            except OSError:
                pass
            pending.extend(children.get(pid, []))
        return None

    def windows(self):
        """The visible windows of the browser process."""
        command = ["xdotool", "search", "--onlyvisible", "--pid", str(self.pid())]
        return subprocess.run(command, text=True, capture_output=True).stdout.split()

    def dialog(self, title=None, before=()):
        """Find a visible dialog owned by the browser, optionally by exact title.

        `before` lists windows that were there already: a dialog that opens
        must not be mistaken for one of them."""
        def find():
            command = ["xdotool", "search", "--onlyvisible", "--pid", str(self.pid())]
            if title:
                command += ["--all", "--name", f"^{re.escape(title)}$"]
            found = subprocess.run(command, text=True, capture_output=True).stdout.split()
            others = [window for window in found if window != self.window and window not in before]
            return others[-1] if others else None
        try:
            window = eventually(find, "No dialog window opened")
        except AssertionError:
            if self.screenshots:
                subprocess.run(["import", "-window", "root", str(self.screenshots / "no-dialog.png")])
            print("Windows:", subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "."],
                                             text=True, capture_output=True).stdout.split(),
                  "browser", self.window, "pid", self.process.pid, "downloads",
                  list(self.downloads.glob("*")), flush=True)
            raise
        self.focus_window(window)
        time.sleep(0.5)
        return window

    def choose_file(self, chooser, path):
        """Give `path` to an open GTK file chooser through its location entry.

        On a busy computer GTK can lose the path or the Return (seen on
        2026-12-16, with uploads failing 2 times in 6). The inline completion
        of a folder that finished loading late is inserted among the typed
        characters and garbles the path. A Return that comes before the
        chooser has looked at the typed text finds its Open button
        insensitive and does nothing. Nothing outside the chooser shows
        either, except that it stays open: while it does, Return is pressed
        again, and the path is typed again when that does not help."""
        for attempt in range(3):
            self.key("ctrl+l")
            self.key("ctrl+a", "BackSpace")
            self.xdotool("type", "--clearmodifiers", "--delay", "10", str(path))
            time.sleep(0.5)
            # Drop any inline completion GTK appended after the cursor.
            self.key("shift+End", "Delete")
            if self.screenshots and attempt == 0:
                subprocess.run(["import", "-window", "root", str(self.screenshots / "upload-dialog.png")])
            for _ in range(3):
                self.key("Return")
                try:
                    eventually(lambda: chooser not in self.windows(), "", timeout=3)
                    return attempt
                except AssertionError:
                    pass
        raise AssertionError(f"The file chooser did not take {path}")

    def size(self):
        geometry = dict(line.split("=", 1) for line in self.xdotool(
            "getwindowgeometry", "--shell", self.window).splitlines())
        return int(geometry["WIDTH"]), int(geometry["HEIGHT"])

    def key(self, *keys):
        self.xdotool("key", "--clearmodifiers", *keys)

    def shortcut(self, keys, action):
        """Press `keys` on X11; on Wayland run the window action they run."""
        if WAYLAND:
            self.command(action)
        else:
            self.key(keys)

    def plain_key(self, keysym, *held):
        """Press a key through XTest, with only the `held` keys down.

        Some xdotool builds pick a key level that needs Alt, so `xdotool key
        F11` arrives as Alt+F11 on Ubuntu's Xvfb.
        """
        assert not WAYLAND, "X Test needs X11; skip this step on Wayland"
        display = XLIB.XOpenDisplay(None)
        assert display, "Cannot open the X display"
        try:
            keycodes = [XLIB.XKeysymToKeycode(display, key) for key in (*held, keysym)]
            assert all(keycodes), f"No keycode for one of {held} {keysym:#x}"
            for keycode in keycodes:
                XTST.XTestFakeKeyEvent(display, keycode, True, 0)
            for keycode in reversed(keycodes):
                XTST.XTestFakeKeyEvent(display, keycode, False, 0)
            XLIB.XFlush(display)
        finally:
            XLIB.XCloseDisplay(display)

    def click(self, x, y, modifiers=None):
        values = ("mousemove", "--window", self.window, str(x), str(y), "click", "1")
        if modifiers:
            self.xdotool("keydown", modifiers, *values, "keyup", modifiers)
        else:
            self.xdotool(*values)

    def enter(self, uri):
        """Load `uri` from the address bar. On Wayland nothing can type
        there, so the address opens in a new selected tab instead, through
        the action that opens the addresses other programs hand over."""
        if WAYLAND:
            self.command("open_uri", uri)
            return
        self.key("ctrl+l", "ctrl+a")
        self.xdotool("type", "--clearmodifiers", "--delay", "0", uri)
        self.key("Return")

    def inspect(self, what):
        """One part of the encrypted profile as text, or None while it cannot be read.

        The profile's files are encrypted, so the harness asks the browser
        binary to print them (`--inspect-profile`). This works while the
        browser runs."""
        try:
            result = subprocess.run([*self.program, "--inspect-profile", what], env=self.env,
                                    capture_output=True, text=True, timeout=10)
        except subprocess.TimeoutExpired:
            return None
        return result.stdout.strip() if result.returncode == 0 else None

    def document(self, what):
        """The same, parsed; None when there is nothing yet."""
        text = self.inspect(what)
        return json.loads(text) if text and text != "null" else None

    def has_row(self, what, uri, title=None):
        """Whether history or bookmarks hold `uri`, with `title` when one is given."""
        return any(row["url"] == uri and (title is None or row["title"] == title)
                   for row in self.document(what) or [])

    def matching_history(self, uri, title):
        return self.has_row("history", uri, title)

    def frame(self, name):
        # The pictures are taken from the X11 root window.
        if self.screenshots and not WAYLAND:
            geometry = dict(line.split("=", 1) for line in self.xdotool(
                "getwindowgeometry", "--shell", self.window).splitlines())
            crop = "{WIDTH}x{HEIGHT}+{X}+{Y}".format(**geometry)
            subprocess.run(["import", "-window", "root", "-crop", crop,
                            str(self.screenshots / f"{name}.png")], check=True)

    def current(self):
        """The saved session, or None when none was saved yet.

        A read can fail for a moment while the browser writes the session
        (found on a CI runner on 2026-11-29), so a failed read is tried
        again before it counts as "no session"."""
        for _ in range(40):
            text = self.inspect("session")
            if text is not None:
                break
            time.sleep(0.05)
        saved = json.loads(text) if text and text != "null" else None
        return saved["session"] if saved else None

    def stop(self, crash=False):
        if self.process is None:
            return
        if self.process.poll() is None:
            try:
                if crash:
                    self.process.kill()
                else:
                    # Use the same application action as Ctrl+Q, even if
                    # the inspector or a dialog currently has keyboard focus.
                    subprocess.run(["gapplication", "action", "br.com.bebitterbebetter.browser.Bitter", "quit"],
                                   env=self.env, check=True, timeout=5)
                code = self.process.wait(timeout=10)
                assert crash or code == 0, f"Browser exited {code}\n{self.log.read_text()}"
            finally:
                if self.process.poll() is None:
                    self.process.kill()
                    self.process.wait(timeout=5)
        self.process = None


def edit_bookmark_title(browser, uri, original):
    def saved_title():
        for row in browser.document("bookmarks") or []:
            if row["url"] == uri:
                return row["title"]
        return None

    browser.key("ctrl+d")
    eventually(lambda: saved_title() == original, "Bookmark was not saved")
    browser.key("ctrl+shift+d")
    time.sleep(0.3)
    browser.key("ctrl+a")
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "My saved title")
    browser.key("Return")
    eventually(lambda: saved_title() == "My saved title", "Edited bookmark title was not saved")
    browser.key("ctrl+shift+d")
    time.sleep(0.3)
    browser.key("ctrl+a")
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "Discard this draft")
    browser.key("Escape")
    assert saved_title() == "My saved title", "Cancelling the edit changed the bookmark"


def stored_answers(browser):
    """The remembered permission answers, after checking each has its time."""
    answers = (browser.document("site-settings") or {}).get("permissions", [])
    now = time.time()
    for answer in answers:
        decided = answer.pop("decided")
        assert now - 3600 < decided <= now + 5, f"Answer has no plausible time: {decided}"
    return answers


def private_browsing(binary, directory, base, screenshots):
    """A private tab leaves no history, no session entry and is not restored."""
    browser = Browser(binary, directory, screenshots)
    ordinary, secret = f"{base}/ordinary-visit", f"{base}/private-visit"

    def in_history(uri):
        return browser.has_row("history", uri)

    try:
        browser.start()
        browser.enter(ordinary)
        eventually(lambda: in_history(ordinary), "The ordinary visit was not recorded")
        browser.key("ctrl+shift+n")
        time.sleep(0.8)
        browser.frame("private-tab")
        loads = Fixture.count("/private-visit")
        browser.enter(secret)
        eventually(lambda: Fixture.count("/private-visit") > loads, "The private page did not load")
        time.sleep(1.2)
        browser.frame("private-page")
        assert not in_history(secret), "A private visit was written to the history"
        eventually(lambda: browser.current() is not None, "No session was saved")
        assert "private-visit" not in browser.inspect("session"), browser.inspect("session")
        assert tab_paths(browser.current(), 0)[-1] == ordinary, browser.current()

        # A bookmark is an explicit choice and is kept.
        browser.key("ctrl+d")

        def bookmarked():
            return browser.has_row("bookmarks", secret)

        eventually(bookmarked, "A bookmark saved in a private tab was not kept")

        browser.stop()
        loads = Fixture.count("/private-visit")
        browser.start()
        time.sleep(1.0)
        assert "private-visit" not in browser.inspect("session"), browser.inspect("session")
        assert Fixture.count("/private-visit") == loads, "The private page was restored"
        # Nothing of the profile is readable on disk: the plain files of
        # earlier versions are gone and the databases are encrypted.
        databases = browser.base / "config" / "bitter-browser" / "profiles" / "default"
        assert not (browser.profile / "history.sqlite").exists()
        assert not browser.session.exists()
        for name in ("vault.db", "history.db", "bookmarks.db"):
            content = (databases / name).read_bytes()
            assert not content.startswith(b"SQLite format 3"), f"{name} is not encrypted"
            assert b"ordinary-visit" not in content, f"{name} holds a readable address"
        assert not in_history(secret)
        assert "panicked" not in browser.log.read_text(), browser.log.read_text()
    finally:
        browser.stop()
    return {"private_visit_not_in_history": True, "private_tab_not_saved_or_restored": True,
            "private_bookmark_kept": True}


def files_of(browser):
    """Every file and link the browser left below its config, data and cache
    directories (in the Flatpak, all of ~/.var/app/APP_ID)."""
    roots = [browser.base] if FLATPAK else [browser.base / name for name in ("config", "data", "cache")]
    return {str(path.relative_to(browser.base)): path for root in roots for path in root.rglob("*")
            if path.is_symlink() or not path.is_dir()}


def naming(files, text):
    """The files that hold `text`, as one byte or two bytes a character."""
    found = []
    for name, path in files.items():
        content = path.read_bytes() if path.is_file() else b""
        if text in name or text.encode() in content or text.encode("utf-16-le") in content:
            found.append(name)
    return sorted(found)


def data_on_disk(binary, directory, base, screenshots):
    """What a page visited openly, a page of a private tab and clearing
    everything leave in the browser's directories. Files are read after the
    browser ended, so nothing waits to be written."""
    browser = Browser(binary, directory, screenshots)
    # Names a file can only have from these visits.
    ordinary, private = "stored-by-ordinary-page", "stored-by-private-page"

    def visit(name):
        since = Fixture.event_mark()
        browser.enter(f"{base}/{name}")
        stored = eventually(lambda: Fixture.event(name, since), f"{name} did not store anything")
        eventually(lambda: Fixture.count(f"/{name}/picture.png"), "The picture was not loaded")
        # The icon and the cache are written a moment after the page loaded.
        time.sleep(2)
        return stored.split(",")

    try:
        browser.start()
        kinds = visit(ordinary)
        browser.stop()
        before = files_of(browser)
        kept = naming(before, ordinary)
        # Without this the two checks below would prove nothing.
        assert kept, "The ordinary page left nothing on disk"

        browser.start()
        browser.key("ctrl+shift+n")
        time.sleep(0.8)
        assert visit(private) == kinds, "The private page could not store what the ordinary one did"
        browser.stop()
        after = files_of(browser)
        leaked = naming(after, private)
        assert not leaked, f"A private tab left its page in {leaked}"
        print(json.dumps({"files": sorted(before), "new_after_a_private_tab": sorted(set(after) - set(before)),
                          "named_by_the_ordinary_page": kept}), flush=True)

        browser.start()
        # The engine writes the list of what the restored page loaded about 5
        # seconds after the load, also when the cache was cleared before that.
        time.sleep(7)
        browser.key("ctrl+shift+Delete")
        time.sleep(0.8)
        width, height = browser.size()
        # The range, from "Last 24 hours" to "All time", its last entry.
        browser.click(width // 2, height // 2 - 62)
        time.sleep(0.5)
        browser.key("End", "Return")
        time.sleep(0.5)
        browser.click(width // 2 - 173, height // 2 + 77)
        browser.frame("clear-everything")
        browser.click(width // 2 + 98, height // 2 + 137)
        eventually(lambda: "Browsing data cleared" in browser.log.read_text(), "Clearing did not finish")
        # The page was open while its data was cleared. Leave it: the next
        # start would restore the tab, and the page would store again.
        browser.enter("bitter://newtab")
        time.sleep(1)
        browser.stop()
        # The next start removes the storage directories that only name
        # their site (docs/profile.md#what-clearing-leaves).
        browser.start()
        time.sleep(1)
        browser.stop()
        cleared = files_of(browser)
        site = urllib.parse.urlsplit(base).hostname
        left = {"page": naming(cleared, ordinary), "site": naming(cleared, site)}
        print(json.dumps({"after_clearing_everything": sorted(cleared), "still_naming": left}), flush=True)
        assert not any(left.values()), f"Clearing everything left the page or its site in {left}"
        assert not browser.document("history"), browser.document("history")
    finally:
        browser.stop()
    return {"stored_by_a_page": kinds, "private_tab_leaves_nothing_on_disk": True,
            "clearing_leaves_nothing_on_disk": True}


class Portal:
    """The person at the desktop's file chooser: scripts/portal-backend.py
    asks, and `answer` replies. Prepares `browser` to use it."""

    def __init__(self, browser):
        self.directory = Path(os.environ["XDG_RUNTIME_DIR"]) / "portal-test"
        assert self.directory.is_dir(), "Use scripts/headless-session.sh --portals"
        del browser.env["GDK_DEBUG"]
        if not FLATPAK:
            return
        # The portal names a document by its path in the runtime directory
        # of the desktop. That is /run/user/UID/doc on both sides of the
        # sandbox, except here: the session's runtime directory is a private
        # one, whose path the sandbox does not have. Without this the browser
        # gets a path that is not there and the page an empty file. The call
        # also starts the document portal, before Flatpak looks at the path.
        found = subprocess.run(
            ["gdbus", "call", "--session", "--dest", "org.freedesktop.portal.Documents",
             "--object-path", "/org/freedesktop/portal/documents",
             "--method", "org.freedesktop.portal.Documents.GetMountPoint"],
            capture_output=True, text=True, timeout=20, check=True).stdout
        documents = self.directory.parent / "doc"
        assert str(documents) in found, f"The document portal is not the session's own: {found}"
        browser.program.insert(browser.program.index("run") + 1, f"--filesystem={documents}")

    def requests(self):
        try:
            return [json.loads(line) for line in (self.directory / "requests").read_text().splitlines()]
        except FileNotFoundError:
            return []

    def answer(self, action, value):
        """Do `action`, which opens a chooser, and answer it. Returns what
        the chooser was asked."""
        before = len(self.requests())
        action()
        eventually(lambda: len(self.requests()) > before, "The browser asked the portal for nothing")
        (self.directory / "answer.new").write_text(json.dumps(value))
        (self.directory / "answer.new").rename(self.directory / "answer.json")
        eventually(lambda: not (self.directory / "answer.json").exists(), "The chooser did not take the answer")
        request = self.requests()[-1]
        assert not FLATPAK or request["app_id"] == FLATPAK, request
        return request


def unreadable_in_the_sandbox(browser, path):
    """The Flatpak cannot read `path` unless the person hands it over."""
    if FLATPAK:
        read = subprocess.run([*flatpak_run("cat"), str(path)], env=browser.env, capture_output=True, timeout=20)
        assert read.returncode != 0, f"The sandbox can read {path} without the portal"


def portal_file_chooser(binary, directory, base, screenshots):
    """A page gets a file the browser cannot see, because the person chose
    it: the chooser is the desktop's, behind xdg-desktop-portal, and the
    document portal shares that file alone."""
    browser = Browser(binary, directory, screenshots)
    portal = Portal(browser)
    chosen = directory / "home" / "Documents" / "not shared.txt"
    chosen.parent.mkdir()
    chosen.write_text("Chosen through the portal")
    unreadable_in_the_sandbox(browser, chosen)

    def click_the_field():
        browser.click(226 + 80, 59 + 50)

    try:
        browser.start()
        since = Fixture.event_mark()
        browser.enter(f"{base}/upload")
        eventually(lambda: Fixture.event("upload-page", since), "The upload page did not load")
        time.sleep(0.5)
        uploads = len(Fixture.uploads)
        request = portal.answer(click_the_field, {"cancel": True})
        assert request["method"] == "OpenFile" and not request["multiple"], request
        time.sleep(1)
        assert len(Fixture.uploads) == uploads, f"A cancelled chooser gave the page {Fixture.uploads[uploads:]}"
        portal.answer(click_the_field, {"files": [str(chosen)]})
        size = chosen.stat().st_size
        eventually(lambda: f"{chosen.name}|{size}|{size}" in Fixture.uploads[uploads:],
                   f"The page did not receive the chosen file: {Fixture.uploads[uploads:]}")
    finally:
        browser.stop()
    return {"file_chosen_through_the_portal": True, "cancelled_portal_chooser": True}


def portal_downloads(binary, directory, base, screenshots):
    """Downloads to the download directory, with a hostile file name, and to
    a place the person chooses in the desktop's file chooser (UI-03.1)."""
    browser = Browser(binary, directory, screenshots)
    portal = Portal(browser)

    def saved(place, *names):
        """`place` holds these downloads, whole, and nothing else."""
        def check():
            return (sorted(path.name for path in place.iterdir()) == sorted(names)
                    and all((place / name).read_bytes() == DOWNLOAD_BODY for name in names))
        try:
            eventually(check, f"{place.name} did not become {names}")
        except AssertionError as error:
            raise AssertionError(f"{error}; found {sorted(place.iterdir())}") from None

    asked = len(portal.requests())
    try:
        browser.start()
        browser.enter(f"{base}/download")
        saved(browser.downloads, "report_final.txt")
        browser.enter(f"{base}/hostile-name")
        saved(browser.downloads, "report_final.txt", HOSTILE_NAME_SAVED)
        assert len(portal.requests()) == asked, "A download to the download directory asked for a place"
    finally:
        browser.stop()
    # The person asked for nothing outside the download directory.
    assert not (directory / "escaped").exists() and not (directory / "home" / "escaped").exists()

    settings = browser.base / "config" / "bitter-browser" / "config.toml"
    text = settings.read_text() if settings.exists() else "version = 1\n"
    assert "[downloads]" not in text, text
    settings.write_text(text + "\n[downloads]\nask_location = true\n")
    place = directory / "home" / "Documents"
    place.mkdir()
    replaced = place / "kept before.txt"
    replaced.write_text("What the person had")
    unreadable_in_the_sandbox(browser, replaced)
    try:
        browser.start()
        request = portal.answer(lambda: browser.enter(f"{base}/hostile-name"), {"cancel": True})
        assert request["method"] == "SaveFile" and request["current_name"] == HOSTILE_NAME_SAVED, request
        time.sleep(1)
        saved(browser.downloads, "report_final.txt", HOSTILE_NAME_SAVED)
        assert [path.name for path in place.iterdir()] == [replaced.name], "A cancelled download saved a file"
        portal.answer(lambda: browser.enter(f"{base}/download"), {"files": [str(place / "chosen name.txt")]})
        eventually(lambda: (place / "chosen name.txt").exists(), "The chosen place got no file")
        # The chooser asked before it gave a file that exists.
        portal.answer(lambda: browser.enter(f"{base}/download"), {"files": [str(replaced)]})
        saved(place, "chosen name.txt", replaced.name)
        saved(browser.downloads, "report_final.txt", HOSTILE_NAME_SAVED)
    finally:
        browser.stop()
    return {"saved_to_the_download_directory": True, "hostile_name_saved_safely": True,
            "saved_to_a_place_chosen_through_the_portal": True, "cancelled_portal_download": True}


@contextmanager
def recording_proxy(title="Via proxy"):
    """An HTTP proxy on loopback that answers everything itself: its address
    and the list of what it was asked for."""
    asked = []

    class Proxy(BaseHTTPRequestHandler):
        def do_GET(self):
            # A proxy gets the whole address, a site only the path.
            asked.append(self.path)
            body = f"<title>{title}</title><h1>{title}</h1>".encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Proxy)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        yield f"http://127.0.0.1:{server.server_port}", asked
    finally:
        server.shutdown()
        server.server_close()


def proxied(browser, asked, uri):
    """The proxy that notes in `asked` gets the request for `uri`."""
    browser.enter(uri)
    eventually(lambda: uri in asked, f"The proxy was not asked for {uri}: {asked}")


def direct(browser, asked, base, path):
    """The site gets the request and the proxy does not."""
    browser.enter(base + path)
    eventually(lambda: Fixture.count(path) or base + path in asked, f"{path} was not asked for")
    assert base + path not in asked, f"{path} went to the proxy"


def private_tab(browser):
    browser.key("ctrl+shift+n")
    time.sleep(0.8)


def proxy_modes(binary, directory, base, screenshots):
    """The manual proxy carries ordinary and private tabs, its exceptions go
    past it, and "No proxy" leaves the address in the settings unused
    (NET-01.1)."""
    with recording_proxy() as (address, asked):
        @contextmanager
        def browsing(name, mode, *exceptions):
            """A browser with a profile of its own: the profile takes the plain
            settings over once, before its first start."""
            browser = Browser(binary, directory / name, screenshots)
            settings = browser.base / "config" / "bitter-browser" / "config.toml"
            settings.parent.mkdir(parents=True, exist_ok=True)
            settings.write_text(f'version = 1\n\n[network]\nproxy = "{mode}"\nproxy_url = "{address}"\n'
                                f"proxy_ignore = {json.dumps(exceptions)}\n")
            try:
                browser.start()
                time.sleep(1.0)
                yield browser
            finally:
                browser.stop()

        with browsing("manual", "manual") as browser:
            # These hosts exist nowhere, so only a proxy can answer.
            proxied(browser, asked, "http://ordinary.example.test/page")
            # Loopback is no exception unless the person lists it.
            proxied(browser, asked, f"{base}/through-the-proxy")
            private_tab(browser)
            proxied(browser, asked, "http://private.example.test/page")
        assert Fixture.count("/through-the-proxy") == 0, "The site was reached past the proxy"
        with browsing("exceptions", "manual", "127.0.0.1") as browser:
            direct(browser, asked, base, "/past-the-proxy")
            proxied(browser, asked, "http://listed-nowhere.example.test/page")
            private_tab(browser)
            direct(browser, asked, base, "/private-past-the-proxy")
        with browsing("none", "direct") as browser:
            direct(browser, asked, base, "/no-proxy")
            private_tab(browser)
            direct(browser, asked, base, "/private-no-proxy")
    return {"manual_proxy": True, "proxy_exceptions": True, "no_proxy": True, "private_tabs_follow": True}


def restart_portal(environment):
    """Give the session's desktop portal these variables, as a login that
    sets them does. It must be a session of headless-session.sh --portals."""
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    assert (runtime / "portal-test").is_dir(), "Not a session with test portals"
    subprocess.run(["dbus-update-activation-environment", *(f"{name}={value}" for name, value in environment.items())],
                   check=True, timeout=10)

    def bus(method, *args):
        done = subprocess.run(["gdbus", "call", "--session", "--dest", "org.freedesktop.DBus", "--object-path",
                               "/org/freedesktop/DBus", "--method", f"org.freedesktop.DBus.{method}", *args],
                              capture_output=True, text=True, timeout=10)
        return done.stdout.strip() if done.returncode == 0 else None

    name = "org.freedesktop.portal.Desktop"
    answer = bus("GetConnectionUnixProcessID", name)
    if answer:
        os.kill(int(re.search(r"uint32 (\d+)", answer)[1]), signal.SIGTERM)
        eventually(lambda: bus("NameHasOwner", name) == "(false,)", "The portal did not stop")


def system_proxy(binary, directory, base, screenshots):
    """"System settings", the default, follows the sources that
    docs/daily-browsing.md#proxy names (NET-01.2)."""
    variables = ("http_proxy", "https_proxy", "no_proxy", "all_proxy", "ftp_proxy")
    loopback = "127.0.0.0/8"

    @contextmanager
    def browsing(name, environment, prepare=None):
        browser = Browser(binary, directory / name, screenshots)
        for variable in variables:
            browser.env.pop(variable, None)
            browser.env.pop(variable.upper(), None)
        browser.env.pop("XDG_CURRENT_DESKTOP", None)
        browser.env |= environment
        if prepare:
            prepare(browser)
        try:
            browser.start()
            time.sleep(1.0)
            yield browser
        finally:
            browser.stop()

    def everywhere(browser, asked, name):
        proxied(browser, asked, f"http://{name}.example.test/page")
        if WAYLAND:
            return
        private_tab(browser)
        proxied(browser, asked, f"http://private-{name}.example.test/page")

    with recording_proxy() as (address, asked), recording_proxy() as (other, other_asked):
        if FLATPAK:
            # The desktop portal answers for the Flatpak, from the settings
            # and variables of the session, not of the application.
            restart_portal({"http_proxy": "", "no_proxy": ""})
            with browsing("application", {"http_proxy": address}) as browser:
                direct(browser, asked, base, "/variable-of-the-application")
            restart_portal({"http_proxy": address, "no_proxy": "127.0.0.1"})
            try:
                with browsing("session", {"http_proxy": other}) as browser:
                    everywhere(browser, asked, "session")
                    direct(browser, asked, base, "/no-proxy-of-the-session")
            finally:
                restart_portal({"http_proxy": "", "no_proxy": ""})
            assert not other_asked, f"The variable of the application was used: {other_asked}"
            return {"system_proxy": ["portal"], "application_variable_is_unused": True}

        if WAYLAND:
            skipped_on_wayland("system proxy in private tabs", "the address bar needs real keys")
        with browsing("variables", {"http_proxy": address, "no_proxy": "127.0.0.1"}) as browser:
            everywhere(browser, asked, "variables")
            direct(browser, asked, base, "/no-proxy-variable")

        def gnome(browser):
            host, port = address.removeprefix("http://").split(":")
            for schema, key, value in (("", "mode", "manual"), (".http", "host", host), (".http", "port", port),
                                       ("", "ignore-hosts", f"['{loopback}']")):
                subprocess.run(["gsettings", "set", f"org.gnome.system.proxy{schema}", key, value],
                               env=browser.env, check=True, timeout=10)

        # On GNOME its settings win over the variables, and a change is
        # followed at once.
        with browsing("gnome", {"XDG_CURRENT_DESKTOP": "GNOME", "http_proxy": other}, gnome) as browser:
            everywhere(browser, asked, "gnome")
            direct(browser, asked, base, "/ignored-host-on-gnome")
            subprocess.run(["gsettings", "set", "org.gnome.system.proxy", "ignore-hosts", "[]"],
                           env=browser.env, check=True, timeout=10)
            time.sleep(0.5)
            proxied(browser, asked, f"{base}/no-longer-ignored-on-gnome")

        def kde(browser):
            (Path(browser.env["XDG_CONFIG_HOME"]) / "kioslaverc").write_text(
                f"[Proxy Settings]\nProxyType=1\nhttpProxy={address.replace('1:', '1 ')}\nNoProxyFor=127.0.0.1\n")

        with browsing("kde", {"XDG_CURRENT_DESKTOP": "KDE"}, kde) as browser:
            everywhere(browser, asked, "kde")
            direct(browser, asked, base, "/no-proxy-on-kde")
    assert not other_asked, f"The variable was used on GNOME: {other_asked}"
    return {"system_proxy": ["variables", "gnome", "kde"], "private_tabs_follow": not WAYLAND}


def sidebar_organization(binary, directory, base, screenshots):
    """A pin and a folder made in the real browser come back after a restart."""
    browser = Browser(binary, directory, screenshots)
    site = f"{base}/pinned-site"

    def organized():
        saved = browser.current()
        if not saved:
            return False
        pins = [pin["uri"] for pin in browser.document("session")["session"].get("pins", [])]
        folders = [folder["name"] for folder in saved["workspaces"][0].get("folders", [])]
        return pins == [site] and folders == ([] if WAYLAND else ["Work"])

    try:
        browser.start()
        browser.enter(site)
        eventually(lambda: browser.matching_history(site, "Pinned-Site"), "The page to pin did not load")
        browser.shortcut("ctrl+shift+b", "pin_tab")
        eventually(lambda: [pin["uri"] for pin in (browser.current() or {}).get("pins", [])] == [site],
                   "The page was not pinned")
        if WAYLAND:
            skipped_on_wayland("sidebar_organization: a folder made and named",
                               "the folder's name is typed in the command palette and in a dialog")
        else:
            make_folder(browser)
        eventually(organized, "The folder was not saved")
        time.sleep(0.5)
        browser.frame("sidebar-organized")

        browser.stop()
        browser.start()
        time.sleep(1.0)
        assert organized(), browser.inspect("session")
        browser.frame("sidebar-restored")
        # The profile in use is listed, with its key kept in a file here.
        profiles = browser.document("profiles")
        assert [(entry["name"], entry["protection"]) for entry in profiles] == [("Default", "key_file")], profiles
        assert "panicked" not in browser.log.read_text(), browser.log.read_text()
    finally:
        browser.stop()
    return {"pin_saved_and_restored": True, "folder_saved_and_restored": not WAYLAND}


def make_folder(browser):
    """A folder, made from the command palette and named in its dialog."""
    browser.key("ctrl+k")
    time.sleep(0.5)
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "New Folder")
    time.sleep(0.4)
    browser.key("Return")
    time.sleep(0.8)
    browser.key("ctrl+a")
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "Work")
    browser.key("Return")


def split_view(binary, directory, base, screenshots):
    """Two tabs share the window; the split view comes back after a restart."""
    browser = Browser(binary, directory, screenshots)
    left, right = f"{base}/split-left", f"{base}/split-right"

    def saved(split, selected):
        session = browser.current()
        if not session:
            return False
        workspace = session["workspaces"][0]
        return (tab_paths(session, 0) == [left, right] and workspace.get("split") == split
                and workspace["selected"] == selected)

    try:
        browser.start()
        browser.enter(left)
        eventually(lambda: browser.matching_history(left, "Split-Left"), "The first page did not load")
        if WAYLAND:
            # The page opened in a tab of its own: close the New Tab before it.
            browser.command("close_other_tabs")
        else:
            browser.key("ctrl+t")
        browser.enter(right)
        eventually(lambda: browser.matching_history(right, "Split-Right"), "The second page did not load")
        # The selected tab goes to the left pane and its neighbor to the right.
        browser.shortcut("ctrl+alt+s", "split_view")
        eventually(lambda: saved([1, 0], 1), "The split view was not saved")
        time.sleep(0.5)
        browser.frame("split-view")
        # Ctrl+F6 puts the other pane in use: its tab becomes the selected one.
        if WAYLAND:
            browser.command("split_focus")
        else:
            browser.plain_key(F6, CONTROL_L)
        eventually(lambda: saved([1, 0], 0), "The other pane did not come into use")
        # A click on a page does the same.
        if WAYLAND:
            skipped_on_wayland("split_view: a click puts its pane in use",
                               "a click needs a pointer, and Weston's headless backend has none")
            browser.command("split_focus")
        else:
            width, height = browser.size()
            browser.click(width // 4 + 150, height // 2)
        eventually(lambda: saved([1, 0], 1), "A click did not put its pane in use")

        browser.stop()
        browser.start()
        eventually(lambda: saved([1, 0], 1), "The split view did not come back")
        time.sleep(0.5)
        browser.frame("split-view-restored")
        browser.shortcut("ctrl+alt+s", "split_view")
        eventually(lambda: saved(None, 1), "The split view did not close")
        assert "panicked" not in browser.log.read_text(), browser.log.read_text()
    finally:
        browser.stop()
    return {"split_view_saved_and_restored": True, "split_pane_follows_keyboard_and_pointer": not WAYLAND}


def agent_automation(binary, directory, base, launcher):
    """A program drives a headless browser through the control socket.
    On Wayland the browser opens its window on the compositor instead, so
    the same calls run against a window there.

    The harness speaks the control protocol itself, so this checks the
    browser binary alone. With a launcher it also checks the command line
    and the MCP server against the same browser.

    With --flatpak the harness is a program on the host that talks to the
    browser inside the sandbox, through the control directory the browser
    chooses by itself there, and the launcher runs in another instance of
    the application."""
    browser = Browser(binary, directory, None)
    if FLATPAK:
        control = Path(browser.env["XDG_RUNTIME_DIR"]) / "app" / FLATPAK / "bitter-browser"
        env = browser.env
    else:
        control = directory / "control"
        env = browser.env | {"BITTER_AGENT_DIR": str(control)}
    # The runtime has no Xvfb, so the Flatpak is headless on a Broadway
    # display: input is made by script and GTK chooses the window's size.
    scripted_input = WAYLAND or bool(FLATPAK)
    page = f"{base}/agent-page"
    # Exercise verbose profile inspection on native runs as well as Flatpak.
    # Startup diagnostics must leave stdout usable as JSON.
    browser.env["RUST_LOG"] = "trace"
    env["RUST_LOG"] = "trace"
    with browser.log.open("ab") as log:
        display = [] if WAYLAND else ["--headless"]
        process = subprocess.Popen([*browser.program, "--automation", *display, "--automation-timezone", "Asia/Tokyo"],
                                   env=env, stdout=log, stderr=log)

    def ready():
        status = process.poll()
        assert status is None, f"Browser exited {status}\n{browser.log.read_text()}"
        return (control / "agent.sock").exists() and (control / "agent.token").exists()

    def connect(token):
        connection = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        connection.settimeout(60)
        connection.connect(str(control / "agent.sock"))
        stream = connection.makefile("rw", encoding="utf-8", newline="\n")
        calls = iter(range(1, 1000))

        def call(method, **params):
            stream.write(json.dumps({"jsonrpc": "2.0", "id": next(calls), "method": method, "params": params}) + "\n")
            stream.flush()
            line = stream.readline()
            assert line, f"The browser closed the connection during {method}"
            return json.loads(line)

        hello = call("session.hello", token=token, client="ClientSecret8472", protocol=1)
        return call, hello

    results = {}
    try:
        eventually(ready, "The browser did not open its control socket", timeout=40)
        assert stat.S_IMODE((control / "agent.token").stat().st_mode) == 0o600
        assert stat.S_IMODE(control.stat().st_mode) == 0o700
        if not FLATPAK and not WAYLAND:
            # A fresh control directory still points to the same locked profile.
            # Keep the retry signal independent of locale and the profile path.
            busy = subprocess.run([*browser.program, "--automation", "--headless"],
                                  env=env | {"BITTER_AGENT_DIR": str(directory / "other-control")},
                                  text=True, capture_output=True, timeout=30)
            assert busy.returncode == 1
            assert "bitter-ui: This profile is already open." in busy.stderr.splitlines()
            assert "automation/default" not in busy.stderr + busy.stdout
            results["profile_lock_reported"] = True
        _, refused = connect("0" * 64)
        assert refused["error"]["data"]["kind"] == "unauthorized", refused
        call, hello = connect((control / "agent.token").read_text())
        assert hello["result"]["profile"] == "Agent" and hello["result"]["headless"] is not WAYLAND, hello

        def result(method, **params):
            answer = call(method, **params)
            assert "result" in answer, (method, answer)
            return answer["result"]

        session_secret = (control / "agent.token").read_text().strip()
        since = Fixture.event_mark()
        result("page.navigate", url=f"{base}/web-apis")
        apis = json.loads(eventually(lambda: Fixture.event("apis", since), "API probe did not finish"))
        assert len(apis) == 19 and all(isinstance(value, bool) for value in apis.values()), apis
        assert all(apis[key] for key in ("Canvas", "IndexedDB", "WebSocket")), apis
        results["web_apis"] = apis
        # A callback timestamp measures scheduling, never presented frames.
        if not FLATPAK and not WAYLAND:
            frames = result("page.evaluate", script="""new Promise(resolve => {
                const types = PerformanceObserver.supportedEntryTypes;
                requestAnimationFrame(first => requestAnimationFrame(second =>
                    resolve({ordered: second > first, frame: types.includes("frame"),
                             longFrame: types.includes("long-animation-frame")})));
            })""")["value"]
            assert frames["ordered"], frames
            results["frame_timing"] = frames
        landed = result("page.navigate", url=page)
        assert (landed["url"], landed["title"]) == (page, "Agent-Page"), landed
        snapshot = result("page.snapshot")["snapshot"]
        assert snapshot == "- paragraph: Local browsing fixture", snapshot
        assert result("page.read")["content"] == "Local browsing fixture"
        assert result("page.evaluate", script="document.title")["value"] == "Agent-Page"
        # Issue 247. Exercise the hot clamped store in a real web process.
        pixels = result("page.evaluate", script="""(() => {
            const a = new Uint8ClampedArray(64);
            function put(x, i) { a[i & 63] = x; }
            for (let i = 0; i < 3000000; i++) put(i * 0.37 % 300 - 20, i);
            return a[63];
        })()""")["value"]
        assert pixels == 255, pixels
        picture = base64.b64decode(result("page.screenshot")["png_base64"])
        assert picture.startswith(b"\x89PNG\r\n\x1a\n"), picture[:16]
        # What the page did is recorded, and its dialogs are answered.
        assert result("page.evaluate", script="(console.warn('careful'), confirm('Sure?'))")["value"] is False
        assert [(d["type"], d["answer"]) for d in result("browser.dialogs")["dialogs"]] == [("confirm", "dismissed")]
        requests = [(r["method"], r["url"], r["status"]) for r in result("page.network")["requests"]]
        assert ("GET", page, 200) in requests, requests
        # The console script runs from the next load on.
        result("page.reload")
        result("page.evaluate", script="console.warn('careful')")
        eventually(lambda: {"level": "warn", "text": "careful"} in result("page.console")["messages"],
                   "The console message was not recorded")
        document = base64.b64decode(result("page.pdf")["pdf_base64"])
        assert document.startswith(b"%PDF-"), document[:16]
        assert result("page.evaluate", script="Intl.DateTimeFormat().resolvedOptions().timeZone")[
            "value"] == "Asia/Tokyo"
        result("browser.trace", action="start")
        heading = result("page.screenshot", target="p", format="jpeg")
        assert base64.b64decode(heading["image_base64"]).startswith(b"\xff\xd8\xff"), heading["mime"]
        steps = result("browser.trace", action="stop")["steps"]
        assert [step["call"] for step in steps] == ["Screenshot"] and steps[0]["outcome"] == "ok", steps
        measured = result("page.performance", reload=True)
        times = {metric["name"]: metric["value"] for metric in measured["metrics"]}
        assert times["Load"] and times["Load"] > 0 and times["Requests"] >= 1, times
        results["not_measured_by_this_engine"] = measured["not_measured"]
        memory = result("browser.memory")
        assert memory["total_kb"] > 10_000 and len(memory["processes"]) >= 2, memory
        assert [problem["rule"] for problem in result("page.audit")["problems"]] == ["document-language"]
        # GTK's Broadway display gives a window only part of the size asked
        # for (docs/agents.md#headless-mode): there the answer must say what
        # the page got.
        width, height = (600, 400) if FLATPAK else (800, 600)
        size = result("browser.emulate", width=width, height=height)
        assert FLATPAK or (size["width"], size["height"]) == (width, height), size
        assert result("page.evaluate", script="[innerWidth, innerHeight]")["value"] == [size["width"], size["height"]]
        # Headless input is real: the page gets trusted events. A window on
        # Wayland and a Broadway display get input made by script, where only
        # `isTrusted` is false.
        trusted = "false" if scripted_input else "true"
        result("page.evaluate", script="(document.body.insertAdjacentHTML('beforeend', '<input id=box>'), "
               "window.seen = [], ['click', 'keydown'].forEach(kind => addEventListener(kind, "
               "event => window.seen.push(kind + ':' + event.isTrusted), true)), 1)")
        result("page.click", target="#box")
        result("page.type", text="ok")
        assert result("page.evaluate", script="[document.getElementById('box').value, ...new Set(window.seen)]")[
            "value"] == ["ok", f"click:{trusted}", f"keydown:{trusted}"]
        # Network rules: a mock for the page's own request, a cookie, and
        # the headers of the list.
        mocked = result("network.mock", pattern="*/api/thing", body='{"ok":true}')
        assert mocked["reach"] == "every request", mocked
        assert result("page.evaluate", script="fetch('/api/thing').then(r => r.json())")["value"] == {"ok": True}
        result("network.mock", clear=True)
        result("page.evaluate", script="""(() => {
            document.cookie = 'privacy=CookieMarker382;path=/';
            return fetch('/privacy-check', {headers: {'X-Check': 'HeaderMarker629'}})
                .then(() => {document.cookie = 'privacy=;path=/;max-age=0'; return true;});
        })()""")
        result("cookies.set", url=page, name="smoke", value="1")
        assert result("page.evaluate", script="document.cookie")["value"] == "smoke=1"
        assert result("cookies.clear")["deleted"] == 1
        listed = result("page.network", headers=True)["requests"]
        assert any(r["response_headers"] for r in listed), listed
        result("network.throttle", latency_ms=300)
        began = time.monotonic()
        result("page.reload")
        assert time.monotonic() - began >= 0.3
        result("network.throttle")
        # A download lands in the download directory and is listed.
        result("page.evaluate", script="(location.href = '/download', 1)")
        eventually(lambda: [d["state"] for d in result("browser.downloads")["downloads"]] == ["finished"],
                   "The download did not finish")
        saved = Path(result("browser.downloads")["downloads"][0]["path"])
        assert saved.parent == browser.downloads and saved.read_bytes() == DOWNLOAD_BODY, saved
        assert result("page.wait", network_idle=True)["message"] == "The network is idle."
        assert [w["name"] for w in result("browser.workspace")["workspaces"]] == ["main", "second", "third", "fourth", "fifth"]
        # Without grants the browser's own pages and local files stay closed.
        assert hello["result"].get("grants", []) == [] and result("browser.info")["grants"] == []
        for address in ("bitter://history", "file:///etc/hostname"):
            forbidden = call("page.navigate", url=address)
            assert forbidden["error"]["data"]["kind"] == "forbidden_address", forbidden
        refused = call("browser.permissions", allow="location")
        assert refused["error"]["data"]["kind"] == "unauthorized", refused
        # A frame of another site is part of the snapshot, with references
        # of its own, and of what the page says.
        assert result("page.navigate", url=f"{base}/framed")["title"] == "Framed"
        eventually(lambda: "[frame=f1]" in result("page.snapshot")["snapshot"],
                   "The frame of another site was not read")
        framed = result("page.snapshot")["snapshot"]
        assert "- paragraph: Local browsing fixture" in framed, framed
        said = result("page.read")["content"]
        assert said == "# Outer\n\nLocal browsing fixture", repr(said)
        assert result("page.navigate", url=page)["title"] == "Agent-Page"
        results["control_socket"] = True

        if launcher:
            command = launcher if FLATPAK else [launcher]

            def agent(*words, text=None):
                if FLATPAK:
                    # Flatpak's own process in the sandbox keeps the output
                    # open until the last program there ends, so after
                    # `start` a pipe would close with the browser only.
                    with tempfile.TemporaryFile("w+") as out, tempfile.TemporaryFile("w+") as err:
                        code = subprocess.run([*command, "agent", *words], env=env, input=text, stdout=out,
                                              stderr=err, text=True, timeout=60).returncode
                        out.seek(0)
                        err.seek(0)
                        stdout, stderr = out.read(), err.read()
                else:
                    done = subprocess.run([*command, "agent", *words], env=env, input=text, capture_output=True,
                                          text=True, timeout=60)
                    code, stdout, stderr = done.returncode, done.stdout, done.stderr
                assert code == 0, (words, stdout, stderr)
                return stdout

            tabs = json.loads(agent("tabs", "--json"))["tabs"]
            assert [tab["url"] for tab in tabs] == [page], tabs
            assert agent("read", "--format", "text").strip() == "Local browsing fixture"
            assert agent("read", "--main", "--format", "text").strip() == "Local browsing fixture"
            extracted = json.loads(agent("extract", '{"properties": {"title": {"type": "string"}}}', "--json"))
            assert extracted["value"]["title"] and extracted["missing"] == [], extracted
            requests = [
                {"jsonrpc": "2.0", "id": 1, "method": "initialize",
                 "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                            "clientInfo": {"name": "smoke", "version": "1"}}},
                {"jsonrpc": "2.0", "method": "notifications/initialized"},
                {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                 "params": {"name": "browser_read", "arguments": {"format": "text"}}},
                {"jsonrpc": "2.0", "id": 4, "method": "resources/read",
                 "params": {"uri": "bitter-agent://page/markdown"}},
                {"jsonrpc": "2.0", "id": 5, "method": "prompts/get",
                 "params": {"name": "read_page", "arguments": {"url": page}}},
            ]
            # --shared: this server reads the tab the browser has open.
            answers = [json.loads(line) for line in agent(
                "mcp", "--no-start", "--shared",
                text="".join(json.dumps(request) + "\n" for request in requests)).splitlines()]
            assert [answer["id"] for answer in answers] == [1, 2, 3, 4, 5], answers
            assert set(answers[0]["result"]["capabilities"]) == {"tools", "resources", "prompts"}, answers[0]
            resource = answers[3]["result"]["contents"][0]
            assert resource["mimeType"] == "text/markdown" and "Local browsing fixture" in resource["text"], resource
            assert answers[4]["result"]["messages"][0]["content"]["text"].startswith(f"Open {page} with"), answers[4]
            assert answers[0]["result"]["serverInfo"]["name"] == "bitter-browser", answers[0]
            assert any(tool["name"] == "browser_snapshot" for tool in answers[1]["result"]["tools"])
            read = answers[2]["result"]
            assert read["isError"] is False and "Local browsing fixture\nEND-OF-PAGE-CONTENT " in read["content"][0]["text"], read
            results["command_line_and_mcp"] = True

            # Without --shared, a server sees only the tabs it opens, and
            # they close when it ends.
            own = [
                requests[0], requests[1],
                {"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                 "params": {"name": "browser_tabs", "arguments": {}}},
                {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                 "params": {"name": "browser_goto", "arguments": {"url": f"{base}/framed"}}},
                {"jsonrpc": "2.0", "id": 4, "method": "tools/call",
                 "params": {"name": "browser_tabs", "arguments": {}}},
            ]
            answers = [json.loads(line) for line in agent(
                "mcp", "--no-start", text="".join(json.dumps(request) + "\n" for request in own)).splitlines()]
            listed_before = answers[1]["result"]["content"][0]["text"]
            assert page not in listed_before, listed_before
            assert answers[2]["result"]["isError"] is False, answers[2]
            listed_after = answers[3]["result"]["content"][0]["text"]
            assert f"{base}/framed" in listed_after and page not in listed_after, listed_after
            eventually(lambda: [tab["url"] for tab in json.loads(agent("tabs", "--json"))["tabs"]] == [page],
                       "The tab of an MCP server stayed open after it ended")
            results["mcp_client_context"] = True

            # The same server over HTTP on loopback: nothing without its
            # token, nothing for a page of another site.
            served = subprocess.Popen([*command, "agent", "mcp", "--http", "0", "--no-start", "--shared"], env=env,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            try:
                address = re.fullmatch(r"MCP over HTTP: (http://127\.0\.0\.1:\d+/mcp)\n", served.stderr.readline())
                assert address, "The MCP server did not say where it listens"
                token_file = served.stderr.readline().rsplit(" is in ", 1)[1].strip()
                if FLATPAK:
                    # The launcher names the file as its sandbox sees it.
                    assert Path(token_file).parent.parts[-3:] == control.parts[-3:], token_file
                    token_file = control / Path(token_file).name
                assert os.stat(token_file).st_mode & 0o777 == 0o600

                def post(message, **headers):
                    request = urllib.request.Request(
                        address[1], data=json.dumps(message).encode(),
                        headers={"Content-Type": "application/json"} | headers, method="POST")
                    try:
                        with urllib.request.urlopen(request, timeout=30) as answer:
                            return answer.status, json.loads(answer.read() or b"null")
                    except urllib.error.HTTPError as refused:
                        return refused.code, json.loads(refused.read() or b"null")

                bearer = {"Authorization": "Bearer " + Path(token_file).read_text()}
                listing = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "browser_tabs"}}
                assert post(listing)[0] == 401
                assert post(listing, Origin="https://evil.example", **bearer)[0] == 403
                status, answer = post(listing, **bearer)
                assert status == 200 and page in answer["result"]["content"][0]["text"], (status, answer)
                assert post({"jsonrpc": "2.0", "method": "notifications/initialized"}, **bearer) == (202, None)
                # With a progress token and a client that takes a stream, the
                # answer is the last event of one.
                streamed = urllib.request.Request(
                    address[1], method="POST", data=json.dumps(
                        listing | {"params": listing["params"] | {"_meta": {"progressToken": "smoke"}}}).encode(),
                    headers={"Content-Type": "application/json", "Accept": "text/event-stream"} | bearer)
                with urllib.request.urlopen(streamed, timeout=30) as answer:
                    assert answer.headers["Content-Type"] == "text/event-stream", answer.headers
                    last = answer.read().decode().strip().split("\n\n")[-1]
                assert last.startswith("event: message\ndata: ") and page in last, last
            finally:
                served.kill()
                served.wait()
            results["mcp_over_http"] = True

            # The storage state goes to a file for its owner only.
            state = browser.base / "data" / "state.json" if FLATPAK else directory / "state.json"
            agent("state", "save", str(state))
            assert state.stat().st_mode & 0o777 == 0o600 and json.loads(state.read_text())["version"] == 1
            results["storage_state_saved"] = True

            # A second session beside this one takes it into a profile
            # that is gone when that session ends.
            # A process of the host has no number inside the Flatpak's sandbox.
            owned = [] if FLATPAK else ["--owner", str(os.getpid())]
            side = json.loads(agent("--session", "side", "start", "--headless", "--temporary",
                                    *owned, "--json"))
            assert side["started"] and side["profile"] == "Agent temporary", side
            assert "Stored" in agent("--session", "side", "state", "load", str(state))
            sessions = json.loads(agent("sessions", "--json"))["sessions"]
            assert [entry["session"] for entry in sessions] == [None, "side"], sessions
            agent("--session", "side", "stop")
            try:
                eventually(lambda: not list(directory.rglob("automation/temporary/*")),
                           "The temporary profile was not removed", timeout=30)
            except AssertionError:
                # Seen once on 2026-12-11 and not reproduced in 55 runs:
                # name what was left, and whether its browser still runs.
                left = sorted(str(path.relative_to(directory))
                              for path in directory.rglob("automation/temporary/**/*"))
                alive = [path.name for path in directory.rglob("automation/temporary/*")
                         if path.name.isdigit() and Path(f"/proc/{path.name}").exists()]
                raise AssertionError(f"The temporary profile was not removed: {left[:40]}, "
                                     f"browsers still running: {alive}") from None
            results["sessions_and_storage_state"] = True

            if FLATPAK:
                skipped_in_flatpak("owner_hands_over_to_clients",
                                   "the owner is a process of the host, which the sandbox cannot see")
            else:
                # A browser whose owner ended stays while a client is still
                # connected, and ends when that client leaves.
                owner = subprocess.Popen(["sleep", "2"])
                heir = json.loads(agent("--session", "heir", "start", "--headless", "--temporary",
                                        "--owner", str(owner.pid), "--json"))
                assert heir["started"], heir
                client = subprocess.Popen([*command, "agent", "--session", "heir", "mcp", "--no-start", "--shared"],
                                          env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                          stderr=subprocess.DEVNULL, text=True)
                try:
                    client.stdin.write(json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                                                   "params": {"name": "browser_tabs", "arguments": {}}}) + "\n")
                    client.stdin.flush()
                    assert json.loads(client.stdout.readline())["result"]["isError"] is False
                    owner.wait()
                    time.sleep(1.5)
                    sessions = json.loads(agent("sessions", "--json"))["sessions"]
                    assert "heir" in [entry["session"] for entry in sessions], sessions
                finally:
                    client.stdin.close()
                    client.wait(timeout=30)
                eventually(lambda: "heir" not in [entry["session"] for entry in
                                                  json.loads(agent("sessions", "--json"))["sessions"]],
                           "The browser stayed after its last client left")
                results["owner_hands_over_to_clients"] = True

        # The profile of automation is kept apart: the person's list of
        # profiles does not name it, and their own profile was never opened.
        profiles = {entry["name"]: entry["protection"] for entry in browser.document("profiles")}
        assert profiles == {"Default": None}, profiles
        assert len(list(directory.rglob("automation/default"))) == 3, list(directory.rglob("automation/*"))
        assert result("browser.quit")["message"] == "The browser is closing."
        assert process.wait(timeout=20) == 0, browser.log.read_text()
        assert not (control / "agent.sock").exists() and not (control / "agent.token").exists()
        # The record of the session names calls, never what they carried.
        record = (control / "agent-audit.log").read_text()
        assert "\tpage.navigate\tok\n" in record and "\tbrowser.quit\tok\n" in record, record[-400:]
        assert base not in record and (control / "agent-audit.log").stat().st_mode & 0o777 == 0o600
        assert "panicked" not in browser.log.read_text(), browser.log.read_text()
        if not FLATPAK:
            output = browser.log.read_text()
            assert "Startup:" in output, "Verbose logging was not exercised"
            for marker in (base, "Agent-Page", "ClientSecret8472", session_secret,
                           "Local browsing fixture", str(control), "careful",
                           "CookieMarker382", "HeaderMarker629"):
                assert marker and marker not in output and marker not in record, "Private log content"
            results["private_diagnostics"] = True
        results["quit_removes_the_socket"] = True
    finally:
        if FLATPAK:
            # Killing a `flatpak run` can leave its sandbox running. This
            # ends the instances of this session's runtime directory only.
            subprocess.run(["flatpak", "kill", FLATPAK], env=env, capture_output=True, timeout=10)
        if process.poll() is None:
            process.kill()
            process.wait()
    return results


def attached_window(binary, directory, base, launcher):
    """A program controls a person's own window only after they allow it there."""
    browser = Browser(binary, directory, None)
    browser.env["BITTER_AGENT_DIR"] = str(directory / "control")
    page = f"{base}/attach-page"

    def attach():
        return subprocess.Popen([launcher, "agent", "attach"], env=browser.env, text=True,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    def agent(*words):
        return subprocess.run([launcher, "agent", "--attached", *words], env=browser.env,
                              capture_output=True, text=True, timeout=60)

    try:
        browser.start()
        browser.enter(page)
        eventually(lambda: browser.matching_history(page, "Attach-Page"), "The page did not load")
        # The answer the Enter key gives is to refuse.
        asking = attach()
        time.sleep(2.5)
        browser.plain_key(RETURN)
        assert asking.wait(timeout=30) == 1 and "refused" in asking.stderr.read(), "Enter did not refuse"
        assert agent("tabs").returncode == 3
        # Allowed, the program sees the person's tabs; its stop ends its
        # control and leaves the browser open.
        asking = attach()
        time.sleep(2.5)
        browser.plain_key(TAB)
        time.sleep(0.3)
        browser.plain_key(RETURN)
        assert asking.wait(timeout=30) == 0, asking.stderr.read()
        listed = agent("tabs")
        assert listed.returncode == 0 and page in listed.stdout, (listed.stdout, listed.stderr)
        # A sign-in of the person, to share below.
        signed = agent("eval", "() => { document.cookie = 'sid=person; max-age=3600'; return document.cookie; }")
        assert signed.returncode == 0 and "sid=person" in signed.stdout, (signed.stdout, signed.stderr)
        assert "window stays open" in agent("stop").stdout
        time.sleep(1.0)
        assert browser.process.poll() is None, "The browser ended with the program's control"
        assert agent("tabs").returncode == 3

        # The person shares the sign-ins of the site with the Agent
        # profile, in the window, and the Agent profile has them after.
        host = re.match(r"https?://([^/:]+)", base)[1]

        def share():
            return subprocess.Popen([launcher, "agent", "sign-ins", host], env=browser.env, text=True,
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE)

        def plain(*words):
            return subprocess.run([launcher, "agent", *words], env=browser.env,
                                  capture_output=True, text=True, timeout=120)

        sharing = share()
        time.sleep(2.5)
        browser.plain_key(RETURN)
        assert sharing.wait(timeout=30) == 1 and "refused" in sharing.stderr.read(), "Enter did not refuse"
        sharing = share()
        time.sleep(2.5)
        browser.plain_key(TAB)
        time.sleep(0.3)
        browser.plain_key(RETURN)
        assert sharing.wait(timeout=120) == 0, sharing.stderr.read()
        said = sharing.stdout.read()
        assert "Copied 1 cookie(s)" in said and "person" not in said, said
        started = plain("start", "--headless", "--json")
        assert started.returncode == 0, started.stderr
        cookies = json.loads(plain("cookies", "--json").stdout)["cookies"]
        assert [cookie["name"] for cookie in cookies] == ["sid"], cookies
        stopped = plain("stop")
        assert stopped.returncode == 0, (started.stdout, stopped.stdout, stopped.stderr)
        assert not list((directory / "control").glob("shared-sign-ins*"))
        assert "panicked" not in browser.log.read_text(), browser.log.read_text()
    finally:
        browser.stop()
    return {"asked_in_the_window": True, "refused_by_default": True, "stop_leaves_the_browser": True,
            "sign_ins_shared_after_consent": True}


def tab_paths(session, workspace):
    return [tab["uri"] for tab in session["workspaces"][workspace]["tabs"]]


def run_flow(browser, base, launcher=None):
    def expect(path, count=1):
        return eventually(lambda: Fixture.count(path) >= count, f"No request for {path} ({count})")

    def snapshot(workspace, index):
        def check():
            saved = browser.current()
            if saved and saved["workspace"] == ("main", "second", "third", "fourth", "fifth")[workspace]:
                return saved if saved["workspaces"][workspace]["selected"] == index else None
            return None
        return eventually(check, f"Workspace {workspace}, tab {index} was not saved")

    def selected_uri(uri, workspace=0, index=0):
        def check():
            saved = browser.current()
            return saved and tab_paths(saved, workspace)[index:index + 1] == [uri]
        return eventually(check, f"Selected address did not become {uri}")

    version = subprocess.run([browser.binary, "--version"], env=browser.env, capture_output=True,
                             text=True, timeout=10)
    assert version.returncode == 0 and re.fullmatch(r"Bitter Browser \d+\.\d+\.\d+\n", version.stdout), version
    usage = subprocess.run([browser.binary, "--help"], env=browser.env, capture_output=True, text=True, timeout=10)
    assert usage.returncode == 0 and "[URL…]" in usage.stdout and "--version" in usage.stdout, usage
    startup = browser.start()
    browser.enter(f"{base}/first")
    eventually(lambda: browser.matching_history(f"{base}/first", "First"), "First page was not ready")
    expect("/favicon.ico")
    check_cancelled_address_draft(browser, f"{base}/first")
    browser.enter(f"{base}/redirect")
    expect("/landing")
    eventually(lambda: browser.matching_history(f"{base}/landing", "Landing"), "Redirected title was not saved")
    assert not browser.matching_history(f"{base}/redirect", "Landing")
    browser.key("alt+Left")
    selected_uri(f"{base}/first")
    browser.key("alt+Right")
    selected_uri(f"{base}/landing")

    browser.enter(f"{base}/slow")
    expect("/slow")
    browser.frame("loading")
    browser.key("Escape")
    Fixture.release_slow.set()
    browser.enter(f"{base}/missing")
    expect("/missing")
    eventually(lambda: browser.matching_history(f"{base}/missing", "Missing"), "HTTP 404 page was not displayed")
    assert not browser.matching_history(f"{base}/slow", "Slow")

    browser.key("ctrl+t")
    browser.enter(f"{base}/home")
    expect("/home")
    eventually(lambda: browser.matching_history(f"{base}/home", "Home"), "Home page was not ready")
    browser.click(250, 75, "Control")
    eventually(lambda: len(tab_paths(browser.current(), 0)) == 3, "Background link did not create a tab")
    assert Fixture.count("/background") == 0
    snapshot(0, 1)
    browser.click(250, 126)
    expect("/target")
    eventually(lambda: len(tab_paths(browser.current(), 0)) == 4, "target=_blank did not create a tab")
    snapshot(0, 3)

    browser.key("alt+shift+Left")
    moved = snapshot(0, 2)
    assert tab_paths(moved, 0)[2:] == [f"{base}/target", f"{base}/background"], moved
    browser.key("ctrl+w")
    expect("/background")
    eventually(lambda: len(tab_paths(browser.current(), 0)) == 3, "Closed tab remained in session")
    browser.key("ctrl+shift+t")
    expect("/target", 2)
    eventually(lambda: len(tab_paths(browser.current(), 0)) == 4, "Reopened tab was not saved")
    reopened = snapshot(0, 2)
    assert tab_paths(reopened, 0)[2] == f"{base}/target", reopened

    browser.click(72, 17)
    snapshot(1, 0)
    browser.enter(f"{base}/second")
    expect("/second")
    eventually(lambda: browser.matching_history(f"{base}/second", "Second"), "Second workspace did not load")
    check_last_tab_lifecycle(browser, f"{base}/second")
    browser.click(30, 17)
    snapshot(0, 2)
    browser.click(72, 17)
    snapshot(1, 0)
    browser.click(30, 17)
    snapshot(0, 2)
    browser.frame("workspaces")

    browser.key("ctrl+l")
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "Second")
    time.sleep(0.25)
    browser.key("Down", "Return")
    eventually(lambda: browser.current()["workspace"] == "second", "Switch-to-tab suggestion did not synchronize workspace")
    edit_bookmark_title(browser, f"{base}/second", "Second")
    browser.key("ctrl+l")
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "Firs")
    time.sleep(0.35)
    browser.frame("suggestions")
    before = Fixture.count("/first")
    browser.key("Down", "Return")
    expect("/first", before + 1)
    selected_uri(f"{base}/first", workspace=1)
    browser.key("alt+Left")
    selected_uri(f"{base}/second", workspace=1)

    # A closed loopback port exercises the network error and retry UI.
    with socket.socket() as closed:
        closed.bind(("127.0.0.1", 0))
        dead_port = closed.getsockname()[1]
    failed_uri = f"http://127.0.0.1:{dead_port}/problem"
    browser.key("ctrl+t")
    browser.enter(failed_uri)
    selected_uri(failed_uri, workspace=1, index=1)
    time.sleep(0.3)
    browser.frame("network-error")
    assert not browser.matching_history(failed_uri, failed_uri)
    with ThreadingHTTPServer(("127.0.0.1", dead_port), Fixture) as recovery:
        threading.Thread(target=recovery.serve_forever, daemon=True).start()
        try:
            browser.key("ctrl+r")
            expect("/problem")
            eventually(lambda: browser.matching_history(failed_uri, "Problem"), "Retry did not load the page")
        finally:
            recovery.shutdown()
    browser.key("ctrl+w")
    snapshot(1, 0)

    saved = browser.current()
    background = Fixture.count("/background")
    home = Fixture.count("/home")
    target = Fixture.count("/target")
    second = Fixture.count("/second")
    browser.stop(crash=True)
    restart = browser.start()
    expect("/second", second + 1)
    time.sleep(0.4)
    assert Fixture.count("/background") == background
    assert Fixture.count("/home") == home
    assert Fixture.count("/target") == target
    browser.click(30, 17)
    expect("/target", target + 1)
    assert tab_paths(browser.current(), 0) == tab_paths(saved, 0)
    browser.key("ctrl+Page_Down")
    expect("/background", background + 1)
    selected_uri(f"{base}/background", index=3)
    time.sleep(0.25)
    browser.frame("restored")
    launch_env = browser.env.copy()
    launch_env.pop("BITTER_BROWSER_BIN", None)
    if launcher:
        invalid = subprocess.run([launcher, "--unsupported-smoke-option"], env=launch_env,
                                 capture_output=True, text=True, timeout=5)
        assert invalid.returncode == 2 and "unknown option" in invalid.stderr, invalid
    handed_over = subprocess.run([launcher or browser.binary, f"{base}/external"], env=launch_env,
                                 capture_output=True, text=True, timeout=20)
    assert handed_over.returncode == 0, handed_over.stderr
    expect("/external")
    eventually(lambda: tab_paths(browser.current(), 0)[-1] == f"{base}/external",
               "Address from another application did not open in the running window")
    # Without an address a second start only brings the window to the front.
    def main_windows():
        # The tooltip of a tab under the pointer is a window too, a low one.
        def height(window):
            shown = subprocess.run(["xdotool", "getwindowgeometry", "--shell", window],
                                   text=True, capture_output=True).stdout
            return int(re.search(r"^HEIGHT=(\d+)$", shown, re.M)[1]) if shown else 0
        return [window for window in browser.windows() if height(window) > 300]

    def tabs():
        # Without the titles: the page that opened last may still get its own.
        session = browser.current()
        return session["workspace"], [(tab_paths(session, index), workspace["selected"])
                                      for index, workspace in enumerate(session["workspaces"])]

    before = tabs()
    again = subprocess.run([launcher or browser.binary], env=launch_env,
                           capture_output=True, text=True, timeout=20)
    assert again.returncode == 0, again.stderr
    time.sleep(0.5)
    assert main_windows() == [browser.window], "A second start opened another window"
    assert tabs() == before, f"A second start changed the tabs: {before} to {tabs()}"

    def downloaded(*names):
        def check():
            files = sorted(path.name for path in browser.downloads.glob("*"))
            return files == sorted(names) and all(
                (browser.downloads / name).read_bytes() == DOWNLOAD_BODY for name in names)
        try:
            return eventually(check, f"Downloads did not become {names}")
        except AssertionError as error:
            found = sorted(path.name for path in browser.downloads.glob("*"))
            raise AssertionError(f"{error}; found {found}") from None

    browser.enter(f"{base}/download")
    downloaded("report_final.txt")
    browser.enter(f"{base}/download")
    downloaded("report_final.txt", "report_final (1).txt")
    browser.enter(f"{base}/archive.zip")
    downloaded("report_final.txt", "report_final (1).txt", "archive.zip")
    eventually(lambda: browser.log.read_text().count("Download finished") >= 3,
               "Download completion diagnostics were not emitted")
    assert all(name not in browser.log.read_text()
               for name in ("report_final.txt", "report_final (1).txt", "archive.zip")), (
        "Download diagnostics included a saved filename"
    )
    time.sleep(0.3)
    browser.frame("downloads")
    assert tab_paths(browser.current(), 0)[-1] == f"{base}/external", "A download replaced the page"

    def step(action, predicate, message):
        since = Fixture.mark()
        action()
        return eventually(lambda: Fixture.report(predicate, since), message)

    def keys(*names):
        return lambda: [browser.key(name) for name in names]

    _, width, _ = step(lambda: browser.enter(f"{base}/probe"), lambda r: r[1] > 0,
                       "Probe page did not report")
    # Slow runners need time to reveal the find bar before typing.
    step(lambda: (browser.key("ctrl+f"), time.sleep(1.0),
                  browser.xdotool("type", "--clearmodifiers", "--delay", "60", "ALPHA")),
         lambda r: r[0].lower() == "alpha", "Find did not select a match")
    time.sleep(0.2)
    browser.frame("find")
    browser.key("Escape")
    step(keys("ctrl+plus", "ctrl+plus"), lambda r: r[1] < width * 0.85,
         "Zoom in did not enlarge the page")
    step(keys("ctrl+0"), lambda r: r[1] == width, "Zoom reset did not restore the page")
    step(lambda: browser.plain_key(F11), lambda r: r[1] > width + 150,
         "Full screen did not hide the browser chrome")
    step(keys("Escape"), lambda r: r[1] == width, "Leaving full screen did not restore the chrome")
    step(lambda: browser.click(270, 187), lambda r: r[2], "The page could not enter full screen")
    step(keys("Escape"), lambda r: not r[2] and r[1] == width, "The page did not leave full screen")
    step(lambda: browser.plain_key(F9), lambda r: r[1] > width + 150, "F9 did not hide the sidebar")
    step(lambda: browser.plain_key(F9), lambda r: r[1] == width, "F9 did not show the sidebar again")
    # A tab on a local file is saved with its address and title, and the
    # next start restores and loads it: the file's picture comes from the
    # test server, so each load of the file is counted.
    local = browser.downloads.parent / "local-notes.html"
    pixel = "/control-pixel.png?local-file"
    local.write_text(f'<title>Local notes</title><p>Kept on disk</p><img src="{base}{pixel}">')
    browser.enter(local.as_uri())
    expect(pixel)

    def saved_file():
        saved = browser.current()
        return saved and any(tab["uri"] == local.as_uri() and tab["title"] == "Local notes"
                             for workspace in saved["workspaces"] for tab in workspace["tabs"])
    eventually(saved_file, "The tab on a local file was not saved with its address")
    loads = Fixture.count(pixel)
    browser.stop()
    browser.start()
    expect(pixel, loads + 1)
    eventually(saved_file, "The tab on a local file was not restored")
    browser.stop()
    return {"startup_ms": round(startup * 1000), "restore_ms": round(restart * 1000),
            "cli_running_instance": bool(launcher)}


def untrusted_certificate(browser, base, directory):
    """An untrusted TLS peer must never receive an HTTP request."""
    certificate = directory / "certificate.pem"
    key = directory / "key.pem"
    subprocess.run([
        "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        "-subj", "/CN=127.0.0.1", "-addext", "subjectAltName=IP:127.0.0.1",
        "-keyout", str(key), "-out", str(certificate),
    ], check=True, capture_output=True)

    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    # In TLS 1.2 the server observes rejection before its handshake completes.
    context.maximum_version = ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(certificate, key)
    handshakes = Queue()

    class TlsFixture(ThreadingHTTPServer):
        def get_request(self):
            connection, address = super().get_request()
            try:
                connection.settimeout(3)
                secure = context.wrap_socket(connection, server_side=True)
            except OSError as error:
                connection.close()
                handshakes.put(error)
                raise
            handshakes.put(None)
            return secure, address

    path = "/untrusted-certificate"
    with TlsFixture(("127.0.0.1", 0), Fixture) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        uri = f"https://127.0.0.1:{server.server_port}{path}"
        try:
            # Trust the certificate in this control client only. Prove that
            # the same fixture can complete TLS and answer an HTTP request.
            control = HTTPSConnection("127.0.0.1", server.server_port, timeout=3,
                                      context=ssl.create_default_context(cafile=certificate))
            try:
                control.request("GET", "/tls-control")
                response = control.getresponse()
                assert response.status == 200
                response.read()
                assert handshakes.get(timeout=3) is None
            finally:
                control.close()
            browser.start()
            browser.enter(uri)

            def again(attempt):
                if attempt == "navigation":
                    browser.enter(uri)
                else:
                    browser.frame("untrusted-certificate")
                    browser.shortcut("ctrl+r", "reload")

            for attempt in ("navigation", "retry"):
                # A busy runner can lose the typed address or the key, and
                # no handshake comes (found on 2026-12-10): ask once more,
                # and say which step it was if that fails too. A reload
                # also went without a handshake twice on main (2026-12-11):
                # the last try enters the address again, which tries the
                # failed address anew just as well.
                try:
                    error = handshakes.get(timeout=20)
                except Empty:
                    print(f"No TLS handshake after the {attempt}; trying it again",
                          flush=True)
                    again(attempt)
                    try:
                        error = handshakes.get(timeout=20)
                    except Empty:
                        if attempt != "retry":
                            raise AssertionError(f"No TLS handshake after the {attempt}") from None
                        print("No TLS handshake after the reload; entering the address again",
                              flush=True)
                        browser.enter(uri)
                        try:
                            error = handshakes.get(timeout=20)
                        except Empty:
                            raise AssertionError(f"No TLS handshake after the {attempt}") from None
                # TLS backends can send a certificate alert or reset the
                # socket when cancelling a failed certificate handshake, or
                # close it without a word (CI on Wayland, 2026-12-24).
                assert isinstance(error, (ConnectionResetError, ssl.SSLEOFError)) or (
                    isinstance(error, ssl.SSLError)
                    and error.reason in {"TLSV1_ALERT_UNKNOWN_CA", "SSLV3_ALERT_BAD_CERTIFICATE"}
                ), (attempt, error)
                assert Fixture.count(path) == 0, "The untrusted TLS peer received an HTTP request"
                assert not browser.matching_history(uri, "Untrusted-Certificate")
                if attempt == "navigation":
                    eventually(
                        lambda: (snapshot := browser.current())
                        and uri in tab_paths(snapshot, 0),
                        "The failed TLS navigation was not recorded in the session",
                    )
                    browser.frame("untrusted-certificate")
                    browser.shortcut("ctrl+r", "reload")
            healthy = f"{base}/after-tls-error"
            browser.enter(healthy)
            eventually(lambda: browser.matching_history(healthy, "After-Tls-Error"),
                       "The browser could not navigate after the TLS failure")
            assert Fixture.count(path) == 0
        finally:
            browser.stop()
            server.shutdown()
    return {"untrusted_certificate_rejected": True, "retry_rejected": True,
            "navigation_after_tls_failure": True}


# Where systems keep the certificates TLS libraries trust: bundle files,
# OpenSSL directories and p11-kit trust sources. scripts/test-authority.sh
# covers the same list.
TRUST_LOCATIONS = (
    "/etc/ssl/certs", "/etc/ssl/cert.pem", "/etc/ssl/ca-bundle.pem",
    "/etc/ca-certificates/extracted/tls-ca-bundle.pem", "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/pki/tls/cert.pem", "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/var/lib/ca-certificates/ca-bundle.pem", "/etc/ca-certificates/trust-source",
    "/usr/share/ca-certificates/trust-source", "/etc/pki/ca-trust/source",
    "/usr/share/pki/ca-trust-source", "/etc/pki/trust", "/usr/share/pki/trust",
)


def trust_store_digest():
    """A digest of every file at the system trust locations."""
    digest = {}
    for location in TRUST_LOCATIONS:
        path = Path(location)
        if not path.exists():
            continue
        files = [path] if path.is_file() else sorted(p for p in path.rglob("*") if p.is_file())
        for file in files:
            try:
                digest[str(file)] = hashlib.sha256(file.read_bytes()).hexdigest()
            except OSError:
                digest[str(file)] = "unreadable"
    return digest


def trusted_authority(binary, directory, screenshots):
    """SEC-04.1: a page whose certificate comes from a disposable authority
    loads in the browser, and that authority is trusted nowhere else."""
    authority = directory / "authority"
    authority.mkdir(parents=True)

    def openssl(*args):
        subprocess.run(["openssl", *args], check=True, capture_output=True, cwd=authority)

    label = f"Disposable test authority {os.urandom(8).hex()}"
    openssl("req", "-x509", "-new", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
            "-nodes", "-days", "2", "-subj", f"/O=Bitter Browser tests/CN={label}",
            "-addext", "basicConstraints=critical,CA:TRUE",
            "-addext", "keyUsage=critical,keyCertSign,cRLSign",
            "-keyout", "authority.key", "-out", "authority.pem")
    (authority / "leaf.ext").write_text(
        "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\n"
        "extendedKeyUsage=serverAuth\nsubjectAltName=IP:127.0.0.1\n")
    openssl("genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256", "-out", "leaf.key")
    openssl("req", "-new", "-key", "leaf.key", "-subj", "/CN=127.0.0.1", "-out", "leaf.csr")
    openssl("x509", "-req", "-in", "leaf.csr", "-CA", "authority.pem", "-CAkey", "authority.key",
            "-set_serial", f"0x{os.urandom(8).hex()}", "-days", "1", "-extfile", "leaf.ext",
            "-out", "leaf.pem")

    def trusted_here():
        """Whether this process, outside the browser's namespace, trusts it."""
        return any(dict(field[0] for field in cert["subject"]).get("commonName") == label
                   for cert in ssl.create_default_context().get_ca_certs())

    before = trust_store_digest()
    assert before, "No system trust location was found"
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(authority / "leaf.pem", authority / "leaf.key")
    handshakes = Queue()

    class TlsFixture(ThreadingHTTPServer):
        def get_request(self):
            connection, address = super().get_request()
            try:
                connection.settimeout(3)
                secure = context.wrap_socket(connection, server_side=True)
            except OSError as error:
                connection.close()
                handshakes.put(error)
                raise
            handshakes.put(None)
            return secure, address

    script = Path(__file__).resolve().parent / "test-authority.sh"
    browser = Browser(binary, directory / "browser", screenshots,
                      prefix=[str(script), "--authority", str(authority), "--"])
    path = "/trusted-authority"
    with TlsFixture(("127.0.0.1", 0), Fixture) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        uri = f"https://127.0.0.1:{server.server_port}{path}"
        try:
            browser.start()
            browser.enter(uri)
            try:
                eventually(lambda: browser.matching_history(uri, "Trusted-Authority"),
                           "The page from the test authority did not load", timeout=20)
            except AssertionError:
                # A busy runner can lose the typed address (found on 2026-12-10).
                print("The trusted page did not load; entering the address again", flush=True)
                browser.enter(uri)
                eventually(lambda: browser.matching_history(uri, "Trusted-Authority"),
                           "The page from the test authority did not load", timeout=20)
            browser.frame("trusted-authority")
            assert Fixture.count(path) >= 1
        finally:
            browser.stop()
        # Outside the browser's namespace nothing trusts the authority: the
        # system's default context refuses the same server.
        while not handshakes.empty():
            handshakes.get_nowait()
        outside = HTTPSConnection("127.0.0.1", server.server_port, timeout=3,
                                  context=ssl.create_default_context())
        try:
            outside.request("GET", "/outside-the-namespace")
            raise AssertionError("The system trusts the disposable authority")
        except ssl.SSLCertVerificationError:
            pass
        finally:
            outside.close()
            server.shutdown()
        assert Fixture.count("/outside-the-namespace") == 0
    assert not trusted_here(), "The disposable authority is in the system trust store"
    assert trust_store_digest() == before, "A system trust location changed"
    return {"trusted_authority_page_loaded": True, "trust_stores_unchanged": True,
            "trust_locations": len(before)}


def dialogs_and_persistence(binary, directory, base, screenshots):
    """Save dialog, uploads, and zoom and download list after a restart."""
    browser = Browser(binary, directory, screenshots)
    config = directory / "config" / "bitter-browser"
    config.mkdir(parents=True)
    (config / "config.toml").write_text("version = 1\n\n[downloads]\nask_location = true\n")
    chosen = directory / "chosen" / "picked name.txt"
    chosen.parent.mkdir()
    try:
        browser.start()
        time.sleep(1)
        browser.enter(f"{base}/download")
        browser.dialog("Save File")
        browser.key("ctrl+a")
        browser.xdotool("type", "--clearmodifiers", "--delay", "10", str(chosen))
        browser.key("Return")
        eventually(lambda: chosen.exists() and chosen.read_bytes() == DOWNLOAD_BODY,
                   "The chosen destination was not used")
        assert not list(browser.downloads.glob("*")), "Ask mode also saved to the download directory"
        eventually(lambda: str(chosen) in (browser.inspect("downloads") or ""),
                   "The download list was not saved")

        # The file field is clicked once its page has loaded: before, on a
        # busy computer, the click found no field and no chooser opened.
        since = Fixture.event_mark()
        browser.enter(f"{base}/upload")
        eventually(lambda: Fixture.event("upload-page", since), "The upload page did not load")
        before = browser.windows()
        browser.click(300, 88)
        # A window that was open already, such as a popover of the address
        # bar, is not the chooser.
        chooser = browser.dialog(before=before)
        browser.choose_file(chooser, chosen)
        size = len(DOWNLOAD_BODY)
        eventually(lambda: f"picked name.txt|{size}|{size}" in Fixture.uploads,
                   f"The page did not receive the uploaded file: {Fixture.uploads}")
        check_form_submission(browser, base)

        since = Fixture.mark()
        browser.enter(f"{base}/probe")
        _, width, _ = eventually(lambda: Fixture.report(lambda r: r[1] > 0, since), "Probe did not load")
        since = Fixture.mark()
        browser.key("ctrl+plus")
        eventually(lambda: Fixture.report(lambda r: r[1] < width, since), "Zoom in failed")
        time.sleep(0.3)
        browser.stop()
        zoom = browser.document("zoom")
        assert zoom["sites"] == [["127.0.0.1", 1.1]], zoom

        since = Fixture.mark()
        browser.start()
        zoomed = eventually(lambda: Fixture.report(lambda r: r[1] > 0, since),
                            "Restored probe did not load")
        assert zoomed[1] < width, f"Zoom was not restored: {zoomed[1]} >= {width}"
        browser.key("ctrl+j")
        time.sleep(0.6)
        browser.frame("downloads-restored")
        browser.key("Escape")
    finally:
        browser.stop()
    return {"uploaded": True, "form_post_redirect": True, "restored_zoom_width": zoomed[1], "default_width": width}


def check_cancelled_address_draft(browser, uri):
    path = urllib.parse.urlsplit(uri).path
    requests = Fixture.count(path)
    browser.key("ctrl+l", "ctrl+a")
    # Internal addresses never show the suggestions popover.
    browser.xdotool("type", "--clearmodifiers", "--delay", "0", "bitter://history")
    browser.key("Escape", "Return")
    eventually(lambda: Fixture.count(path) == requests + 1,
               "Escape did not restore the current address without suggestions")


def page_boundaries(binary, directory, base, screenshots):
    """A page opened from a file and a page from the web try to read files
    outside their place and to load a page of the browser (SEC-01.2)."""
    browser = Browser(binary, directory, screenshots)
    documents = directory / "home" / "Documents"
    documents.mkdir()
    (documents / "secret.txt").write_text("SECRET-MARKER")
    (documents / "secret.js").write_text("self.leaked = 'SECRET-MARKER';")
    out = documents.as_uri() + "/"
    site = directory / "site"
    site.mkdir()
    (site / "page.html").write_text(
        '<!doctype html><title>Local page</title>'
        '<iframe id="browser-frame" src="bitter://history"></iframe>'
        f'<script>const OUT = {json.dumps(out)}, BASE = {json.dumps(base)}, NAME = "local-boundary";</script>'
        f'<script src="{out}secret.js"></script>' + BOUNDARY_SCRIPT)

    def result(name, since):
        value = eventually(lambda: Fixture.event(name, since), f"The page did not report {name}")
        return json.loads(value)

    try:
        browser.start()
        since = Fixture.event_mark()
        browser.enter((site / "page.html").as_uri())
        local = result("local-boundary", since)
        # A local page runs a script from any file, as in every browser, and
        # reads no file, not through `fetch` and not from a page of the browser.
        assert local == {"script": "SECRET-MARKER", "browser_frame": "readable:", "fetch_file": "error",
                         "fetch_system": "error", "fetch_browser": "error"}, local

        since = Fixture.event_mark()
        page = f"{base}/boundary?out={urllib.parse.quote(out, safe='')}"
        browser.enter(page)
        web = result("web-boundary", since)
        # A web page gets nothing of the file system at all.
        assert web == {"script": "undefined", "browser_frame": "readable:", "fetch_file": "error",
                       "fetch_system": "error", "fetch_browser": "error"}, web
        # Neither page opened a tab or moved the one it is in. On Wayland
        # each address has a tab of its own, after the first New Tab.
        def at_page(tabs):
            return len(tabs) == 3 and tabs[-1] == page if WAYLAND else tabs == [page]

        eventually(lambda: (session := browser.current()) and at_page(tab_paths(session, 0)),
                   f"The tab is not at the web page: {browser.current()}")
        return {"page_boundaries": {"local": local, "web": web}}
    finally:
        browser.stop()


def sandbox_refusal(binary, directory):
    """Where bubblewrap cannot make a sandbox, the browser says why and ends
    before it opens a profile or a page (SEC-01.6). A stand-in `bwrap` that
    refuses, first on the search path, is such a system to the browser's own
    check; WebKit's real one is untouched."""
    browser = Browser(binary, directory, None)
    tools = directory / "tools"
    tools.mkdir()
    refusing = tools / "bwrap"
    refusing.write_text("#!/bin/sh\necho 'bwrap: No permissions to create a new namespace' >&2\nexit 1\n")
    refusing.chmod(0o755)
    env = browser.env | {"PATH": f"{tools}{os.pathsep}{os.environ['PATH']}"}
    done = subprocess.run([binary, "--automation"], env=env, capture_output=True, text=True, timeout=30)
    assert done.returncode == 1, f"exit {done.returncode}\n{done.stderr}"
    assert "bitter-ui: Web pages cannot be confined on this system" in done.stderr, done.stderr
    assert "bwrap: No permissions to create a new namespace" in done.stderr, done.stderr
    # Nothing was opened: no profile list, no database, no engine data. (The
    # toolkit's own graphics cache is not the browser's.)
    left = sorted(str(path.relative_to(directory)) for path in directory.rglob("*")
                  if path.is_file() and path.relative_to(directory).parts[0] in ("config", "data", "home"))
    assert left == ["config/user-dirs.dirs"], left
    return {"sandbox_refusal_explained": True}


def wait_for_clipboard_owner():
    """WebKit dispatches copy before GTK takes ownership of the X11 clipboard."""
    display = XLIB.XOpenDisplay(None)
    assert display, "Cannot open the X display"
    try:
        clipboard = XLIB.XInternAtom(display, b"CLIPBOARD", False)
        eventually(lambda: XLIB.XGetSelectionOwner(display, clipboard),
                   "Copy did not reach the X11 clipboard")
    finally:
        XLIB.XCloseDisplay(display)


def compatibility(binary, directory, base):
    """Native media, clipboard and WebSocket checks on the private X display."""
    browser = Browser(binary, directory, None)
    since = Fixture.event_mark()

    def expect(name, value, timeout=20):
        eventually(lambda: Fixture.event(name, since) == value,
                   f"Missing {name}={value}", timeout=timeout)

    try:
        browser.start()
        browser.enter(f"{base}/compatibility")
        expect("compat-ready", "ready")
        expect("echo", "loopback")
        # Synchronize on the actual WebKit events across process boundaries.
        browser.click(330, 180)
        expect("focus", "source")
        browser.plain_key(ord("a"), CONTROL_L)
        expect("selection", "all")
        browser.plain_key(ord("c"), CONTROL_L)
        expect("copy", "source")
        wait_for_clipboard_owner()
        browser.click(330, 230)
        expect("focus", "destination")
        browser.plain_key(ord("v"), CONTROL_L)
        expect("paste", "clipboard-check")
        browser.click(270, 80)
        # On a fresh profile the first play can scan every GStreamer plugin.
        expect("movie", "seeked", timeout=60)
        expect("sound", "seeked")
        browser.click(270, 130)
        expect("media-full", "true")
        browser.key("Escape")
        expect("media-full", "false")
        return {"websocket_echo": True, "clipboard_round_trip": True,
                "media_seek": ["audio", "video"], "video_fullscreen": True}
    finally:
        browser.stop()


def web_platform(binary, directory, base, screenshots):
    """Pop-ups, permission prompts, the context menu, developer tools,
    content blocking and the site and privacy panels."""
    browser = Browser(binary, directory, screenshots)
    page = f"{base}/platform"
    # Page coordinates to window coordinates: sidebar and toolbar.
    left, top = 226, 59

    def event(name, since, expected=None, message=None):
        return eventually(
            lambda: (value := Fixture.event(name, since)) is not None
            and (expected is None or value == expected) and value,
            message or f"No {name} event{'' if expected is None else ' = ' + expected}: {Fixture.events[since:]}")

    def main_tabs():
        session = browser.current()
        return tab_paths(session, 0) if session else []

    try:
        browser.start()
        since = Fixture.event_mark()
        browser.enter(page)
        event("notification", since, "default")
        event("query", since, "prompt")
        # The built-in list hides `.adsbygoogle`; it compiles on first start.
        hidden = None
        for _ in range(20):
            since = Fixture.event_mark()
            hidden = event("ad", since)
            if hidden == "none":
                break
            time.sleep(0.5)
            browser.plain_key(F5)
        assert hidden == "none", f"Element hiding did not apply: display {hidden}"
        start_height = int(event("height", 0))
        start_width = int(event("width", 0))

        since = Fixture.event_mark()
        browser.click(left + 40, top + 25)
        event("opener", since, "true", "The pop-up did not keep window.opener")
        event("message", since, "fixture-user", "The opener did not accept the sign-in response")
        eventually(lambda: len(main_tabs()) == 2 and "popup-child" in main_tabs()[1],
                   f"The pop-up did not open as the next tab: {main_tabs()}")
        browser.frame("popup")
        eventually(lambda: main_tabs() == [page], f"window.close() did not close the pop-up: {main_tabs()}")

        since = Fixture.event_mark()
        browser.click(left + 40, top + 85)
        time.sleep(0.8)
        browser.frame("permission-bar")
        width, _ = browser.size()
        browser.click(width - 52, top + 25)
        event("requested", since, "granted", "Allowing notifications did not reach the page")
        eventually(lambda: '"notifications"' in (browser.inspect("site-settings") or ""),
                   "The notification answer was not remembered")
        saved = stored_answers(browser)
        assert saved == [{"origin": base, "permission": "notifications", "allowed": True}], saved

        since = Fixture.event_mark()
        browser.plain_key(F5)
        event("notification", since, "granted", "The remembered answer was not given to the page")
        event("query", since, "granted", "navigator.permissions did not report the answer")

        # Same host, different port. The origin boundary includes the port.
        with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as other:
            threading.Thread(target=other.serve_forever, daemon=True).start()
            second_origin = f"http://127.0.0.1:{other.server_port}"
            try:
                since = Fixture.event_mark()
                browser.enter(f"{second_origin}/platform")
                event("notification", since, "default")
                event("query", since, "prompt", "The first origin's grant leaked across ports")

                browser.click(left + 40, top + 85)
                time.sleep(0.8)
                browser.frame("notification-denial")
                browser.click(width - 125, top + 25)
                event("requested", since, "denied", "Blocking notifications did not reach the page")
                expected = [
                    {"origin": base, "permission": "notifications", "allowed": True},
                    {"origin": second_origin, "permission": "notifications", "allowed": False},
                ]
                eventually(
                    lambda: sorted(stored_answers(browser), key=lambda item: item["origin"])
                    == sorted(expected, key=lambda item: item["origin"]),
                    "The two origin decisions were not stored independently",
                )

                since = Fixture.event_mark()
                browser.plain_key(F5)
                event("notification", since, "denied", "The denial did not survive reload")
                event("query", since, "denied")
            finally:
                other.shutdown()

        since = Fixture.event_mark()
        browser.enter(page)
        event("notification", since, "granted", "Denying the second origin changed the first grant")
        event("query", since, "granted")

        browser.xdotool("mousemove", "--window", browser.window, str(left + 50), str(top + 140))
        time.sleep(0.5)
        browser.frame("link-status")
        browser.xdotool("click", "3")
        time.sleep(0.8)
        browser.frame("context-menu")
        # The menu opens at the pointer; the second item opens a new tab.
        browser.click(left + 150, top + 140 + 56)
        eventually(lambda: len(main_tabs()) == 2 and main_tabs()[1].endswith("/linked")
                   and browser.current()["workspaces"][0]["selected"] == 1,
                   f"Open Link in New Tab did not open a tab: {browser.current()}")
        browser.key("ctrl+w")
        eventually(lambda: main_tabs() == [page], f"Could not close the linked tab: {main_tabs()}")

        # The inspector docks in the tab, under the page, at 38% of it.
        since = Fixture.event_mark()
        browser.plain_key(F12)
        eventually(lambda: (value := Fixture.event("height", since)) and int(value) < start_height * 0.7,
                   "F12 did not dock Bitter DevTools under the page")
        time.sleep(1)
        browser.frame("devtools")
        # The palette moves it beside the page.
        since = Fixture.event_mark()
        browser.key("ctrl+k")
        time.sleep(0.5)
        browser.xdotool("type", "--clearmodifiers", "--delay", "0", "Move Inspector")
        time.sleep(0.4)
        browser.key("Return")
        eventually(lambda: (value := Fixture.event("width", since)) and int(value) < start_width * 0.7
                   and int(Fixture.event("height", 0)) == start_height,
                   "The inspector did not move beside the page")
        browser.frame("devtools-side")
        # Back under the page, so the next run starts the same way.
        browser.key("ctrl+k")
        time.sleep(0.5)
        browser.xdotool("type", "--clearmodifiers", "--delay", "0", "Move Inspector")
        time.sleep(0.4)
        browser.key("Return")
        eventually(lambda: int(Fixture.event("width", 0)) == start_width,
                   "The inspector did not move back under the page")
        since = Fixture.event_mark()
        browser.plain_key(F12)
        eventually(lambda: (value := Fixture.event("height", since)) and int(value) == start_height,
                   "F12 did not close Bitter DevTools")

        browser.click(406, 29)
        time.sleep(0.6)
        browser.frame("site-info")
        browser.key("Escape")
        since = Fixture.event_mark()
        browser.plain_key(F5)
        event("cookie", since, "kept", "The page cookie was not stored")
        eventually(lambda: browser.matching_history(page, "Platform"),
                   "The page was not in the history")
        browser.key("ctrl+shift+Delete")
        time.sleep(0.6)
        browser.frame("clear-data")
        width, height = browser.size()
        cleared = browser.log.read_text().count("Browsing data cleared")
        # "Clear Data", the dialog's right-hand button.
        browser.click(width // 2 + 98, height // 2 + 137)
        eventually(lambda: not browser.matching_history(page, "Platform"),
                   "Clearing did not remove the history entry")
        # The history goes at once; cookies and site data go in the
        # network process, after a few round trips to it. A reload before
        # they are gone still sees the cookie (a fixed half second was too
        # short on a loaded CI runner on 2026-12-15): wait until the
        # browser says the clearing finished.
        eventually(lambda: browser.log.read_text().count("Browsing data cleared") > cleared,
                   "Clearing site data did not finish")
        since = Fixture.event_mark()
        browser.plain_key(F5)
        event("cookie", since, "none", "Clearing did not remove the site's cookie")
        browser.key("ctrl+k")
        browser.xdotool("type", "--clearmodifiers", "--delay", "0", "site permissions")
        time.sleep(0.3)
        browser.key("Return")
        time.sleep(0.8)
        browser.frame("site-permissions")
        browser.key("Escape")
    finally:
        browser.stop()
    return {"popup_opener": True, "notification_remembered": True, "context_menu_tab": True,
            "notification_denied": True, "notification_origin_isolation": True,
            "devtools": True, "element_hiding": True, "cleared_history_and_cookies": True}


def network_blocking(binary, directory, base, screenshots):
    """Use a cached list and two loopback hostnames to exercise WebKit filtering."""
    browser = Browser(binary, directory, screenshots)
    lists = browser.profile / "filter-lists"
    lists.mkdir()
    (lists / "easylist.txt").write_text("[Adblock Plus 2.0]\n/filter-probe.png$image\n")
    page = f"{base}/blocking-probe"
    other_page = f"{base.replace('127.0.0.1', 'localhost')}/blocking-probe"

    def result(since, host, expected=None):
        return eventually(
            lambda: (value := Fixture.event("network-filter", since))
            and value.startswith(f"{host}:") and (expected is None or value == f"{host}:{expected}") and value,
            f"No matching filter result for {host}: {expected}",
        )

    def filter_requests():
        with Fixture.lock:
            return sum(count for path, count in Fixture.paths.items() if path.startswith("/filter-probe.png?"))

    def switch_blocking(name, exceptions):
        # The site panel opens under the address icon. Its first row is
        # the blocking switch, before any stored permission decisions.
        # Right after a load the panel can still be opening when the
        # click comes; the click is repeated only when nothing changed,
        # so the switch is never turned twice.
        changed = lambda: (browser.document("site-settings") or {}).get("unblocked") == exceptions
        for attempt in range(3):
            browser.click(406, 29)
            time.sleep(0.25 + 0.5 * attempt)
            browser.frame(name if attempt == 0 else f"{name}-{attempt}")
            browser.click(632, 165)
            try:
                eventually(changed, f"Site exception did not change to {exceptions}", timeout=6)
                break
            except AssertionError:
                if attempt == 2:
                    raise
                browser.key("Escape")
                time.sleep(0.5)
                if changed():
                    return
        browser.key("Escape")

    try:
        browser.start()
        since = Fixture.event_mark()
        count = filter_requests()
        browser.enter(page)
        for _ in range(12):
            if result(since, "127.0.0.1") == "127.0.0.1:loaded,blocked":
                assert filter_requests() == count
                break
            time.sleep(0.25)
            since = Fixture.event_mark()
            count = filter_requests()
            browser.plain_key(F5)
        else:
            raise AssertionError("The cached list did not block the test image")

        since = Fixture.event_mark()
        count = filter_requests()
        switch_blocking("blocking-enabled", ["127.0.0.1"])
        result(since, "127.0.0.1", "loaded,loaded")
        assert filter_requests() == count + 1

        since = Fixture.event_mark()
        count = filter_requests()
        browser.enter(other_page)
        result(since, "localhost", "loaded,blocked")
        assert filter_requests() == count, "The exception leaked to a different host"

        since = Fixture.event_mark()
        browser.enter(page)
        result(since, "127.0.0.1", "loaded,loaded")
        since = Fixture.event_mark()
        count = filter_requests()
        switch_blocking("blocking-exception", [])
        result(since, "127.0.0.1", "loaded,blocked")
        assert filter_requests() == count
    finally:
        browser.stop()
    return {"network_filter": True, "site_blocking_exception": True, "site_exception_revoked": True}


def window_geometry(binary, directory):
    browser = Browser(binary, directory, None)
    keyfile = directory / "config" / "glib-2.0" / "settings" / "keyfile"
    try:
        browser.start()
        default = browser.size()
        browser.xdotool("windowsize", browser.window, "980", "690")
        eventually(lambda: browser.size() == (980, 690), "The window did not resize")
        time.sleep(0.3)
        browser.stop()
        saved = keyfile.read_text()
        assert "is-maximized=false" in saved, saved
        width = int(re.search(r"window-width=(\d+)", saved)[1])
        height = int(re.search(r"window-height=(\d+)", saved)[1])
        assert abs(width - 980) <= 40 and abs(height - 690) <= 40, saved
        browser.start()
        restored = browser.size()
        assert restored != default and abs(restored[0] - 980) <= 40, (default, restored)
    finally:
        browser.stop()
    return {"default_size": default, "restored_size": restored}


def check_last_tab_lifecycle(browser, uri):
    """Closing the last tab affects only its workspace and is reversible."""
    before = eventually(
        lambda: (saved := browser.current()) and saved["workspace"] == "second"
        and tab_paths(saved, 1) == [uri] and saved,
        "The session did not save the second workspace's current page",
    )
    main_tabs = tab_paths(before, 0)
    main_selected = before["workspaces"][0]["selected"]

    def second_workspace(paths, selected):
        saved = browser.current()
        if not saved or saved["workspace"] != "second":
            return False
        assert tab_paths(saved, 0) == main_tabs, "Closing a tab changed the other workspace"
        assert saved["workspaces"][0]["selected"] == main_selected
        return tab_paths(saved, 1) == paths and saved["workspaces"][1]["selected"] == selected

    home = "bitter://newtab"
    browser.key("ctrl+w")
    eventually(lambda: second_workspace([home], 0), "The last tab was not replaced with a new tab")
    path = urllib.parse.urlsplit(uri).path
    requests = Fixture.count(path)
    browser.key("ctrl+shift+t")
    eventually(lambda: second_workspace([uri, home], 0), "The closed tab was not reopened in place")
    eventually(lambda: Fixture.count(path) == requests + 1, "The reopened tab did not load")
    browser.key("ctrl+Page_Down")
    eventually(lambda: second_workspace([uri, home], 1), "The replacement tab was not selectable")
    browser.key("ctrl+w")
    eventually(lambda: second_workspace([uri], 0), "The reopened tab was not kept selected")


def benchmark(binary, directory, base, samples):
    runs = []
    for count in (0, 50, 100):
        for run in range(samples):
            browser = Browser(binary, directory / f"bench-{count}-{run}", None)
            if count:
                tabs = [{"uri": f"{base}/bench-{index}", "title": f"Page {index}"} for index in range(count)]
                browser.session.write_text(json.dumps({
                    "version": 1, "session": {"workspace": "main", "workspaces": [
                        {"tabs": tabs, "selected": 0}, {"tabs": [], "selected": 0},
                    ]},
                }))
            before = [Fixture.count(f"/bench-{index}") for index in range(count)]
            try:
                elapsed = browser.start()
                if count:
                    eventually(lambda: Fixture.count("/bench-0") > before[0], "Selected saved tab did not load")
                time.sleep(0.4)
                after = [Fixture.count(f"/bench-{index}") for index in range(count)]
                assert sum(a - b for a, b in zip(after, before)) == int(count > 0)
                rss = re.search(r"^VmRSS:\s+(\d+)", Path(f"/proc/{browser.process.pid}/status").read_text(), re.M)
                runs.append({"saved_tabs": count, "window_ms": round(elapsed * 1000), "browser_rss_kib": int(rss[1]),
                             "restored_page_requests": sum(a - b for a, b in zip(after, before))})
            finally:
                browser.stop()
    return runs


def engine_versions(browser):
    """The versions of the browser and its libraries, recorded with each run."""
    info = subprocess.run([*browser.program, "--debug-info"], env=browser.env, capture_output=True,
                          text=True, timeout=10)
    assert info.returncode == 0, info
    assert len(info.stdout.splitlines()) == 4, "Unexpected diagnostic fields"
    versions = dict(line.rsplit(" ", 1) for line in info.stdout.splitlines())
    assert list(versions) == ["Bitter Browser", "WebKitGTK", "GTK", "libadwaita"], versions
    assert all(re.fullmatch(r"\d+\.\d+\.\d+", version) for version in versions.values()), versions
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write("### Smoke test versions\n\n| Component | Version |\n| --- | --- |\n")
            out.writelines(f"| {name} | {version} |\n" for name, version in versions.items())
    return versions


def x11_only(step, reason, run):
    """Run a scenario that needs real input, or skip it on Wayland."""
    return skipped_on_wayland(step, reason) if WAYLAND else run()


def installed_flatpak(screenshots):
    """The scenarios that run against the installed Flatpak."""
    for program in ("flatpak", "xdotool", "gapplication"):
        if not shutil.which(program):
            raise SystemExit(f"{program} is required")
    assert os.environ.get("DBUS_SESSION_BUS_ADDRESS"), "Use scripts/headless-session.sh"
    fixture = ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    threading.Thread(target=fixture.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{fixture.server_port}"
    with tempfile.TemporaryDirectory(prefix="bitter-daily-", ignore_cleanup_errors=True) as root:
        directory = Path(root)
        try:
            print(json.dumps({"engine": engine_versions(Browser(None, directory / "versions", None))}), flush=True)
            print(json.dumps(agent_automation(None, directory / "agent", base, flatpak_run("bitter-cli"))), flush=True)
            print(json.dumps(private_browsing(None, directory / "private", base, screenshots)), flush=True)
            print(json.dumps(data_on_disk(None, directory / "disk", base, screenshots)), flush=True)
            print(json.dumps(portal_file_chooser(None, directory / "portal", base, screenshots)), flush=True)
            print(json.dumps(portal_downloads(None, directory / "saved", base, screenshots)), flush=True)
            print(json.dumps(proxy_modes(None, directory / "proxy", base, screenshots)), flush=True)
            print(json.dumps(system_proxy(None, directory / "system-proxy", base, screenshots)), flush=True)
        except Exception:
            print("HTTP requests:", dict(Fixture.paths), flush=True)
            for log in directory.glob("*/browser.log"):
                print(log.read_text(), flush=True)
            raise
        finally:
            fixture.shutdown()
            fixture.server_close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", type=lambda value: str(Path(value).resolve()))
    parser.add_argument("--flatpak", metavar="APP_ID", nargs="?", const=APP_ID,
                        help="drive the installed Flatpak instead of BINARY, with the scenarios "
                        f"that hold there (default {APP_ID})")
    parser.add_argument("--launcher", type=Path, help="also test handoff through an installed bitter-cli")
    parser.add_argument("--screenshots", type=Path)
    parser.add_argument("--benchmark-samples", type=int, default=0)
    args = parser.parse_args()
    if bool(args.binary) == bool(args.flatpak):
        parser.error("give BINARY or --flatpak, not both")
    if args.flatpak:
        global FLATPAK
        FLATPAK = args.flatpak
        if args.screenshots:
            args.screenshots.mkdir(parents=True, exist_ok=True)
        return installed_flatpak(args.screenshots)
    launcher = args.launcher.resolve() if args.launcher else None
    if launcher and (not launcher.is_file() or not os.access(launcher, os.X_OK)):
        parser.error("--launcher must be an executable file")
    if args.screenshots:
        args.screenshots.mkdir(parents=True, exist_ok=True)
    if WAYLAND:
        if not shutil.which("gdbus"):
            parser.error("gdbus is required on Wayland")
    elif not shutil.which("xdotool"):
        parser.error("xdotool is required")
    if not shutil.which("openssl"):
        parser.error("openssl is required")
    assert (os.environ.get("DISPLAY") or WAYLAND) and os.environ.get("DBUS_SESSION_BUS_ADDRESS"), \
        "Use scripts/headless-session.sh"
    if not shutil.which("gapplication"):
        parser.error("gapplication is required")

    fixture = ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    threading.Thread(target=fixture.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{fixture.server_port}"
    # A browser that was told to stop can still be writing its graphics
    # cache when the directory is removed: that must not fail a run whose
    # checks all passed.
    with tempfile.TemporaryDirectory(prefix="bitter-daily-", ignore_cleanup_errors=True) as root:
        directory = Path(root)
        browser = Browser(args.binary, directory / "flow", args.screenshots)
        try:
            print(json.dumps({"engine": engine_versions(browser)}), flush=True)
            print(json.dumps(x11_only(
                "compatibility", "clipboard and fullscreen require real input",
                lambda: compatibility(args.binary, directory / "compatibility", base))), flush=True)
            print(json.dumps(x11_only(
                "run_flow", "the daily flow types into the address bar, pages and dialogs, and clicks",
                lambda: run_flow(browser, base, launcher))), flush=True)
            print(json.dumps(x11_only(
                "window_geometry", "the window is resized with xdotool, and Weston's kiosk shell "
                "gives every window the whole screen",
                lambda: window_geometry(args.binary, directory / "geometry"))), flush=True)
            tls_browser = Browser(args.binary, directory / "tls", args.screenshots)
            print(json.dumps(untrusted_certificate(tls_browser, base, directory)), flush=True)
            print(json.dumps(trusted_authority(args.binary, directory / "authority",
                                               args.screenshots)), flush=True)
            print(json.dumps(x11_only(
                "dialogs_and_persistence", "file choosers and dialogs are answered with typed paths and keys",
                lambda: dialogs_and_persistence(args.binary, directory / "dialogs", base,
                                                args.screenshots))), flush=True)
            print(json.dumps(x11_only(
                "web_platform", "pop-ups, permission prompts, context menus and Bitter DevTools "
                "are used with clicks and keys",
                lambda: web_platform(args.binary, directory / "platform", base,
                                     args.screenshots))), flush=True)
            print(json.dumps(x11_only(
                "network_blocking", "the site exception is switched with clicks in the site panel",
                lambda: network_blocking(args.binary, directory / "blocking", base,
                                         args.screenshots))), flush=True)
            print(json.dumps(page_boundaries(args.binary, directory / "boundaries", base,
                                             args.screenshots)), flush=True)
            print(json.dumps(sandbox_refusal(args.binary, directory / "refusal")), flush=True)
            print(json.dumps(x11_only(
                "private_browsing", "a private tab's address is typed in its address bar: "
                "no action opens an address in a private tab",
                lambda: private_browsing(args.binary, directory / "private", base,
                                         args.screenshots))), flush=True)
            print(json.dumps(sidebar_organization(args.binary, directory / "organize", base,
                                                  args.screenshots)), flush=True)
            print(json.dumps(split_view(args.binary, directory / "split", base,
                                        args.screenshots)), flush=True)
            print(json.dumps(system_proxy(args.binary, directory / "system-proxy", base,
                                          args.screenshots)), flush=True)
            cli = launcher or Path(args.binary).with_name("bitter-cli")
            print(json.dumps(agent_automation(args.binary, directory / "agent", base,
                                              cli if Path(cli).is_file() else None)), flush=True)
            if Path(cli).is_file():
                print(json.dumps(x11_only(
                    "attached_window", "a person allows control of their window with keys in that window, "
                    "on purpose: no program can answer for them",
                    lambda: attached_window(args.binary, directory / "attach", base, cli))), flush=True)
            if args.benchmark_samples:
                print(json.dumps(benchmark(args.binary, directory, base, args.benchmark_samples), indent=2))
            assert not browser.log.exists() or "panicked" not in browser.log.read_text(), \
                browser.log.read_text()
            if WAYLAND:
                print(json.dumps({"skipped_on_wayland": len(SKIPPED_ON_WAYLAND),
                                  "steps": SKIPPED_ON_WAYLAND}), flush=True)
                print(f"{len(SKIPPED_ON_WAYLAND)} steps were skipped on Wayland; "
                      "each needs real input, which Weston's headless backend has no seat for.", flush=True)
        except Exception:
            print("Last snapshot:", browser.current(), flush=True)
            print("HTTP requests:", dict(Fixture.paths), flush=True)
            print("Probe reports:", Fixture.reports, flush=True)
            if browser.log.exists():
                print(browser.log.read_text(), flush=True)
            raise
        finally:
            browser.stop()
            fixture.shutdown()
            fixture.server_close()


if __name__ == "__main__":
    main()
