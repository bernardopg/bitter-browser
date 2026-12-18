"""Check the installed desktop metadata, GTK sidebar and WebKit page on X11.

Run under scripts/headless-session.sh with an optional installation prefix.
"""

import os
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

APP = "br.com.bebitterbebetter.browser.Bitter"


def check_metadata(prefix):
    desktop = (prefix / f"share/applications/{APP}.desktop").read_text().splitlines()
    xml = ET.parse(prefix / f"share/metainfo/{APP}.metainfo.xml")
    summaries = {
        node.get("{http://www.w3.org/XML/1998/namespace}lang"): node.text
        for node in xml.findall("summary")
    }
    for language, suffix, name, summary in [
        (None, "", "Web Browser", "Focused, native web browser for the Linux desktop"),
        (
            "pt-BR",
            "[pt_BR]",
            "Navegador web",
            "Navegador nativo para Linux com abas na barra lateral",
        ),
    ]:
        if (
            f"GenericName{suffix}={name}" not in desktop
            or summaries.get(language) != summary
        ):
            raise RuntimeError(
                f"Missing desktop or AppStream metadata for {language or 'English'}"
            )


def labels(node, web=False):
    role = node.get_role()
    web = web or role == Atspi.Role.DOCUMENT_WEB
    if (web and role == Atspi.Role.HEADING) or (
        not web and role == Atspi.Role.PUSH_BUTTON
    ):
        yield web, node.get_name()
    for index in range(node.get_child_count()):
        child = node.get_child_at_index(index)
        if child:
            yield from labels(child, web)


def check_window(binary, home, language, button, heading):
    config = home / "config"
    (config / "bitter-browser").mkdir(parents=True, exist_ok=True)
    (config / "bitter-browser/language").write_text(language)
    env = dict(
        os.environ,
        HOME=str(home),
        XDG_CONFIG_HOME=str(config),
        XDG_CACHE_HOME=str(home / "cache"),
        XDG_DATA_HOME=str(home / "data"),
        XDG_STATE_HOME=str(home / "state"),
        BITTER_BROWSER_KEY_STORAGE="file",
        BITTER_OFFLINE_FILTER_LISTS="1",
        GTK_A11Y="atspi",
    )
    with subprocess.Popen([binary], env=env) as browser:
        try:
            window = subprocess.check_output(
                [
                    "xdotool",
                    "search",
                    "--sync",
                    "--onlyvisible",
                    "--pid",
                    str(browser.pid),
                    "--name",
                    "^Bitter Browser$",
                ],
                text=True,
                timeout=30,
            ).splitlines()[0]
            subprocess.run(
                ["xdotool", "windowfocus", window, "key", "ctrl+b"], check=True
            )
            deadline = time.monotonic() + 30
            seen = set()
            while time.monotonic() < deadline and browser.poll() is None:
                try:
                    desktop = Atspi.get_desktop(0)
                    for index in range(desktop.get_child_count()):
                        app = desktop.get_child_at_index(index)
                        if app and app.get_process_id() == browser.pid:
                            seen = set(labels(app))
                            if {(False, button), (True, heading)} <= seen:
                                print(f"{language} — {button} / {heading}", flush=True)
                                subprocess.run(["xdotool", "key", "ctrl+q"], check=True)
                                if browser.wait(timeout=10):
                                    raise RuntimeError("Browser exited unsuccessfully")
                                return
                except GLib.Error:
                    pass  # WebKit replaces accessible objects while navigating.
                time.sleep(0.25)
            raise RuntimeError(f"Missing {button!r} or {heading!r} in {seen}")
        finally:
            if browser.poll() is None:
                browser.kill()


def main(prefix):
    check_metadata(prefix)
    # A private session bus has no user systemd instance to start the registry.
    subprocess.run(
        [
            "gdbus",
            "call",
            "--session",
            "--dest",
            "org.a11y.Bus",
            "--object-path",
            "/org/a11y/bus",
            "--method",
            "org.a11y.Bus.GetAddress",
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    registry = next(
        Path(d) / "at-spi2-registryd"
        for d in ("/usr/libexec", "/usr/lib")
        if (Path(d) / "at-spi2-registryd").exists()
    )
    with tempfile.TemporaryDirectory() as tmp, subprocess.Popen([registry]) as process:
        try:
            Atspi.init()
            binary = prefix / "bin/bitter-ui"
            check_window(
                binary, Path(tmp), "pt-BR", "Nova aba", "Nenhum favorito ainda"
            )
            check_window(binary, Path(tmp), "en-US", "New Tab", "No bookmarks yet")
        finally:
            process.terminate()


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "/usr"))
