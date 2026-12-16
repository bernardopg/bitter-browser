#!/usr/bin/env python3
"""Observe the sandbox of a running Bitter Browser from outside (SEC-01).

    scripts/headless-session.sh [--wayland | --broadway] -- \
        python3 scripts/sandbox-probe.py BINARY
        [--label TEXT] [--json FILE] [--timeout SECONDS]
    python3 scripts/sandbox-probe.py --summarize REPORT.json
    python3 scripts/sandbox-probe.py --self-test

The probe starts BINARY on a loopback page with a profile of its own, finds
the helper processes WebKit started and reads from /proc what confines each
of them. It never looks inside a page and never changes the browser.

WebKitGTK starts every web process through bubblewrap: new user, mount, PID
and network namespaces, a seccomp filter, no new privileges, a file system
without the home directory, and a filtering proxy in front of the session
bus. Each of these is a layer the probe checks on every web process. The
network process is not confined by WebKitGTK; the probe reports that and
does not fail on it. See docs/sandbox.md for what each layer protects.

The display is the session's: X11 (Xvfb) by default, a Wayland compositor
with --wayland, GTK's Broadway daemon with --broadway. The report says
which one the browser used and whether a web process can reach its socket.

Exit status: 0 every layer is present, 1 a layer is missing (or cannot be
shown), 2 the probe could not run.
"""
import argparse
import json
import os
import platform
import pwd
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

APP_ID = "br.com.bebitterbebetter.browser.Bitter"
REPOSITORY = Path(__file__).resolve().parent.parent
NAMESPACES = ("user", "mnt", "pid", "net", "ipc", "uts", "cgroup")

# The layers every web process must have, in the order they are reported.
# Each entry: name, what it means for a person reading the report.
LAYERS = (
    ("bubblewrap", "started through bwrap"),
    ("user_namespace", "a user namespace of its own"),
    ("mount_namespace", "a mount namespace of its own"),
    ("pid_namespace", "a PID namespace of its own"),
    ("network_namespace", "a network namespace of its own (no network)"),
    ("seccomp_filter", "a seccomp filter"),
    ("no_new_privileges", "no new privileges"),
    ("home_hidden", "the home directory is not in its file system"),
    ("profile_hidden", "the profile's databases are not in its file system"),
    ("session_bus_proxied", "the session bus is reached through a proxy only"),
)


# --- reading /proc ---------------------------------------------------------

def read(path):
    try:
        return Path(path).read_bytes().decode(errors="replace")
    except OSError:
        return None


def children(pid):
    found = []
    try:
        tasks = os.listdir(f"/proc/{pid}/task")
    except OSError:
        return found
    for task in tasks:
        found += [int(word) for word in (read(f"/proc/{pid}/task/{task}/children") or "").split()]
    return found


def executable(pid):
    try:
        return os.path.basename(os.readlink(f"/proc/{pid}/exe")).removesuffix(" (deleted)")
    except OSError:
        words = (read(f"/proc/{pid}/cmdline") or "").split("\0")
        return os.path.basename(words[0]) if words and words[0] else "?"


def status_fields(pid):
    fields = {}
    for line in (read(f"/proc/{pid}/status") or "").splitlines():
        name, _, value = line.partition(":")
        fields[name] = value.strip()
    return fields


def namespaces(pid):
    found = {}
    for name in NAMESPACES:
        try:
            found[name] = os.readlink(f"/proc/{pid}/ns/{name}")
        except OSError:
            found[name] = None
    return found


def environment(pid):
    text = read(f"/proc/{pid}/environ")
    if text is None:
        return None
    return dict(entry.split("=", 1) for entry in text.split("\0") if "=" in entry)


def mounts(pid):
    """Mount points of the process's mount namespace, or None."""
    text = read(f"/proc/{pid}/mountinfo")
    if text is None:
        return None
    found = []
    for line in text.splitlines():
        fields = line.split()
        if len(fields) > 5:
            found.append({"point": fields[4].replace("\\040", " "),
                          "writable": "rw" in fields[5].split(",")})
    return found


