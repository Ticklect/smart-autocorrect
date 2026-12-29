//! Careful changes to the owner's text files: existing lines, notes and the way the file was saved are kept.
use crate::settings::{lines, DEFAULT_IGNORE, DEFAULT_LEARNED, DEFAULT_TYPOS, IGNORE, LEARNED, TYPOS};
use crate::punctuation::is_plain_word;
use std::path::Path;
use std::sync::Mutex;

/// One change at a time, whichever thread it comes from.
static BUSY: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, PartialEq)]
enum Saved {
    Utf8,
    Utf8Marked,
    Utf16,
    /// An old Windows text file: one byte per letter.
    Old,
}

/// What the bytes 0x80 to 0x9f mean in old Western Windows files (code page 1252). The five unused ones stay as they are.
const OLD: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '\u{2dc}',
    '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn old_letter(b: u8) -> char {
    OLD.get((b as usize).wrapping_sub(0x80)).copied().unwrap_or(b as char)
}

/// The text, and how to save it again. None: it can be read, but saving it again would not keep everything.
fn open(bytes: &[u8]) -> (String, Option<Saved>) {
    let units = |from: fn([u8; 2]) -> u16, rest: &[u8]| rest.as_chunks().0.iter().map(|&c| from(c)).collect::<Vec<u16>>();
    let (text, saved) = match bytes {
        [0xff, 0xfe, rest @ ..] => (String::from_utf16_lossy(&units(u16::from_le_bytes, rest)), Saved::Utf16),
        [0xfe, 0xff, rest @ ..] => return (String::from_utf16_lossy(&units(u16::from_be_bytes, rest)), None),
        [0xef, 0xbb, 0xbf, rest @ ..] => (String::from_utf8_lossy(rest).into_owned(), Saved::Utf8Marked),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => (text.to_string(), Saved::Utf8),
            Err(_) => (bytes.iter().map(|&b| old_letter(b)).collect(), Saved::Old),
        },
    };
    let same = !text.contains('\0') && encode(&text, saved).is_some_and(|b| b == bytes);
    (text, same.then_some(saved))
}

/// Notepad can save as UTF-8 (with or without a mark), UTF-16 or the old Windows way.
pub fn decode(bytes: &[u8]) -> String {
    open(bytes).0
}

