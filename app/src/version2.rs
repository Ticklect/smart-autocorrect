//! Tests for version 2, with made-up words (words::StandIn) and a pretend text box.
use crate::core::*;
use crate::punctuation::*;
use crate::regressions::Sim;

fn sim() -> Sim {
    let mut s = Sim::new();
    s.stand_in = true;
    s
}
fn typed(s: &str) -> String {
    sim().t(s).screen.clone()
}

#[test]
fn wrong_real_words() {
    assert_eq!(typed("so its a dog "), "so it's a dog ");
    assert_eq!(typed("so its a, "), "so it's a, ");
    assert_eq!(typed("so form you\n"), "so from you\n");
    // Capitals: at the start of a sentence, and as typed.
    assert_eq!(typed("ok\nits a dog "), "ok\nIt's a dog ");
    assert_eq!(typed("Done. its a dog "), "Done. It's a dog ");
    assert_eq!(typed("so Its a dog "), "so It's a dog ");
}

#[test]
fn the_smallest_edit() {
    let mut s = sim();
    s.t("so its a ");
    assert_eq!(s.last.edit, Some(Edit { backspaces: 3, text: "'s a".into() }));
    let mut s = sim();
    s.t("so hav e ");
    assert_eq!(s.last.edit, Some(Edit { backspaces: 2, text: "e".into() }));
}

#[test]
fn split_words() {
    assert_eq!(typed("so hav e it "), "so have it ");
    assert_eq!(typed("so (th ese) "), "so (these) ");
    assert_eq!(typed("Done. hav e it "), "Done. Have it ");
    assert_eq!(typed("so Th ese, "), "so These, ");
    // The first part was already fixed: only the stray rest goes.
    assert_eq!(typed("so havq e it "), "so have it ");
    // "the" came from "teh", so it is not turned into "these".
    assert_eq!(typed("so teh se "), "so the se ");
    // After joining, the word before is still looked at.
    let mut s = sim();
    s.t("so its th ese ");
    assert_eq!(s.screen, "so its these ");
}

#[test]
fn a_fixed_word_is_not_changed_again() {
    assert_eq!(typed("so teh world "), "so the world ");
    assert_eq!(typed("so the world "), "so this world ");
    // The word after it is finished twice, by the comma and by the space: an undo in between holds.
    assert_eq!(typed("so its a,< "), "so its a, ");
}

#[test]
fn never_back_over_punctuation_or_lines() {
    for same in [
        "so its, a ", "so its. a ", "so \"its\" a ", "so its (a ", "so its \"a\" ", "so its\ta ", "so its - a ", "so hav, e ", "so hav (e) ", "so its/x a ",
        "so @its a ",
    ] {
        let got = typed(same).to_lowercase();
        assert_eq!(got, same);
    }
    assert_eq!(typed("so its\na "), "so its\nA ");
    assert_eq!(typed("so hav\ne "), "so hav\nE ");
}

#[test]
fn not_into_words_to_leave_alone() {
    let mut s = sim();
    s.ignore.insert("its".into());
    s.ignore.insert("e".into());
    assert_eq!(s.t("so its a hav e ").screen, "so its a hav e ");
    let mut s = sim();
    s.learned.insert("its".into());
    s.learned.insert("form -> from".into());
    s.learned.insert("hav e -> have".into());
    assert_eq!(s.t("so its a form you hav e ").screen, "so its a form you hav e ");
    // An undone typo is left alone from both sides.
    let mut s = sim();
    s.t("so havq <");
    assert_eq!(s.t("e ").screen, "so havq e ");
}

#[test]
fn learned_spelling_still_gets_a_capital() {
    let mut s = sim();
    s.learned.insert("teh".into());
    assert_eq!(s.t("so teh ok. teh ").screen, "so teh ok. Teh ");
}

