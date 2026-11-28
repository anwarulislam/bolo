use crate::desktop::Delegate;
use bolo::platform::{self, s};
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject,
};
use objc2_app_kit::*;
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize, NSURL};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};
define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    struct DictationPanel;
    unsafe impl NSObjectProtocol for DictationPanel {}
    impl DictationPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool { false }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool { false }
    }
);

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct DragStrip;
    impl DragStrip {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() { window.performWindowDragWithEvent(event); }
        }
    }
);

struct Fade {
    start: Instant,
    from: f64,
    target: f64,
    duration: Duration,
}

pub fn resource_dir() -> std::path::PathBuf {
    platform::font_dir().parent().unwrap().into()
}
pub struct Surface {
    pub win: Retained<NSWindow>,
    pub web: Retained<WKWebView>,
    pub ready: bool,
    previous_render: RefCell<String>,
    fade: Option<Fade>,
}
pub fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
impl Surface {
    pub fn new(kind: &str, delegate: &Delegate, mtm: MainThreadMarker) -> Self {
        let overlay = kind == "overlay";
        let setup = kind == "setup";
        let (w, h) = if overlay {
            (180., 40.)
        } else if setup {
            (660., 520.)
        } else {
            (820., 600.)
        };
        let frame = rect(0., 0., w, h);
        let win = if overlay {
            unsafe {
                let custom: Retained<DictationPanel> = msg_send![DictationPanel::alloc(mtm),
                    initWithContentRect: frame,
                    styleMask: NSWindowStyleMask::NonactivatingPanel | NSWindowStyleMask::Borderless,
                    backing: NSBackingStoreType::Buffered,
                    defer: true
                ];
                let panel = custom.into_super();
                panel.setFloatingPanel(true);
                panel.setBecomesKeyOnlyIfNeeded(true);
                panel.setLevel(3);
                panel.setHidesOnDeactivate(false);
                panel.setOpaque(false);
                panel.setBackgroundColor(Some(&NSColor::clearColor()));
                panel.setHasShadow(true);
                panel.setCollectionBehavior(
                    NSWindowCollectionBehavior::MoveToActiveSpace
                        | NSWindowCollectionBehavior::FullScreenAuxiliary
                        | NSWindowCollectionBehavior::Transient
                        | NSWindowCollectionBehavior::IgnoresCycle,
                );
                panel.into_super()
            }
        } else {
            unsafe {
                let win = NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    frame,
                    NSWindowStyleMask::Titled
                        | NSWindowStyleMask::Closable
                        | NSWindowStyleMask::Miniaturizable
                        | NSWindowStyleMask::Resizable
                        | NSWindowStyleMask::FullSizeContentView,
                    NSBackingStoreType::Buffered,
                    false,
                );
                win.setTitle(&s(if setup {
                    "Set Up Bolo"
                } else {
                    "Bolo Settings"
                }));
                win.setTitleVisibility(NSWindowTitleVisibility::Hidden);
                win.setTitlebarAppearsTransparent(true);
                win.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
                win.setCollectionBehavior(NSWindowCollectionBehavior::MoveToActiveSpace);
                win.setContentMinSize(if setup {
                    NSSize::new(600., 480.)
                } else {
                    NSSize::new(720., 540.)
                });
                win.setDelegate(Some(ProtocolObject::from_ref(delegate)));
                win.center();
                win
            }
        };
        unsafe {
            win.setReleasedWhenClosed(false);
        }
        let web = unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            config
                .userContentController()
                .addScriptMessageHandler_name(ProtocolObject::from_ref(delegate), &s("bolo"));
            WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &config)
        };
        web.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        win.setContentView(Some(&web));
        if overlay {
            web.setWantsLayer(true);
            if let Some(layer) = web.layer() {
                layer.setCornerRadius(20.);
                layer.setMasksToBounds(true);
            }
        }
        if !overlay {
            let height = if setup { 52. } else { 40. };
            let (y, anchored_edge) = if web.isFlipped() {
                (0., NSAutoresizingMaskOptions::ViewMaxYMargin)
            } else {
                (h - height, NSAutoresizingMaskOptions::ViewMinYMargin)
            };
            let strip: Retained<DragStrip> =
                unsafe { msg_send![DragStrip::alloc(mtm), initWithFrame:rect(0., y, w, height)] };
            strip.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | anchored_edge);
            web.addSubview(&strip);
        }
        let dir = resource_dir();
        let file = NSURL::from_path(&dir.join("window.html"), false, None).unwrap();
        let root = NSURL::from_path(&dir, true, None).unwrap();
        unsafe {
            web.loadFileURL_allowingReadAccessToURL(&file, &root);
        }
        Self {
            win,
            web,
            ready: false,
            previous_render: Default::default(),
            fade: None,
        }
    }
    pub fn render(&self, html: String, page: &str) {
        if !self.ready {
            return;
        }
        let args = serde_json::json!([
            html,
            page,
            platform::choice("theme", "system"),
            platform::choice("accent", "system")
        ]);
        let script = format!("render(...{args})");
        if *self.previous_render.borrow() != script {
            self.js(&script);
            self.previous_render.replace(script);
        }
    }
    pub fn js(&self, code: &str) {
        unsafe {
            self.web
                .evaluateJavaScript_completionHandler(&s(code), None)
        }
    }
    pub fn show(&self, mtm: MainThreadMarker) {
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        self.win.makeKeyAndOrderFront(None);
    }
    pub fn fade_out(&mut self) {
        if self.win.isVisible() && !self.fade.as_ref().is_some_and(|f| f.target == 0.) {
            self.start_fade(0.);
        }
    }

    fn start_fade(&mut self, target: f64) {
        let ms = if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            100
        } else if target == 0. {
            180
        } else {
            160
        };
        self.fade = Some(Fade {
            start: Instant::now(),
            from: self.win.alphaValue(),
            target,
            duration: Duration::from_millis(ms),
        });
    }

    pub fn animating(&self) -> bool {
        self.fade.is_some()
    }

    pub fn animate(&mut self) {
        let Some(fade) = &self.fade else { return };
        let t = (fade.start.elapsed().as_secs_f64() / fade.duration.as_secs_f64()).min(1.);
        self.win
            .setAlphaValue(fade.from + (fade.target - fade.from) * t);
        if t >= 1. {
            if fade.target == 0. {
                self.win.orderOut(None);
            }
            self.fade = None;
        }
    }

    pub fn place(&mut self, width: f64, height: f64, mtm: MainThreadMarker) {
        let visible = self.win.isVisible();
        let screen = if visible {
            self.win.screen()
        } else {
            let mouse = NSEvent::mouseLocation();
            NSScreen::screens(mtm).iter().find(|screen| {
                let r = screen.frame();
                mouse.x >= r.origin.x
                    && mouse.x < r.origin.x + r.size.width
                    && mouse.y >= r.origin.y
                    && mouse.y < r.origin.y + r.size.height
            })
        }
        .or_else(|| NSScreen::mainScreen(mtm));
        let Some(screen) = screen else { return };
        let v = screen.visibleFrame();
        let y = if platform::choice("overlayPlacement", "bottom") == "top" {
            v.origin.y + v.size.height - height - 24.
        } else {
            v.origin.y + 24.
        };
        let frame = rect(v.origin.x + (v.size.width - width) / 2., y, width, height);
        if let Some(layer) = self.web.layer() {
            layer.setCornerRadius(if height > 40. { 14. } else { 20. });
        }
        if self.win.frame() != frame {
            self.win.setFrame_display_animate(
                frame,
                true,
                visible && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
            )
        }
        if !visible {
            self.win.setAlphaValue(0.);
            self.win.orderFrontRegardless();
            self.start_fade(1.);
        } else if self.fade.as_ref().is_some_and(|f| f.target == 0.) {
            self.start_fade(1.);
        }
    }
}
