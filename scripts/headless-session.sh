#!/bin/sh
# Run a command in a throwaway headless desktop session: Xvfb for the display,
# dbus-run-session for the session bus, and a private XDG_RUNTIME_DIR.
#
#   scripts/headless-session.sh [--screen WxHxD] [--wayland | --broadway] [--portals] [--] command [args...]
#
# Each session starts an Xvfb of its own on a free display number (:99 and
# up), with a fresh MIT-MAGIC-COOKIE in the private runtime directory, and
# stops it at exit. The X server's lock file (/tmp/.X<n>-lock, taken with an
# atomic link()) decides which session gets a number, so sessions started at
# the same moment never share a display; a session that loses tries the next
# number. Neither `xvfb-run -a` nor `Xvfb -displayfd` is used: Debian's
# xvfb-run picks the number before Xvfb takes the lock, and -displayfd turns
# the lock off, so Xvfb then replaces the socket of any display whose server
# has no abstract socket (Hyprland's Xwayland on :0) and deletes it at exit.
# --screen sets the screen (X11 defaults to 1280x1024x24). scripts/headless-session-check.py
# checks that parallel sessions get displays of their own.
#
# --wayland runs a headless Weston compositor (kiosk shell, no screen, no
# input devices) instead of Xvfb, and sets GDK_BACKEND=wayland. BITTER_WESTON
# names another Weston executable. The default matches CI (1440x1000x24).
#
# --broadway runs GTK's Broadway display daemon (gtk4-broadwayd) instead of
# Xvfb, and sets GDK_BACKEND=broadway and BROADWAY_DISPLAY. This is the
# display the browser's headless mode uses where Xvfb is missing. The
# daemon's web side gets a Unix socket in the private runtime directory, so
# it opens no TCP port. BITTER_BROADWAYD names another daemon executable.
#
# --portals replaces every desktop portal backend with
# scripts/portal-backend.py, a file chooser that a test answers. It needs
# xdg-desktop-portal and Python's GObject bindings. The other portals that
# need a backend (printing, notifications) do not work in that session.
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

usage="usage: $0 [--screen WxHxD] [--wayland | --broadway] [--portals] [--] command [args...]"
screen=""
wayland=""
broadway=""
portals=""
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
        --portals)
            portals=1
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
    # A program that the session's bus started can leave directories without
    # write permission, such as a desktop shell's unpacked files. rm cannot
    # empty those, and the whole directory stayed behind (2026-12-24).
    find "$runtime" -xdev -type d ! -perm -u=rwx -exec chmod u+rwx {} \; 2>/dev/null || true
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
if [ -n "$portals" ]; then
    # The portal reads its backends and its preferences from this
    # directory alone, and the
    # session bus finds how to start ours below XDG_DATA_HOME. Both are in
    # the private runtime directory, so no other session sees them.
    backend=org.freedesktop.impl.portal.desktop.bittertest
    here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
    export XDG_DESKTOP_PORTAL_DIR="$runtime/portals"
    mkdir -m 700 "$XDG_DESKTOP_PORTAL_DIR" "$runtime/portal-test"
    mkdir -p "$XDG_DATA_HOME/dbus-1/services"
    printf '[portal]\nDBusName=%s\nInterfaces=org.freedesktop.impl.portal.FileChooser;\nUseIn=bittertest\n' "$backend" \
        > "$XDG_DESKTOP_PORTAL_DIR/bittertest.portal"
    printf '[D-BUS Service]\nName=%s\nExec=/usr/bin/python3 "%s/portal-backend.py"\n' "$backend" "$here" \
        > "$XDG_DATA_HOME/dbus-1/services/$backend.service"
    printf '[preferred]\ndefault=bittertest\n' > "$XDG_DESKTOP_PORTAL_DIR/portals.conf"
