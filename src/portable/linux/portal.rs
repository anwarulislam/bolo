//! A Wayland compositor owns global shortcuts. Keep its portal session alive until unregistered.
use crate::shortcut::{CMD, CTRL, OPT, SHIFT};
use dbus::{
    Message, Path,
    arg::{PropMap, RefArg, Variant},
    blocking::Connection,
    message::MatchRule,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
const SERVICE: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
pub struct PortalShortcut {
    cancel: Arc<AtomicBool>,
    events: mpsc::Receiver<Result<bool, String>>,
}
impl PortalShortcut {
    pub fn bind(key: &str, mods: u32) -> Result<Self, String> {
        let mut keys = Vec::new();
        for (bit, name) in [
            (CTRL, "CTRL"),
            (OPT, "ALT"),
            (SHIFT, "SHIFT"),
            (CMD, "LOGO"),
        ] {
            if mods & bit != 0 {
                keys.push(name)
            }
        }
        let base = match key {
            "Space" => "space",
            "Enter" => "Return",
            "Escape" => "Escape",
            other => other
                .strip_prefix("Key")
                .or_else(|| other.strip_prefix("Digit"))
                .unwrap_or(other),
        };
        keys.push(base);
        let trigger = keys.join("+");
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("desktop-shortcut".into())
            .spawn(move || {
                if let Err(error) = session(&trigger, &stop, &tx)
                    && !stop.load(Ordering::Relaxed)
                {
                    let message = format!("The desktop shortcut could not be bound ({error}). Use your desktop’s keyboard settings to bind Bolo --toggle.");
                    let _ = tx.send(Err(message));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { cancel, events })
    }
    pub fn poll(&self) -> Option<Result<bool, String>> {
        self.events.try_recv().ok()
    }
}
impl Drop for PortalShortcut {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
fn string(value: &str) -> Variant<Box<dyn RefArg>> {
    Variant(Box::new(value.to_owned()))
}
fn session(
    trigger: &str,
    stop: &AtomicBool,
    tx: &mpsc::Sender<Result<bool, String>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let bus = Connection::new_session()?;
    let proxy = bus.with_proxy(SERVICE, DESKTOP, Duration::from_secs(5));
    let (send, receive) = mpsc::channel();
    let rule =
        MatchRule::new_signal("org.freedesktop.portal.Request", "Response").with_sender(SERVICE);
    bus.add_match(
        rule,
        move |(code, results): (u32, PropMap), _, msg: &Message| {
            if let Some(path) = msg.path() {
                let _ = send.send((path.to_string(), code, results));
            }
            true
        },
    )?;
    let wait = |expected: &Path<'_>| -> Result<PropMap, Box<dyn std::error::Error>> {
        let start = Instant::now();
        while !stop.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(180) {
            bus.process(Duration::from_millis(100))?;
            while let Ok((path, code, result)) = receive.try_recv() {
                if path == expected.to_string() {
                    return if code == 0 {
                        Ok(result)
                    } else {
                        Err("shortcut request was declined".into())
                    };
                }
            }
        }
        Err("request expired".into())
    };
    let token = format!("bolo_{}", uuid::Uuid::new_v4().simple());
    let options = PropMap::from([("session_handle_token".to_string(), string(&token))]);
    let (request,): (Path<'static>,) = proxy.method_call(SHORTCUTS, "CreateSession", (options,))?;
    let result = wait(&request)?;
    let path = Path::new(
        result
            .get("session_handle")
            .and_then(|v| v.0.as_str())
            .ok_or("missing portal session")?
            .to_owned(),
    )?;
    let expected = path.clone();
    let activated = tx.clone();
    let rule = MatchRule::new_signal(SHORTCUTS, "Activated").with_sender(SERVICE);
    bus.add_match(
        rule,
        move |(session, id, _, _): (Path<'static>, String, u64, PropMap), _, _| {
            if session == expected && id == "toggle" {
                let _ = activated.send(Ok(true));
            }
            true
        },
    )?;
    let binding = PropMap::from([
        ("description".into(), string("Start or stop Bolo dictation")),
        ("preferred_trigger".into(), string(trigger)),
    ]);
    let (req,): (Path<'static>,) = proxy.method_call(
        SHORTCUTS,
        "BindShortcuts",
        (path.clone(), vec![("toggle", binding)], "", PropMap::new()),
    )?;
    wait(&req)?;
    let _ = tx.send(Ok(false));
    while !stop.load(Ordering::Relaxed) {
        bus.process(Duration::from_millis(150))?;
    }
    let _: Result<(), _> = bus
        .with_proxy(SERVICE, path, Duration::from_secs(1))
        .method_call("org.freedesktop.portal.Session", "Close", ());
    Ok(())
}
