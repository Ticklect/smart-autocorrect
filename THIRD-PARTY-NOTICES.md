# Word data and its licences

The code is under the [MIT licence](LICENSE). The word data is not: these files, and their contents built into the program, keep their own licences.

| Data | From | Licence |
|---|---|---|
| `engine/data/en_US.dic` | SCOWL by Kevin Atkinson, through LibreOffice | [Permissive, with notices](licenses/en_US-dictionary.txt) |
| `engine/data/en_GB.dic` | Kevin Atkinson, David Bartlett, Brian Kelk, Andrew Brown and Marco A.G.Pinto, through LibreOffice | [LGPL](licenses/LGPL-2.1.txt), [credits](licenses/en_GB-dictionary.txt) |
| `engine/data/freq.txt` | [FrequencyWords](https://github.com/hermitdave/FrequencyWords) by Hermit Dave, from OpenSubtitles 2018 | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) |
| `engine/data/typos.tsv`, `testdata/typos.tsv` | [codespell](https://github.com/codespell-project/codespell) and [Wikipedia](https://en.wikipedia.org/wiki/Wikipedia:Lists_of_common_misspellings/For_machines) contributors, selected and extended | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), including material under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) |
| `engine/data/vocab.tsv`, `engine/data/pairs.bin` | Word counts from [Tatoeba](https://tatoeba.org) sentences | [CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/) |

The build script turns these files into the lookup tables inside the program. All the files and the script are in this repository, so anyone can change the data and build the program again. [SOURCES.md](engine/data/SOURCES.md) has the details and what was changed.

The program also uses the [windows](https://github.com/microsoft/windows-rs) crates by Microsoft, under MIT or Apache-2.0.

The video in `assets/promo.mp4` uses ["Everyday (Original Mix)"](https://www.jamendo.com/track/1674217) by Spencer Newton, under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). It was shortened and mixed with sound effects.
