# Lists of deaf rows not walked for the presence hooks (#842)

Bails with the memory store, one user. Before is `dc878aa` (#846, the first part of #842, as merged into `main`), after
is the second part on it, with which the walks of the presence hooks skip the components that say they hear nothing.
Two runs of 8 seconds each, after 3 of warm-up, before and after one after the other, each started when the rest of the
machine kept fewer than 3 CPUs busy; the server on one thread of each of the 8 cores, the driver on their siblings
([machine.txt](machine.txt)). "Other" is what the rest of the machine kept busy, in CPUs.

| Page | Scenario | Run | Req/s | Server CPUs | Other | CPU / req | Server p50 | Server p99 |
|---|---|---|---:|---:|---:|---:|---:|---:|
| 2,000 rows | `row` | before 1 | 819 | 0.94 | 0.06 | 1.151 ms | 1.095 ms | 1.228 ms |
| 2,000 rows | `row` | before 2 | 808 | 0.94 | 0.02 | 1.165 ms | 1.109 ms | 1.245 ms |
| 2,000 rows | `row` | after 1 | 1,547 | 0.90 | 0.03 | 0.582 ms | 0.532 ms | 0.594 ms |
| 2,000 rows | `row` | after 2 | 1,583 | 0.90 | 0.02 | 0.566 ms | 0.516 ms | 0.578 ms |
| 2,000 rows | `new` | before 1 | 104 | 0.90 | 0.03 | 8.619 ms | 8.435 ms | 8.973 ms |
| 2,000 rows | `new` | before 2 | 107 | 0.93 | 0.03 | 8.734 ms | 8.378 ms | 9.300 ms |
| 2,000 rows | `new` | after 1 | 110 | 0.92 | 0.02 | 8.371 ms | 8.114 ms | 8.893 ms |
| 2,000 rows | `new` | after 2 | 108 | 0.90 | 0.03 | 8.345 ms | 8.006 ms | 8.977 ms |
| 25 rows | `row` | before 1 | 5,219 | 0.70 | 0.01 | 0.135 ms | 0.090 ms | 0.112 ms |
| 25 rows | `row` | before 2 | 5,180 | 0.70 | 0.02 | 0.135 ms | 0.090 ms | 0.115 ms |
| 25 rows | `row` | after 1 | 5,468 | 0.69 | 0.02 | 0.127 ms | 0.082 ms | 0.104 ms |
| 25 rows | `row` | after 2 | 5,441 | 0.69 | 0.03 | 0.127 ms | 0.082 ms | 0.108 ms |

Each run: `ROWS=<rows> BENCH_STORE=memory bench-bails` on the server's CPUs and
`bench-driver run bails <scenario> --users 1 --warmup 3 --secs 8 --pid <server>` on the driver's.
