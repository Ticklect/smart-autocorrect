//! Asks Windows, on a separate thread, what kind of box is being typed in: is it a password box, and what is just
//! before the caret? The hook never waits for the answer. Nothing read here is stored.
use crate::core::{Safe, Ticket, BEFORE};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::System::Variant::VT_BOOL;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect, GetWindowThreadProcessId, GUITHREADINFO,
};

/// What the box is.
#[derive(Debug)]
pub struct Seen {
    pub safe: Safe,
    /// The text just before the caret.
    pub before: Option<String>,
    /// Enter searches here.
    pub search: bool,
}

impl From<Safe> for Seen {
    fn from(safe: Safe) -> Self {
        Self { safe, before: None, search: false }
    }
}

type Answer = (Ticket, Seen);
static ANSWER: Mutex<Option<Answer>> = Mutex::new(None);
static ASK: OnceLock<Sender<Ticket>> = OnceLock::new();

pub fn ask(ticket: Ticket) {
    if let Some(s) = ASK.get() {
        let _ = s.send(ticket);
    }
}

pub fn take_answer() -> Option<Answer> {
    ANSWER.lock().unwrap().take()
}

pub fn start() {
    let (send, receive) = channel();
    let _ = ASK.set(send);
    std::thread::spawn(move || worker(receive));
}

fn worker(receive: Receiver<Ticket>) {
    let uia: Option<IUIAutomation> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()
    };
    if let Some(u) = uia.as_ref().and_then(|u| u.cast::<IUIAutomation2>().ok()) {
        unsafe {
            let _ = u.SetConnectionTimeout(500);
            let _ = u.SetTransactionTimeout(500);
        }
    }
    let mut next = receive.recv().ok();
    while let Some(mut ticket) = next.take() {
        let mut tries = 0;
        // Give the app a moment to receive the letter first, so the answer can show it.
        std::thread::sleep(Duration::from_millis(20));
        next = loop {
            // Only the newest question matters.
            match receive.try_recv() {
                Ok(newer) => {
                    ticket = newer;
                    continue;
                }
                Err(TryRecvError::Disconnected) => return,
                Err(TryRecvError::Empty) => {}
            }
            let seen = uia.as_ref().map_or(Safe::Unknown.into(), look);
            tries += 1;
            // Never treated as safe. Browsers need a moment, the first time they are asked, before they can say what has the focus.
            if seen.safe == Safe::Unknown && tries < 10 {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            *ANSWER.lock().unwrap() = Some((ticket, seen));
            break receive.recv().ok();
        };
    }
}

fn look(uia: &IUIAutomation) -> Seen {
    unsafe {
        match uia.GetFocusedElement() {
            Ok(element) => examine(&element, GetForegroundWindow()).unwrap_or(Safe::Unknown.into()),
            Err(_) => Safe::Unknown.into(),
        }
    }
}

/// What is known about the thing that has the focus.
#[derive(Default)]
struct Facts {
    password: bool,
    kind: UIA_CONTROLTYPE_ID,
    /// The app can say what text is in it.
    has_text: bool,
    read_only: Option<bool>,
    address_bar: bool,
    browser: bool,
    excel: bool,
    /// Word's page, which does not say whether it is read-only.
    word: bool,
    /// Windows shows its own blinking caret.
    caret: bool,
    full_screen: bool,
}

