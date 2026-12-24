#!/usr/bin/env python3
"""Writes the index of Omarchy's English manual that Makase searches.

    tools/manual-index.py <omarchy checkout> <version> > src/data/manual.tsv

One line for each part of a chapter: the page and its anchor, the chapter, the
heading, and the words under it. The words are there to be searched and are
not shown to anybody. A word that comes back is written up to three times.
"""
import collections
import re
import sys
from pathlib import Path

STOP = set(
    "a an and are as at be been but by can do does for from get go has have how i if in into is it its it's just like "
    "more most my no not of on one or our out so some than that the their them then there these they this those to too up "
    "us use used using very was we what when where which while who why will with you you'll you're you've your".split()
)


def anchor(heading):
    kept = re.sub(r"[^\w\s-]", "", heading.lower())
    return re.sub(r"\s+", "-", kept.strip())


def sections(text):
    """The heading and the body of each part, code blocks and all."""
    heading, body, code = None, [], False
    for line in text.splitlines():
        if line.lstrip().startswith("```"):
            code = not code
        match = None if code else re.match(r"(#{1,3}) (.+)", line)
        if match:
            if heading is not None:
                yield heading, " ".join(body)
            heading, body = match[2].strip().replace("`", ""), []
        else:
            body.append(line)
    if heading is not None:
        yield heading, " ".join(body)


def main():
    root = Path(sys.argv[1])
    version = sys.argv[2]
    print(f"# The words of the Omarchy {version} manual, by tools/manual-index.py.")
    print("# Copyright (c) David Heinemeier Hansson, under the MIT license in NOTICE.")
    for path in sorted((root / "manual").glob("[0-9]*.md")):
        slug = re.sub(r"^\d+-", "", path.stem)
        chapter = None
        for heading, body in sections(path.read_text()):
            first = chapter is None
            chapter = chapter or heading
            body = re.sub(r"\]\([^)]*\)", " ", body).lower().replace("wi-fi", "wifi")
            counts = collections.Counter(w for w in re.findall(r"[a-z0-9][a-z0-9'-]*", body) if w not in STOP and len(w) < 25)
            words = [w for w, n in counts.items() for _ in range(min(n, 3))]
            if len(words) < 5:
                continue
            print("\t".join([slug if first else f"{slug}#{anchor(heading)}", chapter, "" if first else heading, " ".join(words)]))


main()
