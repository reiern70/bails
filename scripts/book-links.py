#!/usr/bin/env python3
"""mdBook's preprocessor for the guide (book.toml): what a page links to outside docs/, or a folder of it, is not in the
book, so the link leads to the file on GitHub. The pages keep their relative links, which work there as they are. A
link to a file that does not exist fails the build."""

import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
GITHUB = "https://github.com/reiern70/bails"
# `[text](path#anchor)`, and `[text]: path#anchor` on a line of its own.
LINK = re.compile(r"((?:(?<=\])\(|^\[[^\]]+\]:\s+))(?![a-z]+:|#)([^)\s#]+)(#[^)\s]*)?(?=\)|\s*$)")

missing = []


def rewrite(page):
    """The text of `page` with its links to the repository's files made links to GitHub, but in its blocks of code."""

    def link(match):
        before, path, anchor = match[1], match[2], match[3] or ""
        target = (DOCS / page["path"]).parent.joinpath(path).resolve()
        if not target.exists() or not target.is_relative_to(ROOT):
            missing.append(f"docs/{page['path']}: {path} does not exist")
        elif target.is_dir() or not target.is_relative_to(DOCS):
            kind = "tree" if target.is_dir() else "blob"
            return f"{before}{GITHUB}/{kind}/main/{target.relative_to(ROOT).as_posix()}{anchor}"
        elif target == DOCS / "README.md":
            return f"{before}index.md{anchor}"  # mdBook makes it index.html, but not the links to it.
        return match[0]

    lines, fence = [], None
    for line in page["content"].split("\n"):
        mark = re.match(r"\s*(`{3,}|~{3,})", line)
        if fence is None and mark:
            fence = mark[1]
        elif fence is not None:
            if mark and line.strip().startswith(fence) and not line.strip().strip(fence[0]):
                fence = None
        else:
            line = LINK.sub(link, line)
        lines.append(line)
    return "\n".join(lines)


def walk(items):
    for item in items:
        if isinstance(item, dict) and "Chapter" in item:
            chapter = item["Chapter"]
            if chapter["path"]:
                # mdBook has made README.md the index by now.
                chapter["content"] = rewrite({**chapter, "path": chapter["source_path"]})
            walk(chapter["sub_items"])


if sys.argv[1:2] == ["supports"]:
    sys.exit(0)
_context, book = json.load(sys.stdin)
walk(book.get("items") or book.get("sections"))
if missing:
    sys.exit("\n".join(missing))
json.dump(book, sys.stdout)
