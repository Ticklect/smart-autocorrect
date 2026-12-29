//! Conservative end marks for short, unpunctuated chat messages.
use super::{plain_word, Engine};

fn auxiliary(w: &str) -> bool {
    matches!(
        w,
        "is" | "are"
            | "am"
            | "was"
            | "were"
            | "has"
            | "have"
            | "had"
            | "do"
            | "does"
            | "did"
            | "will"
            | "would"
            | "shall"
            | "should"
            | "can"
            | "could"
            | "may"
            | "might"
            | "must"
            | "haven't"
            | "hasn't"
            | "hadn't"
            | "isn't"
            | "aren't"
            | "wasn't"
            | "weren't"
            | "don't"
            | "doesn't"
            | "didn't"
            | "can't"
            | "won't"
            | "wouldn't"
            | "shouldn't"
            | "couldn't"
    )
}

fn subject(w: &str) -> bool {
    matches!(
        w,
        "i" | "we"
            | "you"
            | "he"
            | "she"
            | "it"
            | "they"
            | "this"
            | "that"
            | "these"
            | "those"
            | "there"
            | "everyone"
            | "someone"
            | "nobody"
    )
}

fn determiner(w: &str) -> bool {
    matches!(
        w,
        "the" | "a" | "an" | "my" | "our" | "your" | "its" | "their" | "his" | "her"
    )
}

fn verb(w: &str) -> bool {
    auxiliary(w)
        || matches!(
            w,
            "think"
                | "know"
                | "want"
                | "need"
                | "like"
                | "love"
                | "hate"
                | "hope"
                | "feel"
                | "believe"
                | "guess"
                | "mean"
                | "got"
                | "get"
                | "went"
                | "came"
                | "put"
                | "took"
                | "made"
                | "sent"
                | "found"
                | "bought"
                | "said"
                | "saw"
                | "left"
                | "work"
                | "works"
                | "seems"
                | "looks"
                | "runs"
                | "keeps"
                | "makes"
                | "needs"
                | "takes"
                | "feels"
                | "sounds"
                | "happens"
                | "lets"
                | "play"
                | "use"
                | "see"
                | "go"
                | "live"
                | "prefer"
                | "remember"
                | "understand"
                | "forgot"
                | "tried"
                | "ran"
                | "gave"
                | "read"
                | "lost"
                | "won"
        )
        || (w.len() >= 5 && w.ends_with("ed"))
}

// Normalisation is local to sentence recognition. For example "ur" can
// introduce a question's noun phrase without changing what the user typed.
fn casual(word: &str) -> &str {
    match word {
        "u" => "you",
        "ur" => "your",
        "r" => "are",
        "im" => "i'm",
        "dont" => "don't",
        "didnt" => "didn't",
        "doesnt" => "doesn't",
        "isnt" => "isn't",
        "arent" => "aren't",
        "wasnt" => "wasn't",
        "werent" => "weren't",
        "cant" => "can't",
        "wont" => "won't",
        "wouldnt" => "wouldn't",
        "couldnt" => "couldn't",
        "shouldnt" => "shouldn't",
        "whats" => "what's",
        "wheres" => "where's",
        "hows" => "how's",
        "whos" => "who's",
        "thats" => "that's",
        "ive" => "i've",
        "havent" => "haven't",
        "hasnt" => "hasn't",
        _ => word,
    }
}

fn tag(w: &[&str]) -> bool {
    let n = w.len();
    if n < 4 {
        return false;
    }
    let (prev, last) = (w[n - 2], w[n - 1]);
    match last {
        "right" => !matches!(
            prev,
            "all"
                | "the"
                | "a"
                | "my"
                | "your"
                | "his"
                | "her"
                | "our"
                | "their"
                | "its"
                | "on"
                | "to"
                | "turn"
                | "go"
                | "left"
                | "spelled"
                | "quite"
                | "it"
                | "that"
                | "sounds"
                | "looks"
                | "feel"
                | "feels"
                | "seems"
                | "absolutely"
                | "exactly"
                | "probably"
                | "always"
                | "you're"
                | "that's"
                | "be"
                | "you"
                | "just"
                | "were"
                | "was"
                | "is"
                | "are"
                | "am"
        ),
        "huh" | "eh" | "innit" | "yeah" => !matches!(prev, "and" | "but" | "say" | "said"),
        "correct" => {
            !auxiliary(prev)
                && !matches!(
                    prev,
                    "be" | "that's" | "it" | "the" | "to" | "looks" | "seems" | "you're"
                )
        }
        "i" | "we" | "you" | "he" | "she" | "it" | "they" | "there" => {
            prev.ends_with("n't") && auxiliary(prev)
        }
        _ => false,
    }
}

