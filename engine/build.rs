//! Expand a conservative subset of shared Hunspell flags once, at build time.
//! These forms only protect input. They need not all be correction targets.
use std::collections::BTreeSet;
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=data");
    let mut words = BTreeSet::new();
    let mut inferred = BTreeSet::new();
    let mut proper = BTreeSet::new();
    let mut common = BTreeSet::new();
    for dict in ["data/en_US.dic", "data/en_GB.dic"] {
        for line in fs::read_to_string(dict).unwrap().lines().skip(1) {
            let (stem, flags) = line.split_once('/').unwrap_or((line, ""));
            if !stem.bytes().all(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            words.insert(stem.to_ascii_lowercase());
            if stem.as_bytes().first().is_some_and(u8::is_ascii_uppercase) {
                proper.insert(stem.to_owned());
            } else {
                common.insert(stem.to_owned());
            }
            if stem.len() < 3 || !stem.bytes().all(|c| c.is_ascii_lowercase()) {
                continue;
            }
            forms(&mut inferred, stem, flags);
            // Prefixes can combine with regular suffixes (renaming, reused).
            for (flag, prefix) in [('A', "re"), ('U', "un")] {
                if flags.contains(flag) {
                    forms(&mut inferred, &format!("{prefix}{stem}"), flags);
                }
            }
            if stem.len() > 5 && (stem.ends_with("ize") || stem.ends_with("ization")) {
                let (base, ending) = stem.rsplit_once("iz").unwrap();
                forms(&mut inferred, &format!("{base}is{ending}"), flags);
            }
        }
    }
    for file in ["data/chat.txt", "data/tech.txt"] {
        words.extend(
            fs::read_to_string(file)
                .unwrap()
                .split_whitespace()
                .map(str::to_ascii_lowercase),
        );
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // Preserve initial capitals only for unambiguous proper nouns (London,
    // English). "March" and "march" must not force one another's casing.
    proper.retain(|s| !common.contains(&s.to_ascii_lowercase()));
    fs::write(
        out.join("common.txt"),
        common
            .into_iter()
            .filter(|w| w.len() >= 7)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    fs::write(
        out.join("proper.txt"),
        proper.into_iter().collect::<Vec<_>>().join("\n"),
    )
    .unwrap();
    inferred.retain(|word| !words.contains(word));
    fs::write(
        out.join("forms.txt"),
        inferred.into_iter().collect::<Vec<_>>().join("\n"),
    )
    .unwrap();
    fs::write(
        out.join("known.txt"),
        words.into_iter().collect::<Vec<_>>().join("\n"),
    )
    .unwrap();
}

fn forms(words: &mut BTreeSet<String>, stem: &str, flags: &str) {
    words.insert(stem.to_owned());
    let consonant_y = stem
        .strip_suffix('y')
        .filter(|s| !s.ends_with(['a', 'e', 'i', 'o', 'u']));
    if flags.contains('S') {
        let plural = if let Some(base) = consonant_y {
            format!("{base}ies")
        } else if stem.ends_with(['s', 'x', 'z']) || stem.ends_with("sh") || stem.ends_with("ch") {
            format!("{stem}es")
        } else {
            format!("{stem}s")
        };
        words.insert(plural);
    }
    if flags.contains('D') {
        let past = if let Some(base) = consonant_y {
            format!("{base}ied")
        } else if stem.ends_with('e') {
            format!("{stem}d")
        } else {
            format!("{stem}ed")
        };
        words.insert(past);
    }
    if flags.contains('G') {
        let base = if stem.ends_with("ee") {
            stem
        } else {
            stem.strip_suffix('e').unwrap_or(stem)
        };
        words.insert(format!("{base}ing"));
    }
    if flags.contains('B') {
        let base = if stem.ends_with("ce") || stem.ends_with("ge") {
            stem
        } else {
            stem.strip_suffix('e').unwrap_or(stem)
        };
        words.insert(format!("{base}able"));
    }
    if flags.contains('Y') {
        words.insert(if let Some(base) = consonant_y {
            format!("{base}ily")
        } else {
            format!("{stem}ly")
        });
    }
    // UK spelling commonly doubles a final l before a vowel (travelling).
    if stem.ends_with('l') && !stem.ends_with("ll") {
        if flags.contains('G') {
            words.insert(format!("{stem}ling"));
        }
        if flags.contains('D') {
            words.insert(format!("{stem}led"));
        }
    }
}
