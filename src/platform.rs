//! Services provided by macOS. No microphone or Accessibility prompts during diagnostics.
use block2::RcBlock;
use objc2::{
    AnyThread,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_app_kit::{NSFont, NSRunningApplication, NSWorkspace};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_avf_audio::*;
use objc2_foundation::{
    NSBundle, NSDictionary, NSLocale, NSNumber, NSString, NSURL, NSUserDefaults,
};
use std::os::unix::fs::PermissionsExt;
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    ptr,
};
pub fn s(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}
pub fn pref(key: &str, default: bool) -> bool {
    let d = NSUserDefaults::standardUserDefaults();
    if d.objectForKey(&s(key)).is_none() {
        default
    } else {
        d.boolForKey(&s(key))
    }
}
pub fn set_pref(key: &str, value: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(value, &s(key));
}
pub fn choice(key: &str, default: &str) -> String {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&s(key))
        .map_or_else(|| default.into(), |v| v.to_string())
}
pub fn set_choice(key: &str, v: &str) {
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&s(v)), &s(key));
    }
}
/// The language the user prefers, such as `en-GB`.
pub fn locale() -> String {
    NSLocale::preferredLanguages()
        .firstObject()
        .map_or_else(String::new, |l| l.to_string())
}
pub fn mic() -> &'static str {
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeAudio.unwrap()) } {
        AVAuthorizationStatus::Authorized => "authorized",
        AVAuthorizationStatus::Denied => "denied",
        AVAuthorizationStatus::Restricted => "restricted",
        AVAuthorizationStatus::NotDetermined => "notDetermined",
        _ => "unknown",
    }
}
pub fn request_mic() {
    let done = RcBlock::new(|_: Bool| {});
    unsafe {
        AVCaptureDevice::requestAccessForMediaType_completionHandler(
            AVMediaTypeAudio.unwrap(),
            &done,
        )
    }
}
pub fn open(url: &str) {
    if let Some(url) = NSURL::URLWithString(&s(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
    fn AXUIElementSetMessagingTimeout(app: *const c_void, t: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        app: *const c_void,
        name: *const NSString,
        value: *mut *const c_void,
    ) -> i32;
    static kAXTrustedCheckOptionPrompt: *const NSString;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(item: *const c_void);
    fn CFEqual(a: *const c_void, b: *const c_void) -> u8;
}
pub(crate) struct OwnedCf(pub(crate) *const c_void);
impl Drop for OwnedCf {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
impl OwnedCf {
    pub(crate) fn from_raw(raw: *const c_void) -> Option<Self> {
        (!raw.is_null()).then(|| Self(raw))
    }
    pub(crate) fn same(&self, other: &Self) -> bool {
        unsafe { CFEqual(self.0, other.0) != 0 }
    }
    pub(crate) fn app(pid: i32) -> Option<Self> {
        Self::from_raw(unsafe { AXUIElementCreateApplication(pid) })
    }
    pub(crate) fn attribute(&self, name: &str) -> (i32, Option<Self>) {
        let mut v = ptr::null();
        let status = unsafe { AXUIElementCopyAttributeValue(self.0, &*s(name), &mut v) };
        (status, Self::from_raw(v))
    }
}
pub fn accessibility() -> bool {
    if let Some(finder) =
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&s("com.apple.finder"))
            .firstObject()
        && let Some(app) = OwnedCf::app(finder.processIdentifier())
    {
        unsafe { AXUIElementSetMessagingTimeout(app.0, 0.2) };
        match app.attribute("AXRole").0 {
            0 => return true,
            -25211 => return false,
            _ => {}
        }
    }
    unsafe { AXIsProcessTrustedWithOptions(ptr::null()) }
}
pub fn prompt_ax() {
    unsafe {
        let options = NSDictionary::from_slices(
            &[&*kAXTrustedCheckOptionPrompt],
            &[&*NSNumber::numberWithBool(true)],
        );
        AXIsProcessTrustedWithOptions((&*options as *const NSDictionary<_, _>).cast());
    }
}
pub struct Recording {
    recorder: Retained<AVAudioRecorder>,
    pub path: PathBuf,
    _dir: tempfile::TempDir,
}
pub struct AudioFile {
    pub path: PathBuf,
    _dir: Option<tempfile::TempDir>,
}
impl AudioFile {
    pub fn supplied(path: PathBuf) -> Self {
        Self { path, _dir: None }
    }
}
impl Recording {
    pub fn start() -> Result<Self, String> {
        let error = "Recording could not start. Check your microphone.";
        let dir = tempfile::Builder::new()
            .prefix("Bolo-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .map_err(|_| error)?;
        let path = dir.path().join("dictation.wav");
        let url = NSURL::from_path(&path, false, None).ok_or(error)?;
        unsafe {
            let keys = [
                AVFormatIDKey.unwrap(),
                AVSampleRateKey.unwrap(),
                AVNumberOfChannelsKey.unwrap(),
                AVLinearPCMBitDepthKey.unwrap(),
                AVLinearPCMIsFloatKey.unwrap(),
                AVLinearPCMIsBigEndianKey.unwrap(),
            ];
            let values = [u32::from_be_bytes(*b"lpcm"), 24000, 1, 16, 0, 0]
                .map(NSNumber::numberWithUnsignedInt);
            let settings = NSDictionary::<NSString, AnyObject>::from_slices(
                &keys,
                &values.each_ref().map(|v| &***v as &AnyObject),
            );
            let recorder = AVAudioRecorder::initWithURL_settings_error(
                AVAudioRecorder::alloc(),
                &url,
                &settings,
            )
            .map_err(|_| error)?;
            recorder.setMeteringEnabled(true);
            if !recorder.prepareToRecord() || !recorder.recordForDuration(300.) {
                return Err(error.into());
            }
            Ok(Self {
                recorder,
                path,
                _dir: dir,
            })
        }
    }
    pub fn meter(&self) -> (f64, f32, bool) {
        unsafe {
            self.recorder.updateMeters();
            (
                self.recorder.currentTime(),
                ((self.recorder.averagePowerForChannel(0) + 50.) / 50.).clamp(0., 1.),
                self.recorder.isRecording(),
            )
        }
    }
    pub fn stop(self) -> AudioFile {
        unsafe { self.recorder.stop() };
        AudioFile {
            path: self.path,
            _dir: Some(self._dir),
        }
    }
}
pub fn font_dir() -> PathBuf {
    let bundle = NSBundle::mainBundle();
    if bundle.bundlePath().to_string().ends_with(".app")
        && let Some(path) = bundle.resourcePath()
    {
        return PathBuf::from(path.to_string()).join("Fonts");
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/Fonts")
}
#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontManagerRegisterFontsForURL(
        url: *const NSURL,
        scope: u32,
        error: *mut *const c_void,
    ) -> bool;
}
pub fn fonts() -> serde_json::Value {
    let mut result = serde_json::Map::new();
    for weight in ["Regular", "Medium", "Semibold"] {
        let name = format!("FTRegolaNeue-{weight}");
        let path = font_dir().join(format!("{name}.otf"));
        if let Some(url) = NSURL::from_path(&path, false, None) {
            unsafe { CTFontManagerRegisterFontsForURL(&*url, 1, ptr::null_mut()) };
        }
        result.insert(
            name.clone(),
            NSFont::fontWithName_size(&s(&name), 16.).is_some().into(),
        );
    }
    result.into()
}
pub fn version() -> String {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&s("CFBundleShortVersionString"))
        .and_then(|v| v.downcast::<NSString>().ok())
        .map_or_else(|| "development".into(), |s| s.to_string())
}
