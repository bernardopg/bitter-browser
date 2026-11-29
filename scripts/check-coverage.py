#!/usr/bin/env python3
"""Checks line coverage against the recorded floors (the coverage ratchet).

    scripts/check-coverage.py lcov.info            # compare with the floors
    scripts/check-coverage.py lcov.info --update   # raise floors to the measurement
    scripts/check-coverage.py --self-test

The floors are in scripts/coverage-floors.json: one for the workspace and one
per crate, in percent of lines. A measurement below a floor fails; the
`tolerance` absorbs small differences between machines. Floors only go up:
`--update` never lowers one, so a regression has to be fixed or the floor
lowered by hand in a reviewed change that says why.

Files listed under `exclude` are left out of every number. Each entry gives
the reason, so the exclusion list is documented where it is enforced.
"""

import argparse
import json
import math
import pathlib
import sys

FLOORS = pathlib.Path(__file__).with_name("coverage-floors.json")


def read_lcov(text):
    """Returns {source file: (lines found, lines hit)} from LCOV text."""
    files, name, found, hit = {}, None, 0, 0
    for line in text.splitlines():
        if line.startswith("SF:"):
            name, found, hit = line[3:].strip(), 0, 0
        elif line.startswith("DA:") and name is not None:
            found += 1
            fields = line[3:].split(",")
            if len(fields) > 1 and fields[1].strip() not in ("0", "-"):
                hit += 1
        elif line == "end_of_record" and name is not None:
            previous = files.get(name, (0, 0))
            files[name] = (previous[0] + found, previous[1] + hit)
            name = None
    return files


def crate_of(path):
    """`crates/<name>/…` gives the crate name; other paths have none."""
    parts = pathlib.PurePosixPath(path.replace("\\", "/")).parts
    for index, part in enumerate(parts[:-1]):
        if part == "crates" and index + 1 < len(parts) - 1:
            return parts[index + 1]
    return None


def relative(path):
    """The path from `crates/` on, as the exclusion list spells it."""
    normalized = path.replace("\\", "/")
    index = normalized.rfind("crates/")
    return normalized[index:] if index >= 0 else normalized


def measure(files, exclude=()):
    """Returns ({crate: percent}, workspace percent, {crate: (found, hit)})."""
    totals = {}
    for path, (found, hit) in files.items():
        crate = crate_of(path)
        if crate is None or relative(path) in exclude:
            continue
        crate_found, crate_hit = totals.get(crate, (0, 0))
        totals[crate] = (crate_found + found, crate_hit + hit)
    percent = lambda found, hit: 100.0 * hit / found if found else 100.0
    crates = {crate: percent(*counts) for crate, counts in totals.items()}
    found = sum(counts[0] for counts in totals.values())
    hit = sum(counts[1] for counts in totals.values())
    return crates, percent(found, hit), totals


def compare(crates, workspace, floors):
    """Returns the list of problems; an empty list means the check passes."""
    tolerance = float(floors.get("tolerance", 0.0))
    problems = []
    if workspace + tolerance < floors["workspace"]:
        problems.append(
            f"workspace: {workspace:.2f}% is below the floor of {floors['workspace']:.2f}%")
    for crate, floor in sorted(floors.get("crates", {}).items()):
        if crate not in crates:
            problems.append(f"{crate}: has a floor but was not measured")
        elif crates[crate] + tolerance < floor:
            problems.append(f"{crate}: {crates[crate]:.2f}% is below the floor of {floor:.2f}%")
    for crate in sorted(set(crates) - set(floors.get("crates", {}))):
        problems.append(f"{crate}: is measured but has no floor; add one")
    return problems


def raised(crates, workspace, floors):
    """The floors after a measurement: each is the larger of old and new,
    rounded down to one decimal so a rerun does not sit exactly on it."""
    down = lambda value: math.floor(value * 10) / 10
    result = dict(floors)
    result["workspace"] = max(floors.get("workspace", 0.0), down(workspace))
    result["crates"] = {
        crate: max(floors.get("crates", {}).get(crate, 0.0), down(percent))
        for crate, percent in sorted(crates.items())
    }
    return result


