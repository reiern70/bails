# Results of 2026-12-05

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.13.1" 2026-11-17 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 8 s, runs of 15 s, at most 6 CPUs busy elsewhere before each run
bails: 7bbfc2f
```

## Latency

Times in ms. Client: as the driver saw it, the whole flow. Server: from when the server had the request to when its answer was ready. Store: the state's load and save per request (Wicket: serializing and deserializing the page; its disk write runs after the answer, in a thread of its own). Busy elsewhere: the CPUs the rest of the machine kept busy during the run. Load: the 1-minute load before and after the runs, the benchmark's own included.

| Scenario | Server | Users | Client p50 | Client p95 | Client p99 | Server p50 | Server p95 | Server p99 | Store, mean | Req/s | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 5.51 (5.48–5.82) | 6.37 (6.13–6.44) | 9.03 (8.24–9.44) | 4.26 (4.12–4.26) | 4.51 (4.47–4.96) | 6.40 (5.96–7.98) | 0.011 (0.008–0.012) | 178 (170–179) | 4.55 (4.42–4.65) | 4.3 (2.9–4.4) | 5.5–6.3 |
| First GET | bails-sealed | 1 | 5.28 (5.15–5.47) | 6.03 (5.88–6.48) | 8.97 (8.57–9.34) | 3.99 (3.95–4.22) | 4.41 (4.40–4.86) | 6.80 (6.59–7.92) | 0.005 (0.005–0.006) | 185 (179–190) | 4.28 (4.25–4.63) | 2.8 (2.1–4.6) | 7.3–13.2 |
| First GET | wicket | 1 | 30.67 (30.66–32.41) | 31.61 (31.51–39.69) | 37.29 (36.05–58.37) | 28.11 (28.03–29.36) | 28.87 (28.65–36.62) | 33.41 (33.35–53.63) | 6.556 (6.533–6.989) | 32 (30–32) | 32.44 (31.25–36.26) | 1.1 (1.1–2.0) | 2.7–3.8 |
| First GET | bails-memory | 4 | 6.66 (6.47–6.91) | 10.59 (10.00–11.13) | 13.34 (12.32–14.22) | 4.63 (4.52–4.73) | 7.86 (7.19–8.46) | 9.32 (8.84–9.69) | 0.012 (0.012–0.017) | 563 (535–582) | 5.22 (5.08–5.44) | 4.1 (3.3–4.9) | 5.1–8.0 |
| First GET | bails-sealed | 4 | 6.55 (6.48–6.69) | 10.03 (9.80–10.40) | 12.70 (12.42–12.94) | 4.66 (4.63–4.68) | 7.62 (7.40–7.85) | 9.77 (9.63–9.89) | 0.005 (0.005–0.005) | 576 (561–577) | 5.09 (5.03–5.16) | 4.2 (3.9–4.5) | 7.3–7.6 |
| First GET | wicket | 4 | 36.72 (35.08–37.23) | 54.75 (43.54–61.66) | 66.71 (53.04–68.67) | 33.74 (32.63–34.50) | 52.23 (40.60–58.43) | 62.77 (50.32–65.73) | 8.688 (8.167–8.707) | 100 (97–110) | 37.95 (35.20–38.44) | 1.3 (1.1–1.6) | 3.1–4.5 |
| Ajax: one row | bails-memory | 1 | 0.28 (0.28–0.30) | 0.33 (0.33–0.38) | 0.38 (0.37–0.50) | 0.18 (0.18–0.18) | 0.22 (0.21–0.25) | 0.25 (0.25–0.32) | 0.008 (0.008–0.009) | 3,524 (3,152–3,540) | 0.23 (0.23–0.25) | 1.4 (1.4–4.4) | 4.2–5.8 |
| Ajax: one row | bails-sealed | 1 | 0.35 (0.35–0.35) | 0.42 (0.42–0.43) | 0.51 (0.50–0.52) | 0.22 (0.22–0.22) | 0.27 (0.27–0.28) | 0.33 (0.32–0.33) | 0.022 (0.022–0.022) | 2,783 (2,780–2,798) | 0.29 (0.29–0.29) | 4.0 (3.9–4.1) | 6.0–7.0 |
| Ajax: one row | wicket | 1 | 9.28 (9.25–9.48) | 10.07 (9.82–11.76) | 10.61 (10.28–16.58) | 9.07 (9.05–9.25) | 9.82 (9.60–11.39) | 10.31 (10.05–16.05) | 7.317 (7.210–7.362) | 105 (104–107) | 9.62 (9.31–9.85) | 1.2 (1.1–1.6) | 2.9–3.9 |
| Ajax: one row | bails-memory | 4 | 0.35 (0.31–0.35) | 0.62 (0.44–0.63) | 0.99 (0.58–1.04) | 0.20 (0.19–0.20) | 0.33 (0.23–0.33) | 0.38 (0.32–0.38) | 0.010 (0.009–0.010) | 9,981 (9,954–12,090) | 0.27 (0.24–0.27) | 5.1 (2.5–5.2) | 8.0–9.5 |
| Ajax: one row | bails-sealed | 4 | 0.38 (0.35–0.39) | 0.57 (0.42–0.63) | 0.79 (0.50–0.83) | 0.22 (0.22–0.23) | 0.28 (0.25–0.35) | 0.41 (0.28–0.46) | 0.022 (0.021–0.023) | 9,772 (9,292–11,100) | 0.29 (0.28–0.30) | 3.2 (1.1–3.9) | 5.6–6.5 |
| Ajax: one row | wicket | 4 | 10.67 (10.64–11.79) | 17.01 (15.32–19.88) | 25.21 (19.80–33.76) | 10.44 (10.42–11.44) | 16.43 (14.46–19.07) | 24.24 (18.83–32.37) | 9.074 (8.633–9.963) | 337 (303–359) | 11.04 (10.67–12.27) | 2.5 (1.2–3.9) | 3.2–5.8 |
| Ajax: whole list | bails-memory | 1 | 6.41 (6.19–6.52) | 7.27 (6.92–7.64) | 7.67 (7.18–10.55) | 4.38 (4.33–4.45) | 4.60 (4.50–4.77) | 4.78 (4.69–8.33) | 0.010 (0.010–0.012) | 154 (151–162) | 4.63 (4.56–4.81) | 1.5 (1.1–2.6) | 4.2–5.6 |
| Ajax: whole list | bails-sealed | 1 | 6.57 (6.52–7.05) | 7.05 (7.05–7.97) | 7.36 (7.29–8.73) | 4.38 (4.36–4.59) | 4.55 (4.54–4.81) | 4.75 (4.70–5.32) | 0.009 (0.009–0.011) | 152 (141–154) | 4.62 (4.60–4.95) | 1.2 (1.2–4.0) | 4.0–5.9 |
| Ajax: whole list | wicket | 1 | 35.68 (34.41–36.36) | 38.32 (36.62–45.93) | 44.14 (39.75–51.45) | 34.77 (33.62–35.23) | 37.10 (35.92–44.05) | 43.21 (39.04–50.03) | 7.318 (6.919–7.355) | 27 (27–29) | 37.85 (34.72–38.83) | 3.2 (2.4–3.7) | 5.1–7.4 |
| Ajax: whole list | bails-memory | 4 | 6.86 (6.69–7.47) | 8.45 (8.18–11.43) | 9.65 (9.58–14.67) | 4.77 (4.62–4.84) | 5.06 (4.93–8.03) | 5.29 (5.16–9.97) | 0.011 (0.011–0.020) | 572 (502–588) | 5.02 (4.87–5.20) | 1.1 (1.1–3.0) | 4.0–5.2 |
| Ajax: whole list | bails-sealed | 4 | 6.73 (6.66–6.83) | 8.04 (7.91–8.28) | 9.48 (9.37–9.85) | 4.63 (4.62–4.75) | 4.95 (4.93–5.06) | 5.15 (5.13–5.31) | 0.009 (0.009–0.009) | 588 (579–592) | 4.89 (4.86–5.01) | 1.1 (1.1–1.1) | 4.0–4.8 |
| Ajax: whole list | wicket | 4 | 44.57 (39.98–45.67) | 71.50 (63.60–73.96) | 81.55 (81.06–90.27) | 43.55 (39.14–44.67) | 70.25 (62.65–72.33) | 80.21 (78.46–87.83) | 9.792 (8.699–9.870) | 82 (80–91) | 45.51 (40.97–46.40) | 4.6 (2.9–4.9) | 7.3–7.9 |
| GET after an action | bails-memory | 1 | 5.08 (4.92–5.10) | 5.35 (5.28–5.42) | 5.54 (5.45–5.80) | 3.88 (3.85–3.89) | 4.07 (4.06–4.10) | 4.14 (4.13–4.16) | 0.004 (0.004–0.004) | 196 (195–205) | 4.08 (4.06–4.11) | 1.1 (1.1–1.1) | 3.0–4.7 |
| GET after an action | bails-sealed | 1 | 5.10 (4.95–5.13) | 5.42 (5.35–5.69) | 5.71 (5.52–5.97) | 3.89 (3.88–3.95) | 4.10 (4.08–4.29) | 4.20 (4.18–4.45) | 0.005 (0.005–0.005) | 196 (196–205) | 4.10 (4.08–4.18) | 1.1 (1.1–1.1) | 2.9–4.4 |
| GET after an action | wicket | 1 | 32.04 (31.76–33.77) | 37.23 (36.79–39.31) | 44.80 (40.57–50.93) | 31.47 (31.12–33.24) | 36.60 (36.26–38.83) | 44.01 (39.98–50.25) | 7.095 (6.877–7.416) | 30 (29–31) | 32.91 (32.44–33.98) | 2.6 (2.2–4.2) | 4.9–7.3 |
| GET after an action | bails-memory | 4 | 6.00 (5.89–6.06) | 7.57 (7.27–8.65) | 8.12 (7.81–12.02) | 4.29 (4.27–4.42) | 4.54 (4.42–5.29) | 4.66 (4.54–9.47) | 0.004 (0.004–0.005) | 648 (634–668) | 4.62 (4.48–4.69) | 1.1 (1.1–1.9) | 3.1–4.4 |
| GET after an action | bails-sealed | 4 | 6.05 (5.79–6.11) | 7.97 (7.68–8.19) | 9.22 (8.37–10.16) | 4.42 (4.26–4.44) | 4.67 (4.41–4.88) | 6.55 (4.66–7.63) | 0.005 (0.004–0.005) | 642 (632–668) | 4.64 (4.45–4.73) | 1.7 (1.2–3.2) | 3.2–4.6 |
| GET after an action | wicket | 4 | 40.27 (37.87–41.62) | 72.15 (64.51–75.96) | 77.97 (73.65–84.48) | 39.55 (37.10–40.81) | 71.31 (63.85–74.94) | 77.49 (72.73–82.96) | 9.935 (8.879–10.113) | 85 (84–96) | 43.96 (39.67–44.50) | 4.6 (3.2–4.9) | 5.4–8.2 |

Wicket's first GET is two requests: the page renders in the first, which answers with a redirect to the page's instance (`/big` → `/big?0`), and the second fetches the rendered page from a buffer. Without the redirect, the first request alone (client side, ms):

| Users | p50 | p95 | p99 | Server, the redirect's GET of the buffer, p50 |
|---:|---:|---:|---:|---:|
| 1 | 21.17 (21.16–22.27) | 21.83 (21.76–28.28) | 26.03 (25.83–44.58) | 1.76 (1.74–1.86) |
| 4 | 25.32 (24.09–25.52) | 41.62 (31.61–44.37) | 49.64 (42.18–49.76) | 1.78 (1.77–1.80) |

## State per page

After the Ajax clicks of the latency runs: the bytes the store keeps per version of the page, and per save the time to make them (Wicket: `JavaSerializer`; Bails: sealing, or the memory store's insert) and, for Wicket, to write them to disk (`DiskPageStore`, after the answer).

| Server | Scenario | Users | State bytes, last | Token bytes, last | Save, µs mean | Disk write, µs mean |
|---|---|---:|---:|---:|---:|---:|
| bails-memory | list | 1 | 9 | 24 | 4.8 | – |
| bails-memory | list | 4 | 9 | 25 | 5.4 | – |
| bails-memory | row | 1 | 5,883 | 26 | 4.7 | – |
| bails-memory | row | 4 | 5,883 | 25 | 5.1 | – |
| bails-sealed | list | 1 | 9 | 128 | 4.7 | – |
| bails-sealed | list | 4 | 9 | 128 | 4.8 | – |
| bails-sealed | row | 1 | 5,883 | 7960 | 10.8 | – |
| bails-sealed | row | 4 | 5,883 | 7960 | 11.2 | – |
| wicket | list | 1 | 621,152 | – | 6,919.0 | 262.7 |
| wicket | list | 4 | 621,152 | – | 9,869.8 | 366.3 |
| wicket | row | 1 | 679,720 | – | 7,362.3 | 287.2 |
| wicket | row | 4 | 671,581 | – | 9,962.8 | 310.8 |

## Scaling

A closed loop of users, each with its session and its connection, against the server on 4 cores: the throughput and the latencies as the users grow (ms).

| Scenario | Server | Users | Req/s | Client p50 | Client p99 | Server p99 | CPU ms/req | Busy elsewhere | Load |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| First GET | bails-memory | 1 | 194 | 5.10 | 6.04 | 4.27 | 4.15 | 1.3 | 4.8–4.1 |
| First GET | bails-memory | 4 | 665 | 5.80 | 8.42 | 4.68 | 4.49 | 1.2 | 4.0–4.2 |
| First GET | bails-memory | 16 | 828 | 19.46 | 32.58 | 5.16 | 4.83 | 1.1 | 4.5–4.8 |
| First GET | bails-memory | 64 | 828 | 77.66 | 137.99 | 5.15 | 4.83 | 1.1 | 4.6–4.9 |
| First GET | wicket | 1 | 30 | 32.23 | 46.54 | 43.35 | 36.91 | 1.9 | 4.7–4.1 |
| First GET | wicket | 4 | 103 | 36.35 | 67.91 | 62.61 | 37.18 | 1.4 | 4.2–4.5 |
| First GET | wicket | 16 | 95 | 161.24 | 306.67 | 288.22 | 41.62 | 2.7 | 6.9–8.5 |
| First GET | wicket | 64 | 98 | 613.96 | 1,402.02 | 1,204.32 | 40.57 | 1.2 | 7.5–12.2 |
| Ajax: one row | bails-memory | 1 | 3,562 | 0.27 | 0.38 | 0.25 | 0.24 | 1.4 | 4.4–3.9 |
| Ajax: one row | bails-memory | 4 | 12,082 | 0.31 | 0.60 | 0.34 | 0.24 | 1.3 | 4.1–4.5 |
| Ajax: one row | bails-memory | 16 | 17,583 | 0.91 | 1.58 | 0.24 | 0.22 | 1.1 | 4.8–5.3 |
| Ajax: one row | bails-memory | 64 | 18,574 | 3.29 | 7.05 | 0.24 | 0.21 | 1.1 | 5.2–5.4 |
| Ajax: one row | wicket | 1 | 107 | 9.26 | 10.19 | 9.93 | 9.68 | 1.1 | 10.8–8.9 |
| Ajax: one row | wicket | 4 | 347 | 10.57 | 20.70 | 19.82 | 10.96 | 1.1 | 8.0–7.6 |
| Ajax: one row | wicket | 16 | 363 | 43.37 | 79.66 | 67.48 | 10.98 | 2.7 | 8.6–11.2 |
| Ajax: one row | wicket | 64 | 368 | 152.53 | 553.53 | 525.84 | 10.81 | 2.2 | 12.4–20.7 |

## Memory

Resident memory (RSS) of the server, in MB, at rest and with sessions each holding the page after one Ajax click. Wicket's heap is fixed, so its RSS follows its collector more than its need: the heap in use after a full collection, and the bytes of its disk store, follow.

| Server | At rest | 100 sessions | 1,000 sessions |
|---|---:|---:|---:|
| bails-memory | 5 | 11 | 14 |
| bails-sealed | 5 | 13 | 13 |
| wicket | 216 | 2,803 | 3,851 |

Wicket with 100 sessions, after `jcmd GC.run`:

```
1855576:
 garbage-first heap   total 4194304K, used 118646K [0x0000000700000000, 0x0000000800000000)
  region size 2048K, 1 young (2048K), 0 survivors (0K)
 Metaspace       used 17992K, committed 18432K, reserved 1114112K
  class space    used 1969K, committed 2176K, reserved 1048576K
