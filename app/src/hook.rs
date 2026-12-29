//! The keyboard hook. Every decision is made in `core`; this file only talks to Windows.
//!
//! Why typing order is safe: Windows waits for this hook before it handles the next physical key. The edit is
//! sent from inside the hook, so it lands before the key that caused it and before anything typed later.
use crate::core::{Context, Core, Edit, Key, LastWord, Outcome};
use crate::probe;
use crate::punctuation::Words;
use crate::settings::{has_inline_suggestions, AppMode, Settings, Shortcut};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Marks keys sent by this program so it ignores them.
const OURS: usize = 0x5AC0_44EC;
/// Marks keys sent by the live test.
pub const TEST: usize = 0x5AC0_7E57;

/// A key that reaches the hook this late (ms) may already have been given to the app without waiting for the hook.
const LATE: u32 = 200;

pub enum FixAgain {
    All,
    Word(String),
}

pub struct Config {
    pub settings: Settings,
    pub words: Box<dyn Words + Send + Sync>,
    /// Words undone earlier in this run that may be fixed again.
    pub fix_again: FixAgain,
}

static CONFIG: Mutex<Option<Arc<Config>>> = Mutex::new(None);
pub static PAUSED: AtomicBool = AtomicBool::new(false);
/// Live test: act only in this process's own window.
pub static TEST_ONLY: AtomicBool = AtomicBool::new(false);
pub static FOREIGN_KEYS: AtomicU32 = AtomicU32::new(0);
/// Live test: microseconds spent in the hook per key press, whether an edit was sent, and whether it was an earlier case.
pub static TIMES: Mutex<Vec<(u32, bool, bool)>> = Mutex::new(Vec::new());
/// Live test: events Windows did not accept.
pub static REFUSED: AtomicU32 = AtomicU32::new(0);
pub static CLICKS: AtomicU32 = AtomicU32::new(0);

/// The last word typed in an ordinary box, for the "add a word" window.
pub static LAST_WORD: Mutex<Option<LastWord>> = Mutex::new(None);
/// The window that last got a key, to give the focus back to.
pub static LAST_WINDOW: AtomicIsize = AtomicIsize::new(0);
/// Undone fixes go to a separate thread that writes them down. The hook never touches files.
pub static UNDONE: OnceLock<Sender<String>> = OnceLock::new();

pub fn set_config(c: Config) {
    *CONFIG.lock().unwrap() = Some(Arc::new(c));
}

pub fn shortcut() -> Option<Shortcut> {
    CONFIG.lock().unwrap().as_ref()?.settings.shortcut.clone()
}

struct State {
    core: Core,
    config: Option<Arc<Config>>,
    window: HWND,
    focus: HWND,
    exe: String,
    mode: AppMode,
    password_box: bool,
    /// One of this program's own windows.
    own: bool,
    clicks: u32,
    held: u32,
    last_key: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        core: Core::new(), config: None, window: HWND::default(), focus: HWND::default(), exe: String::new(),
        mode: AppMode::Off, password_box: false, own: false, clicks: 0, held: 0, last_key: 0,
    });
}

/// Runs the hooks until the program ends. Returns only if Windows refuses the hook.
pub fn run() -> windows::core::Result<()> {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        std::thread::spawn(|| {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            let _ = hook_loop(WH_MOUSE_LL, mouse);
        });
        hook_loop(WH_KEYBOARD_LL, keyboard)
    }
}

unsafe fn hook_loop(kind: WINDOWS_HOOK_ID, f: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT) -> windows::core::Result<()> {
    let module = GetModuleHandleW(None)?;
    let mut hook = SetWindowsHookExW(kind, Some(f), Some(module.into()), 0)?;
    // Windows silently drops a hook it once found slow (after sleep, say), so renew it now and then between key presses.
    SetTimer(None, 0, 60_000, None);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
        let idle = STATE.with_borrow(|s| GetTickCount().wrapping_sub(s.last_key) > 2000);
        if msg.message == WM_TIMER && idle {
            if let Ok(new) = SetWindowsHookExW(kind, Some(f), Some(module.into()), 0) {
                let _ = UnhookWindowsHookEx(hook);
                hook = new;
                // Keys may have been missed while the old hook was gone.
                STATE.with_borrow_mut(|s| s.core.on_key(Key::Reset, false, &quiet()));
            }
        }
    }
    Ok(())
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
        CLICKS.fetch_add(1, Relaxed);
    }
    CallNextHookEx(None, code, w, l)
}

unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        // Keys of a live test are for the copy that runs the test.
        if k.dwExtraInfo != OURS && (k.dwExtraInfo != TEST || TEST_ONLY.load(Relaxed)) {
            let started = Instant::now();
            note_foreign(k.dwExtraInfo);
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            // The state is released before sending, because sending calls this hook again.
            let (out, inline, undone) = STATE.with_borrow_mut(|s| {
                let out = s.key(k, down);
                let mut shared = LAST_WORD.lock().unwrap();
                if shared.as_ref() != s.core.last_word() {
                    *shared = s.core.last_word().cloned();
                }
                let mut undone = s.core.take_undone();
                if !s.config.as_ref().is_some_and(|c| c.settings.learn) {
                    undone.clear();
                }
                (out, has_inline_suggestions(&s.exe), undone)
            });
            let mut refused = false;
            if let Some(edit) = &out.edit {
                refused = !send(edit, inline);
                if refused {
                    // Windows took none of it, so the key itself must go through and nothing is known any more.
                    STATE.with_borrow_mut(|s| s.core.on_key(Key::Reset, false, &quiet()));
                }
            }
            if let Some(send) = UNDONE.get() {
                undone.into_iter().for_each(|key| drop(send.send(key)));
            }
            if down && k.dwExtraInfo == TEST {
                TIMES.lock().unwrap().push((started.elapsed().as_micros() as u32, out.edit.is_some(), false));
            }
            if out.swallow && !refused {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}

fn is_late(now: u32, k: &KBDLLHOOKSTRUCT) -> bool {
    // Programs that send keys wait for the hook themselves, so only real key presses can be late.
    !k.flags.contains(LLKHF_INJECTED) && (LATE..u32::MAX / 2).contains(&now.wrapping_sub(k.time))
}

impl State {
    fn key(&mut self, k: &KBDLLHOOKSTRUCT, down: bool) -> Outcome {
        let none = Outcome::default();
        self.last_key = k.time;
        if !down {
            if self.held == k.vkCode {
                self.held = 0;
            }
            return none;
        }
        let repeat = std::mem::replace(&mut self.held, k.vkCode) == k.vkCode;
        let vk = VIRTUAL_KEY(k.vkCode as u16);
        let ignored = matches!(
            vk,
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_RMENU | VK_CAPITAL | VK_NUMLOCK | VK_SCROLL
        ) || (0xA6..=0xB7).contains(&vk.0) // volume and media keys
            || vk.0 == 0xFF;
        if ignored {
            return none;
        }

        let thread = self.look_at_window();
        if is_late(unsafe { GetTickCount() }, k) {
            self.core.on_key(Key::Reset, false, &quiet());
            return none;
        }
        if k.flags.contains(LLKHF_INJECTED) && k.dwExtraInfo != TEST {
            self.core.forget_undo(); // another program is deleting something, not the owner undoing
        }
        if PAUSED.load(Relaxed) || self.mode == AppMode::Off || self.password_box {
            self.core.on_key(Key::Reset, false, &quiet());
            if !self.own {
                self.core.forget_word(); // the "add a word" window keeps it
            }
            return none;
        }
        let Some(config) = self.config.clone() else { return none };
        let layout = unsafe { GetKeyboardLayout(thread) };
        let key = read_key(vk, k.scanCode, layout);

        let check = config.settings.check_boxes && self.mode == AppMode::Full;
        if check {
            if let Some((ticket, seen)) = probe::take_answer() {
                self.core.field_info(ticket, seen.safe, seen.before.as_deref());
                self.core.search_box(ticket, seen.search);
            }
        }
        let ctx = Context {
            rules: config.settings.rules_for(&self.exe),
            words: &*config.words,
            ignore: &config.settings.ignore,
            learned: &config.settings.learned,
            suggestions: has_inline_suggestions(&self.exe),
            can_edit: !is_down(VK_CONTROL) && !is_down(VK_MENU),
        };
        if !check {
            self.core.trust();
        }
        let out = self.core.on_key(key, repeat, &ctx);
        if out.probe && check {
            probe::ask(self.core.ticket());
        }
        out
    }

    /// Notices clicks, window changes, focus changes and new settings. Returns the thread that gets the keys.
    fn look_at_window(&mut self) -> u32 {
        unsafe {
            let window = GetForegroundWindow();
            let mut pid = 0;
            let mut thread = GetWindowThreadProcessId(window, Some(&mut pid));
            let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            let focus = GetGUIThreadInfo(thread, &mut info).map(|_| info.hwndFocus).unwrap_or_default();
            let mut focus_pid = pid;
            if !focus.is_invalid() {
                thread = GetWindowThreadProcessId(focus, Some(&mut focus_pid));
            }
            let config = CONFIG.lock().unwrap().clone();
            let new_config = config.as_ref().map(Arc::as_ptr) != self.config.as_ref().map(Arc::as_ptr);
            let clicks = CLICKS.load(Relaxed);
            let moved = window != self.window || focus != self.focus;
            if moved || new_config || clicks != self.clicks {
                self.core.on_key(Key::Reset, false, &quiet());
            }
            if let (true, Some(c)) = (new_config, &config) {
                match &c.fix_again {
                    FixAgain::All => self.core.fix_again(None),
                    FixAgain::Word(w) => self.core.fix_again(Some(w)),
                }
            }
            if moved || new_config {
                self.exe = exe_name(pid);
                if self.exe == "applicationframehost.exe" {
                    self.exe = exe_name(focus_pid); // Store apps live inside a window of this shared host
                }
                self.mode = config.as_ref().map_or(AppMode::Off, |c| c.settings.app_mode(&self.exe));
                // The live test acts only in its own window; otherwise our own "add a word" window is left alone.
                self.own = pid == std::process::id();
                if TEST_ONLY.load(Relaxed) != self.own {
                    self.mode = AppMode::Off;
                }
                if !self.own {
                    LAST_WINDOW.store(window.0 as isize, Relaxed);
                }
                self.password_box = is_password_edit(focus);
            }
            (self.window, self.focus, self.clicks, self.config) = (window, focus, clicks, config);
            thread
        }
    }
}

fn quiet() -> Context<'static> {
    static EMPTY: std::sync::LazyLock<crate::punctuation::WordSet> = std::sync::LazyLock::new(Default::default);
    Context { rules: Default::default(), words: &|_: &str, _: Option<&str>| None, ignore: &EMPTY, learned: &EMPTY, suggestions: false, can_edit: false }
}

