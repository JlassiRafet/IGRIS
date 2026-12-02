//! Decisions and the decision log.
//!
//! The rules backend answers the same typed questions Jev and Laya will (a choice, a score, a
//! yes/no, each with a confidence and a source), so swapping the engine later does not touch the
//! loop. Every answer is logged with the task's outcome: that log is the data for comparing
//! engines and for training Laya.

use crate::config::Config;
use crate::judge::{Judgment, Verdict, combine, verdict};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Choice,
    Score,
    Noul,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub question: String,
    pub kind: Kind,
    pub answer: String,
    pub confidence: f32,
    pub source: String,
}

/// Compile the risky-path patterns. Used by the config loader (so a bad pattern is a clear error
/// at load) and by `decide`.
pub fn risky_globs(patterns: &[String]) -> Result<GlobSet, String> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        // Case-insensitive: `Migrations/` and `.ENV` are the same folder and file on macOS and Windows.
        // The glob engine folds ASCII only, so a lowercased copy of the pattern is added as well and
        // `risky_files` also matches the lowercased path (`é` and `É`). The original stays, so a
        // range such as `[A-z]` keeps its members.
        // The original must build (a bad pattern is a clear error). Its lowercase copy is best effort:
        // folding can turn a valid range such as `[Z-a]` into a reversed one.
        let glob = |pat: &str| GlobBuilder::new(pat).case_insensitive(true).build();
        b.add(glob(p).map_err(|e| format!("bad pattern '{p}': {}", e.kind()))?);
        if let Ok(low) = glob(&p.to_lowercase()) {
            b.add(low);
        }
    }
    b.build().map_err(|e| e.to_string())
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

fn rules(question: &str, kind: Kind, answer: &str) -> Decision {
    Decision {
        question: question.into(),
        kind,
        answer: answer.into(),
        confidence: 1.0,
        source: "rules".into(),
    }
}

/// Words that start like a risky word but are not about it ("author" is not "auth").
const NOT_RISKY: [&str; 12] = [
    "author",
    "authors",
    "authored",
    "authoring",
    "authorship",
    "dropdown",
    "dropdowns",
    "droplet",
    "droplets",
    "secretary",
    "secretaries",
    "secretariat",
];

/// The changed paths that match a risky-path pattern. Patterns that cannot be read match every
/// path (fail closed), and with no paths at all they still count as one match.
pub fn risky_files(cfg: &Config, paths: &[String]) -> Vec<String> {
    match risky_globs(&cfg.policy.risky_paths) {
        Ok(set) => paths
            .iter()
            .filter(|p| {
                let low = p.to_lowercase();
                [p.as_str(), low.as_str()].into_iter().any(|p| {
                    set.is_match(p)
                        || Path::new(p)
                            .file_name()
                            .is_some_and(|n| set.is_match(Path::new(n)))
                })
            })
            .cloned()
            .collect(),
        Err(_) => vec!["(unreadable policy.risky_paths)".to_string()],
    }
}

/// Answer the four questions for `task`, given the paths the work touched (empty before the work).
pub fn decide(task: &str, cfg: &Config, paths: &[String]) -> Vec<Decision> {
    decide_with(task, cfg, paths, None)
}

/// Like `decide`, with a decision model's judgments of the task text (its name and answers). The
/// model can only raise the risk the rules found, never lower it: a yes or an unsettled answer
/// asks for approval, a no changes nothing. Each judgment is also returned as a decision, so the
/// log keeps every raw answer.
pub fn decide_with(
    task: &str,
    cfg: &Config,
    paths: &[String],
    judged: Option<(&str, &[Judgment])>,
) -> Vec<Decision> {
    let small = task.chars().count() < 80
        && words(task).any(|w| ["fix", "rename", "typo", "bump"].contains(&w.as_str()));
    // A prefix match, so "authentication" and "deployment" count; the few words that only look alike
    // are in NOT_RISKY. A task that avoids every listed word is left to the decision model.
    // A word the user listed exactly always counts, even when it is on the look-alike list.
    let risky_word = words(task).any(|w| {
        cfg.policy.risky_words.iter().any(|r| {
            let r = r.to_lowercase();
            w == r || (!NOT_RISKY.contains(&w.as_str()) && w.starts_with(&r))
        })
    });
    let risky_path = !risky_files(cfg, paths).is_empty();
    let model = judged.map(|(_, j)| combine(j));
    let high = risky_word || risky_path || matches!(model, Some(Verdict::Yes | Verdict::Unsettled));
    let source = match judged {
        Some((backend, _)) => format!("rules+{backend}"),
        None => "rules".to_string(),
    };
    let mut out = vec![
        rules("agent", Kind::Choice, &cfg.agents.builder),
        rules("tier", Kind::Choice, if small { "small" } else { "mid" }),
        Decision {
            source: source.clone(),
            ..rules("risk", Kind::Score, if high { "high" } else { "low" })
        },
        Decision {
            source,
            ..rules(
                "needs_approval",
                Kind::Noul,
                if high { "yes" } else { "no" },
            )
        },
    ];
    if let Some((backend, js)) = judged {
        out.extend(js.iter().map(|j| Decision {
            question: j.question.into(),
            kind: Kind::Noul,
            answer: verdict(j.p_yes).word().into(),
            confidence: j.p_yes.max(1.0 - j.p_yes),
            source: backend.into(),
        }));
    }
    out
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Append one JSON line; the file is never rewritten.
fn append(path: &Path, v: &Value) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut line = serde_json::to_string(v).map_err(std::io::Error::other)?;
    line.push('\n');
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

pub fn log_decision(path: &Path, task_id: &str, d: &Decision) -> std::io::Result<()> {
    append(
        path,
        &json!({"ts": now(), "task_id": task_id, "kind": "decision", "decision": d}),
    )
}

pub fn log_outcome(path: &Path, task_id: &str, outcome: &Value) -> std::io::Result<()> {
    append(
        path,
        &json!({"ts": now(), "task_id": task_id, "kind": "outcome", "outcome": outcome}),
    )
}

/// `$IGRIS_HOME`, else `~/.igris`.
pub fn igris_home_from(env: Option<OsString>, home: Option<OsString>) -> PathBuf {
    match (env.filter(|e| !e.is_empty()), home) {
        (Some(e), _) => PathBuf::from(e),
        (None, Some(h)) => PathBuf::from(h).join(".igris"),
        (None, None) => PathBuf::from(".igris"),
    }
}

pub fn igris_home() -> PathBuf {
    igris_home_from(
        std::env::var_os("IGRIS_HOME"),
        crate::platform::home().map(OsString::from),
    )
}