def visible(pid, path, mount_points):
    """Whether `path` exists in the file system the process sees.

    /proc/PID/root shows that file system exactly. Where the kernel refuses
    it (a stricter ptrace policy), the mount table decides: under
    bubblewrap the root is an empty tmpfs, so a path exists only below one
    of the mounts. None means neither could be read.
    """
    try:
        os.stat(f"/proc/{pid}/root/.")
        return os.path.lexists(f"/proc/{pid}/root{path}")
    except OSError:
        pass
    if mount_points is None:
        return None
    path = os.path.normpath(path)
    for mount in mount_points:
        point = os.path.normpath(mount["point"])
        if point != "/" and (path == point or path.startswith(point + "/")):
            return True
    return False


def bus_path(address):
    """The socket path of a D-Bus address, or the address when it has none."""
    for part in (address or "").split(";")[0].removeprefix("unix:").split(","):
        key, _, value = part.partition("=")
        if key == "path":
            return value
    return address or None


def display_socket(env, runtime):
    """The socket of the display GDK will use, as (backend, path).

    `runtime` is the runtime directory the browser gets. A display that is
    not on a socket path (an X server on TCP) gives None for the path.
    """
    available = {"wayland": bool(env.get("WAYLAND_DISPLAY")), "x11": bool(env.get("DISPLAY")),
                 "broadway": bool(env.get("BROADWAY_DISPLAY"))}
    # GDK takes the first backend of the list that has a display to open.
    wanted = [name for name in env.get("GDK_BACKEND", "").split(",") if name] or ["wayland", "x11"]
    backend = next((name for name in wanted if available.get(name)), wanted[0])
    path = None
    if backend == "wayland" and env.get("WAYLAND_DISPLAY"):
        path = os.path.join(runtime, env["WAYLAND_DISPLAY"])
    elif backend == "x11" and env.get("DISPLAY", "").startswith(":"):
        path = "/tmp/.X11-unix/X" + env["DISPLAY"][1:].split(".")[0]
    elif backend == "broadway":
        number = (env.get("BROADWAY_DISPLAY") or ":0").removeprefix(":")
        if number.isdigit():
            path = os.path.join(runtime, f"broadway{int(number) + 1}.socket")
    return backend, path


def link_display(env, outer, runtime):
    """Make the session's display reachable from the browser's own runtime
    directory.

    The browser gets a runtime directory of its own, but Wayland and
    Broadway name their sockets relative to the runtime directory of the
    session. A link with the same name keeps the browser's environment as
    a desktop session has it, so WebKit binds the socket into the sandbox
    as it would there.
    """
    if not outer:
        return
    backend, path = display_socket(env, runtime)
    # An absolute WAYLAND_DISPLAY is not below `runtime` and needs nothing.
    if backend in ("wayland", "broadway") and path and os.path.dirname(path) == runtime:
        source = os.path.join(outer, os.path.basename(path))
        if os.path.exists(source) and not os.path.lexists(path):
            os.symlink(source, path)


def snapshot(pid, secrets):
    """Everything the checks need about one process, as plain data."""
    status = status_fields(pid)
    mount_points = mounts(pid)
    env = environment(pid)
    return {
        "pid": pid,
        "exe": executable(pid),
        "seccomp": status.get("Seccomp"),
        "no_new_privs": status.get("NoNewPrivs"),
        "namespaces": namespaces(pid),
        "bus": None if env is None else env.get("DBUS_SESSION_BUS_ADDRESS"),
        "sees": {name: visible(pid, path, mount_points) for name, path in secrets.items() if path},
        "writable": sorted({m["point"] for m in mount_points or [] if m["writable"]
                            and not m["point"].startswith(("/dev", "/proc", "/sys"))}),
        "devices": sorted({m["point"] for m in mount_points or []
                           if m["point"].startswith("/dev/") and m["point"].count("/") == 2
                           and m["point"] not in ("/dev/null", "/dev/zero", "/dev/full", "/dev/random",
                                                  "/dev/urandom", "/dev/tty", "/dev/pts", "/dev/shm")}),
    }


