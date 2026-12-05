//! The guided chain (spec 2026-11-26-guided-chain-setup): one question at a time, answered ones
//! above as history: Workspace, Assistant, Builder and Reviewer (with install, login and a live
//! check for an agent that is not ready), Decision, Checks, Test tools, Save, Try it and Done. It is
//! the first screen; `igris --home` opens the dashboard instead.
pub mod draw;
pub mod model;

use super::action::Action;
use super::connect::start_check;
use super::install::{Offer, THEN_RESCAN, install_offer};
use super::state::{Effect, State};
use super::tools_screen::{CheckState, Install};
use crate::catalog::tool;
use igris_detect::Snapshot;
use model::{ChainUi, LinkView, Proposal, Step, TestView, Want, Work, WorkMap};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::Instant;

/// Do what a chain choice asked. Only fixed commands from the catalog run: an install is the
/// tool's verified `install` argv (never for a tool without one), a check its `check` argv, a login
/// the method's own command on the terminal.
/// A click: the same as the key it stands for. Out of range or without a scan, nothing happens.
pub fn click(s: &mut State, a: Action) -> Effect {
    let (Some(c), Some(snap)) = (s.chain.as_mut(), s.snapshot.as_ref()) else {
        return Effect::None;
    };
    let want = match a {
        Action::ChainPick(i) if c.typing.is_none() && i < c.choices(snap).len() => {
            c.cursor = i;
            None
        }
        Action::ChainConfirm if c.typing.is_some() => {
            c.type_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            None
        }
        Action::ChainConfirm => c.enter(snap),
        Action::ChainTo(k) if c.typing.is_none() => {
            c.go_to(k, snap);
            None
        }
        _ => None,
    };
    want.map_or(Effect::None, |w| run(s, w))
}

pub fn run(s: &mut State, w: Want) -> Effect {
    match w {
        Want::Rescan => {
            s.rescan_wanted = true;
            Effect::None
        }
        Want::Install(id) => {
            if tool(id).and_then(|t| t.install).is_none()
                || matches!(
                    s.tools.installs.get(id),
                    Some(Install::Running(_) | Install::Done(_))
                )
            {
                return Effect::None;
            }
            s.tools
                .installs
                .insert(id, Install::Running(Instant::now()));
            sync(s);
            Effect::Install(id)
        }
        Want::Copy(id) => match tool(id).map(install_offer) {
            Some(Offer::Copy(cmd) | Offer::Script(cmd)) => {
                s.toast = Some("Copied. Run it yourself, then press r.".into());
                Effect::Copy(cmd, Some(THEN_RESCAN))
            }
            _ => Effect::None,
        },
        Want::Check(id) => {
            let effect = start_check(s, id);
            sync(s);
            effect
        }
        Want::CheckAll => {
            // Only the loop starts a job, so the due checks wait in the queue it drains; the
            // chain's own answers decide which tools are due, not the form's.
            let due = match (s.chain.as_ref(), s.snapshot.as_ref()) {
                (Some(c), Some(snap)) => c.due(snap),
                _ => vec![],
            };
            if due.is_empty() {
                // The chain draws no toast: the guidance box under the question says it.
                if let Some(c) = s.chain.as_mut() {
                    c.hint =
                        Some("Nothing to test: every tool with a live check has passed.".into());
                }
            }
            for id in due {
                if !s.verify.queue.contains(&id) {
                    s.verify.queue.push(id);
                }
            }
            Effect::None
        }
        Want::Plan => {
            plan(s);
            Effect::None
        }
        // Plan once more first: the file shown is the file on disk now, never a stale diff.
        Want::Apply => {
            let shown = s
                .chain
                .as_ref()
                .and_then(|c| c.link.as_ref())
                .map(|v| (v.path.clone(), v.diff.clone()));
            plan(s);
            let now = s
                .chain
                .as_ref()
                .and_then(|c| c.link.as_ref())
                .map(|v| (v.path.clone(), v.diff.clone()));
            if shown.is_some() && shown != now {
                // The yes was for another diff: show this one and ask again.
                if let Some(c) = s.chain.as_mut() {
                    c.hint = Some("igris.toml changed on disk since the diff was shown. Review the new diff, then press Enter again.".into());
                }
                return Effect::None;
            }
            super::review::write(s)
        }
        Want::Switch => {
            super::review::switch_target(s);
            plan(s);
            Effect::None
        }
        Want::Confirm => {
            plan(s);
            let same = s
                .chain
                .as_ref()
                .and_then(|c| c.link.as_ref())
                .is_some_and(|v| v.same);
            if let Some(c) = s.chain.as_mut() {
                if same {
                    c.confirm_link();
                } else {
                    c.hint = Some("igris.toml changed on disk since the diff was shown. Review the new plan below.".into());
                }
            }
            Effect::None
        }
        Want::StartFresh => {
            if let Some(snap) = s.snapshot.clone() {
                s.pipeline.start_fresh(&snap);
            }
            plan(s);
            Effect::None
        }
        Want::Sample => super::test_screen::start_sample(s),
        Want::Resume => super::test_screen::resume_sample(s),
        Want::Finish => {
            s.test.left_behind = super::sample::clear();
            Effect::None
        }
        Want::EnterKey(id, argv) => {
            if let Some(c) = &mut s.chain {
                c.hint = None;
            }
            super::connect::open_entry(s, id, 0, argv);
            Effect::None
        }
        Want::Attach(argv) => {
            // The login may fix what the last check found: the next scan decides, not the old result.
            if let Some(k) = s.chain.as_ref().and_then(|c| c.subject.clone()) {
                s.tools.checks.remove(k.as_str());
            }
            Effect::RunAttached(argv)
        }
    }
}

/// What the install and check engines are doing, per agent, for the chain to draw.
pub fn work_of(s: &State) -> WorkMap {
    let mut m = WorkMap::new();
    for (id, c) in &s.tools.checks {
        let w = match c {
            CheckState::Running => Work::Checking {
                secs: s
                    .tools
                    .started
                    .get(id.as_str())
                    .map_or(0, |t| t.elapsed().as_secs()),
            },
            CheckState::Passed { ms } => Work::Passed { ms: *ms },
            CheckState::Failed(f) => Work::CheckFailed {
                reason: f.reason.clone(),
                fix: f.fix.clone(),
            },
            CheckState::Pending | CheckState::Skipped => continue,
        };
        m.insert(id.clone(), w);
    }
    for (id, i) in &s.tools.installs {
        let w = match i {
            Install::Running(since) => Work::Installing {
                secs: since.elapsed().as_secs(),
            },
            Install::Done(_) => Work::InstallDone,
            Install::Failed(f) => Work::InstallFailed {
                reason: f.reason.clone(),
                fix: f.fix.clone(),
            },
        };
        m.insert((*id).to_string(), w);
    }
    m
}

/// What the Pipeline question proposes and shows, read once per scan (never per frame): the
/// command already in `igris.toml`, then the ones the repository's files suggest.
pub fn feed(s: &mut State) {
    let Some(c) = s.chain.as_mut() else {
        return;
    };
    let form = s.pipeline.form.as_ref();
    let mut proposals = vec![];
    if let Some(cmd) = form
        .map(|f| f.command.value().trim().to_string())
        .filter(|v| !v.is_empty())
    {
        proposals.push(Proposal {
            command: cmd,
            why: "in igris.toml".into(),
        });
    }
    for d in super::pipeline::detect_checks(&s.repo) {
        if !proposals.iter().any(|p| p.command == d.command) {
            proposals.push(Proposal {
                command: d.command.into(),
                why: format!("found {}", d.file),
            });
        }
    }
    c.proposals = proposals;
    c.extra = s.tools.found.clone();
    c.risky = form
        .map(|f| f.risky_paths.items.clone())
        .unwrap_or_default();
}

