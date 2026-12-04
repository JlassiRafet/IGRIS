//! Test support, not part of the API: temporary directories for tests.
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

/// Removes the directories made on this thread when the thread ends. libtest runs each test on its
/// own thread, so a test that fails or panics cleans up too, and a helper may return a path that
/// lives inside a value the test keeps.
#[derive(Default)]
struct Made(Vec<PathBuf>);

impl Drop for Made {
    fn drop(&mut self) {
        for d in &self.0 {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

thread_local! { static MADE: RefCell<Made> = RefCell::default(); }

/// A new empty directory `igris-<label>-<pid>-<n>` under the system temp folder, removed when the
/// calling thread ends. shortcut: with `--test-threads=1` libtest may run on the main thread, which
/// never ends before exit, so nothing is removed; nothing here sets that flag.
pub fn make(label: &str) -> PathBuf {
    let n = N.fetch_add(1, Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("igris-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    MADE.with(|m| m.borrow_mut().0.push(d.clone()));
    d
}

/// Like `make`, but only when git finds no repository above the new directory: `None` when the
/// system temp folder lies inside one (on Windows `%TEMP%` is under the home folder, which is often
/// a repository). A test of "outside a repository" runs its check only for `Some`.
pub fn outside_a_repository(label: &str) -> Option<PathBuf> {
    let d = make(label);
    let inside = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .current_dir(&d)
        .output()
        .is_ok_and(|o| o.status.success());
    if inside {
        eprintln!("skipped: the temp folder is inside a git repository");
    }
    (!inside).then_some(d)
}

/// Wait up to 2 s until no process has exactly `command_line` (for example `sleep 3001`), or panic.
/// Exact, because `pgrep -f` alone also matches any shell whose own text contains the words.
#[cfg(unix)]
pub fn no_process_runs(command_line: &str) {
    let pattern = format!("^{command_line}$");
    for _ in 0..40 {
        let found = std::process::Command::new("pgrep")
            .args(["-f", &pattern])
            .output()
            .expect("pgrep is needed for this check");
        match found.status.code() {
            Some(1) => return, // pgrep: no process matched
            Some(0) => std::thread::sleep(std::time::Duration::from_millis(50)),
            // 2 and 3 are errors, and a signal has no code: none of them proves nothing runs.
            _ => panic!(
                "pgrep failed ({}): {}",
                found.status,
                String::from_utf8_lossy(&found.stderr)
            ),
        }
    }
    panic!("a `{command_line}` process outlived its call");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_lives_as_long_as_its_test_thread_and_is_removed_after() {
        let (tx, rx) = std::sync::mpsc::channel();
        let t = std::thread::spawn(move || {
            let d = make("testdir-unit");
            std::fs::write(d.join("f"), "x").unwrap();
            assert!(d.join("f").exists());
            tx.send(d).unwrap();
        });
        t.join().unwrap();
        let d = rx.recv().unwrap();
        assert!(!d.exists(), "{} was left behind", d.display());
    }

    #[cfg(unix)]
    #[test]
    fn no_process_runs_returns_when_nothing_matches() {
        no_process_runs("a-command-line-nobody-runs-3007");
    }

    #[cfg(unix)]
    #[test]
    #[should_panic(expected = "pgrep failed")]
    fn a_pgrep_that_errors_is_not_read_as_nothing_running() {
        // "(" is not a regular expression: pgrep exits 2, which must not pass for "no match".
        no_process_runs("(");
    }

    #[test]
    fn a_failed_test_cleans_up_too() {
        let (tx, rx) = std::sync::mpsc::channel();
        let t = std::thread::spawn(move || {
            let d = make("testdir-panic");
            tx.send(d).unwrap();
            panic!("the test fails");
        });
        assert!(t.join().is_err());
        assert!(!rx.recv().unwrap().exists());
    }
}
