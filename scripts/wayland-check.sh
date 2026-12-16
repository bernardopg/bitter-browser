#!/bin/sh
# TEST-02.1: the browser starts on a headless Wayland compositor. Run it in
# the Wayland mode of the headless session:
#
#   scripts/headless-session.sh --wayland -- scripts/wayland-check.sh target/debug/bitter-cli
#
# It starts the browser under automation with a temporary profile, loads a
# loopback page, reads its title, takes a picture of it, and checks that the
# browser process uses Wayland and has no X11 display.
set -eu
cli=$(realpath "${1:?usage: wayland-check.sh BITTER_CLI}")
[ -n "${WAYLAND_DISPLAY:-}" ] && [ -z "${DISPLAY:-}" ] || {
    echo "Run this in scripts/headless-session.sh --wayland" >&2
    exit 2
}
dir=$(mktemp -d)
export BITTER_AGENT_DIR="$dir/control" BITTER_OFFLINE_FILTER_LISTS=1
mkdir "$dir/site"
printf '<title>Wayland page</title><p>On Wayland</p>\n' > "$dir/site/index.html"
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
python3 -m http.server -d "$dir/site" -b 127.0.0.1 "$port" >/dev/null 2>&1 &
server=$!
# shellcheck disable=SC2329  # called by the EXIT trap
cleanup() {
    "$cli" agent stop >/dev/null 2>&1 || true
    kill "$server" 2>/dev/null || true
    rm -rf "$dir"
}
trap cleanup EXIT
base="http://127.0.0.1:$port"
"$cli" agent start --temporary --hosts "$base"
"$cli" agent goto "$base/" >/dev/null
title=$("$cli" agent eval document.title)
[ "$title" = '"Wayland page"' ] || { echo "Unexpected title: $title" >&2; exit 1; }
pid=$(pgrep -n -f "bitter-ui.*--automation") || { echo "No browser process" >&2; exit 1; }
environment=$(tr '\0' '\n' < "/proc/$pid/environ")
printf '%s\n' "$environment" | grep -qx 'GDK_BACKEND=wayland' || { echo "The browser is not on Wayland" >&2; exit 1; }
if printf '%s\n' "$environment" | grep -q '^DISPLAY='; then
    echo "The browser has an X11 display" >&2
    exit 1
fi
(cd "$dir" && "$cli" agent screenshot >/dev/null)
size=$(wc -c < "$dir/bitter-screenshot.png")
[ "$size" -gt 1000 ] || { echo "Empty screenshot" >&2; exit 1; }
echo "The browser runs on Wayland ($WAYLAND_DISPLAY): page loaded, screenshot of $size bytes."