fi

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
    # Weston rejects clients larger than the output. The Network and Storage
    # tests request 1400px to exercise their wide layout.
    size=${screen:-1440x1000x24}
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
else
    # An X server of the session's own; see the top of this file.
    command -v Xvfb >/dev/null 2>&1 || { echo "headless-session.sh needs Xvfb" >&2; exit 2; }
    command -v xauth >/dev/null 2>&1 || { echo "headless-session.sh needs xauth" >&2; exit 2; }
    size=${screen:-1280x1024x24}
    # The server reads every cookie of its -auth file, whatever display the
    # entry names, so the file can be written before the number is known.
    touch "$runtime/xvfb-auth" "$runtime/Xauthority"
    cookie=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')
    xauth -q -f "$runtime/xvfb-auth" add :0 . "$cookie"
    # Where setpriv can, the kernel stops the server when this script dies,
    # also when it is killed with SIGKILL and cannot clean up.
    stop_with_us=""
    if setpriv --pdeathsig TERM true 2>/dev/null; then
        stop_with_us="setpriv --pdeathsig TERM --"
    fi
    # Xvfb started with SIGUSR1 ignored sends SIGUSR1 to its parent when it
    # accepts connections.
    ready=""
    trap 'ready=1' USR1
    # A finished child stays a zombie until `wait`, and kill -0 still
    # reaches it.
    running() {
        [ -r "/proc/$1/stat" ] && [ "$(sed 's/^.*) \(.\).*$/\1/' "/proc/$1/stat")" != Z ]
    }
    # Whether server $1 holds a listening socket of display $2. The SIGUSR1
    # never arrives when this script is process 1 of a container (the
    # sandbox probe runs it so, 2026-12-16), so the socket decides too. Only
    # the server's own socket counts: one that lost the number to another
    # session still runs for a moment while the winner already listens.
    listening() {
        inodes=$(awk -v name="/tmp/.X11-unix/X$2" \
            '$8 == name || $8 == "@" name { print $7 }' /proc/net/unix 2>/dev/null)
        [ -n "$inodes" ] || return 1
        for fd in /proc/"$1"/fd/*; do
            link=$(readlink "$fd" 2>/dev/null) || continue
            for inode in $inodes; do
                [ "$link" = "socket:[$inode]" ] && return 0
            done
        done
        return 1
    }
    number=99
    while :; do
        if [ "$number" -gt 599 ]; then
            echo "No free X display between :99 and :599" >&2
            exit 1
        fi
        # Skip a number that has a lock file or a live socket. Some servers
        # (Xvfb -displayfd, Xwayland) take a display without a lock file.
        if [ -e "/tmp/.X$number-lock" ] ||
            grep -q "/tmp/.X11-unix/X$number\$" /proc/net/unix 2>/dev/null; then
            number=$((number + 1))
            continue
        fi
        ready=""
        # shellcheck disable=SC2086  # $stop_with_us is a command prefix
        (trap '' USR1; exec $stop_with_us Xvfb ":$number" -screen 0 "$size" \
            -nolisten tcp -auth "$runtime/xvfb-auth") >"$runtime/xvfb.log" 2>&1 &
        compositor=$!
        tries=0
        while [ -z "$ready" ] && running "$compositor" && [ "$tries" -lt 600 ]; do
            if listening "$compositor" "$number"; then
                ready=1
                break
            fi
            tries=$((tries + 1))
            sleep 0.05
        done
        if [ -n "$ready" ] && ! grep -q "Failed to establish all listening sockets" "$runtime/xvfb.log"; then
            break
        fi
        kill "$compositor" 2>/dev/null || true
        wait "$compositor" 2>/dev/null || true
        compositor=""
        # Another session took the number first: try the next one.
        if [ -n "$ready" ] || grep -q -e "already active" -e "listening sockets" "$runtime/xvfb.log"; then
            number=$((number + 1))
            continue
        fi
        echo "Xvfb did not start:" >&2
        cat "$runtime/xvfb.log" >&2 2>/dev/null || true
        exit 1
    done
    xauth -q -f "$runtime/Xauthority" add ":$number" . "$cookie"
    DISPLAY=":$number" XAUTHORITY="$runtime/Xauthority" \
        dbus-run-session -- "$@" || status=$?
fi
exit "$status"
