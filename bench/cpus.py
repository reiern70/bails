#!/usr/bin/env python3
"""Picks the CPUs for a measured run: samples how busy each CPU is over a few seconds, while the benchmark's servers
are idle, and prints the least busy physical cores, one thread of each, for the server and for the driver, and how
many CPUs the rest of the machine kept busy.

    python3 bench/cpus.py [SECS] [SERVER_CORES] [DRIVER_CORES] [siblings]   ->   "8,10,12,14 0,2,4,6 3.41"

With `siblings`, the driver runs on the other thread of each of the server's cores, DRIVER_CORES left out: the server
can then have every core of the machine, as the run of `regress` that looks for a contended lock wants (#844). On a
machine without them, the driver gets cores of its own.
"""

import glob
import os
import sys
import time
from collections import defaultdict

SECS = float(sys.argv[1]) if len(sys.argv) > 1 else 3
SERVER = int(sys.argv[2]) if len(sys.argv) > 2 else 4
DRIVER = int(sys.argv[3]) if len(sys.argv) > 3 else 4
SIBLINGS = len(sys.argv) > 4 and sys.argv[4] == "siblings"


def sample():
    busy = {}
    with open("/proc/stat") as f:
        for line in f:
            name, *fields = line.split()
            if name.startswith("cpu") and name != "cpu":
                values = [int(v) for v in fields[:8]]
                busy[int(name[3:])] = (sum(values) - values[3] - values[4], sum(values))
    return busy


def cores():
    by_core = defaultdict(list)
    for path in glob.glob("/sys/devices/system/cpu/cpu[0-9]*/topology/core_id"):
        cpu = int(path.split("/")[5][3:])
        with open(path) as f:
            by_core[int(f.read())].append(cpu)
    return {core: sorted(cpus) for core, cpus in by_core.items()}


before = sample()
time.sleep(SECS)
after = sample()
use = {cpu: (after[cpu][0] - before[cpu][0]) / max(1, after[cpu][1] - before[cpu][1]) for cpu in after}
ranked = sorted(cores().items(), key=lambda core: (sum(use[cpu] for cpu in core[1]), core[0]))
if SIBLINGS and all(len(cpus) > 1 for _, cpus in ranked[:SERVER]):
    server = ",".join(str(cpu) for cpu in sorted(cpus[0] for _, cpus in ranked[:SERVER]))
    driver = ",".join(str(cpu) for cpu in sorted(cpus[1] for _, cpus in ranked[:SERVER]))
else:
    chosen = [cpus[0] for _, cpus in ranked[: SERVER + DRIVER]]
    server = ",".join(str(cpu) for cpu in sorted(chosen[:SERVER]))
    driver = ",".join(str(cpu) for cpu in sorted(chosen[SERVER:]))
if not server or not driver:
    sys.exit(f"{len(ranked)} cores: too few for {SERVER} for the server and {DRIVER} for the driver")
print(server, driver, f"{sum(use.values()):.2f}")
