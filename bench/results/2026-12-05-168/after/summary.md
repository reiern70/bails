# Results of 2026-12-05: Bails after #168 (#168 on main at c945836)

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: not run (Bails only)
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: c945836 with #168 (8e2e2db)
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 4.27 (4.06–4.31) | 6.74 (5.05–6.89) | 7.84 (6.17–11.78) | 2.92 (2.84–2.93) | 4.93 (3.17–5.35) | 5.92 (3.85–7.63) | 0.011 (0.011–0.013) | 224 (215–242) | 3.42 (3.16–3.43) | 4.4 (3.5–4.6) | 8.4–10.7 |
| First GET | bails-memory | 4 | 4.54 (4.49–5.54) | 6.05 (5.94–9.30) | 8.55 (7.43–11.85) | 3.15 (3.12–3.32) | 3.50 (3.38–6.26) | 6.15 (5.74–7.10) | 0.012 (0.011–0.029) | 850 (661–867) | 3.44 (3.39–4.04) | 2.0 (1.9–5.3) | 6.9–14.2 |
| Ajax: one row | bails-memory | 1 | 0.31 (0.29–0.31) | 0.39 (0.36–0.39) | 0.45 (0.43–0.45) | 0.19 (0.18–0.19) | 0.26 (0.23–0.26) | 0.31 (0.28–0.31) | 0.009 (0.008–0.009) | 3,155 (3,127–3,305) | 0.26 (0.25–0.26) | 5.2 (3.4–5.3) | 5.9–7.0 |
| Ajax: one row | bails-memory | 4 | 0.35 (0.34–0.37) | 0.63 (0.59–0.74) | 1.03 (1.01–1.99) | 0.20 (0.20–0.21) | 0.32 (0.32–0.33) | 0.43 (0.37–0.46) | 0.011 (0.010–0.011) | 9,408 (9,208–10,045) | 0.27 (0.27–0.27) | 5.3 (4.4–5.4) | 7.1–7.6 |
| Ajax: whole list | bails-memory | 1 | 5.68 (5.32–6.56) | 6.39 (5.90–7.61) | 6.60 (6.49–9.51) | 3.20 (3.19–3.38) | 3.35 (3.31–3.90) | 3.63 (3.36–6.10) | 0.011 (0.010–0.015) | 175 (153–189) | 3.47 (3.46–3.82) | 1.2 (1.1–4.4) | 4.7–8.4 |
| Ajax: whole list | bails-memory | 4 | 6.22 (5.80–6.90) | 9.98 (8.52–11.23) | 13.16 (11.11–14.02) | 3.45 (3.44–3.55) | 5.92 (5.16–6.76) | 7.23 (6.72–7.61) | 0.016 (0.013–0.025) | 602 (539–654) | 3.88 (3.85–4.21) | 2.6 (1.7–4.4) | 4.5–5.9 |
| GET after an action | bails-memory | 1 | 3.83 (3.70–3.96) | 4.56 (4.52–4.64) | 5.29 (4.89–5.40) | 2.71 (2.68–2.71) | 2.96 (2.89–2.97) | 3.48 (2.97–4.23) | 0.004 (0.004–0.005) | 261 (252–265) | 3.00 (2.92–3.00) | 1.5 (1.1–1.9) | 4.0–6.7 |
| GET after an action | bails-memory | 4 | 4.66 (4.52–5.08) | 7.06 (6.21–8.84) | 9.01 (8.27–12.28) | 3.19 (3.11–3.23) | 5.67 (3.46–6.24) | 6.68 (5.93–7.43) | 0.005 (0.005–0.008) | 814 (710–852) | 3.60 (3.41–3.86) | 2.5 (2.0–4.9) | 7.3–9.6 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 25 | 5.2 | – |
| bails-memory | list | 4 | 9 | 25 | 7.1 | – |
| bails-memory | row | 1 | 5,883 | 26 | 4.6 | – |
| bails-memory | row | 4 | 5,883 | 26 | 5.6 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 4,199 | 52,083 | – |
| Ajax: one row | 103 | 2,471 | – |
| Ajax: whole list | 5,326 | 52,141 | – |
| GET after an action | 3,994 | 52,078 | – |
