"""Writes src/words.txt, the words Makase's typo repair knows.

    python3 train/words.py union.jsonl [more.jsonl ...] > src/words.txt

A line is one word of five letters or more that the training requests use at
least 40 times. A `*` in front marks one they use 300 times or more, and only
those are ever put in place of another word. See `src/request.rs`.
"""

import collections
import json
import re
import sys

KNOWN, COMMON = 40, 300
# Typing slips the training requests carry on purpose. The model reads them
# as they are, and nothing is corrected into one.
SLIPS = {"autstart", "chnage", "instal", "keybaord", "lauch", "remider", "rempa", "sytem"}
# Real words that are one swap away from a common one. The training requests
# do not use them, and a reminder or a file name might.
REAL = """ample arise caliber cation froward louts minuet minuets nitro outre pairs pervious potion spilt suing tried
          veery""".split()


def table(counts):
    words = {word: n for word, n in counts.items() if len(word) >= 5 and n >= KNOWN}
    lines = {word: "*" + word if n >= COMMON and word not in SLIPS else word for word, n in words.items()}
    for word in REAL:
        lines.setdefault(word, word)
    return [lines[word] for word in sorted(lines)]


def main():
    counts = collections.Counter()
    for file in sys.argv[1:]:
        with open(file) as rows:
            for line in rows:
                counts.update(re.findall(r"[a-z]+", json.loads(line)["request"].lower()))
    print("\n".join(table(counts)))


if __name__ == "__main__":
    main()
