//! The icon near the clock and its menu.
use crate::{hook, load_config, quickadd, settings};
use std::sync::atomic::{AtomicBool, AtomicIsize};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::OnceLock;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_SYSTEM_AWARE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TRAY: u32 = WM_APP + 1;
const PAUSE: usize = 1;
const STARTUP: usize = 2;
const OPEN_SETTINGS: usize = 3;
const OPEN_TYPOS: usize = 4;
const OPEN_IGNORE: usize = 5;
const RELOAD: usize = 6;
const EXIT: usize = 7;
const ADD: usize = 8;
const OPEN_LEARNED: usize = 9;
/// The shortcut works. False when another program has it.
static SHORTCUT_WORKS: AtomicBool = AtomicBool::new(false);
static TRAY_WINDOW: AtomicIsize = AtomicIsize::new(0);
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("SmartAutocorrect");
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

pub fn run(loaded: &Result<Vec<String>, String>) -> windows::core::Result<()> {
    unsafe {
        // Sharp text in the "add a word" window on scaled screens.
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let instance = GetModuleHandleW(None)?;
        let class = w!("SmartAutocorrectTray");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        let _ = TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let hwnd = CreateWindowExW(Default::default(), class, w!("Smart Autocorrect"), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        show_icon(hwnd, NIM_ADD, None);
        TRAY_WINDOW.store(hwnd.0 as isize, Relaxed);
        let taken = set_shortcut(hwnd);
        match loaded {
            Ok(problems) if problems.is_empty() => {
                if let Some(text) = taken {
                    show_icon(hwnd, NIM_MODIFY, Some(&text));
                }
            }
            Ok(problems) => report(hwnd, problems),
            Err(why) => show_icon(hwnd, NIM_MODIFY, Some(&format!("{why} Nothing is corrected until you choose Reload settings."))),
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if quickadd::handle(&msg) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        TRAY if matches!(l.0 as u32, WM_RBUTTONUP | WM_LBUTTONUP) => menu(hwnd),
        WM_COMMAND => command(hwnd, w.0 & 0xffff),
        WM_HOTKEY => add_word(GetForegroundWindow()),
        WM_DESTROY => {
            show_icon(hwnd, NIM_DELETE, None);
            PostQuitMessage(0);
        }
        m if Some(&m) == TASKBAR_CREATED.get() => show_icon(hwnd, NIM_ADD, None),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    LRESULT(0)
}

unsafe fn menu(hwnd: HWND) {
    let (Ok(menu), Ok(files)) = (CreatePopupMenu(), CreatePopupMenu()) else { return };
    let paused = hook::PAUSED.load(Relaxed);
    let _ = AppendMenuW(files, MF_STRING, OPEN_SETTINGS, w!("Settings and apps"));
    let _ = AppendMenuW(files, MF_STRING, OPEN_TYPOS, w!("My typos"));
    let _ = AppendMenuW(files, MF_STRING, OPEN_IGNORE, w!("Words to leave alone"));
    let _ = AppendMenuW(files, MF_STRING, OPEN_LEARNED, w!("Learned from undo"));
    let _ = AppendMenuW(menu, MF_STRING, ADD, &HSTRING::from(add_label()));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, PAUSE, if paused { w!("Resume") } else { w!("Pause") });
    let _ = AppendMenuW(menu, if starts_with_windows() { MF_CHECKED } else { MF_STRING }, STARTUP, w!("Start with Windows"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_POPUP, files.0 as usize, w!("Open settings"));
    let _ = AppendMenuW(menu, MF_STRING, RELOAD, w!("Reload settings"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, EXIT, w!("Exit"));
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(hwnd); // otherwise the menu does not close when clicking elsewhere
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
}

/// Takes the shortcut from settings.txt. Returns what to tell the owner if another program already has it.
unsafe fn set_shortcut(hwnd: HWND) -> Option<String> {
    let _ = UnregisterHotKey(Some(hwnd), 1);
    SHORTCUT_WORKS.store(false, Relaxed);
    let s = hook::shortcut().filter(|_| !hook::TEST_ONLY.load(Relaxed))?;
    let on = |yes: bool, m: HOT_KEY_MODIFIERS| if yes { m } else { Default::default() };
    let held = MOD_NOREPEAT | on(s.ctrl, MOD_CONTROL) | on(s.alt, MOD_ALT) | on(s.shift, MOD_SHIFT) | on(s.win, MOD_WIN);
    let works = RegisterHotKey(Some(hwnd), 1, held, s.key as u32).is_ok();
    SHORTCUT_WORKS.store(works, Relaxed);
    (!works).then(|| format!("{} is already used by another program. Choose another quick add shortcut in settings.txt, or use the menu here.", s.name))
}

fn add_label() -> String {
    match hook::shortcut() {
        Some(s) if SHORTCUT_WORKS.load(Relaxed) => format!("Add a word...\t{}", s.name),
        Some(s) => format!("Add a word... ({} is used by another program)", s.name),
        None => "Add a word...".to_string(),
    }
}

unsafe fn add_word(previous: HWND) {
    let last = hook::LAST_WORD.lock().unwrap().clone();
    quickadd::show(last, settings::folder(), previous, |word| {
        load_config(hook::FixAgain::Word(word.to_string()))?;
        set_shortcut(HWND(TRAY_WINDOW.load(Relaxed) as *mut _));
        Ok(())
    });
}

unsafe fn command(hwnd: HWND, id: usize) {
    let open = |file: &str| {
        let path = settings::folder().join(file);
        let _ = settings::load(&settings::folder()); // puts back a deleted file
        ShellExecuteW(None, w!("open"), w!("notepad.exe"), &HSTRING::from(format!("\"{}\"", path.display())), None, SW_SHOWNORMAL);
    };
    match id {
        PAUSE => {
            hook::PAUSED.fetch_xor(true, Relaxed);
            show_icon(hwnd, NIM_MODIFY, None);
        }
        STARTUP => set_start_with_windows(!starts_with_windows()),
        OPEN_SETTINGS => open(settings::SETTINGS),
        OPEN_TYPOS => open(settings::TYPOS),
        OPEN_IGNORE => open(settings::IGNORE),
        OPEN_LEARNED => open(settings::LEARNED),
        ADD => add_word(HWND(hook::LAST_WINDOW.load(Relaxed) as *mut _)),
        RELOAD => match load_config(hook::FixAgain::All) {
            Ok(problems) => match set_shortcut(hwnd) {
                Some(text) if problems.is_empty() => show_icon(hwnd, NIM_MODIFY, Some(&text)),
                _ => report(hwnd, &problems),
            },
            Err(why) => show_icon(hwnd, NIM_MODIFY, Some(&format!("{why} Your earlier settings are still in use. Close it and reload again."))),
        },
        EXIT => drop(DestroyWindow(hwnd)),
        _ => {}
    }
}

unsafe fn report(hwnd: HWND, problems: &[String]) {
    let text = match problems.first() {
        None => "Settings reloaded.".to_string(),
        Some(first) => format!("{} line(s) in the settings files were not understood and are skipped. First one: {first}", problems.len()),
    };
    show_icon(hwnd, NIM_MODIFY, Some(&text));
}

fn copy_text(to: &mut [u16], text: &str) {
    let room = to.len() - 1;
    for (slot, unit) in to[..room].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

unsafe fn show_icon(hwnd: HWND, action: NOTIFY_ICON_MESSAGE, balloon: Option<&str>) {
    let paused = hook::PAUSED.load(Relaxed);
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: draw_icon(paused).unwrap_or_default(),
        ..Default::default()
    };
    copy_text(&mut data.szTip, if paused { "Smart Autocorrect (paused)" } else { "Smart Autocorrect" });
    if let Some(text) = balloon {
        data.uFlags |= NIF_INFO;
        copy_text(&mut data.szInfoTitle, "Smart Autocorrect");
        copy_text(&mut data.szInfo, text);
    }
    let _ = Shell_NotifyIconW(action, &data);
    let _ = DestroyIcon(data.hIcon);
}

/// A white tick on a blue square, grey when paused.
unsafe fn draw_icon(paused: bool) -> windows::core::Result<HICON> {
    const N: i32 = 32;
    let back: u32 = if paused { 0xff80_8080 } else { 0xff1e_6fd9 };
    let near = |x: i32, y: i32, a: (i32, i32), b: (i32, i32)| {
        let t = (((x - a.0) * (b.0 - a.0) + (y - a.1) * (b.1 - a.1)) as f32 / ((b.0 - a.0).pow(2) + (b.1 - a.1).pow(2)) as f32).clamp(0.0, 1.0);
        let (dx, dy) = (x as f32 - a.0 as f32 - t * (b.0 - a.0) as f32, y as f32 - a.1 as f32 - t * (b.1 - a.1) as f32);
        dx * dx + dy * dy < 6.5
    };
    let pixels: Vec<u32> = (0..N * N)
        .map(|i| {
            let (x, y) = (i % N, i / N);
            let edge = |v: i32| (5 - v).max(v - (N - 6)).max(0);
            if edge(x).pow(2) + edge(y).pow(2) > 26 {
                0
            } else if near(x, y, (8, 16), (14, 22)) || near(x, y, (14, 22), (24, 10)) {
                0xffff_ffff
            } else {
                back
            }
        })
        .collect();
    let colour = CreateBitmap(N, N, 1, 32, Some(pixels.as_ptr().cast()));
    let mask = CreateBitmap(N, N, 1, 1, None);
    let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: colour, ..Default::default() });
    let _ = DeleteObject(colour.into());
    let _ = DeleteObject(mask.into());
    icon
}

fn starts_with_windows() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

fn set_start_with_windows(on: bool) {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let value: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME, REG_SZ.0, Some(value.as_ptr().cast()), (value.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_draw() {
        for paused in [false, true] {
            let icon = unsafe { draw_icon(paused) }.unwrap();
            assert!(!icon.is_invalid());
            unsafe { DestroyIcon(icon) }.unwrap();
        }
    }

    #[test]
    fn long_text_is_cut_to_fit() {
        let mut to = [0u16; 4];
        copy_text(&mut to, "abcdef");
        assert_eq!(to, [97, 98, 99, 0]);
    }
}
