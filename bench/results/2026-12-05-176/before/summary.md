# Results of before

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: 3200dbb
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 4.12 (4.08–4.35) | 4.59 (4.56–4.82) | 4.85 (4.79–4.99) | 2.86 (2.84–2.89) | 3.10 (3.06–3.11) | 3.23 (3.16–3.24) | 0.008 (0.007–0.008) | 245 (229–248) | 3.14 (3.10–3.15) | 2.4 (2.0–2.4) | 3.7–5.1 |
| First GET | bails-memory | 4 | 4.65 (4.63–5.25) | 5.94 (5.93–10.39) | 7.51 (7.07–13.77) | 3.24 (3.23–3.34) | 3.44 (3.42–6.32) | 4.75 (3.82–8.19) | 0.009 (0.008–0.023) | 842 (659–845) | 3.47 (3.47–3.86) | 2.0 (1.9–4.7) | 4.0–5.8 |
| Ajax: one row | bails-memory | 1 | 0.30 (0.29–0.30) | 0.38 (0.36–0.38) | 0.43 (0.40–0.50) | 0.19 (0.18–0.19) | 0.25 (0.24–0.26) | 0.29 (0.27–0.33) | 0.008 (0.008–0.009) | 3,218 (3,210–3,366) | 0.25 (0.25–0.25) | 2.7 (1.5–3.7) | 6.0–9.2 |
| Ajax: one row | bails-memory | 4 | 0.33 (0.32–0.39) | 0.50 (0.48–0.69) | 0.78 (0.62–1.83) | 0.20 (0.19–0.21) | 0.28 (0.26–0.34) | 0.37 (0.33–0.52) | 0.010 (0.009–0.012) | 11,151 (8,620–11,582) | 0.26 (0.25–0.28) | 2.8 (2.2–5.7) | 7.4–8.8 |
| Ajax: whole list | bails-memory | 1 | 5.69 (5.66–6.15) | 6.34 (6.25–7.39) | 6.88 (6.68–9.32) | 3.44 (3.43–3.55) | 3.59 (3.58–3.86) | 3.76 (3.73–6.61) | 0.012 (0.011–0.014) | 174 (159–178) | 3.73 (3.72–3.97) | 1.6 (1.3–3.4) | 4.1–7.7 |
| Ajax: whole list | bails-memory | 4 | 5.95 (5.90–6.10) | 8.01 (7.73–9.81) | 9.81 (8.99–13.04) | 3.67 (3.64–3.69) | 4.17 (4.06–6.68) | 5.84 (4.46–7.93) | 0.012 (0.012–0.016) | 656 (609–659) | 4.02 (3.95–4.06) | 1.5 (1.1–2.0) | 3.3–4.8 |
| GET after an action | bails-memory | 1 | 4.31 (4.05–4.41) | 5.86 (4.83–7.22) | 7.72 (6.11–8.30) | 3.05 (2.83–3.06) | 3.69 (3.13–5.41) | 6.04 (4.55–6.17) | 0.008 (0.006–0.008) | 222 (214–246) | 3.48 (3.15–3.62) | 5.2 (2.9–5.6) | 4.6–5.4 |
| GET after an action | bails-memory | 4 | 4.49 (4.42–5.59) | 6.15 (5.80–10.63) | 7.73 (7.17–15.70) | 3.08 (3.05–3.47) | 3.61 (3.54–7.10) | 5.26 (4.79–10.10) | 0.005 (0.005–0.009) | 860 (631–881) | 3.37 (3.33–4.04) | 1.7 (1.4–5.8) | 5.8–9.5 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 24 | 5.5 | – |
| bails-memory | list | 4 | 9 | 24 | 7.8 | – |
| bails-memory | row | 1 | 5,883 | 25 | 4.2 | – |
| bails-memory | row | 4 | 5,883 | 25 | 5.1 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 4,202 | 52,094 | 38,792 |
| Ajax: one row | 106 | 2,479 | 4,981 |
| Ajax: whole list | 5,328 | 52,150 | 41,345 |
| GET after an action | 3,989 | 52,090 | 40,827 |

What the heap of Wicket holds with 100 sessions, each keeping its page (`jcmd GC.class_histogram`, the largest classes):

```
2066450:
 num     #instances         #bytes  class name (module)
-------------------------------------------------------
   1:        642000       30816000  org.apache.wicket.markup.html.basic.Label
   2:        214000       15408000  bench.BigPage$3$1
   3:        642000       15408000  org.apache.wicket.model.IModel$2
   4:        218705       14104808  [Ljava.lang.Object; (java.base@21.0.7)
   5:        214000       13696000  org.apache.wicket.markup.html.list.ListItem
   6:        214107        8564280  org.apache.commons.collections4.map.AbstractLinkedMap$LinkEntry
   7:        214472        5147328  java.util.ArrayList (java.base@21.0.7)
   8:        214107        5138568  org.apache.wicket.ajax.markup.html.AjaxLink$1
   9:        214000        5136000  org.apache.wicket.markup.html.list.ListItemModel
  10:        214000        3424000  bench.BigPage$3$$Lambda/0x00007c479c1b4d48
  11:         39544        2398600  [B (java.base@21.0.7)
  12:           107        1754800  [Lorg.apache.commons.collections4.map.AbstractHashedMap$HashEntry;
  13:         38120         914880  java.lang.String (java.base@21.0.7)
  14:          4613         555080  java.lang.Class (java.base@21.0.7)
  15:         16595         531040  java.util.HashMap$Node (java.base@21.0.7)
  16:           813         471760  [C (java.base@21.0.7)
  17:         11055         353760  java.util.concurrent.ConcurrentHashMap$Node (java.base@21.0.7)
  18:          1989         175032  java.lang.reflect.Method (java.base@21.0.7)
  19:           595         164568  [Ljava.util.HashMap$Node; (java.base@21.0.7)
  20:          1616         139552  [I (java.base@21.0.7)
  21:          4125         137448  [Ljdk.internal.vm.FillerElement; (java.base@21.0.7)
  22:           386         112448  [Ljava.util.concurrent.ConcurrentHashMap$Node; (java.base@21.0.7)
  23:          2102          84080  sun.util.locale.LocaleObjectCache$CacheEntry (java.base@21.0.7)
  24:          1427          68496  java.lang.invoke.MemberName (java.base@21.0.7)
  25:            47          66536  [Ljava.nio.ByteBuffer; (java.base@21.0.7)
  26:          1526          61040  java.lang.ref.SoftReference (java.base@21.0.7)
  27:          3767          60272  java.lang.Object (java.base@21.0.7)
```
