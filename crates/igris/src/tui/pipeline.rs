//! The Pipeline form's data: `igris.toml` as editable fields, and back, with the doctor's own
//! messages as validation.
use super::form::{ListEditor, NumberInput, Select, SelectItem};
use super::input::Input;
use igris_core::config::{Agents, Config, ConfigError, KINDS};
use igris_detect::{Login, Snapshot};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldError {
    pub field: &'static str,
    pub message: String,
}

/// What the form starts from.
#[derive(Debug, PartialEq)]
pub enum Loaded {
    /// A file that parses (its values may still be wrong; the form shows the problems).
    Existing(Config, PathBuf),
    /// No file yet: defaults plus suggestions from this machine.
    Fresh(Config),
    /// A file that cannot be read or has an unknown key. Never overwritten without a choice.
    Broken(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PipelineForm {
    pub builder: Select,
    pub reviewer: Select,
    pub builder_args: ListEditor,
    /// `None`: the default read-only flags for the chosen reviewer.
    pub reviewer_args: Option<ListEditor>,
    pub command: Input,
    pub checks_timeout: NumberInput,
    pub base: Input,
    pub risky_paths: ListEditor,
    pub risky_words: ListEditor,
    pub max_review_rounds: NumberInput,
    pub max_fix_rounds: NumberInput,
    pub build_timeout: NumberInput,
    pub backend: Select,
    pub threshold: NumberInput,
    pub herdr_bin: Input,
    pub herdr_machine: Input,
}

fn item(label: &str, note: Option<&str>, enabled: bool) -> SelectItem {
    SelectItem {
        label: label.into(),
        enabled,
        note: note.map(Into::into),
    }
}

/// Agents found on this machine first (with their login state), then every kind Herdr supports.
fn kinds(current: &str, snap: &Snapshot) -> Select {
    let mut items: Vec<SelectItem> = vec![];
    for a in snap
        .agents
        .iter()
        .filter(|a| a.found && KINDS.contains(&a.kind.as_str()))
    {
        let note = match a.login {
            Login::LoggedIn => "logged in",
            Login::LoggedOut => "not logged in",
            Login::Unknown => "found",
        };
        items.push(item(&a.kind, Some(note), true));
    }
    for k in KINDS {
        if !items.iter().any(|i| i.label == k) {
            items.push(item(k, None, true));
        }
    }
    if !items.iter().any(|i| i.label == current) {
        // A value from the file that is not a kind: keep it so the error names it.
        items.insert(0, item(current, Some("unknown"), true));
    }
    let index = items.iter().position(|i| i.label == current).unwrap_or(0);
    Select::new(items, index)
}

/// Rules always; Laya when it is installed; Jev when its key is set. A backend that cannot run
/// is listed with its reason and cannot be chosen.
fn backend(current: &str, snap: &Snapshot) -> Select {
    let (laya, key) = (snap.decision.laya.found, snap.decision.jev.key);
    let mut items = vec![
        item("rules", None, true),
        item(
            "laya",
            Some(if laya { "local" } else { "not installed" }),
            laya,
        ),
        item("jev", Some(if key { "hosted" } else { "no key" }), key),
    ];
    if !items.iter().any(|i| i.label == current) {
        items.push(item(current, Some("unknown"), false));
    }
    let index = items.iter().position(|i| i.label == current).unwrap_or(0);
    Select::new(items, index)
}

/// Builder: the first logged-in agent. Reviewer: a different logged-in one when there is one,
/// because a second agent catches more. With one agent both are that agent; with none, defaults.
pub fn suggest(snap: &Snapshot) -> Agents {
    let logged: Vec<&str> = snap
        .agents
        .iter()
        .filter(|a| a.found && a.login == Login::LoggedIn && KINDS.contains(&a.kind.as_str()))
        .map(|a| a.kind.as_str())
        .collect();
    let mut a = Agents::default();
    if let Some(first) = logged.first() {
        a.builder = (*first).into();
        a.reviewer = logged
            .iter()
            .find(|k| *k != first)
            .unwrap_or(first)
            .to_string();
    }
    a
}

/// A check command IGRIS can propose because of a file in the repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detected {
    pub file: &'static str,
    pub command: &'static str,
}

/// The usual test command of each ecosystem found in `repo`, in a fixed order. Only files are
/// read; nothing is run. The user's choice is what gets stored, so this only proposes.
pub fn detect_checks(repo: &Path) -> Vec<Detected> {
    // shortcut: one command per ecosystem and no monorepo awareness; a repository that needs
    // another command types its own in the chain.
    let has_test_script = |p: PathBuf| {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            // `npm init` writes a placeholder that exits 1: it is not a test command.
            .is_some_and(|v| {
                v["scripts"]["test"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && !s.contains("no test specified"))
            })
    };
    [
        ("Cargo.toml", "cargo test"),
        ("package.json", "npm test"),
        ("pyproject.toml", "pytest"),
        ("go.mod", "go test ./..."),
    ]
    .into_iter()
    .filter(|(file, _)| {
        let p = repo.join(file);
        if *file == "package.json" {
            has_test_script(p)
        } else {
            p.is_file()
        }
    })
    .map(|(file, command)| Detected { file, command })
    .collect()
}

fn list(v: &[String]) -> ListEditor {
    ListEditor { items: v.to_vec() }
}

fn number_error(field: &'static str, what: &str) -> FieldError {
    FieldError {
        field,
        message: format!("{field} must be {what}"),
    }
}

/// Which field a message from `Config::problems` belongs to.
fn field_of(msg: &str) -> &'static str {
    const FIELDS: [&str; 6] = [
        "agents.builder",
        "agents.reviewer",
        "checks.command",
        "decision.backend",
        "decision.threshold",
        "policy.risky_paths",
    ];
    if msg.starts_with("checks.timeout_s") {
        return "checks.timeout_s";
    }
    FIELDS
        .into_iter()
        .find(|f| msg.starts_with(f))
        .unwrap_or("config")
}

