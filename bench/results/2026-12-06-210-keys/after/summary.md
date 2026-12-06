# Results of after

```
machine: AMD Ryzen 7 5800H with Radeon Graphics, 16 CPUs, 31 GB
kernel: 6.8.0-142-generic
rust: rustc 1.100.1 (20ddd0171 2026-11-25)
java: openjdk version "21.0.7" 2025-04-15 LTS
server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: 4g
warm-up: 10 s, runs of 20 s, at most 6 CPUs busy elsewhere before each run
bails: 59bed29
```

## The page's HTML

The page of the first GET, without the session id in its URLs (the session's cookie was set already).

| | Bails | Wicket |
|---|---:|---:|
| Bytes | 526,373 | 411,698 |
| Gzipped (level 6) | 58,157 | 31,031 |
| `href="…"` | 267,010 | 18,009 |
| inline `<script>` bodies | 0 | 193,079 |
| `id="…"` | 66,907 | 47,958 |
| `data-bails-on-click` without a value | 40,020 | 0 |
| The rest: tags, texts | 152,079 | 152,078 |

A row in Bails:

```html
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?s=5714730874405333356.0~zH-BK9K64wqa12072JbzWfkqaspmfUh0&amp;e=table:rows:0:click.click~586WpQM5lX3YJzc0jMcDJhv-RXMIRQ" data-bails-on-click>+1</a></td></tr>
```

A row in Wicket:

```html
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="id1776">0</td><td><a href="#" id="idfa4">+1</a></td></tr>
```

And the script Wicket writes into the page's head for each row's link:

```js
Wicket.Ajax.ajax({"u":"./big?1-1.0-table-rows-0-click","c":"idfa4","e":"click","pd":true});;
```
