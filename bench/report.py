#!/usr/bin/env python3
"""Writes the summary of a run of bench/run.sh, as Markdown, from the JSON files in its directory.

    python3 bench/report.py bench/results/<date> > bench/results/<date>/summary.md

Each figure is the median of the runs, with the lowest and the highest in brackets when there were several.
"""

import glob
import json
import os
import re
import statistics
import sys
from collections import defaultdict

OUT = sys.argv[1]
SCENARIOS = {
    "new": "First GET",
    "row": "Ajax: one row",
    "list": "Ajax: whole list",
    "get": "GET after an action",
}
# The kind of request, as each server counts them, that is the scenario's own work.
SERVER_KIND = {"new": "new", "row": "ajax", "list": "ajax", "get": "get"}


def load(path):
    with open(path) as f:
        return json.load(f)


def spread(values, digits=0, unit=""):
    values = [v for v in values if v is not None]
    if not values:
        return "–"
    fmt = f"{{:,.{digits}f}}"
    median = fmt.format(statistics.median(values)) + unit
    if len(values) == 1 or max(values) == min(values):
        return median
    return f"{median} ({fmt.format(min(values))}–{fmt.format(max(values))})"


def ms(us):
    return None if us is None else us / 1000


def groups(step):
    runs = defaultdict(list)
    for path in sorted(glob.glob(os.path.join(OUT, step, "*.json"))):
        name = os.path.basename(path)
        match = re.match(r"(.+)-(new|row|list|get)-u(\d+)-r(\d+)\.json$", name)
        if match:
            runs[(match[1], match[2], int(match[3]))].append(load(path))
    return runs


def server_kind(run, scenario):
    return (run.get("server") or {}).get("requests", {}).get(SERVER_KIND[scenario], {})


def store_per_request(run, scenario):
    """The mean time per request of the state's load and save, in µs, and its bytes."""
    store = (run.get("server") or {}).get("store", {})
    count = server_kind(run, scenario).get("count") or 0
    if not count:
        return None, None
    nanos = store.get("save_nanos", 0) + store.get("load_nanos", 0)
    return nanos / count / 1000, store.get("last_state_bytes")


