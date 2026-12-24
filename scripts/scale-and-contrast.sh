#!/bin/sh
# Takes the screenshots of UI-06.4: the window, its panels, menus and
# dialogs, every page of Preferences and the internal pages, at 100% and
# 200%, light and dark, with and without high contrast.
#
#   scripts/scale-and-contrast.sh FOLDER
#
# FOLDER gets one directory for each of the eight looks and one contact
# sheet beside it. At 100% the window is 1440 by 900; at 200% it is 960 by
# 540, what a Full HD screen has left. Each look also runs the check of
# window::a11y_tests: a control outside the window fails it.
# It needs ImageMagick, and the packages of the display tests (AGENTS.md).
set -eu

out=${1:?usage: $0 FOLDER}
mkdir -p "$out"
out=$(realpath "$out")
cd "$(dirname -- "$0")/.."

binary=$(cargo test -p bitter-ui --locked --no-run --message-format=json | python3 -c '
import json, sys
for line in sys.stdin:
    found = json.loads(line)
    if found.get("executable") and found["profile"]["test"]:
        print(found["executable"])' | tail -n 1)

look() {
    scale=$1 width=$2 height=$3 color=$4 contrast=$5
    name="$((scale * 100))-$color$([ "$contrast" = 0 ] || echo -high-contrast)"
    rm -rf "${out:?}/$name"
    mkdir "$out/$name"
    if ! env BITTER_TEST_ACCESSIBILITY_TREE=1 GTK_A11Y=atspi LANGUAGE=en \
        GDK_BACKEND=x11 GSK_RENDERER=cairo GDK_SCALE="$scale" \
        BITTER_TEST_ROOM="${width}x$height" BITTER_TEST_SCREENSHOTS="$out/$name" \
        ADW_DEBUG_COLOR_SCHEME="prefer-$color" ADW_DEBUG_HIGH_CONTRAST="$contrast" \
        scripts/headless-session.sh --screen "$((width * scale))x$((height * scale))x24" -- \
        timeout 240s "$binary" --exact window::a11y_tests::the_room_on_the_screen \
        --ignored --nocapture --test-threads=1 > "$out/$name.log" 2>&1; then
        echo "$name failed:" >&2
        grep -A12 "panicked at" "$out/$name.log" >&2 || tail -n 5 "$out/$name.log" >&2
        touch "$out/failed"
    fi
    montage -font DejaVu-Sans -label '%t' "$out/$name"/*.png -tile 6x -geometry 640x400+8+8 "$out/$name.png"
    echo "$name: $(find "$out/$name" -name '*.png' | wc -l) screenshots"
}

rm -f "$out/failed"
# Four at a time: each one is a browser with its web processes.
for contrast in 0 1; do
    for color in light dark; do
        look 1 1440 900 "$color" "$contrast" &
        look 2 960 540 "$color" "$contrast" &
    done
    wait
done
[ ! -e "$out/failed" ]
