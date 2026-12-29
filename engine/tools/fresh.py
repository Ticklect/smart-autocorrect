"""Prepare local evaluation files only."""
from corpus import root, common, slips, mixups, neighbors, sentences
import json
import random
import re

# Omit previously inspected evaluation lines. No conversation straddles splits.
seen = {line[8:] for f in ('dev','test','books')
        for line in (root/(f+'.txt')).read_text('utf8').splitlines()
        if line.startswith('clean ')}
chats = list(json.loads((root/'chat.json').read_bytes()).values())
random.Random(82814).shuffle(chats)
for k, name in enumerate(('talk','fresh-chat')):
    with (root/(name+'.txt')).open('w',encoding='utf8') as out:
        for chat in chats[k::2]:
            # Ignore monologues and automated bursts of template sentences.
            if len(chat['messages']) < 2 or any(len(t)>10 for t in chat['messages']):
                continue
            for turn in chat['messages']:
                for message in turn:
                    # Use single, explicitly labelled sentences only.
                    text = message['text'].strip().replace('\u2019',"'").lower()
                    if not re.fullmatch("[a-z' ,]+[.?]",text):
                        continue
                    words = re.findall("[a-z]+(?:'[a-z]+)*",text)
                    key = ' '.join(words)
                    if len(words)>=2 and key not in seen:
                        print('clean',text[-1],key,file=out)
                        seen.add(key)

    # Separately plant missing apostrophes in attested contractions.
    with (root/(name+'-pairs.txt')).open('w',encoding='utf8') as out:
        for line in (root/(name+'.txt')).read_text('utf8').splitlines():
            words=line.split()[2:]
            for i, word in enumerate(words[:-1]):
                if word in ("it's","you're"):
                    print('pair_'+word,words[i-1] if i else '-',mixups[word][0],words[i+1],word,file=out)

# New prose test. Reserve separate sentences for planting slips.
prose = list(sentences('gum'))
random.Random(58802).shuffle(prose)
rng = random.Random(5142)
size = 0
short = ["form from","in on one","of or if","the then they","not now","to too","for fro"]
short = {w: sorted(set(g.split())-{w}) for g in short for w in g.split()}
with (root/'fresh-prose.txt').open('w',encoding='utf8') as out:
    for end, ws in prose:
        key=' '.join(ws)
        if key in seen:
            continue
        seen.add(key)
        if size<100000:
            print("clean", end if end in '.?' else '-', key, file=out)
            size += len(ws)
            continue
        for i, word in enumerate(ws[:-1]):
            left=ws[i-1] if i else '-'
            right=ws[i+1]
            if word in mixups and (word not in ('of','have') or left in ('could','should','would','might','must')):
                print("mix",left,rng.choice(mixups[word]),right,word,file=out)
            if word in ("its","it's","your","you're"):
                print('pair_'+word,left,mixups[word][0],right,word,file=out)
            if word in short and i:
                print('short',left,rng.choice(short[word]),right,word,file=out)
            if not i or len(word)<3 or not word.isalpha() or word not in common:
                continue
            if slips(word):
                wrong,kind=rng.choice(slips(word))
                print(kind,left,wrong,right,word,file=out)
            if len(word)>=4:
                pos=rng.randrange(len(word))
                wrong=word[:pos]+rng.choice(neighbors[word[pos]])+word[pos+1:]
                print('typo',left,wrong,'-',word,file=out)
                cut=rng.randrange(1,len(word))
                print('split',left,word[:cut],word[cut:],word,file=out)

# Separate verification of standalone matching. Use all clean sentences
# in GUM dev/test and plant one neighbour-key typo per eligible word.
rng = random.Random(413)
with (root/'verify.txt').open('w',encoding='utf8') as out:
    for part in ('gum-dev','gum-test'):
        for end, ws in sentences(part):
            key = ' '.join(ws)
            if key in seen:
                continue
            seen.add(key)
            print('clean',end if end in '.?' else '-',key,file=out)
            for i, word in enumerate(ws):
                if i and len(word)>=4 and word.isalpha() and word in common:
                    pos=rng.randrange(len(word))
                    wrong=word[:pos]+rng.choice(neighbors[word[pos]])+word[pos+1:]
                    print('typo',ws[i-1],wrong,'-',word,file=out)

# Tuning-only paired homophone and function-word check on prior EWT data.
rng = random.Random(384)
with (root/'short.txt').open('w',encoding='utf8') as out:
    for part in ('dev','test'):
        for row in (root/(part+'.txt')).read_text('utf8').splitlines():
            if not row.startswith('clean '):
                continue
            words = row.split()[2:]
            for i, word in enumerate(words[:-1]):
                left = words[i-1] if i else '-'
                if word in short and i:
                    print('s_'+word,left,rng.choice(short[word]),words[i+1],word,file=out)
                if word in ("its","it's","your","you're"):
                    print('p_'+word,left,mixups[word][0],words[i+1],word,file=out)

