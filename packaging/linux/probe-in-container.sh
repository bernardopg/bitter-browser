#!/bin/sh
# Checks the web process sandbox of an installed package in a container of
# its distribution (SEC-01, docs/sandbox.md). Run on a machine with Docker,
# from anywhere:
#
#   packaging/linux/probe-in-container.sh IMAGE deb|rpm|pacman|tarball VERSION PKG_DIR [REPORT.json]
#
# It works in three steps, and the split is the point:
#
# 1. As root, with the container's usual confinement: install the package
#    and the tools (test-install.sh with BITTER_KEEP_FOR_PROBE=1), then keep
#    the result as an image.
# 2. As the user `probe`, in a container that lets bubblewrap work: start
#    the browser and run scripts/sandbox-probe.py.
# 3. Remove the package from a fresh copy of the installed image under
#    normal Docker confinement. Never run the package manager in step 2.
#
# bubblewrap makes namespaces and mounts /proc, which a container forbids
# unless it runs with `seccomp=unconfined` and `systempaths=unconfined`, and,
# on a host with AppArmor such as Ubuntu, `apparmor=unconfined`: Docker's
# default profile refuses every mount ("bwrap: Failed to make / slave:
# Permission denied"). On a host without AppArmor Docker ignores it. The
# second option also makes /proc/sys writable. Root in such a container
# changes kernel settings of the HOST: on 2026-12-12 the scripts of
# distribution packages, run as root with these options, set
# kernel.core_pattern, kernel.sysrq and vm.max_map_count on the developer's
# machine. So nothing runs as root with them: step 2 starts as `probe`, who
# cannot write there. The script still compares the host's settings before
# and after and fails if one changed.
set -eu

image=${1:?usage: probe-in-container.sh IMAGE FORMAT VERSION PKG_DIR [REPORT.json]}
format=${2:?}
version=${3:?}
pkgs=$(realpath "${4:?}")
report=${5:-}
source=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
name="bitter-probe-$$"
out=$(mktemp -d "${TMPDIR:-/tmp}/bitter-probe.XXXXXX")
# The container's user has another number than the caller's.
chmod 777 "$out"

host_settings() {
    for key in kernel/core_pattern kernel/sysrq kernel/printk kernel/kptr_restrict \
        kernel/dmesg_restrict kernel/yama/ptrace_scope vm/max_map_count vm/mmap_min_addr \
        fs/suid_dumpable fs/protected_symlinks; do
        printf '%s=%s\n' "$key" "$(cat "/proc/sys/$key" 2>/dev/null || echo absent)"
    done
}
before=$(host_settings)

# shellcheck disable=SC2329  # called by the EXIT trap
cleanup() {
    docker rm -f "$name" >/dev/null 2>&1 || true
    docker rmi -f "$name" >/dev/null 2>&1 || true
    rm -rf "$out"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

case $format in
    tarball) prefix=/usr/local ;;
    *) prefix=/usr ;;
esac

echo "Step 1: install $format $version on $image"
docker run --name "$name" -e BITTER_KEEP_FOR_PROBE=1 \
    -v "$source:/src:ro" -v "$pkgs:/pkgs:ro" "$image" \
    sh /src/packaging/linux/test-install.sh "$format" "$version" /pkgs
docker commit "$name" "$name" >/dev/null
docker rm "$name" >/dev/null

echo "Step 2: probe the installed browser as the user probe"
status=0
docker run --rm --user probe -e HOME=/home/probe -e GDK_BACKEND=x11 \
    --security-opt seccomp=unconfined --security-opt systempaths=unconfined \
    --security-opt apparmor=unconfined \
    -v "$source:/src:ro" -v "$out:/out" "$name" \
    sh -c 'system=$(sed -n "s/^PRETTY_NAME=\"\{0,1\}\([^\"]*\)\"\{0,1\}$/\1/p" /etc/os-release)
        exec /src/scripts/headless-session.sh -- python3 /src/scripts/sandbox-probe.py "$1/bin/bitter-ui" \
            --label "$2 package on $system ($(uname -m)), image $3" --json /out/sandbox-probe.json' \
    probe "$prefix" "$format" "$image" || status=$?

if [ -n "$report" ] && [ -s "$out/sandbox-probe.json" ]; then
    cp "$out/sandbox-probe.json" "$report"
fi

echo "Step 3: check removal with normal container confinement"
docker run --rm -v "$source:/src:ro" "$name" \
    sh /src/packaging/linux/test-uninstall.sh "$format" "$version" || status=$?

after=$(host_settings)
if [ "$before" != "$after" ]; then
    echo "The containers changed kernel settings of this machine:" >&2
    printf '%s\n' "$before" > "$out/before"
    printf '%s\n' "$after" > "$out/after"
    diff "$out/before" "$out/after" >&2 || true
    exit 3
fi
exit "$status"
