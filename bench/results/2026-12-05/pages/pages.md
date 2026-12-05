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
