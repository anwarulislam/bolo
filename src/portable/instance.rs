use bolo::platform::{data_dir, private_dir};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    time::Duration,
};

/// The lock serializes history and settings writers. The per-launch secret restricts IPC
/// to the user who can read the private application data directory.
pub struct Instance {
    _lock: File,
    listener: TcpListener,
    secret: String,
}
impl Instance {
    pub fn acquire(action: &str) -> io::Result<Option<Self>> {
        let dir = data_dir();
        private_dir(&dir)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(dir.join("instance.lock"))?;
        let endpoint = dir.join("instance");
        for _ in 0..50 {
            match file.try_lock() {
                Ok(()) => {
                    let listener = TcpListener::bind(("127.0.0.1", 0))?;
                    listener.set_nonblocking(true)?;
                    let secret = uuid::Uuid::new_v4().simple().to_string();
                    let mut note = tempfile::NamedTempFile::new_in(&dir)?;
                    write!(note, "{} {secret}", listener.local_addr()?.port())?;
                    note.persist(&endpoint)?;
                    return Ok(Some(Self {
                        _lock: file,
                        listener,
                        secret,
                    }));
                }
                Err(std::fs::TryLockError::Error(e)) => return Err(e),
                Err(std::fs::TryLockError::WouldBlock) => {}
            }
            if action.is_empty() {
                return Ok(None);
            }
            let info = std::fs::read_to_string(&endpoint).unwrap_or_default();
            if let Some((port, key)) = info.split_once(' ')
                && let Ok(port) = port.parse::<u16>()
                && let Ok(mut stream) = TcpStream::connect_timeout(
                    &SocketAddr::from(([127, 0, 0, 1], port)),
                    Duration::from_millis(100),
                )
            {
                stream.write_all(format!("{key} {action}\n").as_bytes())?;
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "The running Bolo instance did not respond.",
        ))
    }
    pub fn receive(&self) -> Option<String> {
        let (stream, _) = self.listener.accept().ok()?;
        stream.set_nonblocking(false).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_millis(40)))
            .ok()?;
        let mut msg = String::new();
        stream.take(80).read_to_string(&mut msg).ok()?;
        let (secret, cmd) = msg.trim_end().split_once(' ')?;
        (secret == self.secret && matches!(cmd, "setup" | "settings" | "toggle"))
            .then(|| cmd.to_owned())
    }
}
