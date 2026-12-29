//! `smart-autocorrect.exe --live-test`: opens its own small window, types into it with injected keys and checks the
//! result. The hook acts only in this process. It stops if the window loses focus or anyone else types.
use crate::hook::{self, send_inputs, tap, TEST};
use crate::settings::{self, Settings};
use std::fmt::Write;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Controls::EM_SETREADONLY;
use windows::Win32::UI::WindowsAndMessaging::*;

static PLAIN: AtomicIsize = AtomicIsize::new(0);
static SECRET: AtomicIsize = AtomicIsize::new(0);
static FIXED: AtomicIsize = AtomicIsize::new(0);
static LIST: AtomicIsize = AtomicIsize::new(0);
/// Every key message the test window received: message, value, milliseconds. Made-up test text only.
static RECEIVED: Mutex<Vec<(u32, usize, u32)>> = Mutex::new(Vec::new());
const FOCUS: u32 = WM_APP + 2;

/// Typing this fast, looking back may be skipped, but the text must never be damaged.
const FAST: &str = "wrong real words at full speed";
pub const RESULT: &str = "live-test-result.txt";

pub fn config(mut s: Settings) -> Settings {
    // The words come from words::StandIn.
    s.learned.clear();
    s.ignore.clear();
    s.rules = Default::default();
    s.check_boxes = true;
    s.off.clear();
    s.typos_only.clear();
    s
}

fn hwnd(a: &AtomicIsize) -> HWND {
    HWND(a.load(Relaxed) as *mut _)
}

unsafe extern "system" fn window(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        FOCUS => {
            let _ = SetFocus(Some(HWND(l.0 as *mut _)));
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    LRESULT(0)
}

pub fn run() -> windows::core::Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("SmartAutocorrectTest");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        let title = w!("Smart Autocorrect test - click here to start, then do not type or click");
        let main = CreateWindowExW(WS_EX_TOPMOST, class, title, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 200, 200, 640, 400, None, None, Some(instance.into()), None)?;
        let edit = |y, h, style: i32| {
            let style = WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(style as u32);
            CreateWindowExW(Default::default(), w!("EDIT"), None, style, 5, y, 610, h, Some(main), None, Some(instance.into()), None)
        };
        PLAIN.store(edit(5, 200, ES_MULTILINE | ES_AUTOVSCROLL)?.0 as isize, Relaxed);
        SECRET.store(edit(215, 28, ES_PASSWORD)?.0 as isize, Relaxed);
        FIXED.store(edit(250, 28, ES_READONLY)?.0 as isize, Relaxed);
        let style = WS_CHILD | WS_VISIBLE | WS_BORDER;
        let list = CreateWindowExW(Default::default(), w!("LISTBOX"), None, style, 5, 285, 610, 60, Some(main), None, Some(instance.into()), None)?;
        for item in [w!("helq"), w!("hello"), w!("so")] {
            SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(item.as_ptr() as isize)));
        }
        LIST.store(list.0 as isize, Relaxed);
        let _ = SetFocus(Some(hwnd(&PLAIN)));
        let main_id = main.0 as isize;
        std::thread::spawn(move || {
            let main = HWND(main_id as *mut _);
            let report = match drive(main) {
                Ok(r) => r,
                Err(r) => format!("{r}\nSTOPPED EARLY\n"),
            };
            let _ = std::fs::write(settings::folder().join(RESULT), report);
            let _ = PostMessageW(Some(main), WM_CLOSE, WPARAM(0), LPARAM(0));
        });
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if matches!(msg.message, WM_KEYDOWN | WM_CHAR | WM_LBUTTONDOWN) {
                RECEIVED.lock().unwrap().push((msg.message, msg.wParam.0, msg.time));
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

fn read(h: HWND) -> String {
    let mut buf = vec![0u16; 65536];
    let n = unsafe { SendMessageW(h, WM_GETTEXT, Some(WPARAM(buf.len())), Some(LPARAM(buf.as_mut_ptr() as isize))) }.0 as usize;
    String::from_utf16_lossy(&buf[..n]).replace("\r\n", "\n")
}

/// Waits until the box has caught up with everything typed (no change for 0.4 s, at most 8 s).
fn settled(edit: HWND) -> String {
    let started = Instant::now();
    let (mut last, mut since) = (read(edit), Instant::now());
    while since.elapsed().as_millis() < 400 && started.elapsed().as_secs() < 8 {
        std::thread::sleep(Duration::from_millis(50));
        let now = read(edit);
        if now != last {
            (last, since) = (now, Instant::now());
        }
    }
    last
}

/// `<` is Backspace, `~` is Backspace held down (let go by the next `<`), `^` is Left arrow.
fn keys(text: &str) -> Vec<INPUT> {
    let mut out = vec![];
    for c in text.chars() {
        let (vk, shift) = match c {
            '<' => (VK_BACK, false),
            '~' => {
                out.push(tap(VK_BACK, TEST)[0]);
                continue;
            }
            '^' => (VK_LEFT, false),
            '\n' => (VK_RETURN, false),
            c => {
                let k = unsafe { VkKeyScanW(c as u16) };
                (VIRTUAL_KEY(k as u16 & 0xff), k & 0x100 != 0)
            }
        };
        let shift = shift.then(|| tap(VK_LSHIFT, TEST));
        out.extend(shift.map(|s| s[0]));
        out.extend(tap(vk, TEST));
        out.extend(shift.map(|s| s[1]));
    }
    out
}

fn stop_reason() -> &'static str {
    if hook::FOREIGN_KEYS.load(Relaxed) > 0 { "Stopped: a key came from somewhere else." } else { "Stopped: a mouse click, or the test window lost the focus." }
}