/// None if there is a letter that cannot be saved this way.
fn encode(text: &str, saved: Saved) -> Option<Vec<u8>> {
    Some(match saved {
        Saved::Utf16 => [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        Saved::Utf8Marked => [0xef, 0xbb, 0xbf].into_iter().chain(text.bytes()).collect(),
        Saved::Old => text.chars().map(|c| (0..=255).find(|&b| old_letter(b) == c)).collect::<Option<_>>()?,
        Saved::Utf8 => text.as_bytes().to_vec(),
    })
}

/// Reads, changes and saves one file. The new version replaces the old one in a single step, so a crash cannot leave
/// half a file. A file that cannot be read is never overwritten.
fn change(dir: &Path, name: &str, default: &str, f: impl FnOnce(&str) -> String) -> Result<(), String> {
    let path = dir.join(name);
    let (text, saved) = match std::fs::read(&path) {
        Ok(bytes) => open(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (default.replace('\n', "\r\n"), Some(Saved::Utf8)),
        Err(_) => return Err(format!("{name} could not be read. Another program may have it open.")),
    };
    let new = f(&text);
    if new == text && path.exists() {
        return Ok(());
    }
    let advice = "Open it in Notepad, choose Save as, and pick UTF-8.";
    let saved = saved.ok_or_else(|| format!("{name} is saved in an unusual way. {advice}"))?;
    let bytes = encode(&new, saved).ok_or_else(|| format!("{name} cannot hold one of these letters. {advice}"))?;
    let temporary = dir.join(format!("{name}.new"));
    std::fs::write(&temporary, bytes).and_then(|_| std::fs::rename(&temporary, &path)).map_err(|_| {
        let _ = std::fs::remove_file(&temporary);
        format!("{name} could not be saved.")
    })
}

fn add_line(text: &str, line: &str) -> String {
    let gap = if text.is_empty() || text.ends_with('\n') { "" } else { "\r\n" };
    format!("{text}{gap}{line}\r\n")
}

/// Rebuilds the text line by line, keeping every line ending.
fn each_line(text: &str, f: impl Fn(&str) -> String) -> String {
    text.split_inclusive('\n')
        .map(|whole| {
            let line = whole.trim_end_matches(['\r', '\n']);
            f(line) + &whole[line.len()..]
        })
        .collect()
}

pub fn plain_key(word: &str) -> String {
    word.trim().replace('\u{2019}', "'").to_lowercase()
}

/// What is wrong with a "change this to that", in words for the owner.
pub fn problem_with(word: &str, to: Option<&str>) -> Option<&'static str> {
    let word = word.trim();
    if word.is_empty() {
        return Some("Type the word first.");
    }
    if word.contains(char::is_whitespace) || word.contains('=') || word.starts_with(['#', '[']) {
        return Some("This works for one word at a time.");
    }
    // The same words the app looks up as you type.
    if !is_plain_word(word) || word.ends_with(['\'', '\u{2019}']) {
        return Some("Only letters, numbers and ' inside a word work here.");
    }
    match to.map(str::trim) {
        Some("") => Some("Type what it should become."),
        Some(to) if to == word => Some("Both words are the same."),
        Some(to) if to.contains(char::is_control) => Some("That cannot be saved."),
        _ => None,
    }
}

/// Always change `word` to `to`. A newer line wins over an older one for the same word.
pub fn add_typo(dir: &Path, word: &str, to: &str) -> Result<(), String> {
    let _one = BUSY.lock().unwrap();
    change(dir, TYPOS, DEFAULT_TYPOS, |text| add_line(text, &format!("{} = {}", plain_key(word), to.trim())))
}

/// Never change `word`. A line in my_typos.txt that says otherwise is kept as a note.
pub fn add_ignore(dir: &Path, word: &str) -> Result<(), String> {
    let _one = BUSY.lock().unwrap();
    let key = plain_key(word);
    change(dir, TYPOS, DEFAULT_TYPOS, |text| {
        each_line(text, |line| match line.split_once('=') {
            Some((from, _)) if plain_key(from) == key => format!("# {line}"),
            _ => line.to_string(),
        })
    })?;
    change(dir, IGNORE, DEFAULT_IGNORE, |text| if lines(text).any(|l| plain_key(l) == key) { text.to_string() } else { add_line(text, &key) })
}

const ONCE: &str = " (undone once)";

/// A line of learned.txt: the word or pair, and whether it was undone often enough to stop.
pub fn learned_line(line: &str) -> (String, bool) {
    let line = plain_key(line);
    match line.strip_suffix(ONCE) {
        Some(key) => (key.trim().to_string(), false),
        None => (line, true),
    }
}

/// Counts one undo of a fix: the first time as "(undone once)", the second time for good.
pub fn count_undo(dir: &Path, key: &str) -> Result<(), String> {
    let _one = BUSY.lock().unwrap();
    let key = &plain_key(key);
    change(dir, LEARNED, DEFAULT_LEARNED, |text| {
        if lines(text).any(|l| learned_line(l).0 == *key) {
            each_line(text, |line| if !line.trim_start().starts_with('#') && learned_line(line) == (key.to_string(), false) { key.to_string() } else { line.to_string() })
        } else {
            add_line(text, &format!("{key}{ONCE}"))
        }
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::settings;

    /// A folder next to the test program that is removed afterwards.
    pub struct Folder(pub std::path::PathBuf);
    impl Folder {
        pub fn new(name: &str) -> Self {
            let dir = std::env::current_exe().unwrap().parent().unwrap().join(format!("{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        pub fn read(&self, name: &str) -> String {
            decode(&std::fs::read(self.0.join(name)).unwrap())
        }
        fn write(&self, name: &str, bytes: impl AsRef<[u8]>) {
            std::fs::write(self.0.join(name), bytes).unwrap();
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn quick_add_keeps_lines_and_notes() {
        let f = Folder::new("quick-add");
        f.write(TYPOS, "# my note\r\nteh = the\r\n\r\n  Foo=bar");
        add_typo(&f.0, "Wrod", " word ").unwrap();
        assert_eq!(f.read(TYPOS), "# my note\r\nteh = the\r\n\r\n  Foo=bar\r\nwrod = word\r\n");
        f.write(IGNORE, "# keep\nbaz\n");
        add_ignore(&f.0, "foo").unwrap();
        assert_eq!(f.read(TYPOS), "# my note\r\nteh = the\r\n\r\n#   Foo=bar\r\nwrod = word\r\n");
        assert_eq!(f.read(IGNORE), "# keep\nbaz\nfoo\r\n");
        add_ignore(&f.0, "FOO").unwrap();
        assert_eq!(f.read(IGNORE), "# keep\nbaz\nfoo\r\n", "not added twice");
        // The owner's latest choice wins, whatever the files said before.
        add_typo(&f.0, "foo", "food").unwrap();
        let s = settings::load(&f.0).unwrap();
        assert!(s.typos.contains(&("foo".into(), "food".into())) && !s.ignore.contains("foo") && s.ignore.contains("baz"));
        assert_eq!(std::fs::read_dir(&f.0).unwrap().filter(|e| e.as_ref().unwrap().path().extension().unwrap() == "new").count(), 0);
    }

    #[test]
    fn files_stay_saved_the_same_way() {
        let f = Folder::new("saved-way");
        for saved in [Saved::Utf8, Saved::Utf8Marked, Saved::Utf16, Saved::Old] {
            f.write(IGNORE, encode("café €\r\n", saved).unwrap());
            add_ignore(&f.0, "naïve").unwrap();
            let bytes = std::fs::read(f.0.join(IGNORE)).unwrap();
            assert!(Some(bytes) == encode("café €\r\nnaïve\r\n", saved));
        }
        // "ż" does not fit the old way.
        assert!(add_ignore(&f.0, "żona").unwrap_err().contains("cannot hold"));
        assert_eq!(f.read(IGNORE), "café €\r\nnaïve\r\n");
        assert!((0..=255).all(|b| encode(&old_letter(b).to_string(), Saved::Old) == Some(vec![b])));
    }

    #[test]
    fn files_that_would_not_survive_are_left_alone() {
        let f = Folder::new("unusual");
        let big_endian: Vec<u8> = "\u{feff}teh = the".encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(decode(&big_endian), "teh = the");
        let cases: [&[u8]; 5] = [&big_endian, b"\xef\xbb\xbfcaf\xe9 = cafe\r\n", b"\xff\xfea\0b", b"\xff\xfe\x00\xd8", b"a\0 \0=\0"];
        for bytes in cases {
            f.write(TYPOS, bytes);
            assert!(add_typo(&f.0, "wrod", "word").unwrap_err().contains("Save as"), "{bytes:x?}");
            assert!(std::fs::read(f.0.join(TYPOS)).unwrap() == bytes);
        }
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 1, "nothing else is left behind");
    }

    #[test]
    fn an_unreadable_file_is_not_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Folder::new("unreadable");
        f.write(TYPOS, "teh = the");
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(f.0.join(TYPOS)).unwrap();
        assert!(add_typo(&f.0, "a1", "b").unwrap_err().contains(TYPOS));
        drop(lock);
        assert_eq!(f.read(TYPOS), "teh = the");
    }

    #[test]
    fn undone_twice_is_learned() {
        let f = Folder::new("learned");
        settings::load(&f.0).unwrap();
        let note = f.read(LEARNED);
        assert!(note.starts_with('#') && lines(&note).next().is_none());
        for (key, learned) in [("teh", 0), ("its -> it's", 0), ("teh", 1), ("teh", 1), ("hav e -> have", 1), ("its -> it's", 2)] {
            count_undo(&f.0, key).unwrap();
            assert_eq!(settings::load(&f.0).unwrap().learned.len(), learned, "{key}");
        }
        assert_eq!(f.read(LEARNED), format!("{note}teh\r\nits -> it's\r\nhav e -> have (undone once)\r\n"));
        // A line in my_typos.txt is the owner's own wish, so it wins.
        add_typo(&f.0, "teh", "the").unwrap();
        let s = settings::load(&f.0).unwrap();
        assert!(!s.learned.contains("teh") && s.learned.contains("its -> it's"));
    }

    #[test]
    fn checks_before_saving() {
        for (word, to, ok) in [
            ("wrod", Some("word"), true), ("wrod", None, true), ("alot", Some("a lot"), true), ("i'm", Some("I'm"), true), ("", None, false),
            ("don\u{2019}t", None, true), ("wrod,", None, false), ("(wrod", None, false), ("co-op", None, false), ("dogs'", None, false),
            ("two words", None, false), ("a=b", None, false), ("#x", None, false), ("wrod", Some(" "), false), ("wrod", Some("wrod"), false),
        ] {
            assert_eq!(problem_with(word, to).is_none(), ok, "{word:?} {to:?}");
        }
    }
}
