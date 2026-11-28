use crate::{history::Delivery, native, transcript};
use std::time::{Duration, Instant};
pub fn copy(text: &str) -> bool {
    native::write_text(text, None).is_some()
}
pub struct Session {
    target: Option<native::Target>,
    stamp: u64,
    original: Option<native::Snapshot>,
}
pub struct Restore {
    pub deadline: Instant,
    stamp: u64,
    original: native::Snapshot,
}
impl Restore {
    pub fn finish(self) {
        if native::clipboard_stamp() == self.stamp {
            native::restore(self.original, self.stamp);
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
        let target = native::target();
        let stamp = native::clipboard_stamp();
        let original = native::snapshot();
        Self {
            target,
            stamp,
            original,
        }
    }
    pub fn deliver(self, text: &str, automatic: bool) -> ResultInfo {
        let preserve = || ResultInfo {
            delivery: Delivery::ClipboardPreserved {},
            message: "Your clipboard was kept. Choose Copy Last Transcript to copy the text."
                .into(),
            label: "Transcript ready · Copy from menu",
            restore: None,
            needs_help: false,
        };
        if self.stamp != native::clipboard_stamp() {
            return preserve();
        }
        if automatic && native::can_paste() && self.original.is_none() {
            return preserve();
        }
        let target = self.target.filter(|t| native::target().as_ref() == Some(t));
        let mut expected = self.stamp;
        if automatic && let (Some(target), Some(original)) = (target, self.original) {
            let Some(stamp) =
                native::write_text(&transcript::automatic_paste(text), Some(expected))
            else {
                return preserve();
            };
            if native::target().as_ref() == Some(&target)
                && native::clipboard_stamp() == stamp
                && native::send_paste()
            {
                let name = target.name();
                return ResultInfo {
                    delivery: Delivery::Pasted {
                        app_name: name.clone(),
                    },
                    message: name.map_or_else(|| "Pasted.".into(), |s| format!("Pasted into {s}.")),
                    label: "Pasted",
                    restore: Some(Restore {
                        deadline: Instant::now() + Duration::from_millis(750),
                        stamp,
                        original,
                    }),
                    needs_help: false,
                };
            }
            expected = stamp;
        }
        if native::write_text(text, Some(expected)).is_none() {
            return preserve();
        }
        ResultInfo {
            delivery: Delivery::Copied {},
            message: "Copied. Press Ctrl+V to paste.".into(),
            label: "Press Ctrl+V to paste",
            restore: None,
            needs_help: automatic && !native::can_paste(),
        }
    }
}
