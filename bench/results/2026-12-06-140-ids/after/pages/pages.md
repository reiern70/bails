## The page's HTML

The page of the first GET, without the session id in its URLs (the session's cookie was set already).

| | Bails | Wicket |
|---|---:|---:|
| Bytes | 512,367 | 411,698 |
| Gzipped (level 6) | 57,916 | 31,031 |
| `href="…"` | 253,003 | 18,009 |
| inline `<script>` bodies | 0 | 193,079 |
| `id="…"` | 66,907 | 47,958 |
| `data-bails-on-click` without a value | 40,020 | 0 |
| The rest: tags, texts | 152,079 | 152,078 |

A row in Bails:

```html
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="bails-table:rows:0:clicks">0</td><td><a href="/big?s=17081747149524640630.0~FPQr37VVEc3cdLQfoNGtxIwID1C08N7e&amp;e=table:rows:0:click.click~x4yKcTZveQehDFzAb3eckw" data-bails-on-click>+1</a></td></tr>
```

A row in Wicket:

```html
<tr><td>Customer 00001</td><td>Aguadulce</td><td id="id1776">0</td><td><a href="#" id="idfa4">+1</a></td></tr>
```

And the script Wicket writes into the page's head for each row's link:

```js
Wicket.Ajax.ajax({"u":"./big?1-1.0-table-rows-0-click","c":"idfa4","e":"click","pd":true});;
```
