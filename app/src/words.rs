//! The engine, and a stand-in with made-up words for tests.
use crate::punctuation::Words;

pub struct Real(pub engine::Engine);

impl Words for Real {
    fn correct(&self, word: &str, prev: Option<&str>) -> Option<String> {
        self.0.correct(word, prev)
    }
    fn correct_previous(&self, before: Option<&str>, word: &str, next: &str) -> Option<String> {
        self.0.correct_previous(before, word, next)
    }
    fn join(&self, before: Option<&str>, first: &str, second: &str) -> Option<String> {
        self.0.join(before, first, second)
    }
    fn sentence_end(&self, words: &[&str]) -> Option<char> {
        self.0.sentence_end(words)
    }
}

/// Fixed answers, so tests do not depend on the word lists. Used by the unit tests and the live test.
pub struct StandIn;

const TYPOS: &[(&str, &str)] = &[
    ("helq", "hello"), ("worqq", "world"), ("dontq", "don't"), ("qqlot", "a lot"), ("iwant", "I want"), ("iknow", "I know"), ("definately", "definitely"),
    ("seperate", "separate"), ("thier", "their"), ("becuase", "because"), ("havq", "have"), ("teh", "the"),
];

impl Words for StandIn {
    fn correct(&self, word: &str, _: Option<&str>) -> Option<String> {
        let to = TYPOS.iter().find(|(from, _)| *from == word.to_lowercase())?.1;
        let capital = word.starts_with(char::is_uppercase);
        Some(if capital { to[..1].to_uppercase() + &to[1..] } else { to.to_string() })
    }
    fn correct_previous(&self, _: Option<&str>, word: &str, next: &str) -> Option<String> {
        Some(match (word.to_lowercase().as_str(), next.to_lowercase().as_str()) {
            ("its", "a" | "the" | "hello") => "it's",
            ("form", "you" | "the") => "from",
            ("the", "world") => "this", // must never be used on a "the" that came from "teh"
            _ => return None,
        }
        .to_string())
    }
    fn join(&self, _: Option<&str>, first: &str, second: &str) -> Option<String> {
        Some(match (first.to_lowercase().as_str(), second.to_lowercase().as_str()) {
            ("hav" | "havq", "e") => "have",
            ("th", "ese") => "these",
            ("the", "se") => "these",
            _ => return None,
        }
        .to_string())
    }
    fn sentence_end(&self, words: &[&str]) -> Option<char> {
        match words {
            [first, _, _, ..] if first.eq_ignore_ascii_case("are") => Some('?'),
            [_, _, _, _, ..] => Some('.'),
            _ => None,
        }
    }
}
