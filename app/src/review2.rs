//! Regression tests from the second code review.
use crate::core::*;
use crate::files::{add_typo, tests::Folder};
use crate::punctuation::*;
use crate::regressions::Sim;
use crate::settings;

fn sim() -> Sim {
    let mut s = Sim::new();
    s.stand_in = true;
    s
}
fn offer(s: &mut Sim) -> Option<(String, String)> {
    s.key(Key::Reset); // holding Ctrl+Alt is one
    s.key(Key::Reset);
    s.core.last_word().map(|w| (w.typed.clone(), w.now.clone()))
}
fn marking(text: &str) -> Sim {
    let mut s = sim();
    s.rules.enter_full_stop = true;
    s.t(text);
    s
}

#[test]
fn a_box_right_after_a_list() {
    // Enter opens a mail, "r" starts a reply: the page is no text box, then the page moves the focus into one.
    for word in ["hello", "please", "thanks", "maybe", "always"] {
        for before in ["", "so "] {
            let mut s = Sim::new();
            s.t("ok\n");
            s.answer = Some(Safe::No);
            s.t("r");
            s.screen = before.into();
            s.answer = Some(Safe::Yes);
            assert_eq!(s.t(word).t(" ").screen, format!("{before}{word} "));
        }
    }
}

#[test]
fn no_reaching_back_when_the_box_check_is_off() {
    let mut s = sim();
    s.answer = None;
    s.core.trust();
    s.t("so its ");
    s.screen = "my notes ".into(); // the page moved the focus
    assert_eq!(s.t("a helq ").screen, "my notes a hello ");
}

#[test]
fn a_word_is_not_fixed_twice() {
    for (keys, screen) in [("so haha, ", "so haha haha, "), ("so haha x<< ", "so haha haha "), ("so haha,  ", "so haha haha,  ")] {
        let mut s = Sim::new();
        s.extra = vec![("haha", "haha haha")];
        assert_eq!(s.t(keys).screen, screen);
    }
    // Letters added to a fixed word make a new word, which may be fixed.
    let mut s = Sim::new();
    s.extra = vec![("abcq", "abc"), ("abcqq", "abcd")];
    assert_eq!(s.t("so abcq x<<qq ").screen, "so abcd ");
}

#[test]
fn the_word_on_offer_is_never_an_old_one() {
    let pair = |w: &str| Some((w.to_string(), w.to_string()));
    let mut s = sim();
    s.t("so helq x<<s ");
    assert_eq!(s.screen, "so hellos ");
    assert_eq!(offer(&mut s), pair("hellos"));
    // Where Backspace may only remove a suggestion.
    for (keys, want) in [("so wrodd<", None), ("so wrod<<<<", None), ("so wrod<<<<ok wrod ", pair("wrod"))] {
        let mut s = sim();
        s.suggestions = true;
        s.t(keys);
        assert_eq!(offer(&mut s), want, "{keys:?}");
    }
    let mut s = sim();
    s.t("so caf");
    s.key(Key::Dead);
    s.t("e");
    assert_eq!(offer(&mut s), None);
    // An app that is off, or a classic password box: hook.rs does this for every key there.
    let mut s = sim();
    s.t("so wrod ");
    s.key(Key::Reset);
    s.core.forget_word();
    assert_eq!(offer(&mut s), None);
}

#[test]
fn no_mark_in_search_boxes() {
    let run = |search: bool| {
        let mut s = sim();
        s.rules.enter_full_stop = true;
        s.search = search;
        s.t("are you helq\n").screen.clone()
    };
    assert_eq!((run(true).as_str(), run(false).as_str()), ("are you hello\n", "are you hello?\n"));
    // Still a search box after a Backspace that restarts the tracking, and no longer one after Enter.
    let mut s = sim();
    s.rules.enter_full_stop = true;
    (s.search, s.suggestions) = (true, true);
    s.t("ok\nx<");
    s.screen.push('\n');
    s.answer = None;
    assert_eq!(s.t("are you there\n").last.edit, None);
    // Not checked, so not known: no mark.
    let mut core = Core::new();
    let empty = WordSet::new();
    let rules = Rules { enter_full_stop: true, ..Rules::default() };
    let ctx = Context { rules, words: &crate::words::StandIn, ignore: &empty, learned: &empty, suggestions: false, can_edit: true };
    core.on_key(Key::Enter, false, &ctx);
    for c in "are you there".chars() {
        core.trust();
        core.on_key(Key::Char(c), false, &ctx);
    }
    assert_eq!(core.on_key(Key::Enter, false, &ctx).edit, None);
}

