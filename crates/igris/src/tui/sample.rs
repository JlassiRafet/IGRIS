//! The optional sample task: one tiny task on a throwaway repository, through the normal
//! orchestrator, so the user sees the whole pipeline work once.
use igris_core::config::Config;
use igris_core::decide::igris_home;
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

/// Only a finished run is a pass; the words after the status say why for the others.
fn verdict(status: Status, said: &str) -> Result<String, String> {
    let line = format!("{status:?}: {said}").to_lowercase();
    match status {
        Status::Done | Status::Merged => Ok(line),
        _ => Err(line),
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
    git(repo, &["add", "README.md"])?;
    git(repo, &["commit", "-q", "-m", "Initial commit"])?;
    let mut sample = cfg.clone();
    sample.checks.command = CHECK.into();
    sample.policy.base = "main".into();
    run(repo, &sample, &scratch.keep)
}

/// The real thing: the user's own agents, the user's own config, one tiny task.
pub fn run_sample_in(repo: &Path) -> Result<String, String> {
    let cfg = Config::load(repo, None).map_err(|e| e.to_string())?;
    sample_task_with(&std::env::temp_dir(), &cfg, |scratch, cfg, keep| {
        let o = Orchestrator {
            herdr: crate::herdr_of(cfg),
            cfg,
            home: igris_home(),
            config_path: None,
        };
        let r = o.run(scratch, TASK, false)?;
        let said = if r.next.is_empty() {
            &r.reason
        } else {
            &r.next
        };
        keep.set(r.status == Status::Blocked);
        Ok(verdict(r.status, said))
    })
    .map_err(|e| e.to_string())
    .and_then(|v| v)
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
    fn only_a_finished_run_is_a_pass() {
        use igris_core::orchestrate::Status::*;
        for ok in [Done, Merged] {
            assert!(verdict(ok, "all green").is_ok(), "{ok:?}");
        }
        for bad in [Failed, Blocked, NeedsApproval, Running] {
            let e = verdict(bad, "why").unwrap_err();
            assert!(e.ends_with("why"), "{bad:?}: {e}");
        }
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
