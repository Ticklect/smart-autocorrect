//! Offline bigram counts. IDs are in decreasing order of word frequency.
//! Each four-byte row entry is a little-endian successor ID and count.
use std::collections::{HashMap, HashSet};

const PAIRS: &[u8] = include_bytes!("../data/pairs.bin");

struct Word {
    text: &'static str,
    count: u32,
    offset: usize,
    len: usize,
    alternatives: Vec<u16>,
}

pub(super) struct Context {
    ids: HashMap<&'static str, u16>,
    words: Vec<Word>,
    protected: HashSet<String>,
    names: HashSet<String>,
}

impl Context {
    pub(super) fn new() -> Self {
        let mut ids = HashMap::new();
        let mut words = Vec::new();
        for line in include_str!("../data/vocab.tsv").lines() {
            let mut fields = line.split_ascii_whitespace();
            let text = fields.next().unwrap();
            ids.insert(text, words.len() as u16);
            words.push(Word {
                text,
                count: fields.next().unwrap().parse().unwrap(),
                offset: fields.next().unwrap().parse().unwrap(),
                len: fields.next().unwrap().parse().unwrap(),
                alternatives: fields.map(|id| id.parse().unwrap()).collect(),
            });
        }
        let protected = include_str!("../data/chat.txt")
            .split_ascii_whitespace()
            .chain(include_str!("../data/tech.txt").split_ascii_whitespace())
            .map(str::to_ascii_lowercase)
            .collect();
        Self {
            ids,
            words,
            protected,
            names: include_str!(concat!(env!("OUT_DIR"), "/proper.txt"))
                .lines()
                .filter(|w| w.len() >= 3)
                .map(str::to_ascii_lowercase)
                .collect(),
        }
    }

    fn get(&self, word: &str) -> Option<&Word> {
        Some(&self.words[*self.ids.get(word)? as usize])
    }

    pub(super) fn count(&self, word: &str) -> u32 {
        self.get(word).map_or(0, |w| w.count)
    }