def process_tree(root, secrets):
    """The browser and its descendants, each with the executables above it."""
    tree = []

    def walk(pid, above):
        entry = snapshot(pid, secrets)
        entry["above"] = above
        tree.append(entry)
        for child in children(pid):
            walk(child, above + [entry["exe"]])

    walk(root, [])
    return tree


# --- the checks ------------------------------------------------------------

def check_web_process(web, browser):
    """One result per layer: True, False, or None when it could not be read."""
    own = web["namespaces"]
    shared = browser["namespaces"]

    def separate(name):
        if own.get(name) is None or shared.get(name) is None:
            return None
        return own[name] != shared[name]

    def hidden(*names):
        seen = [web["sees"].get(name) for name in names]
        if any(value is None for value in seen):
            return None
        return not any(seen)

    def proxied():
        if web["bus"] is None or web["sees"].get("session_bus") is None:
            return None
        if not browser["bus"]:
            # No session bus to protect: nothing a web process could reach.
            return True
        return web["bus"] != browser["bus"] and not web["sees"]["session_bus"]

    return {
        "bubblewrap": "bwrap" in web["above"],
        "user_namespace": separate("user"),
        "mount_namespace": separate("mnt"),
        "pid_namespace": separate("pid"),
        "network_namespace": separate("net"),
        "seccomp_filter": None if web["seccomp"] is None else web["seccomp"] == "2",
        "no_new_privileges": None if web["no_new_privs"] is None else web["no_new_privs"] == "1",
        "home_hidden": hidden("home", "canary"),
        "profile_hidden": hidden("profile"),
        "session_bus_proxied": proxied(),
    }


def evaluate(tree):
    """The report for a process tree; `tree[0]` is the browser."""
    browser = tree[0]
    web = [entry for entry in tree if entry["exe"] == "WebKitWebProcess"]
    report = {"web_processes": [], "other_processes": [], "problems": []}
    for entry in web:
        layers = check_web_process(entry, browser)
        report["web_processes"].append({
            "pid": entry["pid"], "layers": layers,
            "writable": entry["writable"], "devices": entry["devices"],
            # Not a layer: the display a page is drawn for. Under X11 a
            # client can read the input of the others.
            "display_socket": entry["sees"].get("display"),
        })
        for name, _ in LAYERS:
            if layers[name] is False:
                report["problems"].append(f"web process {entry['pid']}: missing {name}")
            elif layers[name] is None:
                report["problems"].append(f"web process {entry['pid']}: {name} could not be read")
    for entry in tree[1:]:
        if entry["exe"] in ("WebKitWebProcess", "bwrap"):
            continue
        confined = (entry["namespaces"].get("mnt") != browser["namespaces"].get("mnt")
                    and entry["seccomp"] == "2")
        report["other_processes"].append({"pid": entry["pid"], "exe": entry["exe"], "confined": confined})
    if not web:
        report["problems"].append("no web process was started")
    report["passed"] = not report["problems"]
    return report


# --- running the browser ---------------------------------------------------

class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"<!doctype html><title>Sandbox probe</title><p>Sandbox probe</p>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


