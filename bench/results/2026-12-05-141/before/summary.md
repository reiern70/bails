# Results of 2026-12-05: Bails before #141 (main at 7a13259)

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: not run (Bails only)
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: 7a13259
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 8.88 (8.02–9.87) | 11.57 (9.96–17.17) | 17.15 (15.97–21.73) | 7.17 (6.82–7.92) | 9.65 (8.40–14.44) | 14.60 (14.45–16.63) | 0.011 (0.011–0.017) | 109 (87–120) | 7.85 (7.37–9.86) | 5.3 (3.3–8.2) | 10.2–13.6 |
| First GET | bails-memory | 4 | 11.62 (11.59–11.85) | 17.10 (16.81–17.13) | 19.60 (19.15–19.75) | 8.68 (8.66–8.78) | 11.85 (11.46–12.07) | 13.95 (13.27–14.40) | 0.011 (0.010–0.013) | 334 (328–334) | 8.91 (8.88–9.03) | 1.4 (1.2–1.4) | 9.1–17.2 |
| Ajax: one row | bails-memory | 1 | 0.28 (0.27–0.28) | 0.33 (0.33–0.34) | 0.37 (0.37–0.38) | 0.18 (0.18–0.18) | 0.21 (0.21–0.22) | 0.25 (0.25–0.25) | 0.008 (0.008–0.008) | 3,542 (3,516–3,566) | 0.24 (0.24–0.24) | 1.2 (1.1–1.2) | 4.2–8.6 |
| Ajax: one row | bails-memory | 4 | 0.30 (0.30–0.30) | 0.40 (0.39–0.41) | 0.52 (0.52–0.53) | 0.18 (0.18–0.18) | 0.23 (0.22–0.23) | 0.29 (0.25–0.29) | 0.009 (0.009–0.009) | 12,666 (12,616–12,711) | 0.24 (0.24–0.24) | 1.4 (1.2–1.6) | 4.6–5.4 |
| Ajax: whole list | bails-memory | 1 | 9.55 (9.53–9.58) | 10.21 (10.17–10.39) | 10.85 (10.77–10.88) | 7.19 (7.17–7.24) | 7.43 (7.42–7.45) | 7.65 (7.60–7.70) | 0.011 (0.011–0.012) | 104 (104–105) | 7.49 (7.45–7.49) | 1.2 (1.2–1.4) | 2.9–4.7 |
| Ajax: whole list | bails-memory | 4 | 13.61 (11.99–15.32) | 22.85 (17.44–23.79) | 27.78 (20.49–27.88) | 9.95 (9.35–11.08) | 16.89 (12.42–18.35) | 20.15 (14.41–21.30) | 0.016 (0.011–0.022) | 272 (251–322) | 10.22 (9.71–10.81) | 3.4 (1.2–5.3) | 3.1–6.8 |
| GET after an action | bails-memory | 1 | 8.54 (7.74–8.60) | 9.70 (8.16–14.94) | 13.35 (8.67–16.14) | 6.94 (6.49–7.07) | 7.64 (6.74–13.17) | 11.57 (7.08–14.20) | 0.008 (0.005–0.008) | 116 (109–130) | 7.31 (6.75–7.96) | 4.0 (1.2–5.1) | 4.7–6.9 |
| GET after an action | bails-memory | 4 | 9.34 (9.26–10.21) | 13.10 (12.77–16.36) | 14.63 (13.82–19.91) | 7.08 (7.06–7.38) | 7.50 (7.40–13.92) | 10.63 (7.95–15.37) | 0.005 (0.005–0.007) | 406 (365–408) | 7.37 (7.34–8.14) | 1.5 (1.3–3.5) | 5.3–6.0 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 24 | 5.3 | – |
| bails-memory | list | 4 | 9 | 25 | 11.9 | – |
| bails-memory | row | 1 | 5,883 | 25 | 4.2 | – |
| bails-memory | row | 4 | 5,883 | 26 | 4.9 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 6,027 | 132,152 | – |
| Ajax: one row | 103 | 2,476 | – |
| Ajax: whole list | 6,356 | 132,044 | – |
| GET after an action | 6,020 | 132,017 | – |
