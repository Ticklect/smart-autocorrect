//! Bounded weighted Damerau-Levenshtein for unlisted spellings.
use std::collections::HashMap;

const MAX: usize = 24;
const EDIT: u16 = 256; // One edit always beats two, regardless of the penalties.
const SWAP: u16 = 35;
const DOUBLE: u16 = 40;
const MISSING: u16 = 67;
const NEAR_KEY: u16 = 62;
const DISTANT_KEY: u16 = 116;

#[derive(Default)]
pub(super) struct Matcher {
    lengths: [Bucket; MAX + 1],
}

// Scan the small packed letter masks first. Most searches never touch the
// strings for over 99% of the dictionary.
#[derive(Default)]
struct Bucket {
    masks: Vec<u32>,
    candidates: Vec<Candidate>,
}

struct Candidate {
    word: &'static str,
    display: &'static str,
    bonus: i16,
}

fn letters(word: &str) -> u32 {
    word.bytes().fold(0, |mask, c| mask | 1 << (c - b'a'))
}

impl Matcher {
    pub(super) fn new(counts: HashMap<&'static str, u32>) -> Self {
        let mut index = Self::default();
        let mut preferred = HashMap::new();
        for term in include_str!(concat!(env!("OUT_DIR"), "/proper.txt")).lines() {
            preferred.insert(term.to_ascii_lowercase(), term);
        }
        for term in include_str!("../data/tech.txt").split_whitespace() {
            // Product names such as Apple also have common lowercase uses.
            let key = term.to_ascii_lowercase();
            if !preferred.contains_key(&key)
                && term.get(1..) == key.get(1..)
                && counts.get(key.as_str()).is_some_and(|&n| n >= 3000)
            {
                continue;
            }
            preferred.insert(key, term);
        }
        for (word, count) in counts {
            if !(3..=MAX).contains(&word.len()) || !word.bytes().all(|b| b.is_ascii_lowercase()) {
                continue;
            }
            let display = preferred.get(word).copied().unwrap_or(word);
            let bucket = &mut index.lengths[word.len()];
            bucket.masks.push(letters(word));
            bucket.candidates.push(Candidate {
                word,
                display,
                // A doubling of frequency is a modest advantage. Cap it so
                // extremely common words cannot overwhelm the spelling signal.
                bonus: (count.ilog2().min(18) as i16 - 8) * 5,
            });
        }
        index
    }

