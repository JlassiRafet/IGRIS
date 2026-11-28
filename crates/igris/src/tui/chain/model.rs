//! The chain's state and rules, with no drawing and no I/O: what is asked, what the defaults are,
//! what a re-scan does to the answers.
use crate::catalog::{Tool, tool};
use crate::tui::connect::{Act, is_local, methods_for};
use crate::tui::install::{Offer, install_offer, quote_cmd};
use igris_detect::{Agent, Login, Snapshot};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    /// Herdr is missing: nothing to ask until it is installed.
    #[default]
    Workspace,
    Builder,
    Reviewer,
    /// How requests reach IGRIS: a chat assistant, or the command line only.
    Assistant,
    /// How to get the `subject` agent installed (or why IGRIS cannot do it).
    Install,
    /// Make the `subject` agent ready: wait for its install, log in, check it live.
    Connect,
    /// Slice 2 ends here.
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Ready,
    /// Usable, but not proven (the login could not be read).
    Warn,
    /// The user must do something first (log in).
    Step,
    /// Listed, but cannot be chosen yet (not installed).
    Dim,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub note: String,
    pub mark: Mark,
    pub warn: Option<String>,
    /// The words of the call to action; `None` means `Use <label>`.
    pub cta: Option<String>,
}

/// What a choice asks the app to run. The model never runs anything itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// The tool's verified install command, as a background job.
    Install(&'static str),
    /// Put the tool's install command on the clipboard (it needs administrator rights).
    Copy(&'static str),
    /// The tool's live check.
    Check(&'static str),
    /// The tool's own login command, on the user's terminal.
    Attach(&'static [&'static str]),
}

/// What the install and check engines are doing for one agent (built by `State`).
#[derive(Debug, Clone, PartialEq)]
pub enum Work {
    Installing { secs: u64 },
    InstallFailed { reason: String, fix: Option<String> },
    InstallDone,
    Checking { secs: u64 },
    Passed { ms: u64 },
    CheckFailed { reason: String, fix: Option<String> },
}

pub type WorkMap = HashMap<String, Work>;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChainUi {
    pub step: Step,
    pub builder: Option<String>,
    pub reviewer: Option<String>,
    /// `cli` (no assistant) or `hermes`.
    pub assistant: Option<String>,
    /// The question the `Install` question was opened from, so Back returns to it.
    pub from: Step,
    pub cursor: usize,
    /// The agent the `Install` or `Connect` question is about.
    pub subject: Option<String>,
    /// A line shown in the note box (for example where to put an API key).
    pub hint: Option<String>,
    /// What the engines are doing; `State` sets it before every key, scan result and frame.
    pub work: WorkMap,
}

impl ChainUi {
    pub fn new() -> Self {
        Self::default()
    }
    /// After every scan: skip Workspace once Herdr is found, drop answers whose agent is gone (and
    /// every later one) unless its install is running, route to what still needs attention, and
    /// put the cursor on the default.
    pub fn settle(&mut self, snap: &Snapshot) {
        if !snap.herdr.found {
            let work = std::mem::take(&mut self.work);
            *self = Self::default();
            self.work = work;
            return;
        }
        if self.step == Step::Workspace {
            self.step = Step::Assistant;
        }
        let here = |k: &str| {
            snap.agents.iter().any(|a| a.kind == k && a.found)
                || matches!(
                    self.work.get(k),
                    Some(Work::Installing { .. } | Work::InstallDone | Work::InstallFailed { .. })
                )
        };
        if self.assistant.as_deref() == Some("hermes") && !here("hermes") {
            self.assistant = None;
            self.builder = None;
            self.reviewer = None;
            self.step = Step::Assistant;
            self.subject = None;
        } else if self.builder.as_deref().is_some_and(|b| !here(b)) {
            self.builder = None;
            self.reviewer = None;
            self.step = Step::Builder;
            self.subject = None;
        } else if self.reviewer.as_deref().is_some_and(|r| !here(r)) {
            self.reviewer = None;
            self.step = Step::Reviewer;
            self.subject = None;
        }
        if self.step == Step::Install
            && self
                .subject
                .as_deref()
                .is_some_and(|k| snap.agents.iter().any(|a| a.kind == k && a.found))
        {
            // It was installed by hand and the scan found it: back to the list.
            self.subject = None;
            self.step = self.from;
        }
        self.route(snap);
        self.reset_cursor(snap);
    }

    /// When both questions are answered, the first agent that still needs something becomes the
    /// `Connect` question; with none, the chain is at its end.
    fn route(&mut self, snap: &Snapshot) {
        if self.assistant.is_none()
            || self.builder.is_none()
            || self.reviewer.is_none()
            || self.step == Step::Install
        {
            return;
        }
        let ids = [
            self.assistant.clone().filter(|a| a != "cli"),
            self.builder.clone(),
            self.reviewer.clone(),
        ];
        let assistant = self.assistant.as_deref();
        match ids.into_iter().flatten().find(|k| {
            if Some(k.as_str()) == assistant {
                self.assistant_needs_attention(snap, k)
            } else {
                self.needs_attention(snap, k)
            }
        }) {
            Some(k) => {
                self.step = Step::Connect;
                self.subject = Some(k);
            }
            None => {
                self.step = Step::End;
                self.subject = None;
            }
        }
    }

    /// The chosen chat assistant. Detection never reads Hermes's login (it is always unknown), so
    /// the assistant is ready when it is found and has a model provider, the same test as its row.
    /// Running, failed and passed work counts as for an agent.
    fn assistant_needs_attention(&self, snap: &Snapshot, kind: &str) -> bool {
        match self.work.get(kind) {
            Some(Work::Passed { .. }) => false,
            Some(_) => true,
            None => !(snap.hermes.found && snap.hermes.provider.is_some()),
        }
    }

    /// An agent needs attention while it installs or failed to, or when it is installed but not
    /// proven and the catalog has a way to prove it (a login method or a live check).
    fn needs_attention(&self, snap: &Snapshot, kind: &str) -> bool {
        match self.work.get(kind) {
            Some(Work::Passed { .. }) => false,
            Some(_) => true,
            None => snap
                .agents
                .iter()
                .find(|a| a.kind == kind)
                .is_some_and(|a| {
                    !is_ready(a)
                        && tool(kind).is_some_and(|t| !a.found || !methods_for(t, snap).is_empty())
                }),
        }
    }

    /// A re-scan: like `settle`, but the cursor stays on the agent the user moved to when the
    /// question is the same and that agent is still installed.
    pub fn resettle(&mut self, snap: &Snapshot, prev: &Snapshot) {
        let step = self.step;
        let under = self.choices(prev).get(self.cursor).map(|c| c.id.clone());
        self.settle(snap);
        if self.step != step {
            return;
        }
        let at = under.and_then(|id| {
            self.choices(snap)
                .iter()
                .position(|c| c.id == id && c.mark != Mark::Dim)
        });
        if let Some(at) = at {
            self.cursor = at;
        }
    }

    /// On the default; with none (nothing is verified) on the first installed agent, and for the
    /// reviewer on one that is not the builder. Never a silent choice: this only places the cursor.
    fn reset_cursor(&mut self, snap: &Snapshot) {
        if self.step == Step::Assistant {
            self.cursor = self.default_index(snap).unwrap_or(0);
            return;
        }
        if !matches!(self.step, Step::Builder | Step::Reviewer) {
            self.cursor = 0;
            return;
        }
        let v = ordered(snap);
        let builder = self.builder.as_deref();
        let other = (self.step == Step::Reviewer)
            .then(|| {
                v.iter()
                    .position(|a| a.found && Some(a.kind.as_str()) != builder)
            })
            .flatten();
        let last = v.len().saturating_sub(1);
        self.cursor = self.default_index(snap).or(other).unwrap_or(0).min(last);
    }

    /// The options of the active question: installed agents first, then the missing ones (dim).
    pub fn choices(&self, snap: &Snapshot) -> Vec<Choice> {
        match self.step {
            Step::Builder | Step::Reviewer => self.agent_choices(snap),
            Step::Workspace if !snap.herdr.found => match self.work.get("herdr") {
                Some(Work::Installing { .. } | Work::InstallDone) => vec![],
                w => tool("herdr").map_or_else(Vec::new, |t| {
                    let mut v = install_choices(t, matches!(w, Some(Work::InstallFailed { .. })));
                    v.retain(|c| c.id != "another");
                    v
                }),
            },
            Step::Install => match self.subject.as_deref().and_then(tool) {
                Some(t) => install_choices(t, false),
                None => vec![],
            },
            Step::Connect => self.connect_choices(snap),
            Step::Assistant => self.assistant_choices(snap),
            Step::Workspace | Step::End => vec![],
        }
    }

    fn agent_choices(&self, snap: &Snapshot) -> Vec<Choice> {
        ordered(snap)
            .into_iter()
            .map(|a| {
                let (note, mark, mut warn) = status(a);
                let same = self.step == Step::Reviewer && self.builder.as_deref() == Some(&a.kind);
                if same && warn.is_none() {
                    warn = Some("same agent, new session".to_string());
                }
                Choice {
                    id: a.kind.clone(),
                    label: name(&a.kind),
                    note: note.to_string(),
                    mark,
                    warn,
                    cta: (!a.found).then(|| {
                        let n = name(&a.kind);
                        match tool(&a.kind).map(install_offer) {
                            Some(Offer::Run(_) | Offer::Copy(_) | Offer::Script(_)) => {
                                format!("Install {n}")
                            }
                            _ => format!("How to install {n}"),
                        }
                    }),
                }
            })
            .collect()
    }

    /// The chat assistants first (Hermes Agent with how it is set up, OpenClaw not supported yet),
    /// then the answer without one, which stays the last row so the chat assistants are seen first.
    fn assistant_choices(&self, snap: &Snapshot) -> Vec<Choice> {
        let hermes = tool("hermes");
        let hermes_name = name("hermes");
        let found = snap.hermes.found;
        let (note, mark) = match (found, snap.hermes.provider.as_deref()) {
            (false, _) => ("not installed".to_string(), Mark::Dim),
            (true, None) => ("needs a step: set a model provider".to_string(), Mark::Step),
            (true, Some(p)) => {
                let kind = if hermes.is_some_and(|t| is_local(t, snap)) {
                    "local"
                } else {
                    "hosted"
                };
                (format!("ready · {kind} model ({p})"), Mark::Ready)
            }
        };
        let cta = (!found).then(|| match hermes.map(install_offer) {
            Some(Offer::Run(_) | Offer::Copy(_) | Offer::Script(_)) => {
                format!("Install {hermes_name}")
            }
            _ => format!("How to install {hermes_name}"),
        });
        vec![
            Choice {
                id: "hermes".into(),
                label: hermes_name,
                note,
                mark,
                warn: None,
                cta,
            },
            Choice {
                id: "openclaw".into(),
                label: name("openclaw"),
                note: "not supported yet".into(),
                mark: Mark::Dim,
                warn: None,
                cta: None,
            },
            Choice {
                id: "cli".into(),
                label: TERMINAL_ONLY.into(),
                note: "no chat app: you start tasks with igris run".into(),
                mark: Mark::Ready,
                warn: None,
                cta: Some("Use the terminal only".into()),
            },
        ]
    }

    /// What can be done for the `Connect` subject: wait, retry a failed install, or choose another.
    fn connect_choices(&self, snap: &Snapshot) -> Vec<Choice> {
        let Some(k) = self.subject.as_deref() else {
            return vec![];
        };
        let Some(t) = tool(k) else {
            return vec![];
        };
        match self.work.get(k) {
            Some(Work::Installing { .. } | Work::InstallDone | Work::Checking { .. }) => vec![],
            Some(Work::InstallFailed { .. }) => install_choices(t, true),
            w => {
                let mut v = Vec::new();
                if matches!(w, Some(Work::CheckFailed { .. })) {
                    v.push(pick(
                        "recheck",
                        "Check again".to_string(),
                        "runs the live check once more".to_string(),
                        Some("Check again".to_string()),
                    ));
                }
                for (i, r) in methods_for(t, snap).iter().enumerate() {
                    let cta = match r.act {
                        // "Check again" is already the first row after a failed check.
                        Act::Check if matches!(w, Some(Work::CheckFailed { .. })) => continue,
                        Act::Check => format!("Check {}", t.name),
                        Act::Attach(_) => r.label.to_string(),
                        Act::Env(_) => "Show how".to_string(),
                        Act::Store(_) => continue, // masked key entry comes with paste handling
                    };
                    v.push(pick(
                        &format!("method:{i}"),
                        r.label.to_string(),
                        r.hint.to_string(),
                        Some(cta),
                    ));
                }
                v.push(another());
                v
            }
        }
    }

    /// Builder: Claude Code when it is ready, else the first ready agent. Reviewer: a ready agent
    /// that is not the builder, else the builder. Never an agent that is logged out or unverified.
    pub fn default_index(&self, snap: &Snapshot) -> Option<usize> {
        let v = ordered(snap);
        match self.step {
            Step::Builder => v
                .iter()
                .position(|a| is_ready(a) && a.kind == "claude")
                .or_else(|| v.iter().position(|a| is_ready(a))),
            Step::Reviewer => {
                let b = self.builder.as_deref();
                v.iter()
                    .position(|a| is_ready(a) && Some(a.kind.as_str()) != b)
                    .or_else(|| {
                        v.iter()
                            .position(|a| is_ready(a) && Some(a.kind.as_str()) == b)
                    })
            }
            Step::Assistant => {
                let c = self.assistant_choices(snap);
                c.iter()
                    .position(|c| c.id == "hermes" && c.mark == Mark::Ready)
                    .or_else(|| c.iter().position(|c| c.id == "cli"))
            }
            _ => None,
        }
    }

    /// Answer the active question with the highlighted option. Returns what the app should run.
    pub fn enter(&mut self, snap: &Snapshot) -> Option<Want> {
        match self.step {
            Step::Builder | Step::Reviewer => {
                let v = ordered(snap);
                let a = *v.get(self.cursor)?;
                if a.found || self.installing(&a.kind) {
                    self.answer(&a.kind, snap);
                } else {
                    self.from = self.step;
                    self.step = Step::Install;
                    self.subject = Some(a.kind.clone());
                    self.cursor = 0;
                }
                None
            }
            Step::Workspace | Step::Install | Step::Connect => {
                let c = self.choices(snap).get(self.cursor)?.clone();
                let id = self.subject.as_deref().or(Some("herdr")).and_then(tool)?.id;
                match c.id.as_str() {
                    "install" => {
                        if self.step == Step::Install {
                            self.answer(id, snap);
                        }
                        Some(Want::Install(id))
                    }
                    "retry" => Some(Want::Install(id)),
                    "copy" => Some(Want::Copy(id)),
                    "recheck" => Some(Want::Check(id)),
                    m if m.starts_with("method:") => {
                        let i: usize = m["method:".len()..].parse().ok()?;
                        match methods_for(tool(id)?, snap).get(i)?.act {
                            Act::Check => Some(Want::Check(id)),
                            Act::Attach(argv) => Some(Want::Attach(argv)),
                            Act::Env(name) => {
                                self.hint = Some(env_hint(tool(id)?, name));
                                None
                            }
                            Act::Store(_) => None,
                        }
                    }
                    "another" => {
                        self.back(snap);
                        None
                    }
                    _ => None,
                }
            }
            Step::Assistant => {
                let c = self.choices(snap).get(self.cursor)?.clone();
                match (c.id.as_str(), c.mark) {
                    ("cli", _) => self.answer("cli", snap),
                    ("hermes", Mark::Dim) => {
                        self.from = Step::Assistant;
                        self.step = Step::Install;
                        self.subject = Some("hermes".to_string());
                        self.cursor = 0;
                    }
                    ("hermes", _) => self.answer("hermes", snap),
                    _ => {}
                }
                None
            }
            Step::End => None,
        }
    }

    fn installing(&self, kind: &str) -> bool {
        matches!(
            self.work.get(kind),
            Some(Work::Installing { .. } | Work::InstallDone | Work::InstallFailed { .. })
        )
    }

    /// Record `kind` as the answer of the active question and go to the next one.
    fn answer(&mut self, kind: &str, snap: &Snapshot) {
        let at = if self.step == Step::Install {
            self.from
        } else {
            self.step
        };
        if at == Step::Assistant {
            self.assistant = Some(kind.to_string());
            self.step = Step::Builder;
        } else if self.builder.is_none() {
            self.builder = Some(kind.to_string());
            self.step = Step::Reviewer;
        } else {
            self.reviewer = Some(kind.to_string());
            self.step = Step::End;
        }
        self.subject = None;
        self.route(snap);
        self.reset_cursor(snap);
    }

    /// One step back; the answer of the step landed on, and every later one, is cleared. From an
    /// install or connect question it goes back to choose another agent.
    pub fn back(&mut self, snap: &Snapshot) {
        match self.step {
            Step::Reviewer => {
                self.builder = None;
                self.reviewer = None;
                self.step = Step::Builder;
            }
            Step::Builder => {
                self.assistant = None;
                self.builder = None;
                self.reviewer = None;
                self.step = Step::Assistant;
            }
            Step::End => {
                self.reviewer = None;
                self.step = Step::Reviewer;
            }
            Step::Install => {
                self.step = self.from;
                self.subject = None;
            }
            Step::Connect => {
                let subject = self.subject.take();
                if subject.is_some() && subject.as_deref() == self.assistant.as_deref() {
                    self.assistant = None;
                    self.builder = None;
                    self.reviewer = None;
                    self.step = Step::Assistant;
                } else if subject.is_some() && subject == self.builder {
                    self.builder = None;
                    self.reviewer = None;
                    self.step = Step::Builder;
                } else {
                    self.reviewer = None;
                    self.step = Step::Reviewer;
                }
            }
            Step::Workspace | Step::Assistant => {}
        }
        self.reset_cursor(snap);
    }

    /// The answered questions as (label, answer, status), oldest first.
    pub fn history(&self, snap: &Snapshot) -> Vec<(String, String, String)> {
        let mut h = Vec::new();
        if snap.herdr.found {
            let v = snap.herdr.version.as_deref().unwrap_or("");
            h.push((
                "Workspace".to_string(),
                format!("Herdr {v}").trim_end().to_string(),
                "ready".to_string(),
            ));
        }
        let state_of = |kind: &str| match self.work.get(kind) {
            Some(Work::Installing { secs }) => format!("installing {}", clock(*secs)),
            Some(Work::InstallDone) => "installed, scanning".to_string(),
            Some(Work::InstallFailed { .. }) => "install failed".to_string(),
            Some(Work::Checking { secs }) => format!("checking {}", clock(*secs)),
            Some(Work::Passed { ms }) => format!("replied in {:.1} s", *ms as f64 / 1000.0),
            Some(Work::CheckFailed { .. }) => "check failed".to_string(),
            None => snap
                .agents
                .iter()
                .find(|a| a.kind == kind)
                .map_or("not installed", |a| status(a).0)
                .to_string(),
        };
        match self.assistant.as_deref() {
            Some("cli") => h.push((
                "Assistant".to_string(),
                TERMINAL_ONLY.to_string(),
                "no chat app".to_string(),
            )),
            Some(k) => h.push(("Assistant".to_string(), name(k), state_of(k))),
            None => {}
        }
        if let Some(b) = &self.builder {
            h.push(("Builder".to_string(), name(b), state_of(b)));
        }
        if let Some(r) = &self.reviewer {
            let s = if self.builder.as_ref() == Some(r) {
                "same agent, new session".to_string()
            } else {
                state_of(r)
            };
            h.push(("Reviewer".to_string(), name(r), s));
        }
        // The decision layer is not a question while only the built-in rules can be chosen.
        if self.reviewer.is_some() {
            h.push((
                "Decision".to_string(),
                "Rules".to_string(),
                "built in".to_string(),
            ));
        }
        h
    }

    /// A dim line for a question with nothing to pick because the app is working: an install or a
    /// live check that is running.
    pub fn wait_line(&self, _snap: &Snapshot) -> Option<String> {
        let k = self.subject.as_deref().or(match self.step {
            Step::Workspace => Some("herdr"),
            _ => None,
        })?;
        let n = name(k);
        match self.work.get(k)? {
            Work::Installing { secs } => Some(format!(
                "Installing {n}: {}. This moves on by itself when the scan finds it.",
                clock(*secs)
            )),
            Work::Checking { secs } => Some(format!(
                "Checking {n}: {}. A live call to the agent can take a minute.",
                clock(*secs)
            )),
            _ => None,
        }
    }

    /// The three lines of a failed check or install: what happened, what stayed unchanged, the fix.
    fn failure(&self, k: &str) -> Option<String> {
        let (reason, unchanged, fix) = match self.work.get(k)? {
            Work::CheckFailed { reason, fix } => (reason, "no setting was changed.", fix),
            Work::InstallFailed { reason, fix } => (
                reason,
                "IGRIS changed no setting; the installer may have left files.",
                fix,
            ),
            _ => return None,
        };
        let mut text = format!("{}: {}\nUnchanged: {unchanged}", name(k), sentence(reason));
        if let Some(f) = fix {
            text.push_str(&format!("\nFix: {f}"));
        }
        Some(text)
    }

    /// What stops the chain on this step, in words, with the tool's documented install command.
    pub fn blocker(&self, snap: &Snapshot) -> Option<String> {
        match self.step {
            // A command that can run is on the option row, so no box repeats it; a failed run is
            // the exception, because the row cannot say why it failed.
            Step::Workspace
                if tool("herdr").is_some_and(|t| matches!(install_offer(t), Offer::Run(_))) =>
            {
                self.failure("herdr")
            }
            Step::Workspace => Some(format!(
                "Herdr is not installed. Install it, then press r to re-scan. {}",
                install_line("herdr")
            )),
            Step::Connect => {
                let failure = self.failure(self.subject.as_deref()?);
                match (failure, &self.hint) {
                    (Some(f), Some(h)) => Some(format!("{f}\n{h}")),
                    (Some(f), None) => Some(f),
                    (None, h) => h.clone(),
                }
            }
            Step::Install => {
                let t = self.subject.as_deref().and_then(tool)?;
                match install_offer(t) {
                    Offer::None => Some(format!(
                        "{} has no install command IGRIS can verify{}{} Install it yourself, then press r to re-scan.",
                        t.name,
                        t.no_install_reason
                            .map_or(".".to_string(), |why| format!(": {why}.")),
                        if t.docs.is_empty() {
                            String::new()
                        } else {
                            format!(" See {}.", t.docs)
                        }
                    )),
                    Offer::Copy(cmd) => Some(format!(
                        "{} needs administrator rights: run this yourself, then press r to re-scan. {cmd}",
                        t.name
                    )),
                    Offer::Script(line) => Some(format!(
                        "{} installs with a script from its vendor: run this yourself, then press r to re-scan. {line}",
                        t.name
                    )),
                    Offer::Run(_) => None,
                }
            }
            Step::Builder | Step::Reviewer if !snap.agents.iter().any(|a| a.found) => {
                Some(format!(
                    "No coding agent is installed. Install one, then press r to re-scan. {}",
                    install_line("claude")
                ))
            }
            _ => None,
        }
    }
}

fn pick(id: &str, label: String, note: String, cta: Option<String>) -> Choice {
    Choice {
        id: id.to_string(),
        label,
        note,
        mark: Mark::Warn,
        warn: None,
        cta,
    }
}

fn another() -> Choice {
    pick(
        "another",
        "Choose another agent".to_string(),
        String::new(),
        Some("Choose another agent".to_string()),
    )
}

/// What can be done about installing `t`: run its verified command in the background, copy it when
/// it needs administrator rights, or neither when IGRIS has no verified command (then only
/// "Choose another agent"). After a failure the run is offered again as "Try again".
pub fn install_choices(t: &Tool, failed: bool) -> Vec<Choice> {
    let mut v = Vec::new();
    match install_offer(t) {
        Offer::Run(argv) if failed => v.push(pick(
            "retry",
            "Try again".to_string(),
            quote_cmd(argv),
            Some("Try again".to_string()),
        )),
        Offer::Run(argv) => v.push(pick(
            "install",
            format!("Install {} in the background", t.name),
            quote_cmd(argv),
            Some(format!("Install {}", t.name)),
        )),
        Offer::Copy(cmd) => v.push(pick(
            "copy",
            "Copy the command".to_string(),
            format!("needs administrator rights: {cmd}"),
            Some("Copy the command".to_string()),
        )),
        Offer::Script(_) => v.push(pick(
            "copy",
            "Copy the command".to_string(),
            "the vendor's script: you run it, the line is below".to_string(),
            Some("Copy the command".to_string()),
        )),
        Offer::None => {}
    }
    v.push(another());
    v
}

/// Where an API key goes: the agent reads it from the environment IGRIS starts in, so the user
/// sets it, opens a new terminal, starts igris there and re-scans.
fn env_hint(t: &Tool, name: &str) -> String {
    let line = if cfg!(windows) {
        format!("setx {name} \"<your key>\"")
    } else {
        format!("export {name}=<your key>")
    };
    format!(
        "{} reads its key from {name}. Add `{line}` to your shell profile, open a new terminal, start igris there and press r to re-scan.",
        t.name
    )
}

/// `reason` as a sentence: one trailing full stop.
fn sentence(reason: &str) -> String {
    format!("{}.", reason.trim_end_matches('.'))
}

fn clock(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

pub fn name(kind: &str) -> String {
    tool(kind).map_or_else(|| kind.to_string(), |t| t.name.to_string())
}

/// The documented install command (shown, never run here), the vendor's script line for this
/// platform, or the docs page when there is none: the same offer the Enter key leads to.
fn install_line(id: &str) -> String {
    let Some(t) = tool(id) else {
        return String::new();
    };
    match install_offer(t) {
        Offer::Run(argv) => format!("Install command: {}", quote_cmd(argv)),
        Offer::Copy(cmd) => format!("Needs administrator rights, run it yourself: {cmd}"),
        Offer::Script(line) => format!("Install with the vendor's script, run it yourself: {line}"),
        Offer::None => format!("See {}", t.docs),
    }
}

/// How many agents that are not installed are listed: the recommended ones (the rest come with
/// the install step, as "More...").
const MISSING_LISTED: usize = 3;

/// The assistant answer for a user who starts tasks themselves: no chat app.
const TERMINAL_ONLY: &str = "Terminal only";

/// Installed agents first, then up to three missing ones; the recommended kinds lead each group
/// (Claude Code, Codex, Gemini), the others keep the scan's order.
fn ordered(snap: &Snapshot) -> Vec<&Agent> {
    // Installed agents first and the one most likely to work at the top: ready, then login not
    // verified, then needs a login. Inside each the recommended three lead, then the agents IGRIS
    // can help install, then the rest in catalog order. Missing agents keep only the last two keys.
    let rank = |a: &Agent| match a.kind.as_str() {
        "claude" => 0,
        "codex" => 1,
        "gemini" => 2,
        k if tool(k).is_some_and(|t| install_offer(t) != Offer::None) => 3,
        _ => 4,
    };
    let state = |a: &Agent| {
        if !a.found {
            return 0;
        }
        match a.login {
            Login::LoggedIn => 0,
            Login::Unknown => 1,
            Login::LoggedOut => 2,
        }
    };
    let mut v: Vec<&Agent> = snap.agents.iter().collect();
    v.sort_by_key(|a| (!a.found, state(a), rank(a)));
    let installed = v.iter().filter(|a| a.found).count();
    v.truncate(installed + MISSING_LISTED);
    v
}

fn is_ready(a: &Agent) -> bool {
    a.found && a.login == Login::LoggedIn
}

/// Status words (setup flow v2), the row's mark and the warning a chosen row carries.
fn status(a: &Agent) -> (&'static str, Mark, Option<String>) {
    if !a.found {
        return ("not installed", Mark::Dim, None);
    }
    match a.login {
        Login::LoggedIn => ("ready", Mark::Ready, None),
        Login::Unknown => ("installed · login unverified", Mark::Warn, None),
        Login::LoggedOut => (
            "needs a step: log in",
            Mark::Step,
            Some(
                "log in before the first task: the check in Verify fails until you do".to_string(),
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::tools_screen::tests::snap;
    use igris_detect::Login::{LoggedIn, LoggedOut, Unknown};

    fn ready() -> Snapshot {
        snap(&[("claude", true, LoggedIn), ("codex", true, LoggedIn)])
    }

    /// The chain on its first question, the Assistant.
    fn at_assistant(s: &Snapshot) -> ChainUi {
        let mut u = ChainUi::new();
        u.settle(s);
        u
    }

    /// The chain on the Builder question: the Assistant question answered with its default.
    fn started(s: &Snapshot) -> ChainUi {
        let mut u = at_assistant(s);
        assert_eq!(u.step, Step::Assistant);
        u.enter(s);
        u
    }

    fn with_hermes(mut s: Snapshot, provider: Option<&str>) -> Snapshot {
        s.hermes.found = true;
        s.hermes.provider = provider.map(str::to_string);
        s
    }

    fn hermes_machine(provider: Option<&str>, login: Login) -> Snapshot {
        with_hermes(
            snap(&[
                ("claude", true, LoggedIn),
                ("codex", true, LoggedIn),
                ("hermes", true, login),
            ]),
            provider,
        )
    }

    /// Answer the Builder and Reviewer questions with their defaults.
    fn finish_agents(u: &mut ChainUi, s: &Snapshot) {
        u.enter(s);
        u.enter(s);
    }

    #[test]
    fn the_assistant_is_the_first_question_after_the_workspace() {
        let s = ready();
        let u = at_assistant(&s);
        assert_eq!(u.step, Step::Assistant);
        assert_eq!(
            labels(&u, &s),
            ["Hermes Agent", "OpenClaw", "Terminal only"],
            "the chat assistants lead; answering without one is the last row"
        );
        let h = u.history(&s);
        assert_eq!(h.len(), 1, "only the workspace is answered: {h:?}");
    }

    #[test]
    fn decision_is_a_history_line_after_the_reviewer_never_a_question() {
        let s = ready();
        let mut u = started(&s);
        assert_eq!(u.step, Step::Builder);
        assert!(u.history(&s).iter().all(|(q, _, _)| q != "Decision"));
        u.enter(&s);
        assert_eq!(u.step, Step::Reviewer);
        assert!(u.history(&s).iter().all(|(q, _, _)| q != "Decision"));
        u.enter(&s);
        assert_eq!(u.step, Step::End);
        let h = u.history(&s);
        let order: Vec<&str> = h.iter().map(|(q, _, _)| q.as_str()).collect();
        assert_eq!(
            order,
            ["Workspace", "Assistant", "Builder", "Reviewer", "Decision"]
        );
        let d = h.iter().find(|(q, _, _)| q == "Decision").unwrap();
        assert_eq!((d.1.as_str(), d.2.as_str()), ("Rules", "built in"));
    }

    #[test]
    fn cli_only_is_the_default_without_hermes_and_leads_to_the_builder() {
        let s = ready();
        let mut u = at_assistant(&s);
        let d = u.default_index(&s).expect("a default");
        assert_eq!(u.choices(&s)[d].id, "cli");
        assert_eq!(u.cursor, d);
        assert_eq!(u.enter(&s), None);
        assert_eq!(
            (u.step, u.assistant.as_deref()),
            (Step::Builder, Some("cli"))
        );
        let h = u.history(&s);
        let a = h.iter().find(|(q, _, _)| q == "Assistant").unwrap();
        assert_eq!(
            (a.1.as_str(), a.2.as_str()),
            ("Terminal only", "no chat app")
        );
    }

    #[test]
    fn a_hosted_hermes_is_the_default_and_the_chain_goes_on_to_the_builder() {
        let s = hermes_machine(Some("anthropic"), LoggedIn);
        let mut u = at_assistant(&s);
        let c = u.choices(&s);
        let d = u.default_index(&s).unwrap();
        assert_eq!(c[d].id, "hermes");
        assert_eq!(c[d].mark, Mark::Ready);
        assert!(
            c[d].note.contains("hosted") && c[d].note.contains("anthropic"),
            "{:?}",
            c[d].note
        );
        u.enter(&s);
        assert_eq!(
            (u.step, u.assistant.as_deref()),
            (Step::Builder, Some("hermes"))
        );
        finish_agents(&mut u, &s);
        assert_eq!(u.step, Step::End, "a ready Hermes needs nothing more");
    }

    #[test]
    fn a_configured_hermes_is_ready_when_its_login_cannot_be_read() {
        // Production detection never reads Hermes's login: it is always `Unknown`.
        let s = hermes_machine(Some("anthropic"), Login::Unknown);
        let mut u = at_assistant(&s);
        let d = u.default_index(&s).unwrap();
        assert_eq!(u.choices(&s)[d].id, "hermes");
        u.enter(&s);
        finish_agents(&mut u, &s);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::End, None),
            "a Hermes the row marks ready must not open Connect"
        );
    }

    #[test]
    fn a_failed_check_of_a_configured_hermes_still_opens_connect() {
        let s = hermes_machine(Some("anthropic"), Login::Unknown);
        let mut u = at_assistant(&s);
        u.enter(&s);
        u.work.insert(
            "hermes".into(),
            Work::CheckFailed {
                reason: "no reply".into(),
                fix: None,
            },
        );
        finish_agents(&mut u, &s);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::Connect, Some("hermes")),
            "failed work is kept whatever the provider says"
        );
    }

    #[test]
    fn a_local_hermes_says_which_local_provider() {
        let s = hermes_machine(Some("ollama"), LoggedIn);
        let u = at_assistant(&s);
        let c = u.choices(&s);
        let h = c.iter().find(|c| c.id == "hermes").unwrap();
        assert!(
            h.note.contains("local") && h.note.contains("ollama"),
            "{:?}",
            h.note
        );
    }

    #[test]
    fn hermes_without_a_provider_is_connected_after_the_agents_and_is_never_the_default() {
        let s = hermes_machine(None, Login::Unknown);
        let mut u = at_assistant(&s);
        let c = u.choices(&s);
        let h = c.iter().position(|c| c.id == "hermes").unwrap();
        assert_eq!(c[h].mark, Mark::Step);
        assert_ne!(u.default_index(&s), Some(h));
        u.cursor = h;
        u.enter(&s);
        assert_eq!(
            u.step,
            Step::Builder,
            "the connect question queues behind the agents"
        );
        finish_agents(&mut u, &s);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::Connect, Some("hermes"))
        );
        u.back(&s);
        assert_eq!(
            (
                u.step,
                u.assistant.clone(),
                u.builder.clone(),
                u.reviewer.clone()
            ),
            (Step::Assistant, None, None, None),
            "going back to the first question clears everything after it"
        );
    }

    #[test]
    fn a_missing_hermes_opens_its_install_question_and_back_returns_to_the_assistant() {
        let s = ready();
        let mut u = at_assistant(&s);
        let h = u.choices(&s).iter().position(|c| c.id == "hermes").unwrap();
        assert_eq!(u.choices(&s)[h].mark, Mark::Dim);
        u.cursor = h;
        u.enter(&s);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::Install, Some("hermes"))
        );
        u.back(&s);
        assert_eq!((u.step, u.assistant.clone()), (Step::Assistant, None));
    }

    #[test]
    fn openclaw_is_listed_but_cannot_be_chosen() {
        let s = ready();
        let mut u = at_assistant(&s);
        let o = u
            .choices(&s)
            .iter()
            .position(|c| c.id == "openclaw")
            .unwrap();
        assert_eq!(u.choices(&s)[o].mark, Mark::Dim);
        assert_eq!(u.choices(&s)[o].note, "not supported yet");
        u.cursor = o;
        assert_eq!(u.enter(&s), None);
        assert_eq!((u.step, u.assistant.clone()), (Step::Assistant, None));
    }

    #[test]
    fn one_agent_only_is_builder_and_reviewer_after_the_assistant() {
        let s = snap(&[("claude", true, LoggedIn)]);
        let mut u = at_assistant(&s);
        u.enter(&s);
        assert_eq!(u.step, Step::Builder);
        finish_agents(&mut u, &s);
        assert_eq!(u.step, Step::End);
        assert_eq!(u.builder, u.reviewer);
    }

    #[test]
    fn back_walks_end_reviewer_builder_assistant_clearing_each_answer() {
        let s = ready();
        let mut u = started(&s);
        finish_agents(&mut u, &s);
        assert_eq!(u.step, Step::End);
        u.back(&s);
        assert_eq!((u.step, u.reviewer.clone()), (Step::Reviewer, None));
        u.back(&s);
        assert_eq!((u.step, u.builder.clone()), (Step::Builder, None));
        assert_eq!(u.assistant.as_deref(), Some("cli"));
        u.back(&s);
        assert_eq!((u.step, u.assistant.clone()), (Step::Assistant, None));
    }

    #[test]
    fn a_rescan_that_loses_hermes_reopens_the_assistant_question_and_clears_the_rest() {
        let s = hermes_machine(Some("anthropic"), LoggedIn);
        let mut u = at_assistant(&s);
        u.enter(&s);
        finish_agents(&mut u, &s);
        assert_eq!(u.assistant.as_deref(), Some("hermes"));
        let gone = ready();
        u.settle(&gone);
        assert_eq!(
            (
                u.step,
                u.assistant.clone(),
                u.builder.clone(),
                u.reviewer.clone()
            ),
            (Step::Assistant, None, None, None)
        );
    }

    #[test]
    fn b1_three_questions_finish_on_three_enters() {
        let s = ready();
        let mut u = started(&s);
        assert_eq!(u.step, Step::Builder);
        let d = u.default_index(&s).unwrap();
        assert_eq!(u.choices(&s)[d].id, "claude");
        assert_eq!(u.cursor, d);
        u.enter(&s);
        assert_eq!(
            (u.step, u.builder.as_deref()),
            (Step::Reviewer, Some("claude"))
        );
        let d = u.default_index(&s).unwrap();
        assert_eq!(u.choices(&s)[d].id, "codex");
        assert_eq!(u.cursor, d);
        u.enter(&s);
        assert_eq!((u.step, u.reviewer.as_deref()), (Step::End, Some("codex")));
        assert_eq!(u.assistant.as_deref(), Some("cli"));
        assert_eq!(
            u.history(&s).len(),
            5,
            "workspace, assistant, builder, reviewer, decision"
        );
    }

    #[test]
    fn b2_one_agent_is_both_builder_and_reviewer_with_a_neutral_note() {
        let s = snap(&[("claude", true, LoggedIn)]);
        let mut u = started(&s);
        u.enter(&s);
        assert_eq!(u.step, Step::Reviewer);
        let c = u.choices(&s);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].warn.as_deref(), Some("same agent, new session"));
        assert_ne!(c[0].mark, Mark::Warn);
        u.enter(&s);
        assert_eq!(u.step, Step::End);
    }

    #[test]
    fn w4_none_installed_has_no_default_and_a_blocker() {
        let s = snap(&[("claude", false, LoggedOut), ("codex", false, LoggedOut)]);
        let mut u = started(&s);
        assert_eq!(u.step, Step::Builder);
        assert!(u.choices(&s).iter().all(|c| c.mark == Mark::Dim));
        assert_eq!(u.default_index(&s), None);
        let b = u.blocker(&s).unwrap();
        assert!(b.contains("No coding agent is installed"), "{b}");
        let t = tool("claude").unwrap();
        let line = crate::tui::install::script_line(t, cfg!(windows)).unwrap();
        assert!(
            b.contains(line),
            "the box shows the same line Enter will offer: {b}"
        );
        assert!(
            !b.contains(t.docs),
            "no docs link when a script line exists: {b}"
        );
        u.enter(&s);
        assert_eq!(u.builder, None, "a missing agent is never chosen as it is");
        assert_eq!(
            u.step,
            Step::Install,
            "it opens its install question instead"
        );
    }

    #[test]
    fn w3_logged_out_agent_is_never_the_default() {
        let s = snap(&[("claude", true, LoggedOut), ("codex", true, LoggedIn)]);
        let mut u = started(&s);
        let c = u.choices(&s);
        assert_eq!(c[u.default_index(&s).unwrap()].id, "codex");
        let at = c.iter().position(|c| c.id == "claude").unwrap();
        assert_eq!(c[at].note, "needs a step: log in");
        assert!(c[at].warn.is_some());
        assert_eq!(c[at].mark, Mark::Step);
        u.cursor = at;
        u.enter(&s);
        assert_eq!(u.builder.as_deref(), Some("claude"));
    }

    #[test]
    fn a_missing_herdr_keeps_the_chain_on_workspace() {
        let mut s = ready();
        s.herdr.found = false;
        s.herdr.version = None;
        let mut u = ChainUi::new();
        u.settle(&s);
        assert_eq!(u.step, Step::Workspace);
        assert!(
            u.choices(&s)[0].label.contains("Herdr"),
            "the question offers Herdr's install"
        );
        s.herdr.found = true;
        s.herdr.version = Some("0.9.1".into());
        u.settle(&s);
        assert_eq!(u.step, Step::Assistant);
    }

    #[test]
    fn a_rescan_that_removes_the_answered_agent_clears_it_and_the_later_answers() {
        let s = ready();
        let mut u = started(&s);
        u.enter(&s);
        let s2 = snap(&[("claude", false, LoggedOut), ("codex", true, LoggedIn)]);
        u.settle(&s2);
        assert_eq!((u.builder.clone(), u.reviewer.clone()), (None, None));
        assert_eq!(u.step, Step::Builder);
        assert!(u.cursor < u.choices(&s2).len());
    }

    fn on(u: &ChainUi, s: &Snapshot) -> String {
        u.choices(s)[u.cursor].id.clone()
    }

    #[test]
    fn a_rescan_keeps_the_cursor_on_the_agent_the_user_moved_to() {
        let before = snap(&[
            ("claude", true, LoggedIn),
            ("codex", true, LoggedIn),
            ("pi", true, Unknown),
        ]);
        let mut u = started(&before);
        u.cursor = u
            .choices(&before)
            .iter()
            .position(|c| c.id == "pi")
            .unwrap();
        // The scan no longer finds Codex, so Pi moves from index 2 to index 1: a cursor that kept
        // only its number would now sit on the missing Codex.
        let after = snap(&[
            ("claude", true, LoggedIn),
            ("codex", false, LoggedIn),
            ("pi", true, Unknown),
        ]);
        assert_eq!(u.cursor, 2, "before: Pi is third");
        u.resettle(&after, &before);
        assert_eq!(u.cursor, 1, "after: Pi is second");
        assert_eq!(on(&u, &after), "pi");
    }

    #[test]
    fn a_rescan_that_removes_the_agent_under_the_cursor_goes_back_to_the_default() {
        let before = ready();
        let mut u = started(&before);
        u.cursor = u
            .choices(&before)
            .iter()
            .position(|c| c.id == "codex")
            .unwrap();
        let after = snap(&[("claude", true, LoggedIn), ("codex", false, LoggedIn)]);
        u.resettle(&after, &before);
        assert_eq!(on(&u, &after), "claude");
    }

    #[test]
    fn a_rescan_that_changes_the_step_puts_the_cursor_on_the_new_default() {
        let before = ready();
        let mut u = started(&before);
        u.enter(&before);
        u.cursor = u
            .choices(&before)
            .iter()
            .position(|c| c.id == "claude")
            .unwrap();
        // Claude, the answered builder, is gone: back to the Builder question, on its default.
        let after = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        u.resettle(&after, &before);
        assert_eq!(u.step, Step::Builder);
        assert_eq!(on(&u, &after), "codex");
    }

    fn moved_to(u: &mut ChainUi, s: &Snapshot, id: &str) {
        u.cursor = u.choices(s).iter().position(|c| c.id == id).unwrap();
    }

    fn labels(u: &ChainUi, s: &Snapshot) -> Vec<String> {
        u.choices(s).into_iter().map(|c| c.label).collect()
    }

    static ADMIN: crate::catalog::Tool = crate::catalog::Tool {
        id: "fake-admin",
        name: "Fake Admin",
        groups: &[],
        install: Some(&["apt-get", "install", "fake admin"]),
        install_line: None,
        install_line_windows: None,
        install_source: None,
        install_needs_admin: true,
        no_install_reason: None,
        check: None,
        methods: &[],
        docs: "",
        connects: "",
        selectable: true,
        verified: None,
    };

    #[test]
    fn herdr_missing_offers_its_verified_install_in_the_workspace_question() {
        let mut s = snap(&[("claude", true, LoggedIn)]);
        s.herdr.found = false;
        let mut u = ChainUi::new();
        u.settle(&s);
        assert_eq!(u.step, Step::Workspace);
        let cmd = quote_cmd(tool("herdr").unwrap().install.unwrap());
        let c = u.choices(&s);
        assert_eq!(c[0].label, "Install Herdr in the background");
        assert!(c[0].note.contains(&cmd), "{c:?}");
        assert_eq!(u.enter(&s), Some(Want::Install("herdr")));
        u.work.insert("herdr".into(), Work::Installing { secs: 3 });
        assert!(
            u.choices(&s).is_empty(),
            "while it installs there is nothing to pick"
        );
        assert_eq!(u.step, Step::Workspace, "the chain waits for Herdr");
    }

    #[test]
    fn an_agent_without_a_verified_command_gets_guidance_not_an_install() {
        let s = snap(&[("qodercli", false, LoggedIn), ("codex", true, LoggedIn)]);
        let mut u = started(&s);
        moved_to(&mut u, &s, "qodercli");
        assert_eq!(u.enter(&s), None, "nothing is run");
        assert_eq!(u.step, Step::Install);
        assert_eq!(u.subject.as_deref(), Some("qodercli"));
        assert_eq!(labels(&u, &s), ["Choose another agent"]);
        let b = u.blocker(&s).unwrap();
        assert!(b.contains("press r"), "{b}");
        assert!(
            b.contains("decides the program name"),
            "the box says why there is no command: {b}"
        );
        assert!(
            b.contains("See https://docs.qoder.com/cli/installation"),
            "{b}"
        );
    }

    #[test]
    fn a_vendor_script_is_offered_as_a_copy_and_never_run() {
        let s = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        let mut u = started(&s);
        moved_to(&mut u, &s, "claude");
        assert_eq!(u.enter(&s), None, "nothing is run");
        assert_eq!(u.step, Step::Install);
        assert_eq!(labels(&u, &s), ["Copy the command", "Choose another agent"]);
        let b = u.blocker(&s).unwrap();
        assert!(
            b.contains(
                crate::tui::install::script_line(tool("claude").unwrap(), cfg!(windows)).unwrap()
            ) && b.contains("press r"),
            "{b}"
        );
    }

    #[test]
    fn an_install_that_needs_admin_rights_offers_to_copy_never_to_run() {
        let c = install_choices(&ADMIN, false);
        let ids: Vec<_> = c.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["copy", "another"]);
        assert!(c[0].note.contains("apt-get install 'fake admin'"), "{c:?}");
    }

    #[test]
    fn installing_in_the_background_answers_the_question_and_moves_on() {
        let mut s = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        s.herdr.found = true;
        // Give the catalog tool a runnable install the way Herdr has one: use herdr as the agent.
        let mut u = started(&s);
        u.step = Step::Install;
        u.subject = Some("herdr".into());
        assert_eq!(u.choices(&s)[0].id, "install");
        assert_eq!(u.enter(&s), Some(Want::Install("herdr")));
    }

    #[test]
    fn a_missing_answered_agent_survives_a_scan_while_its_install_runs() {
        let s = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        let mut u = started(&s);
        u.builder = Some("claude".into());
        u.step = Step::Reviewer;
        u.work.insert("claude".into(), Work::Installing { secs: 9 });
        u.settle(&s);
        assert_eq!(
            u.builder.as_deref(),
            Some("claude"),
            "the answer stays while it installs"
        );
        u.work.clear();
        u.settle(&s);
        assert_eq!(u.builder, None, "no install running: the stale answer goes");
    }

    #[test]
    fn the_same_missing_agent_as_builder_and_reviewer_is_installed_once() {
        let s = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        let mut u = started(&s);
        u.builder = Some("claude".into());
        u.step = Step::Reviewer;
        u.work.insert("claude".into(), Work::Installing { secs: 2 });
        moved_to(&mut u, &s, "claude");
        assert_eq!(u.enter(&s), None, "its install already runs");
        assert_eq!(u.reviewer.as_deref(), Some("claude"));
    }

    #[test]
    fn a_finished_install_that_is_not_logged_in_becomes_a_connect_question() {
        let before = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        let mut u = started(&before);
        u.builder = Some("claude".into());
        u.reviewer = Some("codex".into());
        u.step = Step::End;
        u.work
            .insert("claude".into(), Work::Installing { secs: 30 });
        u.settle(&before);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::Connect, Some("claude"))
        );
        let after = snap(&[("claude", true, Unknown), ("codex", true, LoggedIn)]);
        u.work.clear();
        u.settle(&after);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::Connect, Some("claude"))
        );
    }

    #[test]
    fn ready_agents_go_straight_to_the_end_after_the_agent_questions() {
        let s = ready();
        let mut u = started(&s);
        u.enter(&s);
        u.enter(&s);
        assert_eq!(u.step, Step::End);
    }

    #[test]
    fn a_failed_install_keeps_the_subject_and_offers_retry_and_another_agent() {
        let s = snap(&[("qodercli", false, LoggedIn), ("codex", true, LoggedIn)]);
        let mut u = started(&s);
        u.builder = Some("qodercli".into());
        u.reviewer = Some("codex".into());
        u.step = Step::End;
        u.work.insert(
            "qodercli".into(),
            Work::InstallFailed {
                reason: "did not finish".into(),
                fix: None,
            },
        );
        u.settle(&s);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::Connect, Some("qodercli"))
        );
        assert_eq!(
            labels(&u, &s),
            ["Choose another agent"],
            "no verified command, no retry"
        );
    }

    /// Claude Code (or any agent) installed and not logged in, the other one ready, both answered.
    fn connecting(kind: &str) -> (Snapshot, ChainUi) {
        let other = if kind == "qodercli" {
            "codex"
        } else {
            "qodercli"
        };
        let s = snap(&[(kind, true, LoggedOut), (other, true, LoggedIn)]);
        let mut u = started(&s);
        u.builder = Some(kind.into());
        u.reviewer = Some(other.into());
        u.step = Step::End;
        u.settle(&s);
        assert_eq!((u.step, u.subject.as_deref()), (Step::Connect, Some(kind)));
        (s, u)
    }

    fn row_of(u: &mut ChainUi, s: &Snapshot, label: &str) {
        u.cursor = u
            .choices(s)
            .iter()
            .position(|c| c.label == label)
            .unwrap_or_else(|| panic!("no row {label}: {:?}", labels(u, s)));
    }

    #[test]
    fn connect_lists_the_catalogs_methods_without_masked_key_entry() {
        let (s, u) = connecting("codex");
        let rows = methods_for(tool("codex").unwrap(), &s);
        let stores = rows
            .iter()
            .filter(|r| matches!(r.act, crate::tui::connect::Act::Store(_)))
            .count();
        assert!(
            stores > 0,
            "codex has a key-entry method, so this test means something"
        );
        assert_eq!(
            u.choices(&s).len(),
            rows.len() - stores + 1,
            "{:?}",
            labels(&u, &s)
        );
        assert_eq!(
            labels(&u, &s).last().map(String::as_str),
            Some("Choose another agent")
        );
    }

    #[test]
    fn w3_logged_out_agent_offers_log_in_first() {
        let (s, u) = connecting("claude");
        assert_eq!(labels(&u, &s)[0], "Log in");
    }

    #[test]
    fn log_in_returns_the_tools_own_login_command_and_the_next_scan_decides() {
        let (s, mut u) = connecting("claude");
        row_of(&mut u, &s, "Log in");
        assert_eq!(
            u.enter(&s),
            Some(Want::Attach(&["claude", "auth", "login"]))
        );
        assert_eq!(
            u.step,
            Step::Connect,
            "nothing is assumed: the scan decides"
        );
    }

    #[test]
    fn an_api_key_method_shows_where_to_put_it_and_runs_nothing() {
        let (s, mut u) = connecting("claude");
        row_of(&mut u, &s, "API key");
        assert_eq!(u.enter(&s), None);
        let h = u.hint.clone().unwrap();
        assert!(
            h.contains("ANTHROPIC_API_KEY") && h.contains("press r"),
            "{h}"
        );
    }

    #[test]
    fn check_now_returns_the_live_check() {
        let (s, mut u) = connecting("claude");
        row_of(&mut u, &s, "Check now");
        assert_eq!(u.enter(&s), Some(Want::Check("claude")));
    }

    #[test]
    fn a_passed_check_collapses_to_a_history_line_with_the_latency() {
        let (s, mut u) = connecting("claude");
        u.work.insert("claude".into(), Work::Passed { ms: 6800 });
        u.settle(&s);
        assert_eq!(
            u.step,
            Step::End,
            "the reviewer is answered: nothing is left to ask"
        );
        assert!(
            u.history(&s)
                .iter()
                .any(|h| h.0 == "Builder" && h.2 == "replied in 6.8 s"),
            "{:?}",
            u.history(&s)
        );
    }

    #[test]
    fn a_failed_check_keeps_the_question_and_never_picks_another_agent() {
        let (s, mut u) = connecting("claude");
        u.work.insert(
            "claude".into(),
            Work::CheckFailed {
                reason: "not logged in".into(),
                fix: Some("claude auth login".into()),
            },
        );
        u.settle(&s);
        assert_eq!(
            (u.step, u.subject.as_deref()),
            (Step::Connect, Some("claude"))
        );
        assert_eq!(
            u.builder.as_deref(),
            Some("claude"),
            "the choice is unchanged"
        );
        assert_eq!(labels(&u, &s)[0], "Check again");
        u.cursor = 0;
        assert_eq!(u.enter(&s), Some(Want::Check("claude")));
    }

    #[test]
    fn while_a_check_runs_there_is_nothing_to_pick() {
        let (s, mut u) = connecting("claude");
        u.work.insert("claude".into(), Work::Checking { secs: 2 });
        assert!(u.choices(&s).is_empty());
    }

    #[test]
    fn choosing_another_agent_from_connect_clears_that_answer() {
        let (s, mut u) = connecting("claude");
        row_of(&mut u, &s, "Choose another agent");
        assert_eq!(u.enter(&s), None);
        assert_eq!(
            (u.step, u.builder.clone(), u.reviewer.clone()),
            (Step::Builder, None, None)
        );
    }

    #[test]
    fn a_missing_agent_says_how_to_install_when_nothing_can_be_run() {
        let s = snap(&[("qodercli", false, LoggedIn), ("codex", true, LoggedIn)]);
        let u = started(&s);
        let c = u
            .choices(&s)
            .into_iter()
            .find(|c| c.id == "qodercli")
            .unwrap();
        assert_eq!(c.cta.as_deref(), Some("How to install Qoder CLI"));
        let s = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        let c = started(&s)
            .choices(&s)
            .into_iter()
            .find(|c| c.id == "claude")
            .unwrap();
        assert_eq!(
            c.cta.as_deref(),
            Some("Install Claude Code"),
            "a script is shown to copy"
        );
    }

    #[test]
    fn a_running_install_and_a_running_check_have_a_wait_line_with_the_clock() {
        let (s, mut u) = connecting("claude");
        assert_eq!(u.wait_line(&s), None, "nothing runs yet");
        u.work.insert("claude".into(), Work::Checking { secs: 42 });
        assert!(u.wait_line(&s).unwrap().contains("00:42"));
        u.work
            .insert("claude".into(), Work::Installing { secs: 75 });
        let w = u.wait_line(&s).unwrap();
        assert!(w.contains("01:15") && w.contains("Claude Code"), "{w}");
    }

    #[test]
    fn a_failure_is_three_lines_with_the_exact_fix_and_a_hint_is_one_line() {
        let (s, mut u) = connecting("claude");
        u.work.insert(
            "claude".into(),
            Work::CheckFailed {
                reason: "not logged in".into(),
                fix: Some("claude auth login".into()),
            },
        );
        u.settle(&s);
        let b = u.blocker(&s).unwrap();
        let lines: Vec<_> = b.lines().collect();
        assert_eq!(lines.len(), 3, "{b}");
        assert!(lines[0].starts_with("Claude Code: not logged in"), "{b}");
        assert!(lines[1].starts_with("Unchanged:"), "{b}");
        assert_eq!(lines[2], "Fix: claude auth login");
        u.work.clear();
        u.settle(&s);
        row_of(&mut u, &s, "API key");
        u.enter(&s);
        assert!(u.blocker(&s).unwrap().contains("ANTHROPIC_API_KEY"));
    }

    #[test]
    fn herdr_needs_no_box_because_its_install_row_already_shows_the_command() {
        let mut s = snap(&[("claude", true, LoggedIn)]);
        s.herdr.found = false;
        let mut u = ChainUi::new();
        u.settle(&s);
        assert_eq!(u.blocker(&s), None, "the command is on the row");
        u.work.insert("herdr".into(), Work::Installing { secs: 1 });
        assert_eq!(
            u.blocker(&s),
            None,
            "and a box must not contradict a running install"
        );
    }

    #[test]
    fn a_failed_herdr_install_shows_its_reason_and_fix_where_the_running_one_shows_nothing() {
        let mut s = snap(&[("claude", true, LoggedIn)]);
        s.herdr.found = false;
        let mut u = ChainUi::new();
        u.settle(&s);
        u.work.insert(
            "herdr".into(),
            Work::InstallFailed {
                reason: "download failed".into(),
                fix: Some("check the network, then retry".into()),
            },
        );
        let b = u.blocker(&s).expect("the failure is shown");
        assert!(b.contains("Herdr: download failed."), "{b}");
        assert!(b.contains("Fix: check the network, then retry"), "{b}");
    }

    #[test]
    fn a_hint_chosen_after_a_failed_check_is_shown_below_the_failure() {
        let (s, mut u) = connecting("claude");
        u.work.insert(
            "claude".into(),
            Work::CheckFailed {
                reason: "not logged in".into(),
                fix: Some("claude auth login".into()),
            },
        );
        u.settle(&s);
        row_of(&mut u, &s, "API key");
        u.enter(&s);
        let b = u.blocker(&s).unwrap();
        assert!(
            b.contains("Fix: claude auth login"),
            "the failure stays: {b}"
        );
        assert!(b.contains("ANTHROPIC_API_KEY"), "and the hint follows: {b}");
    }

    #[test]
    fn a_failed_check_offers_check_again_once_not_check_now_as_well() {
        let (s, mut u) = connecting("claude");
        u.work.insert(
            "claude".into(),
            Work::CheckFailed {
                reason: "not logged in".into(),
                fix: None,
            },
        );
        u.settle(&s);
        let l = labels(&u, &s);
        assert!(
            l.contains(&"Check again".to_string()) && !l.contains(&"Check now".to_string()),
            "{l:?}"
        );
    }

    #[test]
    fn choose_another_agent_has_no_note_to_crowd_its_label() {
        let (s, u) = connecting("claude");
        let c = u.choices(&s).pop().unwrap();
        assert_eq!(
            (c.label.as_str(), c.note.as_str()),
            ("Choose another agent", "")
        );
    }

    #[test]
    fn the_recommended_agents_come_first_among_the_installed() {
        let s = snap(&[
            ("pi", true, Unknown),
            ("codex", true, LoggedIn),
            ("claude", true, LoggedIn),
        ]);
        let ids: Vec<_> = started(&s).choices(&s).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["claude", "codex", "pi"]);
    }

    #[test]
    fn the_reviewer_cursor_avoids_the_builder_when_nothing_is_verified() {
        let s = snap(&[("claude", true, Unknown), ("codex", true, Unknown)]);
        let mut u = started(&s);
        assert_eq!(u.default_index(&s), None, "never a silent default");
        u.enter(&s);
        assert_eq!(u.builder.as_deref(), Some("claude"));
        assert_eq!(u.choices(&s)[u.cursor].id, "codex");
    }

    #[test]
    fn only_the_three_recommended_missing_agents_are_listed() {
        let s = snap(&[
            ("pi", false, Unknown),
            ("amp", false, Unknown),
            ("gemini", false, Unknown),
            ("cursor", false, Unknown),
            ("codex", false, Unknown),
            ("claude", false, Unknown),
        ]);
        let ids: Vec<_> = started(&s).choices(&s).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["claude", "codex", "gemini"]);
    }

    #[test]
    fn installed_agents_are_listed_ready_first_then_unverified_then_logged_out() {
        let s = snap(&[
            ("claude", true, LoggedOut),
            ("pi", true, Unknown),
            ("amp", true, LoggedIn),
            ("codex", true, LoggedOut),
        ]);
        let ids: Vec<_> = started(&s).choices(&s).into_iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            ["amp", "pi", "claude", "codex"],
            "a ready agent is never below one that still needs a step"
        );
    }

    #[test]
    fn missing_agents_with_a_verified_install_come_before_names_with_none() {
        // Copilot installs with npm on every platform; Qoder has no command. Qoder comes first in the
        // scan, so only the ranking can put Copilot above it. (OpenCode has a command on Linux and
        // macOS only, which would make this test depend on the platform.)
        let s = snap(&[
            ("qodercli", false, Unknown),
            ("qodercli", false, Unknown),
            ("copilot", false, Unknown),
            ("claude", false, Unknown),
        ]);
        let ids: Vec<_> = started(&s).choices(&s).into_iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            ["claude", "copilot", "qodercli"],
            "the agents IGRIS can help install lead the short list of missing ones"
        );
    }

    #[test]
    fn the_hermes_row_uses_the_vendors_product_name() {
        let s = ready();
        let u = at_assistant(&s);
        assert_eq!(labels(&u, &s)[0], "Hermes Agent");
        assert_eq!(
            u.choices(&s)[0].cta.as_deref(),
            Some("Install Hermes Agent"),
            "Hermes Agent installs with the vendor's script, which the install question offers to copy"
        );
    }

    #[test]
    fn back_goes_one_step_and_clears_that_answer_and_the_later_ones() {
        let s = ready();
        let mut u = started(&s);
        u.enter(&s);
        u.back(&s);
        assert_eq!(
            (u.step, u.builder.clone(), u.reviewer.clone()),
            (Step::Builder, None, None)
        );
        u.enter(&s);
        u.enter(&s);
        assert_eq!(u.step, Step::End);
        u.back(&s);
        assert_eq!(u.step, Step::Reviewer);
        assert_eq!(
            (u.builder.as_deref(), u.reviewer.clone()),
            (Some("claude"), None)
        );
    }
}
