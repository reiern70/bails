#!/usr/bin/env python3
"""Writes the summary of the showcase's steps (bench/showcase.sh), as Markdown, from the files in a run's directory.

    python3 bench/showcase_report.py bench/results/<date>

Each figure is the median of the runs, with the lowest and the highest in brackets.
"""

import glob
import json
import os
import re
import statistics
import sys
from collections import defaultdict

OUT = sys.argv[1]


def spread(values, digits=2):
    values = [v for v in values if v is not None]
    if not values:
        return "–"
    middle, low, high = (f"{v:,.{digits}f}" for v in (statistics.median(values), min(values), max(values)))
    return middle if low == high else f"{middle} ({low}–{high})"


def runs(step, pattern, suffix="json"):
    """The files of a step by what `pattern` finds in their names, the run's number left out."""
    found = defaultdict(list)
    for path in sorted(glob.glob(os.path.join(OUT, step, f"*.{suffix}"))):
        match = re.fullmatch(pattern + rf"-r\d+\.{suffix}", os.path.basename(path))
        if match:
            with open(path) as f:
                found[match.groups()].append(json.load(f))
    return found


def ms(group, *path):
    values = []
    for run in group:
        for key in path:
            run = (run or {}).get(key)
        values.append(None if run is None else run / 1000)
    return values


def table(title, about, head, rows):
    if not rows:
        return
    print(f"\n## {title}\n\n{about}\n")
    print("| " + " | ".join(head) + " |")
    print("|" + "---|" * len(head))
    for row in rows:
        print("| " + " | ".join(str(cell) for cell in row) + " |")


def errors(group):
    return sum(run["errors"] for run in group)


path = os.path.join(OUT, "statements", "statements.txt")
if os.path.exists(path):
    with open(path) as f:
        counted = defaultdict(dict)
        for line in f:
            server, flow, count = line.split()
            counted[flow][server] = f"{float(count):.0f}"
    servers = ["bails-memory", "wicket", "wicket-spring"]
    table("Statements", "The statements each flow sends to PostgreSQL, a transaction's own among them.",
          ["Flow", *servers], [[flow, *(of.get(s, "–") for s in servers)] for flow, of in counted.items()])

table("Flows", "A closed loop. Client: ms, the whole flow. Database: with -nodb, the customers are in memory.",
      ["Flow", "Server", "Users", "Req/s", "p50", "p95", "p99", "CPU ms/req", "Server CPUs", "Driver CPUs",
       "Other CPUs", "Errors"],
      [[flow, server, users, spread([r["throughput"] for r in g], 0), *(spread(ms(g, "latency_us", p)) for p in
        ("p50", "p95", "p99")), spread([r["cpu_ms_per_request"] for r in g], 3),
        spread([r["server_cpus"] for r in g], 1), spread([r["driver_cpus"] for r in g], 1),
        spread([r["other_cpus"] for r in g], 1), errors(g)]
       for (server, flow, users), g in sorted(runs("flows", r"(.+)-(\w+)-u(\d+)").items(),
                                             key=lambda item: (item[0][1], item[0][0]))])

HEAD = ["Flow", "Rate", "Server", "Answered/s", "p50", "p95", "p99", "p99.9", "First p50", "Server times, p50",
        "CPU ms/req", "Errors"]


def rates(step):
    """The rows of a step of open-model loads."""
    return [[flow, rate, server, spread([r["throughput"] for r in g], 0),
             *(spread(ms(g, "latency_us", p)) for p in ("p50", "p95", "p99", "p999")),
             spread(ms(g, "first_request_latency_us", "p50")),
             ", ".join(f"{kind} {spread(ms(g, 'server', 'requests', kind, 'p50_us'))}"
                       for kind in sorted(g[0]["server"]["requests"])),
             spread([r["cpu_ms_per_request"] for r in g], 3), errors(g)]
            for (server, flow, rate), g in sorted(runs(step, r"(.+)-(\w+)-q(\d+)").items(),
                                                 key=lambda item: (item[0][1], int(item[0][2]), item[0][0]))]


table("Rates", "An open-model load, each latency from when its request was due, in ms. First: the request before the"
      " redirect. Server: its own time, of the kinds of request it had.", HEAD, rates("rates"))

table("Rates, the server's cores awake", "The same, with a loop of the idle scheduling class on each of the server's"
      " cores, which keeps it from sleeping (#1655).", HEAD, rates("awake"))

