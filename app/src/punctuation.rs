//! Pure text rules: given the text before the caret and the key about to be typed, what should that text be?
//! No Windows code here.
use std::collections::HashSet;

/// Which rules are switched on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub typos: bool,
    /// Look again at the word before: "its a" -> "it's a".
    pub real_words: bool,
    /// "hav e" -> "have".
    pub join: bool,
    pub capitals: bool,
    pub capital_i: bool,
    pub double_space: bool,
    pub stray_space: bool,
    pub enter_full_stop: bool,
    /// Tab finishes a word. Off in terminals and code editors, where Tab completes a half-typed word.
    pub tab_finishes: bool,
    /// Enter finishes a word. Off where Enter may accept a suggestion instead.
    pub enter_finishes: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self { typos: true, real_words: true, join: true, capitals: true, capital_i: true, double_space: true, stray_space: true, enter_full_stop: false, tab_finishes: true, enter_finishes: true }
    }
}

impl Rules {
    pub fn only_typos(self) -> Self {
        Self { typos: self.typos, real_words: false, join: false, capitals: false, capital_i: false, double_space: false, stray_space: false, enter_full_stop: false, tab_finishes: false, enter_finishes: false }
    }
}

/// What is known about the spot just before the tracked text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    /// Anything could be there, so a word touching the start may be only part of a word.
    Unknown,
    /// A space or similar, so the first tracked word is a whole word.
    Boundary,
    /// The start of a line (Enter was pressed).
    Line,
}

/// The key that is about to be typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Char(char),
    Enter,
    Tab,
}

/// Decides which words are wrong. The real one is the engine; tests use stand-ins.
pub trait Words {
    fn correct(&self, word: &str, prev: Option<&str>) -> Option<String>;
    fn correct_previous(&self, _before: Option<&str>, _word: &str, _next: &str) -> Option<String> {
        None
    }
    fn join(&self, _before: Option<&str>, _first: &str, _second: &str) -> Option<String> {
        None
    }
    fn sentence_end(&self, _words: &[&str]) -> Option<char> {
        None
    }
}

impl<F: Fn(&str, Option<&str>) -> Option<String>> Words for F {
    fn correct(&self, word: &str, prev: Option<&str>) -> Option<String> {
        self(word, prev)
    }
}

/// The text before the caret and what is known about it. Positions are byte offsets in `text`.
pub struct Line<'a> {
    pub text: &'a str,
    pub start: Start,
    /// Nothing comes before `text` on its line.
    pub whole: bool,
    /// Has all text from here to there been seen in the box that has the focus?
    pub reach: &'a dyn Fn(usize, usize) -> bool,
    /// If the word at this place was already changed: what was typed.
    pub changed: &'a dyn Fn(usize) -> Option<String>,
}

pub struct Choices<'a> {
    pub rules: &'a Rules,
    pub words: &'a dyn Words,
    /// Words (and "from -> to" pairs) that must stay as they are.
    pub skip: &'a dyn Fn(&str) -> bool,
    /// The same, but only for spelling: capitals are still allowed.
    pub learned: &'a dyn Fn(&str) -> bool,
}

/// One change. Each can be undone by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// The whole text after this change.
    pub text: String,
    /// What to leave alone if this is undone: a lowercase word, or "from -> to".
    pub key: Option<String>,
    /// If a word was replaced by another: where it is now, and what was typed.
    pub word: Option<(usize, usize, String)>,
}

const OPENERS: &[char] = &['(', '[', '{', '"', '\'', '\u{201c}', '\u{2018}'];
const CLOSERS: &[char] = &['.', ',', '!', '?', ':', ';', ')', ']', '}', '"', '\'', '\u{201d}', '\u{2019}', '\u{2026}'];
/// Punctuation that finishes a word straight away. A full stop waits for the next space or Enter,
/// because it may be the middle of a file name or web address.
const FINISHING: &[char] = &[',', '!', '?', ';', ')', ']', '}', '"', '\u{201d}'];
const ABBREVIATIONS: &[&str] = &[
    "etc", "mr", "mrs", "ms", "dr", "vs", "st", "approx", "prof", "inc", "ltd", "jr", "sr", "fig", "eg", "ie", "al", "dept", "est", "min", "max",
    "tel", "ext", "vol", "pp", "aka",
];