fn wh(s: &str) -> bool {
    matches!(
        s,
        "what"
            | "which"
            | "who"
            | "when"
            | "where"
            | "why"
            | "how"
            | "whose"
            | "whom"
            | "what's"
            | "where's"
            | "who's"
            | "how's"
            | "when's"
            | "why's"
    )
}

fn question(w: &[&str]) -> bool {
    let [first, second, ..] = *w else {
        return false;
    };
    if auxiliary(first) {
        if matches!((first, second), ("had", "nobody") | ("do", "anything")) {
            return false;
        }
        // "do it now" and "do that again" are instructions.
        if first == "do"
            && matches!(
                second,
                "it" | "that" | "this" | "these" | "those" | "the" | "your" | "my" | "a" | "an"
            )
        {
            return false;
        }
        return subject(second)
            || (w.len() >= 4 && determiner(second))
            || matches!(second, "anyone" | "anybody" | "somebody" | "anything");
    }
    if !wh(first) {
        return false;
    }
    if first.ends_with("'s") {
        return true;
    }
    if matches!(first, "how" | "what") && second == "about" {
        return w.len() >= 3;
    }
    if first == "what"
        && matches!(second, "kind" | "type" | "sort")
        && w.get(2) == Some(&"of")
        && w.len() >= 4
    {
        return true;
    }
    if first == "what" && second == "if" {
        return w.len() >= 4;
    }
    // "when I was ..." and "which is ..." often introduce subordinate clauses.
    if subject(second) || (first == "which" && auxiliary(second)) {
        return false;
    }
    if auxiliary(second) {
        return w.len() >= 3;
    }
    (matches!(first, "who" | "what") && verb(second))
        || (matches!(first, "what" | "which" | "how" | "whose")
            && w.len() >= 4
            && w[2..w.len().min(6)].iter().any(|v| auxiliary(v)))
}

/// Something asked of a person ("open the window for me"). Web searches also
/// start with these verbs, so it takes a "me" or "it's ready" to be sure.
fn request(w: &[&str]) -> bool {
    let w = match w {
        ["ok" | "okay" | "yes" | "yeah" | "please" | "now" | "and" | "then", rest @ ..] => rest,
        w => w,
    };
    if w.len() < 4 || w.iter().any(|x| matches!(*x, "how" | "what" | "why" | "or")) {
        return false;
    }
    let wants = matches!(w[0], "i" | "we")
        && matches!(w[1], "want" | "need" | "don't")
        && (w[2] == "you" || w[1] == "don't" && matches!(w[2], "want" | "need") && w[3] == "you")
        && w[3..].contains(&"to")
        && !w[3..].windows(2).any(|p| matches!(p, ["can" | "do" | "will", "you"]));
    let verb = matches!(
        w[0],
        "open" | "show" | "find" | "run" | "install" | "make" | "start" | "send" | "tell"
            | "give" | "check" | "fix" | "play" | "launch" | "build" | "put"
    );
    let ready = w.windows(3).any(|p| {
        matches!(p, ["when" | "once", "it's" | "you're", "ready" | "done" | "finished"])
    });
    wants || verb && (ready || w.ends_with(&["for", "me"]))
}

