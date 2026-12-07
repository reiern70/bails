# Results of after

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 30 s, at most 6 CPUs busy elsewhere before each run
bails: e47d261
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Ajax: one row | bails-memory | 1 | 0.26 (0.26–0.26) | 0.29 (0.29–0.30) | 0.35 (0.33–0.35) | 0.16 (0.16–0.16) | 0.18 (0.18–0.18) | 0.21 (0.20–0.21) | 0.008 (0.008–0.008) | 3,762 (3,761–3,765) | 0.21 (0.21–0.21) | 0.1 (0.1–0.2) | 1.4–2.8 |
| Ajax: one row | bails-memory (2 errors) | 4 | 0.27 (0.27–0.27) | 0.32 (0.31–0.33) | 0.40 (0.38–0.41) | 0.16 (0.16–0.16) | 0.18 (0.18–0.19) | 0.21 (0.21–0.22) | 0.009 (0.009–0.009) | 14,207 (14,126–14,266) | 0.21 (0.21–0.21) | 0.1 (0.1–0.1) | 1.9–3.6 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | row | 1 | 5,884 | 25 | 3.8 | – |
| bails-memory | row | 4 | 5,884 | 26 | 4.8 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | – | – | – |
| Ajax: one row | 132 | 514 | – |
| Ajax: whole list | – | – | – |
| GET after an action | – | – | – |