/// Could `end` finish a word? Everything else is a cheap early exit.
pub fn finishes(end: End, rules: &Rules) -> bool {
    match end {
        End::Enter => rules.enter_finishes,
        End::Tab => rules.tab_finishes,
        End::Char(c) => c.is_whitespace() || FINISHING.contains(&c),
    }
}

/// The changes to make before `end` is typed, in order. Empty when there is nothing to do.
pub fn finish(line: &Line, end: End, repeat: bool, by: &Choices) -> Vec<Step> {
    let mut steps = vec![];
    if !finishes(end, by.rules) {
        return steps;
    }
    if end == End::Char(' ') && by.rules.double_space && !repeat {
        if let Some(before) = line.text.strip_suffix(' ') {
            if before.ends_with(char::is_alphanumeric) {
                return vec![Step { text: format!("{before}."), key: None, word: None }];
            }
        }
    }
    let mut now = Step { text: line.text.to_string(), key: None, word: None };
    // A lone full stop before Enter is more likely a folder, as in "git add .".
    let gap = matches!(end, End::Enter | End::Char(' ')) && !(end == End::Enter && line.text.ends_with(" ."));
    if gap && by.rules.stray_space {
        if let Some(fixed) = without_stray_space(line.text) {
            now.text = fixed;
        }
    }
    let joined = join_words(&mut now, line, by);
    fix_word(&mut now, line, end, by, joined);
    if now.text != line.text {
        steps.push(now);
    }
    let text = steps.last().map_or(line.text, |s| &s.text);
    if let Some(step) = fix_previous(text, steps.last(), line, by) {
        steps.push(step);
    }
    if end == End::Enter && by.rules.enter_full_stop {
        let text = steps.last().map_or(line.text, |s| &s.text);
        if let Some(mark) = sentence_mark(text, line, by.words) {
            steps.push(Step { text: format!("{text}{mark}"), key: None, word: None });
        }
    }
    steps
}

/// "word ," -> "word,". Only when the punctuation stands alone, so ":)", "...", ".exe" and ".5" are safe.
fn without_stray_space(text: &str) -> Option<String> {
    let at = token_start(text);
    let mark = &text[at..];
    let alone = mark == "." || mark == "," || (!mark.is_empty() && mark.chars().all(|c| c == '!' || c == '?'));
    let before = text[..at].strip_suffix(' ')?;
    (alone && before.ends_with(|c: char| c.is_alphanumeric() || matches!(c, ')' | '"' | '\''))).then(|| format!("{before}{mark}"))
}

/// Byte position where the last run of non-space characters starts.
pub fn token_start(text: &str) -> usize {
    text.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8())
}

pub fn is_plain_word(w: &str) -> bool {
    w.starts_with(char::is_alphanumeric) && w.chars().all(|c| c.is_alphanumeric() || c == '\'' || c == '\u{2019}')
}

/// A plain word inside a run of non-space characters: "(word," has its token at "(" and the word at "w".
#[derive(Clone, Copy)]
struct Found {
    token: usize,
    from: usize,
    to: usize,
}

/// The last word of the text, if it is a whole plain one.
fn last_word(text: &str, start: Start) -> Option<Found> {
    let token = token_start(text);
    if token == 0 && start == Start::Unknown {
        return None;
    }
    let from = text.len() - text[token..].trim_start_matches(OPENERS).len();
    let to = from + text[from..].trim_end_matches(CLOSERS).len();
    is_plain_word(&text[from..to]).then_some(Found { token, from, to })
}

