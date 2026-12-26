#!/usr/bin/env python3
"""The median time of each step of lists.rs, and of its queries from PostgreSQL's log: report.py TIMES LOG"""

import re
import sys
from collections import defaultdict
from statistics import median

times, shown = defaultdict(list), {}
for line in open(sys.argv[1], encoding="utf-8"):
    kind, *rest = line.rstrip("\n").split("\t")
    # The test's own first line has no end of line before the first step.
    if kind.endswith("step") and len(rest) == 2:
        times[rest[0]].append(float(rest[1]))
    elif kind == "shown":
        shown[rest[0]] = rest[1]

# A statement has a line for its parse, its bind, which plans it, and its execution: their sum is its time.
line_of = re.compile(r"\[\d+\] LOG:  duration: ([\d.]+) ms  (?:parse|bind|execute) [^:]+: (.*)")
queries, step, run = defaultdict(lambda: defaultdict(list)), None, None
for line in open(sys.argv[2], encoding="utf-8", errors="replace"):
    found = line_of.search(line)
    if not found:
        continue
    took, sql = float(found[1]), found[2]
    mark = re.match(r"SELECT 'lists (begin|end): (.*)'", sql)
    if mark:
        if mark[1] == "begin" and step is None:
            step, run = mark[2], defaultdict(float)
        elif mark[1] == "end" and step is not None:
            for text, total in run.items():
                queries[step][text].append(total)
            step = None
    elif step is not None:
        run[sql] += took

least = float(sys.argv[3]) if len(sys.argv) > 3 else 1.0
for name, all_times in times.items():
    print(f"{name}: {median(all_times):,.0f} ms ({min(all_times):,.0f} to {max(all_times):,.0f}); {shown.get(name, '')}")
    for text, took in sorted(queries[name].items(), key=lambda query: -median(query[1])):
        if median(took) >= least:
            print(f"    {median(took):8,.0f} ms  {text}")