#[test]
fn undo_of_each_new_change() {
    for (keys, undone, after, key) in [
        ("so its a ", "so its a ", "so its a its a ", "its -> it's"),
        ("so form you ", "so form you ", "so form you its a ", "form -> from"),
        ("so hav e ", "so hav e ", "so hav e its a ", "hav e -> have"),
        ("so havq e ", "so have e ", "so have e its a ", "havq e -> have"),
    ] {
        let mut s = sim();
        s.t(keys).t("<");
        assert_eq!(s.screen, undone);
        assert_eq!(s.core.tracked(), undone);
        // Only that pair is left alone.
        let expect = if key.starts_with("its") { after.to_string() } else { after.replace("its", "it's") };
        assert_eq!(s.t("its a ").screen, expect);
        assert_eq!(s.undone, [key]);
    }
}

#[test]
fn undoing_a_pair_does_not_block_other_fixes_of_the_word() {
    struct Both;
    impl Words for Both {
        fn correct(&self, _: &str, _: Option<&str>) -> Option<String> {
            None
        }
        fn correct_previous(&self, _: Option<&str>, word: &str, next: &str) -> Option<String> {
            (word == "its").then(|| if next == "a" { "it's" } else { "is" }.to_string())
        }
    }
    let empty = WordSet::new();
    let ctx = Context { rules: Rules::default(), words: &Both, ignore: &empty, learned: &empty, suggestions: false, can_edit: true };
    let mut core = Core::new();
    let mut last = Outcome::default();
    let mut keys = |core: &mut Core, text: &str| {
        for c in text.chars() {
            last = core.on_key(if c == '<' { Key::Backspace } else { Key::Char(c) }, false, &ctx);
            if last.probe {
                let before = core.tracked().to_string();
                core.field_info(core.ticket(), Safe::Yes, Some(&before));
            }
        }
        core.tracked().to_string()
    };
    assert_eq!(keys(&mut core, "so its a <its a its b "), "so its a its a is b ");
}

#[test]
fn one_backspace_undoes_only_the_latest_change() {
    // One space fixed both the typo and the word before it.
    let mut s = sim();
    assert_eq!(s.t("so its helq ").screen, "so it's hello ");
    assert_eq!(s.t("<").screen, "so its hello ");
    assert_eq!(s.t("<").screen, "so its helq ");
    assert_eq!(s.t("x").undone, ["its -> it's", "helq"]);
    // Typing in between ends it.
    let mut s = sim();
    assert_eq!(s.t("so its helq <x<").screen, "so its hello ");
    assert_eq!(s.t("<").screen, "so its hello");
}

#[test]
fn only_word_fixes_in_checked_boxes_are_learned() {
    let mut s = sim();
    s.t("so i <ok  <done. ok <");
    assert_eq!(s.undone, [""; 0], "capitals and punctuation");
    // Apps where boxes are not checked.
    let mut core = Core::new();
    let empty = WordSet::new();
    let ctx = Context { rules: Rules::default(), words: &crate::words::StandIn, ignore: &empty, learned: &empty, suggestions: false, can_edit: true };
    for c in "so helq ".chars() {
        core.trust();
        core.on_key(Key::Char(c), false, &ctx);
    }
    core.trust();
    let out = core.on_key(Key::Backspace, false, &ctx);
    assert!(out.edit.is_some());
    core.on_key(Key::Reset, false, &ctx);
    assert!(core.take_undone().is_empty());
    assert_eq!(core.last_word(), None);
}

#[test]
fn a_reset_between_the_two_words() {
    for (keys, screen) in [("its ", "a "), ("hav ", "e ")] {
        let mut s = sim();
        s.t("so ").t(keys);
        s.key(Key::Reset); // a click, an arrow key, another window
        s.t(screen);
        assert_eq!(s.screen, format!("so {keys}{screen}"));
    }
}

#[test]
fn the_focus_moves_in_the_middle_without_a_reset() {
    for other_box in ["", "notes ", "dog its x ", "its"] {
        let mut s = sim();
        s.t("so its ");
        s.screen = other_box.into(); // the page moved the focus by itself
        s.t("a ");
        assert_eq!(s.last.edit, None, "{other_box:?}");
        assert_eq!(s.screen, format!("{other_box}a "));
    }
    // A password box: nothing at all.
    let mut s = sim();
    s.t("so its ");
    s.answer = Some(Safe::No);
    s.screen.clear();
    assert_eq!(s.t("a helq ").screen, "a helq ");
    s.key(Key::Reset);
    assert_eq!(s.core.last_word(), None);
}

