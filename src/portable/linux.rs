use gtk::prelude::*;
use gtk::{Clipboard, TargetEntry, TargetFlags, gdk};
use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};
use x11rb::{
    connection::Connection,
    protocol::{
        xproto::{self, ConnectionExt as _},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};
#[path = "linux/portal.rs"]
mod portal;
pub use portal::PortalShortcut;

pub fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}
pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s == "wayland")
}
struct X11 {
    connection: RustConnection,
    root: u32,
    clipboard: u32,
    active: u32,
    class: u32,
    pid: u32,
    modifiers: [u8; 8],
    v: u8,
}
impl X11 {
    fn new() -> Option<Self> {
        if wayland() {
            return None;
        }
        let (connection, i) = x11rb::connect(None).ok()?;
        let setup = connection.setup();
        let root = setup.roots[i].root;
        let first = setup.min_keycode;
        let map = connection
            .get_keyboard_mapping(first, setup.max_keycode - first + 1)
            .ok()?
            .reply()
            .ok()?;
        let key = |sym| {
            map.keysyms
                .chunks(map.keysyms_per_keycode as usize)
                .position(|symbols| symbols.contains(&sym))
                .map_or(0, |i| first + i as u8)
        };
        let modifiers = [
            0xffeb, 0xffec, 0xffe9, 0xffea, 0xffe3, 0xffe4, 0xffe1, 0xffe2,
        ]
        .map(key);
        let atom = |s: &[u8]| {
            connection
                .intern_atom(false, s)
                .ok()?
                .reply()
                .ok()
                .map(|r| r.atom)
        };
        Some(Self {
            root,
            clipboard: atom(b"CLIPBOARD")?,
            active: atom(b"_NET_ACTIVE_WINDOW")?,
            class: atom(b"WM_CLASS")?,
            pid: atom(b"_NET_WM_PID")?,
            modifiers,
            v: key(0x76),
            connection,
        })
    }
    fn property(&self, win: u32, atom: u32) -> Option<xproto::GetPropertyReply> {
        self.connection
            .get_property(false, win, atom, xproto::AtomEnum::ANY, 0, 256)
            .ok()?
            .reply()
            .ok()
    }
}
fn with_x<T>(f: impl FnOnce(&X11) -> Option<T>) -> Option<T> {
    thread_local! {static X:RefCell<Option<X11>>=RefCell::new(X11::new());}
    X.with_borrow(|x| f(x.as_ref()?))
}
pub fn can_observe_keys() -> bool {
    with_x(|_| Some(())).is_some()
}
pub fn can_paste() -> bool {
    with_x(|x| x.connection.xtest_get_version(2, 2).ok()?.reply().ok()).is_some()
}
pub fn keys() -> (u64, bool) {
    with_x(|x| {
        let mut keys = x.connection.query_keymap().ok()?.reply().ok()?.keys;
        let mut flags = 0;
        for (key, (bit, side)) in x.modifiers.into_iter().zip([
            (20, 8),
            (20, 16),
            (19, 32),
            (19, 64),
            (18, 1),
            (18, 8192),
            (17, 2),
            (17, 4),
        ]) {
            let byte = &mut keys[key as usize / 8];
            let mask = 1 << (key % 8);
            if key != 0 && *byte & mask != 0 {
                flags |= 1 << bit | side;
                *byte &= !mask;
            }
        }
        let buttons = flags != 0
            && x.connection
                .query_pointer(x.root)
                .ok()?
                .reply()
                .ok()
                .is_some_and(|p| u16::from(p.mask) & 0x1f00 != 0);
        Some((flags, keys.iter().any(|k| *k != 0) || buttons))
    })
    .unwrap_or_default()
}
pub fn double_click_interval() -> Duration {
    Duration::from_millis(
        gtk::Settings::default().map_or(400, |s| s.gtk_double_click_time().max(100)) as u64,
    )
}
pub fn open(path: &str) -> bool {
    Command::new("xdg-open")
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|mut child| {
            std::thread::spawn(move || child.wait());
        })
        .is_ok()
}
pub fn microphone_settings() {
    for (app, args) in [
        ("gnome-control-center", vec!["sound"]),
        ("plasma-open-settings", vec!["kcm_pulseaudio"]),
        ("pavucontrol", vec![]),
    ] {
        if let Ok(mut child) = Command::new(app).args(args).spawn() {
            std::thread::spawn(move || child.wait());
            break;
        }
    }
}
pub fn cue(_: &str) {
    if let Some(display) = gdk::Display::default() {
        display.beep();
    }
}
fn autostart() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::auth::home().join(".config"))
        .join("autostart/bolo.desktop")
}
pub fn login_enabled() -> bool {
    autostart().is_file()
}
pub fn set_login(enable: bool) -> Result<(), String> {
    let file = autostart();
    let write = || -> std::io::Result<()> {
        if !enable {
            return match fs::remove_file(&file) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            };
        }
        crate::platform::private_dir(file.parent().unwrap())?;
        let exe = std::env::current_exe()?;
        let path = exe.to_str().ok_or(std::io::ErrorKind::InvalidInput)?;
        if path.chars().any(char::is_control) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let quoted = path
            .replace('\\', "\\\\\\\\")
            .replace('"', "\\\\\"")
            .replace('%', "%%")
            .replace('$', "\\\\$")
            .replace(char::from(96), "\\\\\x60");
        fs::write(
            file,
            format!(
                "[Desktop Entry]\nType=Application\nName=Bolo\nExec=\"{quoted}\"\nTerminal=false\n"
            ),
        )
    };
    write().map_err(|e| e.to_string())
}
#[derive(PartialEq, Eq)]
pub struct Target {
    window: u32,
    focus: u32,
    name: Option<String>,
}
impl Target {
    pub fn name(&self) -> Option<String> {
        self.name.clone()
    }
}
pub fn target() -> Option<Target> {
    with_x(|x| {
        let focus = x.connection.get_input_focus().ok()?.reply().ok()?.focus;
        if focus <= 1 || focus == x.root {
            return None;
        }
        let window = x
            .property(x.root, x.active)
            .and_then(|p| p.value32()?.next())
            .filter(|w| *w > 1 && *w != x.root)
            .unwrap_or(focus);
        let pid = x.property(window, x.pid).and_then(|p| p.value32()?.next());
        if pid == Some(std::process::id()) {
            return None;
        }
        let name = x.property(window, x.class).and_then(|p| {
            p.value
                .split(|b| *b == 0)
                .rfind(|b| !b.is_empty())
                .map(|v| String::from_utf8_lossy(v).into_owned())
        });
        if name.is_none() && pid.is_none() {
            return None;
        }
        Some(Target {
            window,
            focus,
            name,
        })
    })
}
pub fn send_paste() -> bool {
    with_x(|x| {
        let ctrl = x.modifiers[4];
        if ctrl == 0 || x.v == 0 {
            return None;
        }
        for (kind, key) in [(2, ctrl), (2, x.v), (3, x.v), (3, ctrl)] {
            x.connection
                .xtest_fake_input(kind, key, 0, 0, 0, 0, 0)
                .ok()?
                .check()
                .ok()?;
        }
        x.connection.flush().ok()
    })
    .is_some()
}
fn board() -> Clipboard {
    Clipboard::get(&gdk::Atom::intern("CLIPBOARD"))
}
pub type Snapshot = Vec<(String, gdk::Atom, i32, Vec<u8>)>;
pub fn clipboard_stamp() -> u64 {
    // TIMESTAMP also changes when the same X11 application replaces its clipboard.
    let owner = with_x(|x| {
        x.connection
            .get_selection_owner(x.clipboard)
            .ok()?
            .reply()
            .ok()
            .map(|r| r.owner)
    })
    .unwrap_or(0);
    if !gtk::is_initialized_main_thread() {
        return 0;
    }
    let board = board();
    if owner != 0
        && let Some(s) = board.wait_for_contents(&gdk::Atom::intern("TIMESTAMP"))
        && s.length() >= 4
    {
        let bytes = s.data();
        return ((owner as u64) << 32) | u32::from_ne_bytes(bytes[..4].try_into().unwrap()) as u64;
    }
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    owner.hash(&mut hash);
    if let Some(targets) = board.wait_for_targets() {
        for t in targets {
            t.name().as_str().hash(&mut hash);
        }
    }
    board.wait_for_text().as_deref().hash(&mut hash);
    hash.finish()
}
pub fn snapshot() -> Option<Snapshot> {
    if wayland() {
        return None;
    }
    let board = board();
    let mut saved = vec![];
    for target in board.wait_for_targets().unwrap_or_default() {
        let name = target.name().to_string();
        if matches!(
            name.as_str(),
            "TIMESTAMP"
                | "TARGETS"
                | "MULTIPLE"
                | "SAVE_TARGETS"
                | "DELETE"
                | "INSERT_SELECTION"
                | "INSERT_PROPERTY"
        ) {
            continue;
        }
        let data = board.wait_for_contents(&target)?;
        if data.length() < 0 {
            return None;
        }
        saved.push((name, data.data_type(), data.format(), data.data()));
    }
    Some(saved)
}
pub fn write_text(s: &str, expected: Option<u64>) -> Option<u64> {
    if expected.is_some_and(|stamp| stamp != clipboard_stamp()) {
        return None;
    }
    let b = board();
    b.set_text(s);
    Some(clipboard_stamp())
}
pub fn restore(data: Snapshot, stamp: u64) {
    if clipboard_stamp() != stamp {
        return;
    }
    let b = board();
    if data.is_empty() {
        b.clear();
        return;
    }
    let targets = data
        .iter()
        .enumerate()
        .map(|(i, (n, ..))| TargetEntry::new(n, TargetFlags::empty(), i as u32))
        .collect::<Vec<_>>();
    b.set_with_data(&targets, move |_, selection, i| {
        if let Some((_, ty, format, bytes)) = data.get(i as usize) {
            selection.set(ty, *format, bytes)
        }
    });
}

pub fn store_clipboard() {
    use gtk::glib::translate::ToGlibPtr;
    let clipboard = board();
    unsafe {
        gtk::ffi::gtk_clipboard_set_can_store(clipboard.to_glib_none().0, std::ptr::null(), 0);
    }
    clipboard.store();
}
