//! Reads and creates the text files next to the program.
use crate::files::{decode, learned_line, plain_key};
use crate::punctuation::{Rules, WordSet};
use std::path::{Path, PathBuf};

pub const SETTINGS: &str = "settings.txt";
pub const TYPOS: &str = "my_typos.txt";
pub const IGNORE: &str = "ignore.txt";
pub const LEARNED: &str = "learned.txt";

const NOTHING: &str = "[do nothing in these apps]";
const TYPOS_ONLY: &str = "[only fix typos in these apps]";

const DEFAULT_SETTINGS: &str = "\
# Smart Autocorrect settings
# Change on to off (or off to on), save this file, then right-click the
# tray icon near the clock and choose Reload settings.
# Lines starting with # are notes.

fix typos = on
fix wrong real words = on
join split words = on
capital letter at the start of a sentence = on
i becomes I = on
double space becomes a full stop = on
remove space before punctuation = on
add full stop when Enter is pressed = off

# When you undo the same fix twice, stop making it. Remembered in learned.txt
learn from undo = on

# Opens a small window for the last word you typed. Examples: Ctrl+Alt+A
# or Ctrl+Shift+F8. Write off to have no shortcut.
quick add shortcut = Ctrl+Alt+A

# Leaves password boxes alone in browsers and other apps. Best kept on.
# When off, the first word after a mouse click is not corrected.
check for password boxes = on

# One app per line. To find an app's name, open Task Manager, right-click
# the app and choose Go to details. It ends in .exe

[do nothing in these apps]
keepass.exe
keepassxc.exe
1password.exe
bitwarden.exe
mstsc.exe
vmconnect.exe
vmware.exe
virtualboxvm.exe
# Games
gta5.exe
gta5_enhanced.exe
playgtav.exe
rdr2.exe
cs2.exe
valorant-win64-shipping.exe
league of legends.exe
dota2.exe
overwatch.exe
r5apex.exe
r5apex_dx12.exe
fortniteclient-win64-shipping.exe
rocketleague.exe
rainbowsix.exe
tslgame.exe
cod.exe
robloxplayerbeta.exe
minecraft.windows.exe
helldivers2.exe
destiny2.exe
warframe.x64.exe
rustclient.exe
escapefromtarkov.exe
eldenring.exe
cyberpunk2077.exe
witcher3.exe
bg3.exe
bg3_dx11.exe
starfield.exe
genshinimpact.exe
wow.exe
ffxiv_dx11.exe
forzahorizon5.exe
eurotrucks2.exe
terraria.exe
stardew valley.exe

[only fix typos in these apps]
windowsterminal.exe
openconsole.exe
conhost.exe
cmd.exe
powershell.exe
powershell_ise.exe
pwsh.exe
wsl.exe
mintty.exe
putty.exe
alacritty.exe
wezterm-gui.exe
warp.exe
code.exe
code - insiders.exe
vscodium.exe
cursor.exe
windsurf.exe
zed.exe
devenv.exe
notepad++.exe
sublime_text.exe
gvim.exe
idea64.exe
pycharm64.exe
webstorm64.exe
rider64.exe
clion64.exe
rustrover64.exe
goland64.exe
phpstorm64.exe
studio64.exe
";
pub const DEFAULT_TYPOS: &str = "\
# Your own typos, one per line:  typo = correct word
# These always win. Save this file, then choose Reload settings from the tray icon.
# Example (remove the # to use it):
# tommorow = tomorrow
";
pub const DEFAULT_IGNORE: &str = "\
# Words that must never be changed, one per line.
# Save this file, then choose Reload settings from the tray icon.
";

pub const DEFAULT_LEARNED: &str = "\
# Fixes you have undone with Backspace. Undone twice, a fix is never made again.
# Delete a line to let Smart Autocorrect make that fix again, save this file,
# then choose Reload settings from the tray icon.
# Only these words are kept, on this PC. Nothing else you type is saved.
";

/// Browsers, Excel and File Explorer show a selected suggestion after the caret, and Backspace would only remove that.
const INLINE_SUGGESTIONS: &[&str] =
    &["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe", "excel.exe", "explorer.exe"];
/// Terminals run a line on Enter. In other typo-only apps (code editors) Enter may accept a completion.
const TERMINALS: &[&str] = &[
    "windowsterminal.exe", "openconsole.exe", "conhost.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "wsl.exe", "mintty.exe", "putty.exe",
    "alacritty.exe", "wezterm-gui.exe", "warp.exe",
];