def tool_version(*command):
    try:
        done = subprocess.run(command, text=True, capture_output=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return None
    lines = (done.stdout or done.stderr).strip().splitlines()
    return lines[0] if done.returncode == 0 and lines else None


def host_facts(binary, env):
    facts = {"architecture": platform.machine(), "kernel": platform.release()}
    for line in (read("/etc/os-release") or "").splitlines():
        if line.startswith("PRETTY_NAME="):
            facts["system"] = line.split("=", 1)[1].strip('"')
    facts["container"] = os.path.exists("/.dockerenv") or os.path.exists("/run/.containerenv")
    for name, path in (("unprivileged_userns_clone", "/proc/sys/kernel/unprivileged_userns_clone"),
                       ("max_user_namespaces", "/proc/sys/user/max_user_namespaces"),
                       ("apparmor_restrict_unprivileged_userns",
                        "/proc/sys/kernel/apparmor_restrict_unprivileged_userns"),
                       ("ptrace_scope", "/proc/sys/kernel/yama/ptrace_scope")):
        value = read(path)
        if value is not None:
            facts[name] = value.strip()
    facts["display"], facts["display_socket"] = display_socket(env, env.get("XDG_RUNTIME_DIR", ""))
    if facts["display"] == "wayland":
        facts["compositor"] = tool_version(os.environ.get("BITTER_WESTON") or "weston", "--version")
    try:
        info = subprocess.run([binary, "--debug-info"], env=env, text=True, capture_output=True, timeout=30)
        facts["browser"] = [line for line in info.stdout.splitlines() if line.strip()]
    except (OSError, subprocess.TimeoutExpired):
        facts["browser"] = []
    if not any("bubblewrap" in line for line in facts["browser"]):
        facts["bubblewrap"] = tool_version("bwrap", "--version")
    facts["xdg-dbus-proxy"] = tool_version("xdg-dbus-proxy", "--version")
    return facts


def probe(binary, timeout):
    """Start the browser, wait for its web processes and report on them."""
    server = ThreadingHTTPServer(("127.0.0.1", 0), Page)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    directory = Path(tempfile.mkdtemp(prefix="bitter-sandbox-probe."))
    outer_runtime = os.environ.get("XDG_RUNTIME_DIR")
    env = os.environ | {
        "HOME": str(directory / "home"),
        "XDG_CONFIG_HOME": str(directory / "config"),
        "XDG_DATA_HOME": str(directory / "data"),
        "XDG_CACHE_HOME": str(directory / "cache"),
        "XDG_RUNTIME_DIR": str(directory / "runtime"),
        "GSK_RENDERER": "cairo",
        "GTK_A11Y": "none",
        "GSETTINGS_BACKEND": "keyfile",
        "BITTER_OFFLINE_FILTER_LISTS": "1",
        "BITTER_BROWSER_KEY_STORAGE": "file",
    }
    env.setdefault("GDK_BACKEND", "x11")
    for name in ("home", "config", "data", "cache", "runtime"):
        (directory / name).mkdir(mode=0o700)
    link_display(env, outer_runtime, env["XDG_RUNTIME_DIR"])
    # A build from this checkout has no installed settings schema.
    schemas = REPOSITORY / "crates/bitter-ui/data"
    if not Path(binary).resolve().is_relative_to("/usr") and schemas.is_dir() \
            and shutil.which("glib-compile-schemas"):
        (directory / "schemas").mkdir()
        subprocess.run(["glib-compile-schemas", "--targetdir", str(directory / "schemas"), str(schemas)],
                       check=True)
        env["GSETTINGS_SCHEMA_DIR"] = str(directory / "schemas")
    canary = directory / "home" / "canary.txt"
    canary.write_text("Nothing a web page may read.\n")
    secrets = {
        "home": pwd.getpwuid(os.getuid()).pw_dir,
        "canary": str(canary),
        "profile": str(directory / "data" / "bitter-browser"),
        "session_bus": bus_path(env.get("DBUS_SESSION_BUS_ADDRESS")) or "/nonexistent",
        "display": display_socket(env, env["XDG_RUNTIME_DIR"])[1],
    }
    log = directory / "browser.log"
    report = {"host": host_facts(binary, env)}
    with log.open("wb") as output:
        process = subprocess.Popen([binary, f"http://127.0.0.1:{server.server_port}/"],
                                   env=env, stdout=output, stderr=output)
    try:
        deadline = time.monotonic() + timeout
        tree, steady = [], 0
        while time.monotonic() < deadline and process.poll() is None:
            time.sleep(0.5)
            tree = process_tree(process.pid, secrets)
            count = sum(entry["exe"] == "WebKitWebProcess" for entry in tree)
            # The profile exists only once the browser has opened it.
            ready = count and (directory / "data" / "bitter-browser").exists()
            steady = steady + 1 if ready else 0
            if steady >= 4:
                break
        if process.poll() is not None:
            report |= {"passed": False, "web_processes": [], "other_processes": [],
                       "problems": [f"the browser exited with status {process.returncode}"]}
        else:
            report |= evaluate(tree or process_tree(process.pid, secrets))
    finally:
        if process.poll() is None:
            subprocess.run(["gapplication", "action", APP_ID, "quit"], env=env,
                           capture_output=True, timeout=10, check=False)
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
        server.shutdown()
        if not report.get("passed"):
            report["browser_log"] = (read(log) or "")[-4000:]
        shutil.rmtree(directory, ignore_errors=True)
    return report


# --- output ----------------------------------------------------------------

MARK = {True: "yes", False: "NO", None: "unknown"}
# The display's socket is not a layer: neither answer is a failure.
REACH = {True: "yes", False: "no", None: "unknown"}


def text_report(report, label):
    host = report["host"]
    lines = [f"Sandbox probe: {label}" if label else "Sandbox probe",
             f"  system: {host.get('system', '?')}, {host['architecture']}, kernel {host['kernel']}"
             f"{', in a container' if host.get('container') else ''}, display {host['display']}"]
    lines += [f"  {line}" for line in host.get("browser", [])]
    for name in ("bubblewrap", "xdg-dbus-proxy", "compositor"):
        if host.get(name):
            lines.append(f"  {host[name]}")
    for web in report["web_processes"]:
        lines.append(f"  web process {web['pid']}:")
        lines += [f"    {MARK[web['layers'][name]]:8}{meaning}" for name, meaning in LAYERS]
        lines.append(f"    writable: {', '.join(web['writable']) or 'nothing'}")
        lines.append(f"    devices: {', '.join(web['devices']) or 'none'}")
        lines.append(f"    display socket reachable: {REACH[web.get('display_socket')]}")
    for other in report["other_processes"]:
        lines.append(f"  {other['exe']} {other['pid']}: {'confined' if other['confined'] else 'not confined'}")
    lines += [f"  PROBLEM: {problem}" for problem in report["problems"]]
    lines.append("  result: " + ("every layer is present" if report["passed"] else "FAILED"))
    return "\n".join(lines)


def markdown_summary(report, label):
    host = report["host"]
    lines = [f"### Sandbox probe: {label or host.get('system', '?')}", "",
             f"{host.get('system', '?')}, {host['architecture']}, display {host['display']}"
             f"{', in a container' if host.get('container') else ''}. "
             + "; ".join(host.get("browser", [])) + ".", ""]
    if report["web_processes"]:
        lines += ["| Layer | " + " | ".join(f"Web process {i + 1}" for i in range(len(report["web_processes"]))) + " |",
                  "| --- |" + " --- |" * len(report["web_processes"])]
        for name, meaning in LAYERS:
            lines.append(f"| {meaning} | " + " | ".join(MARK[web["layers"][name]]
                                                        for web in report["web_processes"]) + " |")
        lines.append("| *not a layer:* the display's socket is reachable | "
                     + " | ".join(REACH[web.get("display_socket")] for web in report["web_processes"]) + " |")
        lines.append("")
    lines += [f"- {other['exe']}: {'confined' if other['confined'] else 'not confined'}"
              for other in report["other_processes"]]
    lines += [f"- **Problem:** {problem}" for problem in report["problems"]]
    lines += ["", "**Result:** " + ("every layer is present." if report["passed"] else "failed.")]
    return "\n".join(lines) + "\n"


# --- self-test -------------------------------------------------------------

def self_test():
    """The checks against made-up process trees: each missing layer fails."""
    host = {name: f"{name}:[1]" for name in NAMESPACES}

    def tree(**change):
        web = {
            "pid": 30, "exe": "WebKitWebProcess", "above": ["bitter-ui", "bwrap", "bwrap"],
            "seccomp": "2", "no_new_privs": "1",
            "namespaces": host | {name: f"{name}:[2]" for name in ("user", "mnt", "pid", "net", "uts")},
            "bus": "unix:path=/run/user/1000/webkitgtk/bus",
            "sees": {"home": False, "canary": False, "profile": False, "session_bus": False},
            "writable": ["/tmp"], "devices": [],
        }
        for key, value in change.items():
            if key in ("home", "canary", "profile", "session_bus"):
                web["sees"] = web["sees"] | {key: value}
            elif key in NAMESPACES:
                web["namespaces"] = web["namespaces"] | {key: value}
            else:
                web[key] = value
        browser = {"pid": 10, "exe": "bitter-ui", "above": [], "seccomp": "0", "no_new_privs": "0",
                   "namespaces": host, "bus": "unix:path=/run/user/1000/bus", "sees": {},
                   "writable": [], "devices": []}
        network = browser | {"pid": 20, "exe": "WebKitNetworkProcess", "above": ["bitter-ui"]}
        return [browser, network, web]

    good = evaluate(tree())
    assert good["passed"] and not good["problems"], good
    assert good["other_processes"] == [{"pid": 20, "exe": "WebKitNetworkProcess", "confined": False}], good
    broken = {
        "bubblewrap": {"above": ["bitter-ui"]},
        "user_namespace": {"user": "user:[1]"},
        "mount_namespace": {"mnt": "mnt:[1]"},
        "pid_namespace": {"pid": "pid:[1]"},
        "network_namespace": {"net": "net:[1]"},
        "seccomp_filter": {"seccomp": "0"},
        "no_new_privileges": {"no_new_privs": "0"},
        "home_hidden": {"home": True},
        "profile_hidden": {"profile": True},
        "session_bus_proxied": {"session_bus": True},
    }
    assert set(broken) == {name for name, _ in LAYERS}
    for layer, change in broken.items():
        report = evaluate(tree(**change))
        assert not report["passed"], layer
        assert report["problems"] == [f"web process 30: missing {layer}"], (layer, report["problems"])
    # The canary in the probe's own home counts as the home directory.
    assert evaluate(tree(canary=True))["problems"] == ["web process 30: missing home_hidden"]
    # The same bus address as the browser is not a proxy, whatever is visible.
    assert not evaluate(tree(bus="unix:path=/run/user/1000/bus"))["passed"]
    # What cannot be read is a failure, never a pass.
    unread = evaluate(tree(seccomp=None, home=None))
    assert unread["problems"] == ["web process 30: seccomp_filter could not be read",
                                  "web process 30: home_hidden could not be read"], unread
    # A browser whose web process never started proves nothing.
    assert evaluate(tree()[:2])["problems"] == ["no web process was started"]
    # Mount tables stand in for /proc/PID/root.
    table = [{"point": "/", "writable": True}, {"point": "/tmp/p/cache", "writable": True}]
    assert visible(-1, "/tmp/p/cache/x", table) is True
    assert visible(-1, "/tmp/p/data", table) is False
    assert visible(-1, "/home/user", table) is False
    assert visible(-1, "/home/user", None) is None
    # The display's socket, for each backend GDK may pick.
    assert display_socket({"DISPLAY": ":99"}, "/r") == ("x11", "/tmp/.X11-unix/X99")
    assert display_socket({"DISPLAY": ":0.0", "WAYLAND_DISPLAY": "w"}, "/r") == ("wayland", "/r/w")
    assert display_socket({"DISPLAY": ":0", "WAYLAND_DISPLAY": "w", "GDK_BACKEND": "x11"}, "/r") \
        == ("x11", "/tmp/.X11-unix/X0")
    assert display_socket({"WAYLAND_DISPLAY": "/s/w", "GDK_BACKEND": "wayland"}, "/r") == ("wayland", "/s/w")
    assert display_socket({"BROADWAY_DISPLAY": ":1", "GDK_BACKEND": "broadway"}, "/r") \
        == ("broadway", "/r/broadway2.socket")
    assert display_socket({"DISPLAY": "host:0", "GDK_BACKEND": "x11"}, "/r") == ("x11", None)
    with tempfile.TemporaryDirectory() as folder:
        outer, inner = Path(folder, "outer"), Path(folder, "inner")
        outer.mkdir()
        inner.mkdir()
        (outer / "wayland-1").touch()
        (outer / "broadway3.socket").touch()
        link_display({"WAYLAND_DISPLAY": "wayland-1", "GDK_BACKEND": "wayland"}, str(outer), str(inner))
        link_display({"BROADWAY_DISPLAY": ":2", "GDK_BACKEND": "broadway"}, str(outer), str(inner))
        link_display({"DISPLAY": ":5", "GDK_BACKEND": "x11"}, str(outer), str(inner))
        assert sorted(entry.name for entry in inner.iterdir()) == ["broadway3.socket", "wayland-1"]
        assert (inner / "wayland-1").resolve() == (outer / "wayland-1").resolve()
    assert bus_path("unix:path=/tmp/dbus-1,guid=ab") == "/tmp/dbus-1"
    assert bus_path("unix:abstract=/tmp/dbus-2") == "unix:abstract=/tmp/dbus-2"
    summary = markdown_summary(good | {"host": {"architecture": "x86_64", "kernel": "1", "display": "x11"}}, "made up")
    assert "| a seccomp filter | yes |" in summary and "every layer is present" in summary, summary
    print("sandbox-probe self-test passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("binary", nargs="?", help="the bitter-ui executable to probe")
    parser.add_argument("--label", default="", help="a name for this configuration in the report")
    parser.add_argument("--json", metavar="FILE", help="also write the full report as JSON")
    parser.add_argument("--timeout", type=float, default=60, help="seconds to wait for a web process")
    parser.add_argument("--self-test", action="store_true", help="check the probe's own logic and exit")
    parser.add_argument("--summarize", metavar="FILE",
                        help="print a report written with --json as Markdown and exit")
    options = parser.parse_args()
    if options.self_test:
        self_test()
        return 0
    if options.summarize:
        report = json.loads(Path(options.summarize).read_text())
        print(markdown_summary(report, report.get("label", "")))
        return 0
    if not options.binary:
        parser.error("BINARY is required")
    binary = shutil.which(options.binary) or options.binary
    if not os.access(binary, os.X_OK):
        print(f"sandbox-probe: {options.binary} is not an executable", file=sys.stderr)
        return 2
    if not (os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")
            or os.environ.get("BROADWAY_DISPLAY")):
        print("sandbox-probe: no display; run it through scripts/headless-session.sh", file=sys.stderr)
        return 2
    report = probe(os.path.abspath(binary), options.timeout)
    report["label"] = options.label
    print(text_report(report, options.label))
    if not report["passed"] and report.get("browser_log"):
        print("--- browser log ---\n" + report["browser_log"], file=sys.stderr)
    if options.json:
        Path(options.json).write_text(json.dumps(report, indent=2) + "\n")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        try:
            with open(summary, "a", encoding="utf-8") as output:
                output.write(markdown_summary(report, options.label))
        except OSError:
            # Another user's file, as in a package test: --summarize does it.
            pass
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
