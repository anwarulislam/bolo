//! TinyASR models: the pinned catalog, and their files in the shared Hugging Face cache.
//!
//! Files keep the layout of the `huggingface_hub` library, so other tools can reuse them:
//! `models--OWNER--NAME/blobs/<sha256>` holds the data and `snapshots/<revision>/<path>` links to it.
use crate::auth::{self, Cancel};
use curl::easy::Easy;
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    env, fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

const REPO: &str = "TelegramMessenger/TinyASR";
const REVISION: &str = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";
/// Names the pinned revision, so that `hf cache prune` keeps it.
const REF: &str = "bolo";

pub struct ModelFile {
    /// The prefix of the file's name in the repository's `models` directory.
    name: &'static str,
    suffix: &'static str,
    pub bytes: u64,
    sha256: &'static str,
}
impl ModelFile {
    fn name(&self) -> String {
        format!("{}{}", self.name, self.suffix)
    }
}
/// One download: a recognizer and the languages it knows.
pub struct Pack {
    pub id: &'static str,
    file: ModelFile,
    /// The model's language codes and their names.
    pub langs: &'static [(&'static str, &'static str)],
}
const fn pack(
    id: &'static str,
    bytes: u64,
    sha256: &'static str,
    langs: &'static [(&'static str, &'static str)],
) -> Pack {
    Pack {
        id,
        file: ModelFile {
            name: id,
            suffix: ".tzf.gz",
            bytes,
            sha256,
        },
        langs,
    }
}
impl Pack {
    pub fn find(id: &str) -> Option<&'static Pack> {
        PACKS.iter().find(|p| p.id == id)
    }
    /// The languages without their dialects and scripts: "Serbian" once for its two alphabets.
    pub fn title(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for (_, name) in self.langs {
            let name = name.split(" (").next().unwrap_or(name);
            if !names.contains(&name) {
                names.push(name)
            }
        }
        names.join(", ")
    }
    pub fn bytes(&self) -> u64 {
        self.file.bytes
    }
    /// The language that suits a system locale such as `pt-BR` or `zh_Hant_TW.UTF-8`.
    pub fn language_for(&self, locale: &str) -> Option<&'static str> {
        let locale = locale.split('.').next().unwrap_or("").replace('_', "-");
        let locale = match locale.as_str() {
            "nb" | "nb-NO" => "no-Bokmål",
            "nn" | "nn-NO" => "no-Nynorsk",
            "zh-TW" | "zh-HK" | "zh-MO" => "zh-Hant",
            other => other,
        }
        .to_lowercase();
        // The longest code that begins the locale, else another variant of the same language.
        let same = |code: &str| {
            let code = code.replace('_', "-").to_lowercase();
            if locale == code || locale.starts_with(&format!("{code}-")) {
                1 + code.len()
            } else {
                (code.split('-').next() == locale.split('-').next()) as usize
            }
        };
        let best = self.langs.iter().map(|(code, _)| same(code)).max()?;
        let (code, _) = self.langs.iter().find(|(code, _)| same(code) == best)?;
        (best > 0).then_some(*code)
    }
}
/// The pack to suggest first for a system locale.
pub fn suggested(locale: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.language_for(locale).is_some())
}

/// A pack with one of its languages: what local dictation runs with.
#[derive(Clone, Copy)]
pub struct Selection {
    pub pack: &'static Pack,
    pub lang: &'static str,
}
impl Selection {
    pub fn parse(text: &str) -> Option<Self> {
        let (id, lang) = text.split_once('/')?;
        let pack = Pack::find(id)?;
        let (lang, _) = pack.langs.iter().find(|(code, _)| *code == lang)?;
        Some(Self { pack, lang })
    }
    pub fn key(&self) -> String {
        format!("{}/{}", self.pack.id, self.lang)
    }
    pub fn language(&self) -> &'static str {
        self.pack
            .langs
            .iter()
            .find(|(code, _)| *code == self.lang)
            .map_or(self.lang, |(_, name)| name)
    }
}

