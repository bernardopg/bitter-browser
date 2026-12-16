#!/bin/sh
# Run under headless-session.sh. No login, model turn or real client config.
set -eu
cli=$(realpath "${1:?usage: mcp-claude-check.sh BITTER_CLI}")
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
cd "$scratch"
export HOME="$scratch" CLAUDE_CONFIG_DIR="$scratch/config" BITTER_AGENT_DIR="$scratch/control"
mkdir -m 700 "$CLAUDE_CONFIG_DIR" "$BITTER_AGENT_DIR"
# Claude skips the connection check outside a trusted folder. Only the
# disposable, empty folder is trusted, never the checkout under test.
python3 - <<'PY'
import json
import os

with open("config/.claude.json", "w") as config:
    json.dump({"projects": {os.getcwd(): {"hasTrustDialogAccepted": True}}}, config)
PY
claude mcp add --scope user bitter-browser -- "$cli" agent mcp --temporary --own --headless
claude mcp list | grep 'bitter-browser:.*Connected'