impl PipelineForm {
    pub fn from_config(c: &Config, snap: &Snapshot) -> PipelineForm {
        PipelineForm {
            builder: kinds(&c.agents.builder, snap),
            reviewer: kinds(&c.agents.reviewer, snap),
            builder_args: list(&c.agents.builder_args),
            reviewer_args: c.agents.reviewer_args.as_deref().map(list),
            command: Input::new(&c.checks.command),
            checks_timeout: NumberInput::whole(c.checks.timeout_s),
            base: Input::new(&c.policy.base),
            risky_paths: list(&c.policy.risky_paths),
            risky_words: list(&c.policy.risky_words),
            max_review_rounds: NumberInput::whole(c.policy.max_review_rounds.into()),
            max_fix_rounds: NumberInput::whole(c.policy.max_fix_rounds.into()),
            build_timeout: NumberInput::whole(c.policy.build_timeout_s),
            backend: backend(&c.decision.backend, snap),
            // Through text, so an f32 0.85 shows as 0.85 and not 0.8500000238418579.
            threshold: NumberInput::decimal(
                c.decision.threshold.to_string().parse().unwrap_or(0.85),
            ),
            herdr_bin: Input::new(&c.herdr.bin),
            herdr_machine: Input::new(c.herdr.machine.as_deref().unwrap_or("")),
        }
    }

    /// Set the agents, the check command and the decision model from the chain's answers, leaving every other field
    /// as it was. An answer that is not in a list is refused and nothing at all is changed.
    pub fn answer(
        &mut self,
        builder: &str,
        reviewer: &str,
        command: &str,
        decision: &str,
    ) -> Result<(), String> {
        let at = |s: &Select, what: &str, label: &str| {
            s.items
                .iter()
                .position(|i| i.label == label && i.enabled)
                .ok_or_else(|| {
                    format!("{label} is not an agent kind IGRIS can write as the {what}.")
                })
        };
        let (b, r) = (
            at(&self.builder, "builder", builder)?,
            at(&self.reviewer, "reviewer", reviewer)?,
        );
        let d = self
            .backend
            .items
            .iter()
            .position(|i| i.label == decision && i.enabled)
            .ok_or_else(|| format!("{decision} cannot be used as the decision model here."))?;
        self.builder.index = b;
        self.reviewer.index = r;
        self.backend.index = d;
        self.command = Input::new(command);
        Ok(())
    }

    /// A new scan: the backends that can run now are listed again. The choice stays where it is, even
    /// when it can no longer run, so that Save says why instead of quietly writing another one.
    pub fn rescan(&mut self, snap: &Snapshot) {
        self.backend = backend(&Self::label(&self.backend), snap);
    }

