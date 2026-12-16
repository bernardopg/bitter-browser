#!/bin/sh
# Installs Debian packages on a GitHub-hosted Ubuntu runner, with retries.
# For CI only: it removes the runner's Microsoft package repository.
#
# Usage: scripts/ci-apt-install.sh [APT-GET-INSTALL-OPTION...] PACKAGE...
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
retry sudo apt-get update -q
retry sudo apt-get install -y "$@"