fn drive(main: HWND) -> Result<String, String> {
    let mut log = String::new();
    std::thread::sleep(Duration::from_millis(200));
    // If Windows still refuses, a click on the window starts the test.
    hook::bring_to_front(main);
    let waiting = Instant::now();
    while unsafe { GetForegroundWindow() } != main && waiting.elapsed().as_secs() < 15 {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(700));
    let clicks = hook::CLICKS.load(Relaxed);
    // A click may move the caret, and Windows swallows keys while a title bar is held, so it ends the test too.
    let safe = || unsafe { GetForegroundWindow() } == main && hook::FOREIGN_KEYS.load(Relaxed) == 0 && hook::CLICKS.load(Relaxed) == clicks;
    hook::FOREIGN_KEYS.store(0, Relaxed); // keys typed elsewhere before the start do not matter
    if !safe() {
        return Err("Windows did not give the test window the focus. Nothing was typed.".into());
    }
    let long_in = "so ".to_string() + &"helq worqq, dontq qqlot of worqq! ".repeat(20);
    let long_out = "so ".to_string() + &"hello world, don't a lot of world! ".repeat(20);
    let long_out = long_out.replace("! h", "! H");
    // "qqlot" is only used up to the undo case, because an undone word is left alone afterwards.
    // (what, box, pause between keys in ms or None for one single burst, typed, expected)
    let cases: &[(&str, &AtomicIsize, Option<u64>, &str, &str)] = &[
        ("first word in an empty box", &PLAIN, Some(30), "helq ", "hello "),
        ("typo rules, normal speed", &PLAIN, Some(15), "so helq, dontq (worqq) ", "so hello, don't (world) "),
        ("one key at a time, no pause", &PLAIN, Some(0), &long_in, &long_out),
        ("one single burst", &PLAIN, None, &long_in, &long_out),
        ("undo with Backspace", &PLAIN, Some(15), "so qqlot <qqlot worqq ", "so qqlot qqlot world "),
        ("undo of a double space", &PLAIN, Some(15), "so  <x ", "so  x "),
        ("one word that becomes two", &PLAIN, Some(15), "yes iwant it ", "yes I want it "),
        ("undo of one word that becomes two", &PLAIN, Some(15), "yes iknow <it ", "yes iknow it "),
        ("several typos, typing straight on", &PLAIN, Some(0), "so definately seperate thier becuase ok ", "so definitely separate their because ok "),
        ("Enter", &PLAIN, Some(30), "helq\nworqq\nso ", "hello\nWorld\nSo "),
        ("space before a comma", &PLAIN, Some(15), "so helq , ok ", "so hello, ok "),
        ("backspace inside a word", &PLAIN, Some(15), "so hexx<<lq ", "so hello "),
        ("double space, capitals, i", &PLAIN, Some(30), "so i think  helq there\nyes i'm in ", "so I think. Hello there\nYes I'm in "),
        ("space before punctuation, shift held", &PLAIN, Some(15), "so helq ? yes :) ", "so hello? Yes :) "),
        ("left arrow resets", &PLAIN, Some(15), "so he^lq ", "so hlq e"),
        ("wrong real word", &PLAIN, Some(30), "so its a dog ", "so it's a dog "),
        ("capital kept in a wrong real word", &PLAIN, Some(30), "ok\nits the dog ", "ok\nIt's the dog "),
        ("undo of a wrong real word", &PLAIN, Some(30), "so form you <ok ", "so form you ok "),
        ("split word", &PLAIN, Some(30), "so hav e it, th ese ", "so have it, these "),
        ("split word whose first part was fixed", &PLAIN, Some(30), "so havq e it ", "so have it "),
        ("undo of a split word", &PLAIN, Some(30), "so the se <ok ", "so the se ok "),
        ("no reaching back over a comma or a line", &PLAIN, Some(30), "so its, a\nits\na ", "so its, a\nIts\nA "),
        (FAST, &PLAIN, Some(0), "so its a dog form you hav e its the form you ", "so its a dog form you hav e its the form you "),
        // "[" makes the same box read-only and "]" undoes that, like a web page that moves the focus from a list to a box.
        ("a box right after a list, no doubled letter", &PLAIN, Some(30), "ok\n[r]maybe helq ", "ok\nmaybe hello "),
        // The first Backspace undoes one change; held down it only deletes. As undoes, "helq" would come back.
        ("Backspace held down", &PLAIN, Some(30), "so its helq ~~<x ", "so its hellx "),
        // Last, because undone words are left alone from then on.
        ("typo and wrong real word at once, two undos", &PLAIN, Some(30), "so its helq <<", "so its helq "),
        ("password box", &SECRET, Some(15), "so helq  i worqq ", "so helq  i worqq "),
        ("read-only box", &FIXED, Some(30), "so helq  i worqq ", ""),
        ("list box", &LIST, Some(30), "so helq  its a hav e ", ""),
    ];
    let mut failed = 0;
    for (what, target, pause, typed, expected) in cases {
        let edit = hwnd(target);
        let other = hwnd(if std::ptr::eq(*target, &PLAIN) { &SECRET } else { &PLAIN });
        let untouchable = !std::ptr::eq(*target, &PLAIN);
        unsafe {
            // Moving the focus away and back makes each case start fresh, like clicking into a box.
            SendMessageW(main, FOCUS, None, Some(LPARAM(other.0 as isize)));
            send_inputs(&tap(VK_LEFT, TEST));
            std::thread::sleep(Duration::from_millis(30));
            let _ = SendMessageW(edit, WM_SETTEXT, None, Some(LPARAM(w!("").as_ptr() as isize)));
            SendMessageW(main, FOCUS, None, Some(LPARAM(edit.0 as isize)));
        }
        // Let the box check finish once, then remove the letter again. Fast cases then test ordering, not the check.
        if *what != "first word in an empty box" {
            for i in keys("x<") {
                send_inputs(&[i]);
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        RECEIVED.lock().unwrap().clear();
        hook::TIMES.lock().unwrap().iter_mut().for_each(|t| t.2 = true);
        let started = Instant::now();
        match pause {
            None => {
                if !safe() {
                    return Err(log + stop_reason());
                }
                send_inputs(&keys(typed));
            }
            Some(ms) => {
                for c in typed.chars() {
                    if matches!(c, '[' | ']') {
                        std::thread::sleep(Duration::from_millis(150)); // the box check answers first
                        unsafe { SendMessageW(edit, EM_SETREADONLY, Some(WPARAM((c == '[') as usize)), None) };
                        continue;
                    }
                    for i in keys(&c.to_string()) {
                        if !safe() {
                            return Err(log + stop_reason());
                        }
                        send_inputs(&[i]);
                        if *ms > 0 {
                            std::thread::sleep(Duration::from_millis(*ms));
                        }
                    }
                }
            }
        }
        let took = started.elapsed();
        let got = settled(edit);
        if !safe() {
            return Err(log + stop_reason());
        }
        let changes = hook::TIMES.lock().unwrap().iter().filter(|t| !t.2 && t.1).count();
        let plain = |t: &str| t.replace("it's", "its").replace("from", "form").replace("have ", "hav e ");
        let same = if *what == FAST { plain(&got) == *expected } else { got == *expected };
        let ok = same && !(untouchable && changes > 0);
        failed += !ok as u32;
        let _ = writeln!(log, "{} {what} ({} keys in {} ms)", if ok { "PASS" } else { "FAIL" }, typed.chars().count(), took.as_millis());
        if !ok {
            let _ = writeln!(log, "  expected {expected:?}\n  got      {got:?}, changes sent: {changes}");
            std::thread::sleep(Duration::from_millis(1500));
            let _ = writeln!(log, "  1.5 s later {:?}, undisturbed: {}, events refused: {}", read(edit), safe(), hook::REFUSED.load(Relaxed));
            let _ = writeln!(log, "  received {:x?}", RECEIVED.lock().unwrap().iter().take(60).collect::<Vec<_>>());
        }
    }
    for (what, edits) in [("Hook time for ordinary keys", false), ("Hook time when it sends a change", true)] {
        let mut t: Vec<u32> = hook::TIMES.lock().unwrap().iter().filter(|x| x.1 == edits).map(|x| x.0).collect();
        t.sort_unstable();
        if let Some(worst) = t.last() {
            let _ = writeln!(log, "{what}: typical {} us, 99th percentile {} us, worst {worst} us ({} keys)", t[t.len() / 2], t[t.len() * 99 / 100], t.len());
        }
    }
    let _ = writeln!(log, "Keys from elsewhere: {}", hook::FOREIGN_KEYS.load(Relaxed));
    let _ = writeln!(log, "{}", if failed == 0 { "ALL PASSED" } else { "SOME FAILED" });
    Ok(log)
}
