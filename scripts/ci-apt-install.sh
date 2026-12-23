#!/bin/sh
# Installs Debian packages on a GitHub-hosted Ubuntu runner, with retries.
# For CI only: it removes the runner's Microsoft package repository.
#
# Usage: scripts/ci-apt-install.sh [APT-GET-INSTALL-OPTION...] PACKAGE...
#
# With BITTER_APT_CACHE=DIR the packages are kept in DIR, and a run that finds
# them there needs no mirror (.github/actions/native-packages).
set -eu
if [ "${GITHUB_ACTIONS:-}" != true ]; then
    echo "ci-apt-install.sh changes the APT sources; it runs only on GitHub Actions" >&2
    exit 2
fi
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
# shellcheck source=packaging/linux/retry.sh
. "$root/packaging/linux/retry.sh"

# GitHub's Ubuntu images list packages.microsoft.com, which no job here
# uses. It answered "403  Forbidden" for InRelease on 2026-12-16, and
# apt-get update failed with it.
sudo grep -rlZ 'packages\.microsoft\.com' /etc/apt/sources.list.d |
    xargs -0 -r sudo rm -fv

# The runner is thrown away after the job: no index of manual pages, and no
# waiting for each file to reach the disk.
sudo rm -f /var/lib/man-db/auto-update
echo force-unsafe-io | sudo tee /etc/dpkg/dpkg.cfg.d/ci-unsafe-io >/dev/null

cache=${BITTER_APT_CACHE:-}

# Installs the packages in $cache. dpkg does it alone: apt-get would fetch the
# same versions from the mirror again. A package that must find another one
# configured first (Pre-Depends) goes in on a later round.
install_kept() {
    for round in 1 2 3; do
        if sudo env DEBIAN_FRONTEND=noninteractive \
            dpkg --install --recursive --skip-same-version "$cache" && sudo dpkg --configure -a; then
            sudo apt-get check -q
            return
        fi
        echo "Round $round left packages out" >&2
        sudo dpkg --configure -a || true
    done
    return 1
}

if [ -n "$cache" ] && [ -e "$cache/complete" ]; then
    # apt-get checked the signatures when it downloaded them. The key of the
    # cache names the runner's image, so nothing else is missing.
    if install_kept; then
        exit 0
    fi
    echo "The kept packages do not fit this runner; using the mirror" >&2
    cache=""
fi
retry sudo apt-get update -q
if [ -n "$cache" ]; then
    mkdir -p "$cache/partial"
    retry sudo apt-get install -y -q --download-only -o "Dir::Cache::archives=$cache" "$@"
    sudo rm -rf "$cache/partial" "$cache/lock"
    sudo chown -R "$(id -u):$(id -g)" "$cache"
    install_kept
    touch "$cache/complete"
else
    retry sudo apt-get install -y -q "$@"
fi
