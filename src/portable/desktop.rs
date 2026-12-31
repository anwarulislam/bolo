use crate::{
    model::{Model, Phase},
    views,
};
use bolo::{
    native, paste,
    platform::{self, pref, set_pref},
    service::Engine,
    shortcut::{self, Shortcut},
};
use std::{
    collections::HashMap,
    error::Error,
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    event::{Event as TaoEvent, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::WindowId,
};
use tray_icon::{
    TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
#[path = "instance.rs"]
mod instance;
#[path = "windows.rs"]
mod windows;
use instance::Instance;
use windows::Surface;
pub enum Launch {
    Normal,
    Setup,
    Settings,
    Toggle,
    Audio(PathBuf, bool),
}
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum Kind {
    Settings,
    Setup,
    Overlay,
}
enum Event {
    Action(WindowId, String),
}
type Loop = EventLoopWindowTarget<Event>;
struct Tray {
    _icon: TrayIcon,
    status: MenuItem,
    toggle: MenuItem,
    cancel: MenuItem,
    retry: MenuItem,
    paste: MenuItem,
    copy: MenuItem,
}
impl Tray {
    fn new() -> Result<Self, Box<dyn Error>> {
        let menu = Menu::new();
        let item = |id: &str, label: &str| -> Result<MenuItem, Box<dyn Error>> {
            let i = MenuItem::with_id(id, label, true, None);
            menu.append(&i)?;
            Ok(i)
        };
        let status = item("status", "Ready")?;
        status.set_enabled(false);
        menu.append(&PredefinedMenuItem::separator())?;
        let toggle = item("toggle", "Start Dictation")?;
        let cancel = item("cancel", "Cancel")?;
        let retry = item("retry", "Retry")?;
        menu.append(&PredefinedMenuItem::separator())?;
        let paste = item("paste-last", "Paste Last Transcript")?;
        let copy = item("copy-last", "Copy Last Transcript")?;
        menu.append(&PredefinedMenuItem::separator())?;
        item("settings", "Settings…")?;
        item("setup", "Run Setup Again…")?;
        menu.append(&PredefinedMenuItem::separator())?;
        item("quit", "Quit Bolo")?;
        const TRAY_RGBA: &[u8; 32 * 32 * 4] = include_bytes!("../../packaging/tray-32.rgba");
        let icon = tray_icon::Icon::from_rgba(TRAY_RGBA.to_vec(), 32, 32)?;
        let tray = TrayIconBuilder::new()
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_tooltip("Bolo")
            .build()?;
        Ok(Self {
            _icon: tray,
            status,
            toggle,
            cancel,
            retry,
            paste,
            copy,
        })
    }
    fn update(&self, m: &Model) {
        self.status.set_text(&m.status);
        self.toggle.set_text(if m.phase == Phase::Recording {
            "Stop Dictation"
        } else {
            "Start Dictation"
        });
        self.toggle
            .set_enabled(m.phase == Phase::Recording || !m.phase.busy());
        self.cancel.set_enabled(matches!(
            m.phase,
            Phase::Recording | Phase::Preparing | Phase::Transcribing
        ));
        self.retry
            .set_enabled(!m.phase.busy() && m.retry_audio.is_some());
        self.paste.set_enabled(!m.phase.busy() && m.last.is_some());
        self.copy.set_enabled(!m.lease() && m.last.is_some());
    }
}
struct Desktop {
    model: Model,
    windows: HashMap<Kind, Surface>,
    proxy: EventLoopProxy<Event>,
    instance: Instance,
    tray: Tray,
    step: usize,
    page: usize,
    quit: bool,
    started: Instant,
    last_meter: Instant,
    last_progress: Instant,
}
impl Desktop {
    fn show(&mut self, kind: Kind, el: &Loop) -> Result<(), Box<dyn Error>> {
        let view = match self.windows.entry(kind) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(Surface::new(kind, el, self.proxy.clone())?)
            }
            std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
        };
        if kind != Kind::Overlay {
            view.window.set_visible(true);
            view.window.set_focus();
            self.model.refresh();
        }
        Ok(())
    }
    fn go(&mut self, next: usize) {
        if next >= 5 {
            return;
        }
        if self.step == 3 && next != 3 {
            self.model.leave_practice();
        }
        self.step = next;
        self.model.practice_page = next == 3;
        self.model.end_capture();
        self.model.test = "";
        self.model.dirty = true;
    }
    fn close(&mut self, kind: Kind) {
        self.windows.remove(&kind);
        if kind == Kind::Setup {
            self.model.leave_practice();
            self.step = 0;
        }
        if kind == Kind::Settings {
            self.page = 0;
        }
        self.model.end_capture();
        self.model.test = "";
        self.model.dirty = true;
    }
    fn action(&mut self, cmd: &str, el: &Loop) -> Result<(), Box<dyn Error>> {
        let m = &mut self.model;
        if let Some((key, value)) = cmd.split_once(':') {
            match key {
                "page" => {
                    if let Ok(n) = value.parse::<usize>()
                        && n < views::PAGES.len()
                    {
                        self.page = n;
                        m.end_capture();
                        m.test = "";
                    }
                }
                "step" => {
                    if let Ok(n) = value.parse::<usize>() {
                        self.go(n);
                    }
                }
                "theme" if ["system", "dark", "light"].contains(&value) => {
                    platform::set_choice(key, value)
                }
                "accent" if views::ACCENTS.iter().any(|(a, ..)| *a == value) => {
                    platform::set_choice(key, value)
                }
                "overlayPlacement" if ["bottom", "top"].contains(&value) => {
                    platform::set_choice(key, value)
                }
                "modifiers" if m.recording_key => {
                    m.modifier_event(
                        shortcut::dom_modifier_flags(value),
                        None,
                        0,
                        self.started.elapsed(),
                    );
                }
                "chord" if m.recording_key => {
                    if let Some((mods, name)) = value.split_once(':')
                        && let Ok(mods) = mods.parse()
                    {
                        if let Some(key) = shortcut::from_dom(name, mods) {
                            m.save_key(key)
                        } else {
                            m.reject_capture_key("Unsupported shortcut key.".into())
                        }
                    }
                }
                "engine" => m.set_engine(if value == "local" {
                    Engine::Local
                } else {
                    Engine::ChatGpt
                }),
                "download" => m.download(value),
                "use-model" => m.use_pack(value),
                "language" => m.select(value),
                "delete-model" => m.delete_pack(value),
                "copy" if !m.lease() => {
                    if let Ok(id) = uuid::Uuid::parse_str(value)
                        && let Some(e) = m
                            .history
                            .as_ref()
                            .and_then(|h| h.entries().iter().find(|e| e.id == id))
                        && paste::copy(&e.text)
                        && let Some(v) = self.windows.get(&Kind::Settings)
                    {
                        v.eval(&format!("copied('copy:{id}')"));
                    }
                }
                "delete" => {
                    if let Ok(id) = uuid::Uuid::parse_str(value)
                        && let Some(h) = m.history.as_mut()
                    {
                        let result = h.remove(id);
                        m.history_result(result);
                    }
                }
                _ => {}
            }
        } else {
            match cmd {
                "settings" => self.show(Kind::Settings, el)?,
                "setup" => self.show(Kind::Setup, el)?,
                "preferences" => {
                    self.page = 5;
                    self.show(Kind::Settings, el)?;
                }
                "next" if self.step == 4 => {
                    if m.ready() {
                        set_pref("onboardingCompleted", true)
                    }
                    self.close(Kind::Setup);
                }
                "next" => self.go(self.step + 1),
                "back" => self.go(self.step.saturating_sub(1)),
                "toggle" => m.toggle(),
                "practice" => m.start(true),
                "stop" => m.stop(),
                "retry" => m.retry(),
                "cancel" => m.cancel(),
                "paste-last" => m.paste_last(),
                "copy-last" => m.copy_last(),
                "refresh" => m.refresh(),
                "sign-in" => m.auth(true),
                "renew" => m.auth(false),
                "cancel-auth" => m.cancel_auth(),
                "cancel-download" => m.cancel_download(),
                "capture" => m.capture_key(),
                "end-capture" => m.end_capture(),
                "clear-shortcut" if !m.phase.busy() => m.save_key(Shortcut::Unassigned),
                "default-shortcut" if !m.phase.busy() => m.save_key(Shortcut::default()),
                "command-space" if !m.phase.busy() => m.save_key(Shortcut::COMMAND_SPACE),
                "test" if !m.phase.busy() => {
                    m.end_capture();
                    m.test = if m.key_error.is_empty() {
                        "Listening"
                    } else {
                        "Unavailable"
                    };
                }
                "end-test" => {
                    m.test = "";
                    m.reset_gestures();
                }
                "mic" | "mic-settings" => native::microphone_settings(),
                "ax" | "ax-settings" | "key-settings" => m.refresh(),
                "docs" => {
                    platform::open("https://developers.openai.com/codex/cli/");
                }
                "reveal" => {
                    if let Some(dir) = std::env::current_exe()?.parent() {
                        platform::open(&dir.to_string_lossy());
                    }
                }
                "automaticPaste" | "pushToTalkEnabled" | "soundCues" if !m.phase.busy() => {
                    set_pref(cmd, !pref(cmd, cmd != "soundCues"));
                    m.push_to_talk = pref("pushToTalkEnabled", true);
                    m.reset_gestures();
                }
                "login" if !m.phase.busy() => {
                    m.login_error = native::set_login(!native::login_enabled())
                        .err()
                        .unwrap_or_default();
                    m.refresh();
                }
                "login-items" => {
                    m.refresh();
                }
                "retry-history" => m.load_history(),
                "clear" => {
                    if let Some(h) = &mut m.history {
                        let result = h.clear();
                        m.history_result(result);
                    }
                }
                "dismiss-help" => {
                    set_pref("manualPasteHelpDismissed", true);
                    m.help = false;
                    m.hide_at = None;
                }
                "quit" => self.quit = true,
                _ => {}
            }
        }
        self.model.dirty = true;
        Ok(())
    }
    fn draw(&mut self, el: &Loop) -> Result<(), Box<dyn Error>> {
        let m = &self.model;
        self.tray.update(m);
        if let Some(v) = self.windows.get_mut(&Kind::Settings) {
            v.render(
                views::settings(m, self.page),
                &format!("page-{}", self.page),
            );
        }
        if let Some(v) = self.windows.get_mut(&Kind::Setup) {
            v.render(views::setup(m, self.step), &format!("step-{}", self.step));
        }
        if m.phase.busy() || m.hide_at.is_some() {
            let (body, w, h) = views::overlay(m);
            if !self.windows.contains_key(&Kind::Overlay) {
                self.show(Kind::Overlay, el)?;
            }
            if let Some(v) = self.windows.get_mut(&Kind::Overlay) {
                v.render(body, "overlay");
                v.place(w, h);
            }
        } else if let Some(v) = self.windows.get(&Kind::Overlay) {
            v.window.set_visible(false);
        }
        Ok(())
    }
    fn tick(&mut self, el: &Loop) -> Result<(), Box<dyn Error>> {
        while let Some(cmd) = self.instance.receive() {
            self.action(&cmd, el)?;
        }
        while let Ok(menu) = MenuEvent::receiver().try_recv() {
            self.action(&menu.id.0, el)?;
        }
        self.model
            .tick(self.started.elapsed(), !self.model.recording_key);
        if std::mem::take(&mut self.model.dirty) {
            self.draw(el)?;
        }
        if self.model.phase == Phase::Recording
            && self.last_meter.elapsed() >= Duration::from_millis(50)
        {
            let js = format!(
                "meter('{}',{})",
                views::clock(self.model.elapsed),
                self.model.level
            );
            for k in [Kind::Setup, Kind::Overlay] {
                if let Some(v) = self.windows.get(&k) {
                    v.eval(&js);
                }
            }
            self.last_meter = Instant::now();
        }
        if self.last_progress.elapsed() >= Duration::from_millis(200)
            && let Some((percent, text)) = views::download_note(&self.model)
        {
            for k in [Kind::Setup, Kind::Settings] {
                if let Some(v) = self.windows.get(&k) {
                    v.eval(&format!("progress({percent},'{text}')"));
                }
            }
            self.last_progress = Instant::now();
        }
        Ok(())
    }
    fn view_kind(&self, id: WindowId) -> Option<Kind> {
        self.windows
            .iter()
            .find_map(|(k, v)| (v.window.id() == id).then_some(*k))
    }
}
pub fn run(launch: Launch) -> Result<(), Box<dyn Error>> {
    let initial = match &launch {
        Launch::Setup => "setup",
        Launch::Toggle => "toggle",
        Launch::Audio(..) => "",
        _ => "settings",
    };
    let Some(instance) = Instance::acquire(initial)? else {
        if matches!(launch, Launch::Audio(..)) {
            return Err(
                "Quit the running copy before starting a file verification session.".into(),
            );
        }
        return Ok(());
    };
    #[cfg(target_os = "linux")]
    gtk::init()?;
    let event_loop = EventLoopBuilder::<Event>::with_user_event().build();
    let now = Instant::now();
    let mut app = Desktop {
        model: Model::new(),
        windows: HashMap::new(),
        proxy: event_loop.create_proxy(),
        instance,
        tray: Tray::new()?,
        step: 0,
        page: 0,
        quit: false,
        started: now,
        last_meter: now,
        last_progress: now,
    };
    match launch {
        Launch::Normal if !pref("onboardingCompleted", false) => {
            app.show(Kind::Setup, &event_loop)?
        }
        Launch::Toggle => app.model.toggle(),
        Launch::Normal => {}
        Launch::Settings => app.show(Kind::Settings, &event_loop)?,
        Launch::Setup => app.show(Kind::Setup, &event_loop)?,
        Launch::Audio(path, practice) => {
            if !practice
                && let Ok(expected) = std::env::var("CODEX_DICTATION_EXPECT_TARGET")
                && native::target().and_then(|t| t.name()).as_ref() != Some(&expected)
            {
                return Err("The expected target is not in front.".into());
            }
            app.model.trace = true;
            app.model.supplied(path, practice);
            if practice {
                app.show(Kind::Setup, &event_loop)?;
                app.go(3);
            }
        }
    }
    event_loop.run(move |event, el, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(15));
        let result = match event {
            TaoEvent::UserEvent(Event::Action(id, cmd)) => {
                if let Some(kind) = app.view_kind(id) {
                    if cmd == "ready" {
                        if let Some(v) = app.windows.get_mut(&kind) {
                            v.ready = true;
                        }
                        app.model.dirty = true;
                        Ok(())
                    } else {
                        app.action(&cmd, el)
                    }
                } else {
                    Ok(())
                }
            }
            TaoEvent::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Some(kind) = app.view_kind(window_id) {
                    app.close(kind);
                }
                Ok(())
            }
            TaoEvent::WindowEvent {
                event: WindowEvent::Focused(focused),
                ..
            } => {
                if focused {
                    app.model.refresh();
                } else {
                    app.model.end_capture();
                }
                Ok(())
            }
            TaoEvent::MainEventsCleared => app.tick(el),
            _ => Ok(()),
        };
        if let Err(e) = result {
            eprintln!("Bolo: {e}");
        }
        if app.quit && !app.model.lease() {
            #[cfg(target_os = "linux")]
            native::store_clipboard();
            app.model.cancel_auth();
            app.model.cancel();
            *flow = ControlFlow::Exit;
        }
    })
}
