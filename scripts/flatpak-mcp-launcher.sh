#!/bin/sh
# Test adapter for mcp-debug-check.py. Its parent owns the stdio pipes.
# headless-session.sh uses private XDG data, so locate the installation
# separately. No access to a host control socket or user keyring is needed.
set -eu
export FLATPAK_USER_DIR="${FLATPAK_USER_DIR:-$HOME/.local/share/flatpak}"
# flatpak-spawn refuses its arguments in a locale the runtime does not have
# (docs/sandbox.md#findings), and a test installation has no Locale extension.
export LC_ALL=C.UTF-8
exec flatpak run --user --command=bitter-cli \
  --env=BITTER_OFFLINE_FILTER_LISTS=1 \
  --env=BITTER_BROWSER_KEY_STORAGE=file --env=BITTER_AGENT_DIR=/tmp/bitter-test-mcp \
  br.com.bebitterbebetter.browser.Bitter "$@"
