//! Win32 keyboard state, focus, clipboard and desktop integration.
use std::{
    cell::Cell,
    ffi::OsStr,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    process::Command,
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    Globalization::GetUserDefaultLocaleName,
    System::{DataExchange::*, Memory::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
};
fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}
pub fn locale() -> String {
    let mut name = [0u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..(length.max(1) - 1) as usize])
}
pub fn open(s: &str) -> bool {
    unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            wide(s.as_ref()).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}
pub fn microphone_settings() {
    open("ms-settings:privacy-microphone");
}
pub fn cue(name: &str) {
    unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::MessageBeep(if name == "Basso" {
            MB_ICONWARNING
        } else {
            MB_OK
        });
    }
}
pub fn double_click_interval() -> Duration {
    Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
}
pub fn can_observe_keys() -> bool {
    true
}
pub fn can_paste() -> bool {
    true
}
pub fn keys() -> (u64, bool) {
    let down = |key: i32| unsafe { GetAsyncKeyState(key) < 0 };
    let mut flags = 0;
    for (key, bit, side) in [
        (VK_LWIN, 20, 8),
        (VK_RWIN, 20, 16),
        (VK_LMENU, 19, 32),
        (VK_RMENU, 19, 64),
        (VK_LCONTROL, 18, 1),
        (VK_RCONTROL, 18, 8192),
        (VK_LSHIFT, 17, 2),
        (VK_RSHIFT, 17, 4),
    ] {
        if down(key as i32) {
            flags |= (1 << bit) | side;
        }
    }
    // Only check for interference during a gesture. No typed key codes or text are retained.
    let other = flags != 0 && (1..255).any(|k| !matches!(k,16..=18|91|92|160..=165) && down(k));
    (flags, other)
}
#[derive(PartialEq, Eq)]
pub struct Target {
    window: usize,
    focus: usize,
    pid: u32,
}
impl Target {
    pub fn name(&self) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, self.pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(h);
            if ok == 0 {
                return None;
            }
            std::path::Path::new(&String::from_utf16_lossy(&buf[..size as usize]))
                .file_stem()?
                .to_str()
                .map(str::to_owned)
        }
    }
}
pub fn target() -> Option<Target> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(window, &mut pid);
        if pid == std::process::id() || thread == 0 {
            return None;
        }
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        if GetGUIThreadInfo(thread, &mut info) == 0 || info.hwndFocus.is_null() {
            return None;
        }
        Some(Target {
            window: window as usize,
            focus: info.hwndFocus as usize,
            pid,
        })
    }
}
pub fn send_paste() -> bool {
    unsafe {
        let mut events: [INPUT; 4] = std::mem::zeroed();
        for (event, (key, flags)) in events.iter_mut().zip([
            (VK_CONTROL, 0),
            (b'V' as u16, 0),
            (b'V' as u16, KEYEVENTF_KEYUP),
            (VK_CONTROL, KEYEVENTF_KEYUP),
        ]) {
            event.r#type = INPUT_KEYBOARD;
            event.Anonymous.ki.wVk = key;
            event.Anonymous.ki.dwFlags = flags;
        }
        SendInput(4, events.as_ptr(), std::mem::size_of::<INPUT>() as i32) == 4
    }
}
pub type Snapshot = Vec<(u32, Vec<u8>)>;
pub fn clipboard_stamp() -> u64 {
    unsafe { GetClipboardSequenceNumber().into() }
}
struct Board;
impl Board {
    fn open() -> Option<Self> {
        thread_local! {static OWNER:Cell<HWND>=const{Cell::new(null_mut())};}
        let owner = OWNER.with(|slot| {
            if slot.get().is_null() {
                unsafe {
                    slot.set(CreateWindowExW(
                        0,
                        windows_sys::w!("STATIC"),
                        null(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        HWND_MESSAGE,
                        null_mut(),
                        null_mut(),
                        null(),
                    ));
                }
            }
            slot.get()
        });
        for _ in 0..5 {
            if !owner.is_null() && unsafe { OpenClipboard(owner) } != 0 {
                return Some(Self);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        None
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
pub fn snapshot() -> Option<Snapshot> {
    let _lock = Board::open()?;
    let mut saved = vec![];
    unsafe {
        let mut format = 0;
        loop {
            SetLastError(0);
            format = EnumClipboardFormats(format);
            if format == 0 {
                return (GetLastError() == 0).then_some(saved);
            }
            // GDI handles, owner-display and private formats cannot be copied as HGLOBALs.
            if matches!(format,2|3|9|14|0x80..=0x8f|0x200..=0x3ff) {
                return None;
            }
            let h = GetClipboardData(format);
            if h.is_null() {
                return None;
            }
            let n = GlobalSize(h);
            if n == 0 {
                return None;
            }
            let p = GlobalLock(h);
            if p.is_null() {
                return None;
            }
            saved.push((
                format,
                std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec(),
            ));
            GlobalUnlock(h);
        }
    }
}
fn replace(formats: &[(u32, Vec<u8>)], expected: Option<u64>) -> Option<u64> {
    let _lock = Board::open()?;
    if expected.is_some_and(|n| n != clipboard_stamp()) {
        return None;
    }
    unsafe {
        struct Memory(HGLOBAL);
        impl Drop for Memory {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe {
                        GlobalFree(self.0);
                    }
                }
            }
        }
        let mut copies = Vec::new();
        for (ty, bytes) in formats {
            let h = Memory(GlobalAlloc(GMEM_MOVEABLE, bytes.len()));
            if h.0.is_null() {
                return None;
            }
            let p = GlobalLock(h.0);
            if p.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
            GlobalUnlock(h.0);
            copies.push((*ty, h));
        }
        if EmptyClipboard() == 0 {
            return None;
        }
        for (ty, mut h) in copies {
            if SetClipboardData(ty, h.0).is_null() {
                return None;
            }
            h.0 = null_mut();
        }
    }
    drop(_lock);
    Some(clipboard_stamp())
}
pub fn write_text(s: &str, expected: Option<u64>) -> Option<u64> {
    let bytes = s
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    replace(&[(13, bytes)], expected)
}
pub fn restore(s: Snapshot, stamp: u64) {
    let _ = replace(&s, Some(stamp));
}
const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
fn reg() -> Command {
    let mut c = Command::new("reg.exe");
    c.creation_flags(0x08000000);
    c
}
pub fn login_enabled() -> bool {
    reg()
        .args(["query", RUN, "/v", "Bolo"])
        .output()
        .is_ok_and(|o| o.status.success())
}
pub fn set_login(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = reg();
    if enabled {
        c.args([
            "add",
            RUN,
            "/v",
            "Bolo",
            "/t",
            "REG_SZ",
            "/d",
            &format!("\"{}\"", exe.display()),
            "/f",
        ]);
    } else {
        c.args(["delete", RUN, "/v", "Bolo", "/f"]);
    }
    if c.output().is_ok_and(|o| o.status.success()) {
        Ok(())
    } else {
        Err("Windows could not change the startup setting.".into())
    }
}
