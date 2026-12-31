use crate::{
    model::{Model, Phase},
    views,
    windows::{Surface, resource_dir},
};
use block2::RcBlock;
use bolo::{
    paste,
    platform::{self, choice, pref, s, set_pref},
    service::Engine,
    shortcut::{self, Shortcut},
};
use objc2::{
    AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_service_management::SMAppService;
use objc2_web_kit::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::PathBuf,
    ptr::NonNull,
    time::{Duration, Instant},
};

pub enum Launch {
    Normal,
    Setup,
    Settings,
    Audio(PathBuf, bool),
}
enum Event {
    Action(String),
    Ready(isize),
    Delete(Option<uuid::Uuid>),
    EndCapture,
    Close(String),
    Refresh,
    Modifiers(u64, u16, u32, Duration),
    Chord(u32, u64),
}
thread_local! {
 static APP:RefCell<Option<Desktop>>=const{RefCell::new(None)};
 static EVENTS:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};
 static CAPTURE:Cell<bool>=const{Cell::new(false)};
 static WAIT_QUIT:Cell<bool>=const{Cell::new(false)};
}
fn queue(e: Event) {
    EVENTS.with_borrow_mut(|q| q.push_back(e));
}
fn action(a: &str) {
    queue(Event::Action(a.into()))
}
const SETTINGS: &str = "com.anwar.codex-dictation.show-settings";
const SETUP: &str = "com.anwar.codex-dictation.show-onboarding";
const MENU_ACTIONS: [&str; 9] = [
    "toggle",
    "cancel",
    "retry",
    "paste-last",
    "copy-last",
    "settings",
    "setup",
    "quit",
    "refresh",
];
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self, _: &NSNotification) { queue(Event::Refresh); }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _: &NSApplication, _: bool) -> bool {
            action("settings");
            false
        }

        #[unsafe(method(applicationShouldTerminate:))]
        fn quit(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            WAIT_QUIT.set(true);
            NSApplicationTerminateReply::TerminateLater
        }
    }
    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowWillClose:))]
        fn closed(&self, event: &NSNotification) {
            if let Some(window) = event.object().and_then(|o| o.downcast::<NSWindow>().ok()) {
                queue(Event::Close(window.title().to_string()));
            }
        }
        #[unsafe(method(windowDidBecomeKey:))]
        fn key(&self, _: &NSNotification) { queue(Event::Refresh); }
        #[unsafe(method(windowDidResignKey:))]
        fn resign(&self, _: &NSNotification) { queue(Event::EndCapture); }
    }
    unsafe impl WKScriptMessageHandler for Delegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        unsafe fn received(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            let Some(web) = (unsafe { message.webView() }) else { return };
            let Some(url) = (unsafe { web.URL() }) else { return };
            if !unsafe { message.frameInfo().isMainFrame() }
                || !url.isFileURL()
                || url.to_file_path().as_ref() != Some(&resource_dir().join("window.html"))
            {
                return;
            }
            if let Ok(text) = unsafe { message.body() }.downcast::<NSString>() {
                let command = text.to_string();
                if command == "ready" {
                    queue(Event::Ready(web.window().map_or(-1, |w| w.windowNumber())));
                } else {
                    action(&command);
                }
            }
        }
    }
    impl Delegate {
        #[unsafe(method(menuAction:))]
        fn menu_action(&self, item: &NSMenuItem) {
            if let Some(command) = MENU_ACTIONS.get(item.tag() as usize) { action(command); }
        }
        #[unsafe(method(showSettings:))]
        fn settings(&self, _: &NSNotification) { action("settings"); }
        #[unsafe(method(showSetup:))]
        fn setup(&self, _: &NSNotification) { action("setup"); }
    }
);

