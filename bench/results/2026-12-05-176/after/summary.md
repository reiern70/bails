# Results of after

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: cacec57
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 4.48 (4.26–4.98) | 6.73 (6.32–7.17) | 9.86 (8.02–12.36) | 3.21 (2.95–3.23) | 4.70 (4.12–5.05) | 7.24 (5.73–7.82) | 0.009 (0.008–0.013) | 208 (202–220) | 3.63 (3.43–3.70) | 4.6 (3.0–5.3) | 6.9–9.1 |
| First GET | bails-memory | 4 | 5.35 (5.34–5.37) | 9.60 (9.55–9.91) | 12.45 (12.13–12.94) | 3.50 (3.48–3.52) | 6.37 (6.35–6.70) | 7.41 (7.30–8.64) | 0.019 (0.018–0.024) | 666 (664–672) | 3.80 (3.79–3.83) | 3.7 (3.7–4.0) | 7.0–8.2 |
| Ajax: one row | bails-memory | 1 | 0.34 (0.34–0.36) | 0.46 (0.43–0.51) | 0.59 (0.55–0.69) | 0.22 (0.22–0.23) | 0.30 (0.29–0.34) | 0.42 (0.39–0.47) | 0.008 (0.008–0.009) | 2,716 (2,692–2,870) | 0.28 (0.27–0.29) | 4.0 (3.4–4.1) | 5.8–10.1 |
| Ajax: one row | bails-memory | 4 | 0.44 (0.39–0.52) | 0.74 (0.57–0.97) | 1.23 (0.73–2.40) | 0.26 (0.23–0.29) | 0.44 (0.32–0.49) | 0.56 (0.43–0.76) | 0.011 (0.009–0.013) | 7,978 (6,668–9,545) | 0.32 (0.29–0.37) | 5.3 (3.4–7.4) | 8.9–17.5 |
| Ajax: whole list | bails-memory | 1 | 5.82 (5.71–6.19) | 6.83 (6.38–7.98) | 7.23 (7.04–9.42) | 3.50 (3.48–3.62) | 3.69 (3.66–4.03) | 3.99 (3.82–6.46) | 0.012 (0.011–0.013) | 170 (156–177) | 3.78 (3.75–4.03) | 2.1 (1.7–4.0) | 5.2–14.3 |
| Ajax: whole list | bails-memory | 4 | 7.94 (6.96–8.65) | 14.51 (11.43–14.79) | 19.00 (15.09–20.07) | 4.00 (3.81–4.05) | 7.47 (5.88–7.75) | 10.09 (7.76–10.83) | 0.022 (0.017–0.028) | 456 (428–530) | 4.99 (4.14–5.04) | 5.7 (2.8–5.8) | 7.4–10.7 |
| GET after an action | bails-memory | 1 | 4.72 (4.62–4.89) | 5.47 (5.39–5.54) | 7.79 (6.99–7.89) | 3.22 (3.10–3.29) | 3.56 (3.45–3.59) | 5.42 (5.30–5.78) | 0.008 (0.007–0.009) | 209 (201–213) | 3.59 (3.42–3.63) | 4.4 (3.3–4.9) | 6.8–8.7 |
| GET after an action | bails-memory | 4 | 4.97 (4.94–6.31) | 6.89 (6.79–11.52) | 9.05 (8.98–14.78) | 3.43 (3.41–3.44) | 3.79 (3.70–6.52) | 6.45 (6.44–8.24) | 0.006 (0.005–0.011) | 775 (568–782) | 3.70 (3.69–3.77) | 2.2 (2.2–4.1) | 6.4–7.2 |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 23 | 5.3 | – |
| bails-memory | list | 4 | 9 | 25 | 10.4 | – |
| bails-memory | row | 1 | 5,883 | 26 | 4.3 | – |
| bails-memory | row | 4 | 5,883 | 25 | 6.2 | – |

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 4,478 | 52,097 | 38,506 |
| Ajax: one row | 127 | 3,503 | 4,975 |
| Ajax: whole list | 5,525 | 52,165 | 40,768 |
| GET after an action | 4,259 | 52,093 | 40,253 |

What the heap of Wicket holds with 100 sessions, each keeping its page (`jcmd GC.class_histogram`, the largest classes):

```
1893762:
 num     #instances         #bytes  class name (module)
-------------------------------------------------------
   1:        642000       30816000  org.apache.wicket.markup.html.basic.Label
   2:        214000       15408000  bench.BigPage$3$1
   3:        642000       15408000  org.apache.wicket.model.IModel$2
   4:        218720       14105184  [Ljava.lang.Object; (java.base@21.0.7)
   5:        214000       13696000  org.apache.wicket.markup.html.list.ListItem
   6:        214107        8564280  org.apache.commons.collections4.map.AbstractLinkedMap$LinkEntry
   7:        214474        5147376  java.util.ArrayList (java.base@21.0.7)
   8:        214107        5138568  org.apache.wicket.ajax.markup.html.AjaxLink$1
   9:        214000        5136000  org.apache.wicket.markup.html.list.ListItemModel
  10:        214000        3424000  bench.BigPage$3$$Lambda/0x00007939701b4d48
  11:         39603        2399392  [B (java.base@21.0.7)
  12:           107        1754800  [Lorg.apache.commons.collections4.map.AbstractHashedMap$HashEntry;
  13:         38176         916224  java.lang.String (java.base@21.0.7)
  14:           816         570128  [C (java.base@21.0.7)
  15:          4616         555440  java.lang.Class (java.base@21.0.7)
  16:         16637         532384  java.util.HashMap$Node (java.base@21.0.7)
  17:         11055         353760  java.util.concurrent.ConcurrentHashMap$Node (java.base@21.0.7)
  18:           783         249200  [Ljdk.internal.vm.FillerElement; (java.base@21.0.7)
  19:          1989         175032  java.lang.reflect.Method (java.base@21.0.7)
  20:           595         164568  [Ljava.util.HashMap$Node; (java.base@21.0.7)
  21:          1616         139536  [I (java.base@21.0.7)
  22:           387         112528  [Ljava.util.concurrent.ConcurrentHashMap$Node; (java.base@21.0.7)
  23:          2102          84080  sun.util.locale.LocaleObjectCache$CacheEntry (java.base@21.0.7)
  24:          1430          68640  java.lang.invoke.MemberName (java.base@21.0.7)
  25:            44          62376  [Ljava.nio.ByteBuffer; (java.base@21.0.7)
  26:          1526          61040  java.lang.ref.SoftReference (java.base@21.0.7)
  27:          3772          60352  java.lang.Object (java.base@21.0.7)
```
