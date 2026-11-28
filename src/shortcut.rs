use crate::gestures::{Modifier, ModifiersDown};
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSString, NSUserDefaults};
use serde::{Deserialize, Serialize};
use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};
pub const CMD: u32 = 256;
pub const SHIFT: u32 = 512;
pub const OPT: u32 = 2048;
pub const CTRL: u32 = 4096;
const MASK: u32 = CMD | SHIFT | OPT | CTRL;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Shortcut {
    Taps {
        #[serde(rename = "doubleTap")]
        sequence: Pair,
    },
    Chord {
        #[serde(rename = "keyCode")]
        code: u32,
        modifiers: u32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub first: u16,
    pub second: u16,
}
const KEYS: [(Modifier, &str, u64, u64); 8] = [
    (Modifier::LeftCommand, "Left Command", 8, 1 << 20),
    (Modifier::RightCommand, "Right Command", 16, 1 << 20),
    (Modifier::LeftOption, "Left Option", 32, 1 << 19),
    (Modifier::RightOption, "Right Option", 64, 1 << 19),
    (Modifier::LeftControl, "Left Control", 1, 1 << 18),
    (Modifier::RightControl, "Right Control", 8192, 1 << 18),
    (Modifier::LeftShift, "Left Shift", 2, 1 << 17),
    (Modifier::RightShift, "Right Shift", 4, 1 << 17),
];
pub fn modifiers_down(flags: u64, event_key: Option<u16>) -> ModifiersDown {
    let kinds = flags & 0x1e0000;
    if kinds == 0 {
        return ModifiersDown::None;
    }
    if flags & (1 << 23) != 0 {
        return ModifiersDown::Chord;
    }
    let mut keys = KEYS.iter().filter(|(_, _, mask, _)| flags & mask != 0);
    match (keys.next(), keys.next()) {
        (Some(&(key, _, _, kind)), None) if kind == kinds => ModifiersDown::Single(key),
        (None, None) => KEYS
            .iter()
            .find(|(key, _, _, kind)| Some(*key as u16) == event_key && *kind == kinds)
            .map_or(ModifiersDown::Chord, |(key, ..)| {
                ModifiersDown::Single(*key)
            }),
        _ => ModifiersDown::Chord,
    }
}
pub fn carbon_mods(flags: u64) -> u32 {
    [
        (1 << 20, CMD),
        (1 << 19, OPT),
        (1 << 18, CTRL),
        (1 << 17, SHIFT),
    ]
    .into_iter()
    .filter_map(|(mask, value)| (flags & mask != 0).then_some(value))
    .sum()
}
impl Default for Shortcut {
    fn default() -> Self {
        Self::Chord {
            code: 49,
            modifiers: CTRL | OPT,
        }
    }
}
impl Shortcut {
    pub fn load() -> Self {
        let data = NSUserDefaults::standardUserDefaults().dataForKey(&NSString::from_str("hotkey"));
        data.and_then(|d| serde_json::from_slice::<Self>(&d.to_vec()).ok())
            .filter(|s| s.validate().is_ok())
            .unwrap_or_default()
    }
    pub fn save(self) {
        let data = NSData::with_bytes(&serde_json::to_vec(&self).unwrap());
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(&data), &NSString::from_str("hotkey"));
        }
    }
    pub fn pair(self) -> Option<[Modifier; 2]> {
        let Self::Taps { sequence } = self else {
            return None;
        };
        let key = |n| {
            KEYS.iter()
                .find(|(key, ..)| *key as u16 == n)
                .map(|(key, ..)| *key)
        };
        Some([key(sequence.first)?, key(sequence.second)?])
    }
    pub fn caps(self) -> Vec<String> {
        match self {
            Self::Chord { code, modifiers } => {
                let mut caps: Vec<_> = [(CTRL, "⌃"), (OPT, "⌥"), (SHIFT, "⇧"), (CMD, "⌘")]
                    .into_iter()
                    .filter(|(mask, _)| modifiers & mask != 0)
                    .map(|(_, label)| label.to_owned())
                    .collect();
                caps.push(key_name(code));
                caps
            }
            Self::Taps { sequence } => {
                let name = |n| {
                    KEYS.iter()
                        .find(|(k, ..)| *k as u16 == n)
                        .map_or("Modifier", |(_, s, ..)| *s)
                };
                let a = name(sequence.first);
                let b = name(sequence.second);
                vec![if a == b {
                    format!("Double {a}")
                } else {
                    format!("{a} → {b}")
                }]
            }
        }
    }
    pub fn validate(self) -> Result<(), String> {
        let Self::Chord { code, modifiers } = self else {
            return self
                .pair()
                .map(|_| ())
                .ok_or_else(|| "Tap two modifiers in sequence.".into());
        };
        if (54..=63).contains(&code) {
            return Err("Add a key or tap two modifiers in sequence.".into());
        }
        if modifiers & (CMD | CTRL | OPT) == 0 {
            return Err("Use Control, Option, or Command with a key.".into());
        }
        let reserved = match modifiers {
            CMD => [48, 50, 12, 13, 4, 46, 8, 9, 7, 6, 0].contains(&code),
            m if m == CMD | SHIFT => [48, 12, 20, 21, 23].contains(&code),
            m if m == CMD | CTRL => [12, 3].contains(&code),
            m if m == CMD | OPT => code == 53,
            _ => false,
        };
        if reserved {
            return Err("macOS uses this shortcut. Choose another one.".into());
        }
        Ok(())
    }
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct KeyId {
    signature: u32,
    id: u32,
}
#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}
type Ref = *mut c_void;
type SymbolicKeys = NSArray<NSDictionary<NSString, NSNumber>>;
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: KeyId,
        target: Ref,
        options: u32,
        out: *mut Ref,
    ) -> i32;
    fn UnregisterEventHotKey(h: Ref) -> i32;
    fn InstallEventHandler(
        target: Ref,
        handler: extern "C" fn(Ref, Ref, Ref) -> i32,
        n: u32,
        types: *const EventType,
        data: Ref,
        out: *mut Ref,
    ) -> i32;
    fn RemoveEventHandler(h: Ref) -> i32;
    fn GetEventParameter(
        e: Ref,
        name: u32,
        ty: u32,
        actual: *mut u32,
        size: usize,
        out_size: *mut usize,
        data: *mut KeyId,
    ) -> i32;
    fn CopySymbolicHotKeys(out: *mut *mut SymbolicKeys) -> i32;
}
static PRESSED: AtomicU32 = AtomicU32::new(0);
const SIGNATURE: u32 = u32::from_be_bytes(*b"CDct");
extern "C" fn hotkey(_: Ref, event: Ref, _: Ref) -> i32 {
    let mut id = KeyId::default();
    let err = unsafe {
        GetEventParameter(
            event,
            u32::from_be_bytes(*b"----"),
            u32::from_be_bytes(*b"hkid"),
            ptr::null_mut(),
            8,
            ptr::null_mut(),
            &mut id,
        )
    };
    if err != 0 || id.signature != SIGNATURE {
        return -9874;
    }
    PRESSED.store(id.id, Ordering::Relaxed);
    0
}
#[derive(Default)]
pub struct Registration {
    handle: Ref,
    handler: Ref,
    id: u32,
    pub current: Option<Shortcut>,
}
impl Registration {
    pub fn install() -> Self {
        let mut handler = ptr::null_mut();
        unsafe {
            InstallEventHandler(
                GetApplicationEventTarget(),
                hotkey,
                1,
                &EventType {
                    class: u32::from_be_bytes(*b"keyb"),
                    kind: 5,
                },
                ptr::null_mut(),
                &mut handler,
            )
        };
        Self {
            handle: ptr::null_mut(),
            handler,
            id: 0,
            current: None,
        }
    }
}
impl Registration {
    pub fn take_press(&self) -> bool {
        let id = PRESSED.swap(0, Ordering::Relaxed);
        id != 0 && id == self.id && !self.handle.is_null()
    }
    pub fn clear(&mut self) {
        if !self.handle.is_null() {
            unsafe { UnregisterEventHotKey(self.handle) };
            self.handle = ptr::null_mut();
        }
        self.current = None;
    }
    pub fn set(&mut self, spec: Shortcut) -> Result<(), String> {
        spec.validate()?;
        if self.current == Some(spec) {
            return Ok(());
        }
        let mut next = ptr::null_mut();
        let id = self.id.wrapping_add(1).max(1);
        if let Shortcut::Chord { code, modifiers } = spec {
            if self.handler.is_null() {
                return Err("macOS could not install the shortcut handler.".into());
            }
            let mut raw = ptr::null_mut();
            if unsafe { CopySymbolicHotKeys(&mut raw) } == 0
                && let Some(keys) = unsafe { Retained::from_raw(raw) }
            {
                for key in keys.iter() {
                    let get = |s| {
                        key.objectForKey(&NSString::from_str(s))
                            .map(|n| n.unsignedIntValue())
                    };
                    if get("kHISymbolicHotKeyEnabled") == Some(1)
                        && get("kHISymbolicHotKeyCode") == Some(code)
                        && get("kHISymbolicHotKeyModifiers").map(|m| m & MASK) == Some(modifiers)
                    {
                        return Err(if code==49&&modifiers==CMD{"Spotlight uses Command–Space. Turn off or change that shortcut in System Settings → Keyboard → Keyboard Shortcuts → Spotlight, then try again."}else{"macOS uses this shortcut. Change it in System Settings → Keyboard → Keyboard Shortcuts, then try again."}.into());
                    }
                }
            }
            let err = unsafe {
                RegisterEventHotKey(
                    code,
                    modifiers,
                    KeyId {
                        signature: SIGNATURE,
                        id,
                    },
                    GetApplicationEventTarget(),
                    1,
                    &mut next,
                )
            };
            if err != 0 {
                return Err(if err == -9878 {
                    "Another app uses this shortcut. Choose another one.".into()
                } else {
                    format!("macOS could not register this shortcut (error {err}).")
                });
            }
        }
        self.clear();
        self.handle = next;
        self.id = id;
        self.current = Some(spec);
        Ok(())
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.clear();
        if !self.handler.is_null() {
            unsafe { RemoveEventHandler(self.handler) };
        }
    }
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceFlagsState(source: i32) -> u64;
    fn CGEventSourceCounterForEventType(source: i32, event: u32) -> u32;
    fn CGEventSourceSecondsSinceLastEventType(source: i32, event: u32) -> f64;
}
pub fn sample() -> (u64, u32, std::time::Duration) {
    unsafe {
        let count = [10, 1, 3, 25]
            .into_iter()
            .map(|event| CGEventSourceCounterForEventType(0, event))
            .fold(0, u32::wrapping_add);
        (
            CGEventSourceFlagsState(0),
            count,
            std::time::Duration::try_from_secs_f64(CGEventSourceSecondsSinceLastEventType(0, 12))
                .unwrap_or(std::time::Duration::MAX),
        )
    }
}
pub fn key_name(code: u32) -> String {
    match code {
        49 => "Space",
        36 => "Return",
        48 => "Tab",
        51 => "Delete",
        117 => "Forward Delete",
        53 => "Esc",
        123 => "←",
        124 => "→",
        126 => "↑",
        125 => "↓",
        115 => "Home",
        119 => "End",
        116 => "Page Up",
        121 => "Page Down",
        122 => "F1",
        120 => "F2",
        99 => "F3",
        118 => "F4",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        100 => "F8",
        101 => "F9",
        109 => "F10",
        103 => "F11",
        111 => "F12",
        105 => "F13",
        107 => "F14",
        113 => "F15",
        106 => "F16",
        64 => "F17",
        79 => "F18",
        80 => "F19",
        90 => "F20",
        0 => "A",
        11 => "B",
        8 => "C",
        2 => "D",
        14 => "E",
        3 => "F",
        5 => "G",
        4 => "H",
        34 => "I",
        38 => "J",
        40 => "K",
        37 => "L",
        46 => "M",
        45 => "N",
        31 => "O",
        35 => "P",
        12 => "Q",
        15 => "R",
        1 => "S",
        17 => "T",
        32 => "U",
        9 => "V",
        13 => "W",
        7 => "X",
        16 => "Y",
        6 => "Z",
        29 => "0",
        18 => "1",
        19 => "2",
        20 => "3",
        21 => "4",
        23 => "5",
        22 => "6",
        26 => "7",
        28 => "8",
        25 => "9",
        27 => "-",
        24 => "=",
        33 => "[",
        30 => "]",
        42 => "\\",
        41 => ";",
        39 => "'",
        43 => ",",
        47 => ".",
        44 => "/",
        50 => "`",
        _ => return format!("Key {code}"),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_shortcuts_round_trip_and_retain_physical_sides() {
        for (encoded, label) in [
            (r#"{"keyCode":49,"modifiers":256}"#, "⌘Space"),
            (
                r#"{"doubleTap":{"first":54,"second":54}}"#,
                "Double Right Command",
            ),
            (
                r#"{"doubleTap":{"first":58,"second":61}}"#,
                "Left Option → Right Option",
            ),
        ] {
            let key: Shortcut = serde_json::from_str(encoded).unwrap();
            assert_eq!(key.caps().join(""), label);
            assert!(key.validate().is_ok());
            assert_eq!(
                serde_json::to_value(key).unwrap(),
                serde_json::from_str::<serde_json::Value>(encoded).unwrap()
            );
        }
    }

    #[test]
    fn configurable_chords_and_reserved_keys_match_macos() {
        for modifiers in [CTRL, CMD | OPT, CTRL | CMD] {
            assert!(
                Shortcut::Chord {
                    code: 49,
                    modifiers
                }
                .validate()
                .is_ok()
            )
        }
        for (code, modifiers) in [
            (49, 0),
            (55, CMD),
            (12, CMD),
            (9, CMD),
            (8, CMD),
            (6, CMD),
            (48, CMD | SHIFT),
            (53, CMD | OPT),
        ] {
            assert!(Shortcut::Chord { code, modifiers }.validate().is_err());
        }
        assert_eq!(
            modifiers_down((1 << 18) | 1, None),
            ModifiersDown::Single(Modifier::LeftControl)
        );
        assert_eq!(
            modifiers_down((1 << 18) | 8192, None),
            ModifiersDown::Single(Modifier::RightControl)
        );
        assert_eq!(modifiers_down((1 << 18) | 8193, None), ModifiersDown::Chord);
    }
}