fn queue_modifiers(event: &NSEvent) {
    queue(Event::Modifiers(
        event.modifierFlags().0 as u64,
        event.keyCode(),
        shortcut::sample().1,
        Duration::from_secs_f64(event.timestamp()),
    ));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
}
struct Desktop {
    mtm: MainThreadMarker,
    delegate: Retained<Delegate>,
    app: Retained<NSApplication>,
    model: Model,
    status: Retained<NSStatusItem>,
    idle_icon: Retained<NSImage>,
    settings: Option<Surface>,
    setup: Option<Surface>,
    overlay: Option<Surface>,
    page: usize,
    step: usize,
    launch: Option<Launch>,
    refresh_until: Instant,
    last_refresh: Instant,
    last_meter: Instant,
    last_progress: Instant,
    last_announcement: String,
    modifier_monitor: Option<Retained<AnyObject>>,
}
impl Desktop {
    fn show(&mut self, setup: bool) {
        if setup {
            if self.setup.is_none() {
                self.step = if self.model.practice { 3 } else { 0 };
                self.setup = Some(Surface::new("setup", &self.delegate, self.mtm));
            }
            self.setup.as_ref().unwrap().show(self.mtm);
        } else {
            if self.settings.is_none() {
                self.page = 0;
                self.settings = Some(Surface::new("settings", &self.delegate, self.mtm))
            }
            self.settings.as_ref().unwrap().show(self.mtm)
        }
        self.model.refresh();
    }
    fn show_step(&mut self, next: usize) {
        if self.step == 3 && next != 3 {
            self.model.leave_practice()
        }
        self.model.end_capture();
        self.model.test = "";
        self.step = next;
        self.model.practice_page = next == 3;
        self.model.dirty = true
    }
    fn handle(&mut self, cmd: &str) {
        let m = &mut self.model;
        if let Some((key, v)) = cmd.split_once(':') {
            match key {
                "page" => {
                    if let Ok(n) = v.parse::<usize>()
                        && n < views::PAGES.len()
                    {
                        m.end_capture();
                        m.test = "";
                        self.page = n
                    }
                }
                "step" => {
                    if let Ok(n) = v.parse::<usize>()
                        && n < 5
                    {
                        self.show_step(n)
                    }
                }
                "theme" if ["system", "dark", "light"].contains(&v) => platform::set_choice(key, v),
                "accent" if views::ACCENTS.iter().any(|(a, ..)| a == &v) => {
                    platform::set_choice(key, v)
                }
                "overlayPlacement" if ["top", "bottom"].contains(&v) => {
                    platform::set_choice(key, v)
                }
                "engine" => m.set_engine(if v == "local" {
                    Engine::Local
                } else {
                    Engine::ChatGpt
                }),
                "download" => m.download(v),
                "use-model" => m.use_pack(v),
                "language" => m.select(v),
                "delete-model" => m.delete_pack(v),
                "copy" | "delete" => {
                    if let Ok(id) = uuid::Uuid::parse_str(v) {
                        if key == "copy"
                            && !m.lease()
                            && let Some(entry) = m
                                .history
                                .as_ref()
                                .and_then(|h| h.entries().iter().find(|e| e.id == id))
                        {
                            paste::copy(&entry.text);
                            if let Some(view) = &self.settings {
                                view.js(&format!("copied('copy:{id}')"));
                            }
                        }
                        if key == "delete"
                            && let Some(surface) = &self.settings
                        {
                            confirm(
                                &surface.win,
                                "Delete this transcript?",
                                "Delete",
                                Some(id),
                                self.mtm,
                            );
                        }
                    }
                }
                _ => {}
            }
            self.model.dirty = true;
            return;
        }
        match cmd {
            "settings" => self.show(false),
            "setup" => self.show(true),
            "next" => {
                if self.step < 4 {
                    self.show_step(self.step + 1)
                } else {
                    if m.ready() {
                        set_pref("onboardingCompleted", true)
                    }
                    if let Some(surface) = &self.setup {
                        surface.win.close()
                    }
                }
            }
            "back" => {
                if self.step > 0 {
                    self.show_step(self.step - 1)
                }
            }
            "toggle" => m.toggle(),
            "practice" => m.start(true),
            "stop" => m.stop(),
            "cancel" => m.cancel(),
            "retry" => m.retry(),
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
            "right-command-twice" if !m.phase.busy() => {
                m.save_key(Shortcut::double_tap(bolo::gestures::Modifier::RightCommand))
            }
            "mac-dictation-shortcut" if !m.phase.busy() => {
                m.save_key(Shortcut::double_tap(bolo::gestures::Modifier::Function))
            }
            "command-space" if !m.phase.busy() => m.save_key(Shortcut::COMMAND_SPACE),
            "test" if !m.phase.busy() => {
                m.end_capture();
                m.test = if m.key_error.is_empty() {
                    "Listening"
                } else {
                    "Unavailable"
                }
            }
            "end-test" => {
                m.test = "";
                m.reset_gestures()
            }
            "mic" => {
                if platform::mic() == "notDetermined" {
                    platform::request_mic()
                } else {
                    platform::open(
                        "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
                    )
                }
            }
            "mic-settings" => platform::open(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
            ),
            "ax" => platform::prompt_ax(),
            "ax-settings" => platform::open(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            ),
            "key-settings" => {
                platform::open("x-apple.systempreferences:com.apple.preference.keyboard?Shortcuts")
            }
            "docs" => platform::open("https://developers.openai.com/codex/cli/"),
            "reveal" => NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(
                &NSArray::from_retained_slice(&[NSBundle::mainBundle().bundleURL()]),
            ),
            "automaticPaste" | "pushToTalkEnabled" | "soundCues" if !m.phase.busy() => {
                set_pref(cmd, !pref(cmd, cmd != "soundCues"));
                m.push_to_talk = pref("pushToTalkEnabled", true);
                m.reset_gestures()
            }
            "login" if !m.phase.busy() => unsafe {
                let service = SMAppService::mainAppService();
                let enabled = matches!(m.login, 1 | 2);
                let result = if enabled {
                    service.unregisterAndReturnError()
                } else {
                    service.registerAndReturnError()
                };
                m.login_error = result
                    .err()
                    .map_or_else(String::new, |e| e.localizedDescription().to_string());
                m.refresh()
            },
            "login-items" => unsafe { SMAppService::openSystemSettingsLoginItems() },
            "retry-history" => m.load_history(),
            "clear" => {
                if let Some(h) = &mut m.history {
                    let count = h.entries().len();
                    if count > 0
                        && let Some(surface) = &self.settings
                    {
                        let title = if count == 1 {
                            "Delete 1 transcript?".into()
                        } else {
                            format!("Delete all {count} transcripts?")
                        };
                        confirm(&surface.win, &title, "Delete all", None, self.mtm);
                    }
                }
            }
            "dismiss-help" => {
                set_pref("manualPasteHelpDismissed", true);
                m.help = false;
                m.hide_at = None
            }
            "quit" => self.app.terminate(None),
            _ => {}
        }
        self.model.dirty = true;
    }
    fn tick(&mut self) {
        if let Some(launch) = self.launch.take() {
            match launch {
                Launch::Setup => self.show(true),
                Launch::Settings => self.show(false),
                Launch::Normal if !pref("onboardingCompleted", false) => self.show(true),
                Launch::Audio(path, practice) => {
                    let front = NSWorkspace::sharedWorkspace()
                        .frontmostApplication()
                        .and_then(|a| a.bundleIdentifier())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "unknown".into());
                    if !practice
                        && std::env::var("CODEX_DICTATION_EXPECT_TARGET")
                            .is_ok_and(|expected| expected != front)
                    {
                        eprintln!("Verification stopped: the expected target app is not in front.");
                        self.app.terminate(None);
                        return;
                    }
                    self.model.trace = true;
                    eprintln!(
                        "{}",
                        serde_json::json!({"event":"start","targetBundleID":front,"accessibility":self.model.ax})
                    );
                    self.model.supplied(path, practice);
                    if practice {
                        self.show(true);
                        self.show_step(3);
                    }
                }
                _ => {}
            }
        }
        let events = EVENTS.with_borrow_mut(std::mem::take);
        for event in events {
            match event {
                Event::Action(cmd) => self.handle(&cmd),
                Event::EndCapture => self.model.end_capture(),
                Event::Delete(id) => {
                    if let Some(h) = &mut self.model.history {
                        let result = match id {
                            Some(id) => h.remove(id),
                            None => h.clear(),
                        };
                        self.model.history_result(result);
                    }
                }
                Event::Ready(number) => {
                    for surface in [&mut self.setup, &mut self.settings, &mut self.overlay]
                        .into_iter()
                        .flatten()
                    {
                        if surface.win.windowNumber() == number {
                            surface.ready = true;
                        }
                    }
                    self.model.dirty = true
                }
                Event::Close(title) => {
                    if title == "Set Up Bolo" {
                        self.model.leave_practice();
                        self.setup = None
                    } else {
                        self.settings = None
                    }
                    self.model.end_capture();
                    self.model.test = "";
                    self.model.dirty = true;
                }
                Event::Refresh => {
                    self.model.refresh();
                    self.refresh_until = Instant::now() + Duration::from_secs(3)
                }
                Event::Modifiers(flags, key, count, now) => {
                    self.model.modifier_event(flags, Some(key), count, now)
                }
                Event::Chord(code, flags) if self.model.recording_key => {
                    if code == 53 {
                        self.model.end_capture()
                    } else {
                        self.model.save_key(Shortcut::Chord {
                            code,
                            modifiers: shortcut::carbon_mods(flags),
                        })
                    }
                }
                _ => {}
            }
        }
        self.model.tick(
            Duration::from_secs_f64(NSProcessInfo::processInfo().systemUptime()),
            self.modifier_monitor.is_none() && !self.model.recording_key,
        );
        CAPTURE.set(self.model.recording_key);
        if WAIT_QUIT.get() && !self.model.lease() {
            self.model.cancel_auth();
            self.model.cancel();
            self.app.replyToApplicationShouldTerminate(true);
            return;
        }
        if Instant::now() < self.refresh_until
            && self.last_refresh.elapsed() > Duration::from_millis(400)
        {
            self.model.refresh();
            self.last_refresh = Instant::now()
        }
        if std::mem::take(&mut self.model.dirty) {
            self.draw();
        }
        if let Some(v) = &mut self.overlay {
            v.animate();
        }
        if self.model.phase == Phase::Recording
            && self.last_meter.elapsed() >= Duration::from_millis(50)
        {
            let js = format!(
                "meter('{}',{})",
                views::clock(self.model.elapsed),
                self.model.level
            );
            for surface in [&self.overlay, &self.setup].into_iter().flatten() {
                if surface.ready && surface.win.isVisible() {
                    surface.js(&js)
                }
            }
            self.last_meter = Instant::now()
        }
        if self.last_progress.elapsed() >= Duration::from_millis(200)
            && let Some((percent, text)) = views::download_note(&self.model)
        {
            for surface in [&self.settings, &self.setup].into_iter().flatten() {
                if surface.ready {
                    surface.js(&format!("progress({percent},'{text}')"))
                }
            }
            self.last_progress = Instant::now()
        }
    }
    fn update_modifier_monitor(&mut self) {
        let monitor = self.model.key.uses_modifier_events()
            && !self.model.recording_key
            && (self.model.ax || unsafe { CGPreflightListenEventAccess() });
        if monitor && self.modifier_monitor.is_none() {
            self.modifier_monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
                NSEventMask::FlagsChanged,
                &RcBlock::new(|event: NonNull<NSEvent>| queue_modifiers(unsafe { event.as_ref() })),
            );
        } else if !monitor && let Some(old) = self.modifier_monitor.take() {
            unsafe { NSEvent::removeMonitor(&old) };
        }
    }
    fn draw(&mut self) {
        self.update_modifier_monitor();
        let appearance = match choice("theme", "system").as_str() {
            "light" => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }),
            "dark" => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }),
            _ => None,
        };
        self.app.setAppearance(appearance.as_deref());
        if let Some(v) = &self.settings {
            v.render(
                views::settings(&self.model, self.page),
                &format!("page-{}", self.page),
            )
        }
        if let Some(v) = &self.setup {
            v.render(
                views::setup(&self.model, self.step),
                &format!("step-{}", self.step),
            )
        }
        let show_notice = self.model.hide_at.is_some();
        if !self.model.phase.busy() && !show_notice {
            if let Some(v) = &mut self.overlay {
                v.fade_out()
            }
        } else {
            let view = self
                .overlay
                .get_or_insert_with(|| Surface::new("overlay", &self.delegate, self.mtm));
            let (body, w, h) = views::overlay(&self.model);
            view.render(body, "overlay");
            if view.ready {
                view.place(w, h, self.mtm)
            }
        }
        let announcement = if show_notice {
            if self.model.help {
                "Copied to clipboard. Press ⌘V to paste. Allow Accessibility in System Settings for automatic paste."
            } else {
                &self.model.overlay
            }
        } else {
            ""
        };
        if announcement != self.last_announcement {
            self.last_announcement = announcement.to_owned();
            if !announcement.is_empty() {
                let message = s(announcement);
                let priority = NSNumber::numberWithInteger(NSAccessibilityPriorityLevel::High.0);
                unsafe {
                    let info = NSDictionary::<NSString, AnyObject>::from_slices(
                        &[NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey],
                        &[&*message, &*priority],
                    );
                    NSAccessibilityPostNotificationWithUserInfo(
                        &self.app,
                        NSAccessibilityAnnouncementRequestedNotification,
                        Some(&info),
                    );
                }
            }
        }
        self.menu();
    }
    fn menu(&self) {
        let m = &self.model;
        let menu = NSMenu::new(self.mtm);
        menu.setAutoenablesItems(false);
        let add = |title: &str, act: &str, key: &str, enabled: bool| {
            let index = MENU_ACTIONS.iter().position(|a| *a == act);
            let item = unsafe {
                menu.addItemWithTitle_action_keyEquivalent(
                    &s(title),
                    index.map(|_| sel!(menuAction:)),
                    &s(key),
                )
            };
            if let Some(i) = index {
                item.setTag(i as isize);
                unsafe {
                    item.setTarget(Some(&self.delegate));
                }
            }
            item.setEnabled(enabled);
            item
        };
        let sep = || menu.addItem(&NSMenuItem::separatorItem(self.mtm));
        add(&m.status, "", "", false);
        sep();
        let start = if m.phase == Phase::Recording {
            "Stop Dictation"
        } else {
            "Start Dictation"
        };
        let toggle = add(
            start,
            "toggle",
            "",
            m.phase == Phase::Recording || !m.phase.busy(),
        );
        if let Shortcut::Chord { code, modifiers } = m.key {
            let key = shortcut::key_name(code);
            if code == 49 || key.len() == 1 {
                toggle.setKeyEquivalent(&s(if code == 49 {
                    " ".into()
                } else {
                    key.to_lowercase()
                }
                .as_str()));
                let mask = [
                    (shortcut::CMD, 1 << 20),
                    (shortcut::OPT, 1 << 19),
                    (shortcut::CTRL, 1 << 18),
                    (shortcut::SHIFT, 1 << 17),
                ]
                .into_iter()
                .filter(|(bit, _)| modifiers & bit != 0)
                .fold(0, |n, (_, v)| n | v);
                toggle.setKeyEquivalentModifierMask(NSEventModifierFlags(mask));
            }
        } else if m.key.uses_modifier_events() {
            toggle.setTitle(&s(&format!("{start}  ({})", m.key.caps().join(""))))
        }
        if matches!(
            m.phase,
            Phase::Recording | Phase::Preparing | Phase::Transcribing
        ) {
            add("Cancel", "cancel", "", true);
        }
        if m.retry_audio.is_some() && !m.phase.busy() {
            add("Retry", "retry", "", true);
        }
        sep();
        add(
            "Paste Last Transcript",
            "paste-last",
            "",
            m.last.is_some() && !m.phase.busy(),
        );
        add(
            "Copy Last Transcript",
            "copy-last",
            "",
            m.last.is_some() && !m.lease(),
        );
        sep();
        add("Settings…", "settings", ",", true);
        add("Run Setup Again…", "setup", "", true);
        sep();
        add("Quit Bolo", "quit", "q", true);
        self.status.setMenu(Some(&menu));
        if let Some(button) = self.status.button(self.mtm) {
            let (symbol, desc) = match m.phase {
                Phase::Recording => (Some("mic.fill"), "Bolo, listening"),
                Phase::Preparing | Phase::Transcribing | Phase::Pasting => {
                    (Some("mic.circle"), "Bolo, working")
                }
                Phase::Failed => (Some("mic.slash"), "Bolo, needs attention"),
                _ => (None, "Bolo"),
            };
            if let Some(icon) = symbol.and_then(|name| {
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &s(name),
                    Some(&s(desc)),
                )
            }) {
                icon.setTemplate(true);
                button.setImage(Some(&icon));
            } else {
                button.setImage(Some(&self.idle_icon));
            }
            button.setToolTip(Some(&s(desc)));
        }
    }
}
fn confirm(
    window: &NSWindow,
    title: &str,
    ok: &str,
    id: Option<uuid::Uuid>,
    mtm: MainThreadMarker,
) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&s(title));
    alert.addButtonWithTitle(&s("Cancel"));
    alert.addButtonWithTitle(&s(ok));
    alert.beginSheetModalForWindow_completionHandler(
        window,
        Some(&RcBlock::new(move |response| {
            if response == 1001 {
                queue(Event::Delete(id));
            }
        })),
    );
}
fn main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let main = NSMenu::new(mtm);
    for (name, entries) in [
        ("Bolo", vec![("Quit Bolo", sel!(terminate:), "q")]),
        (
            "Edit",
            vec![
                ("Cut", sel!(cut:), "x"),
                ("Copy", sel!(copy:), "c"),
                ("Paste", sel!(paste:), "v"),
                ("Select All", sel!(selectAll:), "a"),
            ],
        ),
        ("Window", vec![("Close", sel!(performClose:), "w")]),
    ] {
        let parent = NSMenuItem::new(mtm);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &s(name));
        for (title, selector, key) in entries {
            unsafe {
                menu.addItemWithTitle_action_keyEquivalent(&s(title), Some(selector), &s(key));
            }
        }
        parent.setSubmenu(Some(&menu));
        main.addItem(&parent);
    }
    main
}
pub fn run(launch: Launch, mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    let center = NSDistributedNotificationCenter::defaultCenter();
    if !matches!(launch, Launch::Audio(..))
        && let Some(id) = NSBundle::mainBundle().bundleIdentifier()
        && NSRunningApplication::runningApplicationsWithBundleIdentifier(&id)
            .iter()
            .any(|a| a.processIdentifier() != std::process::id() as i32 && !a.isTerminated())
    {
        unsafe {
            center.postNotificationName_object_userInfo_deliverImmediately(
                &s(if matches!(launch, Launch::Setup) {
                    SETUP
                } else {
                    SETTINGS
                }),
                None,
                None,
                true,
            )
        };
        return;
    }
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setMainMenu(Some(&main_menu(mtm)));
    unsafe {
        center.addObserver_selector_name_object(
            &delegate,
            sel!(showSettings:),
            Some(&s(SETTINGS)),
            None,
        );
        center.addObserver_selector_name_object(&delegate, sel!(showSetup:), Some(&s(SETUP)), None);
    }
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(-2.);
    let idle_icon = NSImage::initWithData(
        NSImage::alloc(),
        &NSData::with_bytes(include_bytes!("../packaging/menu-template.png")),
    )
    .expect("bundled Inkwave template");
    idle_icon.setSize(NSSize::new(18., 18.));
    idle_icon.setTemplate(true);
    idle_icon.setAccessibilityDescription(Some(&s("Bolo")));
    let now = Instant::now();
    APP.with_borrow_mut(|state| {
        *state = Some(Desktop {
            mtm,
            delegate,
            app: app.clone(),
            model: Model::new(),
            status,
            idle_icon,
            settings: None,
            setup: None,
            overlay: None,
            page: 0,
            step: 0,
            launch: Some(launch),
            last_refresh: now,
            refresh_until: now,
            last_meter: now,
            last_progress: now,
            last_announcement: String::new(),
            modifier_monitor: None,
        })
    });
    // Only local shortcut recording consumes key-down events. Global sampling reads modifiers and counters.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown | NSEventMask::FlagsChanged,
            &RcBlock::new(|event: NonNull<NSEvent>| {
                let e = event.as_ref();
                if e.r#type() == NSEventType::FlagsChanged {
                    queue_modifiers(e);
                } else if CAPTURE.get() {
                    let mods = shortcut::carbon_mods(e.modifierFlags().0 as u64);
                    // Let the webview navigate to and activate the recorder's Close button.
                    if (e.keyCode() == 48 && mods & !shortcut::SHIFT == 0)
                        || (matches!(e.keyCode(), 36 | 49) && mods == 0)
                    {
                        return event.as_ptr();
                    }
                    if !e.isARepeat() {
                        queue(Event::Chord(e.keyCode().into(), e.modifierFlags().0 as u64))
                    }
                    return std::ptr::null_mut();
                }
                event.as_ptr()
            }),
        )
    };
    let timer = unsafe {
        NSTimer::timerWithTimeInterval_repeats_block(
            0.01,
            true,
            &RcBlock::new(|timer: NonNull<NSTimer>| {
                APP.with(|state| {
                    if let Ok(mut state) = state.try_borrow_mut()
                        && let Some(app) = state.as_mut()
                    {
                        app.tick();
                        // Poll quickly only when modifier transitions or panel fades need it.
                        let fast = app.model.recording_key
                            || (app.model.key.uses_modifier_events()
                                && app.modifier_monitor.is_none())
                            || app.overlay.as_ref().is_some_and(Surface::animating);
                        if !fast {
                            timer
                                .as_ref()
                                .setFireDate(&NSDate::dateWithTimeIntervalSinceNow(0.05));
                        }
                    }
                })
            }),
        )
    };
    unsafe {
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
    app.run();
    timer.invalidate();
    if let Some(m) = monitor {
        unsafe { NSEvent::removeMonitor(&m) }
    }
    APP.with_borrow_mut(|s| *s = None);
}
