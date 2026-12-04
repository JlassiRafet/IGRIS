//! `igris merge <id>`: the human's yes. Only an approved, green task merges, and only as a
//! fast-forward of the very commit that was reviewed and checked, so the reviewed commits are
//! exactly what lands.

use crate::herdr_of;
use igris_core::config::Config;
use igris_core::decide::log_outcome;
use igris_core::git;
use igris_core::herdr::Herdr;
use igris_core::orchestrate::{Status, load_report, save_report};
use serde_json::{Value, json};
use std::error::Error;
use std::path::Path;

pub fn run(
    home: &Path,
    id: &str,
    approved: bool,
    config: Option<&Path>,
) -> Result<Value, Box<dyn Error>> {
    let mut r = load_report(home, id)?;
    // A task that finished but touches risky paths waits for the owner's yes, given with --approved.
    let waits = r.status == Status::NeedsApproval && r.head_sha.is_some();
    let ready = (r.status == Status::Done || waits)
        && r.checks.exit == Some(0)
        && r.verdict.as_deref() == Some("approve");
    if !ready {
        return Err(format!(
            "task {id} is not mergeable: it needs status done, checks exit 0 and a reviewer approval (it has status {:?}, checks exit {:?}, verdict {:?})",
            r.status, r.checks.exit, r.verdict
        )
        .into());
    }
    if waits && !approved {
        return Err(format!(
            "task {id} finished but needs your yes ({}): read the diff, then run `igris merge {id} --approved`",
            r.reason
        )
        .into());
    }
    // Reviewed and checked is a statement about one commit: land that one or nothing.
    if let (Some(reviewed), Some(done)) = (r.reviewed_sha.as_deref(), r.head_sha.as_deref())
        && reviewed != done
    {
        return Err(format!(
            "task {id}: the reviewed commit ({}) is not the final commit ({}): run the task again",
            &reviewed[..reviewed.len().min(8)],
            &done[..done.len().min(8)]
        )
        .into());
    }
    let tip = git::run(&r.repo, &["rev-parse", &format!("refs/heads/{}", r.branch)])
        .map(|t| t.trim().to_string())
        .map_err(|e| format!("cannot read branch {}: {e}", r.branch))?;
    match r.head_sha.as_deref() {
        Some(done) if done == tip => {}
        Some(done) => {
            return Err(format!(
                "branch {} moved after the task was done (done at {}, now at {}): run the task again or review the new commits before merging",
                r.branch,
                &done[..done.len().min(8)],
                &tip[..tip.len().min(8)]
            )
            .into());
        }
        None => {
            return Err(format!(
                "task {id} has no recorded final commit (it finished before igris recorded one): run it again"
            )
            .into());
        }
    }
    // Read before the merge: the merged branch may change igris.toml, and `herdr.bin` in it must not run.
    let herdr = match Config::load(&r.repo, config) {
        Ok(c) => herdr_of(&c)?,
        Err(_) => Herdr::local(),
    };
    let on = git::current_branch(&r.repo)?;
    if on != r.base {
        return Err(format!("the repo is on '{on}': switch to {} before merging", r.base).into());
    }
    if git::is_dirty(&r.repo)? {
        return Err("the repo has uncommitted changes: commit or stash them before merging".into());
    }
    git::run(&r.repo, &["merge", "--ff-only", &tip]).map_err(|e| {
        format!("cannot fast-forward {} onto {}: {e}. The base moved: run the task again on the new base (a rebased branch is a different commit and was not reviewed)", r.branch, r.base)
    })?;
    let commit = git::run(&r.repo, &["rev-parse", "--short", "HEAD"])?
        .trim()
        .to_string();

    // The work is merged; cleanup problems are reported, not fatal.
    let cleanup = match herdr.remove_worktree(&r.workspace) {
        Err(e) => {
            let left = git::run(&r.worktree, &["status", "--porcelain"]).unwrap_or_default();
            let files: Vec<&str> = left.lines().filter_map(|l| l.get(3..)).collect();
            if files.is_empty() {
                format!("worktree left open: {e}")
            } else {
                format!(
                    "worktree left open: these files block removal: {}. Delete them or add them to .gitignore, then run `herdr worktree remove`",
                    files.join(", ")
                )
            }
        }
        Ok(()) => match git::run(&r.repo, &["branch", "-d", &r.branch]) {
            Ok(_) => "ok".to_string(),
            Err(e) => format!("branch left: {e}"),
        },
    };

    r.status = Status::Merged;
    r.next.clear();
    save_report(home, &r)?;
    log_outcome(
        &home.join("decisions.jsonl"),
        id,
        &json!({"merged": true, "commit": commit, "checks_exit": 0, "verdict": "approve"}),
    )?;
    say!(
        "merged {} into {} ({commit}); cleanup: {cleanup}",
        r.branch,
        r.base
    );
    Ok(
        json!({"id": id, "status": "merged", "branch": r.branch, "base": r.base, "commit": commit, "cleanup": cleanup}),
    )
}
