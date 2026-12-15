#!/usr/bin/env python3
"""Compares the runs of `bench/run.sh regress` with the numbers of the last release, bench/baseline.json, or writes
them there (#844).

    python3 bench/regress.py compare bench/baseline.json bench/results/<date>/regress MACHINE
    python3 bench/regress.py write bench/results/<date>/regress bench/baseline.json MACHINE BAILS

Each flow's figure is the median of its runs. The flows of the big page with one user are compared by the server's
CPU time per request, which depends little on what else the machine runs; the click on the 25-row page with 16 users
on 8 cores, where a lock shows (#821, #843), by its throughput too. `compare` prints each flow against the baseline and
exits with 1 when one is worse by more than TOLERANCE (0.25 by default, a quarter), or when a run had errors; with 2
when the baseline is of another machine, whose numbers do not compare with this one's.
"""

import datetime
import glob
import json
import os
import re
import statistics
import sys

# The flows: the runs' file names, what each is, and the figures compared, each with whether more is better.
FLOWS = {
    "new": ("bails-memory-new-u1", "First GET of the big page, 1 user", {"cpu_ms_per_request": False}),
    "row": ("bails-memory-row-u1", "Ajax click on a row of the big page, 1 user", {"cpu_ms_per_request": False}),
    "list": ("bails-memory-list-u1", "Ajax click that updates the whole list, 1 user", {"cpu_ms_per_request": False}),
    "get": ("bails-memory-get-u1", "GET after an action, 1 user", {"cpu_ms_per_request": False}),
    "row-25-rows-16-users": (
        "bails-rows25-row-u16",
        "Ajax click on a row of the 25-row page, 16 users on 8 cores",
        {"cpu_ms_per_request": False, "throughput": True},
    ),
}
NAMES = {"cpu_ms_per_request": "CPU / request (ms)", "throughput": "requests / s"}
FORMATS = {"cpu_ms_per_request": "{:,.3f}", "throughput": "{:,.0f}"}


def measured(runs):
    """The median of each flow's figures in the directory `runs`, and the runs that had errors."""
    flows, failed = {}, []
    for flow, (prefix, _, figures) in FLOWS.items():
        found = []
        for path in sorted(glob.glob(os.path.join(runs, f"{prefix}-r*.json"))):
            if not re.search(r"-r\d+\.json$", path):
                continue
            with open(path) as f:
                run = json.load(f)
            if run.get("errors"):
                failed.append(f"{os.path.basename(path)}: {run['errors']} errors, the last: {run.get('last_error')}")
            found.append(run)
        if found:
            flows[flow] = {figure: statistics.median(run[figure] for run in found) for figure in figures}
    return flows, failed


def compare(baseline_path, runs, machine):
    again = "Check out the last release, write one there with bench/run.sh baseline, and run regress again here."
    if not os.path.exists(baseline_path):
        print(f"No baseline at {baseline_path}. {again}")
        return 2
    with open(baseline_path) as f:
        baseline = json.load(f)
    if baseline.get("machine") != machine:
        print(f"The baseline was written on «{baseline.get('machine')}», this is «{machine}»: their numbers do not")
        print(f"compare. {again}")
        return 2
    tolerance = float(os.environ.get("TOLERANCE", "0.25"))
    flows, failed = measured(runs)
    print(f"Against {os.path.basename(baseline_path)}, Bails {baseline.get('bails')} of {baseline.get('written')}:")
    print(f"worse by more than {tolerance:.0%} fails.\n")
    print("| Flow | Figure | Baseline | Now | Change | |")
    print("|---|---|---:|---:|---:|---|")
    worse, better = [], False
    for flow, (_, title, figures) in FLOWS.items():
        for figure, more_is_better in figures.items():
            then = baseline.get("flows", {}).get(flow, {}).get(figure)
            now = flows.get(flow, {}).get(figure)
            if then is None or now is None:
                print(f"| {title} | {NAMES[figure]} | {then or '–'} | {now or '–'} | | not run |")
                if now is None:
                    worse.append(f"{title}: not run")
                continue
            change = now / then - 1
            bad = -change if more_is_better else change
            verdict = "worse" if bad > tolerance else "better" if bad < -tolerance else "ok"
            then, now = FORMATS[figure].format(then), FORMATS[figure].format(now)
            print(f"| {title} | {NAMES[figure]} | {then} | {now} | {change:+.0%} | {verdict} |")
            if verdict == "worse":
                worse.append(f"{title}: {NAMES[figure]} {then} → {now} ({change:+.0%})")
            better |= verdict == "better"
    print()
    if better:
        print("Better than the baseline: write the new numbers with bench/run.sh build baseline, with the change.\n")
    for problem in failed + worse:
        print(f"- {problem}")
    if failed or worse:
        print("\nWorse than the last release: find the commit with git bisect and this step.")
        return 1
    print("No flow is worse than the last release.")
    return 0


def write(runs, baseline_path, machine, bails):
    flows, failed = measured(runs)
    if failed or set(flows) != set(FLOWS):
        for problem in failed:
            print(f"- {problem}")
        print(f"Not written: every flow must run without errors; ran {sorted(flows)}.")
        return 1
    with open(baseline_path, "w") as f:
        json.dump(
            {
                "machine": machine,
                "bails": bails,
                "written": datetime.date.today().isoformat(),
                "flows": {flow: {k: round(v, 4) for k, v in figures.items()} for flow, figures in flows.items()},
            },
            f,
            indent=2,
        )
        f.write("\n")
    print(f"Wrote {baseline_path}: commit it with the change that made these numbers.")
    return 0


if __name__ == "__main__":
    if sys.argv[1] == "compare":
        sys.exit(compare(sys.argv[2], sys.argv[3], sys.argv[4]))
    elif sys.argv[1] == "write":
        sys.exit(write(sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]))
    else:
        sys.exit(f"compare or write, not {sys.argv[1]}")
