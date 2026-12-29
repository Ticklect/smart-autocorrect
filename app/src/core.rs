//! Pure state machine: key presses in, edits out. No Windows code here, so everything can be unit tested.
//!
//! It remembers the text typed since the last reset. An edit is always "delete this many characters, type this"
//! and is applied BEFORE the key that caused it reaches the app.
use crate::punctuation::{finish, token_start, word_before_caret, Choices, End, Line, Rules, Start, WordSet, Words};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Backspace,
    /// An accent key that joins with the next key.
    Dead,
    /// Arrows, clicks, shortcuts, window changes: the caret may be anywhere now.
    Reset,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Edit {
    pub backspaces: usize,
    pub text: String,
}

#[derive(Debug, PartialEq, Default)]
pub struct Outcome {
    pub edit: Option<Edit>,
    /// Do not pass the key on to the app.
    pub swallow: bool,
    /// Ask what kind of box this is, with `ticket`, then call `field_info`.
    pub probe: bool,
}

/// May this text box be touched?
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Safe {
    /// Not known yet, so make no edits.
    Unknown,
    Yes,
    /// Password box, address bar, list, game: make no edits and remember nothing.
    No,
}

/// Which moment a question about the box belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ticket {
    generation: u64,
    /// Asked during the first word since a reset, when the focus may still be on its way to another box.
    first_word: bool,
}

pub struct Context<'a> {
    pub rules: Rules,
    pub words: &'a dyn Words,
    pub ignore: &'a WordSet,
    /// Fixes the owner has undone twice: words, and "from -> to" pairs.
    pub learned: &'a WordSet,
    /// This app shows selected suggestions after the caret, so Backspace may only remove the suggestion.
    pub suggestions: bool,
    /// False while Ctrl or Alt is held, when sent keys would become shortcuts.
    pub can_edit: bool,
}

struct Undo {
    old: String,
    new: String,
    key: Option<String>,
    /// Was a word replaced? Capitals and punctuation are not learned.
    word: bool,
    changed: Vec<Changed>,
}

/// A word that was replaced: where it is in the text now, and what was typed.
#[derive(Clone)]
struct Changed {
    from: usize,
    to: usize,
    typed: String,
}

/// For the "add a word" window: the word as typed, and what it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct LastWord {
    pub typed: String,
    pub now: String,
}

pub struct Core {
    text: String,
    start: Start,
    safe: Safe,
    /// The box is not checked in this app.
    trusted: bool,
    /// How many letters since the last reset have been seen arriving in the box.
    seen: usize,
    /// The part of the text (in characters) last seen in the box that has the focus.
    confirmed: (usize, usize),
    /// Nothing comes before the text on its line.
    whole: bool,
    changed: Vec<Changed>,
    last_word: Option<LastWord>,
    /// The changes made by the last key, newest last.
    undo: Vec<Undo>,
    left_alone: WordSet,
    /// Fixes undone by the last keys, and whether they may be learned. They only count once another key shows that
    /// Backspace was meant as an undo, not the start of deleting the word.
    just_undone: Vec<(String, bool)>,
    undone: Vec<String>,
    /// Enter searches here instead of sending a message or starting a line.
    search: bool,
    after_dead: bool,
    generation: u64,
}

const KEEP: usize = 400;
/// How many characters before the caret are read from the box.
pub const BEFORE: usize = 48;