/// On the Link question: put the chain's answers into the form and plan the change to
/// `igris.toml` with the Review engine. One small file is read, after every key, scan and write
/// on that question, so what is shown is the file on disk now. Nothing is written here, and the
/// form is not marked as edited (the app still quits at once).
pub fn plan(s: &mut State) {
    let Some(c) = s.chain.as_ref().filter(|c| c.step == Step::Link) else {
        return;
    };
    let (builder, reviewer, check) = (c.builder.clone(), c.reviewer.clone(), c.check.clone());
    let d = c.decision.clone().unwrap_or_else(|| "rules".into());
    if c.link.is_none() {
        // A new visit: an earlier write or failure belongs to an earlier plan.
        s.review.outcome = None;
    }
    let mirrored = match (builder, reviewer, check, s.pipeline.form.as_mut()) {
        (Some(b), Some(r), Some(cmd), Some(f)) => f
            .answer(&b, &r, &cmd, &d)
            .map_err(|e| format!("{e} Press the left arrow to go back and choose another.")),
        (_, _, _, None) => Err("The setup is not ready yet: wait for the scan to finish.".into()),
        _ => Err("An answer is missing: press the left arrow to go back and answer it.".into()),
    };
    let broken = s.pipeline.broken.clone();
    let mut view = match mirrored {
        // The form keeps its old agents: show the problem and no diff, never the wrong file.
        Err(e) => LinkView {
            problems: vec![e],
            ..LinkView::default()
        },
        Ok(()) => {
            super::review::refresh(s);
            let r = &s.review;
            LinkView {
                path: r
                    .change
                    .as_ref()
                    .map(|c| c.path.display().to_string())
                    .unwrap_or_default(),
                existed: r.change.as_ref().is_some_and(|c| c.existing.is_some()),
                same: r
                    .change
                    .as_ref()
                    .is_some_and(|c| c.existing.as_deref() == Some(c.new.as_str())),
                diff: r
                    .change
                    .as_ref()
                    .map(|c| c.diff.clone())
                    .unwrap_or_default(),
                problems: r.problems.clone(),
                ..LinkView::default()
            }
        }
    };
    if let Some(msg) = broken {
        view.broken = true;
        view.problems = vec![format!(
            "The existing igris.toml cannot be used ({msg}). Start from the defaults to replace it; the old file is kept as a backup."
        )];
    }
    view.in_repo = super::review::in_repo(s);
    view.other = match (view.in_repo, s.home.is_some()) {
        (true, true) => Some("your user config folder"),
        (false, _) => Some("this repository"),
        (true, false) => None,
    };
    view.outcome = s.review.outcome.clone();
    view.shadowed = !view.in_repo && s.repo.join("igris.toml").exists();
    if let Some(c) = s.chain.as_mut() {
        c.scroll = c.scroll.min(view.diff.len().saturating_sub(1));
        c.link = Some(view);
    }
}

/// The Test question opens on its own with the doctor's checks: true when they must start now
/// (the loop spawns them). Once per visit: a running or finished run asks for nothing.
pub fn start_due(s: &mut State) -> bool {
    let on_test = s.chain.as_ref().is_some_and(|c| c.step == Step::Test);
    on_test && s.test.checks.is_none() && super::test_screen::rerun(s) == Effect::RunChecks
}

/// What the Test question reads from the engines, and a clean slate once it is left.
fn test_view(s: &State) -> TestView {
    TestView {
        checked: s.test.checks.is_some(),
        failing: s
            .test
            .checks
            .iter()
            .flatten()
            .filter(|c| !c.ok)
            .map(|c| (c.id.to_string(), c.fix.clone()))
            .collect(),
        sample_running: s.test.sample_running,
        sample: s.test.sample.clone(),
        waiting: s.test.blocked.is_some(),
        left_behind: s.test.left_behind.clone(),
    }
}

/// Hand the chain what the engines are doing now; when that changed, re-route its questions.
pub fn sync(s: &mut State) {
    let on_test = s.chain.as_ref().is_some_and(|c| c.step == Step::Test);
    // Off Test nothing of it is kept, so the next visit checks again. A run in flight finishes
    // first. The dashboard (no chain) keeps its own results.
    if s.chain.is_some() && !on_test && !s.test.sample_running && !s.test.running {
        s.test.checks = None;
        s.test.sample = None;
    }
    let view = test_view(s);
    let work = work_of(s);
    let (Some(c), Some(snap)) = (s.chain.as_mut(), s.snapshot.as_ref()) else {
        return;
    };
    c.test = view;
    // A result can shrink the choices (Carry on, Start over, Finish become Continue): keep the
    // cursor on a row that exists, or Enter would do nothing.
    if c.step == Step::Test && c.cursor >= c.choices(snap).len() {
        c.cursor = 0;
    }
    if c.work != work {
        c.work = work;
        c.resettle(snap, snap);
    }
}

