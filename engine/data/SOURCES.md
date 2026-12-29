# Engine data

The two dictionaries and the subtitle list below matched the linked upstream files byte for
byte after CRLF to LF conversion on 2026-12-29. The hashes are SHA-256 of
the LF versions. The build and runtime need no network access.

## American dictionary

[en_US.dic](https://github.com/LibreOffice/dictionaries/blob/master/en/en_US.dic)
comes from SCOWL 2020.12.07. The
[US dictionary notice](https://github.com/LibreOffice/dictionaries/blob/master/en/README_en_US.txt)
gives the SCOWL permissive licence and the source-specific credits and terms,
including Ispell. The collective work is copyright 2000–2018 Kevin Atkinson.
It permits copying, changing, distributing and selling the lists with notices.
Retain the copyright in copies and include the complete copyright, permission
and component notices from the linked file with distribution documentation.
The separate affix file is not used here.

`f0b1a234bd178bdd01875b2a392a9647f888b8fe879f79c52aae62c2759b3647`

## British dictionary

[en_GB.dic](https://github.com/LibreOffice/dictionaries/blob/master/en/en_GB.dic)
is covered by the GNU LGPL according to the
[British dictionary notice](https://github.com/LibreOffice/dictionaries/blob/master/en/README_en_GB.txt).
It credits Kevin Atkinson, David Bartlett, Brian Kelk, Andrew Brown and
Marco A.G.Pinto. Its history records the addition of an LGPL v3 text to the
extension in 2019. The wordlist grant itself does not specify a version.
Do not infer a version-only restriction from the changelog.
Review the LGPL requirements for the embedded, transformed data before
redistributing binaries. The original dictionary and the Rust build script
in this repository supply the input and transformation.

`04e90f34f5263bf26780e9c4a442e9ad16584e227af49ddd1b3b21b01df5b29c`

## Subtitle frequencies

`freq.txt` is Hermit Dave’s
[FrequencyWords English 50k list](https://github.com/hermitdave/FrequencyWords/blob/master/content/2018/en/en_50k.txt),
generated from [OpenSubtitles 2018](https://opus.nlpl.eu/OpenSubtitles2018.php).
The [project licence statement](https://github.com/hermitdave/FrequencyWords#license)
assigns [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) to
the content. MIT covers the generator code. The file has been renamed.
The engine filters entries and converts counts to ranking weights. Retain
attribution, a licence link and a description of changes, and apply the
share-alike terms to adaptations of the list when shared.

`5351ff405b1126ef555791dd4d9798a48e3e9a501a9fc481a9da957752cfb458`

## Typo list

Each typo and correction in `typos.tsv` also appears in at least one of:

- the [codespell dictionary](https://github.com/codespell-project/codespell/blob/main/codespell_lib/data/dictionary.txt),
  a derivative of English Wikipedia, under
  [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/)
- Wikipedia's [list of common misspellings for machines](https://en.wikipedia.org/wiki/Wikipedia:Lists_of_common_misspellings/For_machines),
  by its contributors, under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)

Both were downloaded on 2026-12-29. The list is a selection: entries that are
real words were left out, and where a source offers several corrections one was
chosen. About 30 lines were added by hand, for missing apostrophes and for the
capitals of days and months. `typos.tsv` is shared under CC BY-SA 4.0. The
test list `testdata/typos.tsv` is a sample of it.

## Hand-written lists

The chat and tech lists, common phrase rules and test keyboard layout are
hand-written for this project.
Build-time dictionary processing includes lowercasing, extracting preferred
capitalisation, merging duplicate forms and generating regular inflections.

## Context counts

[vocabulary](vocab.tsv) and [pair counts](pairs.bin) are aggregate statistics
from 2,044,157 English sentences contributed by the
[Tatoeba community](https://tatoeba.org/en/downloads), downloaded from the
[English export](https://downloads.tatoeba.org/exports/per_language/eng/eng_sentences.tsv.bz2)
dated 2026-12-26 under [CC BY 2.0 France](https://creativecommons.org/licenses/by/2.0/fr/).
The SHA-256 of that archive was
`97eeb4cdb9ea60c4c90501fbf50b39896e2effa99bf44690da876e5b74f83ebf`.
The archive changes regularly. Run `python engine/tools/pairs.py ARCHIVE`
to regenerate. The script lowercases words, normalises apostrophes, counts
sentence starts and immediate neighbours, omits rare terms and singleton
pairs, and caps pair counts at 65,535. No sentences are embedded.

For evaluation only, use the [Universal Dependencies English Web Treebank
r2.18](https://github.com/UniversalDependencies/UD_English-EWT/tree/r2.18)
under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
See the [authors and copyright notices](https://github.com/UniversalDependencies/UD_English-EWT/blob/r2.18/README.md).
Neither the corpus nor the generated evaluation sentences ship in the engine.

The vocabulary index also stores IDs of frequent neighbours at one edit
(insertion, deletion, adjacent transposition or QWERTY neighbour substitution).
These are computed by the same script.

Additional evaluation uses two works marked public domain in the USA by
Project Gutenberg, [Alice's Adventures in Wonderland](https://www.gutenberg.org/ebooks/11)
and [The Wonderful Wizard of Oz](https://www.gutenberg.org/ebooks/55).
See the [GITenberg Alice](https://github.com/GITenberg/Alice-s-Adventures-in-Wonderland_11/blob/master/11.txt)
and [GITenberg Oz](https://github.com/GITenberg/The-Wonderful-Wizard-of-Oz_55/blob/master/55.txt)
mirrors for the exact text versions used. These texts are not bundled.
The 110 chat lines in the test fixture are original examples.

## Additional offline evaluation only

The [BYU Chit-Chat Challenge](https://github.com/BYU-PCCL/chitchat-dataset)
dataset is published under the repository's MIT licence. The chat evaluation
uses single sentences with explicit terminal punctuation and removes
duplicates, single-turn conversations and bulk message bursts.

[UD English GUM r2.18](https://github.com/UniversalDependencies/UD_English-GUM/tree/r2.18)
is used for local evaluation under CC BY-NC-SA 4.0. See the
[treebank credits and source-specific terms](https://github.com/UniversalDependencies/UD_English-GUM/blob/r2.18/README.md).
No evaluation corpus, sentences or fitted statistics are embedded or required
by the library. Do not bundle evaluation downloads with the application.
