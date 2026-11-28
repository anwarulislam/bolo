use crate::{
    history::Delivery,
    platform::{OwnedCf, accessibility, s},
    transcript,
};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting, NSWorkspace,
};
use objc2_foundation::NSArray;
use std::{
    ffi::c_void,
    time::{Duration, Instant},
};
struct Target {
    pid: i32,
    name: Option<String>,
    element: Option<OwnedCf>,
    window: Option<OwnedCf>,
}
impl Target {
    fn capture() -> Option<Self> {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = app.processIdentifier();
        if pid == std::process::id() as i32 {
            return None;
        }
        let (element, window) = if accessibility() {
            Self::focus(pid)
        } else {
            (None, None)
        };
        Some(Self {
            pid,
            name: app.localizedName().map(|n| n.to_string()),
            element,
            window,
        })
    }
    fn focus(pid: i32) -> (Option<OwnedCf>, Option<OwnedCf>) {
        OwnedCf::app(pid).map_or((None, None), |a| {
            (
                a.attribute("AXFocusedUIElement").1,
                a.attribute("AXFocusedWindow").1,
            )
        })
    }
    fn current(&self) -> bool {
        let current = NSWorkspace::sharedWorkspace().frontmostApplication();
        if current.is_none_or(|a| a.processIdentifier() != self.pid) {
            return false;
        }
        if self.element.is_none() && self.window.is_none() {
            return true;
        }
        let (element, window) = Self::focus(self.pid);
        let same = |old: &Option<OwnedCf>, new: &Option<OwnedCf>| {
            old.as_ref()
                .is_none_or(|v| new.as_ref().is_some_and(|n| v.same(n)))
        };
        same(&self.element, &element) && same(&self.window, &window)
    }
}
pub fn copy(text: &str) -> isize {
    write(&NSPasteboard::generalPasteboard(), text)
}