impl Core {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            start: Start::Unknown,
            safe: Safe::Unknown,
            trusted: false,
            seen: 0,
            confirmed: (0, 0),
            whole: false,
            changed: vec![],
            last_word: None,
            undo: vec![],
            left_alone: WordSet::new(),
            just_undone: vec![],
            undone: vec![],
            search: false,
            after_dead: false,
            generation: 0,
        }
    }

    /// Taken when asking about the box, so late answers about an old place can be dropped.
    pub fn ticket(&self) -> Ticket {
        Ticket { generation: self.generation, first_word: self.in_first_word() }
    }

    fn in_first_word(&self) -> bool {
        !self.text.contains(char::is_whitespace)
    }

    #[cfg(test)]
    pub fn tracked(&self) -> &str {
        &self.text
    }

    /// The last word typed in a box known to be ordinary.
    pub fn last_word(&self) -> Option<&LastWord> {
        self.last_word.as_ref()
    }

    /// The app is off here, so there is no word to offer.
    pub fn forget_word(&mut self) {
        self.last_word = None;
    }

    /// Fixes undone in a box known to be ordinary since the last call: count them, so they can be learned.
    pub fn take_undone(&mut self) -> Vec<String> {
        std::mem::take(&mut self.undone)
    }

    /// Is the box a search box? Comes with `field_info`.
    pub fn search_box(&mut self, ticket: Ticket, search: bool) {
        if ticket.generation == self.generation {
            self.search = search;
        }
    }

    /// Fix this word again, or every word, after an undo earlier in this run.
    pub fn fix_again(&mut self, word: Option<&str>) {
        match word {
            Some(w) => drop(self.left_alone.remove(w)),
            None => self.left_alone.clear(),
        }
    }

    /// Is this box known to be an ordinary one, rather than just assumed?
    fn checked(&self) -> bool {
        !self.trusted && self.safe == Safe::Yes
    }

    fn remember_word(&mut self) {
        if self.text.is_empty() && self.safe != Safe::No {
            return; // nothing typed since the last reset
        }
        let found = if self.checked() && self.may_edit() { word_before_caret(&self.text, self.start) } else { None };
        self.last_word = found.map(|(from, to)| match self.changed.iter().find(|c| (c.from..c.to).contains(&from)) {
            Some(c) if !c.typed.contains(' ') => LastWord { typed: c.typed.clone(), now: self.text[c.from..c.to].to_string() },
            _ => LastWord { typed: self.text[from..to].to_string(), now: self.text[from..to].to_string() },
        });
    }

    fn restart(&mut self, start: Start) {
        self.remember_word();
        self.text.clear();
        self.start = start;
        self.safe = Safe::Unknown;
        self.trusted = false;
        self.seen = 0;
        self.confirmed = (0, 0);
        self.whole = false;
        self.search = false;
        self.changed.clear();
        self.undo.clear();
        self.after_dead = false;
        self.generation += 1;
    }

    /// For apps where text boxes are not checked.
    pub fn trust(&mut self) {
        self.trusted = true;
        self.safe = Safe::Yes;
    }

    /// The next Backspace is an ordinary one.
    pub fn forget_undo(&mut self) {
        self.undo.clear();
    }

    /// The answer about the box. `before` is the text just before the caret, if the app could tell us. The app may
    /// not have received the last few typed letters when it was read.
    ///
    /// Right after a reset the answer may still be about the previous box, so then it only counts once the letters
    /// just typed are seen arriving in that box.
    pub fn field_info(&mut self, ticket: Ticket, safe: Safe, before: Option<&str>) {
        if ticket.generation != self.generation {
            return;
        }
        let before: Vec<char> = before.unwrap_or_default().chars().filter(|c| !matches!(c, '\u{200b}' | '\u{feff}' | '\r')).map(same_char).collect();
        self.confirm(if safe == Safe::Yes { &before } else { &[] });
        match safe {
            Safe::No => {
                self.text.clear();
                self.changed.clear();
                self.undo.clear();
                self.last_word = None;
                self.start = Start::Unknown; // the focus may move into the middle of a line next
                self.whole = false;
                self.seen = 0;
                self.safe = Safe::No;
            }
            Safe::Unknown => self.safe = Safe::Unknown,
            Safe::Yes if !ticket.first_word => self.safe = Safe::Yes,
            Safe::Yes => {
                let typed: Vec<char> = self.text.chars().map(same_char).collect();
                let arrived = (1..=typed.len()).rev().find(|&n| before.ends_with(&typed[..n]));
                self.seen = arrived.unwrap_or(0);
                if let Some(n) = arrived {
                    self.safe = Safe::Yes;
                    let boundary = before[..before.len() - n].last().is_none_or(|c| c.is_whitespace() || matches!(c, '\u{fffc}' | '(' | '"'));
                    if self.start == Start::Unknown && boundary {
                        self.start = Start::Boundary;
                    }
                } else if self.safe == Safe::No {
                    self.safe = Safe::Unknown;
                }
            }
        }
    }

    /// Works out which part of the tracked text is really in the box. Letters typed since it was read are missing at
    /// the end, so every possible end is tried and the longest match wins.
    fn confirm(&mut self, before: &[char]) {
        let typed: Vec<char> = self.text.chars().map(same_char).collect();
        let matching = |n: usize| typed[..n].iter().rev().zip(before.iter().rev()).take_while(|(a, b)| a == b).count();
        let (length, end) = (typed.len().saturating_sub(BEFORE)..=typed.len()).map(|n| (matching(n), n)).max().unwrap_or((0, 0));
        self.confirmed = (end - length, end);
        if length > 0 && length == end && before.len() < BEFORE {
            self.whole = before.len() == length || before[before.len() - length - 1] == '\n';
        }
    }

    /// The text up to here (in characters) is unchanged; what comes after is new.
    fn unconfirm_after(&mut self, chars: usize) {
        self.confirmed.1 = self.confirmed.1.min(chars);
        self.confirmed.0 = self.confirmed.0.min(self.confirmed.1);
    }

    /// Is it certain enough that the text is in an ordinary box?
    fn may_edit(&self) -> bool {
        // An answer is a letter or two behind fast typing.
        let first_word_seen = self.seen >= 1 && self.seen + 2 >= self.text.chars().count();
        self.trusted || (self.safe == Safe::Yes && (!self.in_first_word() || first_word_seen))
    }

    pub fn on_key(&mut self, key: Key, repeat: bool, ctx: &Context) -> Outcome {
        let undo = std::mem::take(&mut self.undo);
        if key != Key::Backspace {
            self.undone.extend(self.just_undone.drain(..).filter(|u| u.1).map(|u| u.0));
        }
        match key {
            Key::Reset => {
                self.restart(Start::Unknown);
                Outcome::default()
            }
            Key::Dead => {
                self.restart(Start::Unknown);
                self.after_dead = true;
                self.last_word = None; // its accented letter is not seen
                Outcome::default()
            }
            Key::Backspace => self.backspace(undo, repeat, ctx),
            Key::Char(c) => self.character(c, repeat, ctx),
            Key::Enter | Key::Tab => {
                let end = if key == Key::Enter { End::Enter } else { End::Tab };
                // Enter after ":smi" or "@ann" picks from a list instead of starting a line.
                let picks = self.text[token_start(&self.text)..].starts_with([':', '@', '#', '/']) || in_a_name(&self.text);
                let mark = ctx.rules.enter_full_stop && self.checked() && !self.search && !picks;
                let edit = self.finish(end, repeat, &Context { rules: Rules { enter_full_stop: mark, ..ctx.rules }, ..*ctx });
                self.undo.clear(); // the text may already be sent
                self.restart(if key == Key::Enter && !picks { Start::Line } else { Start::Unknown });
                Outcome { edit, ..Default::default() }
            }
        }
    }

    fn character(&mut self, c: char, repeat: bool, ctx: &Context) -> Outcome {
        if self.safe == Safe::No {
            return Outcome { probe: !c.is_whitespace(), ..Default::default() }; // the focus may have moved on
        }
        if std::mem::take(&mut self.after_dead) {
            return Outcome::default(); // became part of an accented letter we did not see
        }
        let starting = !c.is_whitespace() && self.text.chars().next_back().is_none_or(char::is_whitespace);
        let mut out = Outcome { probe: starting, ..Default::default() };
        out.edit = self.finish(End::Char(c), repeat, ctx);
        for undo in &mut self.undo {
            undo.old.push(c);
            undo.new.push(c);
        }
        // One Backspace may delete several joined characters, such as an emoji, so do not count on it there.
        if !self.undo.iter().all(|u| u.new.chars().skip(common(&u.old, &u.new)).all(single)) {
            self.undo.clear();
        }
        if c.is_alphanumeric() || matches!(c, '\'' | '\u{2019}') {
            let end = self.text.len();
            self.changed.retain(|w| w.to < end); // it is becoming another word
        }
        self.text.push(c);
        out.probe |= !c.is_whitespace() && self.in_first_word();
        if self.text.len() > KEEP {
            let cut = self.text.char_indices().map(|(i, _)| i).find(|&i| i >= KEEP / 2).unwrap_or(0);
            self.text.drain(..cut);
            self.start = Start::Unknown;
            self.whole = false;
            self.confirmed = (0, 0);
            self.changed.retain_mut(|w| w.from.checked_sub(cut).map(|from| (w.from, w.to) = (from, w.to - cut)).is_some());
            self.undo.clear();
        }
        out
    }

    /// Makes the changes for a finished word in the tracked text. Returns the one edit that does them all.
    fn finish(&mut self, end: End, repeat: bool, ctx: &Context) -> Option<Edit> {
        if !ctx.can_edit || !self.may_edit() {
            return None;
        }
        let steps = {
            let reach = |from: usize, to: usize| {
                let chars = |at: usize| self.text[..at].chars().count();
                self.confirmed.0 <= chars(from) && chars(to) <= self.confirmed.1
            };
            let changed = |at: usize| self.changed.iter().find(|c| (c.from..c.to).contains(&at)).map(|c| c.typed.clone());
            let line = Line { text: &self.text, start: self.start, whole: self.whole, reach: &reach, changed: &changed };
            let skip = |w: &str| ctx.ignore.contains(w) || self.left_alone.contains(w);
            let learned = |w: &str| ctx.learned.contains(w);
            finish(&line, end, repeat, &Choices { rules: &ctx.rules, words: ctx.words, skip: &skip, learned: &learned })
        };
        let edit = difference(&self.text, &steps.last()?.text);
        for step in steps {
            let word = step.word.is_some();
            let after = moved(&self.changed, &self.text, &step.text);
            let changed = std::mem::replace(&mut self.changed, after);
            if let Some((from, to, typed)) = step.word {
                self.changed.retain(|c| c.to <= from || c.from >= to);
                self.changed.push(Changed { from, to, typed });
            }
            self.unconfirm_after(common(&self.text, &step.text));
            let old = std::mem::replace(&mut self.text, step.text.clone());
            self.undo.push(Undo { old, new: step.text, key: step.key, word, changed });
        }
        Some(edit)
    }

    fn backspace(&mut self, mut undo: Vec<Undo>, repeat: bool, ctx: &Context) -> Outcome {
        if let Some(last) = undo.pop().filter(|_| !repeat) {
            let learn = last.word && self.checked();
            self.just_undone.extend(last.key.clone().map(|key| (key, learn)));
            self.left_alone.extend(last.key);
            let edit = difference(&last.new, &last.old);
            self.unconfirm_after(common(&last.new, &last.old));
            self.text = last.old;
            self.changed = last.changed;
            self.undo = undo; // another Backspace undoes the other change made by the same key
            return Outcome { edit: Some(edit), swallow: true, probe: false };
        }
        // The word is being deleted, so nothing is learned. Held down, Backspace was never meant as an undo.
        for (key, _) in self.just_undone.drain(..) {
            if repeat {
                self.left_alone.remove(&key);
            }
        }
        self.after_dead = false;
        if self.safe == Safe::No {
            return Outcome::default();
        }
        if ctx.suggestions || !self.text.pop().is_some_and(single) {
            let (safe, search) = (self.safe, self.search);
            self.restart(Start::Unknown);
            (self.safe, self.search) = (safe, search); // still the same box
            self.last_word = None; // what is left of it is not known
        }
        let length = self.text.chars().count();
        self.seen = self.seen.min(length);
        self.unconfirm_after(length);
        self.changed.retain(|c| c.to <= self.text.len());
        Outcome::default()
    }
}

