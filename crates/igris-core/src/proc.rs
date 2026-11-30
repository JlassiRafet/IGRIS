//! Run one command with bytes on its stdin and a time limit: the output is read on threads (capped),
//! and a command that runs too long is killed.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What is read back from the command, so a runaway process cannot fill memory.
const MAX_OUTPUT: u64 = 1 << 20;

pub struct Ran {
    pub status: ExitStatus,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

#[derive(Debug)]
pub enum RunError {
    /// The program does not exist.
    NotFound,
    TimedOut,
    Io(String),
}

/// How long output may take to finish after the program has exited: a child it started can keep
/// the pipe open long after that, and the limit must still hold.
const DRAIN: Duration = Duration::from_secs(2);

fn read_capped(mut r: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = vec![];
        let _ = (&mut r).take(MAX_OUTPUT).read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx
}

/// Start `cmd` (its stdio is set here), write `stdin` and close it, and wait up to `timeout`.
pub fn run_with(cmd: &mut Command, stdin: &[u8], timeout: Duration) -> Result<Ran, RunError> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A program written a moment ago can still be "busy" while another thread forks (ETXTBSY):
    // it clears within milliseconds, so try a few times before calling it an error.
    let mut tries = 0;
    let mut child = loop {
        match cmd.spawn() {
            Ok(c) => break c,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 5 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(RunError::NotFound),
            Err(e) => return Err(RunError::Io(e.to_string())),
        }
    };
    if let Some(mut pipe) = child.stdin.take() {
        // A command that exits early closes the pipe: its exit status says why.
        let _ = pipe.write_all(stdin);
    }
    let out = read_capped(child.stdout.take().expect("piped"));
    let err = read_capped(child.stderr.take().expect("piped"));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::TimedOut);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(RunError::Io(e.to_string())),
        }
    };
    let until = Instant::now() + DRAIN;
    let take = |rx: mpsc::Receiver<Vec<u8>>| {
        rx.recv_timeout(until.saturating_duration_since(Instant::now()))
            .map_err(|_| RunError::TimedOut)
    };
    Ok(Ran {
        status,
        out: take(out)?,
        err: take(err)?,
    })
}

/// A private folder (mode 0700 on Unix) for a file that holds task text, removed when dropped:
/// success, error and panic alike.
pub struct PrivateDir(PathBuf);

impl PrivateDir {
    pub fn new() -> std::io::Result<Self> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("igris-judge-{}-{n}", std::process::id()));
        std::fs::create_dir(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(Self(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
