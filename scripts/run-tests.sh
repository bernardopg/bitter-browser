#!/bin/sh
# Runs the workspace's tests in parts, side by side. The tests of the browser
# share one thread in a process (WebKit's main thread), so a single
# `cargo test` leaves the other processors idle; each part is a process with a
# headless session of its own.
#
#   scripts/run-tests.sh [--wayland] [--coverage LCOV_FILE]
#
# --wayland runs on Weston instead of Xvfb. --coverage measures with
# cargo-llvm-cov and leaves the report of all parts in LCOV_FILE.
# The logs are in $BITTER_TEST_LOGS (default: a temporary directory). A part
# that fails prints its log. The parts cover every test: the last one takes
# whatever the others do not name.
set -eu

usage="usage: $0 [--wayland] [--coverage LCOV_FILE]"
session="" lcov=""
while [ $# -gt 0 ]; do
    case $1 in
        --wayland) session="--wayland --screen 1440x1000x24"; shift ;;
        --coverage) lcov=${2:?$usage}; shift 2 ;;
        *) echo "$usage" >&2; exit 2 ;;
    esac
done
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
if [ -n "${BITTER_TEST_LOGS:-}" ]; then
    logs=$BITTER_TEST_LOGS
    mkdir -p "$logs"
else
    logs=$(mktemp -d "${TMPDIR:-/tmp}/bitter-tests.XXXXXX")
fi

if [ -n "$lcov" ]; then
    cargo llvm-cov clean --workspace
    run="cargo llvm-cov --no-report --workspace --all-targets --locked"
else
    run="cargo test --workspace --locked"
fi
# Build once, before the parts would wait for each other's build. Listing the
# tests runs none.
$run -- --list > "$logs/list.log"
python3 scripts/check-threat-model.py "$logs/list.log"
listed=$(grep -c ': test$' "$logs/list.log")

# About the same time each, from 40 to 50 seconds one after another on the CI
# runners (2026-12-22). A test in two parts would only run twice.
first="window::automation::tests::a_"
mixed="$first window::console_panel window::storage_panel"
panels="window::panels window::clearing_tests"
browser="window::browser_tests app::tests"
skip="--skip window::automation"
for name in $mixed $panels $browser; do skip="$skip --skip $name"; done

part() {
    name=$1
    shift
    # shellcheck disable=SC2086
    $run -- --list "$@" > "$logs/$name.list" 2>&1 || echo "$name" >> "$logs/failed"
    # shellcheck disable=SC2086
    scripts/headless-session.sh $session -- $run -- "$@" > "$logs/$name.log" 2>&1 || echo "$name" >> "$logs/failed"
}
rm -f "$logs/failed"
# shellcheck disable=SC2086
{
    part automation window::automation --skip $first &
    part mixed $mixed &
    part panels $panels &
    part browser $browser &
    part rest $skip &
    wait
}

for name in automation mixed panels browser rest; do
    # Of each test binary that ran something. A test that starts itself again
    # in another process prints a result of its own, too.
    grep '^test result' "$logs/$name.log" | grep -v ' 0 passed; 0 failed; 0 ignored' | sed "s/^/$name: /" || true
done
if [ -s "$logs/failed" ]; then
    while read -r name; do
        echo "::group::The log of the part that failed: $name"
        cat "$logs/$name.log"
        echo "::endgroup::"
        grep -E '^test .* FAILED$|panicked at|^error' "$logs/$name.log" || true
    done < "$logs/failed"
    exit 1
fi
# No test may fall between the parts. Compare what each part was asked to run:
# the logs are no proof, as other output can break into their lines.
names() { sed -n 's/: test$//p' "$@" | sort -u; }
names "$logs/list.log" > "$logs/known"
names "$logs"/*.list > "$logs/ran"
echo "$(wc -l < "$logs/known") tests known ($listed listed), $(wc -l < "$logs/ran") in the parts"
if ! cmp -s "$logs/known" "$logs/ran"; then
    echo "these tests are in no part:" >&2
    comm -23 "$logs/known" "$logs/ran" >&2
    exit 1
fi
if [ -n "$lcov" ]; then
    cargo llvm-cov report --lcov --output-path "$lcov"
fi
