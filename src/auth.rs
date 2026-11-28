//! Reads the session owned by Codex and delegates renewal and browser login to its app server.
use base64::{
    Engine,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub type Cancel = Arc<AtomicBool>;
pub const SIGN_IN: &str = "Sign in with ChatGPT in Codex CLI. Run: codex login";
pub const UNREADABLE: &str = "Codex sign-in data could not be read. Run: codex login";
const RENEW: &str = "Your ChatGPT sign-in could not be renewed. Run: codex login";
const LOGIN: &str = "ChatGPT sign-in did not finish. Select Sign in with ChatGPT to try again.";

pub struct Credentials {
    pub(crate) token: String,
    pub(crate) account: String,
}
impl Credentials {
    fn claims(&self) -> Option<Value> {
        let mut parts = self.token.split('.');
        let (_, payload, _) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(payload)
            .or_else(|_| URL_SAFE.decode(payload))
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    }
    pub fn needs_refresh(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        self.claims()
            .and_then(|v| v["exp"].as_f64())
            .is_some_and(|exp| exp - now < 60.)
    }
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let v: Value = serde_json::from_slice(bytes).map_err(|_| SIGN_IN)?;
        if v["auth_mode"] != "chatgpt" {
            return Err(SIGN_IN.into());
        }
        let field = |name: &str| {
            v["tokens"][name]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| SIGN_IN.to_owned())
        };
        Ok(Self {
            token: field("access_token")?,
            account: field("account_id")?,
        })
    }
    pub fn load() -> Result<Self, String> {
        let dir = env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".codex"));
        let bytes = fs::read(dir.join("auth.json")).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                SIGN_IN
            } else {
                UNREADABLE
            }
        })?;
        Self::decode(&bytes)
    }
}
pub fn home() -> PathBuf {
    std::env::home_dir().expect("user home directory")
}
#[cfg(target_os = "macos")]
pub fn executable() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    [
        PathBuf::from("/opt/homebrew/bin/codex"),
        PathBuf::from("/usr/local/bin/codex"),
        home().join(".local/bin/codex"),
    ]
    .into_iter()
    .chain(
        env::split_paths(&path)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("codex")),
    )
    .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}
