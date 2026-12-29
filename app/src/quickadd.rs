//! The small "add a word" window: always change this word to that, or never change it.
use crate::core::LastWord;
use crate::{files, hook};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETSEL};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

const SAVE: usize = 1; // Enter
const CLOSE: usize = 2; // Escape
const ALWAYS: usize = 10;
const NEVER: usize = 11;
/// The longest word, and the longest text it can become.
const LIMITS: [usize; 2] = [100, 500];

/// Applies the changed files; the word may be fixed again. Returns what went wrong.
type Apply = fn(&str) -> Result<(), String>;

struct Open {
    window: HWND,
    word: HWND,
    to: HWND,
    always: HWND,
    message: HWND,
    folder: PathBuf,
    /// What was filled in, to see whether the owner has typed something since.
    filled: [String; 2],
    /// Gets the focus back.
    previous: HWND,
    apply: Apply,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

fn with<T>(f: impl FnOnce(&Open) -> T) -> Option<T> {
    OPEN.with_borrow(|o| o.as_ref().map(f))
}

pub fn show(last: Option<LastWord>, folder: PathBuf, previous: HWND, apply: Apply) {
    unsafe { refill(&last, previous) };
    let window = with(|o| o.window).or_else(|| unsafe { create(last, folder, previous, apply) }.ok());
    if let Some(window) = window {
        unsafe {
            let _ = ShowWindow(window, SW_SHOW);
            hook::bring_to_front(window);
            if let Some((word, to)) = with(|o| (o.word, o.to)) {
                let _ = SetFocus(Some(if read(word).is_empty() { word } else { to }));
            }
        }
    }
}

/// What goes in the two boxes.
fn offer(last: &Option<LastWord>) -> [String; 2] {
    last.as_ref().map(|l| [l.typed.clone(), if l.now == l.typed { String::new() } else { l.now.clone() }]).unwrap_or_default()
}

/// The shortcut was pressed again while the window is open: offer the newest word, unless the owner has begun typing.
unsafe fn refill(last: &Option<LastWord>, previous: HWND) {
    let Some((window, word, to, message, filled)) = with(|o| (o.window, o.word, o.to, o.message, o.filled.clone())) else { return };
    if previous == window {
        return; // pressed in this window itself
    }
    let new = offer(last);
    let untouched = [read(word), read(to)] == filled;
    if untouched && new != filled {
        for (edit, text) in [(word, &new[0]), (to, &new[1]), (message, &String::new())] {
            let _ = SetWindowTextW(edit, &HSTRING::from(text.as_str()));
        }
        SendMessageW(to, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
    OPEN.with_borrow_mut(|o| {
        if let Some(o) = o {
            o.previous = previous;
            if untouched {
                o.filled = new;
            }
        }
    });
}

/// Gives Enter, Escape and Tab their usual meaning. True if the message was used up.
pub fn handle(msg: &MSG) -> bool {
    with(|o| o.window).is_some_and(|window| unsafe { IsDialogMessageW(window, msg) }.as_bool())
}

unsafe fn font() -> HFONT {
    static FONT: OnceLock<isize> = OnceLock::new();
    HFONT(*FONT.get_or_init(|| {
        let mut m = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        let _ = SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, m.cbSize, Some((&raw mut m).cast()), Default::default());
        CreateFontIndirectW(&m.lfMessageFont).0 as isize
    }) as *mut _)
}

/// Builds the window without showing it.
unsafe fn create(last: Option<LastWord>, folder: PathBuf, previous: HWND, apply: Apply) -> windows::core::Result<HWND> {
    let instance = GetModuleHandleW(None)?;
    let class = w!("SmartAutocorrectAdd");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance.into(),
        lpszClassName: class,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
        ..Default::default()
    });
    let size = |n: i32| n * GetDpiForSystem() as i32 / 96;
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let mut r = RECT { right: size(420), bottom: size(190), ..Default::default() };
    AdjustWindowRectEx(&mut r, style, false, WS_EX_TOPMOST)?;
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromWindow(previous, MONITOR_DEFAULTTOPRIMARY), &mut m);
    let (x, y) = ((m.rcWork.left + m.rcWork.right - width) / 2, (m.rcWork.top + m.rcWork.bottom - height) / 2);
    let title = w!("Add a word - Smart Autocorrect");
    let window = CreateWindowExW(WS_EX_TOPMOST, class, title, style, x, y, width, height, None, None, Some(instance.into()), None)?;

    let add = |class: PCWSTR, text: &str, extra: WINDOW_STYLE, id: usize, [x, y, w, h]: [i32; 4]| {
        let edge = if class == w!("EDIT") { WS_EX_CLIENTEDGE } else { Default::default() };
        let menu = Some(HMENU(id as *mut _));
        let style = WS_CHILD | WS_VISIBLE | extra;
        let made = CreateWindowExW(edge, class, &HSTRING::from(text), style, size(x), size(y), size(w), size(h), Some(window), menu, Some(instance.into()), None)?;
        SendMessageW(made, WM_SETFONT, Some(WPARAM(font().0 as usize)), Some(LPARAM(1)));
        windows::core::Result::Ok(made)
    };
    let edit = WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    let radio = WS_TABSTOP | WINDOW_STYLE(BS_AUTORADIOBUTTON as u32);
    let filled = offer(&last);
    let controls = (|| {
        add(w!("STATIC"), "Word:", Default::default(), 0, [16, 19, 170, 20])?;
        let word = add(w!("EDIT"), &filled[0], edit, 0, [190, 16, 214, 24])?;
        let always = add(w!("BUTTON"), "&Always change this to", radio | WS_GROUP, ALWAYS, [16, 52, 170, 22])?;
        let to = add(w!("EDIT"), &filled[1], edit, 0, [190, 51, 214, 24])?;
        add(w!("BUTTON"), "&Never change this", radio, NEVER, [16, 82, 170, 22])?;
        for (edit, limit) in [word, to].into_iter().zip(LIMITS) {
            SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(limit)), None);
        }
        let message = add(w!("STATIC"), "", Default::default(), 0, [16, 114, 388, 20])?;
        add(w!("BUTTON"), "Save", WS_TABSTOP | WS_GROUP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32), SAVE, [222, 148, 86, 28])?;
        add(w!("BUTTON"), "Cancel", WS_TABSTOP, CLOSE, [318, 148, 86, 28])?;
        windows::core::Result::Ok(Open { window, word, to, always, message, folder, filled: filled.clone(), previous, apply })
    })();
    match controls {
        Ok(open) => {
            SendMessageW(open.always, BM_SETCHECK, Some(WPARAM(1)), None);
            SendMessageW(open.to, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            OPEN.set(Some(open));
            Ok(window)
        }
        Err(e) => {
            let _ = DestroyWindow(window);
            Err(e)
        }
    }
}

