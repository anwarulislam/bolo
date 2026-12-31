use crate::model::{Connection, Model, Phase};
#[cfg(target_os = "macos")]
use base64::{Engine as _, engine::general_purpose::STANDARD};
#[cfg(target_os = "macos")]
use bolo::platform::s;
use bolo::{
    gestures::Modifier,
    history::Delivery,
    models::{self, PACKS, Pack},
    platform::{choice, pref, version},
    service::Engine,
    shortcut::{self, Shortcut},
};
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSCalendar, NSDate, NSDateFormatter, NSDateFormatterStyle, NSDictionary};
#[cfg(target_os = "macos")]
use std::{cell::RefCell, collections::HashMap};
pub const PAGES: [(&str, &str); 7] = [
    ("Home", "house"),
    ("History", "clock.arrow.circlepath"),
    ("Models", "cpu"),
    ("Shortcut", "command"),
    ("Appearance", "circle.lefthalf.filled"),
    ("Preferences", "slider.horizontal.3"),
    ("Privacy", "hand.raised"),
];
pub const STEPS: [&str; 5] = ["Speech", "Access", "Shortcut", "Try it", "Ready"];
pub const ACCENTS: [(&str, &str, &str); 7] = [
    ("system", "Graphite", "#777"),
    ("blue", "Blue", "#2563eb"),
    ("violet", "Violet", "#7c3aed"),
    ("rose", "Rose", "#e11d48"),
    ("amber", "Amber", "#b45309"),
    ("green", "Green", "#15803d"),
    ("teal", "Teal", "#0f766e"),
];
fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
#[cfg(not(target_os = "macos"))]
#[path = "portable/view_helpers.rs"]
mod portable;
#[cfg(not(target_os = "macos"))]
use portable::symbol;
fn os_text(mac: &'static str, desktop: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        desktop
    }
}
#[cfg(target_os = "macos")]
fn symbol(name: &'static str) -> String {
    thread_local! {
        static ICONS: RefCell<HashMap<&'static str, Option<String>>> = RefCell::default();
    }
    ICONS.with_borrow_mut(|icons| {
        icons.entry(name).or_insert_with(|| {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&s(name), None)?;
            let tiff = image.TIFFRepresentation()?;
            let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)?;
            let data = unsafe {
                bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
            }?;
            Some(format!(
                "<i aria-hidden='true' class='icon' style=\"--symbol:url(data:image/png;base64,{})\"></i>",
                STANDARD.encode(data.to_vec())
            ))
        }).clone().unwrap_or_default()
    })
}
fn button(label: &str, action: &str, style: &str) -> String {
    format!(
        "<button class='{style}' data-action='{}'>{}</button>",
        esc(action),
        esc(label)
    )
}
fn icon_button(label: &str, action: &str, name: &'static str, style: &str) -> String {
    format!(
        "<button class='{style}' title='{label}' aria-label='{label}' data-action='{action}'>{}</button>",
        symbol(name)
    )
}
fn group(title: &str, rows: &str) -> String {
    let title = if title.is_empty() {
        String::new()
    } else {
        format!("<h2>{title}</h2>")
    };
    format!("<section class='section'>{title}<div class='group'>{rows}</div></section>")
}
fn row(title: &str, detail: &str, controls: &str) -> String {
    status_row("", title, detail, controls)
}
fn status_row(icon: &str, title: &str, detail: &str, controls: &str) -> String {
    let note = if detail.is_empty() {
        String::new()
    } else {
        format!("<div class='detail'>{}</div>", esc(detail))
    };
    format!(
        "<div class='row'>{icon}<div><strong>{}</strong>{note}</div><div class='controls'>{controls}</div></div>",
        esc(title)
    )
}
fn disclosure(label: &str, text: &str) -> String {
    format!(
        "<details class='disclosure'><summary>{}</summary><p>{}</p></details>",
        esc(label),
        esc(text)
    )
}
fn toggle(label: &str, key: &str, on: bool) -> String {
    format!(
        "<button class='switch' role='switch' aria-label='{label}' aria-checked='{on}' data-action='{key}'><i></i></button>"
    )
}
fn side_cap(key: Modifier) -> String {
    let (side, label) = shortcut::side_label(key);
    if side.is_empty() {
        format!("<kbd>{label}</kbd>")
    } else {
        format!("<kbd><small>{side}</small>{label}</kbd>")
    }
}
fn caps(key: Shortcut) -> String {
    let keys = match key.pair() {
        Some(pair) => pair.map(side_cap).join(""),
        None => key
            .caps()
            .iter()
            .map(|t| format!("<kbd>{}</kbd>", esc(t)))
            .collect(),
    };
    format!(
        "<span class='caps' aria-label='{}'>{keys}</span>",
        esc(&key.label())
    )
}
fn mark() -> &'static str {
    "<img class='mark' src='inkwave.svg' alt='' draggable='false'>"
}
fn tone(name: &'static str, class: &str) -> String {
    format!("<span class='{class}'>{}</span>", symbol(name))
}
fn header(t: &str, n: &str) -> String {
    let note = if n.is_empty() {
        String::new()
    } else {
        format!("<p class='sub'>{}</p>", esc(n))
    };
    format!("<div><h1>{}</h1>{note}</div>", esc(t))
}
fn instructions(m: &Model) -> String {
    if m.hold_enabled() {
        os_text(
            "Hold Option to speak. Release to transcribe.",
            "Hold Alt to speak. Release to transcribe.",
        )
        .into()
    } else if m.key == Shortcut::Unassigned {
        "Choose a dictation shortcut in Settings.".into()
    } else {
        format!("Press {} to start. Press it again to stop.", m.key.label())
    }
}
fn connection(m: &Model, setup: bool) -> String {
    let check = icon_button("Check sign-in again", "refresh", "arrow.clockwise", "quiet");
    let (title, detail, controls, icon) = match m.connection {
        Connection::Connected => (
            "Connected to ChatGPT",
            "",
            check,
            tone("checkmark.circle.fill", "good"),
        ),
        Connection::Expired => (
            "ChatGPT sign-in expired",
            "It renews on your next dictation.",
            button("Renew now", "renew", ""),
            tone("clock.fill", "warn"),
        ),
        Connection::Login => (
            "Waiting for your browser",
            "Finish signing in to ChatGPT, then come back.",
            button("Cancel", "cancel-auth", ""),
            "<i class='spin'></i>".into(),
        ),
        Connection::Renew => (
            "Renewing ChatGPT sign-in",
            "",
            button("Cancel", "cancel-auth", ""),
            "<i class='spin'></i>".into(),
        ),
        Connection::Missing if !m.cli => (
            "Codex CLI not installed",
            "Install Codex CLI to sign in, then check again.",
            button("Install Codex", "docs", "") + &check,
            tone("exclamationmark.circle.fill", "bad"),
        ),
        Connection::Missing if setup => (
            "ChatGPT account",
            "Sign in through your browser.",
            button("Sign in with ChatGPT", "sign-in", "primary"),
            String::new(),
        ),
        Connection::Missing => (
            "Not signed in to ChatGPT",
            "",
            button("Sign in with ChatGPT", "sign-in", "primary"),
            tone("exclamationmark.circle.fill", "warn"),
        ),
        Connection::Unreadable => (
            "ChatGPT sign-in unreadable",
            "Sign in again to repair it.",
            button("Sign in with ChatGPT", "sign-in", ""),
            tone("exclamationmark.triangle.fill", "bad"),
        ),
    };
    let mut r = status_row(&icon, title, detail, &controls);
    if !m.auth_error.is_empty() {
        r += &row(
            "Sign-in did not finish",
            &m.auth_error,
            &button("Try again", "sign-in", ""),
        )
    }
    r
}
const THIS_COMPUTER: &str = if cfg!(target_os = "macos") {
    "This Mac"
} else {
    "This computer"
};
fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1_000_000))
}
/// Where speech becomes text.
fn engines(m: &Model) -> String {
    let choices = [
        (Engine::Local, "local", THIS_COMPUTER),
        (Engine::ChatGpt, "chatgpt", "ChatGPT"),
    ]
    .map(|(engine, value, label)| {
        format!(
            "<button data-action='engine:{value}' aria-pressed='{}'>{label}</button>",
            m.engine == engine
        )
    })
    .join("");
    row(
        "Transcribe with",
        match m.engine {
            Engine::Local => "Works offline. Your audio is not sent anywhere.",
            Engine::ChatGpt => "Sends your audio to ChatGPT. Needs a sign-in.",
        },
        &format!("<span class='seg'>{choices}</span>"),
    )
}
/// The progress of a download. `progress` in window.js shows it, because a page that is drawn
/// again for each step replaces the button someone is clicking.
pub fn download_note(m: &Model) -> Option<(u64, String)> {
    let d = m.download.as_ref()?;
    let percent = d.progress.percent();
    Some((
        percent,
        format!("{percent}% of {}", megabytes(d.pack.bytes())),
    ))
}
/// Other names people may look for.
const OTHER_NAMES: [(&str, &str); 30] = [
    ("ar", "العربية"),
    ("az", "azeri"),
    ("bn", "bangla বাংলা"),
    ("cs", "čeština"),
    ("de", "deutsch"),
    ("el", "ελληνικά"),
    ("es", "español espanol castellano"),
    ("fa", "farsi dari فارسی"),
    ("fr", "français francais"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("id", "bahasa"),
    ("it", "italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("mr", "मराठी"),
    ("ms", "bahasa melayu"),
    ("my", "myanmar"),
    ("nl", "nederlands flemish"),
    ("or", "oriya"),
    ("pl", "polski"),
    ("pt", "português portugues"),
    ("ru", "русский"),
    ("si", "sinhalese"),
    ("ta", "தமிழ்"),
    ("tr", "türkçe turkce"),
    ("uk", "українська"),
    ("ur", "اردو"),
    ("vi", "tiếng việt"),
    ("zh", "mandarin 中文"),
];
fn pack_row(m: &Model, pack: &Pack) -> String {
    let title = pack.title();
    let id = pack.id;
    let running = m.download.as_ref().is_some_and(|d| d.pack.id == id);
    let used = m.selection.filter(|s| s.pack.id == id);
    // One download runs at a time, and deleting could take a file it relies on.
    let off = if m.download.is_some() {
        " disabled"
    } else {
        ""
    };
    let mut note = format!("<div class='detail'>{}</div>", megabytes(pack.bytes()));
    let controls = if running {
        note = format!(
            "<div class='detail download-text'>Starting…</div><div class='download-bar' role='progressbar' aria-label='Downloading {title}'><i></i></div>"
        );
        button("Cancel", "cancel-download", "")
    } else if m.has_pack(pack) {
        let select = if used.is_some() {
            "<span class='good in-use'>In use</span>".into()
        } else {
            format!("<button data-action='use-model:{id}' aria-label='Use {title}'>Use</button>")
        };
        format!(
            "{select}<button class='quiet' title='Delete' aria-label='Delete {title}' data-action='delete-model:{id}'{off}>{}</button>",
            symbol("trash")
        )
    } else {
        format!(
            "<button data-action='download:{id}' aria-label='Download {title}'{off}>Download</button>"
        )
    };
    // Scripts, dialects and language codes are found too.
    let words = pack
        .langs
        .iter()
        .map(|(code, name)| {
            let base = code.split('-').next();
            let other = OTHER_NAMES.iter().find(|(c, _)| Some(*c) == base);
            format!("{name} {code} {}", other.map_or("", |(_, names)| names))
        })
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let mut html = format!(
        "<div class='row model' data-words='{words}'><div><strong>{title}</strong>{note}</div><div class='controls'>{controls}</div></div>"
    );
    if let Some(s) = used
        && pack.langs.len() > 1
    {
        let languages: String = pack
            .langs
            .iter()
            .map(|(code, name)| {
                format!(
                    "<button data-action='language:{id}/{code}' aria-pressed='{}'>{name}</button>",
                    *code == s.lang
                )
            })
            .collect();
        html += &format!(
            "<div class='row languages'><strong>I speak</strong><span class='chips'>{languages}</span></div>"
        );
    }
    html
}
/// The packs on this computer, then the others, with the system language first.
fn packs(m: &Model) -> String {
    let suggested = models::suggested(&m.locale).map(|p| p.id);
    let list = |installed: bool| {
        let mut list: Vec<_> = PACKS
            .iter()
            .filter(|p| m.has_pack(p) == installed)
            .collect();
        list.sort_by_key(|p| Some(p.id) != suggested);
        list.into_iter().map(|p| pack_row(m, p)).collect::<String>()
    };
    let mut html = String::new();
    if !m.model_error.is_empty() {
        html += &group(
            "",
            &status_row(
                &tone("exclamationmark.triangle.fill", "bad"),
                "The model is not ready",
                &m.model_error,
                "",
            ),
        );
    }
    let installed = list(true);
    if !installed.is_empty() {
        html += &group("Downloaded", &installed);
    }
    html + &format!(
        "<section class='section filtered'><div class='header'><h2>Languages</h2><input type='search' placeholder='Find a language' aria-label='Find a language' autocomplete='off' spellcheck='false'></div><div class='group'>{}<div class='row no-match' hidden><span class='detail'></span></div></div></section>",
        list(false)
    )
}
const MODEL_FILES: &str = "Models come from TelegramMessenger/TinyASR on Hugging Face, and Bolo checks each file after the download. They are kept in the Hugging Face cache in your user folder, where other tools can use them too. Deleting a model here removes it from that cache.";
fn speech_models(m: &Model) -> String {
    let content = match m.engine {
        Engine::Local => packs(m) + &disclosure("Where models are kept", MODEL_FILES),
        Engine::ChatGpt => group("Account", &connection(m, false)),
    };
    group("", &engines(m)) + &content
}
/// The chosen engine in one or two rows.
fn speech_summary(m: &Model) -> String {
    match (m.engine, m.selection) {
        (Engine::ChatGpt, _) => connection(m, false),
        (_, Some(s)) => status_row(
            &tone("checkmark.circle.fill", "good"),
            s.language(),
            os_text("Transcribed on this Mac", "Transcribed on this computer"),
            &button("Change", "page:2", ""),
        ),
        _ => status_row(
            &tone("exclamationmark.circle.fill", "warn"),
            "No speech model",
            "Download one for your language.",
            &button("Choose a model", "page:2", "primary"),
        ),
    }
}
#[cfg(not(target_os = "macos"))]
const PERMISSIONS: &str = "Bolo uses the default microphone during dictation. Automatic paste sends Ctrl+V to the original focused window when your desktop permits it.";
#[cfg(target_os = "macos")]
const PERMISSIONS: &str = "The microphone records only between your two shortcut presses. Accessibility lets the app press ⌘V in the app you were using. It never presses Return. macOS asks you to confirm each permission. This app cannot turn them on for you.";
#[cfg(not(target_os = "macos"))]
fn permissions(m: &Model, _setup: bool) -> String {
    let mic = m.mic == "authorized";
    let mut rows = status_row(
        &tone(
            if mic {
                "checkmark.circle.fill"
            } else {
                "exclamationmark.circle.fill"
            },
            if mic { "good" } else { "warn" },
        ),
        "Microphone",
        if mic {
            "Default input device available"
        } else {
            "Choose a recording device in sound settings."
        },
        &button("Open Settings", "mic-settings", "quiet"),
    );
    let automatic = pref("automaticPaste", true);
    rows += &status_row(
        &symbol("doc.on.clipboard"),
        "Automatic paste",
        if !m.ax {
            "This desktop uses manual paste. Press Ctrl+V after dictation."
        } else if automatic {
            "On"
        } else {
            "Off"
        },
        &button("Preferences", "preferences", "quiet"),
    );
    rows
}
#[cfg(target_os = "macos")]
fn permissions(m: &Model, setup: bool) -> String {
    let (title, detail, action) = match m.mic {
        "authorized" => (
            "Microphone",
            "",
            format!(
                "Allowed {}",
                icon_button(
                    "Check microphone again",
                    "refresh",
                    "arrow.clockwise",
                    "quiet"
                )
            ),
        ),
        "notDetermined" => (
            "Microphone",
            "Required to hear you.",
            button("Allow", "mic", ""),
        ),
        "restricted" => (
            "Microphone restricted",
            "A device policy or Screen Time blocks it. Ask the person who manages this Mac.",
            button("Open Settings", "mic-settings", ""),
        ),
        _ => (
            "Microphone blocked",
            "Turn on Bolo in Privacy & Security > Microphone.",
            button("Open Settings", "mic-settings", ""),
        ),
    };
    let good = m.mic == "authorized";
    let mut output = status_row(
        &tone(
            if good {
                "checkmark.circle.fill"
            } else {
                "exclamationmark.circle.fill"
            },
            if good { "good" } else { "warn" },
        ),
        title,
        detail,
        &action,
    );
    let automatic = pref("automaticPaste", true);
    if m.ax {
        output += &status_row(
            &tone("checkmark.circle.fill", "good"),
            "Accessibility",
            if automatic {
                ""
            } else {
                "Automatic paste is off."
            },
            &if automatic {
                "Allowed".into()
            } else {
                button("Turn on paste", "automaticPaste", "")
            },
        );
    } else if !automatic {
        output += &status_row(
            &symbol("doc.on.clipboard"),
            "Manual paste",
            "Text is copied. You press ⌘V.",
            &button("Use automatic paste", "automaticPaste", ""),
        )
    } else {
        output += &status_row(
            &symbol("circle.dashed"),
            "Accessibility",
            "Optional. Lets the app paste for you.",
            &(button("Allow", "ax", "")
                + &button("Open Settings", "ax-settings", "quiet")
                + &icon_button(
                    "Check Accessibility again",
                    "refresh",
                    "arrow.clockwise",
                    "quiet",
                )),
        );
        if setup {
            output += &button("Skip and use manual paste", "automaticPaste", "quiet")
        }
        output += &format!(
            "<details class='detail'><summary>Already turned on?</summary><p>After an update, macOS can keep an old entry that no longer matches this app. In System Settings, remove Bolo with −, add this app with +, then reopen Bolo.</p>{}</details>",
            button("Show this app", "reveal", "quiet")
        )
    }
    output
}
fn shortcut_recorder(m: &Model) -> String {
    let assigned = m.key != Shortcut::Unassigned;
    let value = if assigned {
        caps(m.key)
    } else {
        "Add hotkey".into()
    };
    let label = if assigned {
        format!("Record new hotkey, currently {}", m.key.label())
    } else {
        "Add hotkey".into()
    };
    let clear = if assigned {
        "<button class='remove-key' data-action='clear-shortcut' aria-label='Remove hotkey' title='Remove hotkey'>×</button>"
    } else {
        ""
    };
    let popup = if m.recording_key {
        let mut keys = m.first_tap.map(side_cap).unwrap_or_default();
        for label in shortcut::modifier_labels(m.capture_mods) {
            keys += &format!("<kbd>{label}</kbd>");
        }
        #[cfg(target_os = "macos")]
        if m.capture_mods & shortcut::FN_FLAG as u32 != 0 {
            keys += &side_cap(Modifier::Function);
        }
        let empty = if keys.is_empty() {
            "<span class='key-prompt'>Press your keys…</span>"
        } else {
            ""
        };
        #[cfg(target_os = "linux")]
        let needs_regular_key = !bolo::native::can_observe_keys();
        #[cfg(not(target_os = "linux"))]
        let needs_regular_key = false;
        let hint = if !m.key_error.is_empty() {
            &m.key_error
        } else if needs_regular_key {
            "Hold a modifier and press a regular key."
        } else {
            "Hold a combination, or tap two modifiers in sequence."
        };
        format!("<div class='recorder-pop' role='dialog' aria-label='Record dictation hotkey' hidden>
            <div class='key-stage'><div class='caps' aria-live='polite'>{keys}{empty}</div><p>{}</p></div>
            <div class='recorder-foot'><span class='command-mark'>{}</span>Toggle dictation
            <button data-action='end-capture'>Close <kbd>Esc</kbd></button></div></div>", esc(hint), mark())
    } else {
        String::new()
    };
    format!(
        "<div class='recorder'><button class='key-field' data-action='capture' aria-label='{}' aria-haspopup='dialog' aria-expanded='false' data-tip='Record new hotkey'>{value}</button>{clear}{popup}</div>",
        esc(&label)
    )
}
fn preset(action: &str, text: &str, label: &str, key: Shortcut) -> String {
    format!(
        "<button class='preset' data-action='{action}' aria-label='{}' title='{}'>{text}{}</button>",
        esc(label),
        esc(label),
        caps(key)
    )
}
fn shortcuts(m: &Model, setup: bool) -> String {
    let mut rows = row(
        "Toggle dictation",
        "Press once to start and again to stop.",
        &shortcut_recorder(m),
    );
    let hold = row(
        "Push to talk",
        os_text(
            "Hold either Option key to speak. Release to transcribe.",
            "Hold either Alt key to speak. Release to transcribe.",
        ),
        &toggle("Push to talk", "pushToTalkEnabled", m.hold_enabled()),
    );
    #[cfg(target_os = "linux")]
    let hold = if bolo::native::wayland() {
        row(
            "Push to talk",
            "This desktop reserves single modifier keys. Use the toggle shortcut to record.",
            "",
        )
    } else {
        hold
    };
    rows += &hold;
    let mut choices = preset(
        "command-space",
        "",
        os_text("Command–Space", "Super–Space"),
        Shortcut::COMMAND_SPACE,
    );
    #[cfg(target_os = "macos")]
    {
        choices += &preset(
            "right-command-twice",
            "",
            "Right Command twice",
            Shortcut::double_tap(Modifier::RightCommand),
        );
        choices += &preset(
            "mac-dictation-shortcut",
            "Default",
            "Default: Fn / Globe twice",
            Shortcut::double_tap(Modifier::Function),
        );
    }
    #[cfg(not(target_os = "macos"))]
    {
        let default = Shortcut::default();
        choices += &preset(
            "default-shortcut",
            "Default",
            &format!("Default: {}", default.label()),
            default,
        );
    }
    let presets = row("Presets", "", &choices);
    let test = match m.test {
        "Listening" => row(
            &format!("Press {}", m.key.label()),
            "Microphone off",
            &button("Cancel", "end-test", ""),
        ),
        "Received" => row(
            "Shortcut received",
            "Nothing was recorded.",
            &button("Done", "end-test", ""),
        ),
        "Unavailable" => row(
            "Cannot test the shortcut",
            &m.key_error,
            &button("Done", "end-test", ""),
        ),
        _ if m.key == Shortcut::Unassigned => {
            row("Test shortcut", "Add a hotkey to test it here.", "")
        }
        _ => row(
            "Test shortcut",
            "Check the shortcut with the microphone off.",
            &button("Test", "test", ""),
        ),
    };
    let mut panel = if setup {
        rows += &test;
        group("", &rows)
            + &format!(
                "<details class='disclosure presets'><summary>Shortcut presets</summary>{}</details>",
                group("", &presets)
            )
    } else {
        group("Dictation controls", &rows) + &group("Shortcut tools", &(test + &presets))
    };
    if !m.recording_key && !m.key_error.is_empty() {
        let controls = if m.key_error.contains("System Settings") {
            button("Keyboard settings", "key-settings", "")
        } else {
            String::new()
        };
        panel += &group(
            "",
            &status_row(
                &tone("exclamationmark.triangle.fill", "bad"),
                "That shortcut cannot be used",
                &m.key_error,
                &controls,
            ),
        );
    }
    #[cfg(not(target_os = "macos"))]
    {
        panel += &disclosure(
            "Shortcut not responding?",
            "Choose a different key combination if another app uses it. On Wayland, approve the shortcut in the desktop dialog or assign Bolo --toggle in keyboard settings.",
        );
    }
    #[cfg(target_os = "macos")]
    {
        panel += &disclosure(
            "Shortcut not responding?",
            "Another app may use the same keys. Check ChatGPT and System Settings > Keyboard > Keyboard Shortcuts, or choose another shortcut. The recorder cannot capture keys macOS keeps, such as Command–Space. Use the preset for those.",
        );
    }
    panel
}
fn segmented(key: &str, default: &str, opts: &[(&str, &str)]) -> String {
    let selected = choice(key, default);
    format!(
        "<span class='seg'>{}</span>",
        opts.iter()
            .map(|(v, t)| format!(
                "<button data-action='{key}:{v}' aria-pressed='{}'>{t}</button>",
                selected == *v
            ))
            .collect::<String>()
    )
}
fn appearance() -> String {
    let theme = choice("theme", "system");
    let themes = [("system", "System"), ("light", "Light"), ("dark", "Dark")]
        .map(|(value, label)| {
            format!(
                "<button class='theme-choice' data-action='theme:{value}' aria-pressed='{}'>
            <span aria-hidden='true' class='theme-art {value}'><i></i><b></b></span>
            <span>{label}</span></button>",
                value == theme
            )
        })
        .join("");
    let current = choice("accent", "system");
    let colors=ACCENTS.map(|(v,label,color)|format!("<button data-action='accent:{v}' class='swatch' style='background:{color}' title='{label}' aria-label='{label}' aria-pressed='{}'></button>",current==v)).join("");
    let accent = row(
        "Accent",
        "",
        &format!("<span class='swatches'>{colors}</span>"),
    );
    let position = row(
        "Bar position",
        "",
        &segmented(
            "overlayPlacement",
            "bottom",
            &[("bottom", "Bottom"), ("top", "Top")],
        ),
    );
    format!("<section class='section'><h2>Theme</h2><div class='themes'>{themes}</div></section>")
        + &group("Color", &accent)
        + &group(
            "Recording bar",
            &format!(
                "<div class='bar-preview' inert aria-hidden='true'>{}{}</div>{position}",
                recording("0:12", false),
                working("Transcribing", false, true)
            ),
        )
}
fn preferences(m: &Model) -> String {
    let mut rows = String::new();
    for (label, key, on, detail) in [
        (
            "Paste automatically",
            "automaticPaste",
            pref("automaticPaste", true),
            if m.ax {
                ""
            } else {
                os_text(
                    "Needs Accessibility. Until then, text is copied.",
                    "Your desktop uses manual paste. Press Ctrl+V after dictation.",
                )
            },
        ),
        (
            "Sound cues",
            "soundCues",
            pref("soundCues", false),
            "Play a sound when recording starts and stops.",
        ),
    ] {
        rows += &row(label, detail, &toggle(label, key, on))
    }
    let mut startup = row(
        "Open at login",
        "Start Bolo when you sign in.",
        &toggle("Open at login", "login", matches!(m.login, 1 | 2)),
    );
    if !m.login_error.is_empty() || m.login == 2 {
        startup += &row(
            if m.login_error.is_empty() {
                "Needs approval in Login Items"
            } else {
                "Login item problem"
            },
            &m.login_error,
            &button("Open Login Items", "login-items", ""),
        )
    }
    group("Dictation", &rows) + &group("Startup", &startup)
}
fn privacy(m: &Model) -> String {
    let mut rows = String::new();
    let local = m.engine == Engine::Local;
    let mut items = vec![
        (
            "waveform",
            "Audio",
            if local {
                os_text(
                    "Transcribed on this Mac. It is not sent anywhere.",
                    "Transcribed on this computer. It is not sent anywhere.",
                )
            } else {
                "Sent to ChatGPT for transcription."
            },
            "",
        ),
        (
            "mic",
            "Recordings",
            os_text(
                "Temporary files on this Mac.",
                "Temporary files on this computer.",
            ),
            "Deleted after a successful transcription or Cancel. A failed recording is kept for Retry until you quit.",
        ),
        (
            "doc.text",
            "Transcripts",
            os_text(
                "Saved on this Mac. Delete any or all in History.",
                "Saved on this computer. Delete any or all in History.",
            ),
            "",
        ),
    ];
    items.push(if local {
        (
            "arrow.down.circle",
            "Speech models",
            "Downloaded from Hugging Face when you ask.",
            "Hugging Face sees which model you download and your network address. Models are kept in the Hugging Face cache in your user folder. Nothing about your dictation is sent.",
        )
    } else {
        (
            "key",
            "Sign-in",
            "Shared with Codex CLI.",
            "Credentials stay in Codex CLI storage. This app makes no copy. To sign out, run “codex logout” in Terminal. This also signs out Codex CLI.",
        )
    });
    for (icon, t, body, extra) in items {
        let heading = format!(
            "<span class='privacy-icon'>{}</span><span class='privacy-copy'><strong>{t}</strong><span>{body}</span></span>",
            symbol(icon)
        );
        if extra.is_empty() {
            rows += &format!(
                "<div class='privacy-item'><div class='privacy-heading'>{heading}</div></div>"
            );
        } else {
            rows += &format!(
                "<details class='privacy-item'><summary class='privacy-heading'>{heading}</summary><p class='privacy-note'>{extra}</p></details>"
            );
        }
    }
    group("Your data", &rows)
        + &format!(
            "<div class='permission-info'>{}{}</div><div class='row'>{}<strong>Bolo</strong><span class='detail'>Version {}</span><div class='controls'>{}</div></div>",
            group("Permissions", &permissions(m, false)),
            disclosure("About these permissions", PERMISSIONS),
            mark(),
            esc(&version()),
            if local {
                String::new()
            } else {
                button("Codex CLI documentation", "docs", "quiet")
            }
        )
}
fn history(m: &Model) -> String {
    let mut html = String::new();
    if !m.history_error.is_empty() {
        html += &row(
            "",
            &m.history_error,
            &button("Try again", "retry-history", ""),
        )
    }
    let Some(h) = &m.history else { return html };
    if h.entries().is_empty() {
        return html
            + &format!(
                "<div class='history-empty'><span>{}</span><h2>No transcripts yet</h2><p class='detail'>Your dictated text will appear here for you to copy or delete.</p></div>",
                symbol("clock.arrow.circlepath")
            );
    }
    let mut last = String::new();
    let mut entries = String::new();
    #[cfg(target_os = "macos")]
    let cal = NSCalendar::currentCalendar();
    #[cfg(target_os = "macos")]
    let formatter = NSDateFormatter::new();
    for entry in h.entries() {
        #[cfg(not(target_os = "macos"))]
        let (day, time) = portable::date_labels(entry.created_at);
        #[cfg(target_os = "macos")]
        let (day, time) = {
            let date = NSDate::dateWithTimeIntervalSinceReferenceDate(entry.created_at);
            let day = if cal.isDateInToday(&date) {
                "Today".into()
            } else if cal.isDateInYesterday(&date) {
                "Yesterday".into()
            } else {
                formatter.setLocalizedDateFormatFromTemplate(&s(
                    if cal.component_fromDate(objc2_foundation::NSCalendarUnit::Year, &date)
                        == cal.component_fromDate(
                            objc2_foundation::NSCalendarUnit::Year,
                            &NSDate::date(),
                        )
                    {
                        "EEEEMMMMd"
                    } else {
                        "yMMMMd"
                    },
                ));
                esc(&formatter.stringFromDate(&date).to_string())
            };
            let time = NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
                &date,
                NSDateFormatterStyle::NoStyle,
                NSDateFormatterStyle::ShortStyle,
            );
            (day, time)
        };
        if day != last && !entries.is_empty() {
            html += &group(&last, &entries);
            entries.clear()
        }
        last = day;
        let app = match &entry.delivery {
            Delivery::Pasted { app_name: Some(n) } if !n.is_empty() => {
                format!(" · Sent to {}", esc(n))
            }
            _ => String::new(),
        };
        let id = entry.id;
        let copy = icon_button(
            "Copy transcript",
            &format!("copy:{id}"),
            "doc.on.doc",
            "quiet",
        );
        let del = icon_button(
            "Delete transcript",
            &format!("delete:{id}"),
            "trash",
            "quiet",
        );
        entries += &format!(
            "<article class='entry' id='h{id}'><div class='meta'><time>{time}{app}</time>{copy}{del}</div><div class='transcript'>{}</div><button class='expand' hidden>Show more</button></article>",
            esc(&entry.text)
        );
    }
    html + &group(&last, &entries)
}
fn meter(live: bool) -> String {
    format!(
        "<span aria-label='Input level' class='meter {}'>{}</span>",
        if live { "live-meter" } else { "" },
        [10, 14, 18, 14, 10]
            .map(|h| format!("<i style='--h:{h}'></i>"))
            .join("")
    )
}
fn recording(time: &str, live: bool) -> String {
    format!(
        "<span class='pill'><i class='rec'></i>{}<span class='timer {}'>{time}</span>{}{}</span>",
        meter(live),
        if live { "live-time" } else { "" },
        icon_button(
            "Cancel dictation",
            if live { "cancel" } else { "" },
            "xmark",
            "round"
        ),
        icon_button(
            "Stop and transcribe",
            if live { "stop" } else { "" },
            "stop.fill",
            "round primary"
        )
    )
}
fn working(label: &str, live: bool, cancel: bool) -> String {
    format!(
        "<span class='pill'><i class='spin'></i><span style='min-width:96px'>{label}</span>{}</span>",
        if cancel {
            icon_button(
                "Cancel dictation",
                if live { "cancel" } else { "" },
                "xmark",
                "round",
            )
        } else {
            String::new()
        }
    )
}
pub fn overlay(m: &Model) -> (String, f64, f64) {
    let (body, w, h) = if m.help {
        (
            format!(
                "<div class='notice'><div class='header'><strong>Copied to clipboard</strong>{}</div><div class='detail'>{}</div></div>",
                icon_button("Dismiss paste help", "dismiss-help", "xmark", "quiet"),
                os_text(
                    "Press ⌘V to paste. Allow Accessibility in System Settings for automatic paste.",
                    "Press Ctrl+V to paste the transcript into your app."
                )
            ),
            320.,
            92.,
        )
    } else {
        match m.phase {
            Phase::Recording => (recording(&clock(m.elapsed), true), 180., 40.),
            Phase::Preparing | Phase::Transcribing | Phase::Pasting => (
                working(&m.overlay, true, m.phase != Phase::Pasting),
                181.,
                40.,
            ),
            _ => {
                let name = if m.overlay == "Pasted" || m.overlay == "Preview ready" {
                    "checkmark.circle.fill"
                } else if m.overlay == "No speech found" {
                    "waveform.slash"
                } else if m.phase == Phase::Failed || m.overlay == "Some speech was missed" {
                    "exclamationmark.circle"
                } else {
                    "doc.on.clipboard"
                };
                (
                    format!(
                        "<span class='pill'>{}{}</span>",
                        symbol(name),
                        esc(&m.overlay)
                    ),
                    52. + m.overlay.chars().count() as f64 * 7.,
                    40.,
                )
            }
        }
    };
    (
        format!("<div class='floating' role='status'>{body}</div>"),
        w,
        h,
    )
}
pub fn clock(t: f64) -> String {
    let n = t as u32;
    format!("{}:{:02}", n / 60, n % 60)
}
pub fn settings(m: &Model, page: usize) -> String {
    let mut nav = String::new();
    for (i, (name, icon)) in PAGES.iter().enumerate() {
        nav += &format!(
            "<button class='{}' data-action='page:{i}' aria-current='{}'>{}{name}</button>",
            if page == i { "selected" } else { "" },
            page == i,
            symbol(icon)
        );
    }
    let intro = [
        "Your dictation setup at a glance.",
        "Review and reuse your recent dictation.",
        "Choose the languages you speak and where speech becomes text.",
        "Choose how you start and stop listening.",
        "Personalize Bolo and the recording bar.",
        "Control what happens during and after dictation.",
        "Manage access and see where your data goes.",
    ][page];
    let mut title = header(PAGES[page].0, intro);
    if page == 1 && m.history.as_ref().is_some_and(|h| !h.entries().is_empty()) {
        title = format!(
            "<div class='header'>{title}{}</div>",
            button("Clear all", "clear", "quiet")
        )
    }
    let content = match page {
        1 => history(m),
        2 => speech_models(m),
        3 => shortcuts(m, false),
        4 => appearance(),
        5 => preferences(m),
        6 => privacy(m),
        _ => {
            let ins = instructions(m);
            let title = if m.ready() {
                "Ready to dictate"
            } else {
                "Finish setting up Bolo"
            };
            let action = if m.ready() {
                button("Change shortcut", "page:3", "")
            } else {
                button("Open setup", "setup", "")
            };
            format!(
                "<div class='home-summary'>{}<div><strong>{title}</strong><p class='detail'>{}</p></div>{action}</div>{}{}{}",
                mark(),
                if m.ready() {
                    esc(&ins)
                } else {
                    "Check your speech model, microphone, and shortcut.".into()
                },
                group("Speech to text", &speech_summary(m)),
                group("Access", &permissions(m, false)),
                disclosure(
                    "How dictation works",
                    &format!(
                        "Click where you want the text. {ins} With automatic paste, the text goes where you clicked. Otherwise it is copied and you press {}.",
                        os_text("⌘V", "Ctrl+V")
                    )
                )
            )
        }
    };
    let locked = m.phase.busy() && !matches!(page, 1 | 4);
    let content = if locked {
        format!(
            "<div class='detail'>Finish the current dictation to change settings.</div><fieldset class='list' disabled>{content}</fieldset>"
        )
    } else {
        content
    };
    format!(
        "<div class='layout'><aside class='side'><div class='brand'>{}Bolo</div><nav>{nav}</nav></aside><main><div class='page'>{title}{content}</div></main></div>",
        mark()
    )
}
fn practice(m: &Model) -> String {
    let r = if !m.practice && m.phase.busy() {
        row(
            "Another dictation is running",
            "",
            &button("Cancel it", "cancel", ""),
        )
    } else if !m.practice && !m.engine_ready() {
        row(
            match m.engine {
                Engine::Local => "Download a speech model first",
                Engine::ChatGpt => "Sign in to ChatGPT first",
            },
            "",
            &button("Go to Speech", "step:0", ""),
        )
    } else if !m.practice && m.mic != "authorized" {
        row(
            "Allow the microphone first",
            "",
            &button("Go to Access", "step:1", ""),
        )
    } else {
        match if m.practice { m.phase } else { Phase::Idle } {
            Phase::Recording => row("Listening", "", &recording(&clock(m.elapsed), true)),
            Phase::Transcribing | Phase::Preparing => {
                row(&m.overlay, "", &button("Cancel", "cancel", ""))
            }
            Phase::Failed => row(
                "Practice did not finish",
                &m.status,
                &(if m.retry_audio.is_some() {
                    button("Retry", "retry", "primary")
                } else {
                    String::new()
                } + &button("Start over", "practice", "quiet")
                    + &if !m.engine_ready() || m.overlay == "Sign in to ChatGPT" {
                        button("Go to Speech", "step:0", "")
                    } else if m.overlay == "Microphone access is off" {
                        button("Microphone settings", "mic-settings", "")
                    } else {
                        String::new()
                    }),
            ),
            _ if m.preview.is_some() && m.retry_audio.is_some() => row(
                "Some speech was missed",
                "Retry, or speak a little closer to the microphone.",
                &(button("Retry", "retry", "primary") + &button("Start over", "practice", "quiet")),
            ),
            _ => row(
                if m.preview.is_some() {
                    "Try another sentence"
                } else {
                    "Ready when you are"
                },
                "Your clipboard does not change.",
                &button(
                    if m.preview.is_some() {
                        "Try again"
                    } else {
                        "Start"
                    },
                    "practice",
                    "primary",
                ),
            ),
        }
    };
    group("", &r)
        + &m.preview.as_ref().map_or_else(String::new, |t| {
            format!("<div class='group preview'>{}</div>", esc(t))
        })
}
pub fn setup(m: &Model, step: usize) -> String {
    let (title, sub, content) = match step {
        1 => (
            "Enable your microphone",
            "Allow microphone access to dictate. Turn on automatic paste if you want text inserted for you.".into(),
            format!(
                "<div>{}{}</div>",
                group("", &permissions(m, true)),
                disclosure("Why these permissions?", PERMISSIONS)
            ),
        ),
        2 => (
            "Choose your shortcut",
            "Pick the keys you’ll use to start and stop dictation.".into(),
            shortcuts(m, true),
        ),
        3 => (
            "Say a few words",
            "Try a sentence out loud. Your transcript will appear here.".into(),
            practice(m),
        ),
        4 => {
            let key_label = m.key.label();
            let mut rows = String::new();
            let speech = match m.engine {
                Engine::Local => (
                    "Speech model",
                    m.selection.map_or("Not downloaded", |s| s.language()),
                    m.engine_ready(),
                    "step:0",
                ),
                Engine::ChatGpt => (
                    "ChatGPT",
                    match m.connection {
                        Connection::Connected => "Connected",
                        Connection::Expired => "Sign-in expired",
                        Connection::Unreadable => "Sign-in unreadable",
                        Connection::Login => "Waiting for browser",
                        Connection::Renew => "Renewing",
                        Connection::Missing if !m.cli => "Codex CLI not installed",
                        Connection::Missing => "Not signed in",
                    },
                    m.engine_ready(),
                    "step:0",
                ),
            };
            for (name, value, ok, action) in [
                speech,
                (
                    "Microphone",
                    match m.mic {
                        "authorized" => "Allowed",
                        "notDetermined" => "Not requested",
                        "restricted" => "Restricted",
                        _ => "Off",
                    },
                    m.mic == "authorized",
                    "step:1",
                ),
                (
                    "Shortcut",
                    if m.hold_enabled() {
                        os_text("Hold Option", "Hold Alt")
                    } else {
                        &key_label
                    },
                    m.shortcut_ready(),
                    "step:2",
                ),
                (
                    if m.ax && pref("automaticPaste", true) {
                        "Automatic paste"
                    } else {
                        "Manual paste"
                    },
                    if m.ax && pref("automaticPaste", true) {
                        "On"
                    } else {
                        os_text(
                            "Optional. Text is copied for ⌘V.",
                            "Optional. Text is copied for Ctrl+V.",
                        )
                    },
                    m.ax && pref("automaticPaste", true),
                    "step:1",
                ),
            ] {
                rows += &status_row(
                    &tone(
                        if ok {
                            "checkmark.circle.fill"
                        } else {
                            "circle.dashed"
                        },
                        if ok { "good" } else { "warn" },
                    ),
                    name,
                    value,
                    &if ok {
                        String::new()
                    } else {
                        button(
                            if name == "Manual paste" {
                                "Set up"
                            } else {
                                "Fix"
                            },
                            action,
                            "",
                        )
                    },
                );
            }
            (
                if m.ready() {
                    "Ready to dictate"
                } else {
                    "Almost ready"
                },
                if m.ready() {
                    instructions(m)
                } else {
                    "Review what’s missing below. You can come back to setup from Settings at any time.".into()
                },
                group("", &rows),
            )
        }
        _ => (
            "Dictate into any app",
            match m.engine {
                Engine::Local => os_text(
                    "Download a small speech model. It works offline, and your audio stays on this Mac.",
                    "Download a small speech model. It works offline, and your audio stays on this computer.",
                ),
                Engine::ChatGpt => {
                    "Connect your ChatGPT account to turn speech into text wherever you type."
                }
            }
            .into(),
            format!(
                "<div>{}{}</div>",
                group("", &engines(m)),
                match m.engine {
                    Engine::Local =>
                        packs(m) + &disclosure("Where models are kept", MODEL_FILES),
                    Engine::ChatGpt =>
                        group("", &connection(m, true))
                            + "<p class='footnote'>Audio is sent to ChatGPT for transcription.</p>"
                            + &disclosure(
                                "Storage and account",
                                os_text(
                                    "Recordings are temporary files. Transcripts are saved on this Mac, and you can remove them in History. Sign-in is shared with Codex CLI, and this app makes no copy of your credentials.",
                                    "Recordings are temporary files. Transcripts are saved on this computer, and you can remove them in History. Sign-in is shared with Codex CLI."
                                )
                            ),
                }
            ),
        ),
    };
    let pending = match step {
        0 => !m.engine_ready(),
        1 => m.mic != "authorized",
        3 => m.preview.is_none(),
        _ => false,
    };
    let next = if step == 4 {
        if m.ready() { "Done" } else { "Finish later" }
    } else if pending {
        "Skip for now"
    } else {
        "Continue"
    };
    let steps = STEPS.iter().enumerate().map(|(i, label)| {
        let current = if i == step { " aria-current='step'" } else { "" };
        format!("<li><button data-action='step:{i}' aria-label='Step {} of 5, {label}' title='{label}'{current}><span></span></button></li>", i + 1)
    }).collect::<String>();
    let back = if step > 0 {
        button("Back", "back", "quiet")
    } else {
        String::new()
    };
    let next = button(next, "next", if pending { "skip" } else { "primary" });
    format!(
        "<div class='setup' data-step='{step}'>
            <aside class='studio'>
                <div class='studio-brand'>{}Bolo</div>
                <div class='sculpture' aria-hidden='true'><canvas></canvas></div>
                <nav class='journey' aria-label='Setup steps'>
                    <div class='journey-caption'><span>{}</span><span>0{} / 05</span></div>
                    <ol>{steps}</ol>
                </nav>
            </aside>
            <div class='setup-panel'>
                <main><div class='setup-content'>
                    {}<div class='setup-fields'>{content}</div>
                </div></main>
                <footer>{back}{next}</footer>
            </div>
        </div>",
        mark(),
        STEPS[step],
        step + 1,
        header(title, &sub),
    )
}