    pub(super) fn pair(&self, left: &str, right: &str) -> u32 {
        let (Some(row), Some(&id)) = (self.get(left), self.ids.get(right)) else {
            return 0;
        };
        let mut lo = 0;
        let mut hi = row.len;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let idx = row.offset + 4 * mid;
            match u16::from_le_bytes([PAIRS[idx], PAIRS[idx + 1]]).cmp(&id) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    return u16::from_le_bytes([PAIRS[idx + 2], PAIRS[idx + 3]]) as u32
                }
            }
        }
        0
    }

    pub(super) fn name(&self, word: &str) -> bool {
        self.names.contains(word)
    }

    pub(super) fn protected(&self, word: &str) -> bool {
        self.protected.contains(word)
    }

    pub(super) fn previous(&self, left: &str, word: &str, right: &str) -> Option<&'static str> {
        let l = self.pair(left, word);
        let r = self.pair(word, right);
        // Common contractions and homophones can need a correction even
        // when both spellings are independently frequent.
        let group: &[&str] = match word {
            "its" | "it's" => &["its", "it's"],
            "your" | "you're" => &["your", "you're"],
            "their" | "there" | "they're" => &["there", "their", "they're"],
            "then" | "than" => &["then", "than"],
            "too" | "to" => &["too", "to"],
            "we're" | "were" => &["were", "we're"],
            "lose" | "loose" => &["lose", "loose"],
            "of" if matches!(left, "could" | "would" | "should" | "might" | "must") => {
                return (self.pair("have", right) >= 4 && right != "course").then_some("have")
            }
            "form" | "from" => &["form", "from"],
            "of" | "have" => &["of", "have"],
            _ => &[],
        };
        // After a ditransitive, "send your a ..." needs an object pronoun.
        if word == "your"
            && matches!(right, "a" | "an" | "the")
            && matches!(
                left,
                "send"
                    | "sent"
                    | "sending"
                    | "show"
                    | "showed"
                    | "showing"
                    | "give"
                    | "gave"
                    | "giving"
                    | "bring"
                    | "brought"
                    | "get"
                    | "got"
                    | "buy"
                    | "bought"
                    | "tell"
                    | "told"
                    | "offer"
                    | "offered"
                    | "wish"
                    | "wishing"
            )
        {
            return Some("you");
        }
        let common = match word {
            "on" | "in" | "one" => &["on", "in", "one"][..],
            "of" | "if" | "or" => &["of", "or", "if"],
            "the" | "they" | "then" | "them" => &["the", "they", "then"],
            "thee" => &["the", "these", "there"],
            "not" | "now" => &["not", "now"],
            "form" | "from" => &["form", "from"],
            "fro" if left != "and" => &["for", "from"],
            "your"
                if matches!(
                    right,
                    "are"
                        | "were"
                        | "can"
                        | "could"
                        | "should"
                        | "would"
                        | "will"
                        | "have"
                        | "had"
                        | "want"
                        | "need"
                        | "know"
                        | "see"
                        | "did"
                        | "do"
                        | "don't"
                        | "think"
                        | "like"
                        | "get"
                ) =>
            {
                &["you"]
            }
            _ => &[],
        };
        if !group.is_empty() {
            if let Some(candidate) = self.confusion(group, left, word, right, l, r) {
                return Some(candidate);
            }
        }
        if !common.is_empty() {
            return self.short_slip(common, left, word, right, l, r);
        }
        if !group.is_empty() || word == "fro" {
            return None;
        }
        if self.protected.contains(word)
            || self.name(word)
            || word.len() < 2
            || l > 0
            || r > 0
            || (word.len() == 2 && self.get(word).is_some())
            || left == "^"
            || left == right
        {
            return None;
        }
        // Sparse neighbours are normal around inflected and technical nouns.
        // Never use two absent pairs alone to singularise or shorten them.
        if word.len() >= 5 && self.get(word).is_some() {
            return None;
        }
        let mut best = 0.;
        let mut second = 0.;
        let mut winner = None;
        let mut consider = |alt: &'static str| {
            // A frequent article, preposition or auxiliary can appear
            // on both sides by chance. Do not shorten an established
            // word to one of these using frequency alone.
            if self.name(alt)
                || (alt.len() < word.len()
                    && self.get(word).is_some()
                    && (self.count(alt) < 100_000 || self.count(word) >= 50))
            {
                return;
            }
            let a = self.pair(left, alt);
            let b = self.pair(alt, right);
            let threshold = if self.count(word) < 50 { 18 } else { 60 };
            if a < threshold || b < threshold || alt.len() < 2 || alt == left || alt == right {
                return;
            }
            let score = a as f64 * b as f64 / (self.count(alt) + 500) as f64;
            if score > best {
                second = best;
                best = score;
                winner = Some(alt);
            } else {
                second = second.max(score);
            }
        };
        if let Some(entry) = self.get(word) {
            for &id in &entry.alternatives {
                consider(self.words[id as usize].text);
            }
        } else if word.len() <= 12 && word.bytes().all(|c| c.is_ascii_lowercase()) {
            let mut swapped = word.as_bytes().to_vec();
            for i in 1..word.len() {
                swapped.swap(i - 1, i);
                if let Some(alt) = self.get(std::str::from_utf8(&swapped).unwrap()) {
                    consider(alt.text);
                }
                swapped.swap(i - 1, i);
            }
        }
        let prior = (l + 1) as f64 * (r + 1) as f64 / (self.count(word) + 500) as f64;
        if best > 20. * second && best > 500. * prior {
            winner
        } else {
            None
        }
    }

    // Common function words have many valid readings even at one edit.
    // Require independent support on both sides, a large likelihood gain
    // over the original, and no plausible competing repair.
    fn short_slip(
        &self,
        group: &[&'static str],
        left: &str,
        word: &str,
        right: &str,
        l: u32,
        r: u32,
    ) -> Option<&'static str> {
        let article = matches!(word, "they" | "thee" | "then")
            && matches!(
                left,
                "in" | "on"
                    | "under"
                    | "over"
                    | "of"
                    | "to"
                    | "at"
                    | "by"
                    | "with"
                    | "for"
                    | "from"
                    | "into"
                    | "through"
                    | "around"
                    | "about"
            );
        if left == "^"
            || (word == "them" && l > 25)
            || left == right
            || (!article && word != "your" && l != 0 && r != 0)
            || (r > 100 && word != "your")
            || (word == "or" && r > 0)
            || (word == "if"
                && !matches!(
                    right,
                    "a" | "an"
                        | "the"
                        | "my"
                        | "your"
                        | "this"
                        | "those"
                        | "all"
                        | "his"
                        | "their"
                        | "our"
                        | "its"
                ))
        {
            return None;
        }
        let mut winner = None;
        let mut best = 0.;
        let mut other = 0.;
        for &alt in group {
            if alt == word || alt == left || alt == right {
                continue;
            }
            let a = self.pair(left, alt);
            let b = self.pair(alt, right);
            let gain = (a + 1) as f64 * (b + 1) as f64 * (self.count(word) + 500) as f64
                / ((l + 1) as f64 * (r + 1) as f64 * (self.count(alt) + 500) as f64);
            if gain > best {
                other = best;
                best = gain;
                winner =
                    (a >= 25 && b >= 25 && a >= 15 * (l + 1) && b >= 15 * (r + 1)).then_some(alt);
            } else {
                other = other.max(gain);
            }
        }
        if word == "thee" && winner != Some("the") {
            return None;
        }
        let threshold = match word {
            _ if article => 250.,
            "thee" => 30.,
            "then" | "them" | "or" | "if" | "now" | "not" | "one" => 5000.,
            "fro" => 35.,
            "your" => 100.,
            _ => 700.,
        };
        let margin = if word == "one" { 40. } else { 8. };
        if best >= threshold && best >= margin * other {
            winner
        } else {
            None
        }
    }

    fn contraction(
        &self,
        left: &str,
        word: &str,
        right: &str,
        original: (u32, u32),
        changed: (u32, u32),
    ) -> bool {
        let (l, r) = original;
        let (a, b) = changed;
        // A noun phrase can extend beyond the one available following word.
        // Protect possessive readings such as "its real impact", "your right
        // hand", "its only option", and "your working hours".
        if matches!(
            right,
            "own"
                | "only"
                | "real"
                | "first"
                | "last"
                | "most"
                | "best"
                | "right"
                | "main"
                | "new"
                | "original"
                | "current"
                | "usual"
                | "full"
        ) || matches!(
            left,
            "of" | "at"
                | "from"
                | "with"
                | "by"
                | "in"
                | "for"
                | "has"
                | "lost"
                | "had"
                | "on"
                | "using"
                | "under"
                | "to"
                | "per"
                | "without"
                | "during"
        ) {
            return false;
        }
        let clause = matches!(
            left,
            "think"
                | "thought"
                | "guess"
                | "hope"
                | "if"
                | "when"
                | "because"
                | "sure"
                | "whether"
                | "believe"
                | "maybe"
                | "why"
                | "since"
                | "unless"
                | "though"
                | "seems"
                | "yeah"
                | "well"
                | "probably"
                | "assuming"
                | "until"
                | "apparently"
                | "where"
        );
        if word == "your"
            && (matches!(right, "or" | "and" | "all" | "have" | "do" | "growing")
                || (right.ends_with("ed") && b < 5)
                || (matches!(right, "a" | "the" | "an") && a == 0 && l > 0 && !clause))
        {
            return false;
        }
        // "its so slow" is never a possessive; "your so" can be a slip for "you".
        if right == "so" {
            return clause || word == "its";
        }
        if word == "its"
            && left == "^"
            && matches!(right, "keep" | "keeps" | "probs" | "prob" | "gonna")
        {
            return true;
        }
        let strong = matches!(
            right,
            "a" | "an"
                | "the"
                | "not"
                | "been"
                | "just"
                | "already"
                | "probably"
                | "still"
                | "definitely"
                | "really"
                | "also"
                | "because"
                | "almost"
                | "gonna"
                | "kinda"
                | "actually"
                | "basically"
                | "apparently"
                | "obviously"
                | "currently"
                | "certainly"
                | "literally"
                | "usually"
                | "nearly"
                | "finally"
                | "exactly"
        );
        if strong {
            return clause
                || left == "^"
                || l == 0
                || a >= l
                || (word == "its" && matches!(right, "a" | "an" | "the" | "not" | "been"));
        }
        if word == "your"
            && matches!(
                right,
                "good"
                    | "great"
                    | "pretty"
                    | "normal"
                    | "hard"
                    | "working"
                    | "running"
                    | "better"
                    | "important"
                    | "like"
                    | "kind"
            )
            && !clause
        {
            return false;
        }
        if clause || left == "^" || a > 3 * (l + 1) {
            if matches!(
                right,
                "ok" | "okay"
                    | "gotta"
                    | "supposed"
                    | "worth"
                    | "true"
                    | "easy"
                    | "difficult"
                    | "ready"
                    | "enough"
                    | "wrong"
                    | "going"
                    | "trying"
                    | "getting"
                    | "coming"
                    | "waiting"
                    | "talking"
                    | "doing"
                    | "done"
                    | "growing"
                    | "being"
            ) || (clause
                && matches!(
                    right,
                    "nice"
                        | "hard"
                        | "good"
                        | "pretty"
                        | "kind"
                        | "great"
                        | "fun"
                        | "like"
                        | "working"
                        | "running"
                        | "fine"
                        | "different"
                        | "weird"
                        | "cool"
                        | "staying"
                        | "playing"
                        | "saying"
                ))
            {
                return true;
            }
            // Generalise to uncommon predicates without maintaining a list
            // of adjectives. Compare predicative and attributive usage.
            let predicate = self.pair(if word == "its" { "is" } else { "are" }, right);
            if predicate >= 8
                && predicate >= 3 * (self.pair("the", right) + 1)
                && r <= 2
                && (clause
                    || (b >= 5 && left != "^")
                    || (right.ends_with("ing") && right.len() > 5 && b > 0))
            {
                return true;
            }
        }
        if word == "its" {
            b >= 8
                && b >= 12 * (r + 1)
                && (clause || left == "^" || (a >= l && a > 0) || (l == 0 && b >= 100))
        } else {
            b >= 12 && b >= 15 * (r + 1) && (clause || left == "^" || (a >= l && a > 0))
        }
    }

    fn confusion(
        &self,
        group: &[&'static str],
        left: &str,
        word: &str,
        right: &str,
        l: u32,
        r: u32,
    ) -> Option<&'static str> {
        // P(candidate | left) * P(right | candidate), with smoothing to
        // avoid trusting a single unseen pair. Demand a clear lead over
        // the unchanged input and over any third reading.
        let mut winner = None;
        for &alt in group {
            if alt == word {
                continue;
            }
            let a = self.pair(left, alt);
            let b = self.pair(alt, right);
            let fits = match (word, alt) {
                ("it's", "its") if right == "own" => true,
                ("were", "we're") if left == "^" && right.ends_with("ing") => b >= 12 && b >= r / 2,
                ("lose", "loose") if matches!(left, "very" | "too" | "quite" | "so") => {
                    l == 0 && a >= 3 && b >= 3
                }
                ("its", "it's") | ("your", "you're") => {
                    self.contraction(left, word, right, (l, r), (a, b))
                }
                ("there" | "their", "they're") => {
                    b >= 30 && b >= 15 * (r + 1) && (left == "^" || a >= l)
                }
                ("then", "than") => {
                    // A name or app after a clear comparative has no pair data at all.
                    a >= 30
                        && a >= 30 * (l + 1)
                        && (b >= 2 || (b == 0 && r == 0 && a >= 100))
                        && (left.ends_with("er") || matches!(left, "more" | "less" | "worse"))
                }
                ("there", "their")
                    if matches!(left, "on" | "to" | "from" | "with" | "for" | "of" | "use")
                        && matches!(
                            right,
                            "pc" | "launcher" | "game" | "phone" | "account" | "computer"
                                | "discord" | "server" | "screen" | "laptop" | "settings"
                                | "channel" | "website" | "app"
                        ) =>
                {
                    true
                }
                ("of", "have") => false,
                ("have", "of") => a >= 200 && b >= 200 && a >= 100 * (l + 1) && b >= 25 * (r + 1),
                ("to", "too") => b >= 100 && b >= 30 * (r + 1) && a >= 3,
                ("too", "to")
                    if matches!(left, "me" | "mine" | "you" | "them" | "us" | "her" | "him")
                        && matches!(
                            right,
                            "all" | "and" | "but" | "so" | "i" | "we" | "it" | "that" | "this"
                        ) =>
                {
                    false
                }
                ("too", "to") => b >= 100 && b >= 60 * (r + 1) && a >= 30 * (l + 1),
                ("form", "from") => {
                    left != "and"
                        && (a >= 50 || r == 0)
                        && a >= 15 * (l + 1)
                        && b >= 8
                        && b >= 5 * (r + 1)
                }
                _ => {
                    let gain = (a + 1) as f64 * (b + 1) as f64 * (self.count(word) + 500) as f64
                        / ((l + 1) as f64 * (r + 1) as f64 * (self.count(alt) + 500) as f64);
                    a >= 4 && b >= 4 && gain >= 150. && (l == 0 || r == 0)
                }
            };
            if fits {
                if winner.is_some() {
                    return None;
                }
                winner = Some(alt);
            }
        }
        winner
    }
}

