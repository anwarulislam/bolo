#[cfg(target_os = "macos")]
use bolo::platform::s;
use bolo::{
    auth::{self, Cancel, Credentials},
    gestures::{HoldAction, Modifier, ModifierChord, ModifierTaps, OptionHold},
    history::{History, HistoryEntry},
    local,
    models::{Hub, PACKS, Pack, Problem, Progress, Selection},
    paste::{self, Session},
    platform::{self, AudioFile, Recording, choice, pref, set_choice},
    service::{self, Engine, Failure, Recognizer, Transcript},
    shortcut::{self, Pair, Registration, Shortcut},
};
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSEvent, NSSound};
#[cfg(target_os = "macos")]
use objc2_service_management::SMAppService;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Idle,
    Preparing,
    Recording,
    Transcribing,
    Pasting,
    Finished,
    Failed,
}
impl Phase {
    pub fn busy(self) -> bool {
        matches!(
            self,
            Self::Preparing | Self::Recording | Self::Transcribing | Self::Pasting
        )
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    Connected,
    Expired,
    Missing,
    Unreadable,
    Login,
    Renew,
}
impl Connection {
    pub fn usable(self) -> bool {
        matches!(self, Self::Connected | Self::Expired)
    }
}
enum Response {
    Text(u64, Result<Transcript, Failure>),
    Auth(u64, Result<(), String>),
    Model(&'static Pack, Result<(), Problem>),
}
/// A model on its way from Hugging Face. There is one at a time.
pub struct Download {
    pub pack: &'static Pack,
    /// The language to use when it is ready.
    lang: &'static str,
    pub progress: Arc<Progress>,
    cancel: Cancel,
}
pub struct Model {
    pub phase: Phase,
    pub status: String,
    pub overlay: String,
    pub hide_at: Option<Instant>,
    pub help: bool,
    pub level: f32,
    pub push_to_talk: bool,
    pub elapsed: f64,
    started: Instant,
    pub last: Option<String>,
    pub practice: bool,
    pub practice_page: bool,
    pub preview: Option<String>,
    pub engine: Engine,
    pub selection: Option<Selection>,
    /// The packs on this computer, in the order of [`PACKS`].
    pub installed: Vec<bool>,
    pub download: Option<Download>,
    pub model_error: String,
    pub locale: String,
    pub connection: Connection,
    pub cli: bool,
    pub mic: &'static str,
    pub ax: bool,
    pub login: isize,
    pub login_error: String,
    pub auth_error: String,
    pub key: Shortcut,
    pub key_error: String,
    pub recording_key: bool,
    pub test: &'static str,
    reg: Registration,
    modifier_chord: ModifierChord,
    pub capture_mods: u32,
    pub first_tap: Option<Modifier>,
    taps: ModifierTaps,
    hold: OptionHold,
    hold_owner: Option<u64>,
    pub history: Option<History>,
    pub history_error: String,
    pub dirty: bool,
    pub trace: bool,
    pub retry_audio: Option<AudioFile>,
    active: Option<AudioFile>,
    recorder: Option<Recording>,
    session: Option<Session>,
    restore: Option<paste::Restore>,
    pending_notice: Option<(String, String, bool)>,
    generation: u64,
    cancel: Cancel,
    auth_generation: u64,
    auth_cancel: Cancel,
    tx: mpsc::Sender<Response>,
    rx: mpsc::Receiver<Response>,
}
const MISSED: &str =
    "Some speech was not recognized. Check the text, or change the model and select Retry.";
fn double_click_interval() -> Duration {
    #[cfg(target_os = "macos")]
    {
        Duration::from_secs_f64(NSEvent::doubleClickInterval())
    }
    #[cfg(not(target_os = "macos"))]
    {
        bolo::native::double_click_interval()
    }
}
impl Model {
    pub fn new() -> Self {
        let mut model = Self::idle(Registration::install(), Shortcut::load());
        if choice("engine", "").is_empty() {
            // Finishing setup must not change what the first start decided.
            if model.engine == Engine::Local
                && History::open(&auth::support_dir()).is_ok_and(|h| !h.entries().is_empty())
            {
                model.engine = Engine::ChatGpt;
            }
            model.engine.save();
        }
        model.key_error = model.reg.set(model.key).err().unwrap_or_default();
        model.load_history();
        model.refresh();
        model
    }
    fn idle(reg: Registration, key: Shortcut) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            phase: Phase::Idle,
            status: "Ready".into(),
            overlay: String::new(),
            hide_at: None,
            help: false,
            level: 0.,
            push_to_talk: pref("pushToTalkEnabled", true),
            elapsed: 0.,
            started: Instant::now(),
            last: None,
            practice: false,
            practice_page: false,
            preview: None,
            engine: Engine::current(),
            selection: None,
            installed: vec![false; PACKS.len()],
            download: None,
            model_error: String::new(),
            locale: platform::locale(),
            connection: Connection::Missing,
            cli: false,
            mic: "unknown",
            ax: false,
            login: 0,
            login_error: String::new(),
            auth_error: String::new(),
            key,
            key_error: String::new(),
            recording_key: false,
            test: "",
            reg,
            modifier_chord: Default::default(),
            capture_mods: 0,
            first_tap: None,
            taps: Default::default(),
            hold: Default::default(),
            hold_owner: None,
            history: None,
            history_error: String::new(),
            dirty: true,
            trace: false,
            retry_audio: None,
            active: None,
            recorder: None,
            session: None,
            restore: None,
            pending_notice: None,
            generation: 0,
            cancel: Default::default(),
            auth_generation: 0,
            auth_cancel: Default::default(),
            tx,
            rx,
        }
    }
    pub fn load_history(&mut self) {
        let result = if let Some(h) = &self.history {
            h.save()
        } else {
            History::open(&auth::support_dir()).map(|h| self.history = Some(h))
        };
        self.history_result(result);
    }
    pub fn history_result(&mut self, r: std::io::Result<()>) {
        self.history_error = if r.is_ok() {
            String::new()
        } else if self.history.is_some() {
            "Changes are not saved yet. Keep Bolo open and try again.".into()
        } else {
            "Could not read history. The saved file was kept. Try again.".into()
        };
        self.dirty = true
    }
    pub fn refresh(&mut self) {
        self.mic = platform::mic();
        self.ax = platform::accessibility();
        let hub = Hub::from_env();
        self.installed = PACKS.iter().map(|p| hub.installed(p)).collect();
        self.selection =
            Selection::parse(&choice("localModel", "")).filter(|s| self.has_pack(s.pack));
        #[cfg(target_os = "macos")]
        {
            self.login = unsafe { SMAppService::mainAppService().status().0 };
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.login = platform::login_enabled() as isize;
        }
        // The Codex session is only read by people who dictate with ChatGPT.
        if self.engine == Engine::ChatGpt
            && !matches!(self.connection, Connection::Login | Connection::Renew)
        {
            self.cli = auth::executable().is_some();
            self.connection = match Credentials::load() {
                Ok(c) if c.needs_refresh() => Connection::Expired,
                Ok(_) => Connection::Connected,
                Err(e) if e == auth::SIGN_IN => Connection::Missing,
                Err(_) => Connection::Unreadable,
            };
        }
        self.dirty = true
    }
    pub fn has_pack(&self, pack: &Pack) -> bool {
        PACKS
            .iter()
            .zip(&self.installed)
            .any(|(p, installed)| *installed && p.id == pack.id)
    }
    /// Whether the chosen engine can turn speech into text now.
    pub fn engine_ready(&self) -> bool {
        match self.engine {
            Engine::Local => self.selection.is_some(),
            Engine::ChatGpt => self.connection.usable(),
        }
    }
    pub fn set_engine(&mut self, engine: Engine) {
        if !self.phase.busy() && self.engine != engine {
            if self.engine == Engine::ChatGpt {
                self.cancel_auth()
            }
            self.engine = engine;
            engine.save();
            self.refresh();
        }
    }
    /// Uses an installed pack with one of its languages.
    pub fn select(&mut self, key: &str) {
        if !self.phase.busy()
            && let Some(selection) = Selection::parse(key)
            && self.has_pack(selection.pack)
        {
            set_choice("localModel", &selection.key());
            self.selection = Some(selection);
            self.dirty = true;
        }
    }
    fn preferred_language(&self, pack: &'static Pack) -> &'static str {
        pack.language_for(&self.locale).unwrap_or(pack.langs[0].0)
    }
    pub fn use_pack(&mut self, id: &str) {
        if let Some(pack) = Pack::find(id) {
            let lang = self.preferred_language(pack);
            self.select(&Selection { pack, lang }.key())
        }
    }
    pub fn download(&mut self, id: &str) {
        let Some(pack) = Pack::find(id).filter(|_| self.download.is_none()) else {
            return;
        };
        self.model_error.clear();
        let download = Download {
            pack,
            lang: self.preferred_language(pack),
            progress: Default::default(),
            cancel: Default::default(),
        };
        let (tx, progress, cancel) = (
            self.tx.clone(),
            download.progress.clone(),
            download.cancel.clone(),
        );
        self.download = Some(download);
        std::thread::spawn(move || {
            let result = Hub::from_env().download(pack, &progress, &cancel);
            let _ = tx.send(Response::Model(pack, result));
        });
        self.dirty = true;
    }
    pub fn cancel_download(&mut self) {
        if let Some(d) = &self.download {
            d.cancel.store(true, Ordering::Relaxed)
        }
    }
    fn downloaded(&mut self, pack: &'static Pack, result: Result<(), Problem>) {
        let Some(download) = self.download.take().filter(|d| d.pack.id == pack.id) else {
            return;
        };
        self.refresh();
        match result {
            Ok(()) if self.selection.is_none() => {
                let lang = download.lang;
                self.select(&Selection { pack, lang }.key());
                if self.selection.is_none() {
                    // A recording is running. The next refresh reads the choice.
                    set_choice("localModel", &Selection { pack, lang }.key());
                }
            }
            Ok(()) | Err(Problem::Cancelled) => {}
            Err(e) => self.model_error = e.to_string(),
        }
    }
    pub fn delete_pack(&mut self, id: &str) {
        // Models share a file for finding speech, which a running download counts on.
        if self.phase.busy() || self.download.is_some() {
            return;
        }
        let Some(pack) = Pack::find(id) else { return };
        self.model_error.clear();
        local::release(pack);
        if let Err(e) = Hub::from_env().delete(pack) {
            self.model_error = e.to_string()
        }
        self.refresh();
        if self.selection.is_none()
            && let Some((next, _)) = PACKS.iter().zip(&self.installed).find(|(_, i)| **i)
        {
            self.use_pack(next.id)
        }
    }
    pub fn ready(&self) -> bool {
        self.engine_ready() && self.mic == "authorized" && self.shortcut_ready()
    }
    pub fn hold_enabled(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            pref("pushToTalkEnabled", true)
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.push_to_talk && bolo::native::can_observe_keys()
        }
    }
    pub fn shortcut_ready(&self) -> bool {
        #[cfg(target_os = "linux")]
        let registered = self.reg.is_ready();
        #[cfg(not(target_os = "linux"))]
        let registered = self.reg.current.is_some();
        self.hold_enabled() || (registered && self.key_error.is_empty())
    }
    pub fn lease(&self) -> bool {
        self.restore.is_some()
    }
    fn state(&mut self, phase: Phase, status: &str, label: &str) {
        self.phase = phase;
        self.status = status.into();
        self.overlay = label.into();
        self.hide_at = None;
        self.help = false;
        self.dirty = true;
        if self.trace {
            let mut row = serde_json::json!({"event":"phase","status":status});
            if phase == Phase::Finished {
                row["delivery"] = status.into()
            }
            if phase == Phase::Failed {
                row["error"] = status.into()
            }
            eprintln!("{row}");
        }
    }
    fn cue(&self, name: &str) {
        #[cfg(not(target_os = "macos"))]
        if pref("soundCues", false) {
            platform::cue(name);
        }
        #[cfg(target_os = "macos")]
        if pref("soundCues", false)
            && let Some(sound) = NSSound::soundNamed(&s(name))
        {
            sound.play();
        }
    }
    fn fail(&mut self, text: &str, label: &str) {
        self.state(Phase::Failed, text, label);
        self.hide_at = Some(
            Instant::now() + Duration::from_secs(if label == "No speech found" { 2 } else { 3 }),
        );
        self.cue("Basso");
    }
    fn finish(&mut self, text: &str, label: &str, help: bool) {
        self.state(Phase::Finished, text, label);
        self.help = help && !pref("manualPasteHelpDismissed", false);
        let ms = if self.help {
            7500
        } else if label == "Pasted" || label == "Preview ready" {
            1600
        } else {
            3000
        };
        self.hide_at = Some(Instant::now() + Duration::from_millis(ms));
    }
    fn new_job(&mut self, practice: bool) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Cancel::default();
        self.generation += 1;
        self.practice = practice;
        if practice {
            self.preview = None
        }
        self.retry_audio = None;
        self.session = (!practice).then(Session::capture);
    }
    pub fn toggle(&mut self) {
        if self.phase == Phase::Recording {
            self.stop()
        } else {
            self.start(self.practice_page)
        }
    }
    pub fn start(&mut self, practice: bool) {
        if self.phase.busy() || self.recording_key {
            return;
        }
        self.practice = practice;
        if practice {
            self.preview = None;
        }
        self.test = "";
        self.refresh();
        if !self.engine_ready() {
            match self.engine {
                Engine::Local => self.fail(
                    "Download a speech model in Settings, then start dictation.",
                    "Download a model first",
                ),
                Engine::ChatGpt => self.fail(
                    "Sign in with ChatGPT in Settings, then start dictation.",
                    "Sign in to ChatGPT",
                ),
            }
            return;
        }
        self.new_job(practice);
        self.state(Phase::Preparing, "Getting ready…", "Starting");
        if self.mic == "notDetermined" {
            platform::request_mic()
        } else {
            self.begin_recording()
        }
    }
    fn begin_recording(&mut self) {
        if platform::mic() != "authorized" {
            self.fail(
                "Microphone access is off. Turn it on in System Settings, then start again.",
                "Microphone access is off",
            );
            self.session = None;
            return;
        }
        match Recording::start() {
            Ok(r) => {
                self.recorder = Some(r);
                self.started = Instant::now();
                self.elapsed = 0.;
                self.level = 0.;
                if let (Engine::Local, Some(selection)) = (self.engine, self.selection) {
                    local::prepare(selection)
                }
                self.state(Phase::Recording, "Listening…", "Listening");
                self.cue("Tink")
            }
            Err(e) => self.fail(&e, "Microphone unavailable"),
        }
    }
    pub fn stop(&mut self) {
        if let Some(rec) = self.recorder.take() {
            let file = rec.stop();
            self.cue("Pop");
            self.upload(file)
        }
    }
    fn upload(&mut self, file: AudioFile) {
        let path = file.path.clone();
        self.active = Some(file);
        self.state(Phase::Transcribing, "Transcribing…", "Transcribing");
        let (id, tx, cancel) = (self.generation, self.tx.clone(), self.cancel.clone());
        let recognizer = Recognizer::current();
        std::thread::spawn(move || {
            let result = service::transcribe(&path, recognizer, &cancel);
            let _ = tx.send(Response::Text(id, result));
        });
    }
    pub fn supplied(&mut self, path: PathBuf, practice: bool) {
        if !self.phase.busy() {
            self.new_job(practice);
            self.upload(AudioFile::supplied(path))
        }
    }
    pub fn retry(&mut self) {
        if !self.phase.busy()
            && let Some(file) = self.retry_audio.take()
        {
            self.new_job(self.practice);
            self.upload(file)
        }
    }
    pub fn cancel(&mut self) {
        if self.phase == Phase::Pasting {
            return;
        }
        self.cancel.store(true, Ordering::Relaxed);
        self.generation += 1;
        self.hold_owner = None;
        self.recorder.take().map(Recording::stop);
        self.active = None;
        self.retry_audio = None;
        self.session = None;
        self.practice = false;
        self.state(Phase::Idle, "Ready", "");
    }
    pub fn leave_practice(&mut self) {
        self.practice_page = false;
        if self.practice {
            self.cancel();
            self.preview = None
        }
    }
    fn receive_text(&mut self, result: Result<Transcript, Failure>) {
        match result {
            Ok(Transcript { text, incomplete }) => {
                let audio = self.active.take();
                if incomplete {
                    self.retry_audio = audio
                }
                self.last = Some(text.clone());
                if self.practice {
                    self.preview = Some(text);
                    if incomplete {
                        self.finish(MISSED, "Some speech was missed", false)
                    } else {
                        self.finish(
                            "Practice text is ready. Your clipboard was not changed.",
                            "Preview ready",
                            false,
                        )
                    }
                } else {
                    self.deliver(text, false);
                    if incomplete {
                        self.warn_missed()
                    }
                }
            }
            Err(e) => {
                let (label, msg, keep) = match &e {
                    Failure::Unrecognized => (
                        "Speech not recognized",
                        "Speech was heard but not recognized. Check the language in Settings, then select Retry."
                            .into(),
                        true,
                    ),
                    Failure::NoModel | Failure::Model(Problem::Missing) => (
                        "Download a model first",
                        "The speech model is missing. Download one in Settings, then select Retry."
                            .into(),
                        true,
                    ),
                    Failure::Model(_) => ("Speech model problem", e.to_string(), true),
                    Failure::NotWav => ("WAV file needed", e.to_string(), true),
                    Failure::NoSpeech => (
                        "No speech found",
                        "No speech found. Try another recording.".into(),
                        false,
                    ),
                    Failure::InvalidAudio => (
                        "Recording unreadable",
                        "The recording could not be read. Record again.".into(),
                        false,
                    ),
                    Failure::TooLarge => (
                        "Recording too long",
                        "This recording is too large to send. Record a shorter one.".into(),
                        false,
                    ),
                    Failure::Auth(_) | Failure::Service(401) => (
                        "Sign in to ChatGPT",
                        "Your ChatGPT sign-in is missing or expired. Sign in, then select Retry."
                            .into(),
                        true,
                    ),
                    Failure::Service(429) => (
                        "Try again in a moment",
                        "ChatGPT reached a request limit. Wait a moment, then select Retry.".into(),
                        true,
                    ),
                    Failure::Network => ("Couldn’t reach ChatGPT", e.to_string(), true),
                    _ => (
                        "Transcription failed",
                        format!("{e} Select Retry to send the audio again."),
                        true,
                    ),
                };
                if keep {
                    self.retry_audio = self.active.take()
                } else {
                    self.active = None
                }
                self.session = None;
                self.fail(&msg, label)
            }
        }
    }
    /// Replaces the delivery notice, which would hide that text is missing.
    fn warn_missed(&mut self) {
        if let Some((msg, label, _)) = &mut self.pending_notice {
            *msg = MISSED.into();
            *label = "Some speech was missed".into();
        } else if !self.help {
            self.finish(MISSED, "Some speech was missed", false)
        } else {
            self.status = MISSED.into()
        }
    }
    fn deliver(&mut self, text: String, repeat: bool) {
        self.state(Phase::Pasting, "Pasting…", "Pasting");
        let Some(session) = self.session.take() else {
            return;
        };
        let result = session.deliver(&text, repeat || pref("automaticPaste", true));
        if !repeat && let Some(h) = self.history.as_mut() {
            let r = h.append(HistoryEntry::new(text, result.delivery));
            self.history_result(r);
        }
        self.restore = result.restore;
        if self.restore.is_some() {
            self.pending_notice = Some((result.message, result.label.into(), result.needs_help));
        } else {
            self.finish(&result.message, result.label, result.needs_help)
        }
    }
    pub fn paste_last(&mut self) {
        if !self.phase.busy()
            && let Some(text) = self.last.clone()
        {
            self.session = Some(Session::capture());
            self.deliver(text, true)
        }
    }
    pub fn copy_last(&mut self) {
        if !self.lease()
            && let Some(text) = &self.last
        {
            #[cfg(target_os = "macos")]
            paste::copy(text);
            #[cfg(not(target_os = "macos"))]
            if !paste::copy(text) {
                self.finish(
                    "Could not copy. Try Copy Last Transcript again.",
                    "Clipboard unavailable",
                    false,
                );
                return;
            }
            if !self.phase.busy() {
                #[cfg(target_os = "macos")]
                self.finish("Copied. Press ⌘V to paste.", "Press ⌘V to paste", false);
                #[cfg(not(target_os = "macos"))]
                self.finish(
                    "Copied. Press Ctrl+V to paste.",
                    "Press Ctrl+V to paste",
                    false,
                );
            }
        }
    }
    pub fn auth(&mut self, login: bool) {
        if matches!(self.connection, Connection::Login | Connection::Renew) {
            return;
        }
        self.auth_error.clear();
        self.auth_generation += 1;
        self.auth_cancel = Cancel::default();
        self.connection = if login {
            Connection::Login
        } else {
            Connection::Renew
        };
        let (id, tx, cancel) = (
            self.auth_generation,
            self.tx.clone(),
            self.auth_cancel.clone(),
        );
        std::thread::spawn(move || {
            let r = if login {
                auth::sign_in(&cancel)
            } else {
                auth::refresh(&cancel).map(|_| ())
            };
            let _ = tx.send(Response::Auth(id, r));
        });
        self.dirty = true
    }
    pub fn cancel_auth(&mut self) {
        self.auth_cancel.store(true, Ordering::Relaxed);
        self.auth_generation += 1;
        self.connection = Connection::Missing;
        self.refresh()
    }
    pub fn save_key(&mut self, key: Shortcut) {
        match self.reg.set(key) {
            Ok(()) => {
                self.key = key;
                key.save();
                self.key_error.clear();
                self.recording_key = false;
                self.test = "";
                self.reset_gestures()
            }
            Err(e) => self.reject_capture_key(e),
        }
        self.dirty = true
    }
    pub fn reject_capture_key(&mut self, error: String) {
        self.modifier_chord.interrupt();
        self.taps = Default::default();
        self.first_tap = None;
        self.key_error = error;
        self.dirty = true;
    }
    pub fn capture_key(&mut self) {
        if !self.phase.busy() {
            self.test = "";
            self.reg.clear();
            self.key_error.clear();
            self.recording_key = true;
            self.reset_gestures();
            self.dirty = true;
        }
    }
    pub fn end_capture(&mut self) {
        if self.recording_key {
            self.recording_key = false;
            self.key_error = self.reg.set(self.key).err().unwrap_or_default();
            self.reset_gestures();
            self.dirty = true;
        }
    }
    pub fn reset_gestures(&mut self) {
        self.hold = Default::default();
        self.modifier_chord = Default::default();
        self.capture_mods = 0;
        self.first_tap = None;
        self.taps = ModifierTaps::new(shortcut::modifiers_down(shortcut::sample().0, None));
    }
    fn press(&mut self) {
        if self.hold_owner.take() == Some(self.generation) {
            self.cancel()
        }
        if matches!(self.test, "Listening" | "Received") {
            self.test = "Received";
            self.dirty = true
        } else {
            self.toggle()
        }
    }
    pub fn modifier_event(&mut self, flags: u64, key: Option<u16>, count: u32, now: Duration) {
        if !self.recording_key && !self.reg.current.is_some_and(Shortcut::uses_modifier_events) {
            return;
        }
        let mods = shortcut::carbon_mods(flags);
        if let Some(mask) = self.modifier_chord.update(mods, count) {
            let chord = Shortcut::Modifiers { mask };
            self.taps = Default::default();
            if self.recording_key {
                self.save_key(chord);
            } else if self.key == chord {
                self.press()
            }
            return;
        }
        if !self.recording_key && self.key.pair().is_none() {
            return;
        }
        let down = shortcut::modifiers_down(flags, key);
        let expected = if self.recording_key {
            None
        } else {
            self.key.pair()
        };
        let interval = double_click_interval();
        if let Some([a, b]) = self.taps.update(down, now, count, interval, expected) {
            if self.recording_key {
                self.save_key(Shortcut::Taps {
                    sequence: Pair {
                        first: a as u16,
                        second: b as u16,
                    },
                })
            } else {
                self.press()
            }
        }
        if self.recording_key {
            let first = self.taps.pending(now, interval);
            #[cfg(target_os = "macos")]
            let mods = mods | (flags & shortcut::FN_FLAG) as u32;
            if self.capture_mods != mods || self.first_tap != first {
                self.capture_mods = mods;
                self.first_tap = first;
                self.dirty = true;
            }
        }
    }
    fn receive_responses(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Response::Text(id, r) if self.generation == id => self.receive_text(r),
                Response::Auth(id, r) if self.auth_generation == id => {
                    self.auth_error = r.err().unwrap_or_default();
                    self.connection = Connection::Missing;
                    self.refresh()
                }
                Response::Model(pack, r) => self.downloaded(pack, r),
                _ => {}
            }
        }
    }
    pub fn tick(&mut self, uptime: Duration, sample_modifier_taps: bool) {
        self.receive_responses();
        if !self.phase.busy() {
            local::release_idle()
        }
        if self
            .restore
            .as_ref()
            .is_some_and(|r| r.deadline <= Instant::now())
        {
            self.restore.take().unwrap().finish();
            if let Some((msg, label, help)) = self.pending_notice.take() {
                self.finish(&msg, &label, help)
            }
        }
        if self.hide_at.is_some_and(|d| d <= Instant::now()) {
            self.hide_at = None;
            if self.help {
                platform::set_pref("manualPasteHelpDismissed", true);
                self.help = false;
            }
            self.dirty = true
        }
        if self.phase == Phase::Preparing && platform::mic() != "notDetermined" {
            self.begin_recording()
        }
        if let Some(rec) = &self.recorder {
            let (time, level, active) = rec.meter();
            if active {
                self.elapsed = time;
                self.level = level
            } else if self.started.elapsed() >= Duration::from_secs(299) {
                self.stop()
            } else {
                self.retry_audio = self.recorder.take().map(Recording::stop);
                self.fail(
                    "The microphone stopped working. Your audio up to this point is kept.",
                    "Microphone stopped",
                )
            }
        }
        let (flags, count, since) = shortcut::sample();
        if sample_modifier_taps {
            self.modifier_event(flags, None, count, uptime);
        }
        if self.recording_key
            && self.first_tap.is_some()
            && self.taps.pending(uptime, double_click_interval()).is_none()
        {
            self.first_tap = None;
            self.dirty = true;
        }
        if self.reg.take_press() {
            self.press()
        }
        #[cfg(target_os = "linux")]
        if let Some(error) = self.reg.take_error() {
            self.key_error = error;
            self.dirty = true;
        }
        if self.push_to_talk && !self.recording_key && self.test.is_empty() {
            match self.hold.update(
                flags & (1 << 19) != 0,
                flags & ((1 << 20) | (1 << 18) | (1 << 17) | (1 << 23)) != 0,
                count,
                uptime,
                since,
            ) {
                Some(HoldAction::Start) if !self.phase.busy() => {
                    self.start(self.practice_page);
                    if matches!(self.phase, Phase::Preparing | Phase::Recording) {
                        self.hold_owner = Some(self.generation)
                    }
                }
                Some(action @ (HoldAction::Finish | HoldAction::Cancel))
                    if self.hold_owner.take() == Some(self.generation) =>
                {
                    if self.phase == Phase::Preparing
                        || (self.phase == Phase::Recording && action == HoldAction::Cancel)
                    {
                        self.cancel()
                    } else if self.phase == Phase::Recording {
                        self.stop()
                    }
                }
                _ => {}
            }
        }
    }
}
impl Drop for Model {
    fn drop(&mut self) {
        self.auth_cancel.store(true, Ordering::Relaxed);
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel_download();
        if let Some(r) = self.restore.take() {
            r.finish()
        }
        if let Some(r) = self.recorder.take() {
            r.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transcript(text: &str, incomplete: bool) -> Transcript {
        Transcript {
            text: text.into(),
            incomplete,
        }
    }

    #[test]
    fn incomplete_text_is_delivered_with_a_warning_and_a_retry() {
        let mut model = Model::idle(Registration::default(), Shortcut::default());
        model.new_job(true);
        model.active = Some(AudioFile::supplied(PathBuf::from("practice.wav")));
        model.receive_text(Ok(transcript("The first half.", true)));
        assert_eq!(model.phase, Phase::Finished);
        assert_eq!(model.preview.as_deref(), Some("The first half."));
        assert_eq!(model.overlay, "Some speech was missed");
        assert!(model.retry_audio.is_some());
    }

    #[test]
    fn local_dictation_needs_a_model_and_no_account() {
        let mut model = Model::idle(Registration::default(), Shortcut::default());
        model.engine = Engine::Local;
        model.connection = Connection::Missing;
        assert!(!model.engine_ready());
        model.selection = Selection::parse("bn/bn");
        assert!(model.engine_ready());
        model.engine = Engine::ChatGpt;
        assert!(!model.engine_ready());
        model.connection = Connection::Expired;
        assert!(model.engine_ready());
    }

    #[test]
    fn progress_does_not_redraw_the_page() {
        // A new page would replace the Cancel button while someone clicks it.
        let mut model = Model::idle(Registration::default(), Shortcut::default());
        model.engine = Engine::Local;
        let progress = Arc::new(Progress::default());
        model.download = Some(Download {
            pack: Pack::find("bn").unwrap(),
            lang: "bn",
            progress: progress.clone(),
            cancel: Default::default(),
        });
        let before = crate::views::setup(&model, 0);
        assert!(before.contains("cancel-download"));
        progress.done.store(10_000_000, Ordering::Relaxed);
        assert_eq!(crate::views::setup(&model, 0), before);
    }

    #[test]
    fn cancelled_practice_ignores_late_results() {
        let mut model = Model::idle(Registration::default(), Shortcut::default());
        model.new_job(true);
        let id = model.generation;
        let cancel = model.cancel.clone();
        model.leave_practice();
        model
            .tx
            .send(Response::Text(id, Ok(transcript("Late result", false))))
            .unwrap();
        model.receive_responses();
        assert!(cancel.load(Ordering::Relaxed));
        assert_eq!(model.phase, Phase::Idle);
        assert!(model.preview.is_none() && model.last.is_none() && !model.lease());
    }

    #[test]
    fn practice_keeps_its_transcript_out_of_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut model = Model::idle(Registration::default(), Shortcut::default());
        model.history = Some(History::open(dir.path()).unwrap());
        model.new_job(true);
        model.receive_text(Ok(transcript("A test transcript.", false)));
        assert_eq!(model.phase, Phase::Finished);
        assert_eq!(model.preview.as_deref(), Some("A test transcript."));
        assert!(model.history.as_ref().unwrap().entries().is_empty());
        assert!(model.session.is_none() && !model.lease());
    }

    #[test]
    fn retry_only_keeps_recoverable_audio() {
        let mut model = Model::idle(Registration::default(), Shortcut::default());
        for (error, retry) in [
            (Failure::NoSpeech, false),
            (Failure::Network, true),
            (Failure::Unrecognized, true),
            (Failure::Model(Problem::Corrupt), true),
        ] {
            model.new_job(true);
            model.active = Some(AudioFile::supplied(PathBuf::from("practice.wav")));
            model.receive_text(Err(error));
            assert_eq!(model.phase, Phase::Failed);
            assert_eq!(model.retry_audio.is_some(), retry);
            assert!(model.practice);
        }
    }

    #[test]
    fn shortcut_test_swallows_repeated_presses() {
        let mut model = Model::idle(Registration::default(), Shortcut::default());
        model.test = "Listening";
        for _ in 0..2 {
            model.press();
            assert_eq!(model.test, "Received");
            assert_eq!(model.phase, Phase::Idle);
            assert!(model.recorder.is_none() && model.session.is_none());
        }
    }
}
