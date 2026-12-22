#!/usr/bin/env python3
"""A file chooser for xdg-desktop-portal that a test answers (TEST-07.2).

`scripts/headless-session.sh --portals` registers it as the only portal
backend of the session, and the session bus starts it on first use. It
shows nothing. Every request is one JSON line in
$XDG_RUNTIME_DIR/portal-test/requests, and the answer is taken from
$XDG_RUNTIME_DIR/portal-test/answer.json:

    {"files": ["/path/to/file"]}    the person chose these files
    {"cancel": true}                the person closed the chooser

An answer is used once. Without one the request waits, as an open chooser
does, and counts as cancelled after 30 seconds.
"""

import json
import os
import time
from pathlib import Path

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

NAME = "org.freedesktop.impl.portal.desktop.bittertest"
PATH = "/org/freedesktop/portal/desktop"
METHOD = """<method name="{}">
  <arg type="o" name="handle" direction="in"/><arg type="s" name="app_id" direction="in"/>
  <arg type="s" name="parent_window" direction="in"/><arg type="s" name="title" direction="in"/>
  <arg type="a{{sv}}" name="options" direction="in"/>
  <arg type="u" name="response" direction="out"/><arg type="a{{sv}}" name="results" direction="out"/>
</method>"""
INTERFACE = ('<node><interface name="org.freedesktop.impl.portal.FileChooser">'
             + "".join(METHOD.format(name) for name in ("OpenFile", "SaveFile", "SaveFiles"))
             + "</interface></node>")
SUCCESS, CANCELLED = 0, 1
WAIT_SECONDS = 30


def called(directory, method, parameters, invocation):
    handle, app_id, _parent, title, options = parameters.unpack()
    request = {"method": method, "app_id": app_id, "title": title,
               "multiple": bool(options.get("multiple")), "directory": bool(options.get("directory")),
               "current_name": options.get("current_name"), "handle": handle}
    with (directory / "requests").open("a", encoding="utf-8") as requests:
        requests.write(json.dumps(request) + "\n")
    answer_file = directory / "answer.json"
    deadline = time.monotonic() + WAIT_SECONDS

    def answer():
        try:
            chosen = json.loads(answer_file.read_text(encoding="utf-8"))
            answer_file.unlink()
        except FileNotFoundError:
            if time.monotonic() < deadline:
                return GLib.SOURCE_CONTINUE
            chosen = {"cancel": True}
        if chosen.get("cancel"):
            result = (CANCELLED, {})
        else:
            uris = [Path(name).as_uri() for name in chosen["files"]]
            result = (SUCCESS, {"uris": GLib.Variant("as", uris)})
        invocation.return_value(GLib.Variant("(ua{sv})", result))
        return GLib.SOURCE_REMOVE

    GLib.timeout_add(50, answer)


def main():
    directory = Path(os.environ["XDG_RUNTIME_DIR"]) / "portal-test"
    directory.mkdir(mode=0o700, exist_ok=True)
    loop = GLib.MainLoop()
    interface = Gio.DBusNodeInfo.new_for_xml(INTERFACE).interfaces[0]

    def acquired(connection, _name):
        connection.register_object(
            PATH, interface,
            lambda _bus, _sender, _path, _interface, method, parameters, invocation:
            called(directory, method, parameters, invocation))

    Gio.bus_own_name(Gio.BusType.SESSION, NAME, Gio.BusNameOwnerFlags.NONE, acquired, None,
                     lambda *_: loop.quit())
    loop.run()


if __name__ == "__main__":
    main()
