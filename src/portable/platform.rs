//! Desktop services used by the shared dictation controller on Windows and Linux.
use crate::{auth, native};
use serde_json::{Map, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

#[path = "platform/audio.rs"]
mod audio;
pub use audio::{AudioFile, Recording};

pub fn data_dir() -> PathBuf {
    auth::support_dir().join("Bolo")
}
pub fn private_dir(path: &Path) -> io::Result<()> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    dir.recursive(true).create(path)
}
fn preferences() -> &'static Mutex<Map<String, Value>> {
    static STORE: OnceLock<Mutex<Map<String, Value>>> = OnceLock::new();
    STORE.get_or_init(|| {
        Mutex::new(
            fs::read(data_dir().join("settings.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default(),
        )
    })
}
fn store(key: &str, value: Value) {
    let mut prefs = preferences().lock().unwrap();
    prefs.insert(key.into(), value);
    let save = || -> io::Result<()> {
        let dir = data_dir();
        private_dir(&dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut tmp, &*prefs)?;
        tmp.as_file().sync_all()?;
        tmp.persist(dir.join("settings.json"))?;
        Ok(())
    };
    if let Err(e) = save() {
        eprintln!("Could not save settings: {e}");
    }
}
pub fn pref(key: &str, default: bool) -> bool {
    preferences()
        .lock()
        .unwrap()
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}
pub fn set_pref(key: &str, v: bool) {
    store(key, v.into())
}
pub fn choice(key: &str, default: &str) -> String {
    preferences()
        .lock()
        .unwrap()
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .into()
}
pub fn set_choice(key: &str, v: &str) {
    store(key, v.into())
}
/// The language the user prefers, such as `en-GB` or `en_GB.UTF-8`.
pub fn locale() -> String {
    native::locale()
}
pub fn version() -> String {
    include_str!("../../VERSION").trim().into()
}
pub fn fonts() -> Value {
    serde_json::json!({
        "FTRegolaNeue-Regular": include_bytes!("../../resources/Fonts/FTRegolaNeue-Regular.otf").starts_with(b"OTTO"),
        "FTRegolaNeue-Medium": include_bytes!("../../resources/Fonts/FTRegolaNeue-Medium.otf").starts_with(b"OTTO"),
        "FTRegolaNeue-Semibold": include_bytes!("../../resources/Fonts/FTRegolaNeue-Semibold.otf").starts_with(b"OTTO"),
    })
}
pub fn mic() -> &'static str {
    use cpal::traits::{DeviceTrait, HostTrait};
    if cpal::default_host()
        .default_input_device()
        .and_then(|d| d.default_input_config().ok())
        .is_some()
    {
        "authorized"
    } else {
        "unavailable"
    }
}
pub fn request_mic() {
    native::microphone_settings();
}
pub fn accessibility() -> bool {
    native::can_paste()
}
pub fn cue(name: &str) {
    native::cue(name)
}
pub fn open(url: &str) -> bool {
    native::open(url)
}
pub fn login_enabled() -> bool {
    native::login_enabled()
}
