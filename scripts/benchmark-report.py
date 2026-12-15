#!/usr/bin/env python3
"""Turns the samples of scripts/agent-benchmark.py into tables and charts.

    python3 scripts/benchmark-report.py bench.json \\
        --charts docs/assets/benchmark > tables.md

The tables are Markdown, for docs/agent-benchmark.md; the charts are SVG
files that follow the reader's light or dark theme and load nothing.
"""

import argparse
import html
import json
import math
import statistics
from pathlib import Path

ORDER = ["bitter", "playwright", "chrome-devtools", "lightpanda"]
# Categorical colors, one per server in a fixed order: light and dark steps.
COLORS = {
    "bitter": ("#257de0", "#338ced"),
    "playwright": ("#f47230", "#e76624"),
    "chrome-devtools": ("#00b894", "#00a888"),
    "lightpanda": ("#f2a600", "#d28e05"),
}
SPEED = [
    ("first_page", "First page, with the start", "ms"),
    ("navigate", "Navigate", "ms"),
    ("snapshot", "Snapshot", "ms"),
    ("evaluate", "Evaluate a script", "ms"),
    ("screenshot", "Screenshot", "ms"),
    ("fill", "Fill a field", "ms"),
    ("click", "Click a button", "ms"),
    ("click_link", "Click a link to a new page", "ms"),
    ("form_task", "Whole form task", "ms"),
]
RESOURCES = [
    ("memory_peak_mb", "Memory at most (MiB)", "MiB"),
    ("memory_end_mb", "Memory at the end (MiB)", "MiB"),
    ("cpu_seconds", "Processor time for the run (s)", "s"),
    ("processes", "Processes", ""),
]
PAGES = [("/form", "Form"), ("/article", "Article"), ("/table", "Table of 1500 rows")]


def percentile(values, share):
    ordered = sorted(values)
    position = (len(ordered) - 1) * share
    low, high = math.floor(position), math.ceil(position)
    return ordered[low] + (ordered[high] - ordered[low]) * (position - low)


def summarize(server):
    """Medians and 95th percentiles of one server's runs."""
    runs = [run for run in server["runs"] if "error" not in run]
    summary = {"runs": len(runs), "errors": len(server["runs"]) - len(runs)}
    if not runs:
        return summary
    samples = {}
    for run in runs:
        for step, values in run["times"].items():
            samples.setdefault(step, []).extend(values)
    samples["first_page"] = [run["first_page_ms"] for run in runs]
    summary["speed"] = {step: (statistics.median(values), percentile(values, 0.95), len(values))
                        for step, values in samples.items()}
    summary["resources"] = {key: statistics.median(run[key] for run in runs)
                            for key, _, _ in RESOURCES}
    summary["snapshot_chars"] = {page: statistics.median(run["snapshot_chars"].get(page, 0) for run in runs)
                                 for page, _ in PAGES}
    summary["failures"] = sum(len(run["failures"]) for run in runs)
    summary["failure_examples"] = sorted({f"{step}: {text}" for run in runs
                                          for step, text in run["failures"].items()})[:3]
    summary["picture"] = statistics.median(run.get("picture_red_share", 0) for run in runs)
    summary["tools"] = len(runs[0]["tools"])
    summary["features"] = server.get("features", {})
    if server.get("prewarmed"):
        summary["prewarmed"] = {
            "browser_start_ms": statistics.median(p["browser_start_ms"] for p in server["prewarmed"]),
            "first_page_ms": statistics.median(p["first_page_ms"] for p in server["prewarmed"]),
        }
    return summary


def number(value, unit=""):
    if value is None:
        return "—"
    if unit == "s":
        return f"{value:.1f}"
    if value >= 100 or float(value).is_integer():
        return f"{value:,.0f}"
    if value >= 10:
        return f"{value:.1f}"
    return f"{value:.1f}"


