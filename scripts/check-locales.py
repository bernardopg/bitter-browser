#!/usr/bin/env python3
"""Check English catalog lookups and direct GTK text before building."""
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "crates/bitter-ui/src"
CATALOG = json.loads((ROOT / "locales/en-US.json").read_text())
LOOKUP = re.compile(r'\btr\(\s*("(?:[^"\\]|\\.)*")')
WIDGET = re.compile(
    r'(?:\.(?:set_)?(?:title|subtitle|label|tooltip_text|description|button_label|'
    r'accept_label|placeholder_text|toast|heading|body)\(|'
    r'(?:Toast|Label|Button)::(?:new|with_label)\(|Property::Label\()'
    r'\s*(?:Some\()?\s*"([A-Za-z][^"\n]*)"'
)
NAMES = {"Bitter Browser", "Bitter DevTools", "JavaScript", "DOM"}


def problems(path):
    text = path.read_text().split("mod tests {", 1)[0]
    for found in WIDGET.finditer(text):
        if found[1] not in NAMES:
            yield found[1], "wrap the label in tr()"
    for found in LOOKUP.finditer(re.sub(r"\\\n\s*", "", text)):
        value = json.loads(found[1])
        if value not in CATALOG:
            yield value, "missing English key"


def main():
    failed = False
    for path in sorted(UI.rglob("*.rs")):
        if path.stem.endswith("tests") or "test_support" in path.parts:
            continue
        for text, reason in problems(path):
            print(f"{path.relative_to(ROOT)}: {reason}: {text!r}", file=sys.stderr)
            failed = True
    if not failed:
        print(f"Checked GTK literals and English lookups against {len(CATALOG)} keys")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