VmRSS:	 2963268 kB
62624	/tmp/tmp.e9WTrh78JN/wicket-tmp
```

Wicket with 1000 sessions, after `jcmd GC.run`:

```
1855576:
 garbage-first heap   total 4194304K, used 1091718K [0x0000000700000000, 0x0000000800000000)
  region size 2048K, 1 young (2048K), 0 survivors (0K)
 Metaspace       used 19203K, committed 19584K, reserved 1114112K
  class space    used 1969K, committed 2176K, reserved 1048576K
VmRSS:	 4140992 kB
620440	/tmp/tmp.e9WTrh78JN/wicket-tmp
```

## Allocations

The bytes the server allocated per request, one user, after the warm-up: Bails counted by a global allocator (a build of its own, as the counting costs), Wicket by HotSpot's count of the bytes its threads allocated, its collector's and disk writer's included.

| Scenario | Bails, KB/req | Bails, allocations/req | Wicket, KB/req |
|---|---:|---:|---:|
| First GET | 5,177 | 105,902 | 38,718 |
| Ajax: one row | 102 | 2,469 | 4,988 |
| Ajax: whole list | 5,585 | 105,938 | 41,089 |
| GET after an action | 5,178 | 105,898 | 40,567 |

What the heap of Wicket holds with 100 sessions, each keeping its page (`jcmd GC.class_histogram`, the largest classes):

```
1943047:
 num     #instances         #bytes  class name (module)
