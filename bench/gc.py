#!/usr/bin/env python3
"""Sets the pauses of Wicket's collector, as JFR recorded them, beside the requests of the same run.

    python3 bench/gc.py <jfr print --json> <the trace of bench-driver open>

A request met a pause when the time from when it was due to when it ended overlaps it. Prints JSON: the pauses, and the
latencies of all the requests, of those that met a pause and of the others.
"""

import json
import sys
from bisect import bisect_left
from datetime import datetime, timezone


def nanos(time):
    """An ISO time of JFR, with up to 9 digits of a second, as ns since the epoch."""
    head, tail = time.split(".")
    digits = "".join(c for c in tail[: next((i for i, c in enumerate(tail) if not c.isdigit()), len(tail))])
    whole = datetime.fromisoformat(head + tail[len(digits):].replace("Z", "+00:00"))
    if whole.tzinfo is None:
        whole = whole.replace(tzinfo=timezone.utc)
    return int(whole.timestamp()) * 1_000_000_000 + int(digits.ljust(9, "0"))


def seconds(duration):
    """`PT0.00123S`, the only form a pause has."""
    return float(duration.removeprefix("PT").removesuffix("S"))


def percentile(values, percent):
    if not values:
        return None
    return values[max(0, -(-len(values) * percent // 100) - 1)]


def told(values):
    values = sorted(values)
    return {"requests": len(values), **{f"p{p}_ms": percentile(values, p) for p in (50, 95, 99)},
            "max_ms": values[-1] if values else None}


with open(sys.argv[1]) as f:
    events = json.load(f)["recording"]["events"]
with open(sys.argv[2]) as f:
    requests = [tuple(map(int, line.split())) for line in f]
first, last = requests[0][0], max(end for _, _, end in requests)
pauses, collections = [], {}
for event in events:
    values = event["values"]
    start = nanos(values["startTime"])
    if not first <= start <= last:
        continue
    if event["type"] == "jdk.GCPhasePause":
        pauses.append((start, start + int(seconds(values["duration"]) * 1e9)))
    else:
        collections[values["name"]] = collections.get(values["name"], 0) + 1
pauses.sort()
ends = [end for _, end in pauses]
met, others = [], []
for due, _, end in requests:
    after = bisect_left(ends, due)
    hit = after < len(pauses) and pauses[after][0] < end
    (met if hit else others).append((end - due) / 1e6)
lengths = sorted((end - start) / 1e6 for start, end in pauses)
every = sorted(met + others)
slowest = percentile(every, 99)
print(json.dumps({
    "seconds": (last - first) / 1e9,
    "collections": collections,
    "pauses": {"count": len(lengths), "total_ms": sum(lengths), "p50_ms": percentile(lengths, 50),
               "max_ms": lengths[-1] if lengths else None},
    "all": told(every),
    "met_a_pause": told(met),
    "others": told(others),
    "slowest_1_percent_that_met_a_pause":
        sum(ms >= slowest for ms in met) / max(1, sum(ms >= slowest for ms in every)),
}, indent=1))