pub fn has_inline_suggestions(exe: &str) -> bool {
    INLINE_SUGGESTIONS.contains(&exe)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AppMode {
    Off,
    TyposOnly,
    Full,
}

/// A key combination that works in every app.
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows' number for the key.
    pub key: u16,
    pub name: String,
}

impl Shortcut {
    fn parse(text: &str) -> Option<Self> {
        let mut s = Self { ctrl: false, alt: false, shift: false, win: false, key: 0, name: text.trim().to_string() };
        for part in text.split('+') {
            let part = part.trim().to_uppercase();
            match part.as_str() {
                "CTRL" | "CONTROL" => s.ctrl = true,
                "ALT" => s.alt = true,
                "SHIFT" => s.shift = true,
                "WIN" | "WINDOWS" => s.win = true,
                _ if s.key != 0 => return None,
                _ => {
                    s.key = match part.as_bytes() {
                        [c @ (b'A'..=b'Z' | b'0'..=b'9')] => *c as u16,
                        [b'F', ..] => part[1..].parse().ok().filter(|n| (1..=24).contains(n)).map(|n: u16| 0x6F + n)?,
                        _ => return None,
                    }
                }
            }
        }
        // A plain letter, or Shift with a letter, would take that letter away everywhere.
        (s.key != 0 && (s.ctrl || s.alt || s.win)).then_some(s)
    }
}

#[derive(Debug, PartialEq)]
pub struct Settings {
    pub rules: Rules,
    pub check_boxes: bool,
    pub off: WordSet,
    pub typos_only: WordSet,
    pub typos: Vec<(String, String)>,
    pub ignore: WordSet,
    /// Fixes undone twice.
    pub learned: WordSet,
    pub learn: bool,
    pub shortcut: Option<Shortcut>,
    /// Lines that made no sense, to tell the owner about.
    pub problems: Vec<String>,
}

impl Settings {
    pub fn app_mode(&self, exe: &str) -> AppMode {
        if self.off.contains(exe) {
            AppMode::Off
        } else if self.typos_only.contains(exe) {
            AppMode::TyposOnly
        } else {
            AppMode::Full
        }
    }

    pub fn rules_for(&self, exe: &str) -> Rules {
        match self.app_mode(exe) {
            AppMode::TyposOnly => Rules { enter_finishes: TERMINALS.contains(&exe), ..self.rules.only_typos() },
            // Enter and Tab accept the suggested text there.
            _ if matches!(exe, "excel.exe" | "explorer.exe") => Rules { enter_finishes: false, tab_finishes: false, ..self.rules },
            // Enter searches there. The start menu hands over to the search app after the first letter.
            _ if matches!(exe, "searchhost.exe" | "searchapp.exe" | "searchui.exe" | "startmenuexperiencehost.exe") => Rules { enter_full_stop: false, ..self.rules },
            _ => self.rules,
        }
    }
}

pub fn folder() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