/// The last word, in any state, for the "add a word" window.
pub fn word_before_caret(text: &str, start: Start) -> Option<(usize, usize)> {
    last_word(text.trim_end(), start).map(|w| (w.from, w.to))
}

/// The word before `w`, when only a single space is in between.
fn neighbour(text: &str, w: Found, start: Start) -> Option<Found> {
    let before = text[..w.token].strip_suffix(' ')?;
    let p = last_word(before, start)?;
    (w.from == w.token && p.to == before.len()).then_some(p)
}

/// Keeps a capital that was already there.
fn with_capital_of(old: &str, new: String) -> String {
    if old.starts_with(char::is_uppercase) && !new.contains(char::is_uppercase) {
        capitalised(&new)
    } else {
        new
    }
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

pub fn pair(from: &str, to: &str) -> String {
    format!("{from} -> {to}").to_lowercase()
}

/// "hav e" -> "have".
fn join_words(now: &mut Step, line: &Line, by: &Choices) -> bool {
    let joined = (|| {
        let text = &now.text;
        let second = last_word(text, line.start).filter(|_| by.rules.join)?;
        let first = neighbour(text, second, line.start)?;
        let (a, b) = (&text[first.from..first.to], &text[second.from..second.to]);
        let blocked = |w: &str| (by.skip)(&w.to_lowercase()) || (by.learned)(&w.to_lowercase());
        if blocked(a) || blocked(b) || !(line.reach)(first.from, second.token) {
            return None;
        }
        let earlier = (line.changed)(first.from);
        let typed = earlier.as_deref().unwrap_or(a);
        let word = with_capital_of(a, by.words.join(previous_word(&text[..first.token], line.start).as_deref(), typed, b)?);
        // A word that was already corrected ("hav" -> "have") is not changed again; only the stray rest may go.
        if earlier.is_some() && !word.eq_ignore_ascii_case(a) {
            return None;
        }
        let typed = format!("{typed} {b}");
        let key = pair(&typed, &word);
        if (by.skip)(&key) || (by.learned)(&key) {
            return None;
        }
        let to = first.from + word.len();
        Some(Step { text: format!("{}{word}{}", &text[..first.from], &text[second.to..]), key: Some(key), word: Some((first.from, to, typed)) })
    })();
    let done = joined.is_some();
    if let Some(step) = joined {
        *now = step;
    }
    done
}

/// Spelling, a lone i, and the capital of the word just finished.
fn fix_word(now: &mut Step, line: &Line, end: End, by: &Choices, joined: bool) {
    let text = &now.text;
    let Some(at) = last_word(text, line.start) else { return };
    let core = &text[at.from..at.to];
    let tail = &text[at.to..];
    let key = core.to_lowercase();
    if (by.skip)(&key) {
        return;
    }
    let mut word = core.to_string();
    let mut spelling = false;
    if by.rules.typos && !joined && (line.changed)(at.from).is_none() && !(by.learned)(&key) {
        if let Some(better) = by.words.correct(core, previous_word(&text[..at.token], line.start).as_deref()) {
            spelling = better != core;
            word = better;
        }
    }
    let close = |c: char| matches!(c, ')' | ']' | '}');
    let bracketed = tail.starts_with(close) || (tail.is_empty() && matches!(end, End::Char(c) if close(c)));
    if by.rules.capital_i && !bracketed && is_lone_i(&word) {
        word.replace_range(..1, "I");
    }
    let sentence = by.rules.capitals && starts_sentence(&text[..at.token], line.start);
    if sentence && word.starts_with(char::is_alphabetic) && !word.contains(char::is_uppercase) {
        word = capitalised(&word);
    }
    if word != core {
        let to = at.from + word.len();
        if spelling {
            now.word = Some((at.from, to, core.to_string()));
        } else if let Some((_, end, _)) = &mut now.word {
            *end = to; // a joined word that got a capital
        }
        now.key = now.key.take().or(Some(key));
        now.text = format!("{}{word}{tail}", &text[..at.from]);
    }
}

/// Looks again at the word before, now that the one after it is known: "its a" -> "it's a".
fn fix_previous(text: &str, last: Option<&Step>, line: &Line, by: &Choices) -> Option<Step> {
    let next = last_word(text, line.start).filter(|_| by.rules.real_words)?;
    let at = neighbour(text, next, line.start)?;
    let word = &text[at.from..at.to];
    let key = word.to_lowercase();
    let just_changed = last.and_then(|s| s.word.as_ref()).is_some_and(|(from, to, _)| (*from..*to).contains(&at.from));
    if just_changed || (line.changed)(at.from).is_some() || (by.skip)(&key) || (by.learned)(&key) || !(line.reach)(at.from, next.token) {
        return None;
    }
    let before = previous_word(&text[..at.token], line.start);
    let better = with_capital_of(word, by.words.correct_previous(before.as_deref(), word, &text[next.from..next.to])?);
    let key = pair(word, &better);
    if better == word || (by.skip)(&key) || (by.learned)(&key) {
        return None;
    }
    let to = at.from + better.len();
    Some(Step { text: format!("{}{better}{}", &text[..at.from], &text[at.to..]), key: Some(key), word: Some((at.from, to, word.to_string())) })
}

/// The mark for the end of the sentence, when the whole sentence is known and ends in an ordinary word.
fn sentence_mark(text: &str, line: &Line, by: &dyn Words) -> Option<char> {
    let last = last_word(text, line.start)?;
    if last.to != text.len() {
        return None;
    }
    let start = if line.whole { Start::Line } else { line.start };
    let mut words = vec![];
    let mut rest = text;
    while !starts_sentence(rest, start) || words.is_empty() {
        let at = token_start(rest.trim_end());
        let token = rest[at..].trim_end();
        if token.is_empty() {
            return None; // the sentence began before the text we know
        }
        let token = token.trim_start_matches(OPENERS);
        let bare = token.trim_end_matches(CLOSERS);
        words.push(if is_plain_word(bare) { bare } else { token });
        rest = &rest[..at];
    }
    words.reverse();
    by.sentence_end(&words).filter(|c| matches!(c, '.' | '?' | '!'))
}

fn is_lone_i(w: &str) -> bool {
    matches!(w.replace('\u{2019}', "'").as_str(), "i" | "i'm" | "i've" | "i'll" | "i'd")
}

/// The word before, if it is a whole plain word with no punctuation in between.
fn previous_word(before: &str, start: Start) -> Option<String> {
    let before = before.trim_end();
    let at = token_start(before);
    if at == 0 && start == Start::Unknown {
        return None;
    }
    let w = before[at..].trim_start_matches(OPENERS);
    is_plain_word(w).then(|| w.to_string())
}

fn starts_sentence(before: &str, start: Start) -> bool {
    let trimmed = before.trim_end();
    if trimmed.is_empty() {
        return start == Start::Line;
    }
    let at = token_start(trimmed);
    if at == 0 && start == Start::Unknown && trimmed.ends_with('.') {
        return false; // may be the end of "etc." or a file name
    }
    let whole = trimmed[at..].trim_start_matches(OPENERS);
    let last = whole.trim_end_matches([')', ']', '"', '\'', '\u{201d}', '\u{2019}']);
    let Some(word) = last.strip_suffix('.') else {
        // Inside quotes or brackets the sentence often goes on: "Really?" she said.
        return whole.ends_with(['!', '?']) && whole.starts_with(char::is_alphanumeric);
    };
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    let single = word.chars().count() == 1 && !word.eq_ignore_ascii_case("i");
    letters > 0 && !single && !word.contains(['.', '/', '\\', '@', ':', '_', '\u{2026}']) && !ABBREVIATIONS.contains(&word.to_lowercase().as_str())
}

pub type WordSet = HashSet<String>;

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, end: End) -> String {
        run_with(text, Start::Boundary, end, &Rules::default())
    }
    fn run_with(text: &str, start: Start, end: End, rules: &Rules) -> String {
        let lookup = |w: &str, _: Option<&str>| match w.to_lowercase().as_str() {
            "teh" => Some("the".to_string()),
            "dont" => Some("don't".to_string()),
            "im" => Some("i'm".to_string()),
            _ => None,
        };
        run_words(text, start, end, rules, &lookup)
    }
    fn run_words(text: &str, start: Start, end: End, rules: &Rules, words: &dyn Words) -> String {
        let line = Line { text, start, whole: false, reach: &|_, _| true, changed: &|_| None };
        let steps = finish(&line, end, false, &Choices { rules, words, skip: &|_| false, learned: &|_| false });
        steps.last().map_or(text, |s| &s.text).to_string()
    }
    const SPACE: End = End::Char(' ');

    #[test]
    fn double_space_makes_a_full_stop() {
        assert_eq!(run("word ", SPACE), "word.");
        for same in ["word. ", "word, ", "word! ", "", " ", "word  ", "word: "] {
            assert_eq!(run(same, SPACE), same);
        }
        let off = Rules { double_space: false, ..Rules::default() };
        assert_eq!(run_with("word ", Start::Boundary, SPACE, &off), "word ");
    }

    #[test]
    fn capital_after_sentence_end() {
        assert_eq!(run("Done. next", SPACE), "Done. Next");
        assert_eq!(run("Done! next", End::Char(',')), "Done! Next");
        assert_eq!(run("Why? (because", SPACE), "Why? (Because");
        assert_eq!(run("He said \"no.\" then", SPACE), "He said \"no.\" Then");
        assert_eq!(run("Done. teh", SPACE), "Done. The");
        assert_eq!(run_with("hello", Start::Line, SPACE, &Rules::default()), "Hello");
    }

    #[test]
    fn no_capital_when_not_a_sentence_end() {
        for same in [
            "e.g. this", "etc. and", "wait... what", "1. item", "2024. then", "open readme.txt. then", "see example.com/a. then", "Mr. smith",
            "J. smith", "hello there", "Done. iPhone", "Done. readme.txt", "Done. example.com", "a, b", "so :? what",
        ] {
            assert_eq!(run(same, SPACE), same);
        }
        assert_eq!(run_with("tc. and", Start::Unknown, SPACE, &Rules::default()), "tc. and");
        let off = Rules { capitals: false, ..Rules::default() };
        assert_eq!(run_with("Done. next", Start::Boundary, SPACE, &off), "Done. next");
    }

    #[test]
    fn lone_i() {
        for (a, b) in [("so i", "so I"), ("so i'm", "so I'm"), ("so i\u{2019}ve", "so I\u{2019}ve"), ("i'll", "I'll"), ("i'd", "I'd"), ("im", "I'm")] {
            assert_eq!(run(a, SPACE), b);
        }
        for same in ["i.e.", "(i)", "ii", "i/o", "i-th"] {
            assert_eq!(run(same, SPACE), same);
        }
        assert_eq!(run("(i", End::Char(')')), "(i");
        let off = Rules { capital_i: false, ..Rules::default() };
        assert_eq!(run_with("so i", Start::Boundary, SPACE, &off), "so i");
    }

    #[test]
    fn stray_space_before_punctuation() {
        for (a, b) in [("word ,", "word,"), ("word .", "word."), ("word ?!", "word?!"), ("(word) !", "(word)!")] {
            assert_eq!(run(a, SPACE), b);
        }
        assert_eq!(run("word ?", End::Enter), "word?");
        for same in ["word :)", "word ...", "word .exe", "word .5", "word ..", " ,", ","] {
            assert_eq!(run(same, SPACE), same);
        }
        let off = Rules { stray_space: false, ..Rules::default() };
        assert_eq!(run_with("word ,", Start::Boundary, SPACE, &off), "word ,");
    }

    /// Marks every sentence it is asked about and remembers the words.
    struct Marker(std::cell::RefCell<Vec<String>>, char);
    impl Words for Marker {
        fn correct(&self, w: &str, _: Option<&str>) -> Option<String> {
            (w == "teh").then(|| "the".to_string())
        }
        fn sentence_end(&self, words: &[&str]) -> Option<char> {
            self.0.borrow_mut().push(words.join("|"));
            Some(self.1)
        }
    }

    #[test]
    fn the_engine_decides_the_mark_on_enter() {
        let on = Rules { enter_full_stop: true, capitals: false, ..Rules::default() };
        let marker = Marker(Default::default(), '?');
        let enter = |t: &str, start| run_words(t, start, End::Enter, &on, &marker);
        assert_eq!(enter("ok, are you there", Start::Line), "ok, are you there?");
        assert_eq!(enter("Hi all. now give me teh", Start::Unknown), "Hi all. now give me the?");
        assert_eq!(enter("look at a.txt (e.g. this) please", Start::Line), "look at a.txt (e.g. this) please?");
        assert_eq!(*marker.0.borrow(), ["ok|are|you|there", "now|give|me|the", "look|at|a.txt|e.g.|this|please"]);
        // Already ended, not an ordinary ending, or the beginning is not known: not even asked.
        for (t, start) in [
            ("are you there?", Start::Line), ("see you :)", Start::Line), ("see example.com", Start::Line), ("are you there", Start::Boundary),
            ("re you there", Start::Unknown), ("", Start::Line), ("so what...", Start::Line),
        ] {
            assert_eq!(enter(t, start), t);
        }
        assert_eq!(marker.0.borrow().len(), 3);
        // Off by default, and other characters are refused.
        assert_eq!(run_words("are you there", Start::Line, End::Enter, &Rules { capitals: false, ..Rules::default() }, &marker), "are you there");
        assert_eq!(run_words("are you there", Start::Line, End::Enter, &on, &Marker(Default::default(), 'x')), "are you there");
    }

    #[test]
    fn typos_finish_on_space_and_punctuation() {
        assert_eq!(run("teh", SPACE), "the");
        assert_eq!(run("(teh", End::Char(')')), "(the");
        assert_eq!(run("teh.", SPACE), "the.");
        assert_eq!(run("\"teh\"", SPACE), "\"the\"");
        // Not finished, or part of an address, path, tag or name.
        assert_eq!(run("teh", End::Char('.')), "teh");
        assert_eq!(run("teh", End::Char('-')), "teh");
        for same in ["teh.com", "a/teh", "@teh", "#teh", "teh_x", "--teh", "x@teh", "C:\\teh"] {
            assert_eq!(run(same, SPACE), same);
        }
        assert_eq!(run_with("teh", Start::Unknown, SPACE, &Rules::default()), "teh");
    }

    #[test]
    fn typo_only_apps() {
        let r = Rules::default().only_typos();
        assert_eq!(run_with("Done. teh", Start::Line, SPACE, &r), "Done. the");
        assert_eq!(run_with("teh", Start::Line, End::Tab, &r), "teh");
        for same in ["word ", "so i", "word ,", "Done. next"] {
            assert_eq!(run_with(same, Start::Line, SPACE, &r), same);
        }
    }

    #[test]
    fn previous_word_is_passed_on() {
        let seen = std::cell::RefCell::new(vec![]);
        let lookup = |w: &str, p: Option<&str>| {
            seen.borrow_mut().push((w.to_string(), p.map(str::to_string)));
            None
        };
        for (t, s) in [("one two", Start::Boundary), ("one, two", Start::Boundary), ("ne two", Start::Unknown), ("two", Start::Line)] {
            run_words(t, s, SPACE, &Rules::default(), &lookup);
        }
        let prev: Vec<_> = seen.borrow().iter().map(|(_, p)| p.clone()).collect();
        assert_eq!(prev, [Some("one".to_string()), None, None, None]);
    }
}