#[allow(non_upper_case_globals)] // the names Windows uses
fn judge(f: &Facts) -> Safe {
    let excel_cell = f.excel && matches!(f.kind, UIA_DataItemControlTypeId | UIA_CustomControlTypeId);
    if f.password || f.address_bar || (f.full_screen && !f.has_text) {
        return Safe::No;
    }
    if excel_cell {
        return Safe::Yes;
    }
    if f.read_only == Some(true) {
        return Safe::No;
    }
    match f.kind {
        UIA_EditControlTypeId => Safe::Yes,
        // Lists, buttons, links, menus and so on, where letters choose something instead of being typed.
        UIA_ListControlTypeId | UIA_ListItemControlTypeId | UIA_TreeControlTypeId | UIA_TreeItemControlTypeId | UIA_ButtonControlTypeId
        | UIA_SplitButtonControlTypeId | UIA_HyperlinkControlTypeId | UIA_MenuControlTypeId | UIA_MenuItemControlTypeId | UIA_MenuBarControlTypeId
        | UIA_TabControlTypeId | UIA_TabItemControlTypeId | UIA_CheckBoxControlTypeId | UIA_RadioButtonControlTypeId | UIA_SliderControlTypeId
        | UIA_ImageControlTypeId | UIA_ToolBarControlTypeId | UIA_DataGridControlTypeId | UIA_DataItemControlTypeId | UIA_TableControlTypeId
        | UIA_HeaderControlTypeId | UIA_HeaderItemControlTypeId | UIA_ScrollBarControlTypeId => Safe::No,
        UIA_ComboBoxControlTypeId if !f.has_text => Safe::No, // a drop-down you cannot type in
        // Documents, web pages and everything else must say that they can be edited.
        _ if f.has_text && (f.read_only == Some(false) || f.word) => Safe::Yes,
        _ if f.has_text || f.browser => Safe::Unknown,
        _ if f.caret => Safe::Yes,
        _ => Safe::No,
    }
}

/// Any error means "unknown", never "safe".
unsafe fn examine(element: &IUIAutomationElement, window: HWND) -> windows::core::Result<Seen> {
    if element.CurrentIsPassword()?.as_bool() {
        return Ok(Safe::No.into());
    }
    let text = supported(element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId))?;
    let value = supported(element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId))?;
    let kind = element.CurrentControlType()?;
    let class = class_name(window);
    let browser = class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass";
    let facts = Facts {
        password: false,
        kind,
        has_text: text.is_some(),
        read_only: match (&value, &text) {
            (Some(v), _) => Some(v.CurrentIsReadOnly()?.as_bool()),
            (None, Some(t)) => read_only_text(t),
            _ => None,
        },
        address_bar: browser
            && matches!(kind.0, k if k == UIA_EditControlTypeId.0 || k == UIA_ComboBoxControlTypeId.0)
            && is_address_bar(&element.CurrentClassName()?.to_string(), &element.CurrentAutomationId()?.to_string(), &element.CurrentName()?.to_string()),
        browser,
        excel: class == "XLMAIN",
        word: element.CurrentClassName()? == "_WwG",
        caret: has_caret(window),
        full_screen: fills_screen(window),
    };
    let safe = judge(&facts);
    if safe != Safe::Yes {
        return Ok(safe.into());
    }
    let (role, about, name) = (element.CurrentAriaRole()?, element.CurrentAriaProperties()?, element.CurrentName()?);
    let search = is_search_box(&role.to_string(), kind == UIA_ComboBoxControlTypeId, &about.to_string(), &name.to_string());
    Ok(Seen { safe, before: text.and_then(|t| text_before_caret(&t).ok()), search })
}

/// Browsers give search boxes the web role "searchbox" and boxes with a list of suggestions "combobox". A message box
/// may be a combobox too while names or emoji are offered, but it has several lines. So has Google's search box, which
/// only its name tells apart.
fn is_search_box(role: &str, combo: bool, about: &str, name: &str) -> bool {
    let words = ["search", "such", "recherch", "busc", "busqu", "cerca", "ricerca", "pesquis", "zoek", "s\u{f8}g", "s\u{f6}k", "szuk", "wyszuk"];
    let named = name.to_lowercase().split_whitespace().any(|w| words.iter().any(|s| w.starts_with(s)));
    let combo = combo || role == "combobox";
    role == "searchbox" || if about.to_lowercase().contains("multiline=true") { combo && named } else { combo || named }
}

/// Chromium names its address bar after its own class in every language; Firefox gives it a fixed id.
fn is_address_bar(class: &str, id: &str, name: &str) -> bool {
    class.contains("Omnibox") || id == "urlbar-input" || name == "Address and search bar" || name.contains("enter address")
}