def latency_table(step):
    runs = groups(step)
    if not runs:
        return
    print(f"\n## {step.capitalize()}\n")
    print("Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to"
          " when its answer was ready. Store: the state's load and save per request (Wicket: serializing and"
          " deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere:"
          " the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the"
          " runs, the benchmark's own included.\n")
    print("| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 |"
          " Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    order = {s: i for i, s in enumerate(SCENARIOS)}
    for (server, scenario, users), group in sorted(runs.items(), key=lambda k: (order[k[0][1]], k[0][2], k[0][0])):
        kinds = [server_kind(run, scenario) for run in group]
        stores = [store_per_request(run, scenario)[0] for run in group]
        loads = [run["load_before"][0] for run in group] + [run["load_after"][0] for run in group]
        errors = sum(run["errors"] for run in group)
        name = server + (f" ({errors} errors)" if errors else "")
        print(f"| {SCENARIOS[scenario]} | {name} | {users} "
              f"| {spread([ms(r['latency_us']['p50']) for r in group], 2)} "
              f"| {spread([ms(r['latency_us']['p95']) for r in group], 2)} "
              f"| {spread([ms(r['latency_us']['p99']) for r in group], 2)} "
              f"| {spread([ms(k.get('p50_us')) for k in kinds], 2)} "
              f"| {spread([ms(k.get('p95_us')) for k in kinds], 2)} "
              f"| {spread([ms(k.get('p99_us')) for k in kinds], 2)} "
              f"| {spread([ms(s) for s in stores], 3)} "
              f"| {spread([r['throughput'] for r in group])} "
              f"| {spread([r['cpu_ms_per_request'] for r in group], 2)} "
              f"| {spread([r.get('other_cpus') for r in group], 1)} "
              f"| {min(loads):.1f}–{max(loads):.1f} |")
    firsts = [(k, g) for k, g in runs.items() if k[1] == "new" and k[0] == "wicket"]
    if firsts:
        print("\nWicket's first GET is two requests: the page renders in the first, which answers with a redirect to the"
              " page's instance (`/big` → `/big?0`), and the second fetches the rendered page from a buffer. Without"
              " the redirect, the first request alone (client side, ms):\n")
        print("| Users | p50 | p95 | p99 | Server, the redirect's GET of the buffer, p50 |")
        print("|---:|---:|---:|---:|---:|")
        for (server, scenario, users), group in sorted(firsts, key=lambda k: k[0][2]):
            first = [r.get("first_request_latency_us") or {} for r in group]
            buffer = [(r.get("server") or {}).get("requests", {}).get("get", {}) for r in group]
            print(f"| {users} | {spread([ms(f.get('p50')) for f in first], 2)} "
                  f"| {spread([ms(f.get('p95')) for f in first], 2)} | {spread([ms(f.get('p99')) for f in first], 2)} "
                  f"| {spread([ms(b.get('p50_us')) for b in buffer], 2)} |")


def state_table():
    runs = groups("latency")
    rows = []
    for (server, scenario, users), group in sorted(runs.items()):
        if scenario not in ("row", "list"):
            continue
        store = (group[-1].get("server") or {}).get("store", {})
        saves = store.get("saves") or 0
        rows.append((server, scenario, users, store, saves))
    if not rows:
        return
    print("\n## State per page\n")
    print("After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per"
          " save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and,"
          " for Wicket, to write them to disk (`DiskPageStore`, after the answer).\n")
    print("| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |")
    print("|---|---|---:|---:|---:|---:|---:|")
    for server, scenario, users, store, saves in rows:
        save = store.get("save_nanos", 0) / saves / 1000 if saves else None
        writes = store.get("writes") or 0
        write = store.get("write_nanos", 0) / writes / 1000 if writes else None
        token = store.get("last_token_bytes")
        print(f"| {server} | {scenario} | {users} | {store.get('last_state_bytes', '–'):,} "
              f"| {token if token is not None else '–'} | {spread([save], 1)} | {spread([write], 1)} |")


def alloc_table():
    files = sorted(glob.glob(os.path.join(OUT, "alloc", "*.json")))
    if not files:
        return
    print("\n## Allocations\n")
    print("The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator"
          " (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated,"
          " its collector's and disk writer's included.\n")
    print("| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |")
    print("|---|---:|---:|---:|")
    for scenario, label in SCENARIOS.items():
        cells = []
        for server in ("bails", "wicket"):
            path = os.path.join(OUT, "alloc", f"{server}-{scenario}.json")
            run = load(path) if os.path.exists(path) and os.path.getsize(path) else None
            alloc = ((run or {}).get("server") or {}).get("alloc") or {}
            requests = (run or {}).get("requests") or 0
            if requests and alloc.get("bytes") is not None:
                cells.append(f"{alloc['bytes'] / requests / 1024:,.0f}")
                if server == "bails":
                    cells.append(f"{alloc.get('count', 0) / requests:,.0f}")
            else:
                cells.extend(["–", "–"] if server == "bails" else ["–"])
        print(f"| {label} | " + " | ".join(cells) + " |")
    histogram = os.path.join(OUT, "alloc", "wicket-histogram-100-sessions.txt")
    if os.path.exists(histogram):
        print("\nWhat the heap of Wicket holds with 100 sessions, each keeping its page (`jcmd GC.class_histogram`, the"
              " largest classes):\n\n```")
        with open(histogram) as f:
            print(f.read().rstrip())
        print("```")


def startup_table():
    files = sorted(glob.glob(os.path.join(OUT, "startup", "*.json")))
    if not files:
        return
    by_server = defaultdict(list)
    for path in files:
        by_server[re.sub(r"-r\d+\.json$", "", os.path.basename(path))].append(load(path))
    print("\n## Startup\n")
    print("From the start of the process to the page's first answer, and the resident memory then.\n")
    print("| Server | Startup, ms | RSS, MB |")
    print("|---|---:|---:|")
    for server, runs in sorted(by_server.items()):
        print(f"| {server} | {spread([r['startup_ms'] for r in runs], 0)} "
              f"| {spread([r['rss_kib'] / 1024 for r in runs], 0)} |")


def memory_table():
    files = glob.glob(os.path.join(OUT, "memory", "*.json"))
    if not files:
        return
    print("\n## Memory\n")
    print("Resident memory (RSS) of the server, in MB, at rest and with sessions each holding the page after one Ajax"
          " click. Wicket's heap is fixed, so its RSS follows its collector more than its need: the heap in use after"
          " a full collection, and the bytes of its disk store, follow.\n")
    print("| Server | At rest | 100 sessions | 1,000 sessions |")
    print("|---|---:|---:|---:|")
    for server in ("bails-memory", "bails-sealed", "wicket"):
        cells = []
        for point in ("rest", "100", "1000"):
            path = os.path.join(OUT, "memory", f"{server}-{point}.json")
            if os.path.exists(path) and os.path.getsize(path) > 0:
                cells.append(f"{load(path)['rss_kib'] / 1024:,.0f}")
            else:
                cells.append("failed" if os.path.exists(path) else "–")
        print(f"| {server} | " + " | ".join(cells) + " |")
    for sessions in ("100", "1000"):
        path = os.path.join(OUT, "memory", f"wicket-{sessions}-heap.txt")
        if os.path.exists(path):
            print(f"\nWicket with {sessions} sessions, after `jcmd GC.run`:\n\n```")
            with open(path) as f:
                print(f.read().rstrip())
            print("```")


def scaling_table():
    runs = groups("scaling")
    if not runs:
        return
    print("\n## Scaling\n")
    print("A closed loop of users, each with its session and its connection, against the server on 4 cores: the"
          " throughput and the latencies as the users grow (ms).\n")
    print("| Scenario | Server | Users | Req/s | Client p50 | Client p99 | Server p99 | CPU ms/req | Busy elsewhere |"
          " Load |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    order = {s: i for i, s in enumerate(SCENARIOS)}
    for (server, scenario, users), group in sorted(runs.items(), key=lambda k: (order[k[0][1]], k[0][0], k[0][2])):
        run = group[0]
        kind = server_kind(run, scenario)
        errors = f" ({run['errors']} errors)" if run["errors"] else ""
        print(f"| {SCENARIOS[scenario]} | {server}{errors} | {users} | {run['throughput']:,.0f} "
              f"| {run['latency_us']['p50'] / 1000:,.2f} | {run['latency_us']['p99'] / 1000:,.2f} "
              f"| {(kind.get('p99_us') or 0) / 1000:,.2f} | {run['cpu_ms_per_request'] or 0:,.2f} "
              f"| {run.get('other_cpus') or 0:.1f} | {run['load_before'][0]:.1f}–{run['load_after'][0]:.1f} |")


def cluster_table():
    runs = groups("cluster")
    if not runs:
        return
    print("\n## Several servers\n")
    print("Times in ms, as the driver saw them. Between servers: the bytes TCP carried per click between the two"
          " servers, or between them and Redis, both ways. CPU: both servers' and Redis'. What each server is:"
          " `cluster` in bench/run.sh.\n")
    print("| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Between servers, B/click |"
          " State, B | Req/s | CPU ms/req | Errors | Busy elsewhere |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    order = {s: i for i, s in enumerate(SCENARIOS)}
    for (server, scenario, users), group in sorted(runs.items(), key=lambda k: (order[k[0][1]], k[0][2], k[0][0])):
        print(f"| {SCENARIOS[scenario]} | {server} | {users} "
              + "".join(f"| {spread([run['latency_us'][p] / 1000 for run in group], 2)} " for p in ("p50", "p95", "p99"))
              + f"| {spread([run.get('wire_bytes_per_request') for run in group])} "
              f"| {spread([store_per_request(run, scenario)[1] for run in group])} "
              f"| {spread([run['throughput'] for run in group])} "
              f"| {spread([run['cpu_ms_per_request'] for run in group], 2)} "
              f"| {sum(run['errors'] + run['warmup_errors'] for run in group)} "
              f"| {spread([run.get('other_cpus') for run in group], 1)} |")


print(f"# Results of {os.path.basename(OUT.rstrip('/'))}\n")
machine = os.path.join(OUT, "machine.txt")
if os.path.exists(machine):
    with open(machine) as f:
        print("```\n" + f.read().rstrip() + "\n```")
latency_table("latency")
cluster_table()
state_table()
scaling_table()
memory_table()
alloc_table()
startup_table()
pages = os.path.join(OUT, "pages", "pages.md")
if os.path.exists(pages):
    with open(pages) as f:
        print("\n" + f.read().rstrip())
