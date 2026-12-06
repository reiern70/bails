# Results of after

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: 5508928
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 4.68 (4.62–4.73) | 5.31 (5.17–7.75) | 7.67 (5.69–8.97) | 3.11 (3.08–3.17) | 3.41 (3.28–5.92) | 5.85 (3.55–6.40) | 0.011 (0.009–0.013) | 209 (204–215) | 3.46 (3.37–3.66) | 4.2 (4.2–5.6) | 6.3–7.1 |
| First GET | bails-memory | 4 | 5.23 (4.70–5.29) | 9.74 (6.80–9.92) | 13.46 (8.96–14.10) | 3.38 (3.20–3.39) | 6.34 (3.65–6.59) | 8.28 (6.36–9.06) | 0.021 (0.011–0.028) | 683 (666–812) | 4.05 (3.54–4.06) | 4.9 (2.4–5.0) | 8.4–11.3 |
| Ajax: one row | bails-memory | 1 | 0.34 (0.33–0.34) | 0.46 (0.45–0.50) | 0.88 (0.57–1.09) | 0.22 (0.22–0.23) | 0.31 (0.30–0.34) | 0.39 (0.39–0.40) | 0.008 (0.008–0.009) | 2,706 (2,668–2,872) | 0.28 (0.27–0.29) | 4.8 (4.4–5.5) | 7.9–10.5 |
| Ajax: one row | bails-memory | 4 | 0.38 (0.37–0.40) | 0.55 (0.50–0.68) | 0.72 (0.61–1.31) | 0.23 (0.22–0.23) | 0.29 (0.28–0.31) | 0.39 (0.35–0.51) | 0.010 (0.009–0.012) | 9,803 (8,701–10,283) | 0.28 (0.27–0.28) | 3.4 (3.1–4.5) | 7.5–8.0 |
| Ajax: whole list | bails-memory | 1 | 6.45 (6.17–6.53) | 7.44 (7.38–9.61) | 7.99 (7.69–12.36) | 3.60 (3.51–3.62) | 3.87 (3.66–4.96) | 4.26 (3.77–7.13) | 0.013 (0.012–0.014) | 152 (145–160) | 3.96 (3.84–4.06) | 4.8 (3.3–5.0) | 6.5–7.3 |
| Ajax: whole list | bails-memory | 4 | 6.84 (6.83–6.86) | 10.04 (9.81–10.52) | 12.29 (12.23–13.30) | 3.71 (3.68–3.72) | 4.47 (4.32–5.29) | 7.21 (7.18–7.29) | 0.015 (0.014–0.015) | 557 (551–562) | 4.09 (4.08–4.11) | 3.2 (3.1–3.2) | 7.0–7.8 |
| GET after an action | bails-memory | 1 | 4.52 (4.49–4.62) | 5.60 (5.21–6.22) | 7.63 (7.38–9.42) | 3.10 (3.05–3.15) | 3.37 (3.32–3.51) | 5.26 (4.03–5.59) | 0.007 (0.007–0.008) | 218 (208–218) | 3.44 (3.41–3.51) | 4.3 (4.2–4.9) | 6.2–6.8 |
| GET after an action | bails-memory | 4 | 5.41 (4.96–5.49) | 9.49 (6.91–9.70) | 11.83 (8.95–12.50) | 3.42 (3.33–3.44) | 6.54 (3.75–6.57) | 7.85 (6.49–8.75) | 0.008 (0.006–0.012) | 670 (661–777) | 3.82 (3.73–3.88) | 3.9 (3.2–4.1) | 6.9–8.0 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 25 | 5.3 | – |
| bails-memory | list | 4 | 9 | 24 | 6.1 | – |
| bails-memory | row | 1 | 5,883 | 25 | 4.0 | – |
| bails-memory | row | 4 | 5,883 | 26 | 5.1 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 4,499 | 52,119 | 38,665 |
| Ajax: one row | 129 | 509 | 4,987 |
| Ajax: whole list | 5,530 | 52,186 | 41,275 |
| GET after an action | 4,276 | 52,115 | 40,751 |

What the heap of Wicket holds with 100 sessions, each keeping its page (`jcmd GC.class_histogram`, the largest classes):

```
634034:
 num     #instances         #bytes  class name (module)
-------------------------------------------------------
   1:        642000       30816000  org.apache.wicket.markup.html.basic.Label
   2:        214000       15408000  bench.BigPage$3$1
   3:        642000       15408000  org.apache.wicket.model.IModel$2
   4:        218711       14105056  [Ljava.lang.Object; (java.base@21.0.7)
   5:        214000       13696000  org.apache.wicket.markup.html.list.ListItem
   6:        214107        8564280  org.apache.commons.collections4.map.AbstractLinkedMap$LinkEntry
   7:        214476        5147424  java.util.ArrayList (java.base@21.0.7)
   8:        214107        5138568  org.apache.wicket.ajax.markup.html.AjaxLink$1
   9:        214000        5136000  org.apache.wicket.markup.html.list.ListItemModel
  10:        214000        3424000  bench.BigPage$3$$Lambda/0x00007f2f901b4d48
  11:         39646        2402424  [B (java.base@21.0.7)
  12:           107        1754800  [Lorg.apache.commons.collections4.map.AbstractHashedMap$HashEntry;
  13:         38217         917208  java.lang.String (java.base@21.0.7)
  14:           819         668496  [C (java.base@21.0.7)
  15:          4613         555080  java.lang.Class (java.base@21.0.7)
  16:         16614         531648  java.util.HashMap$Node (java.base@21.0.7)
  17:         11056         353792  java.util.concurrent.ConcurrentHashMap$Node (java.base@21.0.7)
  18:          5515         251264  [Ljdk.internal.vm.FillerElement; (java.base@21.0.7)
  19:          1989         175032  java.lang.reflect.Method (java.base@21.0.7)
  20:           595         164568  [Ljava.util.HashMap$Node; (java.base@21.0.7)
  21:          1613         139352  [I (java.base@21.0.7)
  22:           388         112608  [Ljava.util.concurrent.ConcurrentHashMap$Node; (java.base@21.0.7)
  23:          2102          84080  sun.util.locale.LocaleObjectCache$CacheEntry (java.base@21.0.7)
  24:          1426          68448  java.lang.invoke.MemberName (java.base@21.0.7)
  25:            47          66536  [Ljava.nio.ByteBuffer; (java.base@21.0.7)
  26:          1526          61040  java.lang.ref.SoftReference (java.base@21.0.7)
  27:          3779          60464  java.lang.Object (java.base@21.0.7)
```
