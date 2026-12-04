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

/// Write the `#!/bin/sh` script `body` to `path`, make it executable, and return only when it can
/// be run (see `wait_runnable`). Without that, running a script a test has just written fails now
/// and then with "text file busy": another test thread's `fork` still holds the write handle.
/// The script exits at once when `IGRIS_TEST_PROBE` is set, before `body` runs.
#[cfg(unix)]
pub fn script(path: &std::path::Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let text = format!("#!/bin/sh\n[ -n \"$IGRIS_TEST_PROBE\" ] && exit 0\n{body}");
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    wait_runnable(path);
}

/// Run `path` once with `IGRIS_TEST_PROBE=1` until the system stops answering "text file busy".
/// A run that starts means no process holds the file open for writing, and none can again.
#[cfg(unix)]
pub fn wait_runnable(path: &std::path::Path) {
    const TEXT_FILE_BUSY: i32 = 26; // ETXTBSY on Linux and macOS
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let run = std::process::Command::new(path)
            .env("IGRIS_TEST_PROBE", "1")
            .stdin(std::process::Stdio::null())
            .status();
        match run {
            Ok(_) => return,
            Err(e)
                if e.raw_os_error() == Some(TEXT_FILE_BUSY) && std::time::Instant::now() < end =>
            {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => panic!("the fake {} does not run: {e}", path.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_script_is_not_run_while_another_process_still_holds_it_open_for_writing() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, mpsc};
        let p = make("testdir-busy").join("s");
        script(&p, "exit 0\n");
        let released = Arc::new(AtomicBool::new(false));
        let (held_tx, held_rx) = mpsc::channel();
        let (flag, path) = (released.clone(), p.clone());
        let holder = std::thread::spawn(move || {
            // What a forked child does while another thread writes: keep the write handle open.
            let f = std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap();
            held_tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
            drop(f);
        });
        held_rx.recv().unwrap();
        wait_runnable(&p);
        assert!(
            released.load(Ordering::SeqCst),
            "returned while the file was still held"
        );
        assert!(std::process::Command::new(&p).status().unwrap().success());
        holder.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_probe_runs_nothing_of_the_body() {
        let d = make("testdir-probe");
        let marker = d.join("ran");
        script(&d.join("s"), &format!("touch '{}'\n", marker.display()));
        assert!(!marker.exists(), "the probe run executed the body");
        assert!(
            std::process::Command::new(d.join("s"))
                .status()
                .unwrap()
                .success()
        );
        assert!(marker.exists());
    }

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
