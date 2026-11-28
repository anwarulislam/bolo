use crate::gestures::{Modifier, ModifiersDown};
use serde::{Deserialize, Serialize};
pub const CMD: u32 = 256;
pub const SHIFT: u32 = 512;
pub const OPT: u32 = 2048;
pub const CTRL: u32 = 4096;
pub(super) const MASK: u32 = CMD | SHIFT | OPT | CTRL;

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
    pub fn label(self) -> String {
        self.caps()
            .join(if cfg!(target_os = "macos") { "" } else { "+" })
    }
    pub fn caps(self) -> Vec<String> {
        match self {
            Self::Chord { code, modifiers } => {
                #[cfg(target_os = "macos")]
                let labels = [(CTRL, "⌃"), (OPT, "⌥"), (SHIFT, "⇧"), (CMD, "⌘")];
                #[cfg(not(target_os = "macos"))]
                let labels = [
                    (CTRL, "Ctrl"),
                    (OPT, "Alt"),
                    (SHIFT, "Shift"),
                    (CMD, "Super"),
                ];
                let mut caps: Vec<_> = labels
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
                #[cfg(not(target_os = "macos"))]
                let name = |n| match name(n) {
                    "Left Command" => "Left Super",
                    "Right Command" => "Right Super",
                    "Left Option" => "Left Alt",
                    "Right Option" => "Right Alt",
                    other => other,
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
            return Err(if cfg!(target_os = "macos") {
                "Use Control, Option, or Command with a key."
            } else {
                "Use Ctrl, Alt, or Super with a key."
            }
            .into());
        }
        #[cfg(target_os = "macos")]
        let reserved = match modifiers {
            CMD => [48, 50, 12, 13, 4, 46, 8, 9, 7, 6, 0].contains(&code),
            m if m == CMD | SHIFT => [48, 12, 20, 21, 23].contains(&code),
            m if m == CMD | CTRL => [12, 3].contains(&code),
            m if m == CMD | OPT => code == 53,
            _ => false,
        };
        #[cfg(not(target_os = "macos"))]
        let reserved = (modifiers == OPT && matches!(code, 48 | 118))
            || (modifiers == CTRL && matches!(code, 6..=9));
        if reserved {
            return Err(if cfg!(target_os = "macos") {
                "macOS uses this shortcut. Choose another one."
            } else {
                "This shortcut is reserved. Choose another one."
            }
            .into());
        }
        Ok(())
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
