//! Regression tests from the code review, run with the real word list.
use crate::core::*;
use crate::punctuation::*;
use crate::words::{Real, StandIn};
use std::sync::LazyLock;

static ENGINE: LazyLock<Real> = LazyLock::new(|| Real(engine::Engine::new()));

/// The real engine, plus a few extra typos.
struct WithExtra<'a>(&'a [(&'static str, &'static str)]);

impl Words for WithExtra<'_> {
    fn correct(&self, word: &str, prev: Option<&str>) -> Option<String> {
        self.0.iter().find(|(a, _)| *a == word).map(|(_, b)| b.to_string()).or_else(|| ENGINE.correct(word, prev))
    }
    fn correct_previous(&self, before: Option<&str>, word: &str, next: &str) -> Option<String> {
        ENGINE.correct_previous(before, word, next)
    }
    fn join(&self, before: Option<&str>, first: &str, second: &str) -> Option<String> {
        ENGINE.join(before, first, second)
    }
    fn sentence_end(&self, words: &[&str]) -> Option<char> {
        ENGINE.sentence_end(words)
    }
}

/// A pretend app: a text box, plus a suggestion shown selected after the caret.
pub struct Sim {
    pub core: Core,
    pub screen: String,
    pub suggestion: String,
    pub rules: Rules,
    pub extra: Vec<(&'static str, &'static str)>,
    /// Use the made-up words of version 2 instead of the real word list.
    pub stand_in: bool,
    pub ignore: WordSet,
    pub learned: WordSet,
    pub suggestions: bool,
    pub can_edit: bool,
    pub search: bool,
    /// What the box check answers after each question. None: it stays silent.
    pub answer: Option<Safe>,
    /// The answer arrives this many keys late.
    pub lag: usize,
    late: std::collections::VecDeque<(usize, Ticket, String)>,
    keys: usize,
    pub probes: usize,
    pub last: Outcome,
    pub undone: Vec<String>,
}

