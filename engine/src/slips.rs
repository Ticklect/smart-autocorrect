//! Independent keyboard benchmark. Run the ignored tests separately with
//! cargo test --release -p engine --lib slips::tuning -- --ignored --nocapture
//! Substitute slips::held_out for a final check after tuning.
use super::Engine;
use std::collections::HashSet;
use std::fmt;

struct Rng(u64);
impl Rng {
    fn draw(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

// Independent of the matcher's distance function, ordered a-z.
const NEIGHBOURS: [&str; 26] = [
    "qwsz", "vghn", "xdfv", "ersfxc", "wrsd", "rtdgcv", "tyfhvb", "yugjbn", "uojk", "uihknm",
    "iojlm", "opk", "njk", "bhjm", "ipkl", "ol", "wa", "etdf", "weadzx", "ryfg", "yihj", "cfgb",
    "qeas", "zsdc", "tugh", "asx",
];

fn slip(word: &str, kind: usize, rng: &mut Rng) -> String {
    let mut w = word.as_bytes().to_vec();
    let mut pos = rng.draw(w.len());
    let keys = NEIGHBOURS[(w[pos] - b'a') as usize].as_bytes();
    match kind {
        0 => w[pos] = keys[rng.draw(keys.len())],
        1 => {
            while pos + 1 == w.len() || w[pos] == w[pos + 1] {
                pos = rng.draw(w.len());
            }
            w.swap(pos, pos + 1);
        }
        2 => w.insert(pos, w[pos]),
        3 => {
            w.remove(pos);
        }
        _ => {
            let extra = if rng.draw(2) == 0 {
                keys[rng.draw(keys.len())]
            } else {
                b'a' + rng.draw(26) as u8
            };
            w.insert(pos + rng.draw(2), extra);
        }
    }
    String::from_utf8(w).unwrap()
}

#[derive(Default, Copy, Clone)]
pub(super) struct Stats {
    correct: usize,
    wrong: usize,
    skipped: usize,
}

impl Stats {
    pub(super) fn add(&mut self, result: Option<&str>, expected: &str) {
        match result {
            Some(s) if s == expected => self.correct += 1,
            Some(_) => self.wrong += 1,
            None => self.skipped += 1,
        }
    }
}

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.correct, self.wrong, self.skipped)
    }
}

pub(super) fn length(word: &str) -> usize {
    match word.len() {
        ..=4 => 0,
        5..=6 => 1,
        7..=8 => 2,
        _ => 3,
    }
}

pub(super) fn report(stats: [Stats; 4]) {
    println!(
        "By intended length <=4 {}, 5-6 {}, 7-8 {}, 9+ {}",
        stats[0], stats[1], stats[2], stats[3]
    );
}

fn run(held_out: bool) {
    // Split by source word before altering it. Keep real-word collisions,
    // ambiguous inputs and repeated slips in the denominator.
    let mut split = Rng(0x4d86_cb19_352b_89ef);
    let mut rng = Rng(if held_out {
        0x3914_fc62_79ae_569b
    } else {
        0x9307_6ec5_e189_02d1
    });
    let names: HashSet<_> = include_str!(concat!(env!("OUT_DIR"), "/proper.txt"))
        .lines()
        .map(str::to_ascii_lowercase)
        .collect();
    let engine = Engine::from_list("");
    let mut total = Stats::default();
    let mut by_length = [Stats::default(); 4];
    let mut by_kind = [Stats::default(); 5];
    let mut errors = Vec::new();
    for line in include_str!("../data/freq.txt").lines().take(10000) {
        let word = line.split_once(' ').unwrap().0;
        if word.len() < 3
            || !word.bytes().all(|b| b.is_ascii_lowercase())
            || names.contains(word)
            || !word.as_bytes().windows(2).any(|p| p[0] != p[1])
            || (split.draw(2) == 1) != held_out
        {
            continue;
        }
        for (kind, stats) in by_kind.iter_mut().enumerate() {
            let input = slip(word, kind, &mut rng);
            let result = engine.correct(&input, None);
            total.add(result.as_deref(), word);
            by_length[length(word)].add(result.as_deref(), word);
            stats.add(result.as_deref(), word);
            if let Some(wrong) = result.filter(|s| s != word) {
                errors.push(format!("{input}->{wrong}({word})"));
            }
        }
    }
    println!("Correct/wrong/skipped {total}");
    report(by_length);
    for (label, stats) in ["nearby", "swap", "double", "missing", "extra"]
        .iter()
        .zip(by_kind)
    {
        println!("{label} {stats}");
    }
    println!("Wrong: {}", errors.join(", "));
}

#[test]
#[ignore = "independent development split"]
fn tuning() {
    run(false)
}

#[test]
#[ignore = "reserve for final evaluation"]
fn held_out() {
    run(true)
}
