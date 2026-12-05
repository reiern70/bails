# Results of 2026-12-05: Bails after #141 (#141 on main at 7a13259)

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: not run (Bails only)
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: 7a13259 with #141
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 6.46 (6.13–7.21) | 8.35 (6.56–13.15) | 10.11 (6.91–19.91) | 4.93 (4.60–5.34) | 6.44 (4.87–9.76) | 8.37 (5.11–14.79) | 0.015 (0.010–0.016) | 153 (115–162) | 5.42 (4.88–7.05) | 5.2 (2.3–8.7) | 11.9–21.6 |
| First GET | bails-memory | 4 | 7.63 (7.13–7.88) | 11.69 (9.81–16.86) | 14.37 (11.48–29.00) | 5.27 (5.15–5.30) | 9.27 (6.18–11.75) | 10.79 (8.91–20.92) | 0.023 (0.010–0.027) | 493 (436–539) | 5.93 (5.52–6.24) | 4.8 (2.2–5.9) | 9.2–11.5 |
| Ajax: one row | bails-memory | 1 | 0.29 (0.29–0.31) | 0.40 (0.36–0.40) | 0.46 (0.42–0.53) | 0.18 (0.18–0.19) | 0.26 (0.23–0.26) | 0.31 (0.27–0.32) | 0.009 (0.008–0.009) | 3,149 (3,135–3,344) | 0.25 (0.24–0.25) | 3.9 (3.1–5.4) | 7.3–10.5 |
| Ajax: one row | bails-memory | 4 | 0.32 (0.31–0.37) | 0.50 (0.44–0.64) | 0.72 (0.59–1.19) | 0.19 (0.19–0.20) | 0.26 (0.24–0.31) | 0.36 (0.32–0.48) | 0.010 (0.009–0.011) | 11,458 (9,408–12,211) | 0.25 (0.24–0.26) | 3.0 (2.0–5.1) | 7.4–8.0 |
| Ajax: whole list | bails-memory | 1 | 7.69 (7.30–7.83) | 9.97 (8.47–10.83) | 12.63 (11.51–12.89) | 5.33 (5.12–5.34) | 5.97 (5.68–8.09) | 9.44 (8.40–9.69) | 0.015 (0.012–0.015) | 125 (123–135) | 5.89 (5.53–5.98) | 5.1 (2.5–5.2) | 6.1–6.7 |
| Ajax: whole list | bails-memory | 4 | 8.88 (8.38–9.46) | 13.06 (11.99–16.64) | 15.88 (14.37–20.79) | 5.69 (5.63–6.29) | 8.66 (8.19–11.65) | 10.54 (9.75–14.84) | 0.014 (0.011–0.020) | 428 (387–454) | 6.43 (6.29–6.72) | 1.7 (1.3–3.0) | 6.5–6.9 |
| GET after an action | bails-memory | 1 | 5.84 (5.65–6.64) | 6.51 (6.48–7.95) | 8.42 (7.22–10.67) | 4.59 (4.48–4.96) | 4.90 (4.79–5.84) | 6.71 (5.41–8.50) | 0.005 (0.005–0.007) | 171 (148–175) | 4.87 (4.76–5.42) | 2.0 (1.5–5.2) | 5.1–5.9 |
| GET after an action | bails-memory | 4 | 7.18 (6.65–7.23) | 10.35 (8.52–11.37) | 13.09 (9.20–14.67) | 5.12 (4.87–5.14) | 7.02 (5.06–8.76) | 9.82 (5.26–10.78) | 0.005 (0.004–0.006) | 529 (515–588) | 5.53 (5.09–5.68) | 3.5 (1.4–3.6) | 6.1–6.7 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 25 | 6.9 | – |
| bails-memory | list | 4 | 9 | 25 | 5.9 | – |
| bails-memory | row | 1 | 5,883 | 26 | 4.8 | – |
| bails-memory | row | 4 | 5,883 | 25 | 5.0 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 4,746 | 80,223 | – |
| Ajax: one row | 102 | 2,472 | – |
| Ajax: whole list | 5,891 | 80,141 | – |
| GET after an action | 4,528 | 80,091 | – |
