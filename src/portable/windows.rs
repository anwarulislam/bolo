use super::{Event, Kind};
use bolo::platform::choice;
use std::{borrow::Cow, error::Error};
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Window, WindowBuilder},
};
use wry::{
    WebView, WebViewBuilder,
    http::{Request, Response},
};
const LOCAL: &str = "bolo://localhost/window.html";
fn own_page(url: &str) -> bool {
    matches!(
        url,
        LOCAL | "http://bolo.localhost/window.html" | "https://bolo.localhost/window.html"
    )
}
fn resource(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path();
    let (mime, data): (&str, Cow<'static, [u8]>) = match path {
        "/window.html" => (
            "text/html; charset=utf-8",
            Cow::Borrowed(include_bytes!("../../resources/window.html")),
        ),
        "/window.css" => (
            "text/css",
            Cow::Owned(
                format!(
                    "{}\n{}",
                    include_str!("../../resources/window.css"),
                    include_str!("desktop.css")
                )
                .into_bytes(),
            ),
        ),
        "/inkwave.svg" => (
            "image/svg+xml",
            Cow::Borrowed(include_bytes!("../../resources/inkwave.svg")),
        ),
        "/sculpture.js" => (
            "text/javascript",
            Cow::Borrowed(include_bytes!("../../resources/sculpture.js")),
        ),
        "/window.js" => (
            "text/javascript",
            Cow::Owned(
                format!(
                    "{}\n{}",
                    include_str!("desktop.js"),
                    include_str!("../../resources/window.js")
                        .replace("window.webkit.messageHandlers.bolo", "window.ipc")
                )
                .into_bytes(),
            ),
        ),
        "/Fonts/FTRegolaNeue-Regular.otf" => (
            "font/otf",
            Cow::Borrowed(include_bytes!(
                "../../resources/Fonts/FTRegolaNeue-Regular.otf"
            )),
        ),
        "/Fonts/FTRegolaNeue-Medium.otf" => (
            "font/otf",
            Cow::Borrowed(include_bytes!(
                "../../resources/Fonts/FTRegolaNeue-Medium.otf"
            )),
        ),
        "/Fonts/FTRegolaNeue-Semibold.otf" => (
            "font/otf",
            Cow::Borrowed(include_bytes!(
                "../../resources/Fonts/FTRegolaNeue-Semibold.otf"
            )),
        ),
        _ => {
            return Response::builder()
                .status(404)
                .body(Cow::Borrowed(&[][..]))
                .unwrap();
        }
    };
    Response::builder()
        .header("Content-Type", mime)
        .header("X-Content-Type-Options", "nosniff")
        .body(data)
        .unwrap()
}
pub struct Surface {
    web: WebView,
    pub window: Window,
    pub ready: bool,
    previous: String,
}
impl Surface {
    pub fn new(
        kind: Kind,
        event_loop: &EventLoopWindowTarget<Event>,
        proxy: EventLoopProxy<Event>,
    ) -> Result<Self, Box<dyn Error>> {
        let overlay = kind == Kind::Overlay;
        let (name, w, h, min_w, min_h) = match kind {
            Kind::Setup => ("Set Up Bolo", 864., 572., 600., 480.),
            Kind::Settings => ("Bolo Settings", 820., 600., 720., 540.),
            Kind::Overlay => ("Bolo", 180., 40., 1., 1.),
        };
        let icon = tao::window::Icon::from_rgba(
            include_bytes!("../../packaging/bolo-32.rgba").to_vec(),
            32,
            32,
        )?;
        let builder = WindowBuilder::new()
            .with_title(name)
            .with_window_icon(Some(icon))
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(min_w, min_h))
            .with_visible(false)
            .with_focused(!overlay)
            .with_focusable(!overlay)
            .with_resizable(!overlay)
            .with_always_on_top(overlay)
            .with_decorations(!overlay)
            .with_transparent(overlay);
        #[cfg(target_os = "linux")]
        use tao::platform::unix::WindowBuilderExtUnix;
        #[cfg(windows)]
        use tao::platform::windows::WindowBuilderExtWindows;
        let window = builder.with_skip_taskbar(overlay).build(event_loop)?;
        let id = window.id();
        #[cfg(windows)]
        let mut context = wry::WebContext::new(Some(bolo::platform::data_dir().join("WebView2")));
        #[cfg(windows)]
        let webview = WebViewBuilder::new_with_web_context(&mut context);
        #[cfg(target_os = "linux")]
        let webview = WebViewBuilder::new();
        let builder = webview
            .with_incognito(true)
            .with_custom_protocol("bolo".into(), |_, r| resource(r))
            .with_navigation_handler(|u| own_page(&u))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_focused(!overlay)
            .with_transparent(overlay)
            .with_ipc_handler(move |message| {
                let action = message.body();
                if action.len() <= 200 {
                    let _ = proxy.send_event(Event::Action(id, action.clone()));
                }
            })
            .with_url(LOCAL);
        #[cfg(windows)]
        let web = builder.build(&window)?;
        #[cfg(target_os = "linux")]
        let web = {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            builder.build_gtk(
                window
                    .default_vbox()
                    .ok_or("Missing GTK window container")?,
            )?
        };
        if !overlay {
            window.set_visible(true);
            window.set_focus();
        }
        Ok(Self {
            window,
            web,
            ready: false,
            previous: String::new(),
        })
    }
    pub fn eval(&self, script: &str) {
        if self.ready {
            let _ = self.web.evaluate_script(script);
        }
    }
    pub fn render(&mut self, html: String, page: &str) {
        if !self.ready {
            return;
        }
        let args = serde_json::json!([
            html,
            page,
            choice("theme", "system"),
            choice("accent", "system")
        ]);
        let script = format!("render(...{args})");
        if self.previous != script {
            self.eval(&script);
            self.previous = script;
        }
    }
    pub fn place(&self, w: f64, h: f64) {
        if !self.ready {
            return;
        }
        self.window.set_inner_size(LogicalSize::new(w, h));
        if let Some(m) = self
            .window
            .current_monitor()
            .or_else(|| self.window.primary_monitor())
        {
            let pos = m.position();
            let size = m.size();
            let scale = m.scale_factor();
            let x = pos.x + (size.width as i32 - (w * scale) as i32) / 2;
            let y = if choice("overlayPlacement", "bottom") == "top" {
                pos.y + (32. * scale) as i32
            } else {
                pos.y + size.height as i32 - ((h + 64.) * scale) as i32
            };
            self.window.set_outer_position(PhysicalPosition::new(x, y));
        }
        self.window.set_visible(true);
    }
}
