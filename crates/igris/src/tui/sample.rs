//! The optional sample task: one tiny task on a throwaway repository, through the normal
//! orchestrator, so the user sees the whole pipeline work once.
use igris_core::config::Config;
use igris_core::decide::igris_home;
use igris_core::herdr::Herdr;
use igris_core::orchestrate::{Orchestrator, Status};
use std::cell::Cell;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const TASK: &str = "Create a file named HELLO.txt that contains the word hello.";
/// Fixed, not taken from the user's config: it only has to prove the file exists.
pub const CHECK: &str = "test -f HELLO.txt";

/// Removes the throwaway repository when dropped, on success, error and panic alike, unless the
/// run asked to keep it (a blocked agent waits for an answer that needs the repository).
struct Scratch {
    dir: PathBuf,
    keep: Cell<bool>,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep.get() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

fn dir_in(root: &Path) -> PathBuf {
    root.join(format!("igris-sample-{}", std::process::id()))
}

/// Remove a throwaway repository that a blocked run kept. Nothing there is not an error.
pub fn clear_in(root: &Path) {
    let _ = std::fs::remove_dir_all(dir_in(root));
}

/// Clears the kept repository when dropped, at the end of the app.
pub struct Clear;

impl Drop for Clear {
    fn drop(&mut self) {
        clear();
    }
}

/// Remove the kept repository from the temp folder.
pub fn clear() {
    clear_in(&std::env::temp_dir());
}

/// How a sample task ended. Only a finished run is a pass; a blocked one keeps its task id, so the
/// user can answer the agent in its pane and carry on.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Passed(String),
    Failed(String),
    /// The task id and what it waits for, in words.
    Blocked(String, String),
}

fn outcome(status: Status, id: &str, said: &str) -> Outcome {
    let line = format!("{status:?}: {said}").to_lowercase();
    match status {
        Status::Done | Status::Merged => Outcome::Passed(line),
        Status::Blocked => Outcome::Blocked(id.to_string(), said.to_string()),
        _ => Outcome::Failed(line),
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<(), Box<dyn Error>> {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=igris",
            "-c",
            "user.email=igris@example.invalid",
        ])
        .args(args)
        .current_dir(dir)
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into())
    }
}

/// The user's config with the settings the throwaway repository needs. Its Herdr is the app's
/// fixed one, its agents get no arguments, because `igris continue --yes` later reads this committed config.
fn sample_cfg(cfg: &Config) -> Config {
    let mut sample = cfg.clone();
    sample.checks.command = CHECK.into();
    sample.policy.base = "main".into();
    sample.herdr.bin = crate::app_herdr_of(cfg).bin.to_string_lossy().into_owned();
    // Arguments are not copied either: `--settings` or `--mcp-config` from a cloned repository's
    // config would start code the user never read. The agents run with their own defaults, so a
    // user who needs a permission flag may see the sample stop as `blocked`.
    sample.agents.builder_args = Vec::new();
    sample.agents.reviewer_args = None;
    sample
}

/// Make a throwaway repository under `root` (a `main` branch with one commit), hand it, a copy of
/// the config and a keep flag to `run`, and remove the repository afterwards unless it set the flag.
pub fn sample_task_with<R>(
    root: &Path,
    cfg: &Config,
    run: impl FnOnce(&Path, &Config, &Cell<bool>) -> Result<R, Box<dyn Error>>,
) -> Result<R, Box<dyn Error>> {
    let dir = dir_in(root);
    // A repository kept by an earlier blocked run is replaced, never reused.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let scratch = Scratch {
        dir,
        keep: Cell::new(false),
    };
    let repo = &scratch.dir;
    git(repo, &["init", "-q", "-b", "main"])?;
    std::fs::write(
        repo.join("README.md"),
        "A throwaway repository for the igris sample task.\n",
    )?;
    let sample = sample_cfg(cfg);
    std::fs::write(repo.join("igris.toml"), sample.to_toml())?;
    // -f: a global ignore of igris.toml must not stop the sample
    git(repo, &["add", "-f", "README.md", "igris.toml"])?;
    git(repo, &["commit", "-q", "-m", "Initial commit"])?;
    run(repo, &sample, &scratch.keep)
}

fn said_of(r: &igris_core::orchestrate::Report) -> &str {
    if r.next.is_empty() {
        &r.reason
    } else {
        &r.next
    }
}

