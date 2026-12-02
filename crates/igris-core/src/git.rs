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

/// The copies the app makes before it rewrites `igris.toml` (`igris.toml.bak`, `igris.toml.bak.N`),
/// untracked, and told to stay out of commits: they must not block a run, doctor or merge.
fn is_config_backup(entry: &str) -> bool {
    entry.strip_prefix("?? igris.toml.bak").is_some_and(|n| {
        n.is_empty()
            || n.strip_prefix('.')
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    })
}

pub fn is_dirty(dir: &Path) -> Result<bool, String> {
    Ok(dirty_files(dir)?.iter().any(|e| !is_config_backup(e)))
}

/// Files that differ between `base` and the commit the work tree stands on: what would land.
pub fn changed_files(dir: &Path, base: &str) -> Result<Vec<String>, String> {
    // `--`: a file or folder named like the base branch must not make the revision ambiguous.
    // `-z` keeps unusual names literal (no quoting); `--no-renames` lists both ends of a move, so a
    // file leaving a risky folder is still seen.
    Ok(run(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            base,
            "HEAD",
            "--",
        ],
    )?
    .split('\0')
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
    // `--verify` first: a dangling origin/HEAD still names its branch, which may not exist.
    if run(
        dir,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "refs/remotes/origin/HEAD",
        ],
    )
    .is_ok()
        // The full name: `--short` prints `remotes/origin/x` when a local branch is named `origin/x`.
        && let Ok(r) = run(dir, &["symbolic-ref", "refs/remotes/origin/HEAD"])
        && let Some(b) = r.trim().strip_prefix("refs/remotes/origin/")
        && has_branch(dir, b)
    {
        return Some(b.to_string());
    }
    ["main", "master", "trunk", "develop"]
        .into_iter()
        .find(|b| has_branch(dir, b))
        .map(String::from)
        .or_else(|| {
            // symbolic-ref, not rev-parse: it also names the branch of a repository with no commit.
            // The full name: `--short` prints `heads/x` when a tag is also called `x`.
            run(dir, &["symbolic-ref", "--quiet", "HEAD"])
                .ok()
                .and_then(|b| b.trim().strip_prefix("refs/heads/").map(String::from))
                .filter(|b| !b.is_empty())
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    fn sh(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn a_repository_with_no_commit_yet_takes_the_branch_it_is_on() {
        let d = repo("unborn");
        sh(&d, &["symbolic-ref", "HEAD", "refs/heads/trunk2"]);
        assert_eq!(default_branch(&d).as_deref(), Some("trunk2"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_remote_head_is_followed_even_when_a_local_branch_shares_its_short_name() {
        let d = repo("collide");
        fs::write(d.join("f"), "x").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "base"]);
        sh(&d, &["branch", "develop"]);
        // A local branch named `origin/develop` makes `--short` print `remotes/origin/develop`.
        sh(&d, &["branch", "origin/develop"]);
        sh(&d, &["update-ref", "refs/remotes/origin/develop", "HEAD"]);
        sh(
            &d,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/develop",
            ],
        );
        assert_eq!(default_branch(&d).as_deref(), Some("develop"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_current_branch_is_named_in_full_when_a_tag_shares_its_name() {
        let d = repo("tagged");
        fs::write(d.join("f"), "x").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "base"]);
        sh(&d, &["branch", "-m", "main", "release"]);
        // With a tag `release`, `--short` prints `heads/release`.
        sh(&d, &["tag", "release"]);
        assert_eq!(default_branch(&d).as_deref(), Some("release"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_dangling_remote_head_is_not_followed() {
        let d = repo("dangling");
        fs::write(d.join("f"), "x").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "base"]);
        sh(&d, &["branch", "-M", "main"]);
        sh(&d, &["branch", "master"]);
        // origin/HEAD names origin/master, which does not exist.
        sh(
            &d,
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/master",
            ],
        );
        assert_eq!(default_branch(&d).as_deref(), Some("main"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn igris_own_backup_of_the_config_does_not_make_the_repo_dirty() {
        let d = repo("bak");
        fs::write(d.join("igris.toml"), "[checks]\ncommand = \"true\"\n").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "base"]);
        fs::write(d.join("igris.toml.bak"), "old").unwrap();
        fs::write(d.join("igris.toml.bak.1"), "older").unwrap();
        assert!(!is_dirty(&d).unwrap(), "{:?}", dirty_files(&d));
        // Anything else still counts: another file, or the config itself changed.
        fs::write(d.join("notes.txt"), "x").unwrap();
        assert!(is_dirty(&d).unwrap());
        fs::remove_file(d.join("notes.txt")).unwrap();
        fs::write(d.join("igris.toml"), "changed").unwrap();
        assert!(is_dirty(&d).unwrap());
        let _ = fs::remove_dir_all(&d);
    }

    fn repo(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("igris-git-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        sh(&d, &["init", "-q", "-b", "main"]);
        d
    }

    #[test]
    fn a_rename_reports_both_paths_so_a_risky_source_is_not_hidden() {
        let d = repo("rename");
        fs::create_dir_all(d.join("src/auth")).unwrap();
        fs::write(d.join("src/auth/login.rs"), "fn login() {}\n".repeat(20)).unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "base"]);
        fs::create_dir_all(d.join("src/account")).unwrap();
        sh(&d, &["mv", "src/auth/login.rs", "src/account/login.rs"]);
        sh(&d, &["commit", "-q", "-m", "move"]);
        let files = changed_files(&d, "HEAD~1").unwrap();
        assert!(
            files.contains(&"src/auth/login.rs".to_string()),
            "{files:?}"
        );
        assert!(
            files.contains(&"src/account/login.rs".to_string()),
            "{files:?}"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn an_unusual_file_name_is_returned_as_it_is_not_quoted() {
        let d = repo("quote");
        fs::write(d.join("a.txt"), "x").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "base"]);
        fs::create_dir_all(d.join(".github/workflows")).unwrap();
        fs::write(d.join(".github/workflows/a\tb é.yml"), "on: push").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "ci"]);
        let files = changed_files(&d, "HEAD~1").unwrap();
        assert_eq!(files, [".github/workflows/a\tb é.yml"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn only_committed_work_counts_as_changed() {
        let d = repo("committed");
        fs::write(d.join("a.txt"), "x").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "base"]);
        let base = run(&d, &["rev-parse", "HEAD"]).unwrap().trim().to_string();
        fs::write(d.join("b.txt"), "y").unwrap();
        sh(&d, &["add", "."]);
        sh(&d, &["commit", "-q", "-m", "work"]);
        // A tracked edit nobody committed is not what would land.
        fs::write(d.join("a.txt"), "edited").unwrap();
        assert_eq!(changed_files(&d, &base).unwrap(), ["b.txt"]);
        let _ = fs::remove_dir_all(&d);
    }
}