unsafe fn read(edit: HWND) -> String {
    let mut buf = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
    let n = GetWindowTextW(edit, &mut buf).max(0) as usize;
    String::from_utf16_lossy(&buf[..n]).trim().to_string()
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // The high part is 0 for a click, a shortcut or Enter; text boxes use it for their own news.
        WM_COMMAND if w.0 >> 16 == 0 => match w.0 {
            SAVE => save(),
            CLOSE => close(),
            ALWAYS | NEVER => {
                if let Some(to) = with(|o| o.to) {
                    let _ = EnableWindow(to, w.0 == ALWAYS);
                }
            }
            _ => {}
        },
        WM_COMMAND if w.0 >> 16 == EN_MAXTEXT as usize => {
            if let Some(message) = with(|o| o.message) {
                let _ = SetWindowTextW(message, w!("That does not fit, so the end was left out."));
            }
        }
        WM_CLOSE => close(),
        _ => return DefWindowProcW(window, msg, w, l),
    }
    LRESULT(0)
}

unsafe fn save() {
    let Some((word, to, message, folder, apply)) = with(|o| {
        let always = SendMessageW(o.always, BM_GETCHECK, None, None).0 == 1;
        (read(o.word), always.then(|| read(o.to)), o.message, o.folder.clone(), o.apply)
    }) else {
        return;
    };
    let result = match (files::problem_with(&word, to.as_deref()), &to) {
        (Some(problem), _) => Err(problem.to_string()),
        (None, Some(to)) => files::add_typo(&folder, &word, to),
        (None, None) => files::add_ignore(&folder, &word),
    };
    match result.and_then(|_| apply(&files::plain_key(&word))) {
        Ok(()) => close(),
        Err(why) => drop(SetWindowTextW(message, &HSTRING::from(why))),
    }
}