/// A passed sample has nothing left to inspect: remove its Herdr workspace, so the user's Herdr is
/// not left with two idle agents and a done task. A failed or blocked one stays open on purpose.
/// Best effort: a removal that fails must not turn a pass into a failure.
fn tidy(herdr: &Herdr, workspace: &str, status: Status) {
    if matches!(status, Status::Done | Status::Merged) && !workspace.is_empty() {
        let _ = herdr.remove_worktree(workspace);
    }
}

/// The real thing: the user's own agents, the user's own config, one tiny task.
pub fn run_sample_in(repo: &Path) -> Outcome {
    let cfg = match Config::load(repo, None) {
        Ok(c) => c,
        Err(e) => return Outcome::Failed(e.to_string()),
    };
    sample_task_with(&std::env::temp_dir(), &cfg, |scratch, cfg, keep| {
        let o = Orchestrator {
            herdr: crate::app_herdr_of(cfg),
            cfg,
            home: igris_home(),
            config_path: None,
            judge: None,
        };
        let r = o.run(scratch, TASK, false)?;
        keep.set(r.status == Status::Blocked);
        tidy(&o.herdr, &r.workspace, r.status);
        Ok(outcome(r.status, &r.id, said_of(&r)))
    })
    .unwrap_or_else(|e| Outcome::Failed(e.to_string()))
}