pub(super) fn end(engine: &Engine, words: &[&str]) -> Option<char> {
    if words.len() < 2
        || words.iter().any(|w| {
            w.is_empty()
                || !plain_word(w)
                || w.starts_with('\'')
                || w.ends_with('\'')
                || w.contains("''")
        })
    {
        return None;
    }
    let lower: Vec<_> = words.iter().map(|w| w.to_ascii_lowercase()).collect();
    let all: Vec<_> = lower.iter().map(|s| casual(s)).collect();
    let w = match all.as_slice() {
        ["yeah" | "yes" | "no" | "actually" | "honestly" | "personally" | "usually"
        | "sometimes" | "anyway" | "anyways", rest @ ..]
            if rest.len() >= 5 =>
        {
            rest
        }
        ["so" | "and" | "or" | "but" | "well" | "oh", rest @ ..] if rest.len() >= 3 => rest,
        words => words,
    };
    let (first, second, last) = (w[0], w[1], *w.last()?);
    if engine.ignore.contains(lower.last()?.as_str()) {
        return None;
    }
    if tag(w) && (subject(first) || determiner(first) || first.contains('\'') || question(w)) {
        return Some('?');
    }
    let direct = question(w)
        || (first == "if"
            && (3..w.len().saturating_sub(2)).any(|i| {
                (wh(w[i]) && auxiliary(w[i + 1]) && subject(w[i + 2]))
                    || (matches!(w[i], "would" | "could" | "will" | "do" | "can")
                        && w[i + 1] == "you")
            }));
    let calendar = matches!(
        last,
        "monday"
            | "tuesday"
            | "wednesday"
            | "thursday"
            | "friday"
            | "saturday"
            | "sunday"
            | "halloween"
            | "christmas"
    );
    let language = matches!(
        last,
        "english"
            | "french"
            | "spanish"
            | "chinese"
            | "german"
            | "italian"
            | "japanese"
            | "russian"
            | "portuguese"
            | "korean"
            | "arabic"
    );
    if (engine.context.name(last) && !(direct && (calendar || language)))
        || matches!(
            last,
            "tom"
                | "mark"
                | "bill"
                | "will"
                | "rose"
                | "jack"
                | "ben"
                | "mike"
                | "josh"
                | "bob"
                | "rob"
                | "grace"
                | "matt"
                | "pat"
                | "harry"
                | "joe"
                | "june"
                | "sam"
                | "jake"
                | "chase"
                | "hope"
        )
        || engine.context.protected(last)
            && !(direct
                && matches!(
                    last,
                    "do" | "don't" | "can't" | "it" | "from" | "for" | "to"
                ))
        || !engine.known.contains(last)
        || determiner(last) && last != "her"
        || !(direct && matches!(last, "from" | "for" | "to" | "with" | "then" | "of"))
            && matches!(
                last,
                "and"
                    | "but"
                    | "or"
                    | "if"
                    | "because"
                    | "when"
                    | "while"
                    | "than"
                    | "then"
                    | "with"
                    | "from"
                    | "for"
                    | "of"
                    | "to"
                    | "very"
                    | "just"
                    | "lol"
                    | "ok"
                    | "okay"
                    | "haha"
                    | "yeah"
                    | "nah"
            )
    {
        return None;
    }
    if direct && first == "if" {
        return Some('?');
    }
    if !direct && request(w) {
        return Some('.');
    }
    if matches!(
        first,
        "hi" | "hello"
            | "hey"
            | "yo"
            | "thanks"
            | "thank"
            | "please"
            | "ok"
            | "okay"
            | "yeah"
            | "yes"
            | "no"
            | "nah"
            | "yep"
            | "nope"
            | "lol"
            | "nice"
            | "sorry"
            | "open"
            | "show"
            | "search"
            | "find"
            | "run"
            | "install"
            | "delete"
            | "create"
            | "write"
            | "make"
            | "start"
            | "stop"
            | "send"
            | "tell"
            | "help"
            | "turn"
            | "set"
            | "add"
            | "remove"
            | "change"
            | "fix"
            | "give"
            | "check"
            | "explain"
            | "list"
            | "play"
            | "git"
            | "npm"
            | "cargo"
            | "python"
            | "node"
            | "sudo"
            | "echo"
            | "if"
            | "while"
            | "return"
            | "const"
            | "let"
            | "var"
            | "select"
    ) {
        return None;
    }
    if direct {
        // "what is important is ..." is a statement with a free relative.
        if matches!(first, "what" | "what's") && w[2..].windows(2).any(|x| x == ["is", "that"]) {
            return None;
        }
        return Some('?');
    }
    // A trailing direct question can follow a greeting or statement in
    // the same message. Embedded questions lack subject-verb inversion.
    for i in 2..w.len().saturating_sub(2) {
        let tail = &w[i..];
        if (wh(w[i]) && auxiliary(w[i + 1]) && matches!(w[i + 2], "you" | "we" | "i"))
            || (matches!(w[i], "did" | "do" | "are" | "have" | "can" | "would")
                && w[i + 1] == "you"
                && !matches!(
                    w[i - 1],
                    "so" | "as"
                        | "than"
                        | "that"
                        | "only"
                        | "how"
                        | "why"
                        | "what"
                        | "when"
                        | "where"
                        | "if"
                        | "neither"
                ))
            || (matches!(w[i], "is" | "was")
                && matches!(w[i + 1], "it" | "this" | "that")
                && matches!(
                    w[i + 2],
                    "good"
                        | "true"
                        | "possible"
                        | "working"
                        | "ok"
                        | "okay"
                        | "worth"
                        | "still"
                        | "a"
                        | "the"
                ))
        {
            return question(tail).then_some('?');
        }
    }
    if wh(last)
        || w.ends_with(&["and", "you"])
        || w.ends_with(&["about", "you"])
        || w.ends_with(&["or", "not"])
    {
        return None;
    }
    let addressed = matches!(first, "i" | "i'm" | "i'll" | "we" | "we're" | "we'll")
        && matches!(last, "you" | "your" | "yours")
        && matches!(
            w[w.len() - 2],
            "with"
                | "for"
                | "to"
                | "from"
                | "help"
                | "tell"
                | "told"
                | "saw"
                | "see"
                | "love"
                | "miss"
                | "show"
                | "like"
                | "thank"
                | "call"
                | "sent"
                | "send"
        );
    if (!addressed
        && w.iter().any(|word| {
            matches!(
                *word,
                "you" | "your" | "you're" | "yours" | "you've" | "you'll"
            )
        }))
        || w.iter()
            .any(|word| matches!(*word, "assuming" | "guessing" | "maybe" | "wondering"))
        || matches!(all[0], "so" | "oh")
        || matches!((first, second), ("i", "thought" | "assume" | "suppose"))
        || auxiliary(first)
        || wh(first)
        || matches!(
            (first, second),
            ("i", "done" | "mean" | "wonder" | "guess") | ("i'm", "guessing" | "sure")
        )
        || w.ends_with(&["i", "swear"])
        || w.ends_with(&["i", "guess"])
        || w.ends_with(&["i", "think"])
        || w.windows(2).any(|pair| {
            matches!(
                pair,
                [
                    "is" | "was" | "were" | "do" | "did" | "can" | "are",
                    "they" | "we" | "he" | "she" | "this" | "there"
                ]
            )
        })
        || w.windows(2).any(|pair| {
            matches!(
                pair,
                [
                    "then",
                    "add"
                        | "remove"
                        | "try"
                        | "do"
                        | "put"
                        | "use"
                        | "open"
                        | "click"
                        | "make"
                        | "change"
                        | "set"
                        | "run"
                ]
            )
        })
    {
        return None;
    }
    // Avoid reading two adjacent utterances as a single statement.
    if (2..w.len())
        .any(|i| (wh(w[i]) || matches!(w[i - 1], "but" | "and" | "so")) && question(&w[i..]))
    {
        return None;
    }
    if w.len() < 4 {
        return None;
    }
    if first == "its"
        && matches!(
            second,
            "a" | "the"
                | "an"
                | "not"
                | "just"
                | "been"
                | "already"
                | "probably"
                | "still"
                | "really"
        )
    {
        return Some('.');
    }
    if matches!(
        first,
        "i'm"
            | "i've"
            | "i'll"
            | "i'd"
            | "you're"
            | "we're"
            | "they're"
            | "it's"
            | "that's"
            | "there's"
            | "he's"
            | "she's"
            | "we've"
            | "we'll"
            | "you'll"
            | "they'll"
    ) {
        return Some('.');
    }
    // Look for a subject and a finite verb early in the line, not merely
    // a later relative clause within a noun phrase.
    let mut pos = if subject(first) {
        1
    } else if determiner(first) {
        2
    } else if engine.context.name(first) {
        1
    } else {
        return None;
    };
    // Allow one modifier in a noun phrase ("my new phone is ...").
    if pos == 2
        && w.len() >= 5
        && !verb(w[pos])
        && !subject(w[pos])
        && !wh(w[pos])
        && auxiliary(w[3])
    {
        pos += 1;
    }
    while pos < w.len()
        && matches!(
            w[pos],
            "really"
                | "already"
                | "just"
                | "still"
                | "always"
                | "never"
                | "also"
                | "probably"
                | "only"
                | "actually"
                | "finally"
                | "usually"
                | "definitely"
        )
    {
        pos += 1;
    }
    if pos + 1 >= w.len() {
        return None;
    }
    (verb(w[pos])
        || (matches!(first, "i" | "we" | "you" | "he" | "she" | "it" | "they")
            && engine.context.pair(first, w[pos]) >= 15
            && !matches!(
                w[pos],
                "and"
                    | "or"
                    | "of"
                    | "in"
                    | "on"
                    | "to"
                    | "from"
                    | "with"
                    | "for"
                    | "the"
                    | "at"
                    | "as"
                    | "about"
                    | "all"
                    | "both"
                    | "too"
            )))
    .then_some('.')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn informal_endings() {
        let engine = Engine::new();
        for (mark,lines) in [
            (Some('?'),&["that is the right folder name right","i picked the correct file right","u got the email right","r u ready","is ur game working","how r u","what kind of game","r u free on friday","u changed it didnt u","what about tomorrow","if it crashes can you restart it","so where are u from","that was great wasn't it"] as &[&str]),
            (Some('.'),&["i think we got it right","the old printer is working","i put it on the right","i can help you","we should call them tomorrow"]),
            (Some('.'),&["open the window for me","ok open the report when it's done","tell me when it's ready to eat","i don't want u to leave early","i need you to water the plants"]),
            (None,&["open the task manager","show me how to do it","fix windows update error","play a song for","tell me when","find a job near me","i want you","i done that but ut test again","it rained i swear","do it now","do that again","the wall before the second coat is painted first then add the second coat on the dry wall","when i was younger","you got the message","i wonder what happened"])
        ] {
            for line in lines {assert_eq!(engine.sentence_end(&line.split_whitespace().collect::<Vec<_>>()),mark,"{line}");}
        }
    }
}