#[derive(Debug, PartialEq)]
pub enum Problem {
    Cancelled,
    Missing,
    Corrupt,
    Network,
    Server(u32),
    Disk(String),
}
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("The download was cancelled."),
            Self::Missing => f.write_str("The speech model is not on this computer."),
            Self::Corrupt => {
                f.write_str("The speech model file is damaged. Delete it and download it again.")
            }
            Self::Network => f.write_str(
                "Hugging Face could not be reached. Check your network, then try again. The download continues where it stopped.",
            ),
            Self::Server(code) => {
                write!(f, "Hugging Face did not send the model (HTTP {code}). Try again later.")
            }
            Self::Disk(e) => write!(f, "The speech model could not be saved. {e}"),
        }
    }
}
impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Self {
        Self::Disk(e.to_string())
    }
}
impl From<curl::Error> for Problem {
    fn from(_: curl::Error) -> Self {
        Self::Network
    }
}

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
}
impl Progress {
    pub fn percent(&self) -> u64 {
        let total = self.total.load(Ordering::Relaxed).max(1);
        (self.done.load(Ordering::Relaxed) * 100 / total).min(100)
    }
}

pub struct Hub {
    /// The directory of this repository in the cache.
    root: PathBuf,
    endpoint: String,
}
fn expand(path: PathBuf) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) => auth::home().join(rest),
        Err(_) => path,
    }
}
/// The cache directory of `huggingface_hub`, found by the same variables.
fn cache_dir(var: impl Fn(&str) -> Option<PathBuf>) -> PathBuf {
    let var = |name| var(name).filter(|v| !v.as_os_str().is_empty()).map(expand);
    var("HF_HUB_CACHE")
        .or_else(|| var("HUGGINGFACE_HUB_CACHE"))
        .or_else(|| var("HF_HOME").map(|p| p.join("hub")))
        .unwrap_or_else(|| {
            var("XDG_CACHE_HOME")
                .unwrap_or_else(|| auth::home().join(".cache"))
                .join("huggingface/hub")
        })
}
impl Hub {
    pub fn from_env() -> Self {
        let endpoint = env::var("HF_ENDPOINT")
            .ok()
            .filter(|e| e.starts_with("https://"))
            .unwrap_or_else(|| "https://huggingface.co".into());
        Self::at(&cache_dir(|n| env::var_os(n).map(PathBuf::from)), &endpoint)
    }
    fn at(cache: &Path, endpoint: &str) -> Self {
        Self {
            root: cache.join(format!("models--{}", REPO.replace('/', "--"))),
            endpoint: endpoint.trim_end_matches('/').into(),
        }
    }
    pub fn path(&self) -> &Path {
        &self.root
    }
    fn snapshot(&self) -> PathBuf {
        self.root.join("snapshots").join(REVISION).join("models")
    }
    fn blob(&self, f: &ModelFile) -> PathBuf {
        self.root.join("blobs").join(f.sha256)
    }
    fn partial(&self, f: &ModelFile) -> PathBuf {
        self.root
            .join("blobs")
            .join(format!("{}.bolo.incomplete", f.sha256))
    }
    fn has(&self, f: &ModelFile) -> bool {
        fs::metadata(self.snapshot().join(f.name()))
            .is_ok_and(|m| m.is_file() && m.len() == f.bytes)
    }
    pub fn installed(&self, pack: &Pack) -> bool {
        self.has(&pack.file) && self.has(&VAD)
    }
    /// Makes a verified blob visible at its path in the pinned revision.
    fn publish(&self, f: &ModelFile) -> Result<(), Problem> {
        let dir = self.snapshot();
        fs::create_dir_all(&dir)?;
        let refs = self.root.join("refs");
        fs::create_dir_all(&refs)?;
        fs::write(refs.join(REF), REVISION)?;
        let pointer = dir.join(f.name());
        match fs::remove_file(&pointer) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(Path::new("../../../blobs").join(f.sha256), &pointer)?;
        // Links need a special right on Windows. Without it the file itself goes to the snapshot.
        #[cfg(windows)]
        if std::os::windows::fs::symlink_file(
            Path::new("..\\..\\..\\blobs").join(f.sha256),
            &pointer,
        )
        .is_err()
        {
            fs::rename(self.blob(f), &pointer)?;
        }
        Ok(())
    }
    /// Downloads what is missing of a pack. A cancelled or failed download resumes the next time.
    pub fn download(
        &self,
        pack: &Pack,
        progress: &Progress,
        cancel: &Cancel,
    ) -> Result<(), Problem> {
        self.fetch_all(&[&VAD, &pack.file], progress, cancel)
    }
    fn fetch_all(
        &self,
        files: &[&ModelFile],
        progress: &Progress,
        cancel: &Cancel,
    ) -> Result<(), Problem> {
        let missing: Vec<_> = files.iter().filter(|f| !self.has(f)).collect();
        let total = missing.iter().map(|f| f.bytes).sum();
        progress.total.store(total, Ordering::Relaxed);
        fs::create_dir_all(self.root.join("blobs"))?;
        let mut before = 0;
        for f in missing {
            let blob = self.blob(f);
            // Another tool can have it already, for a different revision of the repository.
            if !verified(&blob, f) {
                self.fetch(f, before, progress, cancel)?;
                fs::rename(self.partial(f), &blob)?;
            }
            self.publish(f)?;
            before += f.bytes;
            progress.done.store(before, Ordering::Relaxed);
        }
        Ok(())
    }
    fn fetch(
        &self,
        f: &ModelFile,
        before: u64,
        progress: &Progress,
        cancel: &Cancel,
    ) -> Result<(), Problem> {
        let partial = self.partial(f);
        let mut attempts = 0;
        loop {
            let have = fs::metadata(&partial).map_or(0, |m| m.len());
            if have == f.bytes {
                if verified(&partial, f) {
                    return Ok(());
                }
                fs::remove_file(&partial)?;
                return Err(Problem::Corrupt);
            }
            if have > f.bytes {
                fs::remove_file(&partial)?;
                continue;
            }
            progress.done.store(before + have, Ordering::Relaxed);
            let result = self.transfer(f, &partial, have, before, progress, cancel);
            if cancel.load(Ordering::Relaxed) {
                return Err(Problem::Cancelled);
            }
            let now = fs::metadata(&partial).map_or(0, |m| m.len());
            attempts = if now > have { 0 } else { attempts + 1 };
            match result {
                Ok(()) if now == f.bytes => {}
                Ok(()) | Err(Problem::Network | Problem::Server(500..)) if attempts < 3 => {
                    for _ in 0..10 << attempts {
                        thread::sleep(Duration::from_millis(100));
                        if cancel.load(Ordering::Relaxed) {
                            return Err(Problem::Cancelled);
                        }
                    }
                }
                Ok(()) => return Err(Problem::Network),
                Err(e) => return Err(e),
            }
        }
    }
    /// One request, appended to the partial file.
    fn transfer(
        &self,
        f: &ModelFile,
        partial: &Path,
        have: u64,
        before: u64,
        progress: &Progress,
        cancel: &Cancel,
    ) -> Result<(), Problem> {
        let mut url = format!(
            "{}/{REPO}/resolve/{REVISION}/models/{}",
            self.endpoint,
            f.name()
        );
        for _ in 0..6 {
            let mut http = Easy::new();
            http.url(&url)?;
            http.useragent("Bolo")?;
            // Redirects are followed here, to keep every hop on HTTPS.
            http.follow_location(false)?;
            http.connect_timeout(Duration::from_secs(30))?;
            http.low_speed_limit(1)?;
            http.low_speed_time(Duration::from_secs(30))?;
            http.progress(true)?;
            if have > 0 {
                http.range(&format!("{have}-"))?;
            }
            let status = Cell::new(0u32);
            let mut file: Option<File> = None;
            let mut written = have;
            let mut disk = None;
            let result = {
                let mut t = http.transfer();
                t.progress_function(|_, _, _, _| !cancel.load(Ordering::Relaxed))?;
                t.header_function(|line| {
                    if line.starts_with(b"HTTP/") {
                        let code = line.split(|b| *b == b' ').nth(1).unwrap_or_default();
                        status.set(
                            str::from_utf8(code)
                                .ok()
                                .and_then(|s| s.trim().parse().ok())
                                .unwrap_or(0),
                        );
                    }
                    true
                })?;
                t.write_function(|chunk| {
                    if !matches!(status.get(), 200 | 206) {
                        return Ok(chunk.len());
                    }
                    let mut save = || -> io::Result<()> {
                        if file.is_none() {
                            let mut open = OpenOptions::new();
                            // A server that ignores the range sends the file from its start.
                            if status.get() == 200 {
                                written = 0;
                                open.write(true).truncate(true);
                            } else {
                                open.append(true);
                            }
                            file = Some(open.create(true).open(partial)?);
                        }
                        file.as_mut().unwrap().write_all(chunk)
                    };
                    if let Err(e) = save() {
                        disk = Some(e);
                        return Ok(0);
                    }
                    written += chunk.len() as u64;
                    progress
                        .done
                        .store(before + written.min(f.bytes), Ordering::Relaxed);
                    // Anything longer is not the pinned file.
                    Ok(if written > f.bytes { 0 } else { chunk.len() })
                })?;
                t.perform()
            };
            if let Some(e) = disk {
                return Err(e.into());
            }
            if let Some(file) = &file {
                file.sync_all()?;
            }
            result?;
            match http.response_code()? {
                200 | 206 => return Ok(()),
                300..=399 => {
                    let next = http.redirect_url()?.ok_or(Problem::Network)?;
                    if !next.starts_with("https://") && !next.starts_with(&self.endpoint) {
                        return Err(Problem::Network);
                    }
                    url = next.to_owned();
                }
                code => return Err(Problem::Server(code)),
            }
        }
        Err(Problem::Network)
    }
    /// Removes a pack from the pinned revision. Data that another revision links to is kept.
    pub fn delete(&self, pack: &Pack) -> Result<(), Problem> {
        self.remove(&pack.file)?;
        if !PACKS.iter().any(|p| self.has(&p.file)) {
            self.remove(&VAD)?;
            // These only go when nothing else is left in them.
            let snapshot = self.snapshot();
            if fs::remove_dir(&snapshot).is_ok()
                && snapshot.parent().is_some_and(|p| fs::remove_dir(p).is_ok())
            {
                let _ = fs::remove_file(self.root.join("refs").join(REF));
                for dir in ["refs", "snapshots", "blobs", ""] {
                    let _ = fs::remove_dir(self.root.join(dir));
                }
            }
        }
        Ok(())
    }
    fn remove(&self, f: &ModelFile) -> Result<(), Problem> {
        for path in [self.snapshot().join(f.name()), self.partial(f)] {
            match fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        let blob = self.blob(f);
        let Ok(real) = blob.canonicalize() else {
            return Ok(());
        };
        let elsewhere = fs::read_dir(self.root.join("snapshots"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|dir| {
                dir.path()
                    .join("models")
                    .join(f.name())
                    .canonicalize()
                    .is_ok_and(|p| p == real)
            });
        if !elsewhere {
            fs::remove_file(blob)?;
        }
        Ok(())
    }
    /// The unpacked recognizer and voice detector, checked against their pinned checksums.
    pub fn read(&self, pack: &Pack) -> Result<(Vec<u8>, Vec<u8>), Problem> {
        Ok((self.unpack(&pack.file)?, self.unpack(&VAD)?))
    }
    fn unpack(&self, f: &ModelFile) -> Result<Vec<u8>, Problem> {
        let packed = fs::read(self.snapshot().join(f.name())).map_err(|_| Problem::Missing)?;
        // Checking takes about as long as unpacking, so both run at once.
        thread::scope(|scope| {
            let intact = scope.spawn(|| hex(&Sha256::digest(&packed)) == f.sha256);
            let data = gunzip(&packed);
            if intact.join().unwrap_or(false) {
                data.ok_or(Problem::Corrupt)
            } else {
                Err(Problem::Corrupt)
            }
        })
    }
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn verified(path: &Path, f: &ModelFile) -> bool {
    let check = || -> io::Result<bool> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() != f.bytes {
            return Ok(false);
        }
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 1 << 18];
        loop {
            match file.read(&mut buffer)? {
                0 => return Ok(hex(&hash.finalize()) == f.sha256),
                n => hash.update(&buffer[..n]),
            }
        }
    };
    check().unwrap_or(false)
}
fn gunzip(b: &[u8]) -> Option<Vec<u8>> {
    const LIMIT: usize = 200_000_000;
    if b.get(..3)? != [31, 139, 8] {
        return None;
    }
    let flags = *b.get(3)?;
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            at += b.get(at..)?.iter().position(|c| *c == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2
    }
    let body = b.get(at..b.len().checked_sub(8)?)?;
    let size = u32::from_le_bytes(b[b.len() - 4..].try_into().ok()?) as usize;
    if size > LIMIT {
        return None;
    }
    let mut out = vec![0; size];
    miniz_oxide::inflate::decompress_slice_iter_to_slice(
        &mut out,
        std::iter::once(body),
        false,
        true,
    )
    .is_ok_and(|n| n == size)
    .then_some(out)
}

const VAD: ModelFile = ModelFile {
    name: "silero_vad",
    suffix: ".onnx.gz",
    bytes: 1_936_861,
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
};
pub static PACKS: [Pack; 38] = [
    // TinyASR measures its English with this pack, and it dropped less speech in Bolo's tests.
    pack(
        "en-ru-uk",
        33_400_935,
        "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
        &[("en", "English"), ("ru", "Russian"), ("uk", "Ukrainian")],
    ),
    pack(
        "en-es-it-pt",
        32_201_841,
        "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
        &[
            ("en", "English"),
            ("es", "Spanish"),
            ("it", "Italian"),
            ("pt", "Portuguese"),
        ],
    ),
    pack(
        "am",
        36_730_123,
        "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827",
        &[("am", "Amharic")],
    ),
    pack(
        "ar",
        31_288_180,
        "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
        &[
            ("ar", "Arabic"),
            ("ar-EG", "Arabic (Egyptian)"),
            ("ar-Levantine", "Arabic (Levantine)"),
            ("ar-Gulf", "Arabic (Gulf)"),
            ("ar-IQ", "Arabic (Iraqi)"),
            ("ar-MA", "Arabic (Moroccan)"),
            ("ar-DZ", "Arabic (Algerian)"),
            ("ar-TN", "Arabic (Tunisian)"),
            ("ar-LY", "Arabic (Libyan)"),
            ("ar-SD", "Arabic (Sudanese)"),
            ("ar-YE", "Arabic (Yemeni)"),
            ("ar-MR", "Arabic (Mauritanian)"),
        ],
    ),
    pack(
        "be",
        36_771_925,
        "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744",
        &[("be", "Belarusian")],
    ),
    pack(
        "bn",
        35_834_382,
        "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791",
        &[("bn", "Bengali")],
    ),
    pack(
        "bg-sr-hr-bs-sl-mk",
        36_792_910,
        "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189",
        &[
            ("bg", "Bulgarian"),
            ("sr", "Serbian (Cyrillic)"),
            ("sr_latn", "Serbian (Latin)"),
            ("hr", "Croatian"),
            ("bs", "Bosnian"),
            ("sl", "Slovenian"),
            ("mk", "Macedonian"),
        ],
    ),
    pack(
        "my",
        35_838_550,
        "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce",
        &[("my", "Burmese")],
    ),
    pack(
        "yue",
        39_728_127,
        "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e",
        &[("yue", "Cantonese")],
    ),
    pack(
        "zh",
        37_248_428,
        "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59",
        &[
            ("zh-Hans", "Chinese (Simplified)"),
            ("zh-Hant", "Chinese (Traditional)"),
        ],
    ),
    pack(
        "nl-sv-no-da-is-af",
        38_278_216,
        "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234",
        &[
            ("nl", "Dutch"),
            ("sv", "Swedish"),
            ("no-Bokmål", "Norwegian (Bokmål)"),
            ("no-Nynorsk", "Norwegian (Nynorsk)"),
            ("da", "Danish"),
            ("is", "Icelandic"),
            ("af", "Afrikaans"),
        ],
    ),
    pack(
        "fr-de",
        32_274_593,
        "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
        &[("fr", "French"), ("de", "German")],
    ),
    pack(
        "ka-hy",
        36_813_389,
        "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b",
        &[("ka", "Georgian"), ("hy", "Armenian")],
    ),
    pack(
        "el",
        35_845_004,
        "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361",
        &[("el", "Greek")],
    ),
    pack(
        "gu-bn-pa-si-or-as",
        38_290_793,
        "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d",
        &[
            ("gu", "Gujarati"),
            ("bn", "Bengali"),
            ("pa", "Punjabi"),
            ("si", "Sinhala"),
            ("or", "Odia"),
            ("as", "Assamese"),
        ],
    ),
    pack(
        "he",
        37_799_563,
        "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365",
        &[("he", "Hebrew")],
    ),
    pack(
        "hi-mr-ur",
        31_845_582,
        "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed",
        &[("hi", "Hindi"), ("mr", "Marathi"), ("ur", "Urdu")],
    ),
    pack(
        "hu-fi-et",
        37_774_766,
        "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353",
        &[("hu", "Hungarian"), ("fi", "Finnish"), ("et", "Estonian")],
    ),
    pack(
        "id-ms",
        31_307_736,
        "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac",
        &[("id", "Indonesian"), ("ms", "Malay")],
    ),
    pack(
        "ja",
        38_764_152,
        "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7",
        &[
            ("ja", "Japanese"),
            ("ja-Hira", "Japanese (Hiragana)"),
            ("ja-Kana", "Japanese (Katakana)"),
        ],
    ),
    pack(
        "kk-ky",
        37_766_858,
        "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12",
        &[("kk", "Kazakh"), ("ky", "Kyrgyz")],
    ),
    pack(
        "en-km",
        30_127_841,
        "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590",
        &[("en", "English"), ("km", "Khmer")],
    ),
    pack(
        "ko",
        37_771_646,
        "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0",
        &[("ko", "Korean")],
    ),
    pack(
        "ku",
        36_787_158,
        "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8",
        &[
            ("ku-Kurmanji", "Kurdish (Kurmanji)"),
            ("ku-Sorani", "Kurdish (Sorani)"),
        ],
    ),
    pack(
        "lt-lv",
        36_807_639,
        "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991",
        &[("lt", "Lithuanian"), ("lv", "Latvian")],
    ),
    pack(
        "mn",
        36_715_471,
        "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295",
        &[("mn", "Mongolian")],
    ),
    pack(
        "en-fa",
        30_111_631,
        "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411",
        &[("en", "English"), ("fa", "Persian")],
    ),
    pack(
        "fa",
        35_815_690,
        "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f",
        &[("fa", "Persian")],
    ),
    pack(
        "pl-cs-sk",
        31_813_763,
        "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd",
        &[("pl", "Polish"), ("cs", "Czech"), ("sk", "Slovak")],
    ),
    pack(
        "ro-sq",
        36_809_390,
        "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91",
        &[("ro", "Romanian"), ("sq", "Albanian")],
    ),
    pack(
        "tg",
        36_742_394,
        "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69",
        &[("tg", "Tajik")],
    ),
    pack(
        "ta-te-kn-ml",
        38_749_394,
        "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853",
        &[
            ("ta", "Tamil"),
            ("te", "Telugu"),
            ("kn", "Kannada"),
            ("ml", "Malayalam"),
        ],
    ),
    pack(
        "tt-ba",
        37_754_681,
        "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052",
        &[("tt", "Tatar"), ("ba", "Bashkir")],
    ),
    pack(
        "th-lo",
        36_804_870,
        "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8",
        &[("th", "Thai"), ("lo", "Lao")],
    ),
    pack(
        "tr-az",
        31_313_496,
        "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78",
        &[("tr", "Turkish"), ("az", "Azerbaijani")],
    ),
    pack(
        "tk",
        36_778_359,
        "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967",
        &[("tk", "Turkmen")],
    ),
    pack(
        "uz",
        34_192_838,
        "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546",
        &[
            ("en", "English"),
            ("uz-Latn", "Uzbek (Latin)"),
            ("uz-Latin-Russian", "Uzbek (mixed)"),
            ("uz-Cyrl", "Uzbek (Cyrillic)"),
        ],
    ),
    pack(
        "vi",
        36_794_068,
        "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe",
        &[("vi", "Vietnamese")],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::{Arc, Mutex},
    };

    const DATA: &[u8] = b"a small file that stands in for a speech model";
    fn sample() -> ModelFile {
        ModelFile {
            name: "sample",
            suffix: ".bin",
            bytes: DATA.len() as u64,
            sha256: "SHA",
        }
    }

    /// Answers each request with the next reply and records the requests.
    fn serve(replies: Vec<Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        thread::spawn(move || {
            for reply in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = String::new();
                let mut reader = BufReader::new(&stream);
                while reader.read_line(&mut request).unwrap() > 2 {}
                log.lock().unwrap().push(request);
                stream.write_all(&reply).unwrap();
            }
        });
        (url, seen)
    }
    fn reply(status: &str, headers: &str, length: usize, body: &[u8]) -> Vec<u8> {
        let mut r = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {length}\r\n{headers}Connection: close\r\n\r\n"
        )
        .into_bytes();
        r.extend(body);
        r
    }

    #[test]
    fn catalog_is_consistent() {
        for (i, p) in PACKS.iter().enumerate() {
            assert!(PACKS[..i].iter().all(|q| q.id != p.id));
            assert_eq!(p.file.sha256.len(), 64);
            assert!((25_000_000..45_000_000).contains(&p.bytes()), "{}", p.id);
            for (code, name) in p.langs {
                let key = format!("{}/{code}", p.id);
                let s = Selection::parse(&key).unwrap();
                assert_eq!((s.key(), s.language()), (key, *name));
            }
        }
        assert!(Selection::parse("en-ru-uk/fr").is_none());
        assert!(Selection::parse("../secret/en").is_none());
        let title = |id| Pack::find(id).unwrap().title();
        assert_eq!(
            title("en-es-it-pt"),
            "English, Spanish, Italian, Portuguese"
        );
        assert_eq!(title("ar"), "Arabic");
        assert_eq!(title("ku"), "Kurdish");
    }

    #[test]
    fn locales_find_their_language() {
        for (locale, id, lang) in [
            ("en-US", "en-ru-uk", "en"),
            ("pt_BR.UTF-8", "en-es-it-pt", "pt"),
            ("zh-Hant-TW", "zh", "zh-Hant"),
            ("bn-BD", "bn", "bn"),
            ("ar-EG", "ar", "ar-EG"),
            ("sr-Latn-RS", "bg-sr-hr-bs-sl-mk", "sr_latn"),
            ("sr_RS", "bg-sr-hr-bs-sl-mk", "sr"),
            ("nb-NO", "nl-sv-no-da-is-af", "no-Bokmål"),
            ("ku", "ku", "ku-Kurmanji"),
        ] {
            let p = suggested(locale).unwrap();
            assert_eq!((p.id, p.language_for(locale)), (id, Some(lang)), "{locale}");
        }
        assert!(suggested("fil-PH").is_none() && suggested("").is_none());
    }

    #[test]
    fn cache_follows_hugging_face_variables() {
        let with = |vars: &[(&str, &str)]| {
            cache_dir(|n| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v.into()))
        };
        assert_eq!(
            with(&[("HF_HUB_CACHE", "/a"), ("HF_HOME", "/b")]),
            Path::new("/a")
        );
        assert_eq!(
            with(&[("HF_HUB_CACHE", ""), ("HF_HOME", "/b")]),
            Path::new("/b/hub")
        );
        assert_eq!(with(&[("HF_HOME", "~/hf")]), auth::home().join("hf/hub"));
        assert_eq!(
            with(&[("XDG_CACHE_HOME", "/c")]),
            Path::new("/c/huggingface/hub")
        );
        assert_eq!(with(&[]), auth::home().join(".cache/huggingface/hub"));
    }

    fn hashed(mut f: ModelFile) -> ModelFile {
        f.sha256 = Box::leak(hex(&Sha256::digest(DATA)).into_boxed_str());
        f
    }

    #[test]
    fn download_resumes_and_follows_a_redirect() {
        let f = hashed(sample());
        let cut = 10;
        let (url, seen) = serve(vec![
            // The connection drops after ten bytes.
            reply("200 OK", "", DATA.len(), &DATA[..cut]),
            reply("302 Found", "Location: /cdn\r\n", 4, b"junk"),
            reply("206 Partial Content", "", DATA.len() - cut, &DATA[cut..]),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let hub = Hub::at(dir.path(), &url);
        let progress = Progress::default();
        hub.fetch_all(&[&f], &progress, &Cancel::default()).unwrap();
        assert!(hub.has(&f) && !hub.partial(&f).exists());
        assert_eq!(fs::read(hub.snapshot().join("sample.bin")).unwrap(), DATA);
        assert_eq!(progress.percent(), 100);
        let seen = seen.lock().unwrap();
        assert!(seen[0].contains(&format!("/{REPO}/resolve/{REVISION}/models/sample.bin")));
        assert!(!seen[0].contains("Range:"));
        assert!(seen[1].contains("Range: bytes=10-"));
        assert!(seen[2].starts_with("GET /cdn ") && seen[2].contains("Range: bytes=10-"));
        assert_eq!(
            fs::read_to_string(hub.root.join("refs/bolo")).unwrap(),
            REVISION
        );
    }

    #[test]
    fn download_restarts_when_the_range_is_ignored() {
        let f = hashed(sample());
        let (url, _) = serve(vec![reply("200 OK", "", DATA.len(), DATA)]);
        let dir = tempfile::tempdir().unwrap();
        let hub = Hub::at(dir.path(), &url);
        fs::create_dir_all(hub.root.join("blobs")).unwrap();
        fs::write(hub.partial(&f), b"old").unwrap();
        hub.fetch_all(&[&f], &Progress::default(), &Cancel::default())
            .unwrap();
        assert!(hub.has(&f));
    }

    #[test]
    fn damaged_and_refused_downloads_are_not_installed() {
        let f = hashed(sample());
        let bad = vec![b'x'; DATA.len()];
        for (answer, expected) in [
            (reply("200 OK", "", bad.len(), &bad), Problem::Corrupt),
            (reply("404 Not Found", "", 2, b"no"), Problem::Server(404)),
            (
                reply(
                    "302 Found",
                    "Location: http://example.invalid/x\r\n",
                    0,
                    b"",
                ),
                Problem::Network,
            ),
        ] {
            let (url, _) = serve(vec![answer]);
            let dir = tempfile::tempdir().unwrap();
            let hub = Hub::at(dir.path(), &url);
            let progress = Progress::default();
            let cancel = Cancel::default();
            if expected == Problem::Network {
                // Only one attempt is needed to see that the redirect is refused.
                let result = hub.transfer(&f, &hub.partial(&f), 0, 0, &progress, &cancel);
                assert_eq!(result, Err(expected));
            } else {
                assert_eq!(hub.fetch_all(&[&f], &progress, &cancel), Err(expected));
            }
            assert!(!hub.has(&f) && !hub.partial(&f).exists());
        }
        let cancel = Cancel::default();
        cancel.store(true, Ordering::Relaxed);
        let dir = tempfile::tempdir().unwrap();
        let hub = Hub::at(dir.path(), "http://127.0.0.1:9");
        assert_eq!(
            hub.fetch_all(&[&f], &Progress::default(), &cancel),
            Err(Problem::Cancelled)
        );
    }

    #[cfg(unix)]
    #[test]
    fn existing_files_are_reused_and_shared_data_is_kept() {
        let f = hashed(sample());
        let dir = tempfile::tempdir().unwrap();
        // Nothing listens here, so this only works without a request.
        let hub = Hub::at(dir.path(), "http://127.0.0.1:9");
        let other = hub.root.join("snapshots/other/models");
        fs::create_dir_all(&other).unwrap();
        fs::create_dir_all(hub.root.join("blobs")).unwrap();
        fs::write(hub.blob(&f), DATA).unwrap();
        let link = other.join("sample.bin");
        std::os::unix::fs::symlink(Path::new("../../../blobs").join(f.sha256), &link).unwrap();
        hub.fetch_all(&[&f], &Progress::default(), &Cancel::default())
            .unwrap();
        assert!(hub.has(&f));
        hub.remove(&f).unwrap();
        assert!(!hub.has(&f));
        assert_eq!(fs::read(&link).unwrap(), DATA);
        fs::remove_file(&link).unwrap();
        hub.publish(&f).unwrap();
        hub.remove(&f).unwrap();
        assert!(!hub.blob(&f).exists());
    }

    #[cfg(unix)]
    #[test]
    fn deleting_the_last_pack_leaves_only_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let hub = Hub::at(dir.path(), "http://127.0.0.1:9");
        fs::create_dir_all(hub.root.join("blobs")).unwrap();
        for f in [&VAD, &PACKS[0].file, &PACKS[1].file] {
            File::create(hub.blob(f)).unwrap().set_len(f.bytes).unwrap();
            hub.publish(f).unwrap();
        }
        assert!(hub.installed(&PACKS[0]) && hub.installed(&PACKS[1]));
        assert!(!hub.installed(&PACKS[2]));
        // The right size with the wrong content is found when the model is opened.
        assert_eq!(hub.unpack(&VAD), Err(Problem::Corrupt));
        hub.delete(&PACKS[0]).unwrap();
        assert!(!hub.installed(&PACKS[0]) && hub.installed(&PACKS[1]));
        fs::write(hub.root.join("refs/main"), "other").unwrap();
        hub.delete(&PACKS[1]).unwrap();
        assert!(!hub.has(&VAD) && !hub.root.join("snapshots").exists());
        assert!(hub.root.join("refs/main").exists() && !hub.root.join("refs/bolo").exists());
    }

    #[test]
    fn gunzip_reads_optional_fields_and_rejects_damage() {
        let body = miniz_oxide::deflate::compress_to_vec(DATA, 6);
        let mut packed = vec![31, 139, 8, 4 | 8 | 16, 0, 0, 0, 0, 0, 3, 2, 0, 9, 9];
        packed.extend(b"name\0comment\0");
        packed.extend(&body);
        packed.extend([0; 4]);
        packed.extend((DATA.len() as u32).to_le_bytes());
        assert_eq!(gunzip(&packed).as_deref(), Some(DATA));
        for n in 0..packed.len() {
            assert!(gunzip(&packed[..n]).is_none());
        }
    }
}
