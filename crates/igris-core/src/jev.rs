//! Jev (TypeSafe's hosted decision model) as the decision model, through a fixed `curl` command, so
//! the build keeps no network library. Task text leaves the machine: the user is told when Jev is
//! chosen and on every run (`NOTICE`).
//!
//! The key (decision 0013, with the owner's exception of 2026-11-30): read from the environment,
//! held in a `Secret` for the one call, handed to `curl` through stdin only (`--config -`), never
//! in the argument list, a file or a message, and overwritten afterwards. The request (task text
//! and questions) goes to `curl` through a private file that is removed after the call.
use crate::judge::{Judge, JudgeError, Judgment, answers_from, check, one_line, questions_map};
use crate::proc::{PrivateDir, RunError, run_with};
use crate::secret::Secret;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

/// The vendor's decision route (docs.typesafe.ai, read 2026-11-30; not yet called live).
pub const URL: &str = "https://api.typesafe.ai/v1/systemone";
/// A versioned id, never a floating alias like `jev-latest`: the calibration is for this one.
pub const MODEL: &str = "jev-1.14.0";
pub const KEY_VAR: &str = "TYPESAFE_API_KEY";
/// Shown at selection and on every run that uses Jev.
pub const NOTICE: &str = "decision: jev (the task text is sent to api.typesafe.ai)";

#[derive(Debug)]
pub struct JevJudge {
    pub curl: PathBuf,
    pub timeout: Duration,
    key: Secret,
}

fn fail(what: impl Into<String>, fix: &str) -> JudgeError {
    JudgeError {
        what: what.into(),
        fix: fix.into(),
    }
}

const RULES_FIX: &str = "run igris doctor, or set decision.backend = \"rules\"";

impl JevJudge {
    /// The key from `TYPESAFE_API_KEY`, or an error that says how to set it.
    pub fn from_env() -> Result<Self, JudgeError> {
        Self::with_key(std::env::var(KEY_VAR).ok())
    }

    /// A key that is missing, empty, or holds a character a curl config line cannot carry is an
    /// error here, before anything runs.
    pub fn with_key(key: Option<String>) -> Result<Self, JudgeError> {
        let key = key.map(|k| k.trim().to_string()).unwrap_or_default();
        if key.is_empty() {
            return Err(fail(
                format!("{KEY_VAR} is not set"),
                &format!(
                    "export {KEY_VAR}=<your Jev key> in the shell that runs igris, or use another decision backend"
                ),
            ));
        }
        if key.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
            return Err(fail(
                format!("{KEY_VAR} holds a character that cannot be sent"),
                "check the key; it has no quotes, backslashes or line breaks",
            ));
        }
        Ok(Self {
            curl: PathBuf::from("curl"),
            timeout: Duration::from_secs(60),
            key: Secret::new(key),
        })
    }

    fn redact(&self, text: &str) -> String {
        text.replace(self.key.expose(), "***")
    }
}

/// The vendor's `detail`: a string, or a list of validation messages.
fn detail_of(body: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(body) else {
        return String::new();
    };
    match &v["detail"] {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|i| i["msg"].as_str())
            .collect::<Vec<_>>()
            .join("; "),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

impl Judge for JevJudge {
    fn name(&self) -> &'static str {
        "jev"
    }

    fn judge(&self, task: &str) -> Result<Vec<Judgment>, JudgeError> {
        let state = one_line(task)?;
        let dir = PrivateDir::new()
            .map_err(|e| fail(format!("cannot make a private folder: {e}"), RULES_FIX))?;
        let file = dir.path().join("request.json");
        let body = json!({"model": MODEL, "state": state, "questions": questions_map()});
        std::fs::write(&file, body.to_string())
            .map_err(|e| fail(format!("cannot write the request: {e}"), RULES_FIX))?;
        // The only place the key leaves this process: one curl config line on stdin.
        let config = Secret::new(format!(
            "header = \"Authorization: Bearer {}\"\n",
            self.key.expose()
        ));
        let mut cmd = Command::new(&self.curl);
        // `-q` first: curl otherwise reads the user's `.curlrc`, which can turn certificate checks
        // off, trace the request (header included) or add a second URL.
        cmd.args([
            "-q",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--tlsv1.2",
        ])
        .arg("--max-time")
        .arg(self.timeout.as_secs().max(1).to_string())
        .args(["--config", "-", "--url", URL])
        .args(["--header", "Content-Type: application/json"])
        .args(["--user-agent", "igris"])
        .arg("--data-binary")
        .arg(format!("@{}", file.display()))
        .args(["--write-out", "\n%{http_code}"]);
        // curl's own limit is the timeout; ours is a little longer, so a hung curl is still killed.
        let ran = run_with(
            &mut cmd,
            config.expose().as_bytes(),
            self.timeout + Duration::from_secs(5),
        )
        .map_err(|e| match e {
            RunError::NotFound => fail(
                "curl was not found",
                "install curl, or set decision.backend = \"rules\" or \"laya\"",
            ),
            RunError::TimedOut => fail(
                format!(
                    "Jev did not answer within {} seconds",
                    self.timeout.as_secs().max(1)
                ),
                RULES_FIX,
            ),
            RunError::Io(e) => fail(format!("cannot run curl: {}", self.redact(&e)), RULES_FIX),
        })?;
        let text = String::from_utf8_lossy(&ran.out).into_owned();
        if !ran.status.success() {
            let err = String::from_utf8_lossy(&ran.err);
            let last = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            let last: String = self.redact(last.trim()).chars().take(200).collect();
            return Err(fail(
                format!("could not reach Jev: {last}"),
                "check the network, or set decision.backend = \"rules\" or \"laya\"",
            ));
        }
        let (reply, code) = text.rsplit_once('\n').unwrap_or(("", ""));
        let status: u16 = code.trim().parse().unwrap_or(0);
        match status {
            200 => {
                let v: Value = serde_json::from_str(reply.trim())
                    .map_err(|e| fail(format!("Jev's answer is not JSON: {e}"), RULES_FIX))?;
                let answers = answers_from(&v);
                check(&answers)?;
                Ok(answers)
            }
            401 => Err(fail(
                "Jev refused the key (401)",
                &format!("check {KEY_VAR}: it is missing, wrong or expired"),
            )),
            429 => Err(fail(
                "Jev's rate limit was reached (429)",
                "wait a little and run the task again",
            )),
            400 | 422 => {
                let detail: String = self.redact(&detail_of(reply)).chars().take(200).collect();
                Err(fail(
                    format!("Jev rejected the request ({status}): {detail}"),
                    RULES_FIX,
                ))
            }
            other => Err(fail(format!("Jev answered with status {other}"), RULES_FIX)),
        }
    }
}
