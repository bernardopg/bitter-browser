#!/bin/sh
# WebKit's inspector has no authentication. Never expose it to the host.
set -eu
case ${1:-} in
    --coverage)
        # Reuse the instrumented workspace and merge with the preceding run.
        # Cargo cannot download anything inside the private network namespace.
        set -- cargo llvm-cov --workspace --all-targets --locked --offline \
            --no-clean --lcov --output-path "${2:?missing LCOV output path}" --
        ;;
    "")
        binary=$(cargo test -p bitter-ui --locked --no-run --message-format=json |
            python3 -c 'import sys,json
for line in sys.stdin:
    row=json.loads(line)
    if row.get("executable") and row["target"]["name"]=="bitter-ui":
        print(row["executable"])')
        test -x "$binary"
        set -- "$binary"
        ;;
    *) echo "usage: $0 [--coverage LCOV_FILE]" >&2; exit 2 ;;
esac
set -- "$@" --ignored --exact window::panels::tests::engine_breakpoints_steps_and_profiles --nocapture
# Give the inspector its own loopback device. Start the listener only after
# dropping all capabilities and only in the new network namespace.
set -- scripts/headless-session.sh -- env -u WEBKIT_INSPECTOR_SERVER \
    WEBKIT_INSPECTOR_HTTP_SERVER=127.0.0.1:17937 "$@"
if [ "${GITHUB_ACTIONS:-}" = true ] && ! unshare --map-current-user --net true 2>/dev/null; then
    # Ubuntu runners can restrict unprivileged user namespaces. Only the
    # network setup uses sudo. Run Cargo, GTK and WebKit as the runner.
    exec sudo -n unshare --net sh -ec '
        ip link set lo up
        uid=$1 gid=$2
        shift 2
        exec setpriv --reuid="$uid" --regid="$gid" --init-groups --inh-caps=-all -- "$@"
    ' sh "$(id -u)" "$(id -g)" env -i HOME="$HOME" PATH="$PATH" \
        CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
        ${CARGO_INCREMENTAL:+CARGO_INCREMENTAL="$CARGO_INCREMENTAL"} \
        GTK_A11Y=none GSK_RENDERER=cairo GDK_BACKEND=x11 "$@"
fi
exec unshare --map-current-user --net --keep-caps sh -ec '
    ip link set lo up
    exec setpriv --ambient-caps=-all --inh-caps=-all "$@"
' sh "$@"
