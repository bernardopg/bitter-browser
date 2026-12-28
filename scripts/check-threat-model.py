#!/usr/bin/env python3
"""Verify every threat-model boundary against Cargo's compiled test list."""
import ast
from pathlib import Path
import re
import sys


def check(model, listing, smoke):
    tests = {line.removesuffix(": test").split("::")[-1]
             for line in listing.splitlines() if line.endswith(": test")}
    scenarios = {node.name for node in ast.parse(smoke).body if isinstance(node, ast.FunctionDef)}
    boundaries = model.split("## Boundaries\n", 1)[1].split("\n## ", 1)[0]
    rows = set()
    failures = []
    for line in boundaries.splitlines():
        if not line.lstrip().startswith("|"):
            continue
        columns = [part.strip() for part in line.strip().strip("|").split("|")]
        if columns[0] in ("Boundary", "---"):
            continue
        name = columns[0]
        if len(columns) != 4 or not name or name in rows:
            failures.append(f"Invalid or repeated boundary: {name}")
            continue
        rows.add(name)
        evidence = columns[-1]
        names = set(re.findall(r"`([a-z][a-z0-9_]*_[a-z0-9_]+)`", evidence))
        manual = "Manual check" in evidence and "`scripts/sandbox-probe.py`" in evidence
        if not names and not manual:
            failures.append(f"{name}: no regression test or manual check")
        for test in sorted(names - tests - scenarios):
            failures.append(f"{name}: missing {test}")
    if failures or not rows:
        raise SystemExit("\n".join(failures) or "Empty threat model")
    print(f"Verified {len(rows)} threat boundaries against {len(tests)} compiled test names")


if __name__ == "__main__":
    check(Path("docs/threat-model.md").read_text(), Path(sys.argv[1]).read_text(),
          Path("scripts/daily-smoke.py").read_text())