-------------------------------------------------------
   1:        642000       30816000  org.apache.wicket.markup.html.basic.Label
   2:        214000       15408000  bench.BigPage$3$1
   3:        642000       15408000  org.apache.wicket.model.IModel$2
   4:        218737       14106088  [Ljava.lang.Object; (java.base@21.0.13.1)
   5:        214000       13696000  org.apache.wicket.markup.html.list.ListItem
   6:        214107        8564280  org.apache.commons.collections4.map.AbstractLinkedMap$LinkEntry
   7:        214488        5147712  java.util.ArrayList (java.base@21.0.13.1)
   8:        214107        5138568  org.apache.wicket.ajax.markup.html.AjaxLink$1
   9:        214000        5136000  org.apache.wicket.markup.html.list.ListItemModel
  10:        214000        3424000  bench.BigPage$3$$Lambda/0x00007414e01c7450
  11:         39854        2412960  [B (java.base@21.0.13.1)
  12:           107        1754800  [Lorg.apache.commons.collections4.map.AbstractHashedMap$HashEntry;
  13:         38429         922296  java.lang.String (java.base@21.0.13.1)
  14:          4618         555776  java.lang.Class (java.base@21.0.13.1)
  15:         16754         536128  java.util.HashMap$Node (java.base@21.0.13.1)
  16:           813         471760  [C (java.base@21.0.13.1)
  17:         11184         357888  java.util.concurrent.ConcurrentHashMap$Node (java.base@21.0.13.1)
  18:          1989         175032  java.lang.reflect.Method (java.base@21.0.13.1)
  19:           609         165944  [Ljava.util.HashMap$Node; (java.base@21.0.13.1)
  20:          1614         139504  [I (java.base@21.0.13.1)
  21:           387         112784  [Ljava.util.concurrent.ConcurrentHashMap$Node; (java.base@21.0.13.1)
  22:          2102          84080  sun.util.locale.LocaleObjectCache$CacheEntry (java.base@21.0.13.1)
  23:          1430          68640  java.lang.invoke.MemberName (java.base@21.0.13.1)
  24:          2603          62472  org.apache.wicket.MetaDataEntry
  25:            44          62376  [Ljava.nio.ByteBuffer; (java.base@21.0.13.1)
  26:          1527          61080  java.lang.ref.SoftReference (java.base@21.0.13.1)
  27:          3766          60256  java.lang.Object (java.base@21.0.13.1)
```

## Startup

From the start of the process to the page's first answer, and the resident memory then.

| Server | Startup, ms | RSS, MB |
|---|---:|---:|
| bails-memory | 16 (11–16) | 5 (5–5) |
| wicket | 1,501 (1,494–1,862) | 245 (218–247) |

## The page's HTML

The page of the first GET, without the session id in its URLs (the session's cookie was set already).

| | Bails | Wicket |
|---|---:|---:|
| Bytes | 658,612 | 411,698 |
| Gzipped (level 6) | 43,405 | 31,032 |
| `id="…"` | 310,486 | 47,958 |
| inline `<script>` bodies | 0 | 193,079 |
| `data-bails-on-click="…"` | 112,933 | 0 |
| `href="…"` | 82,918 | 18,009 |
| The rest: tags, texts | 152,067 | 152,078 |

A row in Bails:

```html
<tr id="bails-table:rows:0"><td id="bails-table:rows:0:name">Customer 00001</td><td id="bails-table:rows:0:city">Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?e=table:rows:0:click.click" data-bails-on-click="/big?e=table:rows:0:click.click" id="bails-table:rows:0:click">+1</a></td></tr>
```

A row in Wicket:

```html
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="id1776">0</td><td><a href="#" id="idfa4">+1</a></td></tr>
```

And the script Wicket writes into the page's head for each row's link:

```js
Wicket.Ajax.ajax({"u":"./big?1-1.0-table-rows-0-click","c":"idfa4","e":"click","pd":true});;
```
