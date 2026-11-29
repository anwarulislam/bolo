#[path = "../shortcut_types.rs"]
mod types;
use crate::{native, platform};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{HotKey, Modifiers},
};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
pub use types::*;

impl Shortcut {
    pub fn load() -> Self {
        serde_json::from_str::<Shortcut>(&platform::choice("hotkey", ""))
            .ok()
            .filter(|k| k.validate().is_ok())
            .unwrap_or_default()
    }
    pub fn save(self) {
        platform::set_choice("hotkey", &serde_json::to_string(&self).unwrap())
    }
}
fn dom_name(code: u32) -> String {
    let key = key_name(code);
    if key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() {
        return format!("Key{key}");
    }
    if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() {
        return format!("Digit{key}");
    }
    match key.as_str() {
        "Return" => "Enter",
        "Delete" => "Backspace",
        "Forward Delete" => "Delete",
        "Esc" => "Escape",
        "←" => "ArrowLeft",
        "↑" => "ArrowUp",
        "↓" => "ArrowDown",
        "→" => "ArrowRight",
        "Page Down" => "PageDown",
        "Page Up" => "PageUp",
        "-" => "Minus",
        "=" => "Equal",
        "[" => "BracketLeft",
        "]" => "BracketRight",
        "\\" => "Backslash",
        ";" => "Semicolon",
        "'" => "Quote",
        "," => "Comma",
        "." => "Period",
        "/" => "Slash",
        "\x60" => "Backquote",
        _ => return key,
    }
    .into()
}
pub fn from_dom(code: &str, mods: u32) -> Option<Shortcut> {
    (0..128)
        .find(|n| dom_name(*n) == code)
        .map(|code| Shortcut::Chord {
            code,
            modifiers: mods & types::MASK,
        })
}
pub fn sample() -> (u64, u32, Duration) {
    thread_local! {static LAST:Cell<(u64,bool,u32,Instant)>=Cell::new((0,false,0,Instant::now()));}
    let (flags, other) = native::keys();
    LAST.with(|last| {
        let (old, pressed, count, since) = last.get();
        let count = count.wrapping_add(u32::from(other && !pressed));
        let since = if old != flags { Instant::now() } else { since };
        last.set((flags, other, count, since));
        (flags, count, since.elapsed())
    })
}
#[derive(Default)]
pub struct Registration {
    manager: Option<GlobalHotKeyManager>,
    key: Option<HotKey>,
    pub current: Option<Shortcut>,
    #[cfg(target_os = "linux")]
    portal: Option<crate::native::PortalShortcut>,
    #[cfg(target_os = "linux")]
    bound: Cell<bool>,
    #[cfg(target_os = "linux")]
    error: std::cell::RefCell<Option<String>>,
}
impl Registration {
    pub fn install() -> Self {
        Self {
            manager: if native::can_observe_keys() {
                GlobalHotKeyManager::new().ok()
            } else {
                None
            },
            key: None,
            current: None,
            #[cfg(target_os = "linux")]
            portal: None,
            #[cfg(target_os = "linux")]
            bound: Default::default(),
            #[cfg(target_os = "linux")]
            error: Default::default(),
        }
    }
    pub fn clear(&mut self) {
        if let (Some(manager), Some(key)) = (&self.manager, self.key.take()) {
            let _ = manager.unregister(key);
        }
        #[cfg(target_os = "linux")]
        {
            self.portal.take();
            self.bound.set(false);
            self.error.take();
        }
        self.current = None;
    }
    pub fn set(&mut self, spec: Shortcut) -> Result<(), String> {
        spec.validate()?;
        if spec == Shortcut::Unassigned {
            self.clear();
            return Ok(());
        }
        if self.current == Some(spec) {
            #[cfg(target_os = "linux")]
            if self.portal.is_some() && !self.bound.get() {
                self.clear();
            }
            if self.current.is_some() {
                return Ok(());
            }
        }
        let key = match spec {
            Shortcut::Chord { code, modifiers } => {
                let mut mods = Modifiers::empty();
                for (mask, value) in [
                    (CTRL, Modifiers::CONTROL),
                    (SHIFT, Modifiers::SHIFT),
                    (OPT, Modifiers::ALT),
                    (CMD, Modifiers::SUPER),
                ] {
                    if modifiers & mask != 0 {
                        mods.insert(value);
                    }
                }
                let name = dom_name(code);
                let key = HotKey::new(
                    Some(mods),
                    name.parse().map_err(|_| "Unsupported shortcut key.")?,
                );
                #[cfg(target_os = "linux")]
                if native::wayland() {
                    let binding = crate::native::PortalShortcut::bind(&name, modifiers)?;
                    self.clear();
                    self.portal = Some(binding);
                    self.current = Some(spec);
                    return Ok(());
                }
                self.manager
                    .as_ref()
                    .ok_or("Global shortcuts are unavailable in this session.")?
                    .register(key)
                    .map_err(|e| format!("Could not register this shortcut: {e}"))?;
                Some(key)
            }
            Shortcut::Taps { .. } | Shortcut::Modifiers { .. } if native::can_observe_keys() => {
                None
            }
            _ => return Err("This desktop requires a shortcut with a regular key.".into()),
        };
        self.clear();
        self.current = Some(spec);
        self.key = key;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    pub fn is_ready(&self) -> bool {
        self.current.is_some() && (self.portal.is_none() || self.bound.get())
    }
    #[cfg(target_os = "linux")]
    pub fn take_error(&self) -> Option<String> {
        self.error.take()
    }
    pub fn take_press(&self) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(portal) = &self.portal {
            return match portal.poll() {
                Some(Ok(true)) => true,
                Some(Ok(false)) => {
                    self.bound.set(true);
                    self.error.replace(Some(String::new()));
                    false
                }
                Some(Err(e)) => {
                    self.bound.set(false);
                    self.error.replace(Some(e));
                    false
                }
                None => false,
            };
        }
        GlobalHotKeyEvent::receiver()
            .try_iter()
            .any(|e| e.state == HotKeyState::Pressed && Some(e.id) == self.key.map(|k| k.id))
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.clear()
    }
}
