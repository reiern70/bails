#!/usr/bin/env python3
"""Checks the guide that `mdbook build` wrote into target/book: every link, image and anchor of a page leads to something
the book has, every page of docs/ is in it, and the links of the READMEs to a section of a page find it. Links to other
sites are not followed. CI runs it."""

import html.parser
import pathlib
import posixpath
import re
import sys
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parent.parent
BOOK = ROOT / "target" / "book"


class Page(html.parser.HTMLParser):
    def __init__(self, text):
        super().__init__()
        self.ids, self.links = set(), []
        self.feed(text)

    def handle_starttag(self, tag, attributes):
        for name, value in attributes:
            if name == "id":
                self.ids.add(value)
            elif name in ("href", "src", "srcset") and value and tag != "base":
                self.links.append(value)


pages = {path.relative_to(BOOK).as_posix(): Page(path.read_text()) for path in BOOK.rglob("*.html")}
if "index.html" not in pages:
    sys.exit("check-book: there is no book in target/book: run mdbook build")
problems = []
checked = 0


def check(source, folder, link):
    """`link`, of a file in `folder` of the book, leads to a file of the book, and to an id of it."""
    global checked
    url = urllib.parse.urlsplit(link)
    if url.scheme or url.netloc:
        return
    checked += 1
    path = posixpath.normpath(posixpath.join(folder, urllib.parse.unquote(url.path)))
    anchor = urllib.parse.unquote(url.fragment)
    if not (BOOK / path).is_file():
        problems.append(f"{source}: {link} is not in the book")
    elif anchor and path in pages and anchor not in pages[path].ids:
        problems.append(f"{source}: {link} names no section of the page")


for name, page in pages.items():
    # 404.html is served at any path, so its links are from the site's root; print.html repeats the other pages.
    if name in ("404.html", "print.html", "toc.html"):
        continue
    for link in page.links:
        check(name, posixpath.dirname(name), link if not link.startswith("#") else name.rsplit("/")[-1] + link)

for path in sorted((ROOT / "docs").glob("*.md")):
    if path.stem not in ("README", "SUMMARY") and f"{path.stem}.html" not in pages:
        problems.append(f"docs/{path.name} is not in docs/SUMMARY.md")

for path in [ROOT / "README.md", ROOT / "CONTRIBUTING.md", *ROOT.glob("crates/*/README.md"), *ROOT.glob("examples/**/README.md")]:
    for link in re.findall(r"\]\(([^)\s:]*docs/[^)\s]+\.md(?:#[^)\s]*)?)\)", path.read_text()):
        target, _, anchor = link.partition("#")
        target = (path.parent / target).resolve()
        source = path.relative_to(ROOT).as_posix()
        if not target.is_file():
            problems.append(f"{source}: {link} does not exist")
        elif target.parent == ROOT / "docs" and target.name != "README.md":
            check(source, "", f"{target.stem}.html" + (f"#{anchor}" if anchor else ""))

if problems:
    sys.exit("\n".join(problems))
print(f"check-book: {len(pages)} pages, {checked} links and anchors")