/// The focus goes back first, while this program is still allowed to give it away.
unsafe fn close() {
    let Some(open) = OPEN.take() else { return };
    if !open.previous.is_invalid() && IsWindow(Some(open.previous)).as_bool() {
        let _ = SetForegroundWindow(open.previous);
    }
    let _ = DestroyWindow(open.window);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Folder;
    use crate::settings::{self, IGNORE, TYPOS};
    use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_RETURN};

    /// The real window, never shown. Keys are put in its own message queue, not typed.
    unsafe fn open(f: &Folder, typed: &str, now: &str, apply: Apply) -> (HWND, HWND) {
        let last = (!typed.is_empty()).then(|| LastWord { typed: typed.into(), now: now.into() });
        create(last, f.0.clone(), HWND::default(), apply).unwrap();
        with(|o| (o.word, o.to)).unwrap()
    }
    unsafe fn press(control: HWND, key: VIRTUAL_KEY) {
        PostMessageW(Some(control), WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(1)).unwrap();
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if !handle(&msg) {
                DispatchMessageW(&msg);
            }
        }
    }
    fn is_open() -> bool {
        with(|_| ()).is_some()
    }

    #[test]
    fn saving_and_closing() {
        let f = Folder::new("window");
        settings::load(&f.0).unwrap();
        unsafe {
            // Enter saves "always change".
            let (word, to) = open(&f, "wrod", "wrod", |w| (w == "wrod").then_some(()).ok_or("wrong word".into()));
            assert_eq!((read(word), read(to)), ("wrod".to_string(), String::new()));
            press(to, VK_RETURN);
            assert!(is_open(), "nothing to change it to yet");
            assert_eq!(read(with(|o| o.message).unwrap()), "Type what it should become.");
            SetWindowTextW(to, w!("word")).unwrap();
            press(to, VK_RETURN);
            assert!(!is_open() && f.read(TYPOS).ends_with("\r\nwrod = word\r\n"));

            // "Never change", for a word that had been changed.
            let (word, to) = open(&f, "gonna", "going to", |_| Ok(()));
            assert_eq!((read(word), read(to)), ("gonna".to_string(), "going to".to_string()));
            let (window, always) = with(|o| (o.window, o.always)).unwrap();
            let never = GetDlgItem(Some(window), NEVER as i32).unwrap();
            SendMessageW(never, BM_CLICK, None, None);
            assert_eq!(SendMessageW(always, BM_GETCHECK, None, None).0, 0);
            press(word, VK_RETURN);
            assert!(!is_open() && f.read(IGNORE).ends_with("\r\ngonna\r\n"));

            // Escape changes nothing.
            let before = (f.read(TYPOS), f.read(IGNORE));
            let (_, to) = open(&f, "abc", "abd", |_| Ok(()));
            press(to, VK_ESCAPE);
            assert!(!is_open() && before == (f.read(TYPOS), f.read(IGNORE)));

            // A problem stays on screen.
            let (_, to) = open(&f, "abc", "abd", |_| Err("Could not reload.".into()));
            press(to, VK_RETURN);
            assert_eq!(read(with(|o| o.message).unwrap()), "Could not reload.");
            close();

            // The shortcut again, after typing elsewhere: the newest word, and the focus goes back to that window.
            let last = |typed: &str, now: &str| Some(LastWord { typed: typed.into(), now: now.into() });
            let (word, to) = open(&f, "abc", "abd", |_| Ok(()));
            let texts = || (read(word), read(to));
            let (window, elsewhere) = (with(|o| o.window).unwrap(), GetDesktopWindow());
            refill(&last("wrod", "word"), elsewhere);
            assert_eq!((texts(), with(|o| o.previous)), (("wrod".into(), "word".into()), Some(elsewhere)));
            refill(&None, window); // pressed in the window itself
            assert_eq!((texts(), with(|o| o.previous)), (("wrod".into(), "word".into()), Some(elsewhere)));
            refill(&last("one", "one"), elsewhere);
            assert_eq!(texts(), ("one".into(), "".into()));
            SetWindowTextW(to, w!("two")).unwrap(); // the owner has begun
            refill(&last("wrod", "word"), HWND::default());
            assert_eq!((texts(), with(|o| o.previous)), (("one".into(), "two".into()), Some(HWND::default())));
            // Long text: typing or pasting stops at the limit with a note, and nothing is cut without a word.
            let long = "x".repeat(600);
            for _ in 0..600 {
                SendMessageW(word, WM_CHAR, Some(WPARAM('x' as usize)), Some(LPARAM(1)));
            }
            assert_eq!(read(word).len(), LIMITS[0]);
            assert!(read(with(|o| o.message).unwrap()).contains("does not fit"));
            SetWindowTextW(word, w!("addr")).unwrap();
            SetWindowTextW(to, &HSTRING::from(long.as_str())).unwrap();
            save();
            assert!(!is_open() && f.read(TYPOS).ends_with(&format!("addr = {long}\r\n")));

            // With no word on offer the boxes start empty.
            let (word, to) = open(&f, "", "", |_| Ok(()));
            assert_eq!(read(word) + &read(to), "");
            close();
        }
    }
}