table("Limits", "The highest rate with p99 under 50 ms, an open-model load.",
      ["Flow", "Server", "Limit, req/s", "Closed loop, req/s", "CPU ms/req in it", "p50 at the limit",
       "p99 at the limit"],
      [[flow, server, spread([r["limit"] for r in g], 0), spread([r["closed"]["throughput"] for r in g], 0),
        spread([r["closed"]["cpu_ms_per_request"] for r in g], 3), spread(ms(g, "at_limit", "latency_us", "p50")),
        spread(ms(g, "at_limit", "latency_us", "p99"))]
       for (server, flow), g in sorted(runs("limits", r"(.+)-(\w+)").items(),
                                      key=lambda item: (item[0][1], item[0][0]))])

collected = runs("pauses", r"(.+)-(\w+)-q(\d+)", "gc")
rows = []
for key, g in sorted(runs("pauses", r"(.+)-(\w+)-q(\d+)").items()):
    server, scenario, rate = key
    gc = collected.get(key, [])
    rows.append([
        server, scenario, rate, *(spread(ms(g, "latency_us", p)) for p in ("p50", "p99", "p999")),
        spread([r["pauses"]["count"] * 60 / r["seconds"] for r in gc], 1),
        spread([r["pauses"]["p50_ms"] for r in gc]), spread([r["pauses"]["max_ms"] for r in gc]),
        spread([r["pauses"]["total_ms"] / r["seconds"] / 10 for r in gc], 3),
        spread([100 * r["met_a_pause"]["requests"] / r["all"]["requests"] for r in gc]),
        spread([r["met_a_pause"]["p99_ms"] for r in gc]), spread([r["others"]["p99_ms"] for r in gc]),
        spread([100 * r["slowest_1_percent_that_met_a_pause"] for r in gc], 0),
    ])
table("Pauses", "The collector's pauses (JFR) under an open-model load; ms.",
      ["Server", "Scenario", "Rate", "p50", "p99", "p99.9", "Pauses a minute", "Pause p50", "Pause max",
       "% of the time", "% of requests that met one", "Their p99", "The others' p99",
       "% of the slowest 1% that met one"], rows)

rows = []
for path in sorted(glob.glob(os.path.join(OUT, "sessions", "*-rest.json"))):
    server = os.path.basename(path).removesuffix("-rest.json")
    row = [server]
    for step in ("rest", "1000", "10000"):
        with open(os.path.join(OUT, "sessions", f"{server}-{step}.json")) as f:
            row.append(f"{json.load(f)['rss_kib'] / 1024:,.0f}")
    for step in ("1000", "10000"):
        heap = os.path.join(OUT, "sessions", f"{server}-{step}-heap.txt")
        if os.path.exists(heap):
            with open(heap) as f:
                text = f.read()
            used = int(re.search(r"used (\d+)K", text)[1]) / 1024
            disk = int(re.search(r"^(\d+)\t", text, re.M)[1]) / 1024
            row += [f"{used:,.0f}", f"{disk:,.0f}"]
        elif os.path.exists(heap.replace("-heap", "-files")):
            with open(heap.replace("-heap", "-files")) as f:
                disk = int(f.read().split("\n")[1].split("\t")[0]) / 1024
            row += ["–", f"{disk:,.0f}"]
        else:
            row += ["–", "–"]
    rows.append(row)
table("Sessions", "Of 3 pages each. MB.", ["Server", "RSS at rest", "1,000", "10,000", "Heap used, 1,000", "Disk",
                                          "Heap used, 10,000", "Disk"], rows)

path = os.path.join(OUT, "images", "sizes.txt")
if os.path.exists(path):
    rows = []
    with open(path) as f:
        for line in f:
            name, packed, whole = line.split()
            server = "bails-memory" if name == "bails" else name
            starts = [json.load(open(p)) for p in glob.glob(os.path.join(OUT, "images", f"{server}-start-r*.json"))]
            rows.append([name, f"{int(packed) / 1e6:.1f}", f"{int(whole) / 1e6:.1f}",
                         spread([s["startup_ms"] for s in starts], 0)])
    table("Images and starts", "Sizes in MB; the start to the first answer of /customers, in ms.",
          ["Server", "Compressed", "Files", "Start"], rows)