/// Could the end of the text still be a name being picked, as in "@ann smi"? At most two words after the "@".
fn in_a_name(text: &str) -> bool {
    let ended = |w: &&str| w.ends_with([',', '.', '!', '?', ':', ';']);
    text.split_whitespace().rev().take(3).take_while(|w| !ended(w)).any(|w| w.starts_with('@'))
}

/// Apps may show a typed space or apostrophe as a slightly different one.
fn same_char(c: char) -> char {
    match c {
        '\u{a0}' => ' ',
        '\u{2019}' => '\'',
        c => c,
    }
}

/// Where the changed words are after the text itself was changed. Words touched by the change are dropped.
fn moved(words: &[Changed], old: &str, new: &str) -> Vec<Changed> {
    let start: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    let room = old.len().min(new.len()) - start;
    let same_end = old.chars().rev().zip(new.chars().rev()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8());
    let end: usize = same_end.scan(0, |n, c| { *n += c; Some(*n) }).take_while(|&n| n <= room).last().unwrap_or(0);
    let after = |at: usize| (at + new.len()).checked_sub(old.len());
    words
        .iter()
        .filter_map(|w| {
            if w.to <= start {
                Some(w.clone())
            } else if w.from >= old.len() - end {
                Some(Changed { from: after(w.from)?, to: after(w.to)?, typed: w.typed.clone() })
            } else {
                None
            }
        })
        .collect()
}