#[cfg(not(target_os = "macos"))]
pub fn executable() -> Option<PathBuf> {
    let name = if cfg!(windows) { "codex.exe" } else { "codex" };
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .flat_map(|p| {
            #[cfg(windows)]
            {
                let arch = if cfg!(target_arch = "aarch64") {
                    "aarch64"
                } else {
                    "x86_64"
                };
                let vendor = format!("vendor/{arch}-pc-windows-msvc/codex/codex.exe");
                let npm = p.join("node_modules/@openai");
                let package = if cfg!(target_arch = "aarch64") {
                    "codex-win32-arm64"
                } else {
                    "codex-win32-x64"
                };
                vec![
                    p.join(name),
                    npm.join("codex").join(&vendor),
                    npm.join("codex/node_modules/@openai")
                        .join(package)
                        .join(&vendor),
                    npm.join(package).join(vendor),
                ]
            }
            #[cfg(unix)]
            {
                Some(p.join(name))
            }
        })
        .chain([
            home().join(".local/bin").join(name),
            home().join(".cargo/bin").join(name),
        ])
        .find(|p| {
            #[cfg(unix)]
            {
                fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(windows)]
            {
                p.is_file()
            }
        })
}
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub fn refresh(cancel: &Cancel) -> Result<Credentials, String> {
    run_server(false, cancel)?.ok_or_else(|| RENEW.into())
}
pub fn sign_in(cancel: &Cancel) -> Result<(), String> {
    run_server(true, cancel).map(|_| ())
}
fn run_server(login: bool, cancel: &Cancel) -> Result<Option<Credentials>, String> {
    let executable = executable().ok_or("Install Codex CLI to renew your ChatGPT sign-in.")?;
    exchange(&executable, login, cancel)
}
fn exchange(
    executable: &Path,
    login: bool,
    cancel: &Cancel,
) -> Result<Option<Credentials>, String> {
    let error = if login { LOGIN } else { RENEW };
    let mut command = Command::new(executable);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut server = Server(
        command
            .args(["app-server", "--stdio"])
            .current_dir(home())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| error)?,
    );
    let mut stdin = server.0.stdin.take().unwrap();
    let stdout = server.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(message) = serde_json::from_str::<Value>(&line)
                && tx.send(message).is_err()
            {
                break;
            }
        }
    });
    let mut send = |value: Value| writeln!(stdin, "{value}").map_err(|_| error);
    send(
        json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex_dictation","version":"0.1.0"},"capabilities":{"experimentalApi":true}}}),
    )?;
    let limit = Instant::now() + Duration::from_secs(if login { 600 } else { 30 });
    while Instant::now() < limit && !cancel.load(Ordering::Relaxed) {
        let msg = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(v) => v,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break,
        };
        if !msg["error"].is_null() {
            break;
        }
        match msg["id"].as_u64() {
            Some(1) => {
                send(json!({"method":"initialized"}))?;
                send(if login {
                    json!({"id":2,"method":"account/login/start","params":{"type":"chatgpt"}})
                } else {
                    json!({"id":2,"method":"getAuthStatus","params":{"includeToken":true,"refreshToken":true}})
                })?;
            }
            Some(2) if login => {
                let url = msg["result"]["authUrl"].as_str().ok_or(error)?;
                if !allowed_login_url(url) {
                    break;
                }
                #[cfg(target_os = "macos")]
                let ok = Command::new("/usr/bin/open")
                    .arg(url)
                    .status()
                    .is_ok_and(|s| s.success());
                #[cfg(not(target_os = "macos"))]
                let ok = crate::platform::open(url);
                if !ok {
                    break;
                }
            }
            Some(2) => {
                let result = &msg["result"];
                if result["authMethod"] != "chatgpt" {
                    break;
                }
                let mut creds = Credentials {
                    token: result["authToken"].as_str().ok_or(error)?.into(),
                    account: String::new(),
                };
                let claims = creds.claims().ok_or(error)?;
                creds.account = claims["https://api.openai.com/auth"]["chatgpt_account_id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or(error)?
                    .into();
                return Ok(Some(creds));
            }
            _ if login && msg["method"] == "account/login/completed" => {
                return if msg["params"]["success"] == true {
                    Ok(None)
                } else {
                    Err(error.into())
                };
            }
            _ => {}
        }
    }
    Err(error.into())
}
#[cfg(target_os = "macos")]
fn allowed_login_url(url: &str) -> bool {
    use objc2_foundation::{NSString, NSURL};
    let Some(parsed) = NSURL::URLWithString(&NSString::from_str(url)) else {
        return false;
    };
    parsed.scheme().is_some_and(|s| s.to_string() == "https")
        && parsed.host().is_some_and(|s| {
            matches!(
                s.to_string().as_str(),
                "auth.openai.com" | "auth.chatgpt.com" | "chatgpt.com"
            )
        })
        && parsed.user().is_none()
}
#[cfg(not(target_os = "macos"))]
fn allowed_login_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && matches!(
                u.host_str(),
                Some("auth.openai.com" | "auth.chatgpt.com" | "chatgpt.com")
            )
    })
}
#[cfg(windows)]
pub fn support_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join("AppData/Local"))
}
#[cfg(target_os = "linux")]
pub fn support_dir() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".local/share"))
}
#[cfg(target_os = "macos")]
pub fn support_dir() -> PathBuf {
    home().join(Path::new("Library/Application Support"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_file_backed_chatgpt() {
        assert!(Credentials::decode(br#"{"auth_mode":"apikey"}"#).is_err());
        let token = format!("h.{}.s", URL_SAFE_NO_PAD.encode(br#"{"exp":1}"#));
        let v = json!({"auth_mode":"chatgpt","tokens":{"access_token":token,"account_id":"id"}});
        assert!(
            Credentials::decode(v.to_string().as_bytes())
                .unwrap()
                .needs_refresh()
        );
    }
    #[cfg(unix)]
    #[test]
    fn renewal_reads_the_account_returned_by_the_cli() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("codex");
        let claims = json!({"https://api.openai.com/auth":{"chatgpt_account_id":"test-account"}});
        let token = format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()));
        let reply = json!({"id":2,"result":{"authMethod":"chatgpt","authToken":token}});
        let script = format!(
            r#"#!/bin/sh
set -eu
[ "$1" = app-server ] && [ "$2" = --stdio ]
IFS= read -r initialize
case "$initialize" in *'"method":"initialize"'*) ;; *) exit 1 ;; esac
echo '{{"id":1,"result":{{}}}}'
IFS= read -r initialized
IFS= read -r request
case "$request" in *'"method":"getAuthStatus"'*'"refreshToken":true'*) ;; *) exit 1 ;; esac
echo '{reply}'
"#
        );
        fs::write(&executable, script).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let renewed = exchange(&executable, false, &Cancel::default())
            .unwrap()
            .unwrap();
        assert_eq!(renewed.account, "test-account");
        assert_eq!(renewed.token, token);
    }

    #[test]
    fn validates_browser_login_url() {
        assert!(allowed_login_url("https://auth.openai.com/login"));
        for url in [
            "http://auth.openai.com",
            "https://chatgpt.com.example.org",
            "https://chatgpt.com@evil.example/",
        ] {
            assert!(!allowed_login_url(url));
        }
    }
}
