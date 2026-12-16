#!/bin/sh
# Run a command in a throwaway headless desktop session: Xvfb for the display,
# dbus-run-session for the session bus, and a private XDG_RUNTIME_DIR.
#
#   scripts/headless-session.sh [--screen WxHxD] [--wayland | --broadway] [--] command [args...]
#
# --wayland runs a headless Weston compositor (kiosk shell, no screen, no
# input devices) instead of Xvfb, and sets GDK_BACKEND=wayland. BITTER_WESTON
# names another Weston executable.
#
# --broadway runs GTK's Broadway display daemon (gtk4-broadwayd) instead of
# Xvfb, and sets GDK_BACKEND=broadway and BROADWAY_DISPLAY. This is the
# display the browser's headless mode uses where Xvfb is missing. The
# daemon's web side gets a Unix socket in the private runtime directory, so
# it opens no TCP port. BITTER_BROADWAYD names another daemon executable.
#
# The two protections below hold in every mode.
#
# Why the private runtime directory matters: dbus-run-session starts a new
# bus, but the services it activates (xdg-document-portal, xdg-desktop-portal
# and its backends) inherit XDG_RUNTIME_DIR. On a developer machine that is
# /run/user/<uid>, shared with the real desktop session. The test session's
# document portal then takes over /run/user/<uid>/doc and unmounts it when the
# session ends. The desktop's own xdg-document-portal exits with status 21 and
# stays failed, so Flatpak apps lose file access until the next login.
# Inheriting XDG_CURRENT_DESKTOP=Hyprland also made the test bus start
# xdg-desktop-portal-hyprland, which crashes without a compositor and leaves a
# coredump on every run. CI runners have no desktop session, so they never saw
# either problem.
set -eu

usage="usage: $0 [--screen WxHxD] [--wayland | --broadway] [--] command [args...]"
screen=""
wayland=""
broadway=""
while [ $# -gt 0 ]; do
    case $1 in
        --screen)
            [ $# -ge 2 ] || { echo "$usage" >&2; exit 2; }
            screen="$2"
            shift 2
            ;;
        --wayland)
            wayland=1
            shift
            ;;
        --broadway)
            broadway=1
            shift
            ;;
        --)
            shift
            break
            ;;
        *) break ;;
    esac
done
[ $# -gt 0 ] || { echo "$usage" >&2; exit 2; }
[ -z "$wayland" ] || [ -z "$broadway" ] || { echo "$usage" >&2; exit 2; }

runtime="$(mktemp -d "${TMPDIR:-/tmp}/bitter-runtime.XXXXXX")"
chmod 700 "$runtime"
compositor=""
# shellcheck disable=SC2329  # called by the EXIT trap
cleanup() {
    if [ -n "$compositor" ]; then
        kill "$compositor" 2>/dev/null || true
        wait "$compositor" 2>/dev/null || true
    fi
    # A document portal that is still alive keeps a FUSE mount at
    # $runtime/doc. Its files map to real user files, so unmount it first
    # and never let rm cross into another file system.
    if command -v fusermount3 >/dev/null 2>&1; then
        fusermount3 -u -z "$runtime/doc" 2>/dev/null || true
    fi
    rm -rf --one-file-system "$runtime" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT TERM

export XDG_RUNTIME_DIR="$runtime"
# The portal processes on this bus also consult the user's portal backend
# preferences and store permissions outside XDG_RUNTIME_DIR. Keep both in
# the headless session and use the GTK backend where it is available.
export XDG_CONFIG_HOME="$runtime/config"
export XDG_DATA_HOME="$runtime/data"
mkdir -p "$XDG_CONFIG_HOME/xdg-desktop-portal" "$XDG_DATA_HOME"
printf '[preferred]\ndefault=gtk\n' > "$XDG_CONFIG_HOME/xdg-desktop-portal/portals.conf"

# Keep profile keys out of any keyring. A desktop's keyring daemon is
# activatable on the new bus too, and it would open the developer's real
# keyring files and ask for their password. `file` keeps each test
# profile's key next to its databases instead; set `password` to test the
# password windows.
export BITTER_BROWSER_KEY_STORAGE="${BITTER_BROWSER_KEY_STORAGE:-file}"
# Nothing from the desktop session may leak into the test session.
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS HYPRLAND_INSTANCE_SIGNATURE \
    SWAYSOCK XDG_CURRENT_DESKTOP XDG_SESSION_DESKTOP XDG_SESSION_TYPE \
    DESKTOP_SESSION

status=0
if [ -n "$wayland" ]; then
    # A compositor of the session's own, with its socket in the private
    # runtime directory: nothing reaches the desktop's display.
    unset DISPLAY
    size=${screen:-1280x1024x24}
    width=${size%%x*}
    rest=${size#*x}
    height=${rest%%x*}
    weston=${BITTER_WESTON:-weston}
    command -v "$weston" >/dev/null 2>&1 || { echo "--wayland needs Weston ($weston)" >&2; exit 2; }
    "$weston" --backend=headless --shell=kiosk --socket=wayland-bitter \
        --width="$width" --height="$height" --idle-time=0 \
        --log="$runtime/weston.log" &
    compositor=$!
    tries=0
    until [ -S "$runtime/wayland-bitter" ]; do
        tries=$((tries + 1))
        if [ "$tries" -gt 100 ] || ! kill -0 "$compositor" 2>/dev/null; then
            echo "Weston did not start:" >&2
            cat "$runtime/weston.log" >&2 2>/dev/null || true
            exit 1
        fi
        sleep 0.1
    done
    WAYLAND_DISPLAY=wayland-bitter GDK_BACKEND=wayland \
        dbus-run-session -- "$@" || status=$?
elif [ -n "$broadway" ]; then
    # Display :1 of the private runtime directory: the daemon listens on
    # broadway2.socket there, and GTK finds it through XDG_RUNTIME_DIR.
    unset DISPLAY
    broadwayd=${BITTER_BROADWAYD:-gtk4-broadwayd}
    command -v "$broadwayd" >/dev/null 2>&1 || { echo "--broadway needs $broadwayd" >&2; exit 2; }
    "$broadwayd" --unixsocket "$runtime/broadway-web.socket" :1 \
        >"$runtime/broadwayd.log" 2>&1 &
    compositor=$!
    tries=0
    until [ -S "$runtime/broadway2.socket" ]; do
        tries=$((tries + 1))
        if [ "$tries" -gt 100 ] || ! kill -0 "$compositor" 2>/dev/null; then
            echo "The Broadway daemon did not start:" >&2
            cat "$runtime/broadwayd.log" >&2 2>/dev/null || true
            exit 1
        fi
        sleep 0.1
    done
    BROADWAY_DISPLAY=:1 GDK_BACKEND=broadway \
        dbus-run-session -- "$@" || status=$?
elif [ -n "$screen" ]; then
    xvfb-run -a -s "-screen 0 $screen" dbus-run-session -- "$@" || status=$?
else
    xvfb-run -a dbus-run-session -- "$@" || status=$?
fi
exit "$status"