def report(crates, workspace, totals, floors):
    width = max([len("workspace")] + [len(crate) for crate in crates])
    print(f"{'':{width}}  lines   covered  floor")
    for crate in sorted(crates):
        found, _ = totals[crate]
        floor = floors.get("crates", {}).get(crate)
        floor_text = f"{floor:.1f}%" if floor is not None else "none"
        print(f"{crate:{width}}  {found:5}  {crates[crate]:6.2f}%  {floor_text}")
    found = sum(counts[0] for counts in totals.values())
    print(f"{'workspace':{width}}  {found:5}  {workspace:6.2f}%  {floors['workspace']:.1f}%")


def self_test():
    lcov = "\n".join([
        "SF:/build/crates/alpha/src/lib.rs", "DA:1,1", "DA:2,0", "DA:3,5", "DA:4,2",
        "LF:4", "LH:3", "end_of_record",
        "SF:/build/crates/alpha/src/main.rs", "DA:1,0", "DA:2,0", "end_of_record",
        "SF:/build/crates/beta/src/lib.rs", "DA:1,1", "DA:2,1", "end_of_record",
        "SF:/build/crates/alpha/src/lib.rs", "DA:9,1", "end_of_record",
        "SF:/usr/lib/rustlib/src/core.rs", "DA:1,0", "end_of_record",
        "SF:/build/crates/odd.rs", "DA:1,0", "end_of_record",
    ])
    files = read_lcov(lcov)
    assert files["/build/crates/alpha/src/lib.rs"] == (5, 4), files
    assert crate_of("/build/crates/alpha/src/lib.rs") == "alpha"
    assert crate_of("crates\\beta\\src\\lib.rs") == "beta"
    assert crate_of("/usr/lib/rustlib/src/core.rs") is None
    assert crate_of("/build/crates/odd.rs") is None
    assert relative("/build/crates/alpha/src/main.rs") == "crates/alpha/src/main.rs"

    crates, workspace, totals = measure(files)
    assert totals == {"alpha": (7, 4), "beta": (2, 2)}, totals
    assert round(crates["alpha"], 2) == 57.14 and crates["beta"] == 100.0
    assert round(workspace, 2) == 66.67

    # An excluded file leaves every number.
    crates, workspace, totals = measure(files, exclude={"crates/alpha/src/main.rs"})
    assert totals["alpha"] == (5, 4) and crates["alpha"] == 80.0
    assert round(workspace, 2) == 85.71

    floors = {"tolerance": 0.5, "workspace": 85.0, "crates": {"alpha": 80.0, "beta": 100.0}}
    assert compare(crates, workspace, floors) == []
    # Within the tolerance passes; beyond it fails.
    assert compare({"alpha": 79.6, "beta": 100.0}, 85.0, floors) == []
    problems = compare({"alpha": 79.4, "beta": 100.0}, 84.4, floors)
    assert problems == [
        "workspace: 84.40% is below the floor of 85.00%",
        "alpha: 79.40% is below the floor of 80.00%",
    ], problems
    assert compare({"alpha": 90.0}, 90.0, floors) == ["beta: has a floor but was not measured"]
    assert compare({"alpha": 90.0, "beta": 100.0, "gamma": 1.0}, 90.0, floors) == [
        "gamma: is measured but has no floor; add one"]

    # Floors only go up, and round down.
    new = raised({"alpha": 91.27, "beta": 50.0, "gamma": 12.99}, 84.0, floors)
    assert new["crates"] == {"alpha": 91.2, "beta": 100.0, "gamma": 12.9}, new
    assert new["workspace"] == 85.0 and new["tolerance"] == 0.5
    assert measure({})[1] == 100.0
    print("check-coverage self-test passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("lcov", nargs="?", type=pathlib.Path, help="LCOV file from cargo llvm-cov")
    parser.add_argument("--floors", type=pathlib.Path, default=FLOORS)
    parser.add_argument("--update", action="store_true", help="raise the floors to this measurement")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return 0
    if args.lcov is None:
        parser.error("give the LCOV file")
    floors = json.loads(args.floors.read_text())
    files = read_lcov(args.lcov.read_text())
    crates, workspace, totals = measure(files, set(floors.get("exclude", {})))
    if not totals:
        print(f"{args.lcov}: no source file under crates/ was measured", file=sys.stderr)
        return 1
    if args.update:
        floors = raised(crates, workspace, floors)
        args.floors.write_text(json.dumps(floors, indent=2) + "\n")
    report(crates, workspace, totals, floors)
    problems = compare(crates, workspace, floors)
    for problem in problems:
        print(f"coverage: {problem}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
