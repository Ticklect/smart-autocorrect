//! Decides whether a typed word is a typo and what it should be. No Windows code here.
mod context;
mod matcher;
mod sentence;
mod spacing;
use matcher::Matcher;
use std::collections::{HashMap, HashSet};

pub struct Engine {
    built_in: HashMap<&'static str, &'static str>,
    matcher: Matcher,
    context: context::Context,
    subtitle_only: HashSet<&'static str>,
    known: HashSet<&'static str>,
    user: HashMap<String, String>,
    ignore: HashSet<String>,
}

impl Engine {
    /// Built-in data only, embedded in the binary.
    pub fn new() -> Self {
        Self::from_list(include_str!("../data/typos.tsv"))
    }

    fn from_list(list: &'static str) -> Self {
        let built_in: HashMap<_, _> = list.lines().filter_map(|l| l.split_once('\t')).collect();
        let mut known: HashSet<_> = include_str!(concat!(env!("OUT_DIR"), "/known.txt"))
            .lines()
            .collect();
        // Counts contain transcription errors and inferred forms may miss
        // doubling (e.g. runing). Only literal words override a typo label.
        known.extend(
            include_str!(concat!(env!("OUT_DIR"), "/forms.txt"))
                .lines()
                .filter(|word| !built_in.contains_key(word)),
        );
        let counts: HashMap<_, u32> = include_str!("../data/freq.txt")
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter(|(word, _)| !built_in.contains_key(word))
            .map(|(word, n)| (word, n.parse().unwrap()))
            .collect();
        // The subtitle tail is useful for protecting rare input, but it
        // needs independent dictionary support to become a suggestion.
        let mut targets = HashMap::new();
        for (&word, &count) in &counts {
            if count >= 950 || known.contains(word) {
                targets.insert(word, count);
            }
        }
        // Some very rare subtitle spellings omit an interior letter of
        // a word thousands of times more frequent. Let the normal matcher
        // assess those unless supported by another source (including names).
        let mut omissions = HashSet::new();
        for (&word, &count) in &counts {
            if count < 300_000 || word.len() < 6 || !word.is_ascii() {
                continue;
            }
            for i in 1..word.len() - 1 {
                let mut shorter = word.to_owned();
                shorter.remove(i);
                if let Some((&key, &n)) = counts.get_key_value(shorter.as_str()) {
                    if n <= count / 2000 {
                        omissions.insert(key);
                    }
                }
            }
        }
        let subtitle_only = counts
            .keys()
            .copied()
            .filter(|w| !known.contains(w))
            .collect();
        known.extend(
            counts
                .keys()
                .copied()
                .filter(|word| !omissions.contains(word)),
        );
        for term in include_str!("../data/tech.txt").split_whitespace() {
            if let Some(&word) = known.get(term.to_ascii_lowercase().as_str()) {
                targets.entry(word).or_insert(2000);
            }
        }
        // Long dictionary words absent from subtitles are still useful for
        // clear one-edit matches. Never suggest an affix guess on its own.
        for word in include_str!(concat!(env!("OUT_DIR"), "/common.txt")).lines() {
            if !built_in.contains_key(word) {
                targets.entry(word).or_insert(64);
            }
        }
        Self {
            matcher: Matcher::new(targets),
            context: context::Context::new(),
            built_in,
            subtitle_only,
            known,
            user: HashMap::new(),
            ignore: HashSet::new(),
        }
    }

    /// User typos win over everything; ignored words are never changed. Replaces earlier user data.
    pub fn set_user(&mut self, typos: &[(String, String)], ignore: &[String]) {
        self.user = typos
            .iter()
            .map(|(a, b)| (a.to_lowercase(), b.clone()))
            .collect();
        self.ignore = ignore.iter().map(|w| w.to_lowercase()).collect();
    }

