# Results of after-look

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 3 s, runs of 8 s, at most 6 CPUs busy elsewhere before each run
bails: 8d0c7657
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 12.15 (11.49–12.82) | 19.28 (16.97–21.59) | 22.90 (21.10–24.71) | 10.79 (10.21–11.38) | 17.57 (15.31–19.82) | 20.74 (19.91–21.57) | 0.011 (0.011–0.012) | 78 (73–82) | 11.87 (11.21–12.54) | 5.1 (4.3–6.0) | 4.8–5.7 |
| Ajax: one row | bails-memory | 1 | 0.32 (0.32–0.33) | 0.40 (0.38–0.42) | 0.47 (0.45–0.48) | 0.20 (0.20–0.20) | 0.26 (0.25–0.28) | 0.30 (0.29–0.31) | 0.008 (0.008–0.008) | 2,966 (2,922–3,010) | 0.26 (0.25–0.26) | 3.6 (3.2–4.1) | 5.9–6.1 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | row | 1 | 5,886 | 25 | 3.9 | – |
