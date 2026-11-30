//! A decision model's yes/no judgments about the task text, and the table that turns them into a
//! verdict. The model only judges; whether to ask the user is decided in code (`decide`), so the
//! rule is visible and tested.
use serde::{Deserialize, Serialize};
use std::fmt;

pub struct Question {
    pub id: &'static str,
    /// What the model reads. The task text is the state under the key `task`.
    pub instruction: &'static str,
}

/// Four atomic questions, one judgment each (spec `2026-11-30-decision-layer.md` section 2).
pub const QUESTIONS: [Question; 4] = [
    Question {
        id: "touches_auth",
        instruction: "Does `task` change authentication, login, sessions, passwords or who is allowed to do what?",
    },
    Question {
        id: "handles_secrets",
        instruction: "Does `task` involve secrets, API keys, tokens or credentials?",
    },
    Question {
        id: "changes_data",
        instruction: "Does `task` delete, migrate or rewrite stored data or a database schema?",
    },
    Question {
        id: "changes_release",
        instruction: "Does `task` change how the software is built, released, deployed or tested in CI?",
    },
];

/// Longer task text is cut: a decision needs the gist, and a model has a token budget.
pub const MAX_TASK_CHARS: usize = 8_000;

/// The task as one line of at most `MAX_TASK_CHARS` characters; a null byte cannot be sent.
pub fn one_line(task: &str) -> Result<String, JudgeError> {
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

/// The questions as both backends send them: `id -> {"type":"noul","instructions":...}`.
pub fn questions_map() -> serde_json::Map<String, serde_json::Value> {
    QUESTIONS
        .iter()
        .map(|q| {
            (
                q.id.to_string(),
                serde_json::json!({"type": "noul", "instructions": q.instruction}),
            )
        })
        .collect()
}

/// `answers.<id>.noul` for each question. A missing answer is left out, and `check` names it.
pub fn answers_from(v: &serde_json::Value) -> Vec<Judgment> {
    QUESTIONS
        .iter()
        .filter_map(|q| {
            v["answers"][q.id]["noul"].as_f64().map(|p| Judgment {
                question: q.id,
                p_yes: p as f32,
            })
        })
        .collect()
}

/// P(yes) at or above this is a yes.
pub const YES_AT: f32 = 0.70;
/// P(yes) at or below this is a no. Between the two is unsettled.
pub const NO_AT: f32 = 0.30;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judgment {
    pub question: &'static str,
    pub p_yes: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Yes,
    No,
    Unsettled,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Yes => "yes",
            Verdict::No => "no",
            Verdict::Unsettled => "unsettled",
        }
    }
}

pub fn verdict(p_yes: f32) -> Verdict {
    if p_yes >= YES_AT {
        Verdict::Yes
    } else if p_yes <= NO_AT {
        Verdict::No
    } else {
        Verdict::Unsettled
    }
}

/// Any yes is a yes; else any unsettled is unsettled; else no. No answers at all is unsettled:
/// silence is never a no.
pub fn combine(judgments: &[Judgment]) -> Verdict {
    let mut out = if judgments.is_empty() {
        Verdict::Unsettled
    } else {
        Verdict::No
    };
    for j in judgments {
        match verdict(j.p_yes) {
            Verdict::Yes => return Verdict::Yes,
            Verdict::Unsettled => out = Verdict::Unsettled,
            Verdict::No => {}
        }
    }
    out
}

/// A backend's answers as a report keeps them, so the after-work decision reuses them and never
/// calls the model a second time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Judged {
    pub backend: String,
    pub answers: Vec<(String, f32)>,
}

impl Judged {
    pub fn new(backend: &str, judgments: &[Judgment]) -> Self {
        Self {
            backend: backend.into(),
            answers: judgments
                .iter()
                .map(|j| (j.question.to_string(), j.p_yes))
                .collect(),
        }
    }

    /// The answers for the known questions (an unknown id in an old report is dropped).
    pub fn judgments(&self) -> Vec<Judgment> {
        self.answers
            .iter()
            .filter_map(|(id, p)| {
                QUESTIONS.iter().find(|q| q.id == id).map(|q| Judgment {
                    question: q.id,
                    p_yes: *p,
                })
            })
            .collect()
    }
}

/// A failed model call: what happened in words, and what the user can do about it.
#[derive(Debug, Clone, PartialEq)]
pub struct JudgeError {
    pub what: String,
    pub fix: String,
}

impl fmt::Display for JudgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.what, self.fix)
    }
}

impl std::error::Error for JudgeError {}

/// A backend: Laya, Jev, or a fake in tests.
pub trait Judge {
    fn name(&self) -> &'static str;
    fn judge(&self, task: &str) -> Result<Vec<Judgment>, JudgeError>;
}

/// A backend's answer must hold each question exactly once, each with a probability.
pub fn check(judgments: &[Judgment]) -> Result<(), JudgeError> {
    let bad = |what: String| JudgeError {
        what,
        fix: "run igris doctor, or set decision.backend = \"rules\"".into(),
    };
    for q in &QUESTIONS {
        match judgments.iter().filter(|j| j.question == q.id).count() {
            1 => {}
            0 => {
                return Err(bad(format!(
                    "the decision model gave no answer for {}",
                    q.id
                )));
            }
            _ => return Err(bad(format!("the decision model answered {} twice", q.id))),
        }
    }
    for j in judgments {
        if !QUESTIONS.iter().any(|q| q.id == j.question) {
            return Err(bad(format!(
                "the decision model answered an unknown question {}",
                j.question
            )));
        }
        if !(0.0..=1.0).contains(&j.p_yes) {
            return Err(bad(format!(
                "the decision model gave {} for {}, which is not a probability",
                j.p_yes, j.question
            )));
        }
    }
    Ok(())
}
