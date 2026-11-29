use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSNumber, NSString, NSUserDefaults};

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};
#[path = "shortcut_types.rs"]
mod types;
use types::MASK;
pub use types::*;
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
        if spec == Shortcut::Unassigned {
            self.clear();
            return Ok(());
        }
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::gestures::{Modifier, ModifiersDown};

    #[test]
    fn mac_dictation_preset_accepts_isolated_fn_taps() {
        let preset = Shortcut::double_tap(Modifier::Function);
        assert_eq!(
            Shortcut::default().pair(),
            Some([Modifier::RightCommand; 2])
        );
        assert_eq!(preset.pair(), Some([Modifier::Function; 2]));
        assert!(preset.validate().is_ok());
        let saved = serde_json::to_string(&preset).unwrap();
        assert_eq!(serde_json::from_str::<Shortcut>(&saved).unwrap(), preset);
        for event_key in [Some(63), None] {
            assert_eq!(
                modifiers_down(FN_FLAG, event_key),
                ModifiersDown::Single(Modifier::Function)
            );
            assert_eq!(modifiers_down(0, event_key), ModifiersDown::None);
        }
        assert_eq!(
            modifiers_down(FN_FLAG | (1 << 17), Some(63)),
            ModifiersDown::Chord
        );
        assert_eq!(modifiers_down(FN_FLAG, Some(123)), ModifiersDown::Chord);
    }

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
