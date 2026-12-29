#![windows_subsystem = "windows"]
//! Smart Autocorrect: a phone-style autocorrect for nearly every Windows app.
mod core;
mod files;
mod hook;
mod livetest;
mod probe;
mod punctuation;
mod quickadd;
#[cfg(test)]
mod regressions;
#[cfg(test)]
mod review2;
mod settings;
mod tray;
#[cfg(test)]
mod version2;
mod words;

use std::sync::atomic::Ordering::Relaxed;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};

/// Reads the settings files and builds a fresh engine. Returns the lines that were not understood. If a file cannot be
/// read, the earlier settings stay in use; at start-up there are none, so nothing is corrected until a reload works.
fn load_config(fix_again: hook::FixAgain) -> Result<Vec<String>, String> {
    let mut settings = settings::load(&settings::folder())?;
    if hook::TEST_ONLY.load(Relaxed) {
        settings = livetest::config(settings);
    }
    let words: Box<dyn punctuation::Words + Send + Sync> = if hook::TEST_ONLY.load(Relaxed) {
        Box::new(words::StandIn)
    } else {
        let mut engine = engine::Engine::new();
        engine.set_user(&settings.typos, &settings.ignore.iter().cloned().collect::<Vec<_>>());
        Box::new(words::Real(engine))
    };
    let problems = settings.problems.clone();
    hook::set_config(hook::Config { settings, words, fix_again });
    Ok(problems)
}

/// Writes down undone fixes, away from the keyboard hook.
fn start_learning() {
    let (send, receive) = std::sync::mpsc::channel::<String>();
    let _ = hook::UNDONE.set(send);
    std::thread::spawn(move || {
        for key in receive {
            let _ = files::count_undo(&settings::folder(), &key);
        }
    });
}

/// True for the first copy only. Held until the program ends.
fn only_copy(name: PCWSTR) -> bool {
    unsafe { CreateMutexW(None, false, name).is_ok() && GetLastError() != ERROR_ALREADY_EXISTS }
}

fn main() {
    let has = |name: &str| std::env::args().any(|a| a == name);
    let live = has("--live-test");
    // The whole program, tray icon included, but never acting on any window. For measuring memory and CPU.
    let test = live || has("--idle-test");
    // Two copies would both correct the same typing.
    if !has("--idle-test") && !only_copy(w!("Local\\SmartAutocorrect")) {
        if live {
            let _ = std::fs::write(settings::folder().join(livetest::RESULT), "Smart Autocorrect is already running and would react to the test keys.\r\nChoose Exit in its tray menu, then run the test again. Nothing was typed.\r\nSTOPPED EARLY\r\n");
        }
        return;
    }
    hook::TEST_ONLY.store(test, Relaxed);
    let loaded = load_config(hook::FixAgain::All);
    probe::start();
    if !test {
        start_learning();
    }
    std::thread::spawn(|| {
        if let Err(e) = hook::run() {
            let text = HSTRING::from(format!("Windows did not allow Smart Autocorrect to see the keyboard.\n{e}"));
            unsafe { MessageBoxW(None, &text, w!("Smart Autocorrect"), MB_ICONERROR) };
            std::process::exit(1);
        }
    });
    let _ = if live { livetest::run() } else { tray::run(&loaded) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_is_refused() {
        let name = HSTRING::from(format!("Local\\SmartAutocorrectUnitTest{}", std::process::id()));
        assert!(only_copy(PCWSTR(name.as_ptr())));
        assert!(!only_copy(PCWSTR(name.as_ptr())));
    }
}
