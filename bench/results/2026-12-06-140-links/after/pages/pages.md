## The page's HTML

The page of the first GET, without the session id in its URLs (the session's cookie was set already).

| | Bails | Wicket |
|---|---:|---:|
| Bytes | 753,848 | 411,698 |
| Gzipped (level 6) | 82,022 | 31,030 |
| `id="…"` | 310,486 | 47,958 |
| `href="…"` | 251,002 | 18,009 |
| inline `<script>` bodies | 0 | 193,079 |
| `data-bails-on-click` without a value | 40,020 | 0 |
| The rest: tags, texts | 152,067 | 152,078 |

A row in Bails:

```html
<tr id="bails-table:rows:0"><td id="bails-table:rows:0:name">Customer 00001</td><td id="bails-table:rows:0:city">Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?s=8883585373681630013.0~doS2xm2xjD-G_Y1wau-JOjltCUEjcCEo&amp;e=table:rows:0:click.click~hqFOsGVGN3L2a3_n3FLfag" data-bails-on-click id="bails-table:rows:0:click">+1</a></td></tr>
```

A row in Wicket:

```html
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="id1776">0</td><td><a href="#" id="idfa4">+1</a></td></tr>
```

And the script Wicket writes into the page's head for each row's link:

```js
Wicket.Ajax.ajax({"u":"./big?1-1.0-table-rows-0-click","c":"idfa4","e":"click","pd":true});;
```
