#!/bin/sh
# Says which checks a pull request needs, for the workflows. Prints
# name=true|false lines for $GITHUB_OUTPUT:
#
#   code      anything but documentation, the website and the brand book
#   rust      what CodeQL's Rust analysis reads
#   actions   the workflows
#   packages  how the packages are made, or what only their checks run
#   agents    the automation server and the checks with other clients
#
# Usage: scripts/ci-changes.sh BASE    compares BASE with HEAD
#        scripts/ci-changes.sh --all   everything is needed
#        scripts/ci-changes.sh --self-test
#
# A file it does not know counts as code. The packages are also built every
# night and for a release (docs/ci-release.md#what-runs-when).
set -eu

classify() {
    code=false rust=false actions=false packages=false agents=false
    while IFS= read -r path; do
        # docs/sandbox.md holds the reasons that the sandbox probe checks.
        case $path in
            docs/sandbox.md | docs/threat-model.md) ;;
            docs/* | site/* | branding/* | release-checks/* | *.md) continue ;;
        esac
        code=true
        case $path in
            *.rs | Cargo.toml | Cargo.lock | crates/*/Cargo.toml | .github/workflows/codeql.yml) rust=true ;;
        esac
        case $path in
            .github/*) actions=true ;;
        esac
        case $path in
            packaging/* | flatpak/* | PKGBUILD | meson* | Cargo.toml | Cargo.lock | \
            crates/*/Cargo.toml | crates/*/build.rs | crates/bitter-ui/data/* | \
            .github/workflows/packages.yml | .github/workflows/release.yml | scripts/ci-changes.sh | \
            scripts/install.sh | scripts/sandbox-probe.py | scripts/check-installed-locale.py | \
            scripts/profile-upgrade-check.py | scripts/flatpak-mcp-launcher.sh | docs/sandbox.md)
                packages=true ;;
        esac
        case $path in
            crates/bitter-agent/* | crates/bitter-cli/* | crates/bitter-ui/src/automation* | \
            crates/bitter-ui/src/window/automation* | scripts/mcp-* | Cargo.lock | .github/workflows/ci.yml)
                agents=true ;;
        esac
    done
    printf 'code=%s\nrust=%s\nactions=%s\npackages=%s\nagents=%s\n' "$code" "$rust" "$actions" "$packages" "$agents"
}

expect() {
    got=$(printf '%s\n' "$1" | classify | tr '\n' ' ')
    [ "$got" = "$2 " ] || { echo "$1: got $got, expected $2" >&2; exit 1; }
}

case ${1:-} in
    --all) printf 'code=true\nrust=true\nactions=true\npackages=true\nagents=true\n' ;;
    --self-test)
        none='code=false rust=false actions=false packages=false agents=false'
        expect docs/threat-model.md 'code=true rust=false actions=false packages=false agents=false'
        expect docs/agents.md "$none"
        expect CHANGELOG.md "$none"
        expect branding/build.py "$none"
        expect crates/bitter-ui/src/style.rs 'code=true rust=true actions=false packages=false agents=false'
        expect crates/bitter-ui/src/window/inspect.js 'code=true rust=false actions=false packages=false agents=false'
        expect docs/sandbox.md 'code=true rust=false actions=false packages=true agents=false'
        expect Cargo.lock 'code=true rust=true actions=false packages=true agents=true'
        expect .github/workflows/packages.yml 'code=true rust=false actions=true packages=true agents=false'
        expect a-new-file 'code=true rust=false actions=false packages=false agents=false'
        echo "ci-changes: ok" ;;
    '' | -*) echo "usage: $0 BASE | --all | --self-test" >&2; exit 2 ;;
    *)
        # Both sides of a rename. Read into a file first: a git error must
        # stop the script, not look like "nothing changed".
        paths=$(git -c core.quotePath=false diff --no-renames --name-only "$1" HEAD --)
        printf '%s\n' "$paths" | grep . | classify ;;
esac