impl Sim {
    pub fn new() -> Self {
        Self {
            core: Core::new(),
            screen: String::new(),
            suggestion: String::new(),
            rules: Rules::default(),
            extra: vec![],
            stand_in: false,
            ignore: WordSet::new(),
            learned: WordSet::new(),
            suggestions: false,
            can_edit: true,
            search: false,
            answer: Some(Safe::Yes),
            lag: 0,
            late: Default::default(),
            keys: 0,
            probes: 0,
            last: Outcome::default(),
            undone: vec![],
        }
    }
    pub fn key(&mut self, key: Key) {
        self.key_repeat(key, false);
    }
    pub fn key_repeat(&mut self, key: Key, repeat: bool) {
        self.keys += 1;
        while self.late.front().is_some_and(|(due, ..)| *due < self.keys) {
            let (_, ticket, before) = self.late.pop_front().unwrap();
            self.core.field_info(ticket, self.answer.unwrap(), Some(&before));
        }
        let real = WithExtra(&self.extra);
        let words: &dyn Words = if self.stand_in { &StandIn } else { &real };
        let (ignore, learned) = (&self.ignore, &self.learned);
        let out = self.core.on_key(key, repeat, &Context { rules: self.rules, words, ignore, learned, suggestions: self.suggestions, can_edit: self.can_edit });
        if let Some(e) = &out.edit {
            self.suggestion.clear(); // the extra letter in hook::send
            for _ in 0..e.backspaces {
                self.screen.pop().expect("deleted past the start");
            }
            self.screen.push_str(&e.text);
        }
        if !out.swallow {
            match key {
                Key::Char(c) => {
                    self.suggestion.clear();
                    self.screen.push(c);
                }
                Key::Enter => {
                    self.screen += &std::mem::take(&mut self.suggestion);
                    self.screen.push('\n');
                }
                Key::Tab => self.screen.push('\t'),
                Key::Backspace if self.suggestion.is_empty() => drop(self.screen.pop()),
                Key::Backspace => self.suggestion.clear(),
                _ => {}
            }
        }
        if out.probe {
            self.probes += 1;
            // The app shows at most this much, as probe.rs asks for.
            let skip = self.screen.chars().count().saturating_sub(BEFORE);
            let before: String = self.screen.chars().skip(skip).collect();
            match self.answer {
                Some(_) if self.lag > 0 => self.late.push_back((self.keys + self.lag, self.core.ticket(), before)),
                Some(safe) => self.core.field_info(self.core.ticket(), safe, Some(&before)),
                None => {}
            }
            if self.answer.is_some() {
                self.core.search_box(self.core.ticket(), self.search);
            }
        }
        self.undone.extend(self.core.take_undone());
        self.last = out;
    }
    pub fn t(&mut self, s: &str) -> &mut Self {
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
    Sim::new().t(s).screen.clone()
}

#[test]
fn enter_accepts_a_suggestion_in_an_address_bar() {
    let mut s = Sim::new();
    s.answer = Some(Safe::No); // what probe::judge says about address bars
    s.t("redd");
    s.suggestion = "it.com".into();
    assert_eq!(s.t("\n").screen, "reddit.com\n");
}

#[test]
fn enter_accepts_a_suggestion_in_excel_and_in_code_editors() {
    for rules in [Rules { enter_finishes: false, tab_finishes: false, ..Rules::default() }, Rules::default().only_typos()] {
        let mut s = Sim::new();
        s.rules = rules;
        s.t("x\nim");
        s.suggestion = "port".into();
        assert_eq!(s.t("\n").screen, "x\nimport\n");
    }
}

#[test]
fn backspace_that_only_removes_a_suggestion() {
    let mut s = Sim::new();
    s.suggestions = true;
    s.t("so rec");
    s.suggestion = "eived".into();
    assert_eq!(s.t("<eived ").screen, "so received ");
    // Undo still works there.
    let mut s = Sim::new();
    s.suggestions = true;
    assert_eq!(s.t("so recieve <").screen, "so recieve ");
}

#[test]
fn password_box_reached_with_tab() {
    // The first answer may still be about the user name box, whatever is in it.
    for old_box in ["", "leon", "r", "x r"] {
        let mut s = Sim::new();
        s.answer = None;
        s.t("leon\tr");
        s.core.field_info(s.core.ticket(), Safe::Yes, Some(old_box));
        let asked = s.probes;
        s.t("ecieve");
        assert_eq!(s.probes, asked + 6, "asks again on every letter");
        s.t("\n");
        assert_eq!(s.last.edit, None, "{old_box:?}");
    }
    // Once the right answer arrives nothing is remembered.
    let mut s = Sim::new();
    s.answer = None;
    s.t("leon\trec");
    s.core.field_info(s.core.ticket(), Safe::No, None);
    s.t("ieve ");
    assert_eq!((s.last.edit.as_ref(), s.core.tracked()), (None, ""));
}

#[test]
fn unknown_boxes_are_never_edited() {
    let mut s = Sim::new();
    s.answer = Some(Safe::Unknown);
    assert_eq!(s.t("so recieve i am  , ok\nteh\n").screen, "so recieve i am  , ok\nteh\n");
    // An answer can turn bad later: a time-out, say.
    let mut s = Sim::new();
    s.t("so ");
    s.answer = Some(Safe::Unknown);
    assert_eq!(s.t("recieve ").screen, "so recieve ");
}

#[test]
fn typing_works_again_after_leaving_a_list() {
    let mut s = Sim::new();
    s.answer = Some(Safe::No);
    s.t("so teh  ");
    s.answer = Some(Safe::Yes); // the app moved the focus to a text box by itself
    // The first letter was not remembered, so that word is left alone.
    assert_eq!(s.t("teh teh ").screen, "so teh  teh the ");
}

#[test]
fn keys_that_are_not_text() {
    // f, Space, Space on a video page or in a file list.
    let mut s = Sim::new();
    s.answer = None;
    s.t("f");
    s.core.field_info(s.core.ticket(), Safe::Yes, None);
    s.t("  ");
    assert_eq!(s.last.edit, None);
}

#[test]
fn enter_that_picks_from_a_list_is_not_a_new_line() {
    for (typed, picked) in [("that was :smi\n", "that was \u{1f600} "), ("ask @an\n", "ask @anna "), ("in #gen\n", "in #general "), ("/gi\n", "/gif ")] {
        let mut s = Sim::new();
        s.t(typed);
        s.screen = picked.into();
        assert_eq!(s.t("nice ").screen, format!("{picked}nice "));
    }
}

#[test]
fn injected_backspace_is_not_an_undo() {
    let mut s = Sim::new();
    s.t("so recieve ");
    s.core.forget_undo(); // what the hook does for another program's Backspace
    assert_eq!(s.t("<").screen, "so receive");
}

#[test]
fn no_undo_over_joined_emoji() {
    // Browsers and Word delete heart + variation selector with one Backspace.
    let mut s = Sim::new();
    s.extra = vec![("lovee", "\u{2764}\u{fe0f}")];
    s.t("so lovee ");
    assert_eq!(s.screen, "so \u{2764}\u{fe0f} ");
    s.t("<");
    assert_eq!(s.last, Outcome::default());
    // After deleting into the emoji the tracked text is no longer certain, so it is dropped.
    s.t("<");
    assert_eq!(s.core.tracked(), "");
}

#[test]
fn no_edit_while_ctrl_or_alt_is_held() {
    let mut s = Sim::new();
    s.t("so recieve");
    s.can_edit = false;
    s.t("}"); // AltGr+0 on a German keyboard
    assert_eq!(s.screen, "so recieve}");
    s.can_edit = true;
    assert_eq!(s.t(" ").screen, "so receive} ");
}

#[test]
fn wrong_capitals() {
    for same in ["\"Really?\" she said ", "so it (finally!) works ", "use a[0] or [i] here ", "{i} "] {
        assert_eq!(typed(same), same);
    }
    assert_eq!(typed("Really? she said "), "Really? She said ");
}

#[test]
fn a_lone_dot_before_enter_stays() {
    assert_eq!(typed("git add .\n"), "git add .\n");
    assert_eq!(typed("is it ?\n"), "is it?\n");
    assert_eq!(typed("so it is . "), "so it is. ");
}

#[test]
fn ordinary_punctuation_is_left_alone() {
    for same in [
        "e.g. this ", "i.e. this ", "and so... then ", "and etc. then ", "1. item ", "3.5 then ", "at 10.30. then ", "at 10:30 then ",
        "see https://recieve.com/teh?q=teh then ", "open teh.txt then ", "hey :) then ", "hey :/ then ", "hey ;) ok ", "hey :D ok ", "/help me ",
        "/teh ok ", "Done. iPhone is ", "Done. eBay is ", "'twas fine ", "goin' home ", "rock 'n' roll ", "it was 5 .5 ok ", "a.m. then ",
        "@teh ok ", "#teh ok ", "x_teh ok ", "me@teh.com ok ",
    ] {
        assert_eq!(typed(same), same);
    }
}

#[test]
fn undo_after_several() {
    assert_eq!(typed("dont recieve <"), "don't recieve ");
    assert_eq!(typed("dont recieve <<<"), "don't reciev");
}

#[test]
fn tracked_text_always_matches_the_screen() {
    let bits = [
        "teh", "recieve", "dont", "alot", "i", " ", " ", " ", "  ", ".", ",", "!", "?", ")", "(", "\"", "'", "<", "<", "<<<", "\n", "\t", "x", "redd",
        ":", "/", "iwant",
    ];
    let mut r: u64 = 0x9E37_79B9_7F4A_7C15;
    for round in 0..3000 {
        let mut s = Sim::new();
        s.suggestions = round % 2 == 0;
        let mut log = String::new();
        for _ in 0..40 {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            let bit = bits[(r >> 20) as usize % bits.len()];
            log += bit;
            s.t(bit);
            assert!(s.screen.ends_with(s.core.tracked()), "{log:?}\nscreen {:?}\ntracked {:?}", s.screen, s.core.tracked());
        }
    }
}
