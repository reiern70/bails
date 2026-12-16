# Results of after-off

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
| First GET | bails-memory | 1 | 10.97 (10.67–11.26) | 15.77 (12.84–18.70) | 21.17 (15.58–26.77) | 9.81 (9.64–9.99) | 14.24 (11.48–16.99) | 19.02 (14.93–23.11) | 0.011 (0.010–0.011) | 86 (81–92) | 10.63 (10.19–11.06) | 3.6 (2.9–4.3) | 5.7–6.1 |
| Ajax: one row | bails-memory | 1 | 0.32 (0.32–0.32) | 0.43 (0.43–0.44) | 0.48 (0.48–0.49) | 0.20 (0.20–0.20) | 0.29 (0.29–0.29) | 0.32 (0.31–0.32) | 0.008 (0.008–0.008) | 2,949 (2,949–2,950) | 0.26 (0.26–0.27) | 4.0 (4.0–4.1) | 6.0–6.6 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | row | 1 | 5,886 | 25 | 4.0 | – |