    /// `word` is one word without spaces; `prev` is the word before it, if known.
    /// None means leave it alone. The result already has the right capitals.
    pub fn correct(&self, word: &str, prev: Option<&str>) -> Option<String> {
        let key = word.to_lowercase();
        if self.ignore.contains(&key) {
            return None;
        }
        if let Some(to) = self.user.get(&key) {
            return replacement(word, to);
        }
        // Rare English words, but in everyday typing these are always contractions.
        if matches!(key.as_str(), "im" | "cant" | "wont") {
            return replacement(word, self.built_in.get(key.as_str())?);
        }
        if !plain_word(word) || self.known.contains(key.as_str()) {
            return None;
        }
        if let Some(to) = self.built_in.get(key.as_str()) {
            return replacement(word, to);
        }
        if word.len() <= 5 && word.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }
        // The dictionaries miss some plurals ("defaults", "teasers"), so a known word plus s is not a typo.
        if key.len() >= 6
            && !key.ends_with("ss")
            && self.known.contains(&key[..key.len() - 1])
            && key.ends_with('s')
        {
            return None;
        }
        if let Some(phrase) = spacing::split(&key) {
            return replacement(word, &phrase);
        }
        let prev = prev.filter(|s| plain_word(s)).map(str::to_ascii_lowercase);
        replacement(
            word,
            self.matcher
                .closest(&key, prev.as_deref().map(|s| (&self.context, s)))?,
        )
    }

    /// Looks again at a word once the one after it is finished, to catch real words typed by mistake
    /// ("form" for "from", "its" for "it's"). `before` is the word before it, `next` the one just finished.
    /// None means leave it alone. The result replaces `word` and already has the right capitals.
    pub fn correct_previous(&self, before: Option<&str>, word: &str, next: &str) -> Option<String> {
        if !plain_word(word)
            || !plain_word(next)
            || next.is_empty()
            || !word.bytes().any(|c| c.is_ascii_lowercase())
            || (before.is_some() && word.as_bytes()[0].is_ascii_uppercase())
        {
            return None;
        }
        let key = word.to_ascii_lowercase();
        if self.ignore.contains(&key) || self.user.contains_key(&key) {
            return None;
        }
        let left = before.unwrap_or("^").to_ascii_lowercase();
        let right = next.to_ascii_lowercase();
        if !self.known.contains(key.as_str()) {
            if let Some(&target) = self.built_in.get(key.as_str()) {
                if self.context.pair(&left, target) >= 2 && self.context.pair(target, &right) >= 2 {
                    return replacement(word, target);
                }
            }
        }
        replacement(word, self.context.previous(&left, &key, &right)?)
    }

    /// Joins a word split by a stray space: ("hav", "e") -> "have". `before` is the word before `first`.
    pub fn join(&self, before: Option<&str>, first: &str, second: &str) -> Option<String> {
        if first.is_empty()
            || second.is_empty()
            || !(3..=18).contains(&(first.len() + second.len()))
            || !first.bytes().all(|b| b.is_ascii_alphabetic())
            || !plain_word(first)
            || first.bytes().all(|b| b.is_ascii_uppercase())
            || !second.bytes().all(|b| b.is_ascii_lowercase())
        {
            return None;
        }
        let a = first.to_ascii_lowercase();
        let a = a.as_str();
        let joined = format!("{a}{second}");
        if [a, second, &joined].iter().any(|&k| {
            self.ignore.contains(k) || self.user.contains_key(k) || self.context.protected(k)
        }) || !self.known.contains(joined.as_str())
        {
            return None;
        }

        let freq = self.context.count(&joined);
        if freq < 150 || self.context.pair(a, second) > 0 {
            return None;
        }
        let left = before.unwrap_or("^").to_ascii_lowercase();
        // A repeated word followed by a broken-off echo is often
        // deliberate emphasis or syllabification.
        if left == joined || self.context.name(&joined) {
            return None;
        }
        let supported = self.context.pair(&left, &joined);
        let fits = |s: &str| {
            matches!(s, "a" | "i")
                || (s.len() > 1
                    && (self.context.count(s) > 0
                        || (self.known.contains(s)
                            && !(supported >= 10 && self.subtitle_only.contains(s)))))
        };
        // Isolated letters are often initials or labels (plan b, vitamin c).
        // Require a broken longer fragment too. A consonant-only fragment
        // can be a dictionary abbreviation rather than a word.
        let broken = |s: &str| {
            !fits(s)
                || (s.len() >= 2
                    && !s.contains(['a', 'e', 'i', 'o', 'u', 'y'])
                    && freq > self.context.count(s).saturating_mul(100))
        };
        if a.len() == 1 || second.len() == 1 {
            let (single, rest) = if a.len() == 1 {
                (a, second)
            } else {
                (second, a)
            };
            if matches!(single, "a" | "i") || !broken(rest) {
                return None;
            }
        } else if fits(a) && fits(second) {
            return None;
        }
        if self.context.pair(&left, a) > supported && fits(a) {
            return None;
        }
        if freq < 600 && supported < 3 {
            return None;
        }
        replacement(first, &joined)
    }

    /// The mark to add when Enter is pressed after these words (the sentence so far, oldest first):
    /// Some('.') or Some('?') for a clear full sentence, None when unsure.
    pub fn sentence_end(&self, words: &[&str]) -> Option<char> {
        sentence::end(self, words)
    }
}

