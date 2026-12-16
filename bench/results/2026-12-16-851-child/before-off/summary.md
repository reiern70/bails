# Results of before-off

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 3 s, runs of 8 s, at most 6 CPUs busy elsewhere before each run
bails: 30dae773
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 11.80 (11.63–11.97) | 15.19 (14.06–16.31) | 18.36 (16.17–20.55) | 10.43 (10.31–10.55) | 13.71 (12.67–14.74) | 17.29 (14.90–19.69) | 0.011 (0.011–0.011) | 82 (80–84) | 11.14 (10.85–11.44) | 3.6 (3.2–4.1) | 6.9–7.2 |
| Ajax: one row | bails-memory | 1 | 0.68 (0.67–0.69) | 1.04 (0.97–1.11) | 1.25 (1.19–1.31) | 0.56 (0.55–0.56) | 0.86 (0.79–0.94) | 1.05 (1.01–1.08) | 0.008 (0.008–0.008) | 1,365 (1,333–1,397) | 0.65 (0.63–0.66) | 3.5 (3.3–3.7) | 6.9–8.6 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | row | 1 | 5,883 | 25 | 4.0 | – |
