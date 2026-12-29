//! Standalone release size and timing probe. Uses only synthetic, fixed inputs.
use engine::Engine;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let start = Instant::now();
    let engine = Engine::new();
    println!("startup {:?}", start.elapsed());
    let cases = [
        ["came", "form", "the", "station"],
        ["i", "think", "its", "on"],
        ["i", "hav", "e", "time"],
        ["can", "you", "sene", "it"],
        ["when", "does", "it", "start"],
        ["please", "open", "the", "window"],
        ["the", "game", "runs", "smoothly"],
    ];
    for op in ["previous", "join", "end", "correct"] {
        let mut samples = Vec::new();
        for _ in 0..500 {
            for w in &cases {
                let w = black_box(w);
                let now = Instant::now();
                match op {
                    "previous" => {
                        black_box(engine.correct_previous(Some(w[0]), w[1], w[2]));
                    }
                    "join" => {
                        black_box(engine.join(Some(w[0]), w[1], w[2]));
                    }
                    "end" => {
                        black_box(engine.sentence_end(w));
                    }
                    _ => {
                        black_box(engine.correct(w[2], Some(w[1])));
                    }
                }
                samples.push(now.elapsed());
            }
        }
        samples.sort_unstable();
        println!(
            "{op} mean {:?}, p99 {:?}, max {:?}",
            samples.iter().sum::<std::time::Duration>() / samples.len() as u32,
            samples[samples.len() * 99 / 100],
            samples.last().unwrap()
        );
    }
}
