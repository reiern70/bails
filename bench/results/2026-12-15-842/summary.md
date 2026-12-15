# Fewer walks for the presence hooks (#842)

Bails with the memory store, one user. Before is `9384ae6` (#843, whose presence hooks are those of `main` at
`b782491`), after is #842 on `main`. Two runs of 8 seconds each, after 3 of warm-up, before and after one after the
other, each started when the rest of the machine kept fewer than 3 CPUs busy; the server on one thread of each of the
8 cores, the driver on their siblings ([machine.txt](machine.txt)). "Other" is what the rest of the machine kept busy,
in CPUs.

| Page | Scenario | Run | Req/s | Server CPUs | Other | CPU / req | Server p50 | Server p99 |
|---|---|---|---:|---:|---:|---:|---:|---:|
| 2,000 rows | `row` | before 1 | 299 | 0.97 | 1.48 | 3.232 ms | 3.155 ms | 3.775 ms |
| 2,000 rows | `row` | before 2 | 305 | 0.97 | 1.04 | 3.176 ms | 3.123 ms | 3.443 ms |
| 2,000 rows | `row` | after 1 | 804 | 0.94 | 1.19 | 1.170 ms | 1.109 ms | 1.256 ms |
| 2,000 rows | `row` | after 2 | 786 | 0.94 | 1.55 | 1.196 ms | 1.111 ms | 1.873 ms |
| 2,000 rows | `new` | before 1 | 72 | 0.92 | 4.17 | 12.840 ms | 11.518 ms | 21.829 ms |
| 2,000 rows | `new` | before 2 | 78 | 0.92 | 2.35 | 11.846 ms | 11.263 ms | 16.924 ms |
| 2,000 rows | `new` | after 1 | 99 | 0.92 | 1.18 | 9.257 ms | 8.821 ms | 10.929 ms |
| 2,000 rows | `new` | after 2 | 99 | 0.92 | 0.77 | 9.316 ms | 8.933 ms | 11.318 ms |
| 25 rows | `row` | before 1 | 4,322 | 0.74 | 1.22 | 0.171 ms | 0.125 ms | 0.163 ms |
| 25 rows | `row` | before 2 | 4,239 | 0.74 | 1.32 | 0.174 ms | 0.124 ms | 0.172 ms |
| 25 rows | `row` | after 1 | 4,818 | 0.69 | 2.07 | 0.144 ms | 0.094 ms | 0.141 ms |
| 25 rows | `row` | after 2 | 4,807 | 0.69 | 1.11 | 0.143 ms | 0.095 ms | 0.131 ms |

Each run: `ROWS=<rows> BENCH_STORE=memory bench-bails` on the server's CPUs and
`bench-driver run bails <scenario> --users 1 --warmup 3 --secs 8 --pid <server>` on the driver's.