def table(names, labels, rows, lower_is_better=True):
    """A Markdown table with the best value of each row in bold."""
    lines = ["| Measure | " + " | ".join(labels[name] for name in names) + " |",
             "| --- |" + " ---: |" * len(names)]
    for label, values, shown in rows:
        known = [value for value in values.values() if value is not None]
        best = (min(known) if lower_is_better else max(known)) if known else None
        cells = []
        for name in names:
            text = shown(values.get(name), name)
            if best is not None and values.get(name) == best and len(known) > 1:
                text = f"**{text}**"
            cells.append(text)
        lines.append(f"| {label} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def markdown(results, summaries):
    names = [name for name in ORDER if name in summaries and summaries[name].get("runs")]
    labels = {name: results["servers"][name]["label"] for name in names}
    out = []
    settings = results["settings"]
    out.append(f"Medians of {settings['runs']} starts of each server with {settings['rounds']} "
               "rounds each; in brackets the 95th percentile. Lower is better; the best is in bold.\n")
    rows = []
    for step, label, _ in SPEED:
        values = {name: summaries[name]["speed"].get(step, (None,))[0] for name in names}
        p95 = {name: summaries[name]["speed"].get(step, (None, None))[1] for name in names}
        rows.append((label + " (ms)", values,
                     lambda value, name, p95=p95: "—" if value is None
                     else f"{number(value)} ({number(p95[name])})"))
    out.append(table(names, labels, rows))
    out.append("\n### Resources\n")
    rows = [(label, {name: summaries[name]["resources"][key] for name in names},
             lambda value, name, unit=unit: number(value, unit)) for key, label, unit in RESOURCES]
    out.append(table(names, labels, rows))
    out.append("\n### Snapshot size\n")
    out.append("Characters of the snapshot a model reads; about four make a token.\n")
    rows = [(label, {name: summaries[name]["snapshot_chars"][page] for name in names},
             lambda value, name: number(value)) for page, label in PAGES]
    out.append(table(names, labels, rows))
    out.append("\n### What each one can do\n")
    rows = [
        ("Tools offered", {name: summaries[name]["tools"] for name in names},
         lambda value, name: str(value)),
        ("Steps that failed, in all runs", {name: summaries[name]["failures"] for name in names},
         lambda value, name: str(value)),
    ]
    out.append(table(names, labels, rows[1:]))
    features = list(next(iter(summaries.values()))["features"])
    lines = ["", "| Feature | " + " | ".join(labels[name] for name in names) + " |",
             "| --- |" + " :---: |" * len(names)]
    lines.append("| Tools offered | " + " | ".join(str(summaries[name]["tools"]) for name in names) + " |")
    lines.append("| Screenshot shows the page as rendered | " + " | ".join(
        "yes" if summaries[name]["picture"] > 0.05 else "no" for name in names) + " |")
    for feature in features:
        lines.append(f"| {feature} | " + " | ".join(
            "yes" if summaries[name]["features"].get(feature) else "no" for name in names) + " |")
    out.append("\n".join(lines))
    return "\n".join(out) + "\n"


STYLE = """<style>
.surface{fill:#ffffff}.title{fill:#191919;font:600 15px system-ui,sans-serif}
.panel{fill:#191919;font:600 12px system-ui,sans-serif}.label{fill:#4d4d4d;font:12px system-ui,sans-serif}
.value{fill:#191919;font:12px system-ui,sans-serif}.note{fill:#666666;font:11px system-ui,sans-serif}
.axis{stroke:#d9d9d9;stroke-width:1}
%LIGHT%
@media (prefers-color-scheme: dark){
.surface{fill:#191919}.title,.panel,.value{fill:#efefef}.label{fill:#c4c4c4}.note{fill:#9c9c9c}
.axis{stroke:#3d3d3d}
%DARK%
}
</style>"""


def svg_chart(title, note, panels, names, labels, units, colors=None, columns=2):
    """Small multiples: one panel per measure, one bar per server."""
    panel_width, bar, gap = 440, 18, 6
    panel_height = 34 + len(names) * (bar + gap)
    rows = math.ceil(len(panels) / columns)
    width = columns * panel_width + 24
    height = 56 + rows * (panel_height + 16) + 24
    colors = colors or COLORS
    light = "".join(f".s-{name}{{fill:{colors[name][0]}}}" for name in names)
    dark = "".join(f".s-{name}{{fill:{colors[name][1]}}}" for name in names)
    parts = [(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" '
             f'height="{height}" role="img" aria-label="{html.escape(title)}">'),
             STYLE.replace("%LIGHT%", light).replace("%DARK%", dark),
             f'<rect class="surface" width="{width}" height="{height}" rx="8"/>',
             f'<text class="title" x="16" y="28">{html.escape(title)}</text>',
             f'<text class="note" x="16" y="46">{html.escape(note)}</text>']
    label_width = 140
    for index, (panel_title, values) in enumerate(panels):
        x0 = 12 + (index % columns) * panel_width
        y0 = 60 + (index // columns) * (panel_height + 16)
        parts.append(f'<text class="panel" x="{x0 + 4}" y="{y0 + 14}">{html.escape(panel_title)}</text>')
        known = [value for value in values.values() if value is not None]
        top = max(known) if known else 1
        span = panel_width - label_width - 110
        axis_x = x0 + label_width
        parts.append(f'<line class="axis" x1="{axis_x}" x2="{axis_x}" y1="{y0 + 22}" '
                     f'y2="{y0 + 26 + len(names) * (bar + gap)}"/>')
        for row, name in enumerate(names):
            y = y0 + 26 + row * (bar + gap)
            value = values.get(name)
            parts.append(f'<text class="label" x="{axis_x - 8}" y="{y + 13}" text-anchor="end">'
                         f'{html.escape(labels[name])}</text>')
            if value is None:
                parts.append(f'<text class="note" x="{axis_x + 6}" y="{y + 13}">not offered</text>')
                continue
            length = max(2.0, span * value / top) if top else 2.0
            # Thin bar with a rounded data end, anchored at the axis.
            parts.append(f'<rect class="s-{name}" x="{axis_x}" y="{y}" width="{length:.1f}" height="{bar}" '
                         f'rx="4"><title>{html.escape(labels[name])}: {number(value)} {units}</title></rect>')
            parts.append(f'<text class="value" x="{axis_x + length + 6:.1f}" y="{y + 13}">'
                         f'{number(value)}{(" " + units) if units else ""}</text>')
    parts.append("</svg>")
    return "\n".join(parts) + "\n"


def charts(results, summaries, directory):
    directory.mkdir(parents=True, exist_ok=True)
    names = [name for name in ORDER if name in summaries and summaries[name].get("runs")]
    labels = {name: results["servers"][name]["label"] for name in names}
    machine = results["machine"]
    note = (f"Median of {results['settings']['runs']} starts × {results['settings']['rounds']} rounds, "
            f"{results['date']}, {machine['cpu']}. Shorter is better.")
    if len(names) == 1:
        name = names[0]
        series = ["median", "p95"]
        speed = summaries[name]["speed"]
        panels = [(label, dict(zip(series, speed[step][:2])))
                  for step, label, _ in SPEED if step in speed]
        sizes = {key[1:]: value for key, value in summaries[name]["snapshot_chars"].items()}
        if all(sizes.values()):
            (directory / "context-size.svg").write_text(
                svg_chart(f"{labels[name]} · Snapshot size",
                          f"{results['date']} · Median characters per page.",
                          [("Characters", sizes)], list(sizes), {key[1:]: label for key, label in PAGES}, "",
                          colors={page: COLORS[name] for page in sizes}, columns=1))
        (directory / "latency.svg").write_text(
            svg_chart(f"{labels[name]} · Latency", f"{results['date']} · Each panel has its own scale.",
                      panels, series, {"median": "Median", "p95": "95th percentile"}, "ms",
                      colors={"median": ("#257de0", "#338ced"), "p95": ("#da641d", "#f47230")}))
    panels = [(label, {name: summaries[name]["speed"].get(step, (None,))[0] for name in names})
              for step, label, _ in SPEED]
    (directory / "benchmark-speed.svg").write_text(
        svg_chart("Time per call (ms)", note, panels, names, labels, "ms"))
    panels = [(label, {name: summaries[name]["resources"][key] for name in names})
              for key, label, _ in RESOURCES]
    (directory / "benchmark-resources.svg").write_text(
        svg_chart("Memory, processor time and processes", note, panels, names, labels, ""))
    panels = [(label, {name: summaries[name]["snapshot_chars"][page] for name in names})
              for page, label in PAGES]
    (directory / "benchmark-snapshots.svg").write_text(
        svg_chart("Snapshot size (characters)", note, panels, names, labels, ""))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("results", type=Path, help="The JSON file of agent-benchmark.py")
    parser.add_argument("--charts", type=Path, help="Write the SVG charts to this directory")
    args = parser.parse_args()
    results = json.loads(args.results.read_text())
    summaries = {name: summarize(server) for name, server in results["servers"].items()}
    print(markdown(results, summaries))
    for name in ORDER:
        summary = summaries.get(name)
        if summary and summary.get("prewarmed"):
            print(f"{results['servers'][name]['label']} with `--prewarm`: browser start "
                  f"{number(summary['prewarmed']['browser_start_ms'])} ms, first page after it "
                  f"{number(summary['prewarmed']['first_page_ms'])} ms.")
        if summary and summary.get("failure_examples"):
            print(f"\nFailures of {results['servers'][name]['label']}: "
                  + "; ".join(summary["failure_examples"]))
    if args.charts:
        charts(results, summaries, args.charts)


if __name__ == "__main__":
    main()
