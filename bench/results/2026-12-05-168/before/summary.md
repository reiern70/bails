# Results of 2026-12-05: Bails before #168 (main at c945836)

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: not run (Bails only)
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: c945836 (main, before #168)
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 6.29 (6.22–6.32) | 6.89 (6.82–6.98) | 7.36 (7.31–8.44) | 4.80 (4.75–4.83) | 5.17 (5.03–5.23) | 5.49 (5.42–6.73) | 0.010 (0.009–0.011) | 161 (159–161) | 5.14 (5.05–5.16) | 3.2 (3.1–3.2) | 5.5–7.5 |
| First GET | bails-memory | 4 | 7.10 (6.90–7.21) | 9.87 (9.10–10.07) | 11.85 (10.41–12.86) | 5.09 (5.03–5.21) | 6.28 (5.85–6.36) | 8.77 (7.95–9.54) | 0.010 (0.009–0.014) | 540 (531–564) | 5.49 (5.28–5.55) | 2.6 (1.2–3.3) | 5.5–6.0 |
| Ajax: one row | bails-memory | 1 | 0.28 (0.28–0.29) | 0.34 (0.33–0.39) | 0.44 (0.37–0.46) | 0.18 (0.18–0.19) | 0.22 (0.22–0.26) | 0.28 (0.25–0.31) | 0.008 (0.008–0.009) | 3,489 (3,247–3,547) | 0.24 (0.24–0.25) | 1.7 (1.2–4.1) | 3.6–5.1 |
| Ajax: one row | bails-memory | 4 | 0.34 (0.34–0.35) | 0.59 (0.55–0.63) | 0.91 (0.88–1.65) | 0.20 (0.20–0.20) | 0.32 (0.30–0.32) | 0.38 (0.35–0.38) | 0.011 (0.010–0.011) | 10,036 (9,617–10,434) | 0.27 (0.26–0.27) | 4.9 (4.3–5.3) | 9.1–13.4 |
| Ajax: whole list | bails-memory | 1 | 8.54 (8.41–9.63) | 11.13 (11.10–17.28) | 15.73 (14.72–22.89) | 5.45 (5.43–6.17) | 7.36 (7.30–10.99) | 11.55 (9.76–15.53) | 0.015 (0.015–0.016) | 114 (92–115) | 6.09 (6.03–7.35) | 4.6 (4.2–8.2) | 7.8–14.2 |
| Ajax: whole list | bails-memory | 4 | 9.56 (8.66–9.87) | 14.49 (12.43–15.60) | 17.55 (14.37–18.85) | 6.03 (5.76–6.21) | 10.17 (8.43–11.18) | 12.37 (9.89–13.75) | 0.019 (0.012–0.021) | 395 (380–440) | 6.75 (6.46–6.78) | 3.4 (1.2–3.6) | 9.5–19.0 |
| GET after an action | bails-memory | 1 | 5.90 (5.86–5.91) | 6.84 (6.16–7.43) | 8.90 (6.40–10.74) | 4.60 (4.56–4.66) | 5.09 (4.68–5.62) | 6.99 (4.88–7.54) | 0.006 (0.005–0.007) | 168 (165–169) | 4.94 (4.74–5.08) | 2.8 (1.2–3.8) | 5.5–13.9 |
| GET after an action | bails-memory | 4 | 7.42 (7.18–7.55) | 10.96 (10.80–12.16) | 14.60 (13.59–15.61) | 5.22 (5.12–5.24) | 8.41 (7.93–9.39) | 10.46 (9.51–11.27) | 0.006 (0.005–0.007) | 511 (493–526) | 5.76 (5.62–5.82) | 3.6 (3.2–4.2) | 6.5–10.5 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 25 | 7.6 | – |
| bails-memory | list | 4 | 9 | 25 | 5.7 | – |
| bails-memory | row | 1 | 5,883 | 26 | 4.5 | – |
| bails-memory | row | 4 | 5,883 | 26 | 5.8 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 4,749 | 80,230 | – |
| Ajax: one row | 103 | 2,471 | – |
| Ajax: whole list | 5,891 | 80,140 | – |
| GET after an action | 4,526 | 80,092 | – |