/// Does one Backspace delete exactly this character? True for ordinary letters and punctuation.
fn single(c: char) -> bool {
    matches!(c, '\0'..='\u{2ff}' | '\u{370}'..='\u{482}' | '\u{48a}'..='\u{52f}' | '\u{1e00}'..='\u{1fff}' | '\u{2010}'..='\u{2027}' | '\u{20a0}'..='\u{20bf}')
}

/// How many characters at the start are the same.
fn common(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count()
}

/// Keep the shared beginning, retype the rest.
fn difference(old: &str, new: &str) -> Edit {
    let same = common(old, new);
    Edit { backspaces: old.chars().count() - same, text: new.chars().skip(same).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays keys into the state machine and into a pretend text box, in the order Windows delivers them.
    struct Typist {
        core: Core,
        screen: String,
        rules: Rules,
        ignore: WordSet,
        probes: usize,
        answer_probes: bool,
    }

    fn fix(w: &str, _: Option<&str>) -> Option<String> {
        let r = match w.to_lowercase().as_str() {
            "teh" => "the",
            "recieve" => "receive",
            "dont" => "don't",
            "alot" => "a lot",
            "adn" => "and",
            _ => return None,
        };
        Some(r.to_string())
    }

    impl Typist {
        fn new() -> Self {
            let mut t = Self { core: Core::new(), screen: String::new(), rules: Rules::default(), ignore: WordSet::new(), probes: 0, answer_probes: true };
            t.rules.capitals = false;
            t
        }
        fn key_repeat(&mut self, key: Key, repeat: bool) {
            let ctx = Context { rules: self.rules, words: &fix, ignore: &self.ignore, learned: &WordSet::new(), suggestions: false, can_edit: true };
            let out = self.core.on_key(key, repeat, &ctx);
            if let Some(e) = &out.edit {
                for _ in 0..e.backspaces {
                    self.screen.pop().expect("deleted past the start");
                }
                self.screen.push_str(&e.text);
            }
            if !out.swallow {
                match key {
                    Key::Char(c) => self.screen.push(c),
                    Key::Enter => self.screen.push('\n'),
                    Key::Tab => self.screen.push('\t'),
                    Key::Backspace => drop(self.screen.pop()),
                    _ => {}
                }
            }
            if out.probe {
                self.probes += 1;
                if self.answer_probes {
                    self.core.field_info(self.core.ticket(), Safe::Yes, Some(&self.screen));
                }
            }
        }
        fn key(&mut self, key: Key) {
            self.key_repeat(key, false);
        }
        fn type_(&mut self, s: &str) -> &mut Self {
            for c in s.chars() {
                self.key(match c {
                    '\n' => Key::Enter,
                    '\t' => Key::Tab,
                    '<' => Key::Backspace,
                    c => Key::Char(c),
                });
            }
            self
        }
    }

    fn typed(s: &str) -> String {
        Typist::new().type_(s).screen.clone()
    }

    #[test]
    fn corrects_on_every_ending() {
        assert_eq!(typed("teh cat"), "the cat");
        assert_eq!(typed("teh\n"), "the\n");
        assert_eq!(typed("teh\tx"), "the\tx");
        assert_eq!(typed("teh, teh! (teh) teh."), "the, the! (the) teh.");
        assert_eq!(typed("teh. "), "the. ");
        assert_eq!(typed("i dont recieve alot "), "I don't receive a lot ");
    }

    #[test]
    fn smallest_edit() {
        assert_eq!(difference("recieve", "receive"), Edit { backspaces: 4, text: "eive".into() });
        assert_eq!(difference("dont", "don't"), Edit { backspaces: 1, text: "'t".into() });
    }

    #[test]
    fn typing_on_through_replacements_loses_nothing() {
        // Each edit is complete before the key that caused it, so a long burst must equal the ideal text.
        let burst = "teh recieve adn dont alot ".repeat(40);
        assert_eq!(typed(&burst), "the receive and don't a lot ".repeat(40));
    }

    #[test]
    fn backspace_edits_the_tracked_word() {
        assert_eq!(typed("tex<h "), "the ");
        assert_eq!(typed("the<<eh "), "the ");
        assert_eq!(typed("a tehh << "), "a the ");
        // Back over the space and into the earlier word.
        assert_eq!(typed("a tex b<<<h "), "a the ");
    }

    #[test]
    fn undo_restores_and_is_remembered() {
        let mut t = Typist::new();
        t.type_("teh ");
        assert_eq!(t.screen, "the ");
        t.type_("<");
        assert_eq!(t.screen, "teh ");
        t.type_("teh Teh recieve ");
        assert_eq!(t.screen, "teh teh Teh receive ");
        // A second backspace after an undo is an ordinary one.
        assert_eq!(typed("teh <<"), "teh");
        // Not straight after the correction: an ordinary backspace.
        assert_eq!(typed("teh x<<"), "the");
    }

    #[test]
    fn undo_of_punctuation_rules() {
        assert_eq!(typed("word  "), "word. ");
        assert_eq!(typed("word  <"), "word  ");
        assert_eq!(typed("word  < x"), "word   x");
        assert_eq!(typed("word , "), "word, ");
        assert_eq!(typed("word , <"), "word , ");
        assert_eq!(typed("so i <i "), "so i i ");
        assert_eq!(typed("teh,<"), "teh,");
    }

    #[test]
    fn enter_is_not_undone_because_the_text_may_be_sent() {
        assert_eq!(typed("teh\n<"), "the");
        let mut t = Typist::new();
        t.type_("teh\n");
        let ctx = Context { rules: t.rules, words: &fix, ignore: &t.ignore, learned: &WordSet::new(), suggestions: false, can_edit: true };
        assert_eq!(t.core.on_key(Key::Backspace, false, &ctx), Outcome::default());
    }

    #[test]
    fn resets_forget_the_word() {
        let mut t = Typist::new();
        t.answer_probes = false;
        t.type_("te");
        t.core.trust();
        t.key(Key::Reset);
        t.core.trust();
        t.type_("h ");
        assert_eq!(t.screen, "teh ");
        // What is before the caret is unknown, so the first word is left alone, but the next one is known.
        t.key(Key::Reset);
        t.core.trust();
        t.type_("teh teh ");
        assert_eq!(t.screen, "teh teh the ");
        // Reset straight after a correction: no undo.
        t.key(Key::Reset);
        t.type_("<");
        assert_eq!(t.screen, "teh teh the");
    }

    #[test]
    fn first_word_after_a_click() {
        let case = |before: Option<&str>| {
            let mut t = Typist::new();
            t.answer_probes = false;
            t.type_("teh");
            t.core.field_info(t.core.ticket(), Safe::Yes, before);
            t.type_(" ").screen.clone()
        };
        // The app may be a letter or two behind.
        for ok in ["t", "te", "teh", "x teh", "x\nte", "\u{feff}t", "(t"] {
            assert_eq!(case(Some(ok)), "the ", "{ok:?}");
        }
        // Part of a longer word, or no sign yet that the letters go to this box.
        for unsure in [Some("x"), Some("xt"), Some("x-teh"), Some(""), Some("x "), None] {
            assert_eq!(case(unsure), "teh ", "{unsure:?}");
        }
    }

    #[test]
    fn late_answers_about_another_box_are_dropped() {
        let mut t = Typist::new();
        t.answer_probes = false;
        t.type_("te");
        let old = t.core.ticket();
        t.key(Key::Reset);
        t.type_("t");
        t.core.field_info(old, Safe::Yes, Some("t"));
        t.type_("eh teh ");
        assert_eq!(t.screen, "teteh teh ");
    }

    #[test]
    fn password_boxes_are_untouched_and_not_remembered() {
        let mut t = Typist::new();
        t.answer_probes = false;
        t.type_("t");
        t.core.field_info(t.core.ticket(), Safe::No, None);
        t.type_("eh teh  teh, <\n");
        assert_eq!(t.screen, "teh teh  teh,\n");
        t.type_("t");
        t.core.field_info(t.core.ticket(), Safe::No, None);
        t.type_("eh ");
        assert!(t.core.text.is_empty());
    }

    #[test]
    fn no_edits_until_the_box_is_known() {
        let mut t = Typist::new();
        t.answer_probes = false;
        t.type_("x teh  i ");
        assert_eq!(t.screen, "x teh  i ");
    }

    #[test]
    fn probes_every_letter_of_the_first_word_then_once_per_word() {
        let mut t = Typist::new();
        t.type_("one two, three\nfour five");
        assert_eq!(t.probes, 3 + 1 + 1 + 4 + 1);
    }

    #[test]
    fn accent_keys() {
        let mut t = Typist::new();
        t.type_("so t");
        t.key(Key::Dead);
        t.key(Key::Char('e')); // becomes one accented letter
        t.type_("h teh ");
        assert!(t.screen.ends_with("h the "));
    }

    #[test]
    fn capitals_after_enter_and_full_stop() {
        let mut t = Typist::new();
        t.rules.capitals = true;
        t.type_("hello. teh end\nnew line  next one ");
        assert_eq!(t.screen, "hello. The end\nNew line. Next one ");
    }

    #[test]
    fn held_space_does_not_make_a_full_stop() {
        let mut t = Typist::new();
        t.type_("word ");
        t.key_repeat(Key::Char(' '), true);
        t.key_repeat(Key::Char(' '), true);
        assert_eq!(t.screen, "word   ");
    }

    #[test]
    fn ignored_words() {
        let mut t = Typist::new();
        t.ignore.insert("teh".into());
        t.ignore.insert("i".into());
        assert_eq!(t.type_("teh i adn ").screen, "teh i and ");
    }

    #[test]
    fn long_text_is_trimmed_safely() {
        let text = "caf\u{e9} words ".repeat(200) + "teh ";
        assert!(typed(&text).ends_with("words the "));
    }

    #[test]
    fn real_engine_answers() {
        let engine = engine::Engine::new();
        let lookup = |w: &str, p: Option<&str>| engine.correct(w, p);
        let ignore = WordSet::new();
        let ctx = Context { rules: Rules::default(), words: &lookup, ignore: &ignore, learned: &ignore, suggestions: false, can_edit: true };
        let mut core = Core::new();
        core.on_key(Key::Enter, false, &ctx);
        core.trust();
        for c in "recieve".chars() {
            core.on_key(Key::Char(c), false, &ctx);
        }
        assert_eq!(core.on_key(Key::Char(' '), false, &ctx).edit, Some(Edit { backspaces: 7, text: "Receive".into() }));
    }

    /// The engine runs inside the keyboard hook, so it must be quick. Run with --release --ignored --nocapture.
    #[test]
    #[ignore]
    fn engine_speed() {
        let engine = engine::Engine::new();
        let words: Vec<_> = "teh recieve definately accomodationn hello qwrtzxcvb unbelieveably its a form you hav e keybaord wierd there".split(' ').collect();
        let sentence: Vec<_> = words.iter().cycle().take(60).copied().collect();
        let mut worst = [(std::time::Duration::ZERO, ""); 4];
        for i in 0..1600 {
            let [a, b, c] = [0, 1, 2].map(|n| words[(i + n) % words.len()]);
            let calls: [&dyn Fn(); 4] = [
                &|| drop(std::hint::black_box(engine.correct(c, Some(b)))),
                &|| drop(std::hint::black_box(engine.correct_previous(Some(a), b, c))),
                &|| drop(std::hint::black_box(engine.join(Some(a), b, c))),
                &|| { std::hint::black_box(engine.sentence_end(&sentence)); },
            ];
            for (slowest, call) in worst.iter_mut().zip(calls) {
                let t = std::time::Instant::now();
                call();
                *slowest = (*slowest).max((t.elapsed(), c));
            }
        }
        println!("slowest correct, correct_previous, join, sentence_end: {worst:?}");
        assert!(worst.iter().map(|w| w.0.as_millis()).sum::<u128>() < 30);
    }
}