fn exe_name(pid: u32) -> String {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        if ok.is_err() {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().unwrap_or_default().to_lowercase()
    }
}

/// Classic Windows password boxes, which can be recognised instantly.
fn is_password_edit(focus: HWND) -> bool {
    unsafe {
        let mut name = [0u16; 64];
        let n = GetClassNameW(focus, &mut name).max(0) as usize;
        String::from_utf16_lossy(&name[..n]).to_lowercase().contains("edit") && GetWindowLongW(focus, GWL_STYLE) & ES_PASSWORD != 0
    }
}

fn read_key(vk: VIRTUAL_KEY, scan: u32, layout: HKL) -> Key {
    let (ctrl, alt) = (is_down(VK_CONTROL), is_down(VK_MENU));
    let altgr = ctrl && alt;
    // Chinese, Japanese and Korean typing turns keys into other text, so stay out of it.
    let composing = matches!(layout.0 as usize & 0x3ff, 0x04 | 0x11 | 0x12);
    if composing || (ctrl != alt) || is_down(VK_LWIN) || is_down(VK_RWIN) {
        return Key::Reset;
    }
    match vk {
        VK_BACK if !altgr => return Key::Backspace,
        VK_RETURN if !altgr => return Key::Enter,
        VK_TAB if !altgr => return if is_down(VK_SHIFT) { Key::Reset } else { Key::Tab },
        VK_PACKET | VK_ESCAPE => return Key::Reset,
        _ => {}
    }
    let mut keys = [0u8; 256];
    for (key, on) in [(VK_SHIFT, is_down(VK_SHIFT)), (VK_CONTROL, altgr), (VK_MENU, altgr)] {
        keys[key.0 as usize] = if on { 0x80 } else { 0 };
    }
    keys[VK_CAPITAL.0 as usize] = unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 } as u8;
    keys[VK_NUMLOCK.0 as usize] = unsafe { GetKeyState(VK_NUMLOCK.0 as i32) & 1 } as u8;
    let mut buf = [0u16; 8];
    // Flag 4: only look, so a waiting accent key is not used up.
    let n = unsafe { ToUnicodeEx(vk.0 as u32, scan, &keys, &mut buf, 4, Some(layout)) };
    match n {
        1 => char::from_u32(buf[0] as u32).filter(|c| !c.is_control()).map_or(Key::Reset, Key::Char),
        n if n < 0 => Key::Dead,
        _ => Key::Reset,
    }
}