#[test]
fn picking_a_name_with_a_space() {
    for (keys, picked) in [
        ("ask @leon sm\n", true), ("ask @leon van sm\n", true), ("@leon \n", true), ("@leon\n", true),
        ("ask @leon to be there\n", false), ("ask @leon, ok\n", false), ("so @leon sm. ok\n", false), ("@leon\tso\n", false), ("so ok\n", false),
    ] {
        let mut s = sim();
        s.t(keys);
        s.screen = "ask @leon smith ".into();
        let start = if picked { "nice" } else { "Nice" };
        assert_eq!(s.t("nice ").screen, format!("ask @leon smith {start} "), "{keys:?}");
    }
    assert_eq!(marking("are you there @leon sm\n").screen, "are you there @leon sm\n");
    assert_eq!(marking("are you there @leon and with sam\n").screen, "are you there @leon and with sam?\n");
}

#[test]
fn holding_backspace_is_not_an_undo_to_learn() {
    let mut s = sim();
    s.t("so its helq ");
    assert_eq!(s.screen, "so it's hello ");
    s.t("<");
    assert_eq!(s.screen, "so its hello ");
    for _ in 0..3 {
        s.key_repeat(Key::Backspace, true);
        assert!(!s.last.swallow && s.last.edit.is_none());
    }
    assert_eq!(s.screen, "so its hel");
    s.t("lo its a ");
    assert_eq!((s.screen.as_str(), s.undone.len()), ("so its hello it's a ", 0), "nor is the fix left alone from now on");

    // Pressed again straight away to delete the word: not learned, but not made again in this run either.
    let mut s = sim();
    s.t("so helq <<<<<<helq ");
    assert_eq!((s.screen.as_str(), s.undone.len()), ("so helq ", 0));

    // A real undo counts with the next key, whatever that is.
    for key in [Key::Char('x'), Key::Enter, Key::Tab, Key::Reset, Key::Dead] {
        let mut s = sim();
        s.t("so helq <");
        assert!(s.undone.is_empty());
        s.key(key);
        assert_eq!(s.undone, ["helq"]);
        s.t("x<<");
        assert_eq!(s.undone.len(), 1);
    }
}

#[test]
fn enter_twice_when_nothing_was_sent() {
    let mut s = marking("are you there\n");
    s.screen.pop();
    assert_eq!(s.t("\n").screen, "are you there?\n");
}

#[test]
fn no_mark_on_commands_names_and_addresses() {
    for t in ["/me are you there\n", "!play are you there\n", "git add the file\n", "are you there :smi\n", "are you there @ann\n", "are you at a.com\n"] {
        let mut s = Sim::new();
        s.rules = Rules { enter_full_stop: true, capitals: false, ..Rules::default() };
        assert_eq!(s.t(t).screen, t);
    }
}

#[test]
fn saving_and_loading_at_the_same_time() {
    let f = Folder::new("threads");
    settings::load(&f.0).unwrap();
    std::thread::scope(|t| {
        for n in 0..4 {
            let dir = &f.0;
            t.spawn(move || (0..40).for_each(|i| add_typo(dir, &format!("w{n}x{i}"), "b").unwrap()));
        }
        t.spawn(|| (0..100).for_each(|_| drop(settings::load(&f.0).unwrap())));
    });
    assert_eq!(settings::load(&f.0).unwrap().typos.len(), 160);
}

/// The app changes its own text at random (autocorrect, emoji, focus moves). Only what the owner typed may be touched.
#[test]
fn apps_that_rewrite_text() {
    let words = ["its", "a", "form", "you", "hav", "e", "th", "ese", "ok"];
    let mut r: u64 = 0x1234_5678_9ABC_DEF1;
    let mut next = |n: usize| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r >> 20) as usize % n
    };
    for _ in 0..20000 {
        let mut s = sim();
        s.t("so ");
        let mut log = String::from("so ");
        for _ in 0..12 {
            let w = words[next(words.len())];
            if next(4) == 0 {
                s.screen = ["zz ", "", "zz its ", "zz hav ", "form ", "qits "][next(6)].into();
                log += &format!("[{}]", s.screen);
            }
            let before = s.screen.clone();
            s.t(w).t(" ");
            log += &format!("{w} ");
            let plain = |t: &str| t.replace("it's", "its").replace("from", "form").replace("have", "hav e").replace("these", "th ese");
            assert_eq!(plain(&s.screen), plain(&format!("{before}{w} ")), "{log:?}");
        }
    }
}
