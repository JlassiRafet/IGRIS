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