    /// Why the chosen decision model cannot run on this machine, if it cannot.
    pub fn backend_problem(&self) -> Option<String> {
        let i = self.backend.current().filter(|i| !i.enabled)?;
        Some(format!(
            "The decision model {} cannot run here ({}). Pick rules, or fix it and press r to re-scan.",
            i.label,
            i.note.as_deref().unwrap_or("unavailable")
        ))
    }

    fn label(s: &Select) -> String {
        s.current().map(|i| i.label.clone()).unwrap_or_default()
    }

    /// The config these fields describe, or every problem in it, in the doctor's own words.
    pub fn to_config(&self) -> Result<Config, Vec<FieldError>> {
        let mut errors = vec![];
        let mut whole = |n: &NumberInput, field: &'static str, default: u64| {
            n.as_u64().unwrap_or_else(|| {
                errors.push(number_error(field, "a whole number"));
                default
            })
        };
        let d = Config::default();
        let checks_timeout = whole(&self.checks_timeout, "checks.timeout_s", d.checks.timeout_s);
        let review_rounds = whole(&self.max_review_rounds, "policy.max_review_rounds", 2);
        let fix_rounds = whole(&self.max_fix_rounds, "policy.max_fix_rounds", 2);
        let build_timeout = whole(
            &self.build_timeout,
            "policy.build_timeout_s",
            d.policy.build_timeout_s,
        );
        let threshold = self.threshold.as_f64().unwrap_or_else(|| {
            errors.push(number_error("decision.threshold", "a number"));
            0.85
        });
        let machine = self.herdr_machine.value().trim();
        let mut c = Config::default();
        c.agents.builder = Self::label(&self.builder);
        c.agents.reviewer = Self::label(&self.reviewer);
        c.agents.builder_args = self.builder_args.items.clone();
        c.agents.reviewer_args = self.reviewer_args.as_ref().map(|l| l.items.clone());
        c.checks.command = self.command.value().to_string();
        c.checks.timeout_s = checks_timeout;
        c.policy.base = self.base.value().to_string();
        c.policy.risky_paths = self.risky_paths.items.clone();
        c.policy.risky_words = self.risky_words.items.clone();
        c.policy.max_review_rounds = u32::try_from(review_rounds).unwrap_or(u32::MAX);
        c.policy.max_fix_rounds = u32::try_from(fix_rounds).unwrap_or(u32::MAX);
        c.policy.build_timeout_s = build_timeout;
        c.decision.backend = Self::label(&self.backend);
        c.decision.threshold = threshold as f32;
        c.herdr.bin = self.herdr_bin.value().to_string();
        c.herdr.machine = (!machine.is_empty()).then(|| machine.to_string());
        errors.extend(c.problems().into_iter().map(|message| FieldError {
            field: field_of(&message),
            message,
        }));
        if errors.is_empty() {
            Ok(c)
        } else {
            Err(errors)
        }
    }
}

pub fn load_for_form(repo: &Path, snap: &Snapshot) -> Loaded {
    let home = igris_core::platform::home();
    load_for_form_in(repo, home.as_deref(), snap)
}