    pub(super) fn closest(
        &self,
        word: &str,
        context: Option<(&super::context::Context, &str)>,
    ) -> Option<&'static str> {
        let n = word.len();
        if !(4..=MAX).contains(&n) || !word.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        let radius = if n >= 7 { 2 } else { 1 };
        let mask = letters(word);
        let mut positions = [0u32; 26];
        for (i, b) in word.bytes().enumerate() {
            positions[(b - b'a') as usize] |= 1 << i;
        }
        let mut contextual = i16::MAX;
        let mut runner_up = i16::MAX;
        let mut supported = None;
        let mut context_substitution = false;
        let mut best = i16::MAX;
        let mut second = i16::MAX;
        let mut result = None;
        let mut reliable = false;
        let mut substitution = false;
        let mut ending_change = false;
        for (len, bucket) in self
            .lengths
            .iter()
            .enumerate()
            .take(n + radius + 1)
            .skip(n - radius)
        {
            // An insertion/deletion changes at most one letter bit, a
            // substitution two, and a swap none. This bound never drops a hit.
            let max_changes = (2 * radius - n.abs_diff(len)) as u32;
            for (id, &bits) in bucket.masks.iter().enumerate() {
                if (bits ^ mask).count_ones() > max_changes {
                    continue;
                }
                let candidate = &bucket.candidates[id];
                // Every edit (including a swap) can remove at most one
                // letter from a longest common subsequence. Reject pairs
                // below that bound before computing their weighted distance.
                if lcs_len(&positions, candidate.word) + radius < n.max(len) {
                    continue;
                }
                let cost = distance(word.as_bytes(), candidate.word.as_bytes(), radius);
                if cost / EDIT > radius as u16 {
                    continue;
                }
                // Unattested long stems are a fallback for particularly
                // clear typos. Keep weak guesses out of the ranking.
                if candidate.bonus < -5
                    && cost != EDIT + SWAP
                    && cost != EDIT + DOUBLE
                    && !(len >= 8 && cost == EDIT + MISSING)
                {
                    continue;
                }
                let mut score = cost as i16 - candidate.bonus;
                // Avoid promoting a rare proper name over a regular word.
                if candidate.word != candidate.display
                    && candidate.display[1..] == candidate.word[1..]
                {
                    score += 25;
                }
                if word.ends_with('s') && !candidate.word.ends_with('s') {
                    score += 9;
                }
                if word.as_bytes()[0] != candidate.word.as_bytes()[0] {
                    score += 8;
                }
                if len < n && !word.as_bytes().windows(2).any(|p| p[0] == p[1]) {
                    score += 5;
                }

                // Preserve confident standalone fixes. Only consider
                // breaking a tie when the pair is attested repeatedly.
                if let Some((model, prev)) = context {
                    let pairs = model.pair(prev, candidate.word);
                    let bonus = (pairs + 1).ilog2().min(6) as i16 * 7;
                    let rank = score - bonus;
                    if rank < contextual {
                        runner_up = contextual;
                        contextual = rank;
                        context_substitution = len == n && cost != EDIT + SWAP;
                        supported = (pairs >= 8
                            && cost < 2 * EDIT
                            && candidate.plausible(word, cost)
                            && !model.name(candidate.word)
                            // A short name can be a common word with a
                            // letter on either end. Pair frequency alone
                            // should not strip that letter.
                            && !(n<=5 && len<n && cost!=EDIT+DOUBLE && (word.starts_with(candidate.word)||word.ends_with(candidate.word))))
                        .then_some(candidate.display);
                    } else {
                        runner_up = runner_up.min(rank);
                    }
                }
                if score < best {
                    second = best;
                    best = score;
                    result = Some(candidate.display);
                    reliable = candidate.plausible(word, cost);
                    ending_change = cost == EDIT + DISTANT_KEY
                        && n >= 8
                        && word.ends_with("ing")
                        && candidate.word.ends_with("ing");
                    substitution = len == n && cost != EDIT + SWAP;
                } else {
                    second = second.min(score);
                }
            }
        }
        // Choose each margin from its own winner. A standalone tie can
        // otherwise make the contextual decision depend on hash order.
        let limits = |score: i16, substitution: bool| match n {
            4 if substitution => (EDIT + 65, 36),
            4 => (EDIT + 70, 26),
            5..=6 => (EDIT + 93, 23),
            _ if score < (2 * EDIT) as i16 => (EDIT + 113, 17),
            _ if n >= 9 => (2 * EDIT + 175, 20),
            7 => (2 * EDIT + 150, 30),
            _ => (2 * EDIT + 150, 25),
        };
        let (limit, margin) = limits(best, substitution);
        let unique_ending =
            ending_change && best <= (EDIT + DISTANT_KEY) as i16 && second - best >= 50;
        if reliable && (unique_ending || (best <= limit as i16 && second - best >= margin)) {
            return result;
        }
        let (limit, margin) = limits(contextual, context_substitution);
        if contextual <= limit as i16 && runner_up - contextual >= margin {
            supported
        } else {
            None
        }
    }
}

impl Candidate {
    fn plausible(&self, input: &str, cost: u16) -> bool {
        let n = input.len();
        let len = self.word.len();
        // A substitution far from the typed key needs extra evidence.
        let doubled = self.word.as_bytes().windows(2).any(|p| p[0] == p[1]);
        if cost == EDIT + DISTANT_KEY
            && self.display == self.word
            && self.bonus < 30
            && (n < 8
                || (self.bonus < 10
                    && !doubled
                    && !(n >= 9
                        && self.bonus >= 5
                        && input.ends_with("ing")
                        && self.word.ends_with("ing"))))
        {
            return false;
        }
        // Short strings are often abbreviations, names or part of a compound.
        if n <= 5 && self.bonus < 10 && cost != EDIT + SWAP && !(cost == EDIT + DOUBLE && n > len) {
            return false;
        }
        if len < 4 {
            return cost == EDIT + DOUBLE || (cost == EDIT + NEAR_KEY && self.bonus >= 20);
        }
        if len + 2 == n && n <= 8 {
            return false;
        }
        if input.ends_with(self.word) && len < n {
            let b = input.as_bytes();
            return len + 1 == n && (b[0] == b[1] || (n >= 4 && nearby(b[0], b[1])));
        }
        if n == 4 && cost != EDIT + SWAP && len == n {
            return self.bonus >= 20;
        }
        // A swap and a nearby extra/missing letter are stronger evidence
        // than two arbitrary substitutions, even at modest frequency.
        n > 7
            || cost < 2 * EDIT
            || self.bonus >= 20
            || (cost <= 2 * EDIT + SWAP + MISSING && self.bonus >= 5 && len > n)
    }
}

fn lcs_len(positions: &[u32; 26], other: &str) -> usize {
    // A bit at i denotes a rise in LCS length at column i of the current
    // row. Subtraction finds the next matching column for each rise.
    let mut row = 0u32;
    for c in other.bytes() {
        let matches = positions[(c - b'a') as usize] | row;
        row = matches & !matches.wrapping_sub((row << 1) | 1);
    }
    row.count_ones() as usize
}

