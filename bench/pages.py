#!/usr/bin/env python3
"""What the big page's HTML is made of, in Bails and in Wicket: its bytes, gzipped, and those of each attribute, of
the scripts and of the whitespace, from the pages bench/run.sh saved.

    python3 bench/pages.py bails.html wicket.html > pages.md
"""

import gzip
import re
import sys
from collections import Counter

ATTRIBUTE = re.compile(r'\s([a-zA-Z_:][-a-zA-Z0-9_:.]*)="([^"]*)"')
# An attribute of Bails' without a value, as the click of a link whose URL is its href's (#140).
FLAG = re.compile(r"\s(data-bails-[-a-z0-9]+)(?=[\s/>])")
SCRIPT = re.compile(r"<script\b[^>]*>.*?</script>", re.S)


def parts(html):
    found = Counter()
    for match in ATTRIBUTE.finditer(html):
        found[f'`{match[1]}="…"`'] += len(match[0])
    for match in FLAG.finditer(html):
        found[f"`{match[1]}` without a value"] += len(match[0])
    found["inline `<script>` bodies"] = sum(
        len(m[0]) - len(re.match(r"<script\b[^>]*>", m[0])[0]) - len("</script>") for m in SCRIPT.finditer(html)
    )
    found["whitespace between tags"] = sum(len(m[0]) for m in re.finditer(r">\s+<", html)) - 2 * len(re.findall(r">\s+<", html))
    return found


def main():
    names = ["Bails", "Wicket"]
    pages = []
    for path in sys.argv[1:3]:
        with open(path, encoding="utf-8") as f:
            pages.append(f.read())
    print("## The page's HTML\n")
    print("The page of the first GET, without the session id in its URLs (the session's cookie was set already).\n")
    print("| | Bails | Wicket |")
    print("|---|---:|---:|")
    sizes = [len(p.encode()) for p in pages]
    zipped = [len(gzip.compress(p.encode(), 6)) for p in pages]
    print(f"| Bytes | {sizes[0]:,} | {sizes[1]:,} |")
    print(f"| Gzipped (level 6) | {zipped[0]:,} | {zipped[1]:,} |")
    counted = [parts(p) for p in pages]
    keys = sorted(set(counted[0]) | set(counted[1]), key=lambda k: -(counted[0][k] + counted[1][k]))
    for key in keys:
        if counted[0][key] + counted[1][key] < 1000:
            continue
        print(f"| {key} | {counted[0][key]:,} | {counted[1][key]:,} |")
    rest = [sizes[i] - sum(v for k, v in counted[i].items()) for i in range(2)]
    print(f"| The rest: tags, texts | {rest[0]:,} | {rest[1]:,} |")
    for name, page in zip(names, pages):
        row = re.search(r"<tr[^>]*>.*?</tr>", page[page.find("<tbody"):], re.S)
        if row:
            print(f"\nA row in {name}:\n\n```html\n{row[0]}\n```")
    ajax = re.search(r"Wicket\.Ajax\.ajax\(\{[^}]*\}\);;", pages[1])
    if ajax:
        print(f"\nAnd the script Wicket writes into the page's head for each row's link:\n\n```js\n{ajax[0]}\n```")


main()
