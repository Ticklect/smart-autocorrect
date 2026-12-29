//! Evaluate only offline fixture files produced by tools/corpus.py.
use engine::Engine;
use std::{collections::BTreeMap, env, fs};

fn main() {
    let engine = Engine::new();
    let file = fs::read_to_string(env::args().nth(1).expect("fixture")).unwrap();
    let mut counts = BTreeMap::<&str, [usize; 3]>::new();
    let (mut words, mut pairs, mut prev, mut join) = (0, 0, 0, 0);
    let mut ends = BTreeMap::new();
    let mut sentence_id = 0;
    let noisy_chat = env::args().any(|s| s == "--chat");
    let detail = env::args().any(|s| s == "--detail");
    for line in file.lines() {
        let cols: Vec<_> = line.split_ascii_whitespace().collect();
        if cols[0] == "clean" {
            let sentence = &cols[2..];
            let mark = engine.sentence_end(sentence);
            sentence_id += 1;
            if detail {
                println!("END {sentence_id} {}", mark.unwrap_or('-'));
            }
            *ends.entry((cols[1], mark)).or_insert(0) += 1;
            words += sentence.len();
            for (i, &w) in sentence.iter().enumerate() {
                let before = i.checked_sub(1).map(|j| sentence[j]);
                let new = engine.correct(w, before);
                if let Some(ref s) = new {
                    if new != engine.correct(w, None) {
                        println!("CONTEXT {before:?} {w} -> {new:?}");
                    }
                    if detail {
                        println!("WORD {sentence_id} {w} {s}");
                    }
                }
                if i + 1 == sentence.len() {
                    continue;
                }
                pairs += 1;
                let next = sentence[i + 1];
                if let Some(s) = engine.correct_previous(before, w, next) {
                    prev += 1;
                    println!("PREV {} {w} {next} -> {s}", before.unwrap_or("^"));
                }
                if let Some(s) = engine.join(before, w, next) {
                    join += 1;
                    println!("JOIN {} {w} {next} -> {s}", before.unwrap_or("^"));
                }
            }
            continue;
        }
        let [kind, left, w, right, expected] = cols[..] else {
            panic!("invalid fixture")
        };
        let before = (left != "-").then_some(left);
        let mut record = |label, result: Option<String>| {
            let i = match result.as_deref() {
                Some(s) if s == expected => 0,
                Some(s) => {
                    println!("WRONG {label} {left} {w} {right} -> {s} wanted {expected}");
                    1
                }
                None => {
                    if detail && kind.starts_with("pair_") {
                        println!("SKIP {kind} {left} {w} {right}");
                    }
                    2
                }
            };
            counts.entry(label).or_default()[i] += 1;
        };
        let result = match kind {
            "typo" => {
                record("no_context", engine.correct(w, None));
                engine.correct(w, before)
            }
            "split" => engine.join(before, w, right),
            _ => engine.correct_previous(before, w, right),
        };
        record(kind, result);
    }
    println!("Clean {prev}/{words} changed, {join}/{pairs} joined. Endings {ends:?}");
    println!("Results correct/wrong/skipped {counts:?}");
    if !noisy_chat {
        // The independent GUM dev/test fixture has about 43k clean words.
        // Keep the same change-rate limits on this smaller verification set.
        let minimum = if env::args().any(|s| s == "--verify") {
            40_000
        } else {
            50_000
        };
        assert!(words >= minimum && prev * 10000 <= words && join * 20000 <= pairs);
    }
}