/// Creates missing files, never overwrites. Missing files in a read-only folder just mean the defaults are used, but a
/// file that exists and cannot be read is an error, so the owner's choices are never silently replaced.
pub fn load(dir: &Path) -> Result<Settings, String> {
    let read = |name: &str, default: &str| {
        let path = dir.join(name);
        match std::fs::read(&path) {
            Ok(bytes) => Ok(decode(&bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let _ = std::fs::write(&path, default.replace('\n', "\r\n"));
                Ok(default.to_string())
            }
            Err(_) => Err(format!("{name} could not be read. Another program may have it open.")),
        }
    };
    Ok(parse(&read(SETTINGS, DEFAULT_SETTINGS)?, &read(TYPOS, DEFAULT_TYPOS)?, &read(IGNORE, DEFAULT_IGNORE)?, &read(LEARNED, DEFAULT_LEARNED)?))
}

pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

fn parse(settings: &str, typos: &str, ignore: &str, learned: &str) -> Settings {
    let mut s = Settings {
        rules: Rules::default(),
        check_boxes: true,
        off: WordSet::new(),
        typos_only: WordSet::new(),
        typos: vec![],
        ignore: lines(ignore).map(plain_key).collect(),
        learned: lines(learned).map(learned_line).filter(|(_, stop)| *stop).map(|(key, _)| key).collect(),
        learn: true,
        shortcut: Shortcut::parse("Ctrl+Alt+A"),
        problems: vec![],
    };
    let mut section = String::new();
    for line in lines(settings) {
        let lower = line.to_lowercase();
        if lower.starts_with('[') {
            if lower != NOTHING && lower != TYPOS_ONLY {
                s.problems.push(line.to_string());
            }
            section = lower;
        } else if section == NOTHING {
            s.off.insert(lower);
        } else if section == TYPOS_ONLY {
            s.typos_only.insert(lower);
        } else if section.is_empty() {
            let (name, value) = lower.split_once('=').map_or((lower.as_str(), ""), |(a, b)| (a.trim(), b.trim()));
            if name == "quick add shortcut" {
                let value = line.split_once('=').map_or("", |(_, b)| b.trim());
                match Shortcut::parse(value) {
                    Some(shortcut) => s.shortcut = Some(shortcut),
                    None if value.eq_ignore_ascii_case("off") => s.shortcut = None,
                    None => s.problems.push(line.to_string()),
                }
                continue;
            }
            let on = match value {
                "on" | "yes" | "true" | "1" => true,
                "off" | "no" | "false" | "0" => false,
                _ => {
                    s.problems.push(line.to_string());
                    continue;
                }
            };
            *match name {
                "fix typos" => &mut s.rules.typos,
                "fix wrong real words" => &mut s.rules.real_words,
                "join split words" => &mut s.rules.join,
                "learn from undo" => &mut s.learn,
                "capital letter at the start of a sentence" => &mut s.rules.capitals,
                "i becomes i" => &mut s.rules.capital_i,
                "double space becomes a full stop" => &mut s.rules.double_space,
                "remove space before punctuation" => &mut s.rules.stray_space,
                "add full stop when enter is pressed" => &mut s.rules.enter_full_stop,
                "check for password boxes" => &mut s.check_boxes,
                _ => {
                    s.problems.push(line.to_string());
                    continue;
                }
            } = on;
        }
    }
    for line in lines(typos) {
        match line.split_once('=').map(|(a, b)| (a.trim(), b.trim())) {
            Some((a, b)) if !a.is_empty() && !b.is_empty() => s.typos.push((a.to_string(), b.to_string())),
            _ => s.problems.push(line.to_string()),
        }
    }
    // "These always win", as my_typos.txt promises.
    for (from, _) in &s.typos {
        s.ignore.remove(&plain_key(from));
        s.learned.remove(&plain_key(from));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Settings {
        fn with_apps_of(mut self, other: &Self) -> Self {
            (self.off, self.typos_only) = (other.off.clone(), other.typos_only.clone());
            self
        }
    }

    #[test]
    fn default_files_match_built_in_defaults() {
        let s = parse(DEFAULT_SETTINGS, DEFAULT_TYPOS, DEFAULT_IGNORE, DEFAULT_LEARNED);
        assert_eq!(s, parse("", "", "", "").with_apps_of(&s));
        assert_eq!(s.rules, Rules::default());
        assert!(s.check_boxes && s.problems.is_empty() && s.typos.is_empty() && s.ignore.is_empty());
        assert_eq!(s.app_mode("code.exe"), AppMode::TyposOnly);
        assert_eq!(s.app_mode("mstsc.exe"), AppMode::Off);
        assert_eq!(s.app_mode("chrome.exe"), AppMode::Full);
    }

    #[test]
    fn every_switch_turns_off_or_on() {
        let flipped = DEFAULT_SETTINGS.replace("= on", "= X").replace("= off", "= ON").replace("= X", "= Off");
        let s = parse(&flipped, "", "", "");
        let want = Rules { typos: false, real_words: false, join: false, capitals: false, capital_i: false, double_space: false, stray_space: false, enter_full_stop: true, tab_finishes: true, enter_finishes: true };
        assert_eq!(s.rules, want);
        assert!(!s.check_boxes && !s.learn);
    }

    #[test]
    fn rules_per_app() {
        let s = parse(DEFAULT_SETTINGS, "", "", "");
        let keys = |exe: &str| (s.rules_for(exe).enter_finishes, s.rules_for(exe).tab_finishes, s.rules_for(exe).capitals);
        assert_eq!(keys("discord.exe"), (true, true, true));
        assert_eq!(keys("excel.exe"), (false, false, true));
        assert_eq!(keys("explorer.exe"), (false, false, true));
        assert_eq!(keys("code.exe"), (false, false, false));
        assert_eq!(keys("windowsterminal.exe"), (true, false, false));
        assert!(TERMINALS.iter().all(|t| s.app_mode(t) == AppMode::TyposOnly));
        for game in ["gta5.exe", "gta5_enhanced.exe", "league of legends.exe", "cs2.exe"] {
            assert_eq!(s.app_mode(game), AppMode::Off);
        }
    }

    #[test]
    fn a_locked_file_is_an_error_not_the_defaults() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::current_exe().unwrap().parent().unwrap().join(format!("locked-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in [SETTINGS, TYPOS, IGNORE, LEARNED] {
            load(&dir).unwrap();
            let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join(name)).unwrap();
            assert!(load(&dir).unwrap_err().contains(name));
            drop(lock);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_version_1_file_keeps_working() {
        let old = "fix typos = on\ncapital letter at the start of a sentence = off\ni becomes I = on\ndouble space becomes a full stop = on\n\
                   remove space before punctuation = on\nadd full stop when Enter is pressed = on\ncheck for password boxes = on\n\
                   [do nothing in these apps]\nbank.exe\n[only fix typos in these apps]\ncode.exe\n";
        let s = parse(old, "", "", "");
        assert!(s.problems.is_empty() && s.learn && s.shortcut.as_ref().unwrap().name == "Ctrl+Alt+A");
        assert_eq!(s.rules, Rules { capitals: false, enter_full_stop: true, ..Rules::default() });
        assert_eq!((s.app_mode("bank.exe"), s.app_mode("code.exe")), (AppMode::Off, AppMode::TyposOnly));
        let rules = s.rules_for("code.exe");
        assert!(rules.typos && !rules.real_words && !rules.join && !rules.enter_full_stop);
        assert_eq!(s.rules_for("searchhost.exe"), Rules { enter_full_stop: false, ..s.rules });
        assert!(s.rules_for("discord.exe").enter_full_stop);
    }

    #[test]
    fn shortcuts() {
        let read = |text: &str| parse(&format!("quick add shortcut = {text}"), "", "", "");
        let s = read("ctrl + shift + F8").shortcut.unwrap();
        assert!(s.ctrl && s.shift && !s.alt && !s.win && s.key == 0x77);
        assert_eq!(read("Win+3").shortcut.unwrap().key, b'3' as u16);
        assert_eq!((read("Off").shortcut, read("off").problems.len()), (None, 0));
        for bad in ["", "A", "Shift+A", "Ctrl", "Ctrl+Alt", "Ctrl+A+B", "Ctrl+F25", "Ctrl+Banana", "on"] {
            let s = read(bad);
            assert_eq!((s.shortcut.unwrap().name.as_str(), s.problems.len()), ("Ctrl+Alt+A", 1), "{bad:?}");
        }
    }

    #[test]
    fn hand_edited_files() {
        let s = parse("fix typos = maybe\nwhat = on\n[Do Nothing In These Apps]\nGame.EXE", "Tommorow=tomorrow\n\nbroken line\nalot = a lot", "Foo\n# note\n bar ", "");
        assert_eq!(s.problems, ["fix typos = maybe", "what = on", "broken line"]);
        assert_eq!(s.app_mode("game.exe"), AppMode::Off);
        assert_eq!(s.typos, [("Tommorow".into(), "tomorrow".into()), ("alot".into(), "a lot".into())]);
        assert!(s.ignore.contains("foo") && s.ignore.contains("bar"));
    }

    #[test]
    fn notepad_encodings() {
        let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain("a = é".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decode(&utf16), "a = é");
        assert_eq!(decode("\u{feff}a = é".as_bytes()), "a = é");
    }

    #[test]
    fn files_are_created_once_and_never_overwritten() {
        let dir = std::env::current_exe().unwrap().parent().unwrap().join(format!("settings-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        load(&dir).unwrap();
        std::fs::write(dir.join(IGNORE), "keepme").unwrap();
        assert!(load(&dir).unwrap().ignore.contains("keepme"));
        assert!(dir.join(SETTINGS).exists() && dir.join(TYPOS).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
