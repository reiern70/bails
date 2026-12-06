# Results of before

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.13.1" 2026-11-17 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 10 s, runs of 20 s, at most 6 CPUs busy elsewhere before each run
bails: 8785030
```

## The page's HTML

The page of the first GET, without the session id in its URLs (the session's cookie was set already).

| | Bails | Wicket |
|---|---:|---:|
| Bytes | 826,761 | 411,698 |
| Gzipped (level 6) | 90,668 | 31,029 |
| `id="…"` | 310,486 | 47,958 |
| `href="…"` | 251,002 | 18,009 |
| inline `<script>` bodies | 0 | 193,079 |
| `data-bails-on-click="…"` | 112,933 | 0 |
| The rest: tags, texts | 152,067 | 152,078 |

A row in Bails:

```html
<tr id="bails-table:rows:0"><td id="bails-table:rows:0:name">Customer 00001</td><td id="bails-table:rows:0:city">Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?s=5231337181207242371.0~8ln9ptOlOf2ywwF7gXrAux5TGHOdIL68&amp;e=table:rows:0:click.click~uwwSJPNTROBCBW-ct6BfXw" data-bails-on-click="/big?e=table:rows:0:click.click" id="bails-table:rows:0:click">+1</a></td></tr>
```

A row in Wicket:

```html
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="id1776">0</td><td><a href="#" id="idfa4">+1</a></td></tr>
```

And the script Wicket writes into the page's head for each row's link:

```js
Wicket.Ajax.ajax({"u":"./big?1-1.0-table-rows-0-click","c":"idfa4","e":"click","pd":true});;
```
