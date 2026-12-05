#!/usr/bin/env python3
"""Draws the charts of docs/benchmarks.md from a run of bench/run.sh, as SVG, light and dark, with nothing but Python.

    python3 bench/charts.py bench/results/<date> docs/benchmarks

Bails is the first categorical colour, Wicket the second, validated together for colour vision deficiencies in both
modes. Each bar and point carries its value, and the tables of docs/benchmarks.md hold every number.
"""

import glob
import json
import os
import re
import statistics
import sys
from collections import defaultdict

OUT, DEST = sys.argv[1], sys.argv[2]
FONT = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Helvetica, Arial, sans-serif"
THEMES = {
    "light": {
        "surface": "#ffffff", "ink": "#191919", "ink2": "#666666", "grid": "#e7e7e7", "axis": "#c2c2c2",
        "bails": "#257de0", "wicket": "#f47230",
    },
    "dark": {
        "surface": "#191919", "ink": "#efefef", "ink2": "#9c9c9c", "grid": "#303030", "axis": "#474747",
        "bails": "#338ced", "wicket": "#e76624",
    },
}
NAMES = {"bails": "Bails", "wicket": "Wicket"}
FLOWS = [("new", "First GET"), ("row", "Ajax: one row"), ("list", "Ajax: whole list"), ("get", "GET after an action")]
KIND = {"new": "new", "row": "ajax", "list": "ajax", "get": "get"}


def load(path):
    with open(path) as f:
        return json.load(f)


def fmt(value):
    if value >= 100:
        return f"{value:,.0f}"
    if value >= 10:
        return f"{value:.1f}"
    return f"{value:.2f}"


def esc(text):
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


class Svg:
    def __init__(self, width, height, theme):
        self.t = THEMES[theme]
        self.parts = [
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"'
            f' font-family="{FONT}" role="img">',
            f'<rect width="{width}" height="{height}" fill="{self.t["surface"]}" rx="8"/>',
        ]

    def text(self, x, y, text, size=12, ink="ink", anchor="start", weight="normal"):
        self.parts.append(
            f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" fill="{self.t[ink]}" text-anchor="{anchor}"'
            f' font-weight="{weight}" style="font-variant-numeric: tabular-nums">{esc(text)}</text>'
        )

    def line(self, x1, y1, x2, y2, colour, width=1):
        self.parts.append(
            f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{self.t.get(colour, colour)}"'
            f' stroke-width="{width}"/>'
        )

    def hbar(self, x, y, length, thickness, colour, title):
        """A bar from the baseline at x, rounded at its data end only."""
        r = min(4, length / 2, thickness / 2)
        length = max(length, 1)
        self.parts.append(
            f'<path d="M{x:.1f},{y:.1f} h{length - r:.1f} a{r},{r} 0 0 1 {r},{r} v{thickness - 2 * r:.1f}'
            f' a{r},{r} 0 0 1 {-r},{r} h{-(length - r):.1f} z" fill="{self.t[colour]}"><title>{esc(title)}</title></path>'
        )

    def legend(self, x, y):
        for name in ("bails", "wicket"):
            self.parts.append(f'<rect x="{x}" y="{y - 9}" width="10" height="10" rx="2" fill="{self.t[name]}"/>')
            self.text(x + 15, y, NAMES[name], 12, "ink2")
            x += 70

    def save(self, path):
        self.parts.append("</svg>")
        with open(path, "w") as f:
            f.write("\n".join(self.parts) + "\n")


def nice(value):
    """The smallest of 1, 2, 2.5 and 5 times a power of ten that is at least `value`."""
    power = 10 ** (len(str(int(value))) - 1)
    for step in (1, 2, 2.5, 5, 10):
        if step * power >= value:
            return step * power
    return 10 * power


def median_of(step, server, scenario, users, value):
    values = []
    for path in glob.glob(os.path.join(OUT, step, f"{server}-{scenario}-u{users}-r*.json")):
        found = value(load(path))
        if found is not None:
            values.append(found)
    return statistics.median(values) if values else None


def server_p50(run, scenario):
    return (run.get("server") or {}).get("requests", {}).get(KIND[scenario], {}).get("p50_us", 0) / 1000


def bars(theme, title, subtitle, rows, unit, path):
    """Horizontal grouped bars: one group per row, Bails above Wicket, values at the bar ends."""
    width, left, right, top, band, thickness = 760, 170, 90, 78, 54, 16
    height = top + band * len(rows) + 24
    svg = Svg(width, height, theme)
    svg.text(20, 28, title, 15, "ink", weight="600")
    svg.text(20, 48, subtitle, 12, "ink2")
    svg.legend(width - 160, 28)
    top_value = max(v for _, values in rows for v in values.values() if v is not None)
    scale = (width - left - right) / top_value
    for i, (label, values) in enumerate(rows):
        y = top + i * band
        svg.text(left - 12, y + thickness + 5, label, 12, "ink", "end")
        for j, name in enumerate(("bails", "wicket")):
            value = values.get(name)
            if value is None:
                continue
            by = y + j * (thickness + 2)
            svg.hbar(left, by, value * scale, thickness, name, f"{NAMES[name]}: {fmt(value)} {unit}")
            svg.text(left + max(value * scale, 1) + 6, by + thickness - 4, f"{fmt(value)} {unit}", 11, "ink")
    svg.line(left, top - 6, left, top + band * len(rows) - 14, "axis")
    svg.save(path)


