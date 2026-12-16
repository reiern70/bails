# Results of before-look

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
| First GET | bails-memory | 1 | 11.71 (10.93–12.48) | 17.38 (13.25–21.50) | 20.07 (16.96–23.19) | 10.40 (9.64–11.15) | 15.94 (11.89–20.00) | 18.50 (15.50–21.51) | 0.011 (0.010–0.012) | 80 (72–89) | 11.52 (10.20–12.83) | 4.1 (2.7–5.5) | 5.4–7.0 |
| Ajax: one row | bails-memory | 1 | 0.68 (0.67–0.68) | 1.18 (0.96–1.40) | 1.67 (1.27–2.07) | 0.54 (0.54–0.55) | 0.94 (0.77–1.11) | 1.14 (1.04–1.23) | 0.009 (0.008–0.009) | 1,310 (1,227–1,392) | 0.66 (0.62–0.70) | 4.9 (4.3–5.5) | 6.9–7.8 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | row | 1 | 5,883 | 26 | 4.4 | – |
