"""Measure the whole browser tree under scripts/headless-session.sh (X11)."""

import argparse
import csv
import os
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import psutil
from PIL import ImageGrab


class Page(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"""<title>CPU fixture</title><script>
        function hot() {
          const end = performance.now() + 18;
          while (performance.now() < end) Math.random();
        }
        setInterval(hot, 50);
        </script>""")


def xdo(*args):
    return subprocess.check_output(["xdotool", *map(str, args)], text=True).strip()


def click(x, y):
    xdo("mousemove", x, y, "click", 1)
    time.sleep(0.45)


def measure(pid):
    root = psutil.Process(pid)
    rss = pss = uss = missing = 0
    for proc in [root, *root.children(recursive=True)]:
        try:
            rss += proc.memory_info().rss
            info = proc.memory_full_info()
            pss += info.pss
            uss += info.uss
        except psutil.AccessDenied:
            missing += 1
        except psutil.NoSuchProcess:
            continue
    return (
        round(rss / 2**20, 2),
        "" if missing else round(pss / 2**20, 2),
        "" if missing else round(uss / 2**20, 2),
        missing,
    )


def run(browser, args):
    time.sleep(3)
    wid = xdo(
        "search", "--onlyvisible", "--pid", browser.pid, "--name", "Bitter Browser"
    ).splitlines()[0]
    if "1200x800" not in xdo("getwindowgeometry", wid):
        raise RuntimeError("requires the default 1200x800 browser window")
    xdo("windowfocus", wid, "key", "F12")
    time.sleep(0.8)
    click(605, 532)
    click(261, 781)
    time.sleep(2)
    xdo("mousemove", 150, 120)

    def shot(label):
        image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
        image.save(args.output.with_suffix("." + label + ".png"))
        return image.crop((980, 555, 1060, 575)).tobytes()

    base = shot("before")
    with args.output.open("w") as out:
        writer = csv.writer(out)
        writer.writerow(
            ["seconds", "phase", "rss_mib", "pss_mib", "uss_mib", "unreadable"]
        )
        writer.writerow([-1, "before", *measure(browser.pid)])
        if not args.control:
            click(1020, 565)
        xdo("mousemove", 150, 120)
        start = time.monotonic()
        for second in range(args.seconds + 31):
            time.sleep(max(0, start + second - time.monotonic()))
            if browser.poll() is not None:
                raise RuntimeError("browser exited")
            phase = "control" if args.control else "recording"
            if second > args.seconds:
                phase = "after"
            writer.writerow([second, phase, *measure(browser.pid)])
            out.flush()
            if second in (2, 35, args.seconds):
                changed = shot(str(second)) != base
                if changed == args.control:
                    raise RuntimeError("unexpected profiler button state")
            if second == args.seconds and not args.control:
                click(1020, 565)
                xdo("mousemove", 150, 120)
        if shot("after") != base:
            raise RuntimeError("profiler did not return to its initial state")
    xdo("key", "ctrl+q")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("output", type=Path)
    parser.add_argument("--seconds", type=int, default=300)
    parser.add_argument("--control", action="store_true")
    args = parser.parse_args()
    if args.seconds < 36:
        parser.error("use at least 36 seconds to exercise the old timeout")
    with (
        tempfile.TemporaryDirectory() as tmp,
        ThreadingHTTPServer(("127.0.0.1", 0), Page) as server,
    ):
        threading.Thread(target=server.serve_forever, daemon=True).start()
        env = dict(
            os.environ,
            BITTER_OFFLINE_FILTER_LISTS="1",
            BITTER_BROWSER_KEY_STORAGE="file",
        )
        for key in (
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_STATE_HOME",
        ):
            env[key] = str(Path(tmp) / key)
        with subprocess.Popen(
            [args.binary, f"http://127.0.0.1:{server.server_port}/"], env=env
        ) as browser:
            try:
                run(browser, args)
                browser.wait(timeout=8)
            finally:
                if browser.poll() is None:
                    browser.terminate()
                server.shutdown()


if __name__ == "__main__":
    main()
