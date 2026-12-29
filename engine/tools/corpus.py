"""Prepare independent test fixtures from UD English EWT r2.18.
Arguments: directory holding files named train, dev and test (unmodified
en_ewt-ud-*.conllu downloads). Output stays there and is never embedded.
"""
from pathlib import Path
import re
import random
import sys
from functools import cache

root = Path(sys.argv[1])
data = Path(__file__).resolve().parents[1] / 'data'
groups = ["its it's", "your you're", "there their they're", "then than", "to too",
          "were we're", "lose loose", "of have"]
mixups = {w: sorted(set(g.split()) - {w}) for g in groups for w in g.split()}
stems = {w.split('/')[0] for w in (data/'en_US.dic').read_text('utf8').splitlines()[1:]}
common = {s.split()[0] for s in (data/'freq.txt').read_text('utf8').splitlines()[:20000]} & stems
neighbors = dict(zip('abcdefghijklmnopqrstuvwxyz',
    'qwsz vghn xdfv ersfxc wrsd rtdgcv tyfhvb yugjbn uojk uihknm iojlm opk njk bhjm ipkl ol wa etdf weadzx ryfg yihj cfgb qeas zsdc tugh asx'.split()))

@cache
def slips(w):
    result = {}
    for k, c in enumerate(w):
        p, s = w[:k], w[k+1:]
        if s:
            result[p+s[0]+c+s[1:]] = "swap"
        for key in neighbors[c]:
            result[p+key+s] = "near"
        result[p+s] = "missing"
    for k in range(len(w)+1):
        for key in neighbors:
            result[w[:k]+key+w[k:]] = "extra"
    return [(v,t) for v,t in result.items() if v != w and v in common and len(v)>=3]

def sentences(part):
    blocks = (root / part).read_text('utf8').split('\n\n')
    for block in blocks:
        if any(mark in block for mark in ['Typo=Yes','Foreign=Yes','goeswith','CorrectForm=','http://','https://']):
            continue
        match = re.search(r'# text = (.+)',block)
        if match:
            text = match[1].replace('\u2019',"'").strip()
            words = re.findall("[a-z]+(?:'[a-z]+)*",text.lower())
            if len(words) >= 2:
                yield text[-1], words

seen = set()
def unique(part):
    for end, words in sentences(part):
        key = ' '.join(words)
        if key not in seen:
            seen.add(key)
            yield end, words

if __name__ == '__main__':
    clean = list(unique("train"))
    random.Random(56740).shuffle(clean)
    for index, part in enumerate(['dev','test']):
        rng = random.Random(41050+index)
        with (root / (part+'.txt')).open('w', encoding='utf8') as out:
            for end, words in clean[index::2]:
                print('clean', end if end in '.?' else '-', *words, file=out)
            for _, words in unique(part):
                for i, w in enumerate(words):
                    left = words[i-1] if i else '-'
                    if i and len(w) >= 4 and w.isalpha() and w in common:
                        pos = rng.randrange(len(w))
                        key = rng.choice(neighbors[w[pos]])
                        print('typo',left,w[:pos]+key+w[pos+1:],'-',w,file=out)
                        cut = rng.randrange(1,len(w))
                        print('split',left,w[:cut],w[cut:],w,file=out)
                    if i+1 == len(words):
                        continue
                    right = words[i+1]
                    if w in mixups and (w not in ('of','have') or left in ['could','should','would','might','must']):
                        print('mix',left,rng.choice(mixups[w]),right,w,file=out)
                    if i and len(w)>=3 and w.isalpha() and w in common and slips(w):
                        wrong, kind = rng.choice(slips(w))
                        print(kind,left,wrong,right,w,file=out)

    # Optional additional safety set of copyedited public-domain prose. Strip
    # headers and split on sentence punctuation, retaining dialogue and names.
    books = [root/'pg11.txt', root/'pg55.txt']
    if all(book.exists() for book in books):
        with (root/'books.txt').open('w', encoding='utf8') as out:
            for book in books:
                body = book.read_text('utf8').split('*** START OF')[1].split('***',1)[1].split('*** END OF')[0]
                for text, end in re.findall(r'([^.!?]+)([.!?]+)', body):
                    words = re.findall("[a-z]+(?:'[a-z]+)*", text.lower())
                    if words:
                        print("clean", end[0] if end[0] in ".?" else "-", *words, file=out)