/// "This does not have that feature" is an answer; anything else that goes wrong is an error.
fn supported<T>(r: windows::core::Result<T>) -> windows::core::Result<Option<T>> {
    match r {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.code().is_ok() || e.code().0 as u32 == UIA_E_NOTSUPPORTED => Ok(None),
        Err(e) => Err(e),
    }
}

unsafe fn read_only_text(pattern: &IUIAutomationTextPattern) -> Option<bool> {
    let value = pattern.GetSelection().ok()?.GetElement(0).ok()?.GetAttributeValue(UIA_IsReadOnlyAttributeId).ok()?;
    if value.Anonymous.Anonymous.vt != VT_BOOL {
        return None; // not said, or mixed
    }
    bool::try_from(&value).ok()
}

unsafe fn has_caret(window: HWND) -> bool {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    GetGUIThreadInfo(GetWindowThreadProcessId(window, None), &mut info).is_ok() && !info.hwndCaret.is_invalid()
}

unsafe fn text_before_caret(pattern: &IUIAutomationTextPattern) -> windows::core::Result<String> {
    let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
    let range = pattern.GetSelection()?.GetElement(0)?.Clone()?;
    range.MoveEndpointByRange(end, &range.Clone()?, start)?;
    range.MoveEndpointByUnit(start, TextUnit_Character, -(BEFORE as i32))?;
    let all = pattern.DocumentRange()?;
    if range.CompareEndpoints(start, &all, start)? < 0 {
        range.MoveEndpointByRange(start, &all, start)?;
    }
    Ok(range.GetText(64)?.to_string())
}

unsafe fn fills_screen(window: HWND) -> bool {
    let mut r = RECT::default();
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let ok = GetWindowRect(window, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut m).as_bool();
    let s = m.rcMonitor;
    ok && r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
}