#[cfg(test)]
mod tests {
    use crate::Engine;
    #[test]
    fn short_words_need_support_on_both_sides() {
        let engine = Engine::new();
        for (left, word, next, want) in [
            ("in", "they", "world", "the"),
            ("on", "then", "other", "the"),
            ("give", "your", "a", "you"),
            ("thank", "your", "for", ""),
            ("send", "your", "the", "you"),
            ("thanks", "fro", "your", "for"),
            ("each", "form", "of", ""),
            ("back", "and", "forth", ""),
            ("and", "fro", "in", ""),
            ("me", "too", "all", ""),
            ("the", "wines", "on", ""),
            ("a", "pact", "of", ""),
            ("the", "monkey", "do", ""),
            ("press", "conferences", "in", ""),
            ("if", "your", "trying", "you're"),
            ("think", "its", "kinda", "it's"),
            ("using", "its", "own", ""),
            ("in", "its", "current", ""),
            ("with", "your", "working", ""),
            ("use", "your", "right", ""),
        ] {
            assert_eq!(
                engine.correct_previous(Some(left), word, next).as_deref(),
                (!want.is_empty()).then_some(want),
                "{left} {word} {next}"
            );
        }
        for (left, word, right, want) in [
            (Some("speed"), "its", "so", "it's"),
            (None, "its", "so", "it's"),
            (None, "its", "keep", "it's"),
            (Some("earn"), "its", "keep", ""),
            (Some("sure"), "its", "right", ""),
            (Some("match"), "its", "checkpoints", ""),
            (Some("read"), "its", "output", ""),
            (Some("faster"), "then", "freesync", "than"),
            (Some("launcher"), "then", "and", ""),
            (Some("later"), "then", "freesync", ""),
            (Some("on"), "there", "launcher", "their"),
            (Some("to"), "there", "pc", "their"),
            (Some("in"), "there", "make", ""),
            (Some("is"), "there", "any", ""),
        ] {
            assert_eq!(
                engine.correct_previous(left, word, right).as_deref(),
                (!want.is_empty()).then_some(want),
                "{left:?} {word} {right}"
            );
        }
        for right in ["real", "only", "own", "best"] {
            assert_eq!(
                engine.correct_previous(None, "its", right),
                None,
                "its {right}"
            );
        }
    }
}