#[test]
fn no_reaching_back_when_the_box_does_not_say_what_is_in_it() {
    let mut s = sim();
    s.answer = None;
    s.t("so x");
    s.core.field_info(s.core.ticket(), Safe::Yes, None);
    assert_eq!(s.t(" its a hav e helq ").screen, "so x its a hav e hello ");
}

#[test]
fn boxes_that_show_spaces_and_apostrophes_differently() {
    let mut s = sim();
    s.answer = None;
    s.t("don't its a");
    s.core.field_info(s.core.ticket(), Safe::Yes, Some("don\u{2019}t\u{a0}its\u{a0}a"));
    assert_eq!(s.t(" ").last.edit, Some(Edit { backspaces: 3, text: "'s a".into() }));
}

#[test]
fn fast_typing_through_changes_that_reach_back() {
    let burst = "its a helq th ese form you teh worqq hav e ".repeat(30);
    let ideal = "it's a hello these from you the world have ".repeat(30);
    assert_eq!(typed(&format!("so {burst}")), format!("so {ideal}"));
    // With late answers some changes are skipped, but nothing is lost, doubled or swapped.
    for lag in 1..12 {
        let mut s = sim();
        s.lag = lag;
        s.t("so ").t(&burst);
        let plain = |t: &str| {
            let t = t.replace("it's", "its").replace("from", "form").replace("these", "th ese").replace("hello", "helq");
            t.replace("world", "worqq").replace("the ", "teh ").replace("have", "hav e")
        };
        assert_eq!(plain(&s.screen), format!("so {burst}"), "{lag} keys late");
        assert!(s.screen.ends_with(s.core.tracked()));
    }
}

#[test]
fn only_typos_in_terminals_and_editors() {
    let mut s = sim();
    s.rules = Rules { enter_full_stop: true, ..Rules::default() }.only_typos();
    s.rules.enter_finishes = true; // terminals
    assert_eq!(s.t("so its a hav e helq\nare you there\n").screen, "so its a hav e hello\nare you there\n");
}

#[test]
fn each_switch() {
    let run = |change: fn(&mut Rules)| {
        let mut s = sim();
        change(&mut s.rules);
        s.t("so its a hav e helq ").screen.clone()
    };
    assert_eq!(run(|_| {}), "so it's a have hello ");
    assert_eq!(run(|r| r.real_words = false), "so its a have hello ");
    assert_eq!(run(|r| r.join = false), "so it's a hav e hello ");
    assert_eq!(run(|r| r.typos = false), "so it's a have helq ");
}

#[test]
fn the_mark_on_enter() {
    let run = |before: &str, keys: &str| {
        let mut s = sim();
        s.rules.enter_full_stop = true;
        s.screen = before.into();
        s.t(keys).screen.clone()
    };
    // An empty box is the start of a sentence, although nothing was pressed before.
    assert_eq!(run("", "are you there\n"), "are you there?\n");
    assert_eq!(run("", "are you teh\n"), "are you the?\n");
    assert_eq!(run("", "see you there tomorrow\nare you there\n"), "see you there tomorrow.\nAre you there?\n");
    assert_eq!(run("line one\n", "are you there\n"), "line one\nare you there?\n");
    assert_eq!(run("", "ok\nsure. are you there\n"), "ok\nSure. Are you there?\n");
    assert_eq!(run("", "see you\n"), "see you\n");
    // Something unknown came first.
    assert_eq!(run("they say ", "are you there\n"), "they say are you there\n");
}

