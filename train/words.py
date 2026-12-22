"""Writes src/words.txt, the words Makase's typo repair knows.

    python3 train/words.py union.jsonl [more.jsonl ...] > src/words.txt

A line is one word of five letters or more that the training requests use at
least 40 times. A `*` in front marks one that may be put in place of another
word: every one of them except the slips and invented names below. See `src/request.rs`.
"""

import collections
import json
import re
import sys

KNOWN = 40
# Typing slips the training requests carry on purpose, and names made up for
# them. The model reads them as they are, and nothing is corrected into one.
SLIPS = set(
    """actvate aditional assing autostaat autostert autstart backgroud backlighting backround bakcground bakground
    batery betwen brighness brightdesk brigthness browsh chage chagne chenge chnage chnge clipbord
    cobaltline defualt delet desktip desktob devlopment diable disbale disble driftlog enalbe enble euandeas
    fernwood ffffff fullscren graphbook gridnote harborview hipsterusername hollowbrook increse instal
    instlal intsall jaxonwright keybaord keybing keyboarrd keybord keycombo keyding lanch latam lauch
    launche launchnch launnch layour layput leaunch milkmatcha minites mintues minuts minutse monoo monoooki
    monospcae monospce monsoace nimbusdesk oakmail oldjobobo oopen opacty opcaity panle paperhill
    perfektnacht pinecrest plumtree profle reamp remapp remep remider remindr remmap remov rempa remve
    remvoe roadmapr rosen rospine sapce scren shorcut shortcur shortcurt shortut shourtcut shrotcut
    solalized somethign spead sploosh swich swtich sytem tallyboard temrinal theem theeme themme tidepool
    togle tuchpad uninstal unistall volum volumn wickerpost widht widnow wirless zentime""".split()
)
# Real words that are one swap away from one of those. The training requests
# do not use them, and a reminder or a file name might.
REAL = """ample arise barley caliber cation froward greta hurst louts marco minuet minuets nitro outre pairs pervious
          potion quite sliver spilt suing tilde toady tried veery""".split()


def table(counts):
    words = {word: n for word, n in counts.items() if len(word) >= 5 and n >= KNOWN}
    lines = {word: word if word in SLIPS else "*" + word for word in words}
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
