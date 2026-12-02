//! The few git commands IGRIS runs itself (the agents run their own).

use std::path::{Path, PathBuf};
use std::process::Command;

/// Run `git -C <dir> <args>`; the error is git's own message.
pub fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Files that are modified, staged or untracked, as `XY path` (`??` is untracked). Read with
/// `-z`, so a name with a space or non-ASCII characters comes through as it is on disk.
pub fn dirty_files(dir: &Path) -> Result<Vec<String>, String> {
    let out = run(dir, &["status", "--porcelain", "-z"])?;
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    let mut files = Vec::new();
    while let Some(e) = entries.next() {
        if e.len() >= 4 && e[..2].contains(['R', 'C']) {
            entries.next(); // a rename or copy is followed by the original path
        }
        files.push(e.to_string());
    }
    Ok(files)
}

pub fn is_dirty(dir: &Path) -> Result<bool, String> {
    Ok(!dirty_files(dir)?.is_empty())
}

/// Files that differ between `base` and the working tree.
pub fn changed_files(dir: &Path, base: &str) -> Result<Vec<String>, String> {
    // `--`: a file or folder named like the base branch must not make the revision ambiguous.
    Ok(run(dir, &["diff", "--name-only", base, "--"])?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect())
}

/// The commit the work tree stands on.
pub fn head(dir: &Path) -> Result<String, String> {
    run(dir, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string())
}

pub fn toplevel(dir: &Path) -> Result<PathBuf, String> {
    run(dir, &["rev-parse", "--show-toplevel"]).map(|s| PathBuf::from(s.trim()))
}

pub fn current_branch(dir: &Path) -> Result<String, String> {
    run(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).map(|s| s.trim().to_string())
}

/// The branch tasks start from: the remote's default, else the first of main, master, trunk or
/// develop that exists, else the branch the repository is on. `None` outside a repository (or on a
/// detached HEAD with none of those).
pub fn default_branch(dir: &Path) -> Option<String> {
    if let Ok(r) = run(
        dir,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) && let Some(b) = r.trim().strip_prefix("origin/")
        && has_branch(dir, b)
    {
        return Some(b.to_string());
    }
    ["main", "master", "trunk", "develop"]
        .into_iter()
        .find(|b| has_branch(dir, b))
        .map(String::from)
        .or_else(|| {
            current_branch(dir)
                .ok()
                .filter(|b| b != "HEAD" && !b.is_empty())
        })
}

pub fn has_branch(dir: &Path, name: &str) -> bool {
    run(
        dir,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ],
    )
    .is_ok()
}