fn key_input(vk: VIRTUAL_KEY, unit: u16, flags: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: mark } } }
}

pub fn tap(vk: VIRTUAL_KEY, mark: usize) -> [INPUT; 2] {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    [key_input(vk, scan, Default::default(), mark), key_input(vk, scan, KEYEVENTF_KEYUP, mark)]
}

pub fn send_inputs(inputs: &[INPUT]) -> u32 {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) }
}

/// Brings one of this program's own windows to the front. Windows only allows that for the program that got input
/// last, and an empty mouse event (no movement, no click) counts as input.
pub fn bring_to_front(window: HWND) -> bool {
    let nothing = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwExtraInfo: OURS, ..Default::default() } } };
    for _ in 0..5 {
        unsafe {
            if GetForegroundWindow() == window {
                return true;
            }
            send_inputs(&[nothing]);
            let _ = BringWindowToTop(window);
            let _ = SetForegroundWindow(window);
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    unsafe { GetForegroundWindow() == window }
}

/// False when Windows refused all of it.
fn send(edit: &Edit, inline: bool) -> bool {
    let mut inputs = Vec::with_capacity(edit.backspaces * 2 + edit.text.len() * 2 + 6);
    // Shift is let go for a moment, so the backspaces are plain ones.
    let shifts: Vec<_> = [VK_LSHIFT, VK_RSHIFT].into_iter().filter(|&k| is_down(k)).collect();
    inputs.extend(shifts.iter().map(|&k| tap(k, OURS)[1]));
    let letter = |unit: u16| [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|f| key_input(VIRTUAL_KEY(0), unit, f, OURS));
    let mut backspaces = edit.backspaces;
    if inline {
        inputs.extend(letter(b'x' as u16)); // replaces a selected suggestion; deleted again straight away
        backspaces += 1;
    }
    for _ in 0..backspaces {
        inputs.extend(tap(VK_BACK, OURS));
    }
    for unit in edit.text.encode_utf16() {
        inputs.extend(letter(unit));
    }
    inputs.extend(shifts.iter().map(|&k| tap(k, OURS)[0]));
    let sent = send_inputs(&inputs);
    if TEST_ONLY.load(Relaxed) && sent as usize != inputs.len() {
        REFUSED.fetch_add(inputs.len() as u32 - sent, Relaxed);
    }
    sent > 0
}

/// Live test only: counts keys that did not come from the test (the owner typing, or another tool reacting).
pub fn note_foreign(mark: usize) {
    if TEST_ONLY.load(Relaxed) && mark != TEST {
        FOREIGN_KEYS.fetch_add(1, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_keys() {
        let key = |time: u32, flags| KBDLLHOOKSTRUCT { time, flags, ..Default::default() };
        let real = KBDLLHOOKSTRUCT_FLAGS(0);
        assert!(!is_late(1000, &key(1000, real)) && !is_late(1150, &key(1000, real)));
        assert!(is_late(1300, &key(1000, real)));
        assert!(is_late(250, &key(u32::MAX - 50, real)), "the clock wraps round after 49 days");
        assert!(!is_late(1000, &key(1016, real)), "slightly in the future because of clock steps");
        assert!(!is_late(1300, &key(1000, LLKHF_INJECTED)));
    }
}
