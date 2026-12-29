//! Run with cargo test -p engine --release --lib evaluation -- --nocapture --test-threads=1
use super::Engine;
use std::hint::black_box;
use std::time::Instant;

const TYPOS: &str = include_str!("../../testdata/typos.tsv");
const KEEP: &str = include_str!("../../testdata/keep_words.txt");
const FREQ: &str = include_str!("../data/freq.txt");

fn score(engine: &Engine, label: &str) -> usize {
    let mut correct = 0;
    let mut distinct = std::collections::HashSet::new();
    let mut distinct_correct = 0;
    let mut wrong = Vec::new();
    let mut missed = Vec::new();
    let mut lengths = [super::slips::Stats::default(); 4];
    for (word, target) in TYPOS.lines().map(|line| line.split_once('\t').unwrap()) {
        let first = distinct.insert(word);
        let result = engine.correct(word, None);
        lengths[super::slips::length(target)].add(result.as_deref(), target);
        match result {
            Some(s) if s == target => {
                correct += 1;
                distinct_correct += usize::from(first);
            }
            Some(s) => wrong.push(format!("{word} -> {s} (expected {target})")),
            None => missed.push(word),
        }
    }
    println!(
        "{label}: {correct}/{} correct, {} wrong, {} skipped",
        TYPOS.lines().count(),
        wrong.len(),
        missed.len()
    );
    super::slips::report(lengths);
    println!("Distinct: {distinct_correct}/{}", distinct.len());
    println!(
        "Wrong: {}\nSkipped: {}",
        wrong.join(", "),
        missed.join(", ")
    );
    correct
}

#[test]
fn evaluate() {
    let engine = Engine::new();
    for (label, terms) in [
        ("chat", include_str!("../data/chat.txt")),
        ("tech", include_str!("../data/tech.txt")),
    ] {
        let total = terms.split_whitespace().count();
        let changed: Vec<_> = terms
            .split_whitespace()
            .filter_map(|w| engine.correct(w, None).map(|s| (w, s)))
            .collect();
        println!("Protected {label} {}/{total}", total - changed.len());
        assert!(changed.is_empty(), "{changed:?}");
    }
    let protected = KEEP
        .lines()
        .filter(|word| engine.correct(word, None).is_none())
        .count();
    println!("Protected {protected}/{}", KEEP.lines().count());
    assert_eq!(protected, KEEP.lines().count());
    let changes: Vec<_> = FREQ
        .lines()
        .take(10_000)
        .map(|l| l.split_once(' ').unwrap().0)
        .filter_map(|w| engine.correct(w, None).map(|s| format!("{w} -> {s}")))
        .collect();
    println!(
        "Top 10000 changes ({}): {}",
        changes.len(),
        changes.join(", ")
    );
    assert_eq!(
        changes,
        [
            "dont -> don't",
            "im -> I'm",
            "ofthe -> of the",
            "cant -> can't",
            "thats -> that's",
            "wont -> won't"
        ]
    );
    let tail: Vec<_> = FREQ
        .lines()
        .skip(10000)
        .map(|l| l.split_once(' ').unwrap().0)
        .filter_map(|w| engine.correct(w, None).map(|s| format!("{w}->{s}")))
        .collect();
    println!("Tail ({}): {}", tail.len(), tail.join(", "));
    let full = score(&engine, "Full");
    drop(engine);
    score(&Engine::from_list(""), "No typo data");
    assert_eq!(full, TYPOS.lines().count());
}

#[test]
#[ignore = "release benchmark"]
fn benchmark() {
    let start = Instant::now();
    let engine = Engine::new();
    println!("Startup: {:?}", start.elapsed());
    let common: Vec<_> = FREQ
        .lines()
        .take(10000)
        .map(|l| l.split_once(' ').unwrap().0)
        .collect();
    let typos: Vec<_> = TYPOS
        .lines()
        .map(|l| l.split_once('\t').unwrap().0)
        .collect();
    for (label, words) in [("common", &common), ("listed", &typos)] {
        let start = Instant::now();
        for _ in 0..100 {
            for word in words {
                black_box(engine.correct(black_box(word), None));
            }
        }
        println!(
            "{label} mean: {:?}",
            start.elapsed() / (words.len() * 100) as u32
        );
    }
    drop(engine);
    let matcher = Engine::from_list("");
    let mut samples = Vec::new();
    for _ in 0..10 {
        for word in &typos {
            let start = Instant::now();
            black_box(matcher.correct(black_box(word), None));
            samples.push(start.elapsed());
        }
    }
    samples.sort_unstable();
    println!(
        "Unlisted mean: {:?}, p50: {:?}, p95: {:?}, p99: {:?}, max: {:?}",
        samples.iter().sum::<std::time::Duration>() / samples.len() as u32,
        samples[samples.len() / 2],
        samples[samples.len() * 95 / 100],
        samples[samples.len() * 99 / 100],
        samples.last().unwrap()
    );
}