#[test]
fn the_word_on_offer() {
    let offer = |s: &mut Sim| {
        s.key(Key::Reset); // holding Ctrl+Alt is one
        s.key(Key::Reset);
        s.core.last_word().map(|w| (w.typed.clone(), w.now.clone()))
    };
    let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
    for (keys, want) in [
        ("so wrod ", pair("wrod", "wrod")),
        ("so wrod, ", pair("wrod", "wrod")),
        ("so wrod", pair("wrod", "wrod")),
        ("so helq ", pair("helq", "hello")),
        ("so helq <", pair("helq", "helq")),
        ("so iwant ", pair("iwant", "I want")),
        ("so hav e ", pair("have", "have")),
        ("so its a ", pair("a", "a")),
        ("so wrod\n", pair("wrod", "wrod")),
        ("so see a.txt ", None),
    ] {
        let mut s = sim();
        assert_eq!(offer(s.t(keys)), want, "{keys:?}");
    }
    // Half a word, because what came before is not known.
    let mut s = sim();
    s.screen = "wr".into();
    assert_eq!(offer(s.t("od")), None);
    // Unknown boxes and password boxes, also after a good box.
    for bad in [Safe::Unknown, Safe::No] {
        let mut s = sim();
        s.t("so wrod ");
        s.key(Key::Reset);
        s.answer = Some(bad);
        assert_eq!(offer(s.t("so secret ")), None);
    }
}

#[test]
fn fixing_again_after_a_quick_add_or_reload() {
    let mut s = sim();
    s.t("so helq <teh <");
    s.core.fix_again(Some("helq"));
    assert_eq!(s.t("helq teh ").screen, "so helq teh hello teh ");
    s.core.fix_again(None);
    assert_eq!(s.t("teh ").screen, "so helq teh hello teh the ");
}

#[test]
fn random_typing_always_matches_the_screen() {
    let bits = [
        "its", "a", "form", "you", "hav", "e", "th", "ese", "havq", "helq", "teh", "worqq", "qqlot", "i", " ", " ", " ", " ", " ", "  ", ".", ",", "?",
        ")", "(", "\"", "'", "<", "<", "<<", "<<<<<", "\n", "\t", "x", "are",
    ];
    let mut r: u64 = 0x9E37_79B9_7F4A_7C15;
    for round in 0..6000 {
        let mut s = sim();
        s.suggestions = round % 5 == 0;
        s.rules.enter_full_stop = round % 2 == 0;
        s.lag = round % 4;
        let mut log = String::new();
        for _ in 0..50 {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            let bit = bits[(r >> 20) as usize % bits.len()];
            log += bit;
            // An undo must bring back exactly what was there, one change at a time.
            let before = s.screen.clone();
            s.t(bit);
            if s.last.edit.is_some() && !s.last.swallow && !bit.ends_with(['\n', '\t', '<']) && bit.chars().count() == 1 {
                let mut undone = 0;
                while { s.t("<"); s.last.swallow } {
                    undone += 1;
                }
                assert!((1..=2).contains(&undone), "{log:?}");
                // The last Backspace was an ordinary one and took the typed character (or reset the tracking).
                assert_eq!(s.screen, before, "{log:?}");
                log += "<<";
            }
            assert!(s.screen.ends_with(s.core.tracked()), "{log:?}\nscreen {:?}\ntracked {:?}", s.screen, s.core.tracked());
        }
    }
}

/// Prints what the real engine makes of whole sentences, to see that both halves fit together.
#[test]
#[ignore]
fn real_engine_sentences() {
    for text in [
        "ok its a nice day ", "I got it form you ", "i hav e it ", "your going to love it ", "is this you're car ", "see you there tomorrow\n",
        "are you coming tonight\n", "what time is it\n", "lol ok\n", "gg wp\n", "Its raining, its cold ", "the dog wagged its tail ", "alot of teh time ",
    ] {
        let mut s = Sim::new();
        s.rules.enter_full_stop = true;
        println!("{text:?} -> {:?}", s.t(text).screen);
    }
}

/// Types every line of the file named in REPLAY and writes what the screen shows, one line each, to REPLAY.out.
#[test]
#[ignore]
fn replay_file() {
    let file = std::env::var("REPLAY").unwrap();
    let mut out = String::new();
    for (i, line) in std::fs::read_to_string(&file).unwrap().replace('<', " ").lines().enumerate() {
        let mut s = Sim::new();
        s.rules.enter_full_stop = true;
        s.lag = i % 4;
        s.suggestions = i % 5 == 0;
        out += &s.t(line).t("\n").screen;
    }
    std::fs::write(file + ".out", out).unwrap();
}
