//! Turns a recording into text, on this computer or with ChatGPT.
use crate::{
    auth::{self, Cancel, Credentials},
    local,
    models::{Problem, Selection},
    platform::{choice, pref, set_choice},
    transcript,
};
use curl::easy::{Easy, List};
use std::{fmt, fs, io::Read, path::Path, sync::atomic::Ordering, time::Duration};

#[derive(Debug, PartialEq)]
pub enum Failure {
    InvalidAudio,
    TooLarge,
    NoSpeech,
    Response,
    Service(u32),
    Network,
    Auth(String),
    Cancelled,
    /// Speech was heard, but no words came out.
    Unrecognized,
    /// Local models read uncompressed WAV files only.
    NotWav,
    NoModel,
    Model(Problem),
}
/// What turns speech into text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    Local,
    ChatGpt,
}
impl Engine {
    /// The user's choice. Before there is one, people who already set up Bolo keep ChatGPT.
    pub fn current() -> Self {
        match choice("engine", "").as_str() {
            "local" => Self::Local,
            "chatgpt" => Self::ChatGpt,
            _ if pref("onboardingCompleted", false) => Self::ChatGpt,
            _ => Self::Local,
        }
    }
    pub fn save(self) {
        set_choice(
            "engine",
            match self {
                Self::Local => "local",
                Self::ChatGpt => "chatgpt",
            },
        )
    }
}
#[derive(Debug, PartialEq)]
pub struct Transcript {
    pub text: String,
    /// Some speech in the recording has no words in the text.
    pub incomplete: bool,
}
/// The recognizer for one recording, fixed when the recording is handed over.
#[derive(Clone, Copy)]
pub enum Recognizer {
    Local(Option<Selection>),
    ChatGpt,
}
impl Recognizer {
    pub fn current() -> Self {
        match Engine::current() {
            Engine::Local => Self::Local(Selection::parse(&choice("localModel", ""))),
            Engine::ChatGpt => Self::ChatGpt,
        }
    }
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidAudio => "Choose a WAV, M4A, MP3, MP4, WebM, Ogg, or FLAC audio file.",
            Self::TooLarge => "This app accepts recordings smaller than 20 MB.",
            Self::NoSpeech => "No speech was found. Try another recording.",
            Self::Response => "ChatGPT returned an unreadable transcript.",
            Self::Service(401) => "Your ChatGPT sign-in expired. Run: codex login",
            Self::Service(403) => "ChatGPT denied this dictation request for your account.",
            Self::Service(429) => "ChatGPT reached a request limit. Try again later.",
            Self::Service(code) => {
                return write!(
                    f,
                    "ChatGPT could not transcribe this recording (HTTP {code})."
                );
            }
            Self::Network => "ChatGPT could not be reached. Check your network, then select Retry.",
            Self::Auth(s) => s,
            Self::Cancelled => "Recording was cancelled.",
            Self::Unrecognized => {
                "Speech was heard but not recognized. Check the language, then try again."
            }
            Self::NotWav => {
                "Local speech models read WAV files. Convert the recording, or use ChatGPT."
            }
            Self::NoModel => "Download a speech model in Settings first.",
            Self::Model(problem) => return problem.fmt(f),
        })
    }
}
impl From<curl::Error> for Failure {
    fn from(_: curl::Error) -> Self {
        Self::Network
    }
}
struct Upload {
    boundary: String,
    body: Vec<u8>,
}
impl Upload {
    fn from_file(path: &Path, lang: Option<&str>) -> Result<Self, Failure> {
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mime = match extension.as_str() {
            "wav" => "audio/wav",
            "m4a" | "mp4" => "audio/mp4",
            "mp3" => "audio/mpeg",
            "webm" => "audio/webm",
            "ogg" => "audio/ogg",
            "flac" => "audio/flac",
            _ => return Err(Failure::InvalidAudio),
        };
        let file = fs::File::open(path).map_err(|_| Failure::InvalidAudio)?;
        let meta = file.metadata().map_err(|_| Failure::InvalidAudio)?;
        if !meta.is_file() || meta.len() == 0 {
            return Err(Failure::InvalidAudio);
        }
        const LIMIT: u64 = 20_000_000;
        if meta.len() >= LIMIT {
            return Err(Failure::TooLarge);
        }
        let boundary = format!("----codex-dictation-{}", uuid::Uuid::new_v4());
        let mut body=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"dictation.{extension}\"\r\nContent-Type: {mime}\r\n\r\n").into_bytes();
        let count = file
            .take(LIMIT)
            .read_to_end(&mut body)
            .map_err(|_| Failure::InvalidAudio)? as u64;
        if count == 0 {
            return Err(Failure::InvalidAudio);
        }
        if count >= LIMIT {
            return Err(Failure::TooLarge);
        }
        if let Some(lang) = lang.filter(|l| !l.is_empty()) {
            body.extend(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{lang}").bytes());
        }
        body.extend(format!("\r\n--{boundary}--\r\n").bytes());
        Ok(Self { body, boundary })
    }
    fn request(&self, url: &str, creds: &Credentials, cancel: &Cancel) -> Result<String, Failure> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        let mut http = Easy::new();
        http.url(url)?;
        http.post(true)?;
        http.follow_location(false)?;
        http.timeout(Duration::from_secs(110))?;
        http.connect_timeout(Duration::from_secs(90))?;
        http.useragent("Bolo")?;
        http.progress(true)?;
        let mut headers = List::new();
        for value in [&creds.token, &creds.account] {
            if value.chars().any(char::is_control) {
                return Err(Failure::Auth(auth::UNREADABLE.into()));
            }
        }
        headers.append(&format!("Authorization: Bearer {}", creds.token))?;
        headers.append(&format!("ChatGPT-Account-Id: {}", creds.account))?;
        headers.append("originator: codex_dictation")?;
        headers.append(&format!(
            "Content-Type: multipart/form-data; boundary={}",
            self.boundary
        ))?;
        http.http_headers(headers)?;
        http.post_fields_copy(&self.body)?;
        let mut data = Vec::new();
        {
            let mut transfer = http.transfer();
            transfer.progress_function(|_, _, _, _| !cancel.load(Ordering::Relaxed))?;
            transfer.write_function(|chunk| {
                data.extend_from_slice(chunk);
                Ok(chunk.len())
            })?;
            let result = transfer.perform();
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            result?;
        }
        match http.response_code()? {
            200 => {}
            status => return Err(Failure::Service(status)),
        }
        let response: serde_json::Value =
            serde_json::from_slice(&data).map_err(|_| Failure::Response)?;
        let text = transcript::clean(response["text"].as_str().ok_or(Failure::Response)?);
        if text.trim().is_empty() {
            return Err(Failure::NoSpeech);
        }
        Ok(text)
    }
}
/// Audio only leaves this computer with [`Recognizer::ChatGpt`]. A local failure never falls back to it.
pub fn transcribe(
    path: &Path,
    recognizer: Recognizer,
    cancel: &Cancel,
) -> Result<Transcript, Failure> {
    match recognizer {
        Recognizer::Local(None) => Err(Failure::NoModel),
        Recognizer::Local(Some(selection)) => local::transcribe(path, selection, cancel),
        Recognizer::ChatGpt => chatgpt(path, cancel).map(|text| Transcript {
            text,
            incomplete: false,
        }),
    }
}
fn chatgpt(path: &Path, cancel: &Cancel) -> Result<String, Failure> {
    let upload = Upload::from_file(path, None)?;
    let mut creds = Credentials::load().map_err(Failure::Auth)?;
    if creds.needs_refresh() {
        creds = auth::refresh(cancel).map_err(Failure::Auth)?
    }
    let request = |creds: &Credentials| {
        upload.request("https://chatgpt.com/backend-api/transcribe", creds, cancel)
    };
    match request(&creds) {
        Err(Failure::Service(401)) if !cancel.load(Ordering::Relaxed) => {
            request(&auth::refresh(cancel).map_err(Failure::Auth)?)
        }
        result => result,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };
    #[test]
    fn private_request_and_response() {
        for (code, json, expected) in [
            (
                200,
                r#"{"text":"Uh, a command."}"#,
                Ok("A command.".to_owned()),
            ),
            (403, "private", Err(Failure::Service(403))),
            (200, r#"{"text":"   "}"#, Err(Failure::NoSpeech)),
            (200, "bad json", Err(Failure::Response)),
            (200, r#"{"text":null}"#, Err(Failure::Response)),
            (200, r#"{"text":"Um…"}"#, Err(Failure::NoSpeech)),
            (302, "", Err(Failure::Service(302))),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("test.wav");
            std::fs::write(&path, [0, 255, 2]).unwrap();
            let body = Upload::from_file(&path, Some("en")).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/transcribe", listener.local_addr().unwrap());
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut r = BufReader::new(&stream);
                let mut headers = String::new();
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    headers.push_str(&line);
                }
                assert!(headers.contains("Authorization: Bearer test"));
                assert!(headers.contains("ChatGPT-Account-Id: account"));
                let len = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("Content-Length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                let mut bytes = vec![0; len];
                r.read_exact(&mut bytes).unwrap();
                assert!(bytes.windows(3).any(|w| w == [0, 255, 2]));
                assert!(String::from_utf8_lossy(&bytes).contains("name=\"language\"\r\n\r\nen"));
                write!(stream,"HTTP/1.1 {code} result\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",json.len()).unwrap();
            });
            assert_eq!(
                body.request(
                    &url,
                    &Credentials {
                        token: "test".into(),
                        account: "account".into()
                    },
                    &Cancel::default()
                ),
                expected
            );
            server.join().unwrap();
        }
    }
}
