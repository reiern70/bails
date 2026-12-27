# Benchmarks: Bails and Wicket

How fast and how light is a page in Bails next to the same page in [Apache Wicket](https://wicket.apache.org), and where
does each spend its time? [#38](https://github.com/reiern70/bails/issues/38) asked, and this answers it in two parts,
each written in both and measured on the same machine: one big page, which measures the frameworks alone, and
[the pages of an ordinary application, with PostgreSQL](#an-ordinary-application-with-postgresql), with Wicket on Spring
Boot too and under loads of fixed rates. On the big page Bails is many times faster. On the ordinary pages the
difference is much smaller, and Bails takes less CPU than Wicket on each, with its pages in files too.

Everything is in [`bench/`](../bench/): both applications, the driver, and one script that builds them, runs it all and
writes the results. The numbers below are from one machine, shared with other work while they were taken; each run
says how much of the machine the rest used.

## The page

2,000 customers in a table. Each row is the row itself and four components: the customer's name, its city, how many
times it was clicked on this page, and a link that adds one to that count by Ajax. That makes 10,000 components, plus
the page, the table's container and a link above it that reverses the rows' order by Ajax. The customers are in memory,
the same rows on both sides; the page keeps only its state: the order, and the clicks by customer id.

- **Bails** ([`bench/bails`](../bench/bails/src/main.rs)): a `DataPage` whose data, the customers, is loaded for each
  request and never stored, a `ListView` of rows, `Label`s and `Link`s. A release build on Axum, in production mode,
  with the default memory store; the sealed store too where said.
- **Wicket** ([`bench/wicket`](../bench/wicket/src/main/java/bench/BigPage.java)): Wicket 11.0.0 on Jetty 12.1 (ee11),
  Java 21, without Spring, in deployment mode, with Wicket's default page manager: the page kept in the session for the
  next request, serialized with the default `JavaSerializer` at the end of each request, and written to disk by
  `DiskPageStore` in a thread of its own. Written as a careful Wicket developer would: the customers come through a
  `LoadableDetachableModel`, so they are never serialized with the page; the labels' models are the list item's model
  mapped to a property (`item.getModel().map(Customer::name)`), so they keep no copies; `AjaxLink`s, so the page is
  stateful, as any page with Ajax is. The `ListView` keeps Wicket's default, `reuseItems` off. The serializer and the
  disk store are only wrapped, to time them. Until 2026-12-18 the disk store's wrapper did not say that it can work
  asynchronously, so the runs before wrote the page to disk within the request, against Wicket by the 263 to 366 µs of
  the write; the wrapper now says so, and [Several servers](#several-servers) is measured with it.

## The flows

Each flow is a closed loop of users, each with its own session (cookie) and connection, as a browser follows the
page:

- **First GET**: a fresh visit to `/big`, a new page instance each time. Wicket answers it with a redirect to the page's
  instance (`/big` → `/big?0`), which renders the page and keeps the output in a buffer, and the browser's second
  request fetches it: both are counted, as a user waits for both, and the render alone is given too.
- **Ajax, one row**: a click on a random row's link, which updates that row's count alone.
- **Ajax, whole list**: a click on the link that reverses the order, which updates the whole table, 2,000 rows.
- **GET after an action**: the page again from its stored state, as the `GET` after post/redirect/get: Bails' version
  URL (`?s=<token>`), Wicket's page instance (`?0`).

For each: the latencies the driver saw (p50, p95, p99), the server's own time per request (from when it had the
request to when its answer was ready: a servlet filter in front of Wicket, a middleware in front of Bails), the time of
the state's load and save within it, the throughput, and the server's CPU time per request (all its threads, from
`/proc/<pid>/stat`, so Wicket's collector, JIT and disk-writing thread are counted).

## Fairness

- One machine, no TLS, no proxy. The server runs on 4 CPUs, the driver on 4 others, each on a physical core of its
  own, the sibling hardware threads left free. The machine was shared with other builds, so before each run
  [`bench/cpus.py`](../bench/cpus.py) samples, for 3 seconds and with the servers idle, how busy each CPU is from
  `/proc/stat`, waits until the rest of the machine keeps fewer than 6 of its 16 CPUs busy, and pins the server and the
  driver (`taskset`) to the least busy cores at that moment. Each run records its CPUs, the CPUs busy elsewhere during
  it, and the 1-minute load. The load average is not the gate: it counts the benchmark's own previous run.
- Each flow is warmed up first (8 seconds, the JIT included), and the warm-up is not counted. Wicket's heap is fixed
  (`-Xms4g -Xmx4g`, G1, the default collector). Bails is a release build (`cargo build --release`, with line tables for
  the flame graphs, which do not change the code).
- Three runs of 15 seconds per flow and number of users; the tables give the median, and the lowest and the highest in
  brackets.

## The machine

AMD Ryzen 7 5800H (8 cores, 16 hardware threads), 31 GB, Linux 6.8. Rust 1.100.1. Java: Temurin 21.0.13.1, G1. Bails
at `7bbfc2f`, Wicket 11.0.0, Jetty 12.1.14. The results of the run quoted here, with every number, are in
[`bench/results/2026-12-05/`](../bench/results/2026-12-05/summary.md).

## In short

| One user, server time p50 (p99) | Bails | Wicket | Wicket ÷ Bails |
|---|---:|---:|---:|
| First GET, 10,000 components | 4.26 ms (6.40) | 28.11 ms (33.41) | 6.6× |
| Ajax: one row | 0.18 ms (0.25) | 9.07 ms (10.31) | 50× |
| Ajax: whole list, 2,000 rows | 4.38 ms (4.78) | 34.77 ms (43.21) | 7.9× |
| GET after an action | 3.88 ms (4.14) | 31.47 ms (44.01) | 8.1× |
| Server CPU per first GET | 4.55 ms | 32.44 ms | 7.1× |
| State kept per page | 9 B to 5.9 KB | 621 to 680 KB | 100× or more |
| Memory with 1,000 sessions holding the page | 14 MB | 3,851 MB (1,066 MB heap in use) | 275× |
| Startup to the first answer | 16 ms | 1,501 ms | 94× |
| The page's HTML, gzipped | 43.4 KB | 31.0 KB | 0.7× |

These are Bails at `7bbfc2f`. Later, with the links' keys of [#131](https://github.com/reiern70/bails/issues/131),
the escaping of [#141](https://github.com/reiern70/bails/issues/141) and the keys made cheap by
[#168](https://github.com/reiern70/bails/issues/168), the first GET takes 2.92 ms, the Ajax update of the whole list
3.20 ms and the GET after an action 2.71 ms ([The links' keys](#the-links-keys-168)).

What the issue guessed, against what was measured: CPU per request 3 to 10 times lower (measured 7 to 8 times for the
renders, 42 times for the Ajax click on a row); memory per session 10 to 100 times smaller (measured about 100 times
for the state, and none at all on the server with the sealed store); startup in milliseconds instead of seconds
(16 ms against 1.5 s). The one figure against Bails: its HTML is larger, 659 KB against 412 KB, 43 KB against 31 KB
gzipped. Since its links work without the client ([#131](https://github.com/reiern70/bails/issues/131)) and its
elements carry only the ids they need ([#140](https://github.com/reiern70/bails/issues/140)), it is 512 KB, 58 KB
gzipped; with a nonce in each link's key for each answer ([#210](https://github.com/reiern70/bails/issues/210)), 526 KB,
still 58 KB gzipped (see [The page's HTML](#the-pages-html)).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/server-time-dark.svg">
  <img alt="Server time per request, p50, one user: first GET Bails 4.26 ms, Wicket 28.11 ms; Ajax one row 0.18 ms and 9.07 ms; Ajax whole list 4.38 ms and 34.77 ms; GET after an action 3.88 ms and 31.47 ms" src="benchmarks/server-time-light.svg">
</picture>

## Render and re-render

Server time per request in ms, p50, p95 and p99, the median of 3 runs; the server's CPU time per request; the time of
the state's load and save within each request; the throughput. With 1 user, then 4.

| 1 user | Server | p50 | p95 | p99 | CPU / req | State load + save | Req/s |
|---|---|---:|---:|---:|---:|---:|---:|
| First GET | Bails, memory store | 4.26 | 4.51 | 6.40 | 4.55 | 0.011 | 178 |
| | Bails, sealed store | 3.99 | 4.41 | 6.80 | 4.28 | 0.005 | 185 |
| | Wicket | 28.11 | 28.87 | 33.41 | 32.44 | 6.56 | 32 |
| Ajax: one row | Bails, memory store | 0.18 | 0.22 | 0.25 | 0.23 | 0.008 | 3,524 |
| | Bails, sealed store | 0.22 | 0.27 | 0.33 | 0.29 | 0.022 | 2,783 |
| | Wicket | 9.07 | 9.82 | 10.31 | 9.62 | 7.32 | 105 |
| Ajax: whole list | Bails, memory store | 4.38 | 4.60 | 4.78 | 4.63 | 0.010 | 154 |
| | Bails, sealed store | 4.38 | 4.55 | 4.75 | 4.62 | 0.009 | 152 |
| | Wicket | 34.77 | 37.10 | 43.21 | 37.85 | 7.32 | 27 |
| GET after an action | Bails, memory store | 3.88 | 4.07 | 4.14 | 4.08 | 0.004 | 196 |
| | Bails, sealed store | 3.89 | 4.10 | 4.20 | 4.10 | 0.005 | 196 |
| | Wicket | 31.47 | 36.60 | 44.01 | 32.91 | 7.10 | 30 |

| 4 users | Server | p50 | p95 | p99 | CPU / req | State load + save | Req/s |
|---|---|---:|---:|---:|---:|---:|---:|
| First GET | Bails, memory store | 4.63 | 7.86 | 9.32 | 5.22 | 0.012 | 563 |
| | Wicket | 33.74 | 52.23 | 62.77 | 37.95 | 8.69 | 100 |
| Ajax: one row | Bails, memory store | 0.20 | 0.33 | 0.38 | 0.27 | 0.010 | 9,981 |
| | Wicket | 10.44 | 16.43 | 24.24 | 11.04 | 9.07 | 337 |
| Ajax: whole list | Bails, memory store | 4.77 | 5.06 | 5.29 | 5.02 | 0.011 | 572 |
| | Wicket | 43.55 | 70.25 | 80.21 | 45.51 | 9.79 | 82 |
| GET after an action | Bails, memory store | 4.29 | 4.54 | 4.66 | 4.62 | 0.004 | 648 |
| | Wicket | 39.55 | 71.31 | 77.49 | 43.96 | 9.94 | 85 |

The spread of the three runs, the latencies the driver saw and the sealed store with 4 users are in the
[summary](../bench/results/2026-12-05/summary.md#latency); no group's p50 varied by more than 15% between its runs.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/cpu-dark.svg">
  <img alt="Server CPU time per request, one user: first GET Bails 4.55 ms, Wicket 32.44 ms; Ajax one row 0.23 ms and 9.62 ms; Ajax whole list 4.63 ms and 37.85 ms; GET after an action 4.08 ms and 32.91 ms" src="benchmarks/cpu-light.svg">
</picture>

**The state against the markup.** In Bails the state's load and save takes 4 to 22 µs of a request, so its time is
the markup: building the tree and rendering it. In Wicket, serializing the page takes 6.6 to 7.3 ms of each request
with one user (9 to 10 ms with four), whatever the request does, as Wicket serializes the whole page at its end; the
rest, the event and the render, is about 21.6 ms for the first GET, 1.8 ms for the Ajax click on a row, 27.5 ms for
the whole list and 24.4 ms for the GET after an action. So Bails renders the 10,000 components 5 to 6 times faster
than Wicket, and on an Ajax click that updates one cell, where Wicket's time is almost all serializing the page, 50
times faster.

**Wicket's first GET** is two requests: `/big`, which creates the page, renders it into a buffer, answers with a
redirect to the page's instance (`/big?0`) and serializes the page, and `/big?0`, which fetches the buffer (1.76 ms on
the server). The browser waits for both: 30.67 ms at p50 on the driver's side against Bails' 5.51 ms. The first
request alone, without the redirect, takes 21.17 ms on the driver's side, as Wicket sends the redirect before it
serializes the page; the server-side time above, 28.11 ms, includes the serializing.

**With more users** Wicket's tail grows faster than Bails': with 4 users its p99 is 62 to 80 ms against 5 to 9 ms. The
flame graphs below show no time of Wicket's collector in the request threads; what G1's pauses add is
[measured apart](#the-collectors-pauses).

## Scaling

A closed loop of 1, 4, 16 and 64 users, each with its session and its connection, against the server on 4 cores. One
run each; a run during which the rest of the machine kept more than 6 CPUs busy was done again.

| Flow | Server | Users | Req/s | Client p50 | Client p99 | Server p99 | CPU / req |
|---|---|---:|---:|---:|---:|---:|---:|
| First GET | Bails | 1 | 194 | 5.10 | 6.04 | 4.27 | 4.15 |
| | | 4 | 665 | 5.80 | 8.42 | 4.68 | 4.49 |
| | | 16 | 828 | 19.46 | 32.58 | 5.16 | 4.83 |
| | | 64 | 828 | 77.66 | 137.99 | 5.15 | 4.83 |
| | Wicket | 1 | 30 | 32.23 | 46.54 | 43.35 | 36.91 |
| | | 4 | 103 | 36.35 | 67.91 | 62.61 | 37.18 |
| | | 16 | 95 | 161.24 | 306.67 | 288.22 | 41.62 |
| | | 64 | 98 | 613.96 | 1,402.02 | 1,204.32 | 40.57 |
| Ajax: one row | Bails | 1 | 3,562 | 0.27 | 0.38 | 0.25 | 0.24 |
| | | 4 | 12,082 | 0.31 | 0.60 | 0.34 | 0.24 |
| | | 16 | 17,583 | 0.91 | 1.58 | 0.24 | 0.22 |
| | | 64 | 18,574 | 3.29 | 7.05 | 0.24 | 0.21 |
| | Wicket | 1 | 107 | 9.26 | 10.19 | 9.93 | 9.68 |
| | | 4 | 347 | 10.57 | 20.70 | 19.82 | 10.96 |
| | | 16 | 363 | 43.37 | 79.66 | 67.48 | 10.98 |
| | | 64 | 368 | 152.53 | 553.53 | 525.84 | 10.81 |

On 4 cores, Bails serves the 10,000-component page about 830 times a second and the Ajax click about 18,500 times a
second; Wicket about 100 and 370 times. Past 4 users both are saturated and the users queue: the client's latency grows
with them, the server's own time does not for Bails (p99 about 5 ms on the page, 0.24 ms on the click) and does for
Wicket (p99 1.2 s and 0.5 s with 64 users). With the server's p99 under 50 ms, the limit #38 names, Bails gives its
highest throughput at every count of users measured; Wicket keeps it only with 1 user on the page and up to 4 on the
click.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/scaling-dark.svg">
  <img alt="Throughput as users grow: first GET, Bails 194, 665, 828, 828 req/s and Wicket 30, 103, 95, 98 at 1, 4, 16, 64 users; Ajax one row, Bails 3,562, 12,082, 17,583, 18,574 and Wicket 107, 347, 363, 368" src="benchmarks/scaling-light.svg">
</picture>

## State per page

What the store keeps for each version of the page: the bytes, and the time to save them.

| | Bails | Wicket |
|---|---:|---:|
| State of a fresh page | 9 B (`postcard`) | 621 KB (`JavaSerializer`) |
| After clicks on ~1,500 of the 2,000 rows | 5,883 B | 680 KB |
| Token in the page, memory store | 24 to 26 B | the page id, `?0` |
| Token in the page, sealed store (signed) | 128 B fresh, 7,960 B with the 5.9 KB state | – |
| Save, per request | 4.7 to 5.4 µs (memory), 10.8 to 11.2 µs (sealed) | 6.9 to 10.0 ms to serialize |
| Written to disk | – | 621 to 680 KB in 263 to 366 µs, after the answer |

Wicket's page is the component tree: 10,000 components, their models, the Ajax behaviors, the list's items; the
customers are not in it, as they come through a `LoadableDetachableModel`. Bails' is the order and the clicks.

"Serialized to disk", on each side: Wicket's own chain, `SerializingPageStore` and `JavaSerializer` in the request,
then `AsynchronousPageStore` and `DiskPageStore` in a thread of their own, timed where they run. Bails' match for that
is a `BackedStore` over a `FileBacking`, behind a `Queued` that writes in the background; it came after these runs, and
[the pages with PostgreSQL](#state-and-memory) are measured with it. The benchmark's own file store
([`bench/bails/src/store.rs`](../bench/bails/src/store.rs), `BENCH_STORE=file`) writes each version into a file of its
own within the request, and was not measured further.

## Memory

Resident memory of the server (RSS), in MB, at rest and with sessions each holding the page after one Ajax click.

| | At rest | 100 sessions | 1,000 sessions |
|---|---:|---:|---:|
| Bails, memory store | 5 | 11 | 14 |
| Bails, sealed store | 5 | 13 | 13 |
| Wicket, heap fixed at 4 GB | 216 | 2,803 | 3,851 |

Wicket's heap is fixed, so its RSS follows its collector more than its need. After a full collection, its heap held
116 MB with 100 sessions and 1,066 MB with 1,000: about 1 MB for each session, the page Wicket keeps in the session
for the next request, as a live object. Its disk store held 62 MB and 620 MB, 621 KB for each session. Bails' memory
store holds 9 to 26 bytes of state per page and its token; with the sealed store, the server holds no state at all,
only the sessions.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="benchmarks/memory-dark.svg">
  <img alt="Resident memory: at rest Bails 5 MB, Wicket 216 MB; 100 sessions 11 MB and 2,803 MB; 1,000 sessions 14 MB and 3,851 MB" src="benchmarks/memory-light.svg">
</picture>

## Allocations

The bytes the server allocated per request, with one user, after the warm-up. Bails' are counted by a global
allocator in a build of its own (the counting costs, so the other numbers come from the build without it); Wicket's by
HotSpot's count of the bytes its threads allocated, the collector's and the disk writer's included.

| | Bails | Bails, allocations | Wicket | Wicket ÷ Bails |
|---|---:|---:|---:|---:|
| First GET | 5.2 MB | 105,902 | 38.7 MB | 7.5× |
| Ajax: one row | 102 KB | 2,469 | 5.0 MB | 49× |
| Ajax: whole list | 5.6 MB | 105,938 | 41.1 MB | 7.4× |
| GET after an action | 5.2 MB | 105,898 | 40.6 MB | 7.8× |

Bails makes about 53 allocations for each row it renders: a `String` for each label's text, the row's components,
its path and its id. [#141](https://github.com/reiern70/bails/issues/141) took about 26 of them off each row, mostly
the strings that escaping and the ids grew as they filled (see
[Escaping and the page's buffer](#escaping-and-the-pages-buffer-141));
[#140](https://github.com/reiern70/bails/issues/140) then left out the ids most elements do not need, whose
allocations are not measured here. Wicket's are the page's serialized bytes, the component tree rebuilt for each
render, and the markup. Where Wicket allocates:
[first GET](benchmarks/flame/wicket-new-alloc.svg), [Ajax click on a row](benchmarks/flame/wicket-row-alloc.svg)
(async-profiler, `-e alloc`).

What a page Wicket keeps in the session is made of, from the heap's class histogram with 100 sessions (107 pages):
per page, 6,000 `Label`s (288 KB), 6,000 lambda models (144 KB), 2,000 `ListItem`s (128 KB), the rows' `AjaxLink`s
and their behaviors, and the list item models, about 1.1 MB in all; the full histogram is in
[the results](../bench/results/2026-12-05/summary.md#allocations).

## Startup

From the start of the process to the page's first answer, 3 runs: Bails 16 ms (11 to 16), 5 MB of RSS; Wicket
1,501 ms (1,494 to 1,862), 245 MB.

## Where the time goes

Flame graphs of the server, sampled on its CPU time while 4 users ran each flow for 15 seconds after the warm-up:
Bails with `pprof` (999 samples a second of CPU time, `SIGPROF`), Wicket with async-profiler (`itimer`, every
millisecond of CPU time, `-XX:+DebugNonSafepoints`). Both sample CPU time, as `perf` was not open to the benchmark
(`perf_event_paranoid` 4). Click a frame to zoom in.

| | Bails | Wicket |
|---|---|---|
| First GET | [flame graph](benchmarks/flame/bails-new.svg) | [flame graph](benchmarks/flame/wicket-new.svg) |
| Ajax: one row | [flame graph](benchmarks/flame/bails-row.svg) | [flame graph](benchmarks/flame/wicket-row.svg) |
| Ajax: whole list | [flame graph](benchmarks/flame/bails-list.svg) | [flame graph](benchmarks/flame/wicket-list.svg) |

- **Wicket, first GET and whole list:** about 61% of the samples render the page. Half of that, about 30% of all, writes
  the Ajax binding of each link into the page's head (`renderHead`: `Wicket.Ajax.ajax({...})` for each of the 2,001
  links). About 22% serializes the page, 4 to 6% builds the list's items again (`ListView.onPopulate`, as
  `reuseItems` is off), 4 to 5% is the JIT compiler.
- **Wicket, Ajax click on a row:** about 71% serializes the page, to update one cell; 5% detaches the components; 10% is
  the JIT compiler; 3% writes the page to disk.
- **Bails, first GET and whole list:** nearly all of it renders. HTML escaping takes 34 to 40% of the samples: it
  escapes the text character by character, decoding UTF-8 as it goes (`escape_into`). Growing the output buffer as it
  fills takes about 10% more. Both are fixed since [#141](https://github.com/reiern70/bails/issues/141): see
  [Escaping and the page's buffer](#escaping-and-the-pages-buffer-141).
- **Bails, Ajax click on a row:** the state store is 2%; the rest is the request: reading it, building the tree,
  finding the row and rendering one cell, and writing the answer.

## Escaping and the page's buffer (#141)

Since [#141](https://github.com/reiern70/bails/issues/141), Bails escapes HTML by scanning its bytes and copying the
runs between the five characters it escapes whole, without decoding UTF-8; makes the escaped values of attributes and
the components' ids at their size, instead of growing them from nothing; and starts a page's buffer at the size of its
last answer. The page's HTML is the same byte for byte.

Before is `main` at `7a13259`, after is #141 on it: Bails with the memory store, one after the other on the same
machine, with the settings above. `7a13259` already writes into each link the key that lets a browser without the
client follow it ([#131](https://github.com/reiern70/bails/issues/131)), about 3 ms of each render of this page, so
its numbers are higher than the ones above (`7bbfc2f`); that cost is
[#168](https://github.com/reiern70/bails/issues/168)'s, and both sides here pay it.

| Server time p50 (p99), ms | 1 user, before | 1 user, after | 4 users, before | 4 users, after |
|---|---:|---:|---:|---:|
| First GET | 7.17 (14.60) | 4.93 (8.37) | 8.68 (13.95) | 5.27 (10.79) |
| Ajax: one row | 0.18 (0.25) | 0.18 (0.31) | 0.18 (0.29) | 0.19 (0.36) |
| Ajax: whole list | 7.19 (7.65) | 5.33 (9.44) | 9.95 (20.15) | 5.69 (10.54) |
| GET after an action | 6.94 (11.57) | 4.59 (6.71) | 7.08 (10.63) | 5.12 (9.82) |

| One user, per request | CPU, before | CPU, after | Allocations, before | Allocations, after | Bytes, before | Bytes, after |
|---|---:|---:|---:|---:|---:|---:|
| First GET | 7.85 ms | 5.42 ms | 132,152 | 80,223 | 6.0 MB | 4.7 MB |
| Ajax: one row | 0.24 ms | 0.25 ms | 2,476 | 2,472 | 103 KB | 102 KB |
| Ajax: whole list | 7.49 ms | 5.89 ms | 132,044 | 80,141 | 6.4 MB | 5.9 MB |
| GET after an action | 7.31 ms | 4.87 ms | 132,017 | 80,091 | 6.0 MB | 4.5 MB |

The first GET takes 31% less time and CPU, the Ajax update of the whole list 26% less time and 21% less CPU, the
`GET` after an action 34% less time and 33% less CPU, and each of them makes 39% fewer allocations. The click on a row
renders one cell, where escaping never cost much: the same, within the noise. The rest of the machine kept more CPUs
busy during some of the after side's runs (a median of 3 to 5 for the row, the list with one user and the first GET
with four, against 1.2 to 1.4 before), which shows in their p99s; the p50s and the CPU per request moved together.

In the flame graphs of the first GET, escaping went from 26% of the samples to 5.5%, growing strings from 8% to 3%,
and making the components' ids from 7% to 3%; the links' keys of #168 are now 45% (see
[The links' keys](#the-links-keys-168)). After #141:
[first GET](benchmarks/flame/bails-new-141.svg), [Ajax, whole list](benchmarks/flame/bails-list-141.svg). Every
number is in the results, [before](../bench/results/2026-12-05-141/before/summary.md) and
[after](../bench/results/2026-12-05-141/after/summary.md), taken with
`SERVERS=bails-memory SCENARIOS="new row list get" USERS="1 4" RUNS=3 WARMUP=8 SECS=15 bench/run.sh build latency`
and the `alloc` and `profile` steps for Bails alone.

## The links' keys (#168)

Since [#131](https://github.com/reiern70/bails/issues/131), each link of a page writes into its `href` a key that
lets a browser without the client follow it: an HMAC of the session's key, the page instance and the link's event.
Each link derived the session's key again, an HMAC of its own, then started a new HMAC for its key, about ten blocks of
SHA-256 per link, and wrote its URL twice. Since [#168](https://github.com/reiern70/bails/issues/168), a page derives
the session's key once, feeds the HMAC what all its links share (its key schedule, the session's key and the instance)
once, at its first link, and each link clones that state and feeds it its target alone: two or three blocks. Each link
writes its URL once, into a buffer of its size. The keys are the same byte for byte, and bound to the same session,
page and event; the HMAC's state lives as long as the render, within the request.

Before is `main` at `c945836` (#141 included), after is #168 on it: Bails with the memory store, one after the other
on the same machine, with the settings above.

| Server time p50 (p99), ms | 1 user, before | 1 user, after | 4 users, before | 4 users, after |
|---|---:|---:|---:|---:|
| First GET | 4.80 (5.49) | 2.92 (5.92) | 5.09 (8.77) | 3.15 (6.15) |
| Ajax: one row | 0.18 (0.28) | 0.19 (0.31) | 0.20 (0.38) | 0.20 (0.43) |
| Ajax: whole list | 5.45 (11.55) | 3.20 (3.63) | 6.03 (12.37) | 3.45 (7.23) |
| GET after an action | 4.60 (6.99) | 2.71 (3.48) | 5.22 (10.46) | 3.19 (6.68) |

| One user, per request | CPU, before | CPU, after | Allocations, before | Allocations, after | Bytes, before | Bytes, after |
|---|---:|---:|---:|---:|---:|---:|
| First GET | 5.14 ms | 3.42 ms | 80,230 | 52,083 | 4.7 MB | 4.2 MB |
| Ajax: one row | 0.24 ms | 0.26 ms | 2,471 | 2,471 | 103 KB | 103 KB |
| Ajax: whole list | 6.09 ms | 3.47 ms | 80,140 | 52,141 | 5.9 MB | 5.3 MB |
| GET after an action | 4.94 ms | 3.00 ms | 80,092 | 52,078 | 4.5 MB | 4.0 MB |

The first GET takes 39% less time and 33% less CPU, the Ajax update of the whole list 41% less time and 43% less CPU,
the `GET` after an action 41% less time and 39% less CPU, each with 35% fewer allocations: 14 fewer for each of the
page's 2,001 links. The click on a row renders one cell and no link: the same, within the noise. With the links' keys,
and the escaping of #141, the first GET now takes 2.92 ms, against the 4.26 ms of `7bbfc2f` before #131, which wrote no
keys. Other builds kept the machine busy during these runs (a 1-minute load of 4 to 19); before each run the
benchmark waited until fewer than 6 CPUs were busy elsewhere, and the runs kept a median of 1.2 to 5.3 of them busy.
One run of the whole list with one user, before, kept the one it had at its third try, 8.2: the highest of its three,
not their median.

In the flame graphs of the first GET, writing the links' URLs went from 44% of the samples to 23%: the HMACs from 25%
(the session's key alone 11%) to 11%, percent-encoding and building the URLs from 10% to 6%, and allocating them from
7% to under 1%. After #168: [first GET](benchmarks/flame/bails-new-168.svg),
[Ajax, whole list](benchmarks/flame/bails-list-168.svg). Every number is in the results,
[before](../bench/results/2026-12-05-168/before/summary.md) and
[after](../bench/results/2026-12-05-168/after/summary.md), taken with the same commands as #141's.

## Each render's events count once (#176)

Since [#176](https://github.com/reiern70/bails/issues/176), the state token a page's events bring carries the id of the
render, signed for the session, and the store spends it before the handler runs: a double submit runs no handler. Each
link's `s` is 33 bytes longer (`~` and the id), so the big page, with its 2,001 links, has 66 KB more HTML. Before
the render is spent, the event's target is found, to check that it is there, visible and enabled, and then found
again to run its handler.

Before is `main` at `3200dbb`, after is #176 on it (`cacec57`): Bails with the memory store, one after the other on the
same machine, with the settings above.

| Server time p50 (p99), ms | 1 user, before | 1 user, after | 4 users, before | 4 users, after |
|---|---:|---:|---:|---:|
| First GET | 2.86 (3.23) | 3.21 (7.24) | 3.24 (4.75) | 3.50 (7.41) |
| Ajax: one row | 0.19 (0.29) | 0.22 (0.42) | 0.20 (0.37) | 0.26 (0.56) |
| Ajax: whole list | 3.44 (3.76) | 3.50 (3.99) | 3.67 (5.84) | 4.00 (10.09) |
| GET after an action | 3.05 (6.04) | 3.22 (5.42) | 3.08 (5.26) | 3.43 (6.45) |

| One user, per request | CPU, before | CPU, after | Allocations, before | Allocations, after | Bytes, before | Bytes, after |
|---|---:|---:|---:|---:|---:|---:|
| First GET | 3.14 ms | 3.63 ms | 52,094 | 52,097 | 4.2 MB | 4.5 MB |
| Ajax: one row | 0.25 ms | 0.28 ms | 2,479 | 3,503 | 106 KB | 127 KB |
| Ajax: whole list | 3.73 ms | 3.78 ms | 52,150 | 52,165 | 5.3 MB | 5.5 MB |
| GET after an action | 3.48 ms | 3.59 ms | 52,090 | 52,093 | 4.0 MB | 4.3 MB |

The allocations are exact. The click on a row makes 1,024 more, and allocates 21 KB more: a `ListView` makes a string
for each row before the one it looks for, and the row is now looked for twice.
[#237](https://github.com/reiern70/bails/issues/237) takes those strings away, from both searches. The pages and the
whole list make 3 to 15 more allocations, and allocate 0.2 to 0.3 MB more, as their links are longer.

The times p50 moved by 2% (the whole list, one user) to 30% (the click on a row, four users), and the CPU by 1% to 16%.
But the rest of the machine was busier during the after runs: a median of 2.1 to 5.7 CPUs busy elsewhere, and a 1-minute
load of 5 to 18, against 1.5 to 5.2 CPUs and 3 to 10 before. So much of those differences is noise. A first after run,
under a load of 5 to 19, gave the same times within 0.15 ms. Every number is in the results,
[before](../bench/results/2026-12-05-176/before/summary.md) and
[after](../bench/results/2026-12-05-176/after/summary.md).

## A row found without a string per row (#237)

A list finds the row of an event's path by its key, and so does a table. Each made the text of every key before the one
it looked for, one `String` each, and compared it with the path's segment. Since
[#237](https://github.com/reiern70/bails/issues/237), the key's `Display` writes into a writer that compares each piece
with what is left of the segment, and stops at the first that differs. A click on a row searches three times: to check
its target before the render is spent (#176), to run its handler, and to find the cell its Ajax answer updates. So it
made about 3,000 strings.

Before is `main` at `4eae6f0`, after is #237 on it (`5508928`): Bails with the memory store, one after the other on the
same machine, with the settings above.

| One user, per request | CPU, before | CPU, after | Allocations, before | Allocations, after | Bytes, before | Bytes, after |
|---|---:|---:|---:|---:|---:|---:|
| First GET | 3.93 ms | 3.46 ms | 52,119 | 52,119 | 4.5 MB | 4.5 MB |
| Ajax: one row | 0.30 ms | 0.28 ms | 3,522 | 509 | 138 KB | 129 KB |
| Ajax: whole list | 4.13 ms | 3.96 ms | 52,186 | 52,186 | 5.5 MB | 5.5 MB |
| GET after an action | 3.46 ms | 3.44 ms | 52,115 | 52,115 | 4.3 MB | 4.3 MB |

The allocations are exact. A click on a row makes 3,013 fewer: 86% of them, and fewer than the 2,479 it made before #176
searched twice. The strings were small, so the bytes went down by only 9 KB. The pages render their rows without
searching, and allocate what they did.

The times are indicative: the benchmarks of other work ran on the machine at the same time, and the rest of it kept
1.9 to 8.7 CPUs busy during the runs, under a 1-minute load of 6 to 11. The server time p50 of a click on a row went
from 0.24 to 0.22 ms with one user, and stayed at 0.23 ms with four. Its CPU per request was lower after in each of the
six pairs of runs: 0.28 to 0.30 ms before, 0.27 to 0.29 ms after. In a profile of 30 seconds with four users, it took
0.277 ms of CPU a request before and 0.272 ms after.

A search still formats every key before the row. After #237, the three searches take 20.5% of a click's samples, about
7% each. Comparing integer and string keys without formatting would take them under 1%:
[#294](https://github.com/reiern70/bails/issues/294). Every number is in the results,
[before](../bench/results/2026-12-05-237/before/summary.md) and [after](../bench/results/2026-12-05-237/after/summary.md),
taken with `SERVERS=bails-memory WARMUP=8 SECS=15 bench/run.sh build latency alloc`; the profiles' runs are in their
`profile/`.

## Integer and string keys compared without formatting (#294)

After #237, a search formatted the key of every row before the one it looked for, through `core::fmt::write`, and the
three searches of a click took a fifth of its time. Since [#294](https://github.com/reiern70/bails/issues/294), a list
or a table that looks for a row reads the path's segment once: as a number, when its keys are integers and the segment
is written as an integer writes its numbers (no `+`, no leading zero, no `-0`, within the type's range), and then
compares each key with it as a number; as text, when its keys are `String` or `&str`. Other keys go through their
`Display` as before, and a row is found exactly when its key's text is the segment.

Before is `main` at `38d6343`, after is #294 on it (`e47d261`): Bails with the memory store, the click on a row of the
big page alone, three runs of 30 seconds with one user and three with four, one after the other on the same machine,
which the rest of it left idle during the runs (0.1 CPUs busy, a 1-minute load of 1.4 to 7.3).

| A click on a row | CPU, before | CPU, after | Server p50, before | Server p50, after | Server p99, before | Server p99, after | Req/s, before | Req/s, after |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| One user | 0.26 ms | 0.21 ms | 0.21 ms | 0.16 ms | 0.27 ms | 0.21 ms | 3,111 | 3,762 |
| Four users | 0.27 ms | 0.21 ms | 0.23 ms | 0.16 ms | 0.31 ms | 0.21 ms | 10,569 | 14,207 |

The CPU per request was 0.206 to 0.208 ms in each of the six runs after, against 0.261 to 0.272 ms before: a fifth
less. In a profile of 30 seconds with four users, `ListView::child` went from 19.8% of the click's samples to 1.8%:
7.6% to 0.8% under the check of the target before the render is spent, 6.3% to 0.5% under the handler's dispatch, and
5.9% to 0.5% in the Ajax update. `shows_as`, 18.4% before, is no longer called; what is left of the searches is
reading the keys from the model and comparing them, 0.9%. The allocations are those of #237, 514 a click: the keys'
text was no longer made since #237.

On the same machine, per key of 2,000: 15 to 20 ns formatting an integer key with `shows_as`, 0.3 to 0.5 ns comparing
it as a number; about 10 ns for a `String` key, 1.7 ns comparing it as text; a `char`, which goes through its
`Display`, as before.

Finding the target once, instead of three times, would now save at most 0.6% of a click, and would pull the spend of
#176 and its stale answers into the walk to the target: it is left out. Every number is in the results,
[before](../bench/results/2026-12-06-294/before/summary.md) and [after](../bench/results/2026-12-06-294/after/summary.md),
taken with `SERVERS=bails-memory SCENARIOS=row USERS="1 4" WARMUP=8 SECS=30 bench/run.sh build latency alloc profile`
with Wicket's steps left out; the profiles' runs are in their `profile/`.

## A link's URL once (#140)

Each link of the big page wrote its URL twice: its `href`, the link URL of
[#131](https://github.com/reiern70/bails/issues/131), with the page's state, its render and the event with its key, and
its `data-bails-on-click`, the event's URL, which the `href` holds. Since the first part of
[#140](https://github.com/reiern70/bails/issues/140), a link of a page writes `data-bails-on-click` without a value, and
the client takes the event's URL from the `href`: without its `s`, and with its `e` cut at the key.

```html
<!-- Before -->
<a href="/big?s=8883585373681630013.0~doS2xm2xjD-G_Y1wau-JOjltCUEjcCEo&amp;e=table:rows:0:click.click~hqFOsGVGN3L2a3_n3FLfag" data-bails-on-click="/big?e=table:rows:0:click.click" id="bails-table:rows:0:click">+1</a>
<!-- After -->
<a href="/big?s=8883585373681630013.0~doS2xm2xjD-G_Y1wau-JOjltCUEjcCEo&amp;e=table:rows:0:click.click~hqFOsGVGN3L2a3_n3FLfag" data-bails-on-click id="bails-table:rows:0:click">+1</a>
```

Before is `main` at `8785030`, after is the first part of #140 on it (`488d842`), each the page of the second `GET` of
a session (`bench/run.sh pages`).

| The big page's HTML | Before | After | Less |
|---|---:|---:|---:|
| Bytes | 826,761 | 753,848 | 72,913 (8.8%) |
| Gzipped (level 6) | 90,668 | 82,022 | 8,646 (9.5%) |
| `data-bails-on-click` | 112,933 | 40,020 | 72,913 |

Each of the page's 2,001 links is 36 bytes shorter. The page's state is a random number, written in decimal, so its
length changes by a byte from one page to the next, 2 KB over the page's links: both pages here have the same. The
gzipped bytes move by about 50 from one page to the next with the links' random keys, which are what most of them are:
without the keys the after page is 39,493 bytes gzipped, so they cost 42.5 KB of its 82 KB. Every number is in the
results, [before](../bench/results/2026-12-06-140-links/before/pages/pages.md) and
[after](../bench/results/2026-12-06-140-links/after/pages/pages.md).

## Ids only where needed (#140)

Every component's element carried an `id` with the component's full path, so that Ajax could update any of them:
10,002 ids, 41% of the big page. Since the second part of [#140](https://github.com/reiern70/bails/issues/140), an
element carries one only when something finds it by it: a component that says so (forms and their fields,
placeholders, the feedback panel, the data table, Antilia's widgets), a component given `with_markup_id()`, as
Wicket's `setOutputMarkupId`, or one whose render asks for its id. The big page gives one to the two it updates by
Ajax: the table, for the whole list, and each row's count of clicks. A link needs none: its click names its component
by its path, never by an id.

```html
<!-- Before -->
<tr id="bails-table:rows:0"><td id="bails-table:rows:0:name">Customer 00001</td><td id="bails-table:rows:0:city">Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?s=11111085097913671202.0~HVfoUWVUA1AlrVAxbQr6ryG8KnvTtUvO&amp;e=table:rows:0:click.click~gDWiNuNSi7mBDVGOeKtMRA" data-bails-on-click id="bails-table:rows:0:click">+1</a></td></tr>
<!-- After -->
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?s=17081747149524640630.0~FPQr37VVEc3cdLQfoNGtxIwID1C08N7e&amp;e=table:rows:0:click.click~x4yKcTZveQehDFzAb3eckw" data-bails-on-click>+1</a></td></tr>
```

Before is `main` at `67e1d6e`, after is the second part of #140 on it (`2a09fbc`), each the page of the second `GET`
of a session (`bench/run.sh pages`).

| The big page's HTML | Before | After | Less |
|---|---:|---:|---:|
| Bytes | 755,946 | 512,367 | 243,579 (32.2%) |
| Gzipped (level 6) | 82,079 | 57,916 | 24,163 (29.4%) |
| `id` attributes | 310,486 (10,002) | 66,907 (2,001) | 243,579 |

Both pages' states have 20 digits, so their links have the same length. Without the links' keys, the after page is
19,496 bytes gzipped, against 39,540 before: the keys are now 38.4 KB of its 57.9 KB. The ids that remain hold the
component's path, so an element has the same id in every render without the page keeping a counter; Wicket's are
short counters (`id1776`). Every number is in the results,
[before](../bench/results/2026-12-06-140-ids/before/pages/pages.md) and
[after](../bench/results/2026-12-06-140-ids/after/pages/pages.md).

## Keys and tokens drawn for each answer (#210)

So that a compressed page gives away none of its secrets (BREACH), each answer since
[#210](https://github.com/reiern70/bails/issues/210) masks the session's request token with a random pad of its own,
at the same length, and keys its links with a random nonce of its own, which each key carries: 8 characters more per
link. Masking each key with a pad as long as itself, as the request token is, would have doubled what does not
compress: simulated on this page, 91.5 KB gzipped instead of 57.9 KB. The nonce, the same in all the links of one
answer, compresses to almost nothing.

```html
<!-- Before -->
<a href="/big?s=7605207257083581304.0~Y335bJNe8wikDb6QBR35KchzYu8w6bXB&amp;e=table:rows:0:click.click~gxhPsp6KF0UJkjMKNUP4YQ" data-bails-on-click>+1</a>
<!-- After: the answer's nonce, then the key -->
<a href="/big?s=5714730874405333356.0~zH-BK9K64wqa12072JbzWfkqaspmfUh0&amp;e=table:rows:0:click.click~586WpQM5lX3YJzc0jMcDJhv-RXMIRQ" data-bails-on-click>+1</a>
```

Before is `main` at `ca3f9c4`, after is #210 on it (`59bed29`), each the page of the second `GET` of a session
(`bench/run.sh pages`); both pages' states have 19 digits.

| The big page's HTML | Before | After | More |
|---|---:|---:|---:|
| Bytes | 510,365 | 526,373 | 16,008 (3.1%) |
| Gzipped (level 6) | 57,901 | 58,157 | 256 (0.4%) |
| The links' keys, gzipped | 38,410 | 38,658 | 248 |

Each of the 2,001 links is 8 bytes longer, and about one eighth of a byte longer gzipped; the gzipped bytes move by
about 50 from one page to the next with the keys, which are random. The links' keys are what a page's gzipped bytes
lose without them: the page without its keys is 19,491 bytes gzipped before and 19,499 after. Every number is in the
results, [before](../bench/results/2026-12-06-210-keys/before/pages/pages.md) and
[after](../bench/results/2026-12-06-210-keys/after/pages/pages.md).

## The page's HTML

The page of the first GET, after the session's cookie was set, so without the session id in Wicket's URLs: Bails
after [Keys and tokens drawn for each answer](#keys-and-tokens-drawn-for-each-answer-210), Wicket as in the rest of
this page.

| | Bails | Wicket |
|---|---:|---:|
| Bytes | 526,373 | 411,698 |
| Gzipped (level 6) | 58,157 | 31,031 |
| `id` attributes | 66,907 | 47,958 |
| `data-bails-on-click` attributes | 40,020 | – |
| `href` attributes | 267,010 | 18,009 |
| Inline `<script>` | – | 193,079 |
| The rest: tags and texts | 152,079 | 152,078 |

```html
<!-- A row in Bails -->
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?s=5714730874405333356.0~zH-BK9K64wqa12072JbzWfkqaspmfUh0&amp;e=table:rows:0:click.click~586WpQM5lX3YJzc0jMcDJhv-RXMIRQ" data-bails-on-click>+1</a></td></tr>
<!-- The same row in Wicket -->
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="id1776">0</td><td><a href="#" id="idfa4">+1</a></td></tr>
```

```js
// And, in Wicket's page head, for each row's link:
Wicket.Ajax.ajax({"u":"./big?1-1.0-table-rows-0-click","c":"idfa4","e":"click","pd":true});;
```

Bails, as Wicket, writes an `id` only on the elements that need one, since
[Ids only where needed](#ids-only-where-needed-140); before, it wrote one on every component's element, 41% of the
page. Its links carry the page's state and their key in `href`, so they work without the client
([#131](https://github.com/reiern70/bails/issues/131)), and write their event's URL once
([A link's URL once](#a-links-url-once-140)): the keys, random, are most of what does not compress, 39 KB of the 58 KB
gzipped, each with its answer's nonce ([#210](#keys-and-tokens-drawn-for-each-answer-210)). Wicket instead writes a script per link, 47% of its page, which a strict Content Security Policy allows only
with its nonce.

## The lock behind the ceiling (#821)

[#767](https://github.com/reiern70/bails/issues/767) saw a benchmark stop near 1,220 requests a second with 5 of the
8 cores busy, and guessed a lock the requests wait for. There is one, but not at that rate: the memory store's.
[`MemoryStore`](../crates/bails/src/state/memory.rs) keeps every page of every session behind one `Mutex`, and each
Ajax event takes it three times: to load the version, to spend its render (#176) and to save the next. At a few
thousand requests a second nobody waits for it; at 30,000 a second on 8 cores, half the times a thread wants it another
holds it, and the server loses a tenth of its threads' time waiting, more when the machine is busy with other work. No
other lock of Bails comes near: at 1,220 requests a second none of them can keep 3 cores idle, and the big page keeps
the server busy on all 8.

**How.** The server on one thread of each of the 8 cores, the driver on their siblings, Bails at `f213b36`. To make the
requests cheap and many, the big page with 25 rows (`ROWS=25`), whose Ajax click on a row takes 0.22 ms of CPU, beside
the page with 2,000. A patch kept out of the code, [`locks.patch`](../bench/results/2026-12-15-821/locks.patch),
counts, for each lock a request can take, how often it was taken, how often it was already held, and how long the
thread waited for it: the state store's, the session store's (`MemorySessions`), the spent renders the server keeps
when its store does not (`SpentKept`, `PageNumbers`), the push hub's and the mailboxes', the statistics', the kept
pages' shards (#767) and the benchmark's own timing. Each is tried first, and only a lock found held has its wait
timed. One run of 8 seconds each, the rest of the machine idle; "waiting" below is the time waited for the lock in all,
divided by the run's: how many of the server's threads waited for it, on average.

| Ajax on a row, 25 rows | Users | Req/s | Server CPUs | The lock waited for most | Taken / click | Found held | Waiting |
|---|---:|---:|---:|---|---:|---:|---:|
| Memory store | 16 | 31,064 | 7.45 | `MemoryStore` | 3 | 48.6% | 0.81 |
| | 64 | 32,193 | 7.37 | `MemoryStore` | 3 | 50.6% | 0.92 |
| 64 memory stores, by session | 16 | 34,293 | 7.94 | `MemoryStore`, each | 3 | 0.4% | 0.003 |
| | 64 | 36,614 | 7.97 | `MemoryStore`, each | 3 | 0.9% | 0.006 |
| Sealed store | 16 | 34,232 | 7.82 | `SpentKept` | 2 | 15.1% | 0.08 |
| | 64 | 37,124 | 7.94 | `SpentKept` | 2 | 15.8% | 0.08 |
| Memory store, 4 busy loops on the server's CPUs | 16 | 18,349 | 4.14 | `MemoryStore` | 3 | 23.6% | 2.51 |
| 64 memory stores, the same busy loops | 16 | 21,096 | 4.64 | `MemoryStore`, each | 3 | 0.2% | 0.10 |
| **The big page, 2,000 rows**, memory store | 16 | 2,022 | 7.99 | `MemoryStore` | 3 | 3.8% | 0.002 |

**The memory store's lock.** Each hold is short, 3.9 µs on average, but it is taken 93,000 times a second at 31,000
clicks, so it is held 36% of the time, and with 8 threads half of them find it held. What it does under the lock is
more than looking up a map: the session id, a `String`, is cloned into the page's key and into the order of use on each
spend and save, the page's entry in that order is moved, the versions past the page's ten or out of time are dropped,
and its spent renders, up to 64, are scanned, so it allocates and frees while it holds the lock. When its holder is
preempted, the others wait out the holder's time slice: with 4 busy loops on the server's 8 CPUs, the lock found held
was waited for 0.19 ms on average, 2.5 threads waited for it at any time, and the server used 4.14 CPUs where the same
load with 64 stores used 4.64. This is how a busy machine can show a server short of its cores.

**Split by session, it goes.** With 64 memory stores side by side, a session's pages all in the one its id picks
(`BENCH_STORE=memory-sharded`, for measuring only, as each keeps the default limits), the same clicks find their store's
lock held 0.4% of the time, the server keeps all 8 cores busy, and it answers 10% more clicks with 16 users and 14%
more with 64, its p99 down from 0.32 to 0.25 ms. The sealed store, which keeps no state on the server, does as well:
the spent renders the server keeps for it (`SpentKept`, two takes a click) are the next lock in line, waited for by
0.08 threads on average. Splitting `MemoryStore` by session keeps the limits of a session and of a tab exact, but the
limit of all pages, and which page goes first when it is reached, then holds per part instead of over all: that is
[#843](https://github.com/reiern70/bails/issues/843), below.

**The others are idle.** The session store's lock is found held 0.2% to 0.4% of the times, and waited for 1 to 2 ms in
8 seconds; the push hub's under 0.1%; the benchmark's own timing about 1%; the statistics and the kept pages' shards
are not taken on these pages. The application's mode changes nothing here: in development, 31,371 clicks a second on
25 rows and 2,042 on 2,000, as in production.

**The big page is short of CPU, not of a lock.** On the 2,000-row page a click now takes 3.95 ms of CPU, not the
0.21 ms of [#294](#integer-and-string-keys-compared-without-formatting-294): since the presence hooks of
[#766](https://github.com/reiern70/bails/issues/766) and [#782](https://github.com/reiern70/bails/issues/782), each
event builds the tree again and walks all of its 10,000 components to find those that hear their presence and their
rows, before the event and after it, on a page none of whose components hear either. These walks are 80% of the
samples of a click ([the profile](../bench/results/2026-12-15-821/profile/bails-row-rows2000-u1.txt)), and the
server answers 2,022 clicks a second on all 8 cores, with the memory store's lock waited for by 0.002 threads. Half of
these walks are gone since [#842](#fewer-walks-for-the-presence-hooks-842).

Every number, with each lock each run took, is in the
[results](../bench/results/2026-12-15-821/summary.md); the driver now writes the CPUs the server and the driver kept
busy (`server_cpus`, `driver_cpus`), so a server short of its cores while the driver is not shows in each run. They were
taken with the patch applied and, for each run, `ROWS=25 BENCH_STORE=<store> bench-bails` on the server's CPUs and
`bench-driver run bails row --users <n> --warmup 3 --secs 8 --pid <server>` on the driver's.

## The memory store in parts (#843)

Since [#843](https://github.com/reiern70/bails/issues/843), a `MemoryStore` of at least 512 pages, as the default's
10,000, splits its sessions into parts by a hash of their ids, up to 4 for each CPU and of at least 256 pages each,
each with a lock of its own and its share of the pages: 39 parts of 257 pages on this machine. A session's pages are
all in one part, so its limits and its tab's hold exactly; the least recently used pages of a full part go first.

The same runs as [The lock behind the ceiling](#the-lock-behind-the-ceiling-821), the Ajax click on a row of the
25-row page on 8 cores, with the default memory store: before, #821's runs of one lock, which its patch timed; after,
the store in parts, without the patch:

| Ajax on a row, 25 rows | Users | Req/s, before | Req/s, after | Server CPUs, before | Server CPUs, after | Server p99, before | Server p99, after |
|---|---:|---:|---:|---:|---:|---:|---:|
| Memory store | 16 | 31,064 | 32,633 | 7.45 | 7.82 | 0.32 ms | 0.25 ms |
| | 64 | 32,193 | 36,461 | 7.37 | 7.96 | 0.33 ms | 0.24 ms |

As the 64 stores side by side of #821 did: the server keeps its 8 cores busy, answers 13% more clicks with 64 users
(5% with 16, during which the rest of the machine kept a CPU busy), and its p99 is a quarter lower. The runs are in
the [results](../bench/results/2026-12-15-843/).

## Fewer walks for the presence hooks (#842)

Since #766 and #782, an event walked the page's tree four times for the presence hooks: once before it, for the paths
of the components that hear their presence, and three times after it, for whether a widget hears its rows, for the
paths and for the rows; a page made walked it three times, for the rows, the paths and the hooks. Each walk builds every
row of a list again, and made a path for every component it went through. Since
[#842](https://github.com/reiern70/bails/issues/842), an event walks the tree once before it and once after it, for
the paths and whether a widget hears its rows, and once more only when one does, after its data is loaded again; a page
made walks it once, running the hooks and finding the paths and the rows as it goes. A walk goes down and up one path,
which it makes once.

`tests/hook_walks.rs` counts the rows a list of 50 builds: made, 150, once to load what its components load (#769), once
for the hooks and once for the render, against 250 before; a click that updates no row, 100, against 200. A walk more
fails it, in CI, before a release would show it here.

| One user, memory store | CPU / req, before | CPU / req, after | Server p50, before | Server p50, after | Req/s, before | Req/s, after |
|---|---:|---:|---:|---:|---:|---:|
| A click on a row, 2,000 rows | 3.20 ms | 1.18 ms | 3.14 ms | 1.11 ms | 302 | 795 |
| The page made, 2,000 rows | 12.34 ms | 9.29 ms | 11.39 ms | 8.88 ms | 75 | 99 |
| A click on a row, 25 rows | 0.173 ms | 0.144 ms | 0.124 ms | 0.094 ms | 4,280 | 4,813 |

A click on the big page still takes more than the 0.21 ms of #294: the walks before and after the event go through all
of its 10,000 components, on a page none of which hear their presence. Skipping a part of the tree no component of which
hears needs each component to tell so, which changes `Component`, for a change of its own; the walk before the event
could go too, should each version keep the paths it holds, which changes what a version keeps (#233).

Before is `9384ae6` (#843, whose hooks are those of `main` at `b782491`), after is #842 on `main`; two runs of 8
seconds each, the averages above, each run in the [results](../bench/results/2026-12-15-842/summary.md).

## Lists of rows that hear nothing are not walked (#842)

After [Fewer walks for the presence hooks](#fewer-walks-for-the-presence-hooks-842), an event still walked the big
page's tree twice, before it and after it, building each of its 2,000 rows and going through its 10,000 components,
none of which hears its presence. Now a component tells whether neither it nor one below it hears
(`Component::is_deaf`), and its type whether none of its values ever does (`Component::deaf`): the walks skip such a
component and build nothing below it. A list asks the type of its rows, which it need not build to ask. Bails' labels,
links and fields say they are deaf; the structs of `#[template]`, and the containers, lists, forms and data views, say
so when all they hold do; so does a `Decorated` without presence hooks, whose type tells (one with them is a
`Decorated<S, C, true>`). The big page's rows, three labels, one of them with `.with_markup_id()`, and a link, are
deaf: an event walks none of them, and a page made builds them twice, to load and to render, not three times.

`tests/hook_walks.rs` counts it: a list of 50 deaf rows builds them 100 times when made, and not once for a click that
updates no row; rows in a box, whose type does not say, and rows that hear, 150 and 100, as before.

| One user, memory store | CPU / req, before | CPU / req, after | Server p50, before | Server p50, after | Req/s, before | Req/s, after |
|---|---:|---:|---:|---:|---:|---:|
| A click on a row, 2,000 rows | 1.16 ms | 0.57 ms | 1.10 ms | 0.52 ms | 813 | 1,565 |
| The page made, 2,000 rows | 8.68 ms | 8.36 ms | 8.41 ms | 8.06 ms | 105 | 109 |
| A click on a row, 25 rows | 0.135 ms | 0.127 ms | 0.090 ms | 0.082 ms | 5,200 | 5,455 |

A click on the big page still takes more than the 0.21 ms of #294: to run the loaders of the components it reaches
(#769), the event goes down to its target through the list, which builds its 2,000 rows to find the one on the way.

Before is `dc878aa` (#846, the first part of #842, on `main`), after is this part on it; two runs of 8 seconds each, the
averages above, each run in the [results](../bench/results/2026-12-15-842-deaf/summary.md).

## Several servers

The Ajax clicks with two servers, one after the other taking each request, as a load balancer without sticky sessions
gives them: what a click costs when any server must find what the other left. Wicket's best case, sticky sessions with
replication, is beside it. The driver checks that each answer to a click on a row shows every click made on it before,
so a server that read an old state would count as an error; there was none.

- **Bails, Redis**: the states and the sessions in one Redis (`RedisStore`).
- **Bails, sealed**: the state signed in the page, the session signed in its cookie, and the spent renders in Redis
  (`RedisStore::spent_set`).
- **Wicket, in turns**: two Tomcats 11.0.30 that replicate their HTTP sessions with Tomcat's own cluster
  (`SimpleTcpCluster`, `DeltaManager`), the answer ending once the other server applied the session
  (`channelSendOptions` 6), as the next click goes there. Jetty, which the rest of this page uses, shares sessions
  through a store but does not replicate them between its servers.
- **Wicket, sticky**: every click on the same server, the session replicated after the answer (`channelSendOptions` 8,
  Tomcat's default).

Wicket's default page manager leaves the page out of the replicated session: it keeps it in files on the server that
made it. The other server then has the user's session but not the page, and answers with a new one, without its state.
"Page in session" keeps the last page in the session instead (`InSessionPageStore` with a serializer), so the other
server can go on with it; taking turns needs it. One page is the least it can keep: more pages would move more bytes.

Everything is on one machine, so neither side pays for a network. Both servers and Redis share the 4 CPUs, each JVM has
a heap of 2 GB, and Redis keeps nothing on disk. Three runs of 15 seconds after a warm-up of 12; times at the median,
as the driver saw them; between servers, the bytes TCP carried per click, both ways, between the two, or between them
and Redis (`ss -i`).

| Ajax: one row | p50, 1 user | p99, 1 user | p50, 4 users | CPU / click, 1 user | Between servers, per click |
|---|---:|---:|---:|---:|---:|
| Bails, one server, memory store | 0.30 ms | 0.41 ms | 0.33 ms | 0.25 ms | – |
| Bails, two in turns, Redis | 0.85 ms | 1.12 ms | 1.32 ms | 0.87 ms | 12.9 KB |
| Bails, two in turns, sealed | 0.49 ms | 0.79 ms | 0.64 ms | 0.48 ms | 104 B |
| Wicket, one server | 10.42 ms | 19.22 ms | 14.28 ms | 12.19 ms | – |
| Wicket, sticky, default page manager | 26.42 ms | 40.34 ms | 37.80 ms | 28.99 ms | 2.7 KB |
| Wicket, sticky, page in session | 24.70 ms | 34.04 ms | 37.27 ms | 28.82 ms | 653 KB |
| Wicket, two in turns, page in session | 26.31 ms | 38.98 ms | 37.13 ms | 28.26 ms | 653 KB |

| Ajax: whole list, 1 user | p50 | p99 | CPU / click | Between servers, per click |
|---|---:|---:|---:|---:|
| Bails, one server, memory store | 14.32 ms | 20.99 ms | 12.45 ms | – |
| Bails, two in turns, Redis | 15.20 ms | 24.85 ms | 13.69 ms | 1.1 KB |
| Bails, two in turns, sealed | 18.23 ms | 29.76 ms | 16.10 ms | 372 B |
| Wicket, one server | 38.53 ms | 61.14 ms | 41.39 ms | – |
| Wicket, sticky, default page manager | 53.89 ms | 96.47 ms | 59.96 ms | 2.7 KB |
| Wicket, sticky, page in session | 48.81 ms | 66.29 ms | 52.63 ms | 624 KB |
| Wicket, two in turns, page in session | 50.62 ms | 85.67 ms | 54.79 ms | 624 KB |

- **Sharing costs Bails more in proportion, and little in all.** With Redis a click on a row takes 2.8 times as long
  as on one server with the memory store, 0.55 ms more; sealed, 0.19 ms more. Without sticky sessions Wicket's click
  takes 31 times as long as Bails' with Redis, and moves 51 times the bytes. On the whole list, where rendering is most
  of the work, it is 3.3 times.
- **Sticky sessions save Wicket little here.** To replicate the session Wicket serializes it, and drops the live page it
  kept for the next request, so each click reads the page back, 8 to 9 ms, from the session or from the disk, wherever
  it goes. That is why the default page manager, which sends 2.7 KB, is as slow. On a network, the turns would also wait
  for 653 KB per click, about 5 ms at 1 Gbit/s by arithmetic; sticky sessions send them after the answer.
- **What moves** is the state for Bails, 5.9 KB once every row was clicked, read and written at each click, and the
  page for Wicket. On the whole list Bails' state is 12 bytes.

The sealed whole list had one run while the rest of the machine kept 8.2 CPUs busy, over the 6 the others were held to
(its third try); it is the least certain row. The whole list on one server takes Bails longer than the 3.20 ms of
[#168](#the-links-keys-168), measured before pages had loaders and presence hooks: 11.65 ms of the server's time now.

### What the sealed state costs the browser

The sealed store moves the state between the browser and the server instead. The big page, signed:

| | Fresh page | Every row clicked, 5.9 KB of state |
|---|---:|---:|
| The state's token | 165 B | 7,993 B |
| A click's request body | 233 B | 8,057 B |
| A click's answer | 300 B | 8,135 B |
| The whole page's HTML | 458 KB | 473 KB |
| The whole page's HTML, gzipped | 65 KB | 68 KB |

A click sends the token once, and its answer brings the new one once. A full render writes it twice, however many links
the page has: for the client, and for a browser without JavaScript, which goes from there to the same page with the
token in every link. Before [#999](https://github.com/reiern70/bails/issues/999), when each of the page's 2,001 links
held it and an answer brought it twice, the answers were of 437 B and 16,101 B, and the pages of 802 KB and 16.5 MB,
64 KB and 204 KB gzipped.

On a real network: from one mobile connection to the live demo, 20 requests with 8 KB more of random text in the URL
took 183 ms to the first byte at the median (p90 192), against 178 ms (181) for 20 without, over HTTP/2. So 8 KB more
to send cost about 5 ms, under 3% of the round trip. It is one connection and few samples, the demo does not run the
sealed store, and what the larger answer costs to download was not measured.

Every number is in the [results](../bench/results/2026-12-18-cluster/summary.md), with Bails as of `fa5556fa`, taken with
`WARMUP=12 SECS=15 RUNS=3 bench/run.sh cluster`, for the clicks on a row with `USERS="1 4"` and for the whole list with
`USERS=1` (`CLUSTER_SCENARIOS`).

## An ordinary application, with PostgreSQL

The big page measures the frameworks. Most pages are small and wait for a database, so here are four of them, the same
in [Bails](../bench/bails/src/showcase/mod.rs) and in
[Wicket](../bench/wicket/src/main/java/bench/showcase/CustomersPage.java), over 10,000 customers:

- `/customers`: a data table, 20 customers a page, with paging, sorting by name or city and a search by name, all by
  Ajax: Bails' `DataTable`, Wicket's `DataTable` with its Ajax toolbars.
- `/customer/{id}`: a form with four fields, a required name, an email, a city and a number in a range, with a feedback
  panel. It is sent without Ajax, and the browser then loads the page again (post/redirect/get).
- `/button`: a link that updates one label by Ajax.
- `/fifty`: a list of 50 customers in a `ListView`, without events, so neither side keeps anything of it.

Three servers run them: Bails on Axum; Wicket on Jetty, as above, with plain JDBC; and the same Wicket pages on
[Spring Boot](../bench/wicket-spring/) 4.1.0, with its Tomcat, `JdbcClient` and a transaction around the write.

### How it was measured

- **The database** is PostgreSQL 17 in Docker, on the host's network, with its default settings, so a write waits for the
  disk. Both sides send the same `SELECT`s and `UPDATE`, have indexes for the sorts and the search
  ([`schema.sql`](../bench/schema.sql)), and a pool of 10 connections. Bails' pool does not ping a connection before
  each use, as HikariCP does not when it was used just before; `sqlx` pings by default.
- **The CPUs**: the server has 4 cores, one thread of each, the database 2 cores and the driver 2 cores, both threads.
  Nothing else ran on the machine.
- **The load of fixed rates** is an open model: the requests come at the times of a Poisson process, the same for every
  server, whether it keeps up or not, and each latency counts from when its request was due. 256 sessions take them.
  A closed loop of 16 users gives the CPU time per request.
- **The journey** is a mix, each step a request: the table, a search, two pages, a sort, a customer's form, a refused
  save, a save, the button's page, a click on it, and the 50 rows.
- **The warm-up**: 30 seconds of the journey for each server and 5 seconds more for each flow, not counted. Three runs of
  each; the tables give the median, and the lowest and the highest in brackets where they matter. Wicket's heap is
  4 GB unless said.
- **Two runs**: the first, of `d0a774d2`, found Bails behind Wicket in four places, and
  [#1655](https://github.com/reiern70/bails/issues/1655) looked for the causes. The second, of `faa5437e`, measured
  Bails and Wicket again after it, with 3 seconds of warm-up for each flow in the closed loop. What it did not measure
  again is of the first and marked †: Wicket on Spring Boot, the sealed store and some rows.
- **Bails, files too** is Bails with a `BackedStore`: the last 10,000 pages in memory and all of them in files, written
  by a thread of their own behind a queue of 1,024, as Wicket keeps its pages. The other Bails keeps them in memory alone.
  Its CPU time, its memory and its disk are of a third run, after
  [#1679](https://github.com/reiern70/bails/issues/1679) made its files cheaper; its latencies and its highest rates are
  of the second, before that.

What a flow costs the database is part of the answer. The statements each sends, from PostgreSQL's log:

| | Table | Page | Sort | Search | Form | Save | Refused | Button | Fifty |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Bails, before #1655 † | 2 | **4** | **4** | **4** | 1 | 1 | 0 | 0 | 1 |
| Bails | 2 | 3 | 2 | 2 | 1 | 1 | 0 | 0 | 1 |
| Wicket | 2 | 3 | 2 | 2 | 1 | 2 | 0 | 0 | 1 |
| Wicket on Spring Boot | 2 | 3 | 2 | 2 | 1 | 4 | 0 | 0 | 1 |

On an Ajax event Bails loaded the page's rows twice, before the handler, to find the event's component, and after it, to
render. Now a page can say what an event needs before its handler, with `DataPage::load_for_event`, and
`TableRows::load_for_event` answers it for a data table: nothing for a sort, the count alone for the paging, and all the
rows for an event of a row. This page uses it. A page that does not say loads everything twice, as before, and so does
an event whose handler announces something, as the listeners may need the data. On a save Wicket reads the customer
again, to show it, where Bails has it in the page's state; Spring's transaction adds its `BEGIN` and `COMMIT`.

### At 200 requests a second

A load that every server takes with ease. Milliseconds, as the driver saw them, both requests where there is a redirect:

| p50 / p99 | Bails | Bails, files too | Wicket | Wicket on Spring Boot † |
|---|---:|---:|---:|---:|
| First GET: the table | 2.52 / 4.38 | 2.48 / 4.26 | 3.71 / 5.73 | 4.15 / 6.69 |
| First GET: the form † | 1.30 / 2.50 | – | 1.35 / 2.82 | 1.74 / 3.09 |
| First GET: 50 rows † | 1.57 / 2.70 | – | 1.74 / 3.13 | 1.81 / 3.10 |
| Ajax: the next page | 3.35 / 5.31 | 3.29 / 4.92 | 4.20 / 6.51 | 4.31 / 6.85 |
| Ajax: a sort | 2.65 / 4.46 | 2.58 / 4.13 | 3.70 / 5.64 | 3.91 / 5.88 |
| Ajax: a search | 3.77 / 6.26 | 3.75 / 5.93 | 4.21 / 7.35 | 4.30 / 7.26 |
| Ajax: the button | 1.36 / 2.10 | 0.97 / 1.95 | 0.93 / 2.21 | 0.99 / 2.23 |
| *The cores kept awake:* the button | 0.49 / 0.61 | 0.50 / 0.62 | 0.54 / 0.64 | – |
| The form, saved | 2.45 / 4.39 | 2.46 / 5.42 | 2.55 / 105.53 (5.0–146.9) | 2.98 / 6.63 |
| The form, refused † | 1.71 / 2.80 | – | 1.40 / 2.83 | 1.62 / 3.02 |

**A user would not notice the difference.** At the median it is 1.2 ms at most, 1.6 ms on Spring Boot. Before #1655 the
search took Bails 5.06 / 9.85 ms and the sort 3.67 / 5.64. The `GET` after the redirect takes the server 0.17 ms in
Bails, which renders the page then, and 0.07 ms in Wicket, which rendered it within the `POST` and answers from a buffer.
The p99 of Wicket's save, over 100 ms in two of its three runs, was as high in the first run; what stalls there was not
found.

**The button's 0.4 ms are the machine's, not Bails'.** At 200 requests a second the server mostly sleeps, and a request
first wakes a core. With a loop of the idle scheduling class on each of the server's cores, which gives way to the server
but keeps them from sleeping (`bench/run.sh awake`), Bails answers in 0.49 ms and Wicket in 0.54. Wicket gains less from
it probably because the JVM's own threads already keep the cores awake, as the thread that writes the files seems to in
Bails. The refused form, the other row where Wicket is ahead, may have the same cause; it was not measured so.

In the first run the sealed store was within 0.1 ms of the memory store at p50 in every row.

### CPU time per request

The server's own, with 16 users in a closed loop, in ms:

| | Bails | Bails, files too | Wicket | Wicket on Spring Boot † | Wicket ÷ Bails |
|---|---:|---:|---:|---:|---:|
| First GET: the table | 0.58 | 0.66 | 1.80 | 1.93 | 3.1× |
| First GET: the form | 0.22 | 0.28 | 0.51 | 0.52 | 2.4× |
| First GET: 50 rows | 0.37 | 0.37 | 0.55 | 0.55 | 1.5× |
| Ajax: the next page | 0.76 | 0.84 | 1.90 | 2.11 | 2.5× |
| Ajax: a sort | 0.65 | 0.74 | 1.75 | 1.92 | 2.7× |
| Ajax: a search | 0.63 | 0.69 | 1.56 | 1.69 | 2.5× |
| Ajax: the button | 0.15 | 0.17 | 0.22 | 0.22 | 1.5× |
| The form, saved | 0.40 | 0.44 | 0.61 | 0.72 | 1.5× |
| The form, refused | 0.31 | 0.35 | 0.46 | 0.47 | 1.5× |
| *In memory:* the table | 0.36 | – | 1.64 | – | 4.5× |
| *In memory:* the next page | 0.41 | – | 1.66 | – | 4.0× |
| *In memory:* a search | 1.07 | – | 1.46 | – | 1.4× |

So with its pages in memory Bails uses less CPU on every page, 1.5 to 3.1 times less with the database, not the 7 to 8
times of the big page: Wicket's page is small here too. The search in memory goes through the 10,000 names; Bails did it
twice before #1655, took 1.93 ms and answered 2,074 a second against Wicket's 2,691. Now it answers 3,726, and Wicket 2,687.

**With its pages in files too, Bails still uses less CPU than Wicket on every page**, at most 0.09 ms more than
with them in memory alone. Before #1679 it used more than Wicket on the form, saved or refused, and on the button (0.76, 0.70
and 0.38 ms): `FileBacking` created two files for each version of a page, renamed them into place and listed the page's
folder, about 45 system calls. Now a page has one file, and a version is a record written at its end. The queue also
leaves out the versions an Ajax event replaced before they were written, so in this closed loop it no longer fills: the
button is answered 19,203 times a second, against 5,781 before, 19,611 from memory and 11,614 in Wicket. Wicket and
Bails' memory store, measured again on the button and the forms in that run, were within 0.01 ms of the table.

The writes alone, with `bench/backings`, 100 bytes of state, in the request: 15 µs of CPU for a version, against 212 to
271 before; with 8 KB of state, 40 to 54 µs against 214 to 393.

The requests a second of that closed loop are in the results, but on the button, the forms and Bails' tables in memory
the driver used all its 4 CPUs, so there they say how fast the driver is, for both frameworks.

### The highest rate with p99 under 50 ms

Requests a second, each rate tried under the open load:

| | Bails | Bails, files too | Bails, sealed † | Wicket | Wicket on Spring Boot † |
|---|---:|---:|---:|---:|---:|
| First GET: the table † | 3,823 (3,767–4,269) | – | 4,356 (3,780–4,366) | 1,932 (1,924–1,958) | 1,835 (1,737–1,846) |
| Ajax: the next page | 2,708 (2,275–2,711) | 2,188 (2,181–2,595) | 2,327 (2,001–2,333) | 1,809 (1,808–1,818) | 1,725 (1,699–1,733) |
| The form, saved † | 5,310 (5,290–5,361) | – | 5,317 (4,791–5,363) | 3,948 (2,776–4,224) | 3,567 (3,408–3,769) |
| The journey | 2,094 (2,043–2,152) | 2,188 (2,054–2,231) | 1,636 (1,591–1,696) | 2,081 (1,940–2,081) | 2,150 (2,058–2,346) |

For the button the driver was the limit, at about 19,000 for Bails and 12,000 for Wicket. The sealed store's page and
journey are of before #1655, when the memory store's were 2,021 and 1,631.

**On the journey they are level**, as the database is what is full, and both now ask the same of it. The same at fixed
rates, p50 / p99 in ms:

| The journey, requests a second | Bails, before #1655 † | Bails | Bails, files too | Wicket | Wicket on Spring Boot † |
|---:|---:|---:|---:|---:|---:|
| 100 † | 5.77 / 11.48 | – | – | 5.66 / 11.35 | 5.56 / 9.87 |
| 250 † | 2.44 / 10.12 | – | – | 2.81 / 9.02 | 3.31 / 8.45 |
| 500 | 1.81 / 9.07 | 1.78 / 6.96 | 1.82 / 7.06 | 2.03 / 7.67 | 2.33 / 7.10 |
| 1,000 | 1.86 / 12.01 | 1.76 / 6.63 | 1.81 / 6.71 | 2.08 / 8.30 | 2.48 / 7.50 |
| 2,000 | 793 / 1,651 | 2.31 / 16.52 | 2.58 / 18.66 | 3.81 / 29.29 | 3.96 / 17.20 |

Before #1655 Bails fell behind the load at 2,000 requests a second and answered 1,825 of them: its server used 1.2 of its
4 CPUs, while the database used 3.7 of its 4, for twice the statements of each sort and search. The search's are the
dearest, and with 16 users Bails answered 932 a second against Wicket's 1,648; now it is 1,653 against 1,659, the
database full in both. On a larger database the same load would show Bails' lower CPU instead. At 4,000 a second none
kept up in the first run.

### The collector's pauses

Wicket's JVM recorded its collector's pauses (JFR) for 45 seconds of a fixed rate, and each request was set beside them:
one met a pause when it overlaps the time from when it was due to its answer. Medians of 3 runs, ms, all of the first run:

| | Pauses a minute | Pause, p50 / longest | Requests that met one | p99 | p99 of the others |
|---|---:|---:|---:|---:|---:|
| The journey, 1,000 a second: | | | | | |
| Wicket, G1, 4 GB | 19 | 11.2 / 11.9 | 0.4% | 11.6 (8.3–18.2) | 9.1 |
| Wicket, G1, 512 MB | 145 | 4.8 / 8.0 | 2.2% | 13.6 (11.9–14.9) | 9.4 |
| Wicket, ZGC, 4 GB | 65 | 0.03 / 0.04 | 0.3% | 8.5 (7.9–8.5) | 8.4 |
| Wicket on Spring Boot, G1, 4 GB | 17 | 9.1 / 10.2 | 0.4% | 10.0 (9.0–25.7) | 8.9 |
| Bails, before #1655 | – | – | – | 11.3 (10.7–11.7) | – |
| The big page's first GET, 50 a second: | | | | | |
| Wicket, G1, 4 GB | 59 | 51.7 / 63.5 | 10.5% | 126.5 (113.7–142.8) | 80.5 |
| Wicket, ZGC, 4 GB | 559 | 0.03 / 0.05 | 31.9% | 101.1 (87.0–105.5) | 93.3 |
| Bails | – | – | – | 25.2 (25.1–25.5) | – |

- **On ordinary pages the pauses hardly move p99**: G1 stops the JVM for 0.3% of the time, 1.2% with 512 MB of heap.
  Bails' p99 was no better then, as it loaded the rows twice.
- **On the big page they do**: G1 stops for 5% of the time, 52 ms each, and nearly all of the slowest 1% of the requests met a
  pause. ZGC takes the pauses away, for a third more CPU, and p99 is still four times Bails'.
- Some of Wicket's runs of the journey had stalls of 100 to 480 ms, seen in p99.9 (111 ms with G1, against Bails' 17 ms).
  They are longer than any pause, and one run with ZGC had them too, so the collector is not their cause. What is was
  not found.

### State and memory

| State kept per page | Bails | Wicket |
|---|---:|---:|
| The table | 22 to 28 B | 35 KB |
| The form | 74 to 117 B, 348 B refused | 6.5 to 8.0 KB |
| The button's page | 17 B | 3.1 KB |
| Token in the page, sealed store | 139 to 580 B | – |

Serializing the table's page takes Wicket 0.3 to 0.4 ms of each request; Bails saves its state in 5 to 8 µs.

Resident memory in MB, with sessions of 3 pages each, the table, a form and the button's, each after one event:

| | At rest | 1,000 sessions | 10,000 sessions | Heap in use, 10,000 | On disk, 10,000 |
|---|---:|---:|---:|---:|---:|
| Bails, memory store | 13 | 19 | 49 | – | – |
| Bails, files too | 14 | 22 | 46 | – | 157 |
| Bails, sealed store † | 13 | 18 | 27 | – | – |
| Wicket, 4 GB of heap | 184 | 1,946 | 2,761 | 46 | 611 |
| Wicket, 512 MB of heap † | 145 | 499 | 548 | 46 | 611 |
| Wicket on Spring Boot, 4 GB † | 354 | 2,758 | 2,802 | 52 | 611 |

Wicket's process is much larger, but not for its sessions: what each adds to the heap is about 3.6 KB, as much as in
Bails' memory store, since Wicket keeps only the session's last page there, a small one here, and the others in its files.
On the big page it was 1 MB. Bails' memory store keeps 10,000 pages by default and drops the least used; it was given
room for 100,000 here (`BENCH_PAGES`), as 10,000 sessions of 3 pages do not fit otherwise. With files too, the index of
the files is in memory, for the 30,000 pages: before #1679 there was a smaller one, 35 MB in all, and 430 MB on disk.

With the files the default of 10,000 pages in memory is enough: the others are read from the files. Their 430 MB hold
3.5 MB of state: they are 70,000 files and folders, and the file system gives each at least a block of 4 KB. Wicket's 611
MB are one file per session, of whole pages.

### Images and startup

| | Image, compressed | Image's files | Start to the first answer |
|---|---:|---:|---:|
| Bails | 6.6 MB | 17.6 MB | 35 ms |
| Wicket | 85.5 MB | 220 MB | 1,031 ms |
| Wicket on Spring Boot | 104.9 MB | 242 MB | 2,280 ms |

Bails is one static binary on an empty image; Wicket is on `eclipse-temurin:21-jre-alpine`, almost all of it Java. The
start is of the process, outside a container, to the answer of `/customers`, the connections to the database included.

### Where the time goes, with a database

| | Bails | Wicket |
|---|---|---|
| First GET: the table | [flame graph](benchmarks/flame/showcase-bails-table.svg) | [flame graph](benchmarks/flame/showcase-wicket-table.svg) |
| The form, saved | [flame graph](benchmarks/flame/showcase-bails-save.svg) | [flame graph](benchmarks/flame/showcase-wicket-save.svg) |

Taken in the first run as those of the big page, after a minute of warm-up. The shares are of the server's CPU time; the wait for the
database is not in them.

- **Bails, the table:** 44% renders the page. 26% goes through the page's components before that, looking for some that
  load data of their own, of which this page has none (`bails::load::walk`). The database's client takes 10%. Since
  #1655 that walk leaves out the components that can load nothing, as the labels, links and tables of Bails; without
  any walk at all, a trial in memory took 13% less time for the table and 20% less for the 50 rows.
- **Wicket, the table:** 55% renders the page, a third of that the Ajax bindings in its head; 16% serializes the page;
  the database's client takes 6%.
- **The form:** 8% of Bails' time and 13% of Wicket's is the database's client; Wicket serializes for 8%. The rest is
  spread over the request, the form's fields and the page.

### What was expected

The issue's guesses, for these pages:

- *CPU per request 3 to 10 times lower*: **no**, 1.5 to 3.1 times with the database.
- *Memory per session 10 to 100 times smaller*: **no** in memory, where it is about the same; yes for the state, a
  hundred times and more, which Wicket keeps on disk. The process is 11 times smaller than Wicket's with 512 MB of heap.
- *Startup in milliseconds instead of seconds*: yes. *No collector's pauses in p99*: true, but on ordinary pages
  they hardly are in Wicket's.
- *With a database the difference a user notices shrinks to a few milliseconds*: yes, to about one.
- *More users on a smaller server*: for the CPU of the application's server, yes; the database needs the same for both.

Every number is in the results of the [first run](../bench/results/2026-12-24-showcase/summary.md), with Bails as of
`d0a774d2`, and of the [second](../bench/results/2026-12-24-1655/summary.md), as of `faa5437e`.

## Generated lists of ten million rows (#1768)

The admin application that `cargo bails admin` generates, over a table `orders` of 10 million rows (1 GB, and 0.8 GB of
indexes) that refers to one of 100,000 customers, and over a view of it. Each row is what a user waits for after one
click: the time of the whole request, in process, so without a network or a browser, and with the queries of the list,
its count and its three facets, which ran one after the other. The median of three runs, with the lowest and the
highest:

| Step | Time | What takes it |
|---|---:|---|
| The first page | 0.18 s (0.18 to 0.18) | the count |
| The next page | 0.35 s (0.35 to 0.37) | the count, read twice |
| Page 1,000 | 0.35 s (0.35 to 0.35) | the same |
| The page in the middle | 0.71 s (0.71 to 0.73) | the 5 million rows skipped, and the count, read twice |
| The last page | **1.0 s** (1.0 to 1.1) | the 10 million rows skipped, and the count, read twice |
| Sort by a column with an index | 0.18 s (0.18 to 0.18) | the count |
| Sort by a column without one | 0.55 s (0.54 to 0.55) | the sort, and the count |
| Sort by a reference, which sorts by its label | **1.7 s** (1.7 to 1.7) | the join of all the rows with the customers |
| Search, one row found | **5.3 s** (5.3 to 5.3) | two scans of the table: the rows, and their count |
| Search, 625,000 rows found | **2.3 s** (2.3 to 2.3) | a scan for the count |
| Search, nothing found | **2.6 s** (2.5 to 2.6) | the same |
| Filter a column by a text, one row found | **3.7 s** (3.7 to 3.7) | three scans: the rows, their count, and the facets |
| One day of a column with an index | 0.20 s (0.20 to 0.20) | the count of all the rows |
| A range of a column without one | 0.96 s (0.95 to 0.96) | a scan for the count, and one for the facets |
| A value of a facet | 0.64 s (0.64 to 0.64) | the counts of the rows chosen and of all the rows |
| Groups by a state | **1.2 s** (1.2 to 1.2) | a scan that adds up all the rows |
| Groups by the reference | **2.1 s** (2.1 to 2.2) | the same, into 100,000 groups, more than `work_mem` holds |
| Groups by month | **3.3 s** (3.3 to 3.4) | the sort of all the rows by the text of their month, on disk |
| Open a record | 0.35 s (0.35 to 0.35) | the count, read twice |
| The view: its first page | 0.18 s (0.17 to 0.18) | the count |
| The view: the page in the middle | **1.4 s** (1.4 to 1.4) | the 5 million rows skipped, in the order of all the columns |
| The view: a sort | **4.1 s** (4.1 to 4.1) | the numbers of all its rows |
| The view: search, one row found | **10.8 s** (10.8 to 10.8) | the numbers of all its rows, and a scan for the count |

What takes about a second or more is in bold. Three reasons are behind all of it:

- **A text is looked for in every row** where no index finds it, and once for each query of the list: the rows, their
  count, and the facets, which share one reading. With 625,000 rows found, the page itself is soon full, and only the
  count reads the whole table.
- **What is asked needs all the rows**: groups add them up, a sort by a label joins them, and a page far down skips
  those before it. PostgreSQL takes the months for many groups, so it sorts the rows by them instead of hashing them
  ([#1821]).
- **A view has no key, so its rows are numbered.** The first page and those without a filter and a sort number their own
  rows alone, but a sort or a search needs the numbers of all 10 million, in the order of all the columns, before the
  sort or the text is looked at ([#1820]).

The facets themselves are cheap while their filter keeps many rows, as they count the first 10,000 only. The count of all
the rows that some steps read twice is [#1822].

An index for texts, as [the guide of Crudifier](../crates/bails-crudifier/README.md#tables-with-millions-of-rows) has
it, on each of the three columns searched (`pg_trgm`, 383 MB together), measured on the same commit and table after the
runs above: the search for one row took 0.23 s, the one that finds nothing 0.01 s, and the filter by a text 0.52 s. It
does not help where many rows are found, 2.1 s with 625,000, nor in the view, 8.9 s, where it finds the count alone.

AMD Ryzen 7 5800H (8 cores, 16 hardware threads), 31 GB of memory; Linux 6.8, Rust 1.100.1, PostgreSQL 17.12 in Docker
on the same machine with 2 GB of `shared_buffers` and its other settings for queries as they come. Bails at `eb51eac0`,
a release build with `Mode::Development`, which the test's client needs, so the pages carry a little more HTML. The
table was in memory. Nothing was built during the runs, and the machine was more than 99% idle just before them; the
three containers of the demo and some idle sessions were up. A full run ten minutes earlier gave medians within 4% of
these. The values are arithmetic on the row's number, so real data will have other plans.

Every query of 20 ms and more is in [the results](../bench/results/2026-12-27-lists/report.txt);
[`bench/lists/run.sh`](../bench/lists/run.sh) runs it again.

[#1820]: https://github.com/reiern70/bails/issues/1820
[#1821]: https://github.com/reiern70/bails/issues/1821
[#1822]: https://github.com/reiern70/bails/issues/1822

## What this part does not cover yet

- Bails' SQL stores, for the pages' states.
- Several servers on machines of their own, with a network between them; the database and the driver share the server's
  machine too.
- Pages with JavaScript in a real browser: the driver sends what the clients send, and runs no script.

## Running it again

```sh
bench/run.sh                     # everything: build, pages, startup, latency, scaling, memory, profile
bench/run.sh build latency       # some steps only
SERVERS="bails-memory wicket" RUNS=3 USERS="1 4" bench/run.sh latency
bench/run.sh build cluster       # two servers: needs Docker, for Redis, and ss
bench/run.sh showcase            # the pages with PostgreSQL, about 4 hours: needs Docker (bench/showcase.sh)
bench/run.sh build rates limits  # some of its steps
bench/run.sh build awake         # the button, with the server's cores kept from sleeping
bench/lists/run.sh               # the generated lists of ten million rows: needs Docker
bench/run.sh regress             # before a release: against bench/baseline.json, the last release's (#844)
bench/run.sh baseline            # writes the numbers of this checkout there
```

It needs Rust, Java 21 (`JAVA_HOME`) and Maven, and for the flame graphs
[async-profiler](https://github.com/async-profiler/async-profiler) (`ASYNC_PROFILER`, the directory of its release)
and [`flamegraph.pl`](https://github.com/brendangregg/FlameGraph) (`FLAMEGRAPH`). The results go into
`bench/results/<date>/`, one JSON file per run and their summary, `summary.md`. The benchmarks are a Cargo workspace of
their own, outside Bails' own, so `cargo test --workspace` and CI never build or run them. To compare a later Bails,
check it out and run the same command: the Bails side builds against the Bails of the checkout.

`regress` runs the four flows of the big page with one user, and the click on a row of a 25-row page with 16 users,
the server on one thread of each of 8 cores and the driver on their siblings, `RUNS` runs each, into
`bench/results/<date>/regress/`. It compares the median of each flow's server CPU time per request, and of the cheap
click's throughput, with `bench/baseline.json` (`BASELINE`), writes the comparison into `regress.md` there, and fails
when one is worse by more than `TOLERANCE` (0.25), or when a run had errors; a baseline of another machine is not
compared. `baseline` runs the same flows and writes their medians there. Both build the Bails side they need, and
need neither Java nor Maven. CONTRIBUTING.md says when to run them.