fn write(board: &NSPasteboard, text: &str) -> isize {
    board.clearContents();
    board.setString_forType(&s(text), unsafe { NSPasteboardTypeString });
    board.changeCount()
}
type PasteItems = Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>>;
pub struct Session {
    board: Retained<NSPasteboard>,
    target: Option<Target>,
    count: isize,
    items: PasteItems,
}
pub struct Restore {
    board: Retained<NSPasteboard>,
    count: isize,
    pub deadline: Instant,
    items: PasteItems,
}
impl Restore {
    pub fn finish(self) {
        let board = &self.board;
        if board.changeCount() == self.count {
            board.clearContents();
            if !self.items.is_empty() {
                board.writeObjects(&NSArray::from_retained_slice(&self.items));
            }
        }
    }
}
pub struct ResultInfo {
    pub delivery: Delivery,
    pub message: String,
    pub label: &'static str,
    pub restore: Option<Restore>,
    pub needs_help: bool,
}
impl Session {
    pub fn capture() -> Self {
        Self::from_board(NSPasteboard::generalPasteboard(), Target::capture())
    }
    fn from_board(board: Retained<NSPasteboard>, target: Option<Target>) -> Self {
        let count = board.changeCount();
        let mut items = vec![];
        if let Some(originals) = board.pasteboardItems() {
            for original in originals.iter() {
                let item = NSPasteboardItem::new();
                for ty in original.types().iter() {
                    if let Some(data) = original.dataForType(&ty) {
                        item.setData_forType(&data, &ty);
                    }
                }
                items.push(ProtocolObject::from_retained(item));
            }
        }
        Self {
            board,
            target,
            count,
            items,
        }
    }
    pub fn deliver(self, text: &str, automatic: bool) -> ResultInfo {
        let board = &self.board;
        if board.changeCount() != self.count {
            return ResultInfo {
                delivery: Delivery::ClipboardPreserved {},
                message: "Your clipboard changed, so it was not replaced. Select Copy to copy the transcript.".into(),
                label: "Transcript ready · Copy from menu",
                restore: None,
                needs_help: false,
            };
        }
        let mut needs_help = false;
        let fallback = if !automatic {
            Some("Copied. Press ⌘V to paste.")
        } else if !accessibility() {
            needs_help = true;
            Some("Copied. Accessibility is off, so press ⌘V to paste.")
        } else if self.target.is_none() {
            Some("Copied. No target app was found. Press ⌘V to paste.")
        } else if self.target.as_ref().is_some_and(|t| !t.current()) {
            Some("Copied. You changed apps, so automatic paste was skipped. Press ⌘V to paste.")
        } else {
            None
        };
        let message = if let Some(reason) = fallback {
            write(board, text);
            reason
        } else {
            let count = write(board, &transcript::automatic_paste(text));
            if post_paste() {
                let name = self.target.and_then(|t| t.name);
                return ResultInfo {
                    message: name
                        .as_ref()
                        .map_or_else(|| "Pasted.".into(), |n| format!("Pasted into {n}.")),
                    delivery: Delivery::Pasted { app_name: name },
                    label: "Pasted",
                    restore: Some(Restore {
                        board: self.board,
                        count,
                        items: self.items,
                        deadline: Instant::now() + Duration::from_millis(750),
                    }),
                    needs_help: false,
                };
            }
            "Copied. Automatic paste failed. Press ⌘V to paste."
        };
        ResultInfo {
            delivery: Delivery::Copied {},
            message: message.into(),
            label: "Press ⌘V to paste",
            restore: None,
            needs_help,
        }
    }
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceCreate(source: i32) -> *const c_void;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *const c_void;
    fn CGEventSetFlags(event: *const c_void, flags: u64);
    fn CGEventPost(tap: u32, event: *const c_void);
}
fn post_paste() -> bool {
    unsafe {
        let Some(source) = OwnedCf::from_raw(CGEventSourceCreate(-1)) else {
            return false;
        };
        let (Some(down), Some(up)) = (
            OwnedCf::from_raw(CGEventCreateKeyboardEvent(source.0, 9, true)),
            OwnedCf::from_raw(CGEventCreateKeyboardEvent(source.0, 9, false)),
        ) else {
            return false;
        };
        for event in [down, up] {
            CGEventSetFlags(event.0, 1 << 20);
            CGEventPost(0, event.0)
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSData;

    #[test]
    fn manual_copy_keeps_exact_text_and_respects_a_newer_clipboard() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let original = Session::from_board(board.clone(), None);
        let result = original.deliver("A\nsecond line", false);
        assert_eq!(result.delivery, Delivery::Copied {});
        let ty = unsafe { NSPasteboardTypeString };
        assert_eq!(
            board.stringForType(ty).unwrap().to_string(),
            "A\nsecond line"
        );
        let session = Session::from_board(board.clone(), None);
        write(&board, "another copy");
        let result = session.deliver("transcript", true);
        assert_eq!(result.delivery, Delivery::ClipboardPreserved {});
        assert_eq!(board.stringForType(ty).unwrap().to_string(), "another copy");
    }

    #[test]
    fn restores_all_items_and_representations_only_while_the_lease_is_owned() {
        let board = NSPasteboard::pasteboardWithUniqueName();
        let ty = s("org.bolo.test.binary");
        let mut originals = Vec::new();
        for value in [1u8, 2] {
            let item = NSPasteboardItem::new();
            item.setData_forType(&NSData::with_bytes(&[0, value, 255]), &ty);
            item.setString_forType(&s(&format!("item {value}")), unsafe {
                NSPasteboardTypeString
            });
            originals.push(ProtocolObject::from_retained(item));
        }
        board.writeObjects(&NSArray::from_retained_slice(&originals));
        let session = Session::from_board(board.clone(), None);
        let lease = Restore {
            count: write(&board, "transcript"),
            board: board.clone(),
            items: session.items,
            deadline: Instant::now(),
        };
        lease.finish();
        let items = board.pasteboardItems().unwrap();
        assert_eq!(items.count(), 2);
        for (i, item) in items.iter().enumerate() {
            assert_eq!(
                item.dataForType(&ty).unwrap().to_vec(),
                [0, i as u8 + 1, 255]
            );
            assert_eq!(
                item.stringForType(unsafe { NSPasteboardTypeString })
                    .unwrap()
                    .to_string(),
                format!("item {}", i + 1)
            );
        }
        let session = Session::from_board(board.clone(), None);
        let lease = Restore {
            count: write(&board, "second transcript"),
            board: board.clone(),
            items: session.items,
            deadline: Instant::now(),
        };
        write(&board, "new clipboard");
        lease.finish();
        assert_eq!(
            board
                .stringForType(unsafe { NSPasteboardTypeString })
                .unwrap()
                .to_string(),
            "new clipboard"
        );
    }
}