pub fn load_for_form_in(repo: &Path, home: Option<&Path>, snap: &Snapshot) -> Loaded {
    let Ok(path) = Config::find(repo, None, home) else {
        let mut fresh = Config {
            agents: suggest(snap),
            ..Config::default()
        };
        // A repository whose branch is master or trunk must not start from "main".
        if let Some(base) = igris_core::git::default_branch(repo) {
            fresh.policy.base = base;
        }
        return Loaded::Fresh(fresh);
    };
    let shown = path.display();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return Loaded::Broken(format!("cannot read {shown}: {e}")),
    };
    match Config::from_toml_str(&text) {
        Ok(c) => Loaded::Existing(c, path),
        Err(ConfigError::Parse { reason, .. }) => Loaded::Broken(format!("{shown}: {reason}")),
        Err(e) => Loaded::Broken(format!("{shown}: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::view::tests::{agent, real};

    fn snap_with(agents: &[(&str, Login)]) -> Snapshot {
        let mut s = real();
        s.agents = agents
            .iter()
            .map(|(k, l)| agent(k, true, *l, None))
            .collect();
        s
    }

    fn valid() -> Config {
        let mut c = Config::default();
        c.checks.command = "cargo test".into();
        c
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("igris-pipe-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_rescan_rebuilds_the_backend_list_and_keeps_the_choice() {
        let mut none = snap_with(&[]);
        none.decision.laya.found = false;
        none.decision.jev.key = true;
        let mut c = valid();
        c.decision.backend = "jev".into();
        let mut f = PipelineForm::from_config(&c, &none);
        assert!(!f.backend.clone().choose(1), "laya is missing at first");

        let mut now = none.clone();
        now.decision.laya.found = true;
        now.decision.jev.key = false;
        f.rescan(&now);
        assert_eq!(f.backend.current().unwrap().label, "jev", "choice is kept");
        assert!(!f.backend.current().unwrap().enabled, "but it cannot run");
        assert!(
            f.backend.choose(1),
            "laya found by the rescan can be chosen"
        );
        assert_eq!(f.backend_problem(), None);
        f.backend.choose(0);
        f.backend.index = 2;
        let why = f.backend_problem().expect("jev has no key now");
        assert!(why.contains("jev") && why.contains("no key"), "{why}");
    }

    #[test]
    fn two_logged_in_agents_split_the_roles() {
        let a = suggest(&snap_with(&[
            ("pi", Login::Unknown),
            ("codex", Login::LoggedIn),
            ("claude", Login::LoggedIn),
        ]));
        assert_eq!(
            (a.builder.as_str(), a.reviewer.as_str()),
            ("codex", "claude")
        );
    }

    #[test]
    fn one_logged_in_agent_does_both_jobs_and_the_form_says_so() {
        let snap = snap_with(&[("claude", Login::LoggedIn), ("codex", Login::LoggedOut)]);
        let a = suggest(&snap);
        assert_eq!(
            (a.builder.as_str(), a.reviewer.as_str()),
            ("claude", "claude")
        );
        let f = PipelineForm::from_config(
            &Config {
                agents: a,
                ..valid()
            },
            &snap,
        );
        // The Tools screen calls this out (`tools_screen::same_agent`).
        assert!(crate::tui::tools_screen::same_agent(&f));
    }

    #[test]
    fn with_no_logged_in_agent_the_defaults_stay() {
        assert_eq!(
            suggest(&snap_with(&[("claude", Login::LoggedOut)])),
            Agents::default()
        );
    }

    #[test]
    fn detected_agents_come_first_with_their_login_state() {
        let snap = snap_with(&[("codex", Login::LoggedIn), ("claude", Login::LoggedOut)]);
        let f = PipelineForm::from_config(&valid(), &snap);
        let labels: Vec<_> = f.builder.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(&labels[..2], ["codex", "claude"]);
        assert_eq!(f.builder.items[0].note.as_deref(), Some("logged in"));
        assert_eq!(f.builder.items[1].note.as_deref(), Some("not logged in"));
        assert_eq!(
            f.builder.items.len(),
            KINDS.len(),
            "every supported kind is there once"
        );
        assert_eq!(f.builder.current().unwrap().label, "claude");
    }

    fn repo_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let d = tmp(name);
        for (f, body) in files {
            std::fs::write(d.join(f), body).unwrap();
        }
        d
    }

    fn commands(repo: &Path) -> Vec<(String, String)> {
        detect_checks(repo)
            .into_iter()
            .map(|c| (c.file.to_string(), c.command.to_string()))
            .collect()
    }

    #[test]
    fn a_rust_repository_is_checked_with_cargo_test() {
        let d = repo_with("det-rust", &[("Cargo.toml", "[package]\n")]);
        assert_eq!(commands(&d), [("Cargo.toml".into(), "cargo test".into())]);
    }

    #[test]
    fn a_node_repository_needs_a_test_script_before_npm_test_is_offered() {
        let with = repo_with(
            "det-node",
            &[("package.json", r#"{"scripts":{"test":"vitest"}}"#)],
        );
        assert_eq!(
            commands(&with),
            [("package.json".into(), "npm test".into())]
        );
        let without = repo_with("det-node-none", &[("package.json", r#"{"name":"x"}"#)]);
        assert!(commands(&without).is_empty(), "npm test would fail at once");
        let placeholder = repo_with(
            "det-node-placeholder",
            &[(
                "package.json",
                r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
            )],
        );
        assert!(
            commands(&placeholder).is_empty(),
            "the placeholder `npm init` writes always fails"
        );
        for (name, script) in [("empty", ""), ("blank", "   ")] {
            let d = repo_with(
                &format!("det-node-{name}"),
                &[(
                    "package.json",
                    &format!(r#"{{"scripts":{{"test":"{script}"}}}}"#),
                )],
            );
            assert!(
                commands(&d).is_empty(),
                "a {name} test script is not a command"
            );
        }
        let broken = repo_with("det-node-broken", &[("package.json", "{ not json")]);
        assert!(commands(&broken).is_empty());
    }

    #[test]
    fn python_and_go_repositories_get_their_usual_command() {
        let py = repo_with("det-py", &[("pyproject.toml", "[project]\n")]);
        assert_eq!(commands(&py), [("pyproject.toml".into(), "pytest".into())]);
        let go = repo_with("det-go", &[("go.mod", "module x\n")]);
        assert_eq!(commands(&go), [("go.mod".into(), "go test ./...".into())]);
    }

    #[test]
    fn several_ecosystems_keep_a_fixed_order_and_an_empty_repository_has_none() {
        let d = repo_with(
            "det-many",
            &[("go.mod", ""), ("Cargo.toml", ""), ("pyproject.toml", "")],
        );
        let files: Vec<_> = commands(&d).into_iter().map(|c| c.0).collect();
        assert_eq!(files, ["Cargo.toml", "pyproject.toml", "go.mod"]);
        assert!(commands(&tmp("det-empty")).is_empty());
    }

    #[test]
    fn a_valid_config_goes_through_the_form_unchanged() {
        let mut c = valid();
        c.policy.risky_paths = vec!["{a,b}/**".into()];
        c.agents.builder_args = vec!["--x".into()];
        c.herdr.machine = Some("box".into());
        let f = PipelineForm::from_config(&c, &real());
        assert_eq!(f.to_config().unwrap(), c);
    }

    #[test]
    fn the_empty_check_command_gets_the_doctors_own_message() {
        let f = PipelineForm::from_config(&Config::default(), &real());
        let errs = f.to_config().unwrap_err();
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert_eq!(errs[0].field, "checks.command");
        assert_eq!(
            errs[0].message,
            Config::default().validate().unwrap_err().to_string()
        );
    }

    fn ready(laya: bool, key: bool) -> Snapshot {
        let mut s = real();
        s.decision.laya.found = laya;
        s.decision.jev.key = key;
        s
    }

    fn backends(f: &PipelineForm) -> Vec<(&str, bool, Option<&str>)> {
        f.backend
            .items
            .iter()
            .map(|i| (i.label.as_str(), i.enabled, i.note.as_deref()))
            .collect()
    }

    #[test]
    fn laya_and_jev_are_offered_only_when_they_can_run() {
        let f = PipelineForm::from_config(&valid(), &ready(false, false));
        assert_eq!(
            backends(&f),
            [
                ("rules", true, None),
                ("laya", false, Some("not installed")),
                ("jev", false, Some("no key"))
            ]
        );
        let mut f = PipelineForm::from_config(&valid(), &ready(true, true));
        assert_eq!(
            backends(&f),
            [
                ("rules", true, None),
                ("laya", true, Some("local")),
                ("jev", true, Some("hosted"))
            ]
        );
        assert!(f.backend.choose(1) && f.backend.choose(2));
        let mut f = PipelineForm::from_config(&valid(), &ready(false, false));
        assert!(!f.backend.choose(1) && !f.backend.choose(2));
        assert!(f.to_config().is_ok());
    }

    #[test]
    fn the_decision_answer_sets_the_backend_and_an_unready_one_is_refused() {
        let snap = ready(true, false);
        let mut f = PipelineForm::from_config(&valid(), &snap);
        f.answer("claude", "codex", "make qr", "laya").unwrap();
        assert_eq!(f.to_config().unwrap().decision.backend, "laya");
        let before = f.clone();
        let err = f.answer("claude", "codex", "make qr", "jev").unwrap_err();
        assert!(err.contains("jev"), "{err}");
        assert_eq!(f, before, "a refused answer changes nothing");
    }

    #[test]
    fn a_loaded_jev_config_is_kept_even_when_it_cannot_run_here() {
        let mut c = valid();
        c.decision.backend = "jev".into();
        let kept = PipelineForm::from_config(&c, &real()).to_config().unwrap();
        assert_eq!(kept.decision.backend, "jev");
    }

    #[test]
    fn numbers_out_of_range_or_not_numbers_are_field_errors() {
        let mut c = valid();
        c.decision.threshold = 3.0;
        let errs = PipelineForm::from_config(&c, &real())
            .to_config()
            .unwrap_err();
        assert_eq!(errs[0].field, "decision.threshold");

        let mut f = PipelineForm::from_config(&valid(), &real());
        f.checks_timeout = NumberInput::whole(0);
        f.checks_timeout
            .handle(ratatui::crossterm::event::KeyEvent::new(
                ratatui::crossterm::event::KeyCode::Backspace,
                ratatui::crossterm::event::KeyModifiers::NONE,
            ));
        let errs = f.to_config().unwrap_err();
        assert_eq!(errs[0].field, "checks.timeout_s");
        assert!(errs[0].message.contains("whole number"));
    }

    #[test]
    fn a_missing_file_starts_fresh_with_suggestions() {
        let (repo, home) = (tmp("fresh"), tmp("freshhome"));
        let snap = snap_with(&[("claude", Login::LoggedIn), ("codex", Login::LoggedIn)]);
        let Loaded::Fresh(c) = load_for_form_in(&repo, Some(&home), &snap) else {
            panic!()
        };
        assert_eq!(c.agents.builder, "claude");
        assert_eq!(c.agents.reviewer, "codex");
    }

    #[test]
    fn an_existing_file_loads_even_when_its_values_are_incomplete() {
        let (repo, home) = (tmp("exist"), tmp("existhome"));
        std::fs::write(repo.join("igris.toml"), "[agents]\nbuilder = \"codex\"\n").unwrap();
        let Loaded::Existing(c, path) = load_for_form_in(&repo, Some(&home), &real()) else {
            panic!()
        };
        assert_eq!(c.agents.builder, "codex");
        assert_eq!(path, repo.join("igris.toml"));
    }

    #[test]
    fn a_file_with_an_unknown_key_is_broken_and_says_why() {
        let (repo, home) = (tmp("broken"), tmp("brokenhome"));
        std::fs::write(
            repo.join("igris.toml"),
            "[checks]\ncommand = \"t\"\nbogus = 1\n",
        )
        .unwrap();
        let Loaded::Broken(msg) = load_for_form_in(&repo, Some(&home), &real()) else {
            panic!()
        };
        assert!(
            msg.contains("igris.toml") && msg.contains("unknown field `bogus`"),
            "{msg}"
        );
    }

    #[test]
    fn answers_set_the_agents_and_the_command_and_leave_the_rest_of_the_form() {
        let snap = snap_with(&[("claude", Login::LoggedIn), ("codex", Login::LoggedIn)]);
        let mut c = Config::default();
        c.policy.risky_paths = vec!["secrets/**".into()];
        c.agents.builder_args = vec!["--x".into()];
        let mut f = PipelineForm::from_config(&c, &snap);
        f.answer("claude", "codex", "make qr", "rules").unwrap();
        let out = f.to_config().unwrap();
        assert_eq!(
            (
                out.agents.builder.as_str(),
                out.agents.reviewer.as_str(),
                out.checks.command.as_str()
            ),
            ("claude", "codex", "make qr")
        );
        assert_eq!(out.policy.risky_paths, ["secrets/**"]);
        assert_eq!(out.agents.builder_args, ["--x"]);
    }

    #[test]
    fn an_answer_that_is_not_a_kind_is_refused_and_the_form_keeps_its_value() {
        let snap = snap_with(&[("claude", Login::LoggedIn)]);
        let mut f = PipelineForm::from_config(&Config::default(), &snap);
        let before = f.clone();
        let err = f
            .answer("claude", "nope-agent", "make qr", "rules")
            .unwrap_err();
        assert!(err.contains("nope-agent"), "{err}");
        assert_eq!(
            f, before,
            "a refused answer changes nothing, not even the builder"
        );
    }

    #[test]
    fn a_fresh_config_takes_the_base_branch_the_repo_is_on() {
        let d = std::env::temp_dir().join(format!("igris-base-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for a in [
            &["init", "-q", "-b", "master"][..],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "base",
            ],
        ] {
            assert!(
                std::process::Command::new("git")
                    .args(a)
                    .current_dir(&d)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let home = d.join("nohome");
        let Loaded::Fresh(c) = load_for_form_in(&d, Some(&home), &real()) else {
            panic!("expected a fresh config");
        };
        assert_eq!(c.policy.base, "master");
        // Outside a repository the default stays.
        let plain = std::env::temp_dir().join(format!("igris-base-plain-{}", std::process::id()));
        std::fs::create_dir_all(&plain).unwrap();
        let Loaded::Fresh(c) = load_for_form_in(&plain, Some(&home), &real()) else {
            panic!("expected a fresh config");
        };
        assert_eq!(c.policy.base, "main");
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&plain);
    }
}