/// A key in the chain. `snap` is `None` during the first scan: only quit works then. The answer is
/// an `Action` only for what the app loop already handles (quit, re-scan); everything else is
/// handled here.
pub fn key(ui: &mut ChainUi, snap: Option<&Snapshot>, k: KeyEvent) -> Option<Action> {
    let ctrl_c = k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl_c {
        return Some(Action::Quit);
    }
    // An open text field takes every other key, `q` and `r` included.
    if ui.typing.is_some() {
        ui.type_key(k);
        return None;
    }
    if k.code == KeyCode::Char('q') {
        return Some(Action::Quit);
    }
    let snap = snap?;
    let n = ui.choices(snap).len();
    match k.code {
        KeyCode::Up if n > 0 => ui.cursor = (ui.cursor + n - 1) % n,
        KeyCode::Down if n > 0 => ui.cursor = (ui.cursor + 1) % n,
        KeyCode::PageDown if ui.step == Step::Link => ui.scroll_diff(ui.page() as isize),
        KeyCode::PageUp if ui.step == Step::Link => ui.scroll_diff(-(ui.page() as isize)),
        KeyCode::Enter => return ui.enter(snap).map(Action::Chain),
        KeyCode::Left | KeyCode::Esc => ui.back(snap),
        KeyCode::Char('r') => return Some(Action::Rescan),
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::model::Step;
    use super::*;
    use crate::tui::detect_worker::Msg;
    use crate::tui::state::State;
    use crate::tui::tools_screen::tests::{app, snap};
    use igris_detect::Login::LoggedIn;

    fn k(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn ready() -> Snapshot {
        snap(&[("claude", true, LoggedIn), ("codex", true, LoggedIn)])
    }

    /// On the Builder question: the Assistant question (the first) answered with its default.
    fn started(s: &Snapshot) -> ChainUi {
        let mut u = ChainUi::new();
        u.settle(s);
        u.enter(s);
        u
    }

    #[test]
    fn up_down_wrap_and_enter_advances() {
        let s = ready();
        let mut u = started(&s);
        let n = u.choices(&s).len();
        assert_eq!(key(&mut u, Some(&s), k(KeyCode::Up)), None);
        assert_eq!(u.cursor, n - 1);
        key(&mut u, Some(&s), k(KeyCode::Down));
        assert_eq!(u.cursor, 0);
        assert_eq!(
            key(&mut u, Some(&s), k(KeyCode::Enter)),
            Some(Action::Chain(Want::Rescan))
        );
        assert_eq!(u.step, Step::Reviewer);
    }

    #[test]
    fn left_goes_back() {
        let s = ready();
        let mut u = started(&s);
        key(&mut u, Some(&s), k(KeyCode::Enter));
        assert_eq!(u.step, Step::Reviewer);
        key(&mut u, Some(&s), k(KeyCode::Left));
        assert_eq!(u.step, Step::Builder);
    }

    #[test]
    fn choosing_an_agent_requests_a_scan_but_moving_the_cursor_does_not() {
        let mut st = at_builder_app();
        let snap = st.snapshot.clone().unwrap();
        let action = key(st.chain.as_mut().unwrap(), Some(&snap), k(KeyCode::Down));
        assert_eq!(action, None);
        assert!(!st.rescan_wanted);

        let action = key(st.chain.as_mut().unwrap(), Some(&snap), k(KeyCode::Enter));
        if let Some(action) = action {
            update(&mut st, action);
        }
        assert!(st.rescan_wanted, "choosing the builder requests a scan");
    }

    /// The app on the Builder question (the Assistant answered with its default).
    fn at_builder_app() -> State {
        let mut st = State::new((100, 30));
        st.chain = Some(ChainUi::new());
        st.apply(WorkerMsg::Detected(Box::new(ready())));
        st.chain.as_mut().unwrap().enter(&ready());
        st
    }

    #[test]
    fn a_click_does_what_the_matching_key_does() {
        let mut st = at_builder_app();
        let before = st.chain.as_ref().unwrap().cursor;
        assert_eq!(update(&mut st, Action::ChainPick(1)), Eff::None);
        assert_eq!(st.chain.as_ref().unwrap().cursor, 1);
        assert_ne!(before, 1);
        // Out of range: nothing moves.
        update(&mut st, Action::ChainPick(99));
        assert_eq!(st.chain.as_ref().unwrap().cursor, 1);
        // The action row is Enter.
        update(&mut st, Action::ChainConfirm);
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Reviewer);
        assert!(
            st.rescan_wanted,
            "confirming an agent by mouse requests a scan"
        );
        // An answered line goes back to its question.
        update(&mut st, Action::ChainTo(2));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Builder);
    }

    #[test]
    fn esc_goes_back_like_left_and_never_quits() {
        let s = ready();
        let mut u = started(&s);
        key(&mut u, Some(&s), k(KeyCode::Enter));
        assert_eq!(u.step, Step::Reviewer);
        assert_eq!(key(&mut u, Some(&s), k(KeyCode::Esc)), None);
        assert_eq!(u.step, Step::Builder);
        assert_eq!(key(&mut u, Some(&s), k(KeyCode::Esc)), None);
        assert_eq!(u.step, Step::Assistant);
        assert_eq!(
            key(&mut u, Some(&s), k(KeyCode::Esc)),
            None,
            "on the first question Esc stays put"
        );
        assert_eq!(u.step, Step::Assistant);
    }

    #[test]
    fn r_asks_for_a_rescan() {
        let s = ready();
        let mut u = started(&s);
        assert_eq!(
            key(&mut u, Some(&s), k(KeyCode::Char('r'))),
            Some(Action::Rescan)
        );
    }

    #[test]
    fn q_and_ctrl_c_quit() {
        let s = ready();
        let mut u = started(&s);
        assert_eq!(
            key(&mut u, Some(&s), k(KeyCode::Char('q'))),
            Some(Action::Quit)
        );
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(key(&mut u, Some(&s), ctrl_c), Some(Action::Quit));
    }

    #[test]
    fn during_the_first_scan_only_quit_works() {
        let mut u = ChainUi::new();
        assert_eq!(key(&mut u, None, k(KeyCode::Enter)), None);
        assert_eq!(key(&mut u, None, k(KeyCode::Char('r'))), None);
        assert_eq!(u, ChainUi::new());
        assert_eq!(key(&mut u, None, k(KeyCode::Char('q'))), Some(Action::Quit));
    }

    use crate::catalog::TOOLS;
    use crate::job::{JobEnd, JobId};
    use crate::tui::state::update;
    use igris_detect::Login::LoggedOut;
    use model::Work;

    fn job_of(id: &str) -> JobId {
        JobId(TOOLS.iter().position(|t| t.id == id).unwrap() as u32)
    }

    fn ended(code: Option<i32>, lines: &[&str]) -> JobEnd {
        JobEnd {
            code,
            tail: lines.iter().map(|l| (*l).to_string()).collect(),
            timed_out: false,
            started: true,
        }
    }

    /// The chain with claude installed but logged out and codex ready, both answered.
    fn connecting() -> State {
        let s = snap(&[("claude", true, LoggedOut), ("codex", true, LoggedIn)]);
        let mut st = app(s.clone(), None);
        let mut u = ChainUi::new();
        u.assistant = Some("cli".into());
        u.builder = Some("claude".into());
        u.reviewer = Some("codex".into());
        u.decision = Some("rules".into());
        u.step = Step::End;
        st.chain = Some(u);
        st.apply(Msg::Detected(Box::new(s)));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Connect);
        st
    }

    #[test]
    fn choosing_install_starts_one_install_and_a_second_choice_does_not_start_another() {
        let mut s = ready();
        s.herdr.found = false;
        let mut st = app(s.clone(), None);
        st.chain = Some(ChainUi::new());
        st.apply(Msg::Detected(Box::new(s)));
        assert_eq!(
            update(&mut st, Action::Chain(Want::Install("herdr"))),
            Effect::Install("herdr")
        );
        assert!(matches!(
            st.tools.installs.get("herdr"),
            Some(Install::Running(_))
        ));
        assert_eq!(
            update(&mut st, Action::Chain(Want::Install("herdr"))),
            Effect::None
        );
        assert!(matches!(
            work_of(&st).get("herdr"),
            Some(Work::Installing { .. })
        ));
    }

    #[test]
    fn nothing_is_run_for_a_tool_without_a_verified_install_command() {
        let mut st = connecting();
        assert_eq!(
            update(&mut st, Action::Chain(Want::Install("claude"))),
            Effect::None,
            "a vendor script is copied for the user, never run"
        );
        assert!(st.tools.installs.is_empty());
        assert_eq!(
            update(&mut st, Action::Chain(Want::Copy("claude"))),
            Effect::Copy(
                crate::tui::install::script_line(tool("claude").unwrap(), cfg!(windows))
                    .unwrap()
                    .into(),
                Some(THEN_RESCAN)
            )
        );
        assert_eq!(
            update(&mut st, Action::Chain(Want::Copy("herdr"))),
            Effect::None,
            "a command that can run is never only copied"
        );
    }

    #[test]
    fn a_check_result_reaches_the_chain_and_passes_the_step() {
        let mut st = connecting();
        assert_eq!(
            update(&mut st, Action::Chain(Want::Check("claude"))),
            Effect::Check("claude")
        );
        assert!(matches!(
            work_of(&st).get("claude"),
            Some(Work::Checking { .. })
        ));
        st.apply(Msg::Job(job_of("claude"), ended(Some(0), &["ok"])));
        let u = st.chain.as_ref().unwrap();
        assert_eq!(u.step, Step::Pipeline, "{:?}", u.work);
        assert!(
            u.history(st.snapshot.as_ref().unwrap())
                .iter()
                .any(|h| h.2.starts_with("replied in"))
        );
    }

    #[test]
    fn a_stored_key_runs_one_check_and_advances_to_decision() {
        let snap = snap(&[("claude", true, LoggedIn), ("codex", true, LoggedOut)]);
        let mut st = app(snap.clone(), None);
        let mut chain = ChainUi::new();
        chain.assistant = Some("cli".into());
        chain.builder = Some("codex".into());
        chain.reviewer = Some("claude".into());
        chain.step = Step::End;
        st.chain = Some(chain);
        st.apply(Msg::Detected(Box::new(snap.clone())));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Connect);

        let argv = &["codex", "login", "--with-api-key"];
        update(&mut st, Action::Chain(Want::EnterKey("codex", argv)));
        st.tools.key.insert('x');
        assert_eq!(update(&mut st, Action::Activate), Effect::StoreKey(argv));
        st.apply(Msg::Job(
            super::super::connect::STORE_JOB,
            ended(Some(0), &[]),
        ));
        assert!(st.rescan_wanted);
        assert!(st.verify.queue.is_empty(), "wait for the requested scan");
        assert_eq!(st.start_requested_scan(), Effect::Rescan);
        assert!(st.verify.queue.is_empty(), "the scan has not finished");
        st.apply(Msg::Detected(Box::new(snap)));
        assert_eq!(std::mem::take(&mut st.verify.queue), ["codex"]);
        assert_eq!(
            super::super::connect::start_check(&mut st, "codex"),
            Effect::Check("codex")
        );
        assert!(st.verify.queue.is_empty());
        st.apply(Msg::Job(job_of("codex"), ended(Some(0), &[])));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Decision);
        assert!(st.verify.queue.is_empty());
    }

    #[test]
    fn a_failed_check_keeps_the_chain_on_connect_with_the_reason_and_the_choice_unchanged() {
        let mut st = connecting();
        update(&mut st, Action::Chain(Want::Check("claude")));
        st.apply(Msg::Job(
            job_of("claude"),
            ended(Some(1), &["Not logged in"]),
        ));
        let u = st.chain.as_ref().unwrap();
        assert_eq!(
            (u.step, u.builder.as_deref()),
            (Step::Connect, Some("claude"))
        );
        assert!(
            matches!(u.work.get("claude"), Some(Work::CheckFailed { .. })),
            "{:?}",
            u.work
        );
    }

    #[test]
    fn log_in_clears_the_old_result_and_asks_the_loop_to_run_the_login_on_the_terminal() {
        let mut st = connecting();
        update(&mut st, Action::Chain(Want::Check("claude")));
        st.apply(Msg::Job(
            job_of("claude"),
            ended(Some(1), &["Not logged in"]),
        ));
        let argv: &'static [&'static str] = &["claude", "auth", "login"];
        assert_eq!(
            update(&mut st, Action::Chain(Want::Attach(argv))),
            Effect::RunAttached(argv)
        );
        assert!(
            !st.tools.checks.contains_key("claude"),
            "the next scan decides"
        );
    }

    #[test]
    fn a_rescan_during_an_install_keeps_the_question() {
        let s = snap(&[("claude", false, LoggedIn), ("codex", true, LoggedIn)]);
        let mut st = app(s.clone(), None);
        let mut u = ChainUi::new();
        u.assistant = Some("cli".into());
        u.builder = Some("claude".into());
        u.reviewer = Some("codex".into());
        u.decision = Some("rules".into());
        u.step = Step::End;
        st.chain = Some(u);
        st.tools
            .installs
            .insert("claude", Install::Running(std::time::Instant::now()));
        st.apply(Msg::Detected(Box::new(s.clone())));
        st.apply(Msg::Detected(Box::new(s)));
        let u = st.chain.as_ref().unwrap();
        assert_eq!(
            (u.step, u.subject.as_deref(), u.builder.as_deref()),
            (Step::Connect, Some("claude"), Some("claude"))
        );
    }

    #[test]
    fn a_scan_settles_the_chain() {
        let mut st = app(ready(), None);
        st.chain = Some(ChainUi::new());
        st.apply(Msg::Detected(Box::new(ready())));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Assistant);
    }

    #[test]
    fn a_second_scan_keeps_the_cursor_where_the_user_moved_it() {
        let mut st = app(ready(), None);
        st.chain = Some(ChainUi::new());
        st.apply(Msg::Detected(Box::new(ready())));
        let s = st.snapshot.clone().unwrap();
        // The Assistant question has a dim row; the agent lists are where the cursor can rest.
        key(st.chain.as_mut().unwrap(), Some(&s), k(KeyCode::Enter));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Builder);
        key(st.chain.as_mut().unwrap(), Some(&s), k(KeyCode::Down));
        let moved = st.chain.as_ref().unwrap().cursor;
        assert_ne!(moved, 0, "the cursor moved off the default");
        st.apply(Msg::Detected(Box::new(ready())));
        assert_eq!(st.chain.as_ref().unwrap().cursor, moved);
    }

    #[test]
    fn ten_keypresses_or_fewer_reach_the_pipeline_question_on_a_ready_machine() {
        let s = ready();
        let mut u = ChainUi::new();
        u.settle(&s);
        let mut keys = 0;
        while u.step != Step::Pipeline && keys < 10 {
            key(&mut u, Some(&s), k(KeyCode::Enter));
            keys += 1;
        }
        assert_eq!(u.step, Step::Pipeline);
        assert_eq!(
            keys, 4,
            "B1: one Enter per question: assistant, builder, reviewer, decision"
        );
    }

    use super::model::Proposal;

    fn on_pipeline() -> (Snapshot, ChainUi) {
        let s = ready();
        let mut u = ChainUi::new();
        u.settle(&s);
        for _ in 0..4 {
            key(&mut u, Some(&s), k(KeyCode::Enter));
        }
        assert_eq!(u.step, Step::Pipeline);
        (s, u)
    }

    fn type_text(u: &mut ChainUi, s: &Snapshot, text: &str) {
        for c in text.chars() {
            assert_eq!(key(u, Some(s), k(KeyCode::Char(c))), None);
        }
    }

    #[test]
    fn q_and_r_are_letters_while_the_command_field_is_open() {
        let (s, mut u) = on_pipeline();
        key(&mut u, Some(&s), k(KeyCode::Enter));
        assert!(u.typing.is_some());
        type_text(&mut u, &s, "make qr");
        assert_eq!(u.typing.as_ref().map(|i| i.value()), Some("make qr"));
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(
            key(&mut u, Some(&s), ctrl_c),
            Some(Action::Quit),
            "Ctrl-C always quits"
        );
    }

    #[test]
    fn esc_closes_the_field_and_the_question_stays() {
        let (s, mut u) = on_pipeline();
        key(&mut u, Some(&s), k(KeyCode::Enter));
        type_text(&mut u, &s, "x");
        assert_eq!(key(&mut u, Some(&s), k(KeyCode::Esc)), None);
        assert_eq!((u.step, u.typing.is_none()), (Step::Pipeline, true));
    }

    #[test]
    fn enter_in_the_field_stores_the_command_and_opens_verify() {
        let (s, mut u) = on_pipeline();
        key(&mut u, Some(&s), k(KeyCode::Enter));
        type_text(&mut u, &s, "make verify");
        assert_eq!(
            key(&mut u, Some(&s), k(KeyCode::Enter)),
            None,
            "nothing runs"
        );
        assert_eq!(
            (u.step, u.check.as_deref()),
            (Step::Verify, Some("make verify"))
        );
    }

    #[test]
    fn a_pasted_looking_run_of_keys_never_reaches_an_effect() {
        // The check command is the user's text: it is stored, never turned into something to run
        // here (AGENTS.md: the app runs only fixed commands).
        let mut st = app(ready(), None);
        st.chain = Some(ChainUi::new());
        st.apply(Msg::Detected(Box::new(ready())));
        let s = st.snapshot.clone().unwrap();
        for _ in 0..3 {
            key(st.chain.as_mut().unwrap(), Some(&s), k(KeyCode::Enter));
        }
        let c = st.chain.as_mut().unwrap();
        c.step = Step::Pipeline;
        c.typing = Some(crate::tui::input::Input::new("rm -rf /tmp/x; touch y"));
        assert_eq!(key(c, Some(&s), k(KeyCode::Enter)), None);
        assert_eq!(c.check.as_deref(), Some("rm -rf /tmp/x; touch y"));
        assert_eq!(update(&mut st, Action::Chain(Want::CheckAll)), Effect::None);
        assert!(
            st.verify.queue.iter().all(|id| tool(id).is_some()),
            "only catalog tools are ever queued"
        );
    }

    #[test]
    fn check_all_queues_each_due_tool_once_for_the_loop_to_start() {
        let mut st = app(ready(), None);
        let mut u = ChainUi::new();
        u.assistant = Some("cli".into());
        u.builder = Some("claude".into());
        u.reviewer = Some("codex".into());
        u.decision = Some("rules".into());
        u.check = Some("cargo test".into());
        u.step = Step::Verify;
        st.chain = Some(u);
        st.apply(Msg::Detected(Box::new(ready())));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Verify);
        assert_eq!(update(&mut st, Action::Chain(Want::CheckAll)), Effect::None);
        assert_eq!(st.verify.queue, ["herdr", "claude", "codex"]);
        update(&mut st, Action::Chain(Want::CheckAll));
        assert_eq!(
            st.verify.queue.len(),
            3,
            "a second ask does not queue them twice"
        );
        assert!(
            !st.verify.pending,
            "the form's builder and reviewer must not decide what is checked"
        );
    }

    #[test]
    fn a_scan_feeds_the_pipeline_question_from_the_repository_and_the_config() {
        let dir = std::env::temp_dir().join(format!("igris-chain-feed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\n").unwrap();
        let mut st = app(ready(), None);
        st.repo = dir.clone();
        st.chain = Some(ChainUi::new());
        st.apply(Msg::Detected(Box::new(ready())));
        let u = st.chain.as_ref().unwrap();
        assert_eq!(
            u.proposals,
            [Proposal {
                command: "cargo test".into(),
                why: "found Cargo.toml".into()
            }]
        );
        assert!(!u.risky.is_empty(), "the default risky paths are shown");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_all_with_nothing_due_says_so_instead_of_doing_nothing() {
        let mut st = app(ready(), None);
        let mut u = ChainUi::new();
        u.assistant = Some("cli".into());
        u.builder = Some("claude".into());
        u.reviewer = Some("codex".into());
        u.decision = Some("rules".into());
        u.check = Some("cargo test".into());
        u.step = Step::Verify;
        st.chain = Some(u);
        st.apply(Msg::Detected(Box::new(ready())));
        for id in ["herdr", "claude", "codex"] {
            st.chain
                .as_mut()
                .unwrap()
                .work
                .insert(id.into(), Work::Passed { ms: 1 });
        }
        assert_eq!(update(&mut st, Action::Chain(Want::CheckAll)), Effect::None);
        assert!(st.verify.queue.is_empty());
        let c = st.chain.as_ref().unwrap();
        let said = c.blocker(st.snapshot.as_ref().unwrap());
        assert!(
            said.is_some_and(|t| t.contains("Nothing to test")),
            "a key that changes nothing must say why, in the chain's own box (it draws no toast)"
        );
    }

    use crate::tui::apply::DiffLine;
    use crate::tui::detect_worker::Msg as WorkerMsg;
    use crate::tui::state::Effect as Eff;

    /// A persistent repository (and "home") on disk; the chain stands on Link with these answers.
    fn link_app(toml: Option<&str>) -> (State, std::path::PathBuf, std::path::PathBuf) {
        let base = igris_core::testdir::make("link");
        let (repo, home) = (base.join("repo"), base.join("home"));
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        if let Some(t) = toml {
            std::fs::write(repo.join("igris.toml"), t).unwrap();
        }
        let mut st = State::new((100, 30));
        st.repo = repo.clone();
        st.home = Some(home.clone());
        let mut u = ChainUi::new();
        u.assistant = Some("cli".into());
        u.builder = Some("claude".into());
        u.reviewer = Some("codex".into());
        u.decision = Some("rules".into());
        u.check = Some("make qr".into());
        u.verified = true;
        u.step = Step::Link;
        st.chain = Some(u);
        st.apply(WorkerMsg::Detected(Box::new(ready())));
        (st, repo, home)
    }

    fn link(st: &State) -> &super::model::LinkView {
        st.chain.as_ref().unwrap().link.as_ref().expect("planned")
    }

    fn adds(st: &State) -> Vec<String> {
        link(st)
            .diff
            .iter()
            .filter_map(|l| match l {
                DiffLine::Add(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_plan_mirrors_the_chains_answers_into_a_diff_and_writes_nothing() {
        let (mut st, repo, _) = link_app(None);
        plan(&mut st);
        let v = link(&st);
        assert!(v.in_repo && !v.existed && !v.same, "{v:?}");
        assert!(v.path.ends_with("igris.toml"));
        let a = adds(&st).join("\n");
        assert!(
            a.contains("builder = \"claude\"") && a.contains("reviewer = \"codex\""),
            "{a}"
        );
        assert!(a.contains("command = \"make qr\""), "{a}");
        assert!(
            !repo.join("igris.toml").exists(),
            "nothing is written before the yes"
        );
        assert!(
            !st.dirty,
            "a plan is not an unsaved edit: q must still quit at once"
        );
        let snap = st.snapshot.clone().expect("a scan");
        st.apply(Msg::Detected(Box::new(snap)));
        assert!(!st.dirty, "a scan between the plan and q is no edit either");
        assert_eq!(update(&mut st, Action::Quit), Eff::Quit);
    }

    #[test]
    fn the_chosen_decision_model_is_in_the_diff_and_one_that_cannot_run_is_a_problem() {
        let (mut st, _, _) = link_app(None);
        st.chain.as_mut().unwrap().decision = Some("laya".into());
        plan(&mut st);
        let a = adds(&st).join("\n");
        assert!(a.contains("backend = \"laya\""), "{a}");

        // Jev has no key on this machine: nothing is written for it, and the reason is in words.
        let (mut st, _, _) = link_app(None);
        st.chain.as_mut().unwrap().decision = Some("jev".into());
        plan(&mut st);
        let v = link(&st);
        assert!(v.diff.is_empty(), "{:?}", v.diff);
        assert!(
            v.problems.iter().any(|p| p.contains("jev")),
            "{:?}",
            v.problems
        );
    }

    #[test]
    fn an_existing_file_shows_only_what_changes() {
        let (mut st, _, _) = link_app(Some(
            "[agents]\nbuilder = \"codex\"\nreviewer = \"codex\"\n[checks]\ncommand = \"make qr\"\n",
        ));
        plan(&mut st);
        let v = link(&st);
        assert!(v.existed && !v.same);
        let removed: Vec<_> = v
            .diff
            .iter()
            .filter(|l| matches!(l, DiffLine::Del(t) if t.contains("builder")))
            .collect();
        assert_eq!(removed.len(), 1, "only the builder changed: {:?}", v.diff);
        assert!(adds(&st).iter().any(|l| l.contains("builder = \"claude\"")));
    }

    #[test]
    fn apply_writes_the_planned_change_and_the_chain_then_offers_continue() {
        let (mut st, repo, _) = link_app(None);
        plan(&mut st);
        let Eff::Write(change) = update(&mut st, Action::Chain(Want::Apply)) else {
            panic!("a yes writes");
        };
        assert!(
            !repo.join("igris.toml").exists(),
            "the effect is not the write"
        );
        crate::tui::apply::apply(&change).unwrap();
        st.finish_apply(Ok(crate::tui::apply::Applied {
            path: change.path.clone(),
            backup: None,
        }));
        let v = link(&st);
        assert!(v.same, "the file matches after the write");
        assert!(
            v.outcome
                .as_ref()
                .is_some_and(|o| o.as_ref().is_ok_and(|t| t.contains("Wrote")))
        );
        let c = st.chain.as_mut().unwrap();
        assert_eq!(c.step, Step::Link, "the user sees where it went first");
        assert_eq!(c.choices(st.snapshot.as_ref().unwrap())[0].id, "continue");
    }

    #[test]
    fn a_file_changed_on_disk_after_the_diff_was_shown_is_shown_again_and_not_written_blind() {
        let (mut st, repo, _) = link_app(None);
        plan(&mut st);
        std::fs::write(repo.join("igris.toml"), "# written by hand meanwhile\n").unwrap();
        assert_eq!(
            update(&mut st, Action::Chain(Want::Apply)),
            Eff::None,
            "the user approved another diff: show the new one first"
        );
        let said = st
            .chain
            .as_ref()
            .unwrap()
            .blocker(st.snapshot.as_ref().unwrap());
        assert!(
            said.as_deref()
                .is_some_and(|t| t.contains("changed on disk")),
            "{said:?}"
        );
        assert!(
            link(&st)
                .diff
                .iter()
                .any(|l| matches!(l, DiffLine::Del(t) if t.contains("by hand"))),
            "the new diff is on screen"
        );
        let Eff::Write(change) = update(&mut st, Action::Chain(Want::Apply)) else {
            panic!("the second yes writes what is on screen");
        };
        assert_eq!(
            change.existing.as_deref(),
            Some("# written by hand meanwhile\n")
        );
    }

    #[test]
    fn a_new_visit_to_link_forgets_the_last_write() {
        let (mut st, _, _) = link_app(None);
        plan(&mut st);
        update(&mut st, Action::Chain(Want::Apply));
        st.finish_apply(Err("denied".into()));
        assert!(link(&st).outcome.is_some());
        let snap = st.snapshot.clone().unwrap();
        let c = st.chain.as_mut().unwrap();
        c.back(&snap);
        c.step = Step::Link;
        plan(&mut st);
        assert_eq!(
            link(&st).outcome,
            None,
            "an old write or failure is not this plan's"
        );
    }

    #[test]
    fn a_missing_answer_is_a_problem_in_words_not_the_forms_old_value() {
        let (mut st, _, _) = link_app(Some("[agents]\nreviewer = \"codex\"\n"));
        st.chain.as_mut().unwrap().reviewer = None;
        plan(&mut st);
        let v = link(&st);
        assert!(v.diff.is_empty(), "{v:?}");
        assert!(v.problems.iter().any(|p| p.contains("missing")), "{v:?}");
    }

    #[test]
    fn an_unusable_answer_says_how_to_get_out() {
        let (mut st, _, _) = link_app(None);
        st.chain.as_mut().unwrap().builder = Some("no-such-agent".into());
        plan(&mut st);
        assert!(
            link(&st).problems.iter().any(|p| p.contains("go back")),
            "{:?}",
            link(&st)
        );
    }

    #[test]
    fn a_failed_write_keeps_the_chain_on_link_with_the_reason_and_the_file_untouched() {
        let (mut st, repo, _) = link_app(None);
        plan(&mut st);
        update(&mut st, Action::Chain(Want::Apply));
        st.finish_apply(Err("denied".into()));
        let v = link(&st);
        assert!(!v.same, "nothing was written");
        assert_eq!(v.outcome, Some(Err("denied".into())));
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Link);
        assert!(!repo.join("igris.toml").exists());
    }

    #[test]
    fn switch_flips_between_this_repository_and_the_user_config_folder() {
        let (mut st, repo, home) = link_app(None);
        plan(&mut st);
        update(&mut st, Action::Chain(Want::Switch));
        let v = link(&st);
        // The user config folder is platform-specific (APPDATA wins on Windows): ask the same
        // function the engine uses, never assume it sits under the home folder.
        let want = crate::tui::apply::Target::UserConfig.path(&repo, &home);
        assert!(!v.in_repo && v.path == want.display().to_string(), "{v:?}");
        update(&mut st, Action::Chain(Want::Switch));
        assert!(link(&st).in_repo);
    }

    #[test]
    fn an_unreadable_file_says_so_and_start_fresh_plans_the_defaults() {
        let (mut st, _, _) = link_app(Some("this is [ not toml"));
        plan(&mut st);
        let v = link(&st);
        assert!(v.broken && !v.problems.is_empty(), "{v:?}");
        update(&mut st, Action::Chain(Want::StartFresh));
        let v = link(&st);
        assert!(!v.broken && v.problems.is_empty(), "{v:?}");
        assert!(
            adds(&st)
                .iter()
                .any(|l| l.contains("command = \"make qr\""))
        );
    }

    #[test]
    fn an_answer_the_form_does_not_know_is_a_problem_in_words_not_a_silent_old_value() {
        let (mut st, _, _) = link_app(Some("[agents]\nbuilder = \"codex\"\n"));
        st.chain.as_mut().unwrap().builder = Some("no-such-agent".into());
        plan(&mut st);
        let v = link(&st);
        assert!(
            v.diff.is_empty(),
            "no diff is shown for a builder that was not set"
        );
        assert!(
            v.problems.iter().any(|p| p.contains("no-such-agent")),
            "{v:?}"
        );
    }

    #[test]
    fn planning_does_nothing_off_the_link_question() {
        let (mut st, _, _) = link_app(None);
        st.chain.as_mut().unwrap().step = Step::Verify;
        plan(&mut st);
        assert!(st.chain.as_ref().unwrap().link.is_none());
    }

    #[test]
    fn page_keys_scroll_the_diff_and_up_down_still_move_the_cursor() {
        let (mut st, _, _) = link_app(None);
        plan(&mut st);
        let s = st.snapshot.clone().unwrap();
        let c = st.chain.as_mut().unwrap();
        key(c, Some(&s), k(KeyCode::PageDown));
        assert!(c.scroll > 0);
        key(c, Some(&s), k(KeyCode::PageUp));
        assert_eq!(c.scroll, 0);
        key(c, Some(&s), k(KeyCode::Down));
        assert_eq!((c.cursor, c.scroll), (1, 0));
    }

    #[test]
    fn continue_on_a_matching_file_ends_link_after_a_fresh_check() {
        let (mut st, repo, _) = link_app(None);
        plan(&mut st);
        let Eff::Write(change) = update(&mut st, Action::Chain(Want::Apply)) else {
            panic!("writes");
        };
        crate::tui::apply::apply(&change).unwrap();
        st.finish_apply(Ok(crate::tui::apply::Applied {
            path: repo.join("igris.toml"),
            backup: None,
        }));
        assert_eq!(update(&mut st, Action::Chain(Want::Confirm)), Eff::None);
        let c = st.chain.as_ref().unwrap();
        assert_eq!((c.step, c.linked), (Step::Test, true));
    }

    #[test]
    fn continue_after_the_file_vanished_keeps_link_open_with_the_new_plan() {
        let (mut st, repo, _) = link_app(None);
        plan(&mut st);
        let Eff::Write(change) = update(&mut st, Action::Chain(Want::Apply)) else {
            panic!("writes");
        };
        crate::tui::apply::apply(&change).unwrap();
        st.finish_apply(Ok(crate::tui::apply::Applied {
            path: repo.join("igris.toml"),
            backup: None,
        }));
        std::fs::remove_file(repo.join("igris.toml")).unwrap();
        assert_eq!(update(&mut st, Action::Chain(Want::Confirm)), Eff::None);
        let c = st.chain.as_ref().unwrap();
        assert_eq!(
            (c.step, c.linked),
            (Step::Link, false),
            "not answered: the file is gone"
        );
        assert!(!link(&st).same, "the new plan is on screen");
        let said = c.blocker(st.snapshot.as_ref().unwrap());
        assert!(said.is_some_and(|t| t.contains("changed on disk")));
    }

    #[test]
    fn a_user_config_write_says_when_the_repository_file_takes_precedence() {
        let (mut st, _, _) = link_app(Some("[agents]\nbuilder = \"codex\"\n"));
        plan(&mut st);
        assert!(!link(&st).shadowed, "the repository file is the target");
        update(&mut st, Action::Chain(Want::Switch));
        assert!(link(&st).shadowed);
        let notes = st.chain.as_ref().unwrap().note().join(" ");
        assert!(notes.contains("takes precedence"), "{notes}");
    }

    #[test]
    fn a_user_config_write_with_no_repository_file_is_not_shadowed() {
        let (mut st, _, _) = link_app(None);
        plan(&mut st);
        update(&mut st, Action::Chain(Want::Switch));
        assert!(!link(&st).shadowed);
        assert!(
            st.chain
                .as_ref()
                .unwrap()
                .note()
                .iter()
                .all(|n| !n.contains("precedence"))
        );
    }

    // ---- Slice 4c: Test and Done ----

    fn check(id: &'static str, ok: bool) -> crate::doctor::Check {
        crate::doctor::Check {
            id,
            ok,
            detail: String::new(),
            fix: if ok {
                String::new()
            } else {
                format!("fix {id}")
            },
        }
    }

    /// Link answered with a written file: the chain stands on Test.
    fn at_test() -> State {
        let (mut st, repo, _) = link_app(None);
        plan(&mut st);
        let Eff::Write(change) = update(&mut st, Action::Chain(Want::Apply)) else {
            panic!("writes");
        };
        crate::tui::apply::apply(&change).unwrap();
        st.finish_apply(Ok(crate::tui::apply::Applied {
            path: repo.join("igris.toml"),
            backup: None,
        }));
        update(&mut st, Action::Chain(Want::Confirm));
        sync(&mut st);
        st
    }

    fn ids(st: &State) -> Vec<String> {
        let c = st.chain.as_ref().unwrap();
        c.choices(st.snapshot.as_ref().unwrap())
            .into_iter()
            .map(|c| c.id)
            .collect()
    }

    /// Press Enter on the highlighted row.
    fn enter(st: &mut State) -> Eff {
        let snap = st.snapshot.clone().unwrap();
        match st.chain.as_mut().unwrap().enter(&snap) {
            Some(w) => update(st, Action::Chain(w)),
            None => Eff::None,
        }
    }

    #[test]
    fn linking_opens_test_and_the_checks_start_once_with_no_key() {
        let mut st = at_test();
        assert_eq!(st.chain.as_ref().unwrap().step, Step::Test);
        assert!(start_due(&mut st), "the checks start by themselves");
        assert!(st.test.running);
        assert!(!start_due(&mut st), "once: they are running");
        st.apply(WorkerMsg::Checked(vec![check("repo", true)]));
        assert!(!start_due(&mut st), "once: they have a result");
    }

    #[test]
    fn the_checks_do_not_start_off_the_test_question() {
        let (mut st, _, _) = link_app(None);
        assert!(!start_due(&mut st));
        assert!(!st.test.running);
    }

    #[test]
    fn while_the_checks_run_nothing_can_be_picked() {
        let mut st = at_test();
        start_due(&mut st);
        sync(&mut st);
        assert!(ids(&st).is_empty());
        let c = st.chain.as_ref().unwrap();
        assert!(c.wait_line(st.snapshot.as_ref().unwrap()).is_some());
    }

    #[test]
    fn the_sample_is_first_and_enter_is_the_yes() {
        let mut st = at_test();
        start_due(&mut st);
        st.apply(WorkerMsg::Checked(vec![check("repo", true)]));
        sync(&mut st);
        assert_eq!(ids(&st), ["sample", "skip"]);
        assert_eq!(enter(&mut st), Eff::RunSample);
        assert!(st.test.sample_running);
    }

    #[test]
    fn a_second_sample_while_one_runs_is_ignored() {
        let mut st = at_test();
        assert_eq!(run(&mut st, Want::Sample), Eff::RunSample);
        assert_eq!(run(&mut st, Want::Sample), Eff::None, "no second run");
        sync(&mut st);
        assert!(ids(&st).is_empty(), "nothing to pick while it runs");
    }

    #[test]
    fn a_passed_sample_continues_to_done_and_the_setup_is_tested() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Ok("done: all green".into())));
        sync(&mut st);
        assert_eq!(ids(&st), ["continue"]);
        enter(&mut st);
        let c = st.chain.as_ref().unwrap();
        assert_eq!((c.step, c.tested), (Step::End, true));
    }

    #[test]
    fn the_leftover_folder_note_survives_the_move_to_done() {
        let note =
            "could not remove the throwaway folder /tmp/igris-sample-1 (busy): delete it by hand";
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Ok(format!("done: all green. {note}"))));
        sync(&mut st);
        enter(&mut st);
        sync(&mut st); // the app syncs before every frame; off Test it clears the sample result
        let c = st.chain.as_ref().unwrap();
        assert_eq!(c.step, Step::End);
        assert!(
            c.done_lines().iter().any(|l| l == note),
            "Done lost the note: {:?}",
            c.done_lines()
        );
    }

    #[test]
    fn a_new_sample_without_a_leftover_clears_the_old_note() {
        let note =
            "could not remove the throwaway folder /tmp/igris-sample-1 (busy): delete it by hand";
        let mut st = at_test();
        st.apply(WorkerMsg::Sampled(Ok(format!("done: all green. {note}"))));
        st.apply(WorkerMsg::Sampled(Ok("done: all green".into())));
        sync(&mut st);
        assert_eq!(st.test.left_behind, None);
    }

    #[test]
    fn a_failed_sample_says_why_and_offers_retry_or_finish() {
        let mut st = at_test();
        start_due(&mut st);
        st.apply(WorkerMsg::Checked(vec![check("base", false)]));
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Err(
            "failed: the review rejected it".into()
        )));
        sync(&mut st);
        assert_eq!(ids(&st), ["retry", "finish"]);
        let c = st.chain.as_ref().unwrap();
        let snap = st.snapshot.as_ref().unwrap();
        let said = c.blocker(snap).unwrap();
        assert!(said.contains("the review rejected it"), "{said}");
        assert!(
            said.contains("fix base"),
            "the failing check and its fix: {said}"
        );
        assert!(!c.tested, "a failed sample is not a pass");
    }

    #[test]
    fn retry_runs_the_sample_again_and_finish_ends_without_it() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Err("blocked: waiting".into())));
        sync(&mut st);
        assert_eq!(enter(&mut st), Eff::RunSample);
        st.apply(WorkerMsg::Sampled(Err("blocked: waiting".into())));
        sync(&mut st);
        st.chain.as_mut().unwrap().cursor = 1;
        enter(&mut st);
        let c = st.chain.as_ref().unwrap();
        assert_eq!((c.step, c.tested), (Step::End, true));
    }

    #[test]
    fn skipping_the_sample_ends_the_chain() {
        let mut st = at_test();
        start_due(&mut st);
        st.apply(WorkerMsg::Checked(vec![check("repo", true)]));
        sync(&mut st);
        st.chain.as_mut().unwrap().cursor = 1;
        assert_eq!(enter(&mut st), Eff::None);
        assert_eq!(st.chain.as_ref().unwrap().step, Step::End);
    }

    #[test]
    fn back_walks_done_then_test_then_link_and_clears_each_answer() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Ok("done".into())));
        sync(&mut st);
        enter(&mut st);
        let snap = st.snapshot.clone().unwrap();
        let c = st.chain.as_mut().unwrap();
        c.back(&snap);
        assert_eq!((c.step, c.tested), (Step::Test, false));
        c.back(&snap);
        assert_eq!((c.step, c.linked), (Step::Link, false));
    }

    #[test]
    fn back_does_nothing_while_the_sample_runs() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        sync(&mut st);
        let snap = st.snapshot.clone().unwrap();
        let c = st.chain.as_mut().unwrap();
        c.back(&snap);
        assert_eq!(c.step, Step::Test, "a running sample is not abandoned");
    }

    #[test]
    fn leaving_test_forgets_its_results_so_the_next_visit_runs_fresh() {
        let mut st = at_test();
        start_due(&mut st);
        st.apply(WorkerMsg::Checked(vec![check("repo", true)]));
        st.apply(WorkerMsg::Sampled(Err("failed: x".into())));
        let snap = st.snapshot.clone().unwrap();
        st.chain.as_mut().unwrap().back(&snap);
        sync(&mut st);
        assert!(st.test.checks.is_none() && st.test.sample.is_none());
    }

    #[test]
    fn a_rescan_that_drops_an_agent_clears_the_test_answer_too() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Ok("done".into())));
        sync(&mut st);
        enter(&mut st);
        st.apply(WorkerMsg::Detected(Box::new(snap(&[(
            "codex", true, LoggedIn,
        )]))));
        let c = st.chain.as_ref().unwrap();
        assert!(!c.tested && !c.linked, "{:?}", (c.step, c.tested, c.linked));
    }

    #[test]
    fn done_names_the_commands_and_reads_the_chains_own_assistant() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Ok("done".into())));
        sync(&mut st);
        enter(&mut st);
        let c = st.chain.as_ref().unwrap();
        let said = c.done_lines().join("\n");
        for want in ["igris run --task", "igris doctor", "igris continue <id>"] {
            assert!(said.contains(want), "{want}: {said}");
        }
        assert!(said.contains("Chat later"), "the cli assistant: {said}");
    }

    #[test]
    fn done_gives_a_chat_assistant_its_two_lines_and_says_what_was_measured() {
        for (assistant, slot, measured, runs, not_it) in [
            ("hermes", "SOUL.md", "a hosted model", "4 of 5", "gemini"),
            (
                "openclaw",
                "AGENTS.md",
                "gemini-3.5-flash-lite",
                "5 of 5",
                "4 of 5",
            ),
        ] {
            let mut st = at_test();
            run(&mut st, Want::Sample);
            st.apply(WorkerMsg::Sampled(Ok("done".into())));
            sync(&mut st);
            enter(&mut st);
            st.chain.as_mut().unwrap().assistant = Some(assistant.into());
            let said = st.chain.as_ref().unwrap().done_lines().join("\n");
            for want in [
                slot,
                "igris run --repo <path> --task",
                "Never edit the files yourself",
                runs,
                "0 of 5",
                measured,
            ] {
                assert!(said.contains(want), "{assistant}: {want} in {said}");
            }
            assert!(!said.contains(not_it), "{assistant}: {not_it} in {said}");
            assert!(!said.contains("not measured"), "{said}");
        }
        // No chat assistant: nothing to instruct.
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Ok("done".into())));
        sync(&mut st);
        enter(&mut st);
        let said = st.chain.as_ref().unwrap().done_lines().join("\n");
        assert!(!said.contains("Never edit the files yourself"), "{said}");
    }

    fn blocked(st: &mut State) {
        run(st, Want::Sample);
        st.apply(WorkerMsg::SampleBlocked(
            "t1".into(),
            "Claude Code asks to trust the folder. Answer it in the Herdr pane".into(),
        ));
        sync(st);
    }

    #[test]
    fn a_blocked_sample_waits_for_you_and_carry_on_resumes_the_same_task() {
        let mut st = at_test();
        blocked(&mut st);
        assert_eq!(ids(&st), ["carry", "retry", "finish"]);
        let snap = st.snapshot.clone().unwrap();
        let said = st.chain.as_ref().unwrap().blocker(&snap).unwrap();
        assert!(said.contains("waiting for you"), "{said}");
        assert!(!said.contains("did not pass"), "{said}");
        assert_eq!(enter(&mut st), Eff::ResumeSample("t1".into()));
        assert!(st.test.sample_running);
        assert_eq!(run(&mut st, Want::Resume), Eff::None, "one run at a time");
    }

    #[test]
    fn a_carried_on_sample_that_passes_ends_the_test() {
        let mut st = at_test();
        blocked(&mut st);
        enter(&mut st);
        st.apply(WorkerMsg::Sampled(Ok("done: all green".into())));
        sync(&mut st);
        assert_eq!(ids(&st), ["continue"]);
        assert!(
            st.test.blocked.is_none(),
            "the task is not waiting any more"
        );
    }

    #[test]
    fn start_over_after_a_block_runs_a_new_sample_and_forgets_the_old_task() {
        let mut st = at_test();
        blocked(&mut st);
        st.chain.as_mut().unwrap().cursor = 1;
        assert_eq!(enter(&mut st), Eff::RunSample);
        assert!(st.test.blocked.is_none());
    }

    #[test]
    fn finishing_after_a_failed_sample_is_recorded_as_failed_not_skipped() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Err("failed: x".into())));
        sync(&mut st);
        st.chain.as_mut().unwrap().cursor = 1;
        enter(&mut st);
        let c = st.chain.as_ref().unwrap();
        assert_eq!((c.step, c.tried), (Step::End, model::Tried::Failed));
        let h = c.history(st.snapshot.as_ref().unwrap());
        assert!(
            h.iter().any(|l| l.0 == "Try it" && l.2 == "did not pass"),
            "{h:?}"
        );
    }

    #[test]
    fn a_passed_sample_shows_its_result_line() {
        let mut st = at_test();
        run(&mut st, Want::Sample);
        st.apply(WorkerMsg::Sampled(Ok("done: all green".into())));
        sync(&mut st);
        let c = st.chain.as_ref().unwrap();
        assert!(c.note().join(" ").contains("done: all green"));
    }

    #[test]
    fn a_file_written_into_the_repository_is_named_as_the_dirty_check_and_on_done() {
        let mut st = at_test();
        start_due(&mut st);
        st.apply(WorkerMsg::Checked(vec![check("clean", false)]));
        sync(&mut st);
        let c = st.chain.as_ref().unwrap();
        let note = c.note().join(" ");
        assert!(note.contains("commit igris.toml"), "{note}");
        assert!(!note.contains("commit or stash"), "{note}");
        st.chain.as_mut().unwrap().cursor = 1;
        enter(&mut st);
        let c = st.chain.as_ref().unwrap();
        let first = c.done_lines().remove(0);
        assert!(first.contains("Commit igris.toml"), "{first}");
    }

    #[test]
    fn a_result_that_shrinks_the_choices_puts_the_cursor_on_a_valid_row() {
        let mut st = at_test();
        blocked(&mut st);
        st.chain.as_mut().unwrap().cursor = 1; // Start over
        run(&mut st, Want::Resume);
        st.apply(WorkerMsg::Sampled(Ok("done: all green".into())));
        sync(&mut st);
        assert_eq!(ids(&st), ["continue"]);
        enter(&mut st);
        assert_eq!(st.chain.as_ref().unwrap().step, Step::End, "Enter works");
    }

    #[test]
    fn the_commit_warning_survives_back_to_link_and_a_confirm_of_the_unchanged_file() {
        let mut st = at_test();
        let snap = st.snapshot.clone().unwrap();
        st.chain.as_mut().unwrap().back(&snap); // Test -> Link, the plan is dropped
        plan(&mut st); // a new visit: the write outcome is not carried
        assert_eq!(update(&mut st, Action::Chain(Want::Confirm)), Eff::None);
        let c = st.chain.as_ref().unwrap();
        assert_eq!(c.step, Step::Test);
        let first = c.done_lines().remove(0);
        assert!(first.contains("Commit igris.toml"), "{first}");
    }
}
