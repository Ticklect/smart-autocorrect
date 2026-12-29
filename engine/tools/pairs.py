"""One-off offline preparation. Pass the downloaded Tatoeba English .tsv.bz2."""
import bz2
from collections import Counter
from itertools import pairwise
from pathlib import Path
import re
import struct
import sys

root = Path(__file__).resolve().parents[1] / "data"
tokens = re.compile("[a-z]+(?:'[a-z]+)*|[^a-z ]")
counts, pairs = Counter(), Counter()
with bz2.open(sys.argv[1], "rt", encoding="utf8") as sentences:
    for line in sentences:
        text = line.rstrip().split("\t", 2)[2].replace("\u2019", "'").lower()
        words = ["^", *tokens.findall(text)]
        counts.update(words)
        pairs.update(pairwise(words))

vocab = [w for w, n in counts.most_common()
         if n >= 15 and (w == "^" or w[0].isalpha()) and w.isascii()]
assert len(vocab) < 65535
ids = {word: i for i, word in enumerate(vocab)}
rows = [[] for _ in vocab]
for (a, b), n in pairs.items():
    if a in ids and b in ids and n >= 2:
        rows[ids[a]].append((ids[b], min(n, 65535)))

# Precompute possible real-word slips without storing the source text.
keys = "qwertyuiop asdfghjkl zxcvbnm".split()
pos = {c: (4 * x + offset, y) for y, (row, offset) in enumerate(zip(keys, [0,1,3]))
       for x, c in enumerate(row)}
neighbors = {a: [b for b, (x2, y2) in pos.items()
                 if a != b and abs(y-y2) <= 1 and abs(x-x2) <= 4]
             for a, (x, y) in pos.items()}
edges = [set() for _ in vocab]
for i, word in enumerate(vocab):
    if not word.isalpha():
        continue
    for p, c in enumerate(word):
        prefix, suffix = word[:p], word[p+1:]
        candidates = [prefix + suffix, *(prefix + k + suffix for k in neighbors[c])]
        if suffix:
            candidates.append(prefix + suffix[0] + c + suffix[1:])
        for candidate in candidates:
            if candidate in ids and candidate != word:
                j = ids[candidate]
                edges[i].add(j)
                edges[j].add(i)

with (root / "pairs.bin").open("wb") as out, (root / "vocab.tsv").open("w", newline="\n") as index:
    for word, row in zip(vocab, rows):
        alternatives = sorted(j for j in edges[ids[word]] if counts[vocab[j]] >= 100)
        print(word, counts[word], out.tell(), len(row), *alternatives, sep="\t", file=index)
        for target, count in sorted(row):
            out.write(struct.pack("<HH", target, count))
print(counts["^"], "sentences,", len(ids), "words,", sum(map(len, rows)), "pairs")