def scaling(theme, path):
    flows = [("new", "First GET"), ("row", "Ajax: one row")]
    users = [1, 4, 16, 64]
    width, height, panel_top, panel_height = 760, 330, 92, 190
    svg = Svg(width, height, theme)
    svg.text(20, 28, "Throughput as the users grow (requests per second)", 15, "ink", weight="600")
    svg.text(20, 48, "Higher is better. A closed loop of users, each with its own session; the server on 4 cores.", 12,
             "ink2")
    svg.legend(width - 160, 28)
    panel_width = (width - 60) / 2
    for p, (scenario, label) in enumerate(flows):
        x0 = 40 + p * (panel_width + 20)
        plot_left, plot_right = x0 + 52, x0 + panel_width - 50
        svg.text(x0 + 10, panel_top - 18, label, 13, "ink", weight="600")
        series = {name: [median_of("scaling", "bails-memory" if name == "bails" else "wicket", scenario, u,
                                   lambda r: r["throughput"]) for u in users] for name in ("bails", "wicket")}
        top_value = nice(max(v for values in series.values() for v in values if v is not None))
        bottom = panel_top + panel_height

        def xy(i, value):
            return (plot_left + i * (plot_right - plot_left) / (len(users) - 1),
                    bottom - value / top_value * (panel_height - 10))

        for fraction in (0, 0.5, 1):
            gy = bottom - fraction * (panel_height - 10)
            svg.line(plot_left, gy, plot_right, gy, "grid" if fraction else "axis")
            svg.text(plot_left - 8, gy + 4, f"{fraction * top_value:,.0f}", 10, "ink2", "end")
        for i, u in enumerate(users):
            svg.text(xy(i, 0)[0], bottom + 16, f"{u}", 11, "ink2", "middle")
        svg.text((plot_left + plot_right) / 2, bottom + 32, "users", 11, "ink2", "middle")
        for name, values in series.items():
            points = [xy(i, v) for i, v in enumerate(values) if v is not None]
            colour = svg.t[name]
            svg.parts.append(
                f'<polyline points="{" ".join(f"{x:.1f},{y:.1f}" for x, y in points)}" fill="none"'
                f' stroke="{colour}" stroke-width="2" stroke-linejoin="round"/>'
            )
            for (x, y), u, v in zip(points, users, values):
                svg.parts.append(
                    f'<circle cx="{x:.1f}" cy="{y:.1f}" r="4" fill="{colour}" stroke="{svg.t["surface"]}"'
                    f' stroke-width="2"><title>{NAMES[name]}, {u} users: {v:,.0f} req/s</title></circle>'
                )
            last_x, last_y = points[-1]
            svg.text(last_x + 8, last_y + 4, f"{values[-1]:,.0f}", 11, "ink")
    svg.save(path)


def main():
    os.makedirs(DEST, exist_ok=True)
    time_rows = []
    cpu_rows = []
    for scenario, label in FLOWS:
        time_rows.append((label, {
            "bails": median_of("latency", "bails-memory", scenario, 1, lambda r, s=scenario: server_p50(r, s)),
            "wicket": median_of("latency", "wicket", scenario, 1, lambda r, s=scenario: server_p50(r, s)),
        }))
        cpu_rows.append((label, {
            "bails": median_of("latency", "bails-memory", scenario, 1, lambda r: r["cpu_ms_per_request"]),
            "wicket": median_of("latency", "wicket", scenario, 1, lambda r: r["cpu_ms_per_request"]),
        }))
    memory_rows = []
    for point, label in (("rest", "At rest"), ("100", "100 sessions"), ("1000", "1,000 sessions")):
        values = {}
        for name, server in (("bails", "bails-memory"), ("wicket", "wicket")):
            path = os.path.join(OUT, "memory", f"{server}-{point}.json")
            if os.path.exists(path) and os.path.getsize(path):
                values[name] = load(path)["rss_kib"] / 1024
        memory_rows.append((label, values))
    for theme in THEMES:
        bars(theme, "Server time per request, p50 (ms)",
             "Lower is better. The 10,000-component page, one user, the server on 4 cores; median of 3 runs.",
             time_rows, "ms", os.path.join(DEST, f"server-time-{theme}.svg"))
        bars(theme, "Server CPU time per request (ms)",
             "Lower is better. All the server's threads: Wicket's collector, JIT and disk writer included.",
             cpu_rows, "ms", os.path.join(DEST, f"cpu-{theme}.svg"))
        bars(theme, "Resident memory of the server (MB)",
             "Lower is better. Sessions each holding the page after one Ajax click; Wicket's heap fixed at 4 GB.",
             memory_rows, "MB", os.path.join(DEST, f"memory-{theme}.svg"))
        scaling(theme, os.path.join(DEST, f"scaling-{theme}.svg"))


main()
