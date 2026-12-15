#!/bin/sh
# Standalone developer experiment. Only the stdio client crosses namespaces.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
test "$#" -ge 2 || { echo 'usage: mcp-js-debug.sh BITTER_CLI SCRIPT.js_OR_BUILD_DIR [--server PORT COMMAND ...]' >&2; exit 2; }
python="$here/../target/mcp-js-env/bin/python"
test -x "$python" || { echo 'Prepare target/mcp-js-env as documented in docs/agents.md' >&2; exit 2; }
export BITTER_BROWSER_KEY_STORAGE=file BITTER_OFFLINE_FILTER_LISTS=1
unset WEBKIT_INSPECTOR_SERVER WEBKIT_INSPECTOR_HTTP_SERVER
exec "$here/headless-session.sh" -- unshare --map-current-user --net --keep-caps sh -ec '
    ip link set lo up
    exec setpriv --ambient-caps=-all --inh-caps=-all "$@"
' sh "$python" "$here/mcp-js-debug.py" "$@"