fn nearby(a: u8, b: u8) -> bool {
    // QWERTY row offsets, measured in quarter keys.
    const POS: [(i8, i8); 26] = [
        (1, 1),
        (19, 2),
        (11, 2),
        (9, 1),
        (8, 0),
        (13, 1),
        (17, 1),
        (21, 1),
        (28, 0),
        (25, 1),
        (29, 1),
        (33, 1),
        (27, 2),
        (23, 2),
        (32, 0),
        (36, 0),
        (0, 0),
        (12, 0),
        (5, 1),
        (16, 0),
        (24, 0),
        (15, 2),
        (4, 0),
        (7, 2),
        (20, 0),
        (3, 2),
    ];
    let (x, y) = POS[(a - b'a') as usize];
    let (u, v) = POS[(b - b'a') as usize];
    y.abs_diff(v) <= 1 && x.abs_diff(u) <= 4
}

fn gap(s: &[u8], pos: usize, missing: bool) -> u16 {
    let c = s[pos];
    let neighbours = [pos.checked_sub(1), Some(pos + 1)];
    let mut penalty = if missing { MISSING } else { 93 };
    // Missing a letter inside -ed, -er, -es or -ing is more plausible
    // than changing the last letter of a different word.
    if missing && c == b'e' && pos + 2 == s.len() && matches!(s[pos + 1], b'd' | b'r' | b's') {
        penalty = 52;
    }
    if missing && pos + 2 == s.len() && s.ends_with(b"ing") {
        penalty = 46;
    }
    for p in neighbours.into_iter().flatten() {
        if let Some(&other) = s.get(p) {
            if other == c {
                return EDIT + DOUBLE;
            }
            if !missing && nearby(c, other) {
                penalty = NEAR_KEY;
            }
        }
    }
    EDIT + penalty
}

fn distance(a: &[u8], b: &[u8], radius: usize) -> u16 {
    // Only fill cells within the requested radius of the diagonal. For
    // radius two, a transposition can also span one insertion or deletion.
    let mut d = [[4 * EDIT; MAX + 1]; MAX + 1];
    d[0][0] = 0;
    for j in 1..=radius {
        d[0][j] = d[0][j - 1] + gap(b, j - 1, true);
    }
    for i in 1..=a.len() {
        let remove = gap(a, i - 1, false);
        if i <= radius {
            d[i][0] = d[i - 1][0] + remove;
        }
        for j in i.saturating_sub(radius).max(1)..=(i + radius).min(b.len()) {
            let (x, y) = (a[i - 1], b[j - 1]);
            let replace = if x == y {
                0
            } else if nearby(x, y) {
                EDIT + NEAR_KEY
            } else {
                EDIT + DISTANT_KEY
            };
            let mut cost = (d[i - 1][j - 1] + replace)
                .min(d[i - 1][j] + remove)
                .min(d[i][j - 1] + gap(b, j - 1, true));
            if i >= 2 && j >= 2 {
                if x == b[j - 2] && y == a[i - 2] {
                    cost = cost.min(d[i - 2][j - 2] + EDIT + SWAP);
                }
                if j >= 3 && x == b[j - 3] && y == a[i - 2] {
                    cost = cost.min(d[i - 2][j - 3] + EDIT + SWAP + gap(b, j - 2, true));
                }
                if i >= 3 && x == b[j - 2] && y == a[i - 3] {
                    cost = cost.min(d[i - 3][j - 2] + EDIT + SWAP + gap(a, i - 2, false));
                }
            }
            d[i][j] = cost;
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_edits() {
        assert_eq!(distance(b"ca", b"abc", 2) / EDIT, 2);
        assert_eq!(distance(b"alphbaet", b"alphabet", 2), EDIT + SWAP);
        assert!(distance(b"kit", b"lit", 1) < distance(b"kit", b"sit", 1));
        assert!(distance(b"helo", b"hello", 1) < distance(b"helo", b"helpo", 1));
    }

    #[test]
    fn two_edits_require_a_long_word() {
        let matcher = Matcher::new(HashMap::from([("abcdef", 10000), ("abcdefgh", 10000)]));
        assert_eq!(matcher.closest("badcef", None), None);
        assert_eq!(matcher.closest("badcefgh", None), Some("abcdefgh"));
    }

    #[test]
    fn abstains_on_ties() {
        let matcher = Matcher::new(HashMap::from([("paper", 10000), ("paver", 10000)]));
        assert_eq!(matcher.closest("paer", None), None);
    }
}
