# The lock behind the ceiling (#821)

The Ajax click on a row (`row`) of the big page with 25 rows (`ROWS=25`) or 2,000, Bails at `f213b36` with
[`locks.patch`](locks.patch), which counts, for each lock a request can take, how often it was taken, how often it
was already held, and how long the threads waited for it; and how long the memory store's was held. One run of
8 seconds each, after 3 of warm-up; the server on one thread of each of the 8 cores, the driver on their siblings
([machine.txt](machine.txt)). "Waiting" is the time waited for the lock in all, divided by the run's: how many of
the server's threads waited for it, on average. "Other" is what the rest of the machine kept busy, in CPUs.

| Rows | Store | Users | Also | Req/s | Server CPUs | Driver CPUs | Other | CPU / req | Server p50 | Server p99 | Lock | Taken / req | Found held | Waiting |
|---:|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|
| 25 | Memory store | 16 |  | 31,064 | 7.45 | 2.96 | 0.00 | 0.240 ms | 0.208 ms | 0.323 ms | `state::MemoryStore` | 3.0 | 48.55% | 0.814 |
| 25 | Memory store | 64 |  | 32,193 | 7.37 | 3.07 | 0.00 | 0.229 ms | 0.205 ms | 0.326 ms | `state::MemoryStore` | 3.0 | 50.57% | 0.920 |
| 25 | 64 memory stores | 16 |  | 34,293 | 7.94 | 3.37 | 0.12 | 0.232 ms | 0.184 ms | 0.247 ms | `state::MemoryStore` | 3.0 | 0.36% | 0.003 |
| 25 | 64 memory stores | 64 |  | 36,614 | 7.97 | 3.54 | 0.00 | 0.218 ms | 0.178 ms | 0.238 ms | `state::MemoryStore` | 3.0 | 0.86% | 0.006 |
| 25 | Sealed store | 16 |  | 34,232 | 7.82 | 3.39 | 0.74 | 0.228 ms | 0.188 ms | 0.244 ms | `renders::SpentKept` | 2.0 | 15.05% | 0.084 |
| 25 | Sealed store | 64 |  | 37,124 | 7.94 | 3.66 | 0.00 | 0.214 ms | 0.177 ms | 0.233 ms | `renders::SpentKept` | 2.0 | 15.79% | 0.084 |
| 25 | Memory store | 16 | 4 busy loops | 18,349 | 4.14 | 1.73 | 3.69 | 0.226 ms | 0.180 ms | 3.076 ms | `state::MemoryStore` | 3.0 | 23.60% | 2.507 |
| 25 | 64 memory stores | 16 | 4 busy loops | 21,096 | 4.64 | 1.98 | 3.17 | 0.220 ms | 0.162 ms | 3.704 ms | `state::MemoryStore` | 3.0 | 0.23% | 0.103 |
| 25 | Memory store | 16 | development | 31,371 | 7.43 | 2.96 | 0.00 | 0.237 ms | 0.206 ms | 0.324 ms | `state::MemoryStore` | 3.0 | 48.10% | 0.810 |
| 2,000 | Memory store | 16 |  | 2,022 | 7.99 | 0.20 | 0.01 | 3.953 ms | 3.843 ms | 4.639 ms | `state::MemoryStore` | 3.0 | 3.78% | 0.002 |
| 2,000 | Memory store | 16 | development | 2,042 | 8.00 | 0.20 | 0.01 | 3.915 ms | 3.816 ms | 4.350 ms | `state::MemoryStore` | 3.0 | 3.56% | 0.002 |

The memory store's lock, held (with the patch's own two clock reads):

| Rows | Store | Users | Also | Held in all | Each, on average | At most |
|---:|---|---:|---|---:|---:|---:|
| 25 | Memory store | 16 |  | 2,910 ms | 3.90 µs | 0.588 ms |
| 25 | Memory store | 64 |  | 2,988 ms | 3.87 µs | 0.122 ms |
| 25 | 64 memory stores | 16 |  | 3,197 ms | 3.88 µs | 2.846 ms |
| 25 | 64 memory stores | 64 |  | 3,339 ms | 3.80 µs | 1.452 ms |
| 25 | Memory store | 16 | 4 busy loops | 1,878 ms | 4.26 µs | 1.890 ms |
| 25 | 64 memory stores | 16 | 4 busy loops | 5,609 ms | 11.08 µs | 8.528 ms |
| 25 | Memory store | 16 | development | 2,903 ms | 3.85 µs | 0.667 ms |
| 2,000 | Memory store | 16 |  | 214 ms | 4.40 µs | 0.041 ms |
| 2,000 | Memory store | 16 | development | 213 ms | 4.35 µs | 0.034 ms |

Every lock each run took, with its counts, is in its `locks/<run>.locks.txt`; the driver's output in
`locks/<run>.json`. The profile of the click on the 2,000-row page, one user, the server on 4 cores, without the
patch: [profile/bails-row-rows2000-u1.txt](profile/bails-row-rows2000-u1.txt).