fn plain_word(word: &str) -> bool {
    word.bytes().all(|c| c.is_ascii_alphabetic() || c == b'\'')
        && (word.bytes().skip(1).all(|c| !c.is_ascii_uppercase())
            || !word.bytes().any(|c| c.is_ascii_lowercase()))
}

fn replacement(word: &str, to: &str) -> Option<String> {
    if to.is_empty() {
        return None;
    }
    // Capitals in a correction are intentional (I'm, YouTube, etc.).
    let result = if to.chars().any(char::is_uppercase) {
        to.to_owned()
    } else if word.chars().next()?.is_uppercase() {
        if word.chars().any(char::is_lowercase) {
            let mut chars = to.chars();
            chars.next()?.to_uppercase().chain(chars).collect()
        } else {
            to.to_uppercase()
        }
    } else {
        to.to_owned()
    };
    (result != word).then_some(result)
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_back_after_next_word() {
        let mut e = Engine::new();
        for (l, w, r, expected) in [
            (None, "Its", "on", "It's"),
            (None, "its", "working", "it's"),
            (None, "it's", "own", "its"),
            (None, "their", "is", "there"),
            (None, "there", "going", "they're"),
            (Some("in"), "there", "house", "their"),
            (Some("take"), "you're", "time", "your"),
            (None, "were", "going", "we're"),
            (Some("they"), "we're", "here", "were"),
            (Some("don't"), "loose", "your", "lose"),
            (Some("very"), "lose", "and", "loose"),
            (Some("is"), "to", "much", "too"),
            (Some("want"), "too", "go", "to"),
            (Some("want"), "ot", "go", "to"),
            (Some("thanks"), "fro", "the", "for"),
            (Some("the"), "ony", "one", "only"),
            (Some("the"), "thign", "is", "thing"),
            (Some("think"), "its", "a", "it's"),
            (Some("if"), "its", "on", "it's"),
            (None, "its", "not", "it's"),
            (None, "your", "going", "you're"),
            (None, "their", "going", "they're"),
            (None, "your", "the", "you're"),
            (Some("could"), "of", "been", "have"),
            (Some("came"), "form", "the", "from"),
            (Some("better"), "then", "the", "than"),
        ] {
            assert_eq!(
                e.correct_previous(l, w, r).as_deref(),
                Some(expected),
                "{l:?} {w} {r}"
            );
        }
        for (l, w, r) in [
            (None, "its", "own"),
            (Some("in"), "its", "place"),
            (Some("waving"), "its", "right"),
            (Some("painting"), "them", "red"),
            (Some("shall"), "beg", "hard"),
            (None, "ITS", "on"),
            (None, "your", "game"),
            (Some("that"), "form", "is"),
            (Some("the"), "loose", "cable"),
        ] {
            assert_eq!(e.correct_previous(l, w, r), None, "{l:?} {w} {r}");
        }
        e.set_user(&[], &["its".into()]);
        assert_eq!(e.correct_previous(None, "Its", "on"), None);
    }

    #[test]
    fn end_marks() {
        let e = Engine::new();
        for (mark, lines) in [
            (
                Some('.'),
                &[
                    "i think it works",
                    "my game keeps crashing",
                    "this is a test",
                    "we went to the park",
                    "she really likes the colour",
                    "it's on but it doesn't work",
                    "the update fixed the problem",
                    "i have done it",
                ] as &[&str],
            ),
            (
                Some('?'),
                &[
                    "how are you",
                    "why is it slow",
                    "can you help me",
                    "do we need this",
                    "where did it go",
                    "is the game working",
                    "what happened",
                    "are you ready",
                ],
            ),
            (
                None,
                &[
                    "i think so",
                    "hello how are you",
                    "turn off the light",
                    "open the last window",
                    "my favourite game ever",
                    "eggs butter milk bread",
                    "can you call tom",
                    "where is this lol",
                    "there is a bug 🐛",
                    "i found it at example.com",
                    "if x is true",
                    "i use my_var here",
                    "git add the file",
                    "this will work tbh",
                    "i am going to",
                ],
            ),
        ] {
            for line in lines {
                assert_eq!(
                    e.sentence_end(&line.split_whitespace().collect::<Vec<_>>()),
                    mark,
                    "{line}"
                );
            }
        }
    }

    #[test]
    fn casual_chat_stays_as_typed() {
        let e = Engine::new();
        let lines = include_str!("../fixtures/chat.txt");
        assert!(lines.lines().count() >= 100);
        let mut changes = Vec::new();
        for line in lines.lines() {
            let words: Vec<_> = line.split_whitespace().collect();
            for (i, &word) in words.iter().enumerate() {
                let left = i.checked_sub(1).map(|j| words[j]);
                if let Some(new) = e.correct(word, left) {
                    changes.push(format!("{line} : {word} -> {new}"));
                }
                if let Some(&next) = words.get(i + 1) {
                    if let Some(new) = e.correct_previous(left, word, next) {
                        changes.push(format!("{line} : prev {word} -> {new}"));
                    }
                    if let Some(new) = e.join(left, word, next) {
                        changes.push(format!("{line} : join {word} {next} -> {new}"));
                    }
                }
            }
            if let Some(mark) = e.sentence_end(&words) {
                changes.push(format!("{line} -> {mark}"));
            }
        }
        assert!(changes.is_empty(), "{}", changes.join("\n"));
    }

    #[test]
    fn stray_space() {
        let mut e = Engine::new();
        for (a, b, goal) in [
            ("hav", "e", "have"),
            ("Righ", "t", "Right"),
            ("th", "e", "the"),
            ("hel", "lo", "hello"),
        ] {
            assert_eq!(e.join(None, a, b).as_deref(), Some(goal), "{a} {b}");
        }
        for (a, b) in [
            ("a", "way"),
            ("some", "one"),
            ("in", "to"),
            ("every", "day"),
            ("it", "s"),
            ("for", "mat"),
            ("plan", "e"),
            ("th", "E"),
            ("hel", "Lo"),
            ("go", "od"),
            ("we", "ll"),
        ] {
            assert_eq!(e.join(None, a, b), None, "{a} {b}");
        }
        e.set_user(&[], &["hav".into()]);
        assert_eq!(e.join(None, "hav", "e"), None);
    }

    #[test]
    fn supports_ties_with_previous_word() {
        let e = Engine::from_list("");
        for (prev, w, goal) in [
            ("your", "nane", "name"),
            ("to", "opem", "open"),
            ("an", "houe", "hour"),
            ("i", "loce", "love"),
        ] {
            assert_eq!(e.correct(w, None), None);
            assert_eq!(e.correct(w, Some(prev)).as_deref(), Some(goal));
        }
        assert_eq!(e.correct("hour", Some("the")), None);
    }

    #[test]
    fn unlisted_edits() {
        let engine = Engine::from_list("");
        for (input, expected) in [
            ("langauge", "language"),
            ("photosyntheiss", "photosynthesis"),
            ("Computre", "Computer"),
            ("commmunication", "communication"),
            ("keyboad", "keyboard"),
            ("perfomace", "performance"),
        ] {
            assert_eq!(
                engine.correct(input, None).as_deref(),
                Some(expected),
                "{input}"
            );
        }
        for word in [
            "HELLO", "TEHH", "wayyy", "HTTP", "th", "a", "fooBar", "word_1", "languaGe", "word123",
        ] {
            assert_eq!(engine.correct(word, None), None, "{word}");
        }
    }

    #[test]
    fn spacing_requires_a_recognised_pair() {
        let engine = Engine::from_list("");
        for (joined, phrase) in [
            ("ithink", "I think"),
            ("youwant", "you want"),
            ("ourown", "our own"),
            ("Themboth", "Them both"),
            ("aswel", "as well"),
        ] {
            assert_eq!(
                engine.correct(joined, None).as_deref(),
                Some(phrase),
                "{joined}"
            );
        }
        for word in [
            "into",
            "itself",
            "iPhone",
            "weknow2",
            "itsOwn",
            "weKnow",
            "notebook",
            "therapist",
            "someone",
            "their",
            "iTunes",
        ] {
            assert_eq!(engine.correct(word, None), None, "{word}");
        }
    }

    #[test]
    fn protects_real_words() {
        let engine = Engine::new();
        for word in include_str!("../../testdata/keep_words.txt")
            .lines()
            .chain([
                "Wednesday",
                "travelled",
                "renaming",
                "reusing",
                "uninstalling",
                "optimising",
                "apologised",
                "organised",
                "cancelled",
                "minimizing",
                "McCarthy",
                "Brittany",
            ])
        {
            assert_eq!(engine.correct(word, None), None, "{word}");
        }
        for (input, expected) in [
            ("im", "I'm"),
            ("Im", "I'm"),
            ("cant", "can't"),
            ("Wont", "Won't"),
        ] {
            assert_eq!(engine.correct(input, None).as_deref(), Some(expected));
        }
        for word in include_str!("../data/chat.txt").split_whitespace() {
            assert_eq!(engine.correct(word, None), None, "{word}");
        }
        assert_eq!(engine.correct("shoud", None).as_deref(), Some("should"));
        for word in ["defaults", "teasers", "Defaults"] {
            assert_eq!(engine.correct(word, None), None, "{word}");
        }
        assert_eq!(engine.correct_previous(Some("the"), "meta", "is"), None);
        assert_eq!(engine.correct("runing", None).as_deref(), Some("running"));
        assert_eq!(engine.correct("dont", None).as_deref(), Some("don't"));
        assert_eq!(engine.correct("untill", None).as_deref(), Some("until"));
    }

    #[test]
    fn user_data_replaces_previous_settings() {
        let mut engine = Engine::new();
        engine.set_user(
            &[("Teh".into(), "tea".into()), ("dog".into(), "cat".into())],
            &["DOG".into()],
        );
        assert_eq!(engine.correct("teh", None).as_deref(), Some("tea"));
        assert_eq!(engine.correct("Dog", None), None);
        engine.set_user(&[("dog".into(), "cat".into())], &[]);
        assert_eq!(engine.correct("Teh", None).as_deref(), Some("The"));
        assert_eq!(engine.correct("Dog", None).as_deref(), Some("Cat"));
        engine.set_user(&[], &[]);
        assert_eq!(engine.correct("dog", None), None);
    }

    #[test]
    fn respects_casing_and_identifiers() {
        let mut engine = Engine::new();
        engine.set_user(
            &[
                ("brnd".into(), "NeoTech".into()),
                ("imm".into(), "I'm".into()),
            ],
            &[],
        );
        for (input, expected) in [
            ("TEH", "THE"),
            ("Teh", "The"),
            ("BRND", "NeoTech"),
            ("Imm", "I'm"),
        ] {
            assert_eq!(engine.correct(input, None).as_deref(), Some(expected));
        }
        for input in ["tEh", "teh2", "te_h", "foo.bar", "https://teh", ""] {
            assert_eq!(engine.correct(input, None), None);
        }
    }
}

#[cfg(test)]
mod evaluation;
#[cfg(test)]
mod slips;
