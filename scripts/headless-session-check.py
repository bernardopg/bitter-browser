#!/usr/bin/env python3
"""Check that headless sessions started at the same moment get displays of
their own.

    python3 scripts/headless-session-check.py [--sessions 8] [--rounds 3]
        [--script scripts/headless-session.sh]

Each round starts SESSIONS copies of the session script at once. Every
session runs this file again as an X client: it opens its display, writes a
token of its own to a property of the root window, waits while the other
sessions do the same, and reads the property back. A session whose display
another session shares reads a foreign token (or cannot connect, because the
other server has another cookie). The check fails if any session failed,
two sessions used the same display number at the same time, or a
display's lock file or a session's runtime directory outlived its session.
Each client leaves directories without write permission in its runtime
directory, as some programs on the session bus do. --script runs another session script, such as an older
version, to compare.
"""

import argparse
import ctypes
import ctypes.util
import os
import subprocess
import sys
import time
import uuid

PROPERTY = b"BITTER_HEADLESS_SESSION_CHECK"
XA_STRING = 31
PROP_MODE_REPLACE = 0


def leave_read_only_files(runtime: str) -> None:
    """Leave what `rm -rf` alone cannot remove: a file in a directory
    without write permission, and a directory that cannot be read."""
    shell = os.path.join(runtime, "read-only", "shell")
    os.makedirs(shell)
    with open(os.path.join(shell, "file"), "w", encoding="ascii") as file:
        file.write("left behind")
    closed = os.path.join(runtime, "closed")
    os.makedirs(os.path.join(closed, "inside"))
    os.chmod(shell, 0o555)
    os.chmod(os.path.dirname(shell), 0o555)
    os.chmod(closed, 0)


def client(token: str, hold: float) -> int:
    """Run inside a session: prove the display belongs to this session."""
    runtime = os.environ["XDG_RUNTIME_DIR"]
    print(f"RUNTIME={runtime}", flush=True)
    leave_read_only_files(runtime)
    display_name = os.environ.get("DISPLAY", "")
    library = ctypes.util.find_library("X11") or "libX11.so.6"
    x11 = ctypes.CDLL(library)
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XInternAtom.restype = ctypes.c_ulong
    x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    x11.XChangeProperty.argtypes = [
        ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong,
        ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_int,
    ]
    x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
    x11.XGetWindowProperty.argtypes = [
        ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_long,
        ctypes.c_long, ctypes.c_int, ctypes.c_ulong,
        ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.c_int),
        ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_void_p),
    ]
    x11.XFree.argtypes = [ctypes.c_void_p]
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]

    started = time.time()
    display = x11.XOpenDisplay(None)
    if not display:
        print(f"DISPLAY={display_name} cannot-open", flush=True)
        return 1
    root = x11.XDefaultRootWindow(display)
    atom = x11.XInternAtom(display, PROPERTY, 0)
    data = token.encode()
    x11.XChangeProperty(display, root, atom, XA_STRING, 8, PROP_MODE_REPLACE, data, len(data))
    x11.XSync(display, 0)
    time.sleep(hold)
    kind = ctypes.c_ulong()
    fmt = ctypes.c_int()
    count = ctypes.c_ulong()
    after = ctypes.c_ulong()
    value = ctypes.c_void_p()
    x11.XGetWindowProperty(
        display, root, atom, 0, 1024, 0, XA_STRING,
        ctypes.byref(kind), ctypes.byref(fmt), ctypes.byref(count),
        ctypes.byref(after), ctypes.byref(value),
    )
    read = ctypes.string_at(value, count.value).decode() if value else ""
    if value:
        x11.XFree(value)
    x11.XCloseDisplay(display)
    state = "own" if read == token else f"shared-with={read or 'nothing'}"
    print(f"DISPLAY={display_name} {state} {started:.3f} {time.time():.3f}", flush=True)
    return 0 if read == token else 1


def round_of_sessions(script: str, sessions: int, hold: float) -> tuple[list[str], list[str]]:
    """Start the sessions at once; return their reports and the problems."""
    processes = []
    for _ in range(sessions):
        token = uuid.uuid4().hex
        processes.append(subprocess.Popen(
            [script, "--", sys.executable, os.path.abspath(__file__),
             "--client", token, "--hold", str(hold)],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        ))
    reports = []
    problems = []
    windows = []
    for process in processes:
        output, _ = process.communicate(timeout=120)
        lines = [line for line in output.splitlines() if line.startswith("DISPLAY=")]
        fields = lines[-1].split() if lines else ["no-report"]
        runtimes = [line.removeprefix("RUNTIME=") for line in output.splitlines()
                    if line.startswith("RUNTIME=")]
        if not runtimes:
            problems.append("a session did not name its runtime directory")
        problems.extend(f"{path} was left behind" for path in runtimes if os.path.lexists(path))
        reports.append(" ".join(fields[:2]))
        if process.returncode != 0 or fields[1:2] != ["own"]:
            problems.append(f"session failed ({process.returncode}): {output.strip()}")
        if len(fields) == 4:
            windows.append((fields[0].removeprefix("DISPLAY="), float(fields[2]), float(fields[3])))
    # A number may be used again once its session has ended; two sessions
    # on one number at the same time share a display.
    for index, (name, start, end) in enumerate(windows):
        for other, other_start, other_end in windows[index + 1:]:
            if name == other and start < other_end and other_start < end:
                problems.append(f"two sessions used DISPLAY={name} at the same time")
    displays = [name for name, _, _ in windows]
    for name in set(displays):
        lock = f"/tmp/.X{name.lstrip(':')}-lock"
        if name.lstrip(":").isdigit() and os.path.exists(lock):
            # Another program may have taken the number since; only a lock
            # that names a dead process is ours to complain about.
            try:
                with open(lock, encoding="ascii") as file:
                    pid = int(file.read().strip())
                os.kill(pid, 0)
            except (ValueError, ProcessLookupError):
                problems.append(f"{lock} was left behind")
    return reports, problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--sessions", type=int, default=8)
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--hold", type=float, default=2.0,
                        help="seconds each client keeps its token on the display")
    parser.add_argument("--script", default=os.path.join(os.path.dirname(__file__), "headless-session.sh"))
    parser.add_argument("--client", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.client:
        return client(args.client, args.hold)

    failed_rounds = 0
    failed_sessions = 0
    for number in range(1, args.rounds + 1):
        reports, problems = round_of_sessions(args.script, args.sessions, args.hold)
        print(f"round {number}: " + ", ".join(reports))
        for problem in problems:
            print(f"  problem: {problem}")
        if problems:
            failed_rounds += 1
            failed_sessions += sum(1 for report in reports if not report.endswith(" own"))
    total = args.sessions * args.rounds
    print(f"{failed_rounds} of {args.rounds} rounds had a problem; "
          f"{failed_sessions} of {total} sessions did not have a display of their own")
    return 1 if failed_rounds else 0


if __name__ == "__main__":
    sys.exit(main())