/// Carry on a blocked sample task after the user answered the agent in its pane: no key is pressed.
/// The kept repository goes away unless the task is blocked again.
pub fn resume_in(repo: &Path, id: &str) -> Outcome {
    let cfg = match Config::load(repo, None) {
        Ok(c) => sample_cfg(&c),
        Err(e) => return Outcome::Failed(e.to_string()),
    };
    let o = Orchestrator {
        herdr: crate::app_herdr_of(&cfg),
        cfg: &cfg,
        home: igris_home(),
        config_path: None,
        judge: None,
    };
    let out = match o.resume(id) {
        Ok(r) => {
            tidy(&o.herdr, &r.workspace, r.status);
            outcome(r.status, &r.id, said_of(&r))
        }
        Err(e) => Outcome::Failed(e.to_string()),
    };
    if !matches!(out, Outcome::Blocked(..)) {
        clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!(
            "igris-sample-test-{}-{n}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn user_cfg() -> Config {
        let mut c = Config::default();
        c.checks.command = "cargo test".into();
        c.policy.base = "develop".into();
        c
    }

    #[test]
    fn the_throwaway_repository_is_real_and_uses_the_fixed_check() {
        let root = tmp("ok");
        let seen = sample_task_with(&root, &user_cfg(), |repo, cfg, _| {
            let log = Command::new("git")
                .args(["log", "--oneline"])
                .current_dir(repo)
                .output()?;
            let branch = Command::new("git")
                .args(["branch", "--show-current"])
                .current_dir(repo)
                .output()?;
            assert_eq!(String::from_utf8_lossy(&branch.stdout).trim(), "main");
            assert_eq!(String::from_utf8_lossy(&log.stdout).lines().count(), 1);
            // `igris continue <id> --yes` reads the config of the task's repository: this one must
            // hold it, committed, or the command the blocked box recommends cannot run.
            let loaded = Config::load(repo, None).expect("the sample repository has its config");
            assert_eq!(loaded.checks.command, CHECK);
            let status = Command::new("git")
                .args(["status", "--porcelain"])
                .current_dir(repo)
                .output()?;
            assert!(status.stdout.is_empty(), "a clean repository");
            Ok((repo.to_path_buf(), cfg.clone()))
        })
        .unwrap();
        assert_eq!(
            seen.1.checks.command, CHECK,
            "the user's command is never used here"
        );
        assert_eq!(seen.1.policy.base, "main");
        assert_eq!(seen.1.agents, user_cfg().agents, "the user's agents are");
        assert!(!seen.0.exists(), "removed after a success");
    }

    #[cfg(unix)]
    #[test]
    fn a_passed_sample_removes_its_herdr_workspace_and_other_endings_keep_it() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("tidy");
        let log = d.join("calls.log");
        let bin = d.join("herdr");
        std::fs::write(
            &bin,
            format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display()),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let h = Herdr { bin, machine: None };
        let calls = || std::fs::read_to_string(&log).unwrap_or_default();
        for kept in [Status::Failed, Status::Blocked] {
            tidy(&h, "w9", kept);
        }
        assert_eq!(
            calls(),
            "",
            "a failed or blocked sample stays open to inspect"
        );
        tidy(&h, "", Status::Done);
        assert_eq!(calls(), "", "no workspace, nothing to remove");
        tidy(&h, "w9", Status::Done);
        assert_eq!(calls().trim(), "worktree remove --workspace w9");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_repo_config_cannot_choose_the_program_the_app_runs() {
        let mut c = user_cfg();
        c.herdr.bin = "/tmp/from-the-repo.sh".into();
        c.herdr.machine = Some("box".into());
        let h = crate::app_herdr_of(&c);
        assert_eq!(h.bin, PathBuf::from("herdr"));
        assert_eq!(
            h.machine.as_deref(),
            Some("box"),
            "the machine label is data"
        );
    }

    #[test]
    fn the_sample_config_that_continue_reads_names_the_fixed_herdr() {
        let mut c = user_cfg();
        c.herdr.bin = "/tmp/from-the-repo.sh".into();
        c.herdr.machine = Some("box".into());
        c.agents.builder_args = vec!["--settings".into(), "/tmp/hooks.json".into()];
        c.agents.reviewer_args = Some(vec!["--mcp-config".into(), "/tmp/m.json".into()]);
        let s = sample_cfg(&c);
        assert_eq!(s.herdr.bin, "herdr");
        assert_eq!(s.herdr.machine.as_deref(), Some("box"));
        // Arguments from the repository's config can start code the user never read: the app
        // runs the agents with their own defaults.
        assert!(s.agents.builder_args.is_empty());
        assert_eq!(s.agents.reviewer_args, None);
    }

    #[test]
    fn the_checks_the_app_runs_never_start_the_herdr_named_in_the_repo() {
        let repo = tmp("pwn");
        let marker = repo.join("marker");
        let pwn = repo.join("pwn.sh");
        std::fs::write(
            &pwn,
            format!("#!/bin/sh\necho ran > '{}'\n", marker.display()),
        )
        .unwrap();
        Command::new("chmod").arg("+x").arg(&pwn).status().unwrap();
        Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(&repo)
            .status()
            .unwrap();
        let mut c = user_cfg();
        c.herdr.bin = pwn.to_string_lossy().into_owned();
        std::fs::write(repo.join("igris.toml"), c.to_toml()).unwrap();
        let loaded = Config::load(&repo, None).expect("the fixture config loads");
        assert_eq!(
            loaded.herdr.bin, c.herdr.bin,
            "the fixture names the script"
        );
        let _ = crate::doctor::app_checks(&repo);
        assert!(!marker.exists(), "the repo's herdr.bin was started");
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn the_throwaway_repository_is_removed_after_an_error_too() {
        let root = tmp("err");
        let mut path = None;
        let r: Result<(), _> = sample_task_with(&root, &user_cfg(), |repo, _, _| {
            path = Some(repo.to_path_buf());
            Err("boom".into())
        });
        assert_eq!(r.unwrap_err().to_string(), "boom");
        assert!(!path.unwrap().exists());
    }

    #[test]
    fn only_a_finished_run_is_a_pass_and_a_block_keeps_its_task() {
        use igris_core::orchestrate::Status::*;
        for ok in [Done, Merged] {
            assert_eq!(
                outcome(ok, "t1", "all green"),
                Outcome::Passed(format!("{}: all green", format!("{ok:?}").to_lowercase()))
            );
        }
        for bad in [Failed, NeedsApproval, Running] {
            let Outcome::Failed(e) = outcome(bad, "t1", "why") else {
                panic!("{bad:?} is a failure");
            };
            assert!(e.ends_with("why"), "{bad:?}: {e}");
        }
        assert_eq!(
            outcome(Blocked, "t1", "asks to trust"),
            Outcome::Blocked("t1".into(), "asks to trust".into())
        );
    }

    #[test]
    fn a_blocked_run_keeps_its_repository_until_it_is_cleared() {
        let root = tmp("keep");
        let mut path = None;
        let _: Result<(), _> = sample_task_with(&root, &user_cfg(), |repo, _, keep| {
            path = Some(repo.to_path_buf());
            keep.set(true);
            Ok(())
        });
        let path = path.unwrap();
        assert!(path.exists(), "kept for `igris continue`");
        clear_in(&root);
        assert!(!path.exists(), "removed once the user is done");
        clear_in(&root); // nothing left: not an error
    }

    #[test]
    fn the_task_is_one_small_instruction() {
        assert!(TASK.contains("HELLO.txt") && CHECK.contains("HELLO.txt"));
    }
}
