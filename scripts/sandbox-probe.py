#!/usr/bin/env python3
"""Observe the sandbox of a running Bitter Browser from outside (SEC-01).

    scripts/headless-session.sh [--wayland | --broadway] -- \
        python3 scripts/sandbox-probe.py BINARY
        [--label TEXT] [--json FILE] [--timeout SECONDS]
    scripts/headless-session.sh -- \
        python3 scripts/sandbox-probe.py --flatpak [APP_ID] [--label TEXT] [--json FILE]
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

With --flatpak the probe starts the installed Flatpak through `flatpak run`
instead (FLATPAK_USER_DIR names a user installation elsewhere). Inside
Flatpak WebKit does not run bubblewrap itself: it asks Flatpak's portal for
a sandbox for each web process (`flatpak-spawn --sandbox --expose-pids`).
That sandbox joins the user namespace of the application, because Flatpak
needs it to place the web process in the browser's PID namespace, so there
the user-namespace layer means a namespace other than the host's in which
the web process holds no capability. The probe also checks the application
sandbox around the browser itself, and compares the permissions of the
installed application with the manifest's `finish-args`, each of which
needs a reason in docs/sandbox.md. When `flatpak-spawn --sandbox` fails,
WebKit starts web processes with no sandbox of their own, so the probe
also runs WebKit's test of it and reports what it answered.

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
MANIFEST = REPOSITORY / "flatpak" / f"{APP_ID}.json"
SANDBOX_DOCUMENT = REPOSITORY / "docs" / "sandbox.md"
NAMESPACES = ("user", "mnt", "pid", "net", "ipc", "uts", "cgroup")

# The layers every web process must have, in the order they are reported.
# Each entry: name, what it means for a person reading the report.
LAYERS = (
    ("bubblewrap", "started through bwrap"),
    ("user_namespace", "a user namespace of its own (in Flatpak: not the host's, no capability)"),
    ("mount_namespace", "a mount namespace of its own"),
    ("pid_namespace", "a PID namespace of its own"),
    ("network_namespace", "a network namespace of its own (no network)"),
    ("seccomp_filter", "a seccomp filter"),
    ("no_new_privileges", "no new privileges"),
    ("home_hidden", "the home directory is not in its file system"),
    ("profile_hidden", "the profile's databases are not in its file system"),
    ("session_bus_proxied", "the session bus is reached through a proxy only"),
)

# The layers of the Flatpak application sandbox around the browser itself,
# checked against the probe's own process on the host.
APPLICATION_LAYERS = (
    ("flatpak", "runs in a Flatpak sandbox"),
    ("user_namespace", "a user namespace other than the host's"),
    ("mount_namespace", "a mount namespace other than the host's"),
    ("pid_namespace", "a PID namespace other than the host's"),
    ("seccomp_filter", "a seccomp filter"),
    ("no_new_privileges", "no new privileges"),
    ("home_hidden", "the home directory is not in its file system"),
    ("session_bus_proxied", "the session bus is reached through Flatpak's proxy only"),
    ("permissions", "the permissions are the manifest's, each with a reason in docs/sandbox.md"),
)

# How `flatpak info --show-permissions` names what a finish-arg grants.
CONTEXT_OPTIONS = {"shared": "--share", "sockets": "--socket", "devices": "--device",
                   "filesystems": "--filesystem", "features": "--allow", "persistent": "--persist"}
BUS_OPTIONS = {"Session Bus Policy": "", "System Bus Policy": "system-"}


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
            # The file system type follows the " - " separator.
            kind = fields[fields.index("-", 6) + 1] if "-" in fields[6:-1] else None
            found.append({"point": fields[4].replace("\\040", " "),
                          "writable": "rw" in fields[5].split(","), "type": kind})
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


def home_visible(pid, home, mount_points, installations=()):
    """Whether anything of the account's home directory `home` is in the
    file system the process sees, like `visible`.

    `installations` are the Flatpak user installations (FLATPAK_USER_DIR,
    by default ~/.local/share/flatpak). Flatpak hides each from the
    sandbox by putting an empty directory at its path, or a tmpfs where
    that path is otherwise shared (flatpak-context.c, "Hide the flatpak dir
    by default"); bubblewrap creates the directories above it. When the
    installation is below the home directory, the home directory therefore
    exists in every Flatpak sandbox. Only those empty directories may be
    there: anything else is something of the home directory. Outside
    Flatpak `installations` is empty and the home directory must be absent.
    """
    if not installations:
        return visible(pid, home, mount_points)
    home = os.path.normpath(home)
    allowed = {os.path.normpath(path) for path in installations}
    try:
        os.stat(f"/proc/{pid}/root/.")
    except OSError:
        if mount_points is None:
            return None
        # As in `visible`, the mount table decides: the home directory is
        # in a mount, or a mount is in it. A tmpfs at an installation's own
        # path is Flatpak's mask, not part of the home directory.
        points = [(os.path.normpath(mount["point"]), mount.get("type")) for mount in mount_points]
        return visible(pid, home, mount_points) or any(
            point.startswith(home + "/") and not (point in allowed and kind == "tmpfs")
            for point, kind in points)
    root = f"/proc/{pid}/root"
    pending = [home]
    while pending:
        path = pending.pop()
        full = root + path
        if path == home and not os.path.lexists(full):
            return False
        if os.path.islink(full) or not os.path.isdir(full):
            return True
        if not any(path == place or place.startswith(path.rstrip("/") + "/") for place in allowed):
            return True
        try:
            names = os.listdir(full)
        except OSError:
            return None
        if path in allowed:
            if names:
                return True
            continue
        pending += [path.rstrip("/") + "/" + name for name in names]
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


def socket_identity(pid, address):
    """The device and inode of the bus socket the process reaches at
    `address`, as it sees its file system, or None.

    Inside Flatpak the browser and a web process both use
    `/run/flatpak/bus`, but each path is a different proxy's socket.
    """
    path = bus_path(address)
    if not path or not path.startswith("/"):
        return None
    try:
        info = os.stat(f"/proc/{pid}/root{path}")
    except OSError:
        return None
    return [info.st_dev, info.st_ino]


def snapshot(pid, secrets, installations=()):
    """Everything the checks need about one process, as plain data.

    `installations` are the Flatpak user installations that may show as
    empty directories in the home directory (see `home_visible`)."""
    status = status_fields(pid)
    mount_points = mounts(pid)
    env = environment(pid)
    bus = None if env is None else env.get("DBUS_SESSION_BUS_ADDRESS")
    return {
        "pid": pid,
        "exe": executable(pid),
        "seccomp": status.get("Seccomp"),
        "no_new_privs": status.get("NoNewPrivs"),
        "capabilities": status.get("CapEff"),
        "namespaces": namespaces(pid),
        "bus": bus,
        "bus_socket": socket_identity(pid, bus),
        "flatpak": visible(pid, "/.flatpak-info", mount_points),
        "sees": {name: home_visible(pid, path, mount_points, installations) if name == "home"
                 else visible(pid, path, mount_points) for name, path in secrets.items() if path},
        "writable": sorted({m["point"] for m in mount_points or [] if m["writable"]
                            and not m["point"].startswith(("/dev", "/proc", "/sys"))}),
        "devices": sorted({m["point"] for m in mount_points or []
                           if m["point"].startswith("/dev/") and m["point"].count("/") == 2
                           and m["point"] not in ("/dev/null", "/dev/zero", "/dev/full", "/dev/random",
                                                  "/dev/urandom", "/dev/tty", "/dev/pts", "/dev/shm")}),
    }


def process_tree(root, secrets, installations=()):
    """The browser and its descendants, each with the executables above it."""
    tree = []

    def walk(pid, above):
        entry = snapshot(pid, secrets, installations)
        entry["above"] = above
        tree.append(entry)
        for child in children(pid):
            walk(child, above + [entry["exe"]])

    walk(root, [])
    return tree


# --- the checks ------------------------------------------------------------

def no_capabilities(entry):
    value = entry.get("capabilities")
    return None if value is None else int(value, 16) == 0


def bus_proxied(own, other, secret):
    """Whether `own` reaches the session bus through a socket other than
    `other`'s, and `secret` (the real bus) is not in its file system."""
    if own["bus"] is None or own["sees"].get(secret) is None:
        return None
    if not other["bus"]:
        # No session bus to protect: nothing a web process could reach.
        return True
    if own.get("bus_socket") and other.get("bus_socket"):
        different = own["bus_socket"] != other["bus_socket"]
    else:
        different = own["bus"] != other["bus"]
    return different and not own["sees"][secret]


def check_web_process(web, browser, host=None):
    """One result per layer: True, False, or None when it could not be read.

    `host` is the probe's own process, outside every sandbox. It matters
    only when the browser runs in Flatpak.
    """
    own = web["namespaces"]
    shared = browser["namespaces"]

    def separate(name, other=shared):
        if own.get(name) is None or other.get(name) is None:
            return None
        return own[name] != other[name]

    def user_namespace():
        if not browser.get("flatpak"):
            return separate("user")
        # Flatpak's sandbox for a web process joins the application's user
        # namespace (needed for --expose-pids). What the layer gives is then
        # a namespace other than the host's, with no capability in it.
        outside = separate("user", (host or {}).get("namespaces", {}))
        unprivileged = no_capabilities(web)
        if outside is None or unprivileged is None:
            return None
        return outside and unprivileged

    def hidden(*names):
        seen = [web["sees"].get(name) for name in names]
        if any(value is None for value in seen):
            return None
        return not any(seen)

    return {
        # A bubblewrap of its own: inside Flatpak the browser is below
        # Flatpak's bwrap too.
        "bubblewrap": web["above"].count("bwrap") > browser["above"].count("bwrap"),
        "user_namespace": user_namespace(),
        "mount_namespace": separate("mnt"),
        "pid_namespace": separate("pid"),
        "network_namespace": separate("net"),
        "seccomp_filter": None if web["seccomp"] is None else web["seccomp"] == "2",
        "no_new_privileges": None if web["no_new_privs"] is None else web["no_new_privs"] == "1",
        "home_hidden": hidden("home", "canary"),
        "profile_hidden": hidden("profile"),
        "session_bus_proxied": bus_proxied(web, browser, "session_bus"),
    }


def check_application(browser, host, permissions):
    """The Flatpak sandbox around the browser, against the host.

    `permissions` is the list of problems found with the permissions, or
    None when they could not be read.
    """
    def separate(name):
        own, outside = browser["namespaces"].get(name), host["namespaces"].get(name)
        return None if own is None or outside is None else own != outside

    seen = [browser["sees"].get(name) for name in ("home", "canary")]
    return {
        "flatpak": browser.get("flatpak"),
        "user_namespace": separate("user"),
        "mount_namespace": separate("mnt"),
        "pid_namespace": separate("pid"),
        "seccomp_filter": None if browser["seccomp"] is None else browser["seccomp"] == "2",
        "no_new_privileges": None if browser["no_new_privs"] is None else browser["no_new_privs"] == "1",
        "home_hidden": None if None in seen else not any(seen),
        "session_bus_proxied": bus_proxied(browser, host, "session_bus"),
        "permissions": None if permissions is None else not permissions,
    }


def evaluate(tree, host=None, permissions=None):
    """The report for a process tree; `tree[0]` is the browser.

    `host` is the probe's own process; with it the browser is expected in
    a Flatpak sandbox, and `permissions` lists what is wrong with the
    application's permissions.
    """
    browser = tree[0]
    web = [entry for entry in tree if entry["exe"] == "WebKitWebProcess"]
    report = {"channel": "native" if host is None else "flatpak",
              "web_processes": [], "other_processes": [], "problems": []}
    if host is not None:
        layers = check_application(browser, host, permissions)
        report["application"] = {"pid": browser["pid"], "layers": layers,
                                 "writable": browser["writable"], "devices": browser["devices"]}
        for name, _ in APPLICATION_LAYERS:
            if name == "permissions" and permissions:
                continue  # each difference is named below
            if layers[name] is False:
                report["problems"].append(f"application sandbox: missing {name}")
            elif layers[name] is None:
                report["problems"].append(f"application sandbox: {name} could not be read")
        report["problems"] += [f"application sandbox: {problem}" for problem in permissions or []]
    for entry in web:
        layers = check_web_process(entry, browser, host)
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
        # The browser's helpers; inside Flatpak the tree also holds the
        # launcher and bubblewrap above the browser.
        if entry["exe"] in ("WebKitWebProcess", "bwrap") or browser["exe"] not in entry["above"]:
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


def host_facts(command, env, flatpak=None):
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
        info = subprocess.run(command + ["--debug-info"], env=env, text=True, capture_output=True, timeout=60)
        facts["browser"] = [line for line in info.stdout.splitlines() if line.strip()]
    except (OSError, subprocess.TimeoutExpired):
        facts["browser"] = []
    if flatpak:
        # The runtime brings WebKitGTK; bubblewrap and the bus proxy are
        # the host's, run by Flatpak.
        facts["flatpak"] = tool_version("flatpak", "--version")
        runtime = subprocess.run(["flatpak", "info", "--show-runtime", flatpak], env=env,
                                 text=True, capture_output=True, check=False)
        facts["flatpak_runtime"] = runtime.stdout.strip() or None
    if not any("bubblewrap" in line for line in facts["browser"]):
        facts["bubblewrap"] = tool_version("bwrap", "--version")
    facts["xdg-dbus-proxy"] = tool_version("xdg-dbus-proxy", "--version")
    return facts


def flatpak_permissions(app_id, env):
    """What is wrong with the permissions of the installed application, or
    None when they could not be read."""
    shown = subprocess.run(["flatpak", "info", "--show-permissions", app_id], env=env,
                           text=True, capture_output=True, check=False)
    if shown.returncode != 0:
        return None
    try:
        manifest = json.loads(MANIFEST.read_text())["finish-args"]
        document = SANDBOX_DOCUMENT.read_text()
    except (OSError, ValueError, KeyError):
        return None
    return permission_problems(permissions_from_metadata(shown.stdout), manifest, document)


# WebKitGTK's own test of Flatpak's portal (ProcessLauncherGLib.cpp,
# isFlatpakSpawnUsable). When it fails WebKit prints this warning and starts
# every web process with no sandbox of its own, inside the application
# sandbox only.
SPAWN_CHECK = ["--sandbox", "--directory=/", "--sandbox-expose-path-ro-try=/this_path_doesnt_exist", "echo"]
SPAWN_WARNING = "flatpak-spawn --sandbox is not usable"


def flatpak_spawn_check(app_id, env):
    """Run WebKit's test of `flatpak-spawn --sandbox` in the application's
    sandbox, as the browser does: whether it works, and what it printed."""
    command = ["flatpak", "run", "--command=flatpak-spawn", app_id, "--verbose"] + SPAWN_CHECK
    try:
        done = subprocess.run(command, env=env, text=True, capture_output=True, timeout=60, check=False)
    except subprocess.TimeoutExpired:
        return {"usable": False, "output": "timed out after 60 seconds"}
    except OSError as error:
        return {"usable": False, "output": str(error)}
    return {"usable": done.returncode == 0, "output": (done.stderr + done.stdout).strip()[-2000:]}


def spawn_problems(check, log):
    """Problems with the sandbox WebKit asks Flatpak for: its test of
    flatpak-spawn failed, or the browser's log has WebKit's warning."""
    problems = []
    if check and not check["usable"]:
        # The error, not the exit status that follows it under --verbose.
        lines = check["output"].splitlines()
        last = ([line for line in lines if "error" in line.lower()] or lines or ["no output"])[-1]
        problems.append("flatpak-spawn --sandbox fails, so WebKit starts web processes without "
                        f"a sandbox of their own: {last}")
    if SPAWN_WARNING in log:
        problems.append(f"WebKit reports \"{SPAWN_WARNING}\": web processes have no sandbox of their own")
    return problems


def browser_first(tree):
    """The tree with the browser first. Under `flatpak run` the launcher and
    Flatpak's bubblewrap come before it."""
    browser = next((entry for entry in tree if entry["exe"] == "bitter-ui"), None)
    return [browser] + [entry for entry in tree if entry is not browser] if browser else []


def probe(binary, timeout, flatpak=None):
    """Start the browser, wait for its web processes and report on them.

    With `flatpak`, an application ID, `binary` is ignored and the browser
    is the installed Flatpak.
    """
    server = ThreadingHTTPServer(("127.0.0.1", 0), Page)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    directory = Path(tempfile.mkdtemp(prefix="bitter-sandbox-probe."))
    outer_runtime = os.environ.get("XDG_RUNTIME_DIR")
    account_home = pwd.getpwuid(os.getuid()).pw_dir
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
    profile = directory / "data" / "bitter-browser"
    if flatpak:
        command = ["flatpak", "run", flatpak]
        # Flatpak keeps the application's data in ~/.var/app, below the
        # probe's home directory. The installation stays where it is.
        profile = directory / "home" / ".var" / "app" / flatpak / "data" / "bitter-browser"
        env["FLATPAK_USER_DIR"] = os.environ.get("FLATPAK_USER_DIR") \
            or os.path.join(account_home, ".local/share/flatpak")
        # Flatpak's portal starts each web process's sandbox and finds the
        # application's instance in the session's runtime directory, so the
        # browser keeps that one.
        env["XDG_RUNTIME_DIR"] = outer_runtime or env["XDG_RUNTIME_DIR"]
        # flatpak-spawn refuses its arguments in a locale the runtime does
        # not have (no Locale extension in a test installation).
        env["LC_ALL"] = "C.UTF-8"
        # The installations Flatpak hides as empty directories: the one
        # `flatpak run` uses for the browser, and the one of the session,
        # which Flatpak's portal uses for each web process's sandbox.
        installations = (env["FLATPAK_USER_DIR"], os.environ.get("FLATPAK_USER_DIR") or os.path.join(
            os.environ.get("XDG_DATA_HOME") or os.path.join(os.environ.get("HOME") or account_home,
                                                            ".local/share"), "flatpak"))
    else:
        installations = ()
        command = [binary]
        link_display(env, outer_runtime, env["XDG_RUNTIME_DIR"])
    # A build from this checkout has no installed settings schema.
    schemas = REPOSITORY / "crates/bitter-ui/data"
    if not flatpak and not Path(binary).resolve().is_relative_to("/usr") and schemas.is_dir() \
            and shutil.which("glib-compile-schemas"):
        (directory / "schemas").mkdir()
        subprocess.run(["glib-compile-schemas", "--targetdir", str(directory / "schemas"), str(schemas)],
                       check=True)
        env["GSETTINGS_SCHEMA_DIR"] = str(directory / "schemas")
    canary = directory / "home" / "canary.txt"
    canary.write_text("Nothing a web page may read.\n")
    secrets = {
        "home": account_home,
        "canary": str(canary),
        "profile": str(profile),
        "session_bus": bus_path(env.get("DBUS_SESSION_BUS_ADDRESS")) or "/nonexistent",
        "display": display_socket(env, env["XDG_RUNTIME_DIR"])[1],
    }
    log = directory / "browser.log"
    report = {"host": host_facts(command, env, flatpak), "channel": "flatpak" if flatpak else "native"}
    if flatpak:
        report["flatpak_spawn"] = flatpak_spawn_check(flatpak, env)
    with log.open("wb") as output:
        process = subprocess.Popen(command + [f"http://127.0.0.1:{server.server_port}/"],
                                   env=env, stdout=output, stderr=output)
    try:
        deadline = time.monotonic() + timeout
        tree, steady = [], 0
        while time.monotonic() < deadline and process.poll() is None:
            time.sleep(0.5)
            tree = process_tree(process.pid, secrets, installations)
            count = sum(entry["exe"] == "WebKitWebProcess" for entry in tree)
            # The profile exists only once the browser has opened it.
            ready = count and profile.exists()
            steady = steady + 1 if ready else 0
            if steady >= 4:
                break
        if process.poll() is not None:
            report |= {"passed": False, "web_processes": [], "other_processes": [],
                       "problems": [f"the browser exited with status {process.returncode}"]}
        else:
            tree = browser_first(tree or process_tree(process.pid, secrets, installations))
            if not tree:
                report |= {"passed": False, "web_processes": [], "other_processes": [],
                           "problems": ["no browser process was found"]}
            elif flatpak:
                host = snapshot(os.getpid(), secrets) | {"above": []}
                report |= evaluate(tree, host, flatpak_permissions(flatpak, env))
            else:
                report |= evaluate(tree)
    finally:
        if process.poll() is None:
            try:
                subprocess.run(["gapplication", "action", APP_ID, "quit"], env=env,
                               capture_output=True, timeout=10, check=False)
            except (OSError, subprocess.TimeoutExpired):
                pass  # no gapplication: the browser is killed below
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                if flatpak:
                    subprocess.run(["flatpak", "kill", flatpak], env=env, capture_output=True,
                                   timeout=10, check=False)
                process.kill()
                process.wait(timeout=5)
        server.shutdown()
        if flatpak and "problems" in report:
            problems = spawn_problems(report["flatpak_spawn"], read(log) or "")
            report["problems"] = problems + report["problems"]
            report["passed"] = report["passed"] and not problems
        if not report.get("passed"):
            report["browser_log"] = (read(log) or "")[-4000:]
        shutil.rmtree(directory, ignore_errors=True)
    return report


# --- the Flatpak's permissions ---------------------------------------------

def permissions_from_metadata(text):
    """The finish-args that a `flatpak info --show-permissions` text grants.

    What the probe does not know how to name is kept as it is, so it can
    never match the manifest by accident.
    """
    found, group = [], None
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            group = line[1:-1]
            continue
        key, separator, value = line.partition("=")
        if not separator:
            continue
        if group == "Context" and key in CONTEXT_OPTIONS:
            found += [f"{CONTEXT_OPTIONS[key]}={item}" for item in value.split(";") if item]
        elif group in BUS_OPTIONS:
            found.append(f"--{BUS_OPTIONS[group]}{value}-name={key}")
        elif group == "Environment":
            found.append(f"--env={key}={value}")
        else:
            found.append(f"[{group}] {key}={value}")
    return sorted(found)


def permission_problems(granted, manifest, document):
    """The differences between what the installed application is granted
    and the manifest's finish-args, and the finish-args that
    docs/sandbox.md gives no reason for (as `--option=value`).

    Flatpak before 1.17 stores `--socket=fallback-x11` as both `x11` and
    `fallback-x11` (flatpak-context.c, option_socket_cb), so that a Flatpak
    that does not know `fallback-x11` still gives X11. Every Flatpak that
    knows it gives X11 only where there is no Wayland, whatever `x11` says
    (flatpak-run.c), so `x11` next to `fallback-x11` is not a grant of its
    own when the manifest asks for `fallback-x11` alone.
    """
    granted = set(granted)
    if {"--socket=x11", "--socket=fallback-x11"} <= granted \
            and "--socket=fallback-x11" in manifest and "--socket=x11" not in manifest:
        granted.discard("--socket=x11")
    problems = [f"{item} is granted but is not in the manifest" for item in sorted(set(granted) - set(manifest))]
    problems += [f"{item} is in the manifest but not granted" for item in sorted(set(manifest) - set(granted))]
    problems += [f"{item} has no reason in docs/sandbox.md" for item in sorted(set(manifest))
                 if f"`{item}`" not in document]
    return problems


# --- output ----------------------------------------------------------------

MARK = {True: "yes", False: "NO", None: "unknown"}
# The display's socket is not a layer: neither answer is a failure.
REACH = {True: "yes", False: "no", None: "unknown"}


def helper_state(report, other):
    if other["confined"]:
        return "confined"
    # Inside Flatpak a helper WebKit does not confine still runs in the
    # application sandbox.
    return "only in the application sandbox" if report.get("channel") == "flatpak" else "not confined"


def text_report(report, label):
    host = report["host"]
    lines = [f"Sandbox probe: {label}" if label else "Sandbox probe",
             f"  system: {host.get('system', '?')}, {host['architecture']}, kernel {host['kernel']}"
             f"{', in a container' if host.get('container') else ''}, display {host['display']}"]
    lines += [f"  {line}" for line in host.get("browser", [])]
    for name in ("flatpak", "flatpak_runtime", "bubblewrap", "xdg-dbus-proxy", "compositor"):
        if host.get(name):
            lines.append(f"  {host[name]}")
    if report.get("flatpak_spawn"):
        lines.append("  flatpak-spawn --sandbox (WebKit's test of the portal): "
                     + ("works" if report["flatpak_spawn"]["usable"] else "FAILS"))
        if not report["flatpak_spawn"]["usable"]:
            lines += [f"    {line}" for line in report["flatpak_spawn"]["output"].splitlines()[-15:]]
    if report.get("application"):
        lines.append(f"  application sandbox around the browser {report['application']['pid']}:")
        lines += [f"    {MARK[report['application']['layers'][name]]:8}{meaning}"
                  for name, meaning in APPLICATION_LAYERS]
        lines.append(f"    writable: {', '.join(report['application']['writable']) or 'nothing'}")
        lines.append(f"    devices: {', '.join(report['application']['devices']) or 'none'}")
    for web in report["web_processes"]:
        lines.append(f"  web process {web['pid']}:")
        lines += [f"    {MARK[web['layers'][name]]:8}{meaning}" for name, meaning in LAYERS]
        lines.append(f"    writable: {', '.join(web['writable']) or 'nothing'}")
        lines.append(f"    devices: {', '.join(web['devices']) or 'none'}")
        lines.append(f"    display socket reachable: {REACH[web.get('display_socket')]}")
    for other in report["other_processes"]:
        lines.append(f"  {other['exe']} {other['pid']}: {helper_state(report, other)}")
    lines += [f"  PROBLEM: {problem}" for problem in report["problems"]]
    lines.append("  result: " + ("every layer is present" if report["passed"] else "FAILED"))
    return "\n".join(lines)


def markdown_summary(report, label):
    host = report["host"]
    lines = [f"### Sandbox probe: {label or host.get('system', '?')}", "",
             f"{host.get('system', '?')}, {host['architecture']}, display {host['display']}"
             f"{', in a container' if host.get('container') else ''}. "
             + "; ".join(host.get("browser", []) + [host[name] for name in ("flatpak", "flatpak_runtime")
                                                     if host.get(name)]) + ".", ""]
    if report.get("flatpak_spawn"):
        lines += ["flatpak-spawn --sandbox (WebKit's test of the portal): "
                  + ("works." if report["flatpak_spawn"]["usable"] else "**fails.**"), ""]
    if report.get("application"):
        lines += ["| Application sandbox | Browser |", "| --- | --- |"]
        lines += [f"| {meaning} | {MARK[report['application']['layers'][name]]} |"
                  for name, meaning in APPLICATION_LAYERS]
        lines.append("")
    if report["web_processes"]:
        lines += ["| Layer | " + " | ".join(f"Web process {i + 1}" for i in range(len(report["web_processes"]))) + " |",
                  "| --- |" + " --- |" * len(report["web_processes"])]
        for name, meaning in LAYERS:
            lines.append(f"| {meaning} | " + " | ".join(MARK[web["layers"][name]]
                                                        for web in report["web_processes"]) + " |")
        lines.append("| *not a layer:* the display's socket is reachable | "
                     + " | ".join(REACH[web.get("display_socket")] for web in report["web_processes"]) + " |")
        lines.append("")
    lines += [f"- {other['exe']}: {helper_state(report, other)}" for other in report["other_processes"]]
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
    # The home directory: outside Flatpak exactly as `visible`; inside, a
    # tmpfs at the Flatpak installation is Flatpak's mask.
    assert home_visible(-1, "/home/user", table) is False
    assert home_visible(-1, "/tmp/p/cache/x", table) is True
    flatpak_dir = "/home/user/.local/share/flatpak"
    masked = table + [{"point": flatpak_dir, "writable": True, "type": "tmpfs"}]
    assert home_visible(-1, "/home/user", masked, [flatpak_dir]) is False
    assert home_visible(-1, "/home/user", masked) is False
    shared = masked + [{"point": "/home/user/Documents", "writable": False, "type": "ext4"}]
    assert home_visible(-1, "/home/user", shared, [flatpak_dir]) is True
    bound = table + [{"point": flatpak_dir, "writable": False, "type": "ext4"}]
    assert home_visible(-1, "/home/user", bound, [flatpak_dir]) is True
    assert home_visible(-1, "/home/user", None, [flatpak_dir]) is None
    self_test_home()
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
    self_test_flatpak()
    print("sandbox-probe self-test passed")


def self_test_home():
    """`home_visible` on a real directory tree, through /proc/self/root:
    the empty directories Flatpak makes for its hidden installation are
    not the home directory; anything else in it is."""
    with tempfile.TemporaryDirectory() as folder:
        home = os.path.join(folder, "home", "user")
        installation = os.path.join(home, ".local", "share", "flatpak")
        pid = os.getpid()
        assert home_visible(pid, home, None, [installation]) is False  # absent
        os.makedirs(installation)
        assert home_visible(pid, home, None, [installation]) is False
        assert home_visible(pid, home, None) is True  # outside Flatpak
        # Another installation, outside the home directory, does not count.
        assert home_visible(pid, home, None, [os.path.join(folder, "elsewhere")]) is True
        Path(installation, "repo").mkdir()
        assert home_visible(pid, home, None, [installation]) is True
        os.rmdir(os.path.join(installation, "repo"))
        for extra in (os.path.join(home, "canary.txt"), os.path.join(home, ".local", "notes")):
            Path(extra).write_text("x")
            assert home_visible(pid, home, None, [installation]) is True, extra
            os.remove(extra)
        os.symlink("/etc", os.path.join(home, ".local", "share", "link"))
        assert home_visible(pid, home, None, [installation]) is True
        os.remove(os.path.join(home, ".local", "share", "link"))
        assert home_visible(pid, home, None, [installation]) is False


def self_test_flatpak():
    """The Flatpak channel: the application sandbox, the web process's
    sandbox made by Flatpak's portal, and the permissions."""
    outside = {name: f"{name}:[1]" for name in NAMESPACES}
    app = outside | {name: f"{name}:[5]" for name in ("user", "mnt", "pid")}
    bus = "unix:path=/run/flatpak/bus"

    def flatpak_tree(application=None, **change):
        # As Flatpak 1.18 shows them: the launcher, Flatpak's bubblewrap and
        # the sandbox's first process above the browser; the web process's
        # own bubblewrap below that first process.
        host = {"pid": 1, "exe": "python3", "above": [], "seccomp": "0", "no_new_privs": "0",
                "capabilities": "0000000000000000", "namespaces": outside,
                "bus": "unix:path=/tmp/dbus-1", "bus_socket": [1, 100], "flatpak": False,
                "sees": {}, "writable": [], "devices": []}
        browser = {"pid": 10, "exe": "bitter-ui", "above": ["flatpak", "bwrap", "bwrap"],
                   "seccomp": "2", "no_new_privs": "1", "capabilities": "0000000000000000",
                   "namespaces": app, "bus": bus, "bus_socket": [1, 200], "flatpak": True,
                   "sees": {"home": False, "canary": False, "profile": True, "session_bus": False},
                   "writable": ["/run/user/1000"], "devices": ["/dev/dri"]}
        web = {"pid": 30, "exe": "WebKitWebProcess", "above": ["flatpak", "bwrap", "bwrap", "bwrap"],
               "seccomp": "2", "no_new_privs": "1", "capabilities": "0000000000000000",
               # The user namespace is the application's: Flatpak joins it.
               "namespaces": app | {name: f"{name}:[6]" for name in ("mnt", "pid", "net")},
               "bus": bus, "bus_socket": [1, 300], "flatpak": True,
               "sees": {"home": False, "canary": False, "profile": False, "session_bus": False},
               "writable": ["/"], "devices": ["/dev/dri"]}
        for key, value in change.items():
            if key in ("home", "canary", "profile", "session_bus"):
                web["sees"] = web["sees"] | {key: value}
            elif key in NAMESPACES:
                web["namespaces"] = web["namespaces"] | {key: value}
            else:
                web[key] = value
        for key, value in (application or {}).items():
            if key in ("home", "canary", "session_bus"):
                browser["sees"] = browser["sees"] | {key: value}
            elif key in NAMESPACES:
                browser["namespaces"] = browser["namespaces"] | {key: value}
            else:
                browser[key] = value
        network = browser | {"pid": 20, "exe": "WebKitNetworkProcess",
                             "above": ["flatpak", "bwrap", "bwrap", "bitter-ui"]}
        launcher = host | {"pid": 5, "exe": "flatpak"}
        return [browser, launcher, network, web], host

    def run(permissions=(), **change):
        tree, host = flatpak_tree(**change)
        return evaluate(tree, host, list(permissions))

    good = run()
    assert good["passed"] and not good["problems"], good
    # The launcher above the browser is not one of its helpers.
    assert [other["exe"] for other in good["other_processes"]] == ["WebKitNetworkProcess"], good
    assert "only in the application sandbox" in text_report(
        good | {"host": {"architecture": "x86_64", "kernel": "1", "display": "x11"}}, "made up")
    web_broken = {
        # Only the application's bubblewrap above it.
        "bubblewrap": {"above": ["flatpak", "bwrap", "bwrap", "bitter-ui"]},
        # A capability in the shared user namespace, or the host's namespace.
        "user_namespace": {"capabilities": "0000000000200000"},
        "mount_namespace": {"mnt": "mnt:[5]"},
        "pid_namespace": {"pid": "pid:[5]"},
        "network_namespace": {"net": "net:[1]"},
        "seccomp_filter": {"seccomp": "0"},
        "no_new_privileges": {"no_new_privs": "0"},
        "home_hidden": {"canary": True},
        "profile_hidden": {"profile": True},
        # The same path as the browser's is fine; the same socket is not.
        "session_bus_proxied": {"bus_socket": [1, 200]},
    }
    assert set(web_broken) == {name for name, _ in LAYERS}
    for layer, change in web_broken.items():
        report = run(**change)
        assert report["problems"] == [f"web process 30: missing {layer}"], (layer, report["problems"])
    assert run(user="user:[1]")["problems"] == ["web process 30: missing user_namespace"]
    assert run(capabilities=None)["problems"] == ["web process 30: user_namespace could not be read"]
    application_broken = {
        "flatpak": {"flatpak": False},
        "user_namespace": {"user": "user:[1]"},
        "mount_namespace": {"mnt": "mnt:[1]"},
        "pid_namespace": {"pid": "pid:[1]"},
        "seccomp_filter": {"seccomp": "0"},
        "no_new_privileges": {"no_new_privs": "0"},
        "home_hidden": {"canary": True},
        "session_bus_proxied": {"bus_socket": [1, 100]},
    }
    for layer, change in application_broken.items():
        report = run(application=change)
        assert f"application sandbox: missing {layer}" in report["problems"], (layer, report["problems"])
    # A web process that shares the application's user namespace outside
    # Flatpak has no user namespace of its own.
    native = run(application={"flatpak": False})
    assert "web process 30: missing user_namespace" in native["problems"], native["problems"]
    # The permissions: each difference is a problem by name.
    assert run(permissions=["--share=network is granted but is not in the manifest"])["problems"] \
        == ["application sandbox: --share=network is granted but is not in the manifest"]
    tree, host = flatpak_tree()
    assert evaluate(tree, host, None)["problems"] == ["application sandbox: permissions could not be read"]
    shown = ("[Context]\nshared=network;ipc;\nsockets=x11;wayland;\ndevices=dri;\nfilesystems=xdg-download;\n\n"
             "[Session Bus Policy]\norg.freedesktop.secrets=talk\norg.example.Own=own\n\n"
             "[System Bus Policy]\norg.freedesktop.UPower=talk\n\n[Environment]\nA=b\n\n[Other]\nkey=value\n")
    granted = permissions_from_metadata(shown)
    assert granted == sorted(["--share=network", "--share=ipc", "--socket=x11", "--socket=wayland",
                              "--device=dri", "--filesystem=xdg-download",
                              "--talk-name=org.freedesktop.secrets", "--own-name=org.example.Own",
                              "--system-talk-name=org.freedesktop.UPower", "--env=A=b",
                              "[Other] key=value"]), granted
    assert permission_problems(["--share=network", "--device=all"], ["--share=network", "--socket=wayland"],
                               "`--share=network`") == [
        "--device=all is granted but is not in the manifest",
        "--socket=wayland is in the manifest but not granted",
        "--socket=wayland has no reason in docs/sandbox.md"]
    # Flatpak before 1.17 stores --socket=fallback-x11 as x11 and
    # fallback-x11 (bundles built on Ubuntu 24.04 and 26.04).
    old_flatpak = ["--socket=x11", "--socket=fallback-x11", "--socket=wayland"]
    reasons = "`--socket=fallback-x11` `--socket=wayland`"
    assert permission_problems(old_flatpak, ["--socket=fallback-x11", "--socket=wayland"], reasons) == []
    # x11 alone, or x11 the manifest does not ask for at all, is still a grant.
    assert permission_problems(["--socket=x11", "--socket=wayland"], ["--socket=fallback-x11", "--socket=wayland"],
                               reasons) == ["--socket=x11 is granted but is not in the manifest",
                                            "--socket=fallback-x11 is in the manifest but not granted"]
    assert permission_problems(old_flatpak, ["--socket=wayland"], "`--socket=wayland`") == [
        "--socket=fallback-x11 is granted but is not in the manifest",
        "--socket=x11 is granted but is not in the manifest"]
    # WebKit's test of flatpak-spawn, and its warning in the browser's log.
    assert spawn_problems({"usable": True, "output": ""}, "") == []
    assert spawn_problems(None, "") == []
    failed = spawn_problems({"usable": False, "output": "F: one\nerror: Portal call failed\nF: child exit code 7: 1"},
                            f"** WARNING **: {SPAWN_WARNING}. Sandboxed processes will be spawned without a sandbox.")
    assert failed == [("flatpak-spawn --sandbox fails, so WebKit starts web processes without a sandbox of their "
                       "own: error: Portal call failed"),
                      f"WebKit reports \"{SPAWN_WARNING}\": web processes have no sandbox of their own"], failed
    report = good | {"flatpak_spawn": {"usable": False, "output": "error: x"},
                     "host": {"architecture": "x86_64", "kernel": "1", "display": "x11"}}
    assert "FAILS" in text_report(report, "made up") and "**fails.**" in markdown_summary(report, "made up")
    # Every permission of this repository's manifest has a reason in
    # docs/sandbox.md (SEC-01.4).
    if MANIFEST.exists() and SANDBOX_DOCUMENT.exists():
        manifest = json.loads(MANIFEST.read_text())["finish-args"]
        missing = permission_problems(manifest, manifest, SANDBOX_DOCUMENT.read_text())
        assert not missing, missing


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("binary", nargs="?", help="the bitter-ui executable to probe")
    parser.add_argument("--flatpak", metavar="APP_ID", nargs="?", const=APP_ID,
                        help=f"probe the installed Flatpak instead (default {APP_ID})")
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
    if options.flatpak:
        if options.binary:
            parser.error("give BINARY or --flatpak, not both")
        if not shutil.which("flatpak"):
            print("sandbox-probe: flatpak is not installed", file=sys.stderr)
            return 2
        binary = None
    elif not options.binary:
        parser.error("BINARY is required")
    else:
        binary = shutil.which(options.binary) or options.binary
        if not os.access(binary, os.X_OK):
            print(f"sandbox-probe: {options.binary} is not an executable", file=sys.stderr)
            return 2
    if not (os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")
            or os.environ.get("BROADWAY_DISPLAY")):
        print("sandbox-probe: no display; run it through scripts/headless-session.sh", file=sys.stderr)
        return 2
    report = probe(binary and os.path.abspath(binary), options.timeout, options.flatpak)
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
