#!/bin/sh
# Runs the MCP server against the reference client of the official MCP
# Inspector, over standard input and output and over HTTP.
#
# Usage: scripts/headless-session.sh -- scripts/mcp-inspector-check.sh BITTER_CLI
#
# It starts a headless browser with a temporary profile and a control
# directory of its own, so no browser of yours is reached, and stops it at
# the end. It needs Node.js; the Inspector is fetched with npx.
set -eu

cli=$(realpath "${1:?usage: mcp-inspector-check.sh BITTER_CLI}")
inspector="@modelcontextprotocol/inspector@${MCP_INSPECTOR_VERSION:-2.18.0}"
# Short: the path of a Unix socket has a limit.
dir=$(mktemp -d /tmp/bb-insp.XXXXXX)
export BITTER_AGENT_DIR="$dir"
http=

finish() {
    [ -z "$http" ] || kill "$http" 2>/dev/null || true
    "$cli" agent stop >/dev/null 2>&1 || true
    rm -rf "$dir"
}
trap finish EXIT

"$cli" agent start --headless --temporary >/dev/null
"$cli" agent goto about:blank >/dev/null

failed=0
# check NAME PATTERN ARGUMENTS...: the Inspector's output must have PATTERN.
check() {
    name=$1
    pattern=$2
    shift 2
    if output=$(npx -y "$inspector" --cli "$@" 2>&1) && printf '%s' "$output" | grep -q -- "$pattern"; then
        echo "ok    $name"
    else
        echo "FAIL  $name"
        printf '%s\n' "$output" | tail -n 15
        failed=1
    fi
}

# Programs that start an MCP server give it few environment variables:
# the Inspector passes this one on. --shared: the servers read the tab
# opened above, not only tabs of their own.
stdio() {
    name=$1
    pattern=$2
    shift 2
    check "$name" "$pattern" -e "BITTER_AGENT_DIR=$dir" "$cli" agent mcp --no-start --shared "$@"
}

stdio "tools/list" '"browser_snapshot"' --method tools/list
stdio "tools/call" 'about:blank' --method tools/call --tool-name browser_tabs
stdio "resources/list" 'bitter-agent://tabs' --method resources/list
stdio "resources/read" 'about:blank' --method resources/read --uri bitter-agent://tabs
stdio "prompts/list" '"read_page"' --method prompts/list
stdio "prompts/get" 'browser_goto' --method prompts/get --prompt-name read_page \
    --prompt-args url=http://127.0.0.1/

"$cli" agent mcp --http 0 --no-start --shared 2>"$dir/http.log" >/dev/null &
http=$!
tries=0
until grep -q 'is in' "$dir/http.log" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -lt 100 ] || { echo "FAIL  the HTTP transport did not start"; exit 1; }
    python3 -c 'import time; time.sleep(0.1)'
done
url=$(sed -n 's/^MCP over HTTP: //p' "$dir/http.log")
token=$(cat "$dir/mcp-http.token")
check "tools/list over HTTP" '"browser_snapshot"' "$url" --transport http \
    --header "Authorization: Bearer $token" --method tools/list
check "tools/call over HTTP" 'about:blank' "$url" --transport http \
    --header "Authorization: Bearer $token" --method tools/call --tool-name browser_tabs

exit "$failed"
