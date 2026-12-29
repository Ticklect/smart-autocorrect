//! Restrict joins to common grammatical pairs. Testing arbitrary splits
//! would turn many names and unfamiliar compounds into unrelated phrases.

fn pair(left: &str, right: &str) -> bool {
    match left {
        "i" | "we" | "they" | "you" => matches!(
            right,
            "think"
                | "know"
                | "want"
                | "need"
                | "have"
                | "can"
                | "could"
                | "would"
                | "will"
                | "should"
                | "just"
                | "really"
                | "love"
                | "like"
                | "mean"
                | "hope"
                | "feel"
                | "guess"
                | "wish"
                | "believe"
        ),
        "she" | "he" => matches!(
            right,
            "wants" | "needs" | "knows" | "thinks" | "has" | "was" | "said"
        ),
        "its" | "our" | "their" | "your" | "his" | "her" => right == "own",
        "them" | "us" => matches!(right, "all" | "both"),
        "this" | "that" => matches!(right, "was" | "will" | "would" | "could" | "should"),
        "there" => matches!(right, "are" | "was" | "were" | "will" | "would" | "should"),
        "what" | "when" | "where" | "why" | "how" => matches!(
            right,
            "did" | "does" | "would" | "should" | "can" | "could" | "are" | "was"
        ),
        "want" | "need" | "have" | "able" | "trying" | "going" => right == "to",
        "can" | "would" | "could" | "should" => matches!(right, "you" | "we" | "they"),
        "as" => matches!(right, "well" | "much" | "soon"),
        "at" => matches!(right, "all" | "least" | "first"),
        "in" => matches!(right, "front" | "fact" | "case"),
        "of" => right == "course",
        _ => false,
    }
}

pub(super) fn split(word: &str) -> Option<String> {
    if !(5..=13).contains(&word.len()) || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let mut result = None;
    for pos in 1..=6.min(word.len() - 2) {
        let (left, right) = word.split_at(pos);
        // A missing final doubled l is plausible in a function-word
        // pair, but require the completed pair to pass the same check.
        let completed;
        let right = if left.len() == 2 && right.ends_with('l') && !right.ends_with("ll") {
            completed = format!("{right}l");
            completed.as_str()
        } else {
            right
        };
        if pair(left, right) {
            if result.is_some() {
                return None;
            }
            let first = if left == "i" { "I" } else { left };
            result = Some(format!("{first} {right}"));
        }
    }
    result
}