unsafe fn class_name(window: HWND) -> String {
    let mut name = [0u16; 64];
    let n = GetClassNameW(window, &mut name).max(0) as usize;
    String::from_utf16_lossy(&name[..n])
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::WindowsAndMessaging::*;

    fn is(kind: UIA_CONTROLTYPE_ID, change: impl Fn(&mut Facts)) -> Safe {
        let mut f = Facts { kind, ..Default::default() };
        change(&mut f);
        judge(&f)
    }

    #[test]
    fn text_boxes_are_safe() {
        assert_eq!(is(UIA_EditControlTypeId, |_| {}), Safe::Yes);
        // Chat boxes in Discord and T3 Code: an editable part of a web page.
        assert_eq!(is(UIA_EditControlTypeId, |f| (f.browser, f.has_text, f.read_only) = (true, true, Some(false))), Safe::Yes);
        assert_eq!(is(UIA_GroupControlTypeId, |f| (f.browser, f.has_text, f.read_only) = (true, true, Some(false))), Safe::Yes);
        assert_eq!(is(UIA_DocumentControlTypeId, |f| (f.has_text, f.read_only) = (true, Some(false))), Safe::Yes); // Notepad
        assert_eq!(is(UIA_DocumentControlTypeId, |f| (f.has_text, f.word) = (true, true)), Safe::Yes);
        assert_eq!(is(UIA_DataItemControlTypeId, |f| (f.excel, f.read_only) = (true, Some(true))), Safe::Yes);
        assert_eq!(is(UIA_PaneControlTypeId, |f| f.caret = true), Safe::Yes); // older apps that say nothing else
        assert_eq!(is(UIA_EditControlTypeId, |f| (f.full_screen, f.has_text) = (true, true)), Safe::Yes); // full-screen browser
    }

    #[test]
    fn everything_else_is_not() {
        for kind in [
            UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_TreeControlTypeId, UIA_TreeItemControlTypeId, UIA_ButtonControlTypeId,
            UIA_HyperlinkControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId, UIA_TabControlTypeId, UIA_TabItemControlTypeId,
            UIA_DataItemControlTypeId, UIA_ComboBoxControlTypeId,
        ] {
            assert_eq!(is(kind, |_| {}), Safe::No, "{kind:?}");
            assert_eq!(is(kind, |f| f.caret = true), Safe::No, "{kind:?}");
        }
        assert_eq!(is(UIA_EditControlTypeId, |f| f.password = true), Safe::No);
        assert_eq!(is(UIA_EditControlTypeId, |f| f.address_bar = true), Safe::No);
        assert_eq!(is(UIA_EditControlTypeId, |f| f.read_only = Some(true)), Safe::No);
        assert_eq!(is(UIA_DocumentControlTypeId, |f| (f.browser, f.has_text, f.read_only) = (true, true, Some(true))), Safe::No);
        assert_eq!(is(UIA_PaneControlTypeId, |_| {}), Safe::No); // a game in a window
        assert_eq!(is(UIA_PaneControlTypeId, |f| (f.full_screen, f.caret) = (true, true)), Safe::No);
        assert_eq!(is(UIA_PaneControlTypeId, |f| f.browser = true), Safe::Unknown); // still waking up
        assert_eq!(is(UIA_DocumentControlTypeId, |f| f.has_text = true), Safe::Unknown);
    }

    #[test]
    fn address_bars() {
        assert!(is_address_bar("OmniboxViewViews", "", "Adress- und Suchleiste"));
        assert!(is_address_bar("", "urlbar-input", ""));
        assert!(is_address_bar("", "", "Search with Google or enter address"));
        assert!(!is_address_bar("markup slateTextArea", "", "Message @someone"));
    }

    #[test]
    fn search_boxes() {
        let many = "readonly=false;multiline=true;required=false";
        for (role, combo, about, name, search) in [
            ("searchbox", false, "", "", true), // <input type=search>, also without a name
            ("searchbox", false, many, "Message", true),
            ("combobox", true, "", "Where would you like to go?", true), // Discord's quick switcher
            ("combobox", true, many, "Search", true),                    // Google
            ("combobox", true, many, "Suche", true),
            ("textbox", false, "multiline=false", "Search products", true),
            ("textbox", false, "", "Subject", false),
            // T3 Code (as in its own files) and Discord, also while names are offered.
            ("textbox", false, many, "Ask anything. @ files, $ skills, / commands", false),
            ("textbox", false, many, "Message #search-help", false),
            ("combobox", true, many, "Message #search-help", false),
            ("textbox", false, many, "Notes about my search", false),
            ("", false, "", "", false), // Notepad
        ] {
            assert_eq!(is_search_box(role, combo, about, name), search, "{role} {about} {name}");
        }
    }

    /// Real Windows controls in a window that is never shown.
    #[test]
    fn real_windows_controls() {
        unsafe {
            let (send, receive) = channel();
            let owner = std::thread::spawn(move || {
                let parent = CreateWindowExW(Default::default(), w!("STATIC"), None, WS_OVERLAPPED, 0, 0, 300, 300, None, None, None, None).unwrap();
                let make = |class: PCWSTR, style: i32| {
                    let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32);
                    CreateWindowExW(Default::default(), class, w!("so x"), style, 0, 0, 100, 50, Some(parent), None, None, None).unwrap().0 as isize
                };
                let all = [
                    make(w!("EDIT"), 0),
                    make(w!("EDIT"), ES_MULTILINE),
                    make(w!("EDIT"), ES_READONLY),
                    make(w!("EDIT"), ES_PASSWORD),
                    make(w!("LISTBOX"), 0),
                    make(w!("BUTTON"), 0),
                    make(w!("COMBOBOX"), CBS_DROPDOWNLIST),
                ];
                send.send((windows::Win32::System::Threading::GetCurrentThreadId(), all)).unwrap();
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    DispatchMessageW(&msg);
                }
                let _ = DestroyWindow(parent);
            });
            let (thread, all) = receive.recv().unwrap();
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let seen = all.map(|h| {
                let h = HWND(h as *mut _);
                examine(&uia.ElementFromHandle(h).unwrap(), h).unwrap().safe
            });
            let _ = PostThreadMessageW(thread, WM_QUIT, Default::default(), Default::default());
            owner.join().unwrap();
            assert_eq!(seen, [Safe::Yes, Safe::Yes, Safe::No, Safe::No, Safe::No, Safe::No, Safe::No]);
        }
    }

    /// Opens a throwaway browser window (TEST_BROWSER, with its own empty profile) whose page moves the focus between boxes, and checks what the probe says.
    /// Types nothing. Run with --ignored browser --nocapture.
    #[test]
    #[ignore]
    fn browser_boxes_are_recognised() {
        let dir = std::env::current_exe().unwrap().parent().unwrap().join(format!("browser-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = dir.join("page.html");
        std::fs::write(&page, "<title>SA start</title><input id=text value='so x'><input id=secret type=password value=abc><div id=rich contenteditable>one two</div><input id=empty>
<button id=button>b</button><input id=fixed readonly value='so x'><select id=pick><option>teh</select><div id=page tabindex=0>page</div>
<input type=search id=find1><textarea id=find2 role=combobox aria-label=Search></textarea><input id=find3 role=combobox>
<div id=chat contenteditable role=combobox aria-multiline=true aria-label='Message #general'></div>
<script>const ids=['secret','text','rich','empty','button','fixed','pick','page','find1','find2','find3','chat','secret'];let n=0;function go(){if(n>=ids.length){document.title='SA done';return}
const e=document.getElementById(ids[n++]);e.focus();if(e.id=='rich'){const s=getSelection();s.selectAllChildren(e);s.collapseToEnd()}else if(e.setSelectionRange)e.setSelectionRange(99,99);
document.title='SA '+e.id+n;setTimeout(go,1200)}setTimeout(go,1000)</script>").unwrap();
        let mut browser = std::process::Command::new(std::env::var("TEST_BROWSER").expect("set TEST_BROWSER to a Chromium-based browser"))
            .arg(format!("--user-data-dir={}", dir.join("profile").display()))
            .args(["--no-first-run", "--no-default-browser-check", "--disable-sync", "--window-size=500,300"])
            .arg(format!("--app=file:///{}", page.display().to_string().replace('\\', "/")))
            .spawn()
            .unwrap();
        let uia: IUIAutomation = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap()
        };
        type Page = (String, Vec<Seen>);
        let mut seen: Vec<Page> = vec![];
        let started = std::time::Instant::now();
        while started.elapsed().as_secs() < 30 {
            let mut buf = [0u16; 200];
            let n = unsafe { GetWindowTextW(GetForegroundWindow(), &mut buf) } as usize;
            let title = String::from_utf16_lossy(&buf[..n]);
            if title.starts_with("SA done") {
                break;
            }
            if title.starts_with("SA ") && !title.contains("start") {
                let t = std::time::Instant::now();
                let answer = look(&uia);
                println!("{title}: {answer:?} in {:?}", t.elapsed());
                match seen.last_mut() {
                    Some((last, all)) if *last == title => all.push(answer),
                    _ => seen.push((title, vec![answer])),
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let _ = browser.kill();
        let _ = browser.wait();
        std::thread::sleep(Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(seen.len(), 13, "the browser window did not keep the focus");
        for (title, answers) in &seen {
            // The middle answer, because the window title changes slightly later than the focus.
            let Seen { safe, before, search } = &answers[answers.len() / 2];
            if ["button", "fixed", "pick", "page"].iter().any(|t| title.contains(t)) {
                assert_ne!(*safe, Safe::Yes, "{title}");
                continue;
            }
            assert_eq!(*safe, if title.contains("secret") { Safe::No } else { Safe::Yes }, "{title}");
            assert_eq!(*search, title.contains("find"), "{title}");
            let expect = if title.contains("text") { "so x" } else if title.contains("rich") { "one two" } else { "" };
            assert_eq!(before.as_deref().unwrap_or(""), expect, "{title}");
        }
    }
}
