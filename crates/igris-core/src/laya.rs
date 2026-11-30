//! Laya as the decision model: one batched call of its own `laya` command per task. The command
//! is fixed; the task text goes on stdin, never into the argument list; the question file lives in
//! a private folder that is removed afterwards. The call needs no network: weights are loaded from
//! the local cache (`HF_HUB_OFFLINE=1`), so a run never downloads anything on its own.
use crate::judge::{Judge, JudgeError, Judgment, QUESTIONS, check};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Longer task text is cut: a decision needs the gist, and the model has a token budget.
pub const MAX_TASK_CHARS: usize = 8_000;
/// The fixed part of the command, after `--questions <file>`. The checkpoint is pinned to
/// `english`: Laya's language router sends some plain English tasks to the `multilingual`
/// checkpoint, which is not installed, and an offline call for it fails.
pub const FIXED_ARGS: [&str; 8] = [
    "--model",
    "english",
    "--batch",
    "-",
    "--predict",
    "--json",
    "--device",
    "cpu",
];
/// What is read back from the command, so a runaway process cannot fill memory.
const MAX_OUTPUT: u64 = 1 << 20;

pub struct LayaJudge {
    pub program: PathBuf,
    /// Where Laya keeps its weights (`HF_HOME`); `None` leaves the user's own default.
    pub hf_home: Option<PathBuf>,
    pub timeout: Duration,
}

impl LayaJudge {
    pub fn new(program: PathBuf) -> Self {
        Self {
            program,
            hf_home: None,
            timeout: Duration::from_secs(180),
        }
    }

    /// Find Laya: on `PATH`, else in IGRIS's own folder (`<home>/laya`, where the Tools screen
    /// installs it).
    pub fn locate(home: &Path) -> Result<Self, JudgeError> {
        let own = home.join("laya");
        let from_path = std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths).find_map(|dir| {
                crate::platform::executable_names_here("laya")
                    .into_iter()
                    .map(|n| dir.join(n))
                    .find(|p| p.is_file())
            })
        });
        let bin = if cfg!(windows) {
            own.join("venv").join("Scripts").join("laya.exe")
        } else {
            own.join("venv").join("bin").join("laya")
        };
        let program = from_path.or_else(|| bin.is_file().then_some(bin));
        let Some(program) = program else {
            return Err(not_installed());
        };
        let hf = own.join("hf");
        Ok(Self {
            hf_home: hf.is_dir().then_some(hf),
            ..Self::new(program)
        })
    }
}

fn not_installed() -> JudgeError {
    JudgeError {
        what: "Laya is not installed".into(),
        fix: "install it from the Tools screen, or set decision.backend = \"rules\"".into(),
    }
}

/// The task as one line of at most `MAX_TASK_CHARS` characters (every line break and control
/// character becomes a space); a null byte cannot be sent.
fn one_line(task: &str) -> Result<String, JudgeError> {
    if task.contains('\0') {
        return Err(JudgeError {
            what: "the task text holds a null byte, which cannot be sent to the decision model"
                .into(),
            fix: "remove it and run the task again".into(),
        });
    }
    Ok(task
        .chars()
        // Laya splits its batch with Python's `splitlines()`: besides CR and LF that breaks on the
        // Unicode line and paragraph separators and on several control characters, and a clause
        // after one would be judged as a second task whose answers are never read.
        .map(|c| {
            if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
                ' '
            } else {
                c
            }
        })
        .take(MAX_TASK_CHARS)
        .collect())
}

/// A private folder for the question file, removed when dropped (success, error and panic).
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Self> {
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
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The question file Laya reads: the four questions under the state key `task`.
pub fn questions_file() -> String {
    let mut qs = serde_json::Map::new();
    for q in &QUESTIONS {
        qs.insert(
            q.id.into(),
            json!({"type": "noul", "instructions": q.instruction}),
        );
    }
    json!({"state_key": "task", "questions": qs}).to_string()
}

fn fail(what: impl Into<String>, fix: &str) -> JudgeError {
    JudgeError {
        what: what.into(),
        fix: fix.into(),
    }
}

const RULES_FIX: &str = "run igris doctor, or set decision.backend = \"rules\"";

/// The last non-empty line of the command's stderr, cut short.
fn last_words(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let line = text.lines().rev().find(|l| !l.trim().is_empty());
    line.map_or(String::new(), |l| l.trim().chars().take(200).collect())
}

fn read_capped(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = vec![];
        let _ = (&mut r).take(MAX_OUTPUT).read_to_end(&mut buf);
        buf
    })
}

impl Judge for LayaJudge {
    fn name(&self) -> &'static str {
        "laya"
    }

    fn judge(&self, task: &str) -> Result<Vec<Judgment>, JudgeError> {
        let text = one_line(task)?;
        let scratch = Scratch::new()
            .map_err(|e| fail(format!("cannot make a private folder: {e}"), RULES_FIX))?;
        let file = scratch.0.join("questions.json");
        std::fs::write(&file, questions_file())
            .map_err(|e| fail(format!("cannot write the question file: {e}"), RULES_FIX))?;
        let mut cmd = Command::new(&self.program);
        cmd.arg("--questions")
            .arg(&file)
            .args(FIXED_ARGS)
            .env("HF_HUB_OFFLINE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(h) = &self.hf_home {
            cmd.env("HF_HOME", h);
        }
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                not_installed()
            } else {
                fail(format!("cannot start laya: {e}"), RULES_FIX)
            }
        })?;
        if let Some(mut stdin) = child.stdin.take() {
            // A command that exits early closes the pipe: its exit status says why.
            let _ = writeln!(stdin, "{text}");
        }
        let out = read_capped(child.stdout.take().expect("piped"));
        let err = read_capped(child.stderr.take().expect("piped"));
        let deadline = Instant::now() + self.timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(fail(
                        format!(
                            "laya did not answer within {} seconds",
                            self.timeout.as_secs().max(1)
                        ),
                        RULES_FIX,
                    ));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(fail(format!("cannot wait for laya: {e}"), RULES_FIX)),
            }
        };
        let (out, err) = (
            out.join().unwrap_or_default(),
            err.join().unwrap_or_default(),
        );
        if !status.success() {
            return Err(fail(
                format!("laya failed ({status}): {}", last_words(&err)),
                RULES_FIX,
            ));
        }
        let answers = parse(&out)?;
        check(&answers)?;
        Ok(answers)
    }
}

/// `answers.<id>.noul` for each question, from the first line of output. A missing answer is left
/// out, and `check` names it.
fn parse(out: &[u8]) -> Result<Vec<Judgment>, JudgeError> {
    let text = String::from_utf8_lossy(out);
    parse_line(text.lines().find(|l| !l.trim().is_empty()).unwrap_or(""))
}

/// One line of Laya's JSON output (one task) as answers; a missing answer is left out.
pub fn parse_line(line: &str) -> Result<Vec<Judgment>, JudgeError> {
    let v: Value = serde_json::from_str(line)
        .map_err(|e| fail(format!("laya's answer is not JSON: {e}"), RULES_FIX))?;
    Ok(QUESTIONS
        .iter()
        .filter_map(|q| {
            v["answers"][q.id]["noul"].as_f64().map(|p| Judgment {
                question: q.id,
                p_yes: p as f32,
            })
        })
        .collect())
}
