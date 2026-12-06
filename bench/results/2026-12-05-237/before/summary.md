# Results of before

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: 4eae6f0
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 4.90 (4.30–6.78) | 7.30 (5.75–10.93) | 8.09 (7.16–14.99) | 3.44 (3.16–4.08) | 5.95 (3.43–7.02) | 6.36 (3.71–9.53) | 0.015 (0.010–0.016) | 198 (139–222) | 3.93 (3.45–4.89) | 5.0 (4.7–8.7) | 7.7–9.9 |
| First GET | bails-memory | 4 | 5.40 (4.89–6.62) | 9.97 (8.16–11.54) | 13.03 (10.14–15.64) | 3.42 (3.25–3.59) | 6.45 (5.63–6.83) | 7.72 (6.88–9.21) | 0.026 (0.013–0.035) | 656 (555–747) | 3.72 (3.49–4.36) | 3.9 (2.6–5.4) | 7.6–9.5 |
| Ajax: one row | bails-memory | 1 | 0.36 (0.35–0.36) | 0.71 (0.61–2.92) | 3.62 (1.42–3.81) | 0.24 (0.24–0.24) | 0.34 (0.31–0.35) | 0.40 (0.39–0.41) | 0.009 (0.008–0.009) | 2,106 (1,713–2,476) | 0.30 (0.29–0.30) | 5.1 (4.8–5.4) | 6.6–9.2 |
| Ajax: one row | bails-memory | 4 | 0.42 (0.39–0.43) | 1.82 (0.78–1.98) | 3.92 (3.14–3.98) | 0.23 (0.23–0.24) | 0.31 (0.30–0.31) | 0.75 (0.37–0.94) | 0.014 (0.010–0.015) | 6,410 (6,133–8,244) | 0.29 (0.28–0.29) | 4.5 (3.9–4.8) | 7.7–8.1 |
| Ajax: whole list | bails-memory | 1 | 6.29 (5.83–6.39) | 8.17 (6.38–8.45) | 10.22 (6.72–10.27) | 3.77 (3.57–3.93) | 4.06 (3.72–4.49) | 4.76 (3.84–7.02) | 0.013 (0.010–0.013) | 153 (153–174) | 4.13 (3.82–4.28) | 5.1 (1.9–5.1) | 6.0–8.2 |
| Ajax: whole list | bails-memory | 4 | 7.03 (6.59–7.50) | 12.46 (9.63–13.16) | 15.56 (11.75–17.20) | 3.85 (3.77–3.86) | 6.79 (5.24–6.99) | 8.24 (7.01–8.47) | 0.024 (0.012–0.027) | 507 (492–579) | 4.17 (4.10–4.31) | 3.3 (2.3–3.5) | 5.7–6.8 |
| GET after an action | bails-memory | 1 | 4.37 (4.34–4.65) | 5.45 (5.12–7.10) | 7.40 (6.80–8.43) | 3.14 (3.14–3.17) | 3.47 (3.42–3.71) | 5.46 (3.94–6.40) | 0.007 (0.006–0.007) | 218 (205–227) | 3.46 (3.41–3.50) | 4.4 (3.8–4.5) | 5.8–6.3 |
| GET after an action | bails-memory | 4 | 5.22 (5.08–5.47) | 8.28 (8.11–8.97) | 11.48 (10.49–12.45) | 3.47 (3.43–3.51) | 6.10 (5.93–6.42) | 7.16 (6.98–7.24) | 0.007 (0.007–0.009) | 721 (674–728) | 3.90 (3.84–3.99) | 4.1 (3.9–4.1) | 6.1–7.0 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 25 | 4.5 | – |
| bails-memory | list | 4 | 9 | 24 | 5.7 | – |
| bails-memory | row | 1 | 5,883 | 25 | 4.2 | – |
| bails-memory | row | 4 | 5,883 | 25 | 7.0 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 4,493 | 52,119 | 38,568 |
| Ajax: one row | 138 | 3,522 | 4,983 |
| Ajax: whole list | 5,530 | 52,186 | 41,013 |
| GET after an action | 4,276 | 52,115 | 40,485 |

What the heap of Wicket holds with 100 sessions, each keeping its page (`jcmd GC.class_histogram`, the largest classes):

```
538422:
 num     #instances         #bytes  class name (module)
-------------------------------------------------------
   1:        642000       30816000  org.apache.wicket.markup.html.basic.Label
   2:        214000       15408000  bench.BigPage$3$1
   3:        642000       15408000  org.apache.wicket.model.IModel$2
   4:        218705       14104800  [Ljava.lang.Object; (java.base@21.0.7)
   5:        214000       13696000  org.apache.wicket.markup.html.list.ListItem
   6:        214107        8564280  org.apache.commons.collections4.map.AbstractLinkedMap$LinkEntry
   7:        214472        5147328  java.util.ArrayList (java.base@21.0.7)
   8:        214107        5138568  org.apache.wicket.ajax.markup.html.AjaxLink$1
   9:        214000        5136000  org.apache.wicket.markup.html.list.ListItemModel
  10:        214000        3424000  bench.BigPage$3$$Lambda/0x00007e49241b4d48
  11:         39484        2396120  [B (java.base@21.0.7)
  12:           107        1754800  [Lorg.apache.commons.collections4.map.AbstractHashedMap$HashEntry;
  13:         38060         913440  java.lang.String (java.base@21.0.7)
  14:          4614         555192  java.lang.Class (java.base@21.0.7)
  15:         16509         528288  java.util.HashMap$Node (java.base@21.0.7)
  16:           813         471760  [C (java.base@21.0.7)
  17:         11066         354112  java.util.concurrent.ConcurrentHashMap$Node (java.base@21.0.7)
  18:          1989         175032  java.lang.reflect.Method (java.base@21.0.7)
  19:           595         164568  [Ljava.util.HashMap$Node; (java.base@21.0.7)
  20:          1618         139584  [I (java.base@21.0.7)
  21:           386         112448  [Ljava.util.concurrent.ConcurrentHashMap$Node; (java.base@21.0.7)
  22:           317          91184  [Ljdk.internal.vm.FillerElement; (java.base@21.0.7)
  23:          2102          84080  sun.util.locale.LocaleObjectCache$CacheEntry (java.base@21.0.7)
  24:          1428          68544  java.lang.invoke.MemberName (java.base@21.0.7)
  25:            47          66536  [Ljava.nio.ByteBuffer; (java.base@21.0.7)
  26:          1526          61040  java.lang.ref.SoftReference (java.base@21.0.7)
  27:          3767          60272  java.lang.Object (java.base@21.0.7)
```
