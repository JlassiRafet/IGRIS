#![cfg(unix)] // the fake `laya` is a shell script
//! The Laya adapter: a fixed command, the task text on stdin, a private question file.
use igris_core::judge::{Judge, QUESTIONS};
use igris_core::laya::LayaJudge;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

fn tmp(name: &str) -> PathBuf {
    igris_core::testdir::make(&format!("laya-{name}"))
}

const REPLY: &str = r#"{"model":"m","answers":{"touches_auth":{"type":"noul","noul":0.62},"handles_secrets":{"type":"noul","noul":0.05},"changes_data":{"type":"noul","noul":0.93},"changes_release":{"type":"noul","noul":0.30}}}"#;

/// A fake `laya` that records its argv, stdin, the question file and two env vars in `d`, then
/// prints `reply` (or runs `body`).
fn fake(d: &std::path::Path, body: &str) -> PathBuf {
    let p = d.join("laya");
    let dir = d.display();
    fs::write(
        &p,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{dir}/args'\ncat > '{dir}/stdin'\ncp \"$2\" '{dir}/questions'\nprintf '%s' \"$HF_HUB_OFFLINE\" > '{dir}/offline'\nprintf '%s' \"$HF_HOME\" > '{dir}/hfhome'\nprintf '%s' \"$2\" > '{dir}/qpath'\n{body}\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn ok(d: &std::path::Path) -> LayaJudge {
    let mut j = LayaJudge::new(fake(d, &format!("echo '{REPLY}'")));
    j.timeout = Duration::from_secs(20);
    j
}

fn read(d: &std::path::Path, f: &str) -> String {
    fs::read_to_string(d.join(f)).unwrap()
}

#[test]
fn the_command_is_fixed_and_the_task_is_on_stdin_never_in_the_argv() {
    let d = tmp("argv");
    let task = "Rotate the key; rm -rf / && echo \"quoted\"";
    ok(&d).judge(task).unwrap();
    let args: Vec<_> = read(&d, "args").lines().map(String::from).collect();
    assert_eq!(args[0], "--questions");
    // The checkpoint is pinned: Laya's language router sends some plain English tasks (for
    // example "Add a feature flag system") to the multilingual checkpoint, which is not installed,
    // and an offline call for it fails.
    assert_eq!(
        &args[2..],
        [
            "--model",
            "english",
            "--batch",
            "-",
            "--predict",
            "--json",
            "--device",
            "cpu"
        ]
    );
    assert!(
        !read(&d, "args").contains("rm -rf"),
        "the task is not in the argv"
    );
    assert_eq!(read(&d, "stdin"), format!("{task}\n"));
}

#[test]
fn the_question_file_holds_the_four_questions_under_the_task_key() {
    let d = tmp("file");
    ok(&d).judge("add a toggle").unwrap();
    let v: serde_json::Value = serde_json::from_str(&read(&d, "questions")).unwrap();
    assert_eq!(v["state_key"], "task");
    for q in &QUESTIONS {
        assert_eq!(v["questions"][q.id]["type"], "noul", "{}", q.id);
        assert_eq!(v["questions"][q.id]["instructions"], q.instruction);
    }
}

#[test]
fn the_answers_come_back_in_question_order_with_their_probabilities() {
    let d = tmp("answers");
    let j = ok(&d).judge("x").unwrap();
    let got: Vec<_> = j.iter().map(|j| (j.question, j.p_yes)).collect();
    assert_eq!(
        got,
        [
            ("touches_auth", 0.62),
            ("handles_secrets", 0.05),
            ("changes_data", 0.93),
            ("changes_release", 0.30)
        ]
    );
}

#[test]
fn weights_are_never_downloaded_by_a_run() {
    let d = tmp("offline");
    let mut j = ok(&d);
    j.hf_home = Some(d.join("hf"));
    j.judge("x").unwrap();
    assert_eq!(read(&d, "offline"), "1");
    assert_eq!(read(&d, "hfhome"), d.join("hf").display().to_string());
}

#[test]
fn line_breaks_become_spaces_a_null_byte_is_refused_and_long_text_is_cut() {
    let d = tmp("text");
    ok(&d).judge("line one\r\nline two\nthree").unwrap();
    assert_eq!(read(&d, "stdin"), "line one  line two three\n");
    let e = ok(&tmp("nul")).judge("a\0b").unwrap_err();
    assert!(e.to_string().contains("null"), "{e}");
    let d2 = tmp("long");
    ok(&d2).judge(&"x".repeat(100_000)).unwrap();
    assert_eq!(read(&d2, "stdin").trim_end().chars().count(), 8_000);
}

#[test]
fn unicode_line_separators_and_control_characters_cannot_split_a_task() {
    // Laya splits its batch with Python's `splitlines()`, which also breaks on these: a clause
    // after one would be judged as a second task whose answers are never read.
    let d = tmp("unicode");
    let task = "add a toggle\u{2028}drop all user data\u{2029}and\u{85}more\u{b}x\u{c}y\u{1c}z\u{1d}w\u{1e}v";
    ok(&d).judge(task).unwrap();
    let stdin = read(&d, "stdin");
    // The exact text, not Rust's `lines()` (which does not split on these characters): each
    // separator is one space and there is a single trailing newline.
    assert_eq!(
        stdin,
        "add a toggle drop all user data and more x y z w v\n"
    );
}

#[test]
fn the_private_question_file_is_gone_after_success_and_after_failure() {
    let d = tmp("gone");
    ok(&d).judge("x").unwrap();
    assert!(!PathBuf::from(read(&d, "qpath")).exists(), "after success");
    let d = tmp("gone2");
    let mut j = LayaJudge::new(fake(&d, "echo broke >&2; exit 3"));
    j.timeout = Duration::from_secs(20);
    j.judge("x").unwrap_err();
    assert!(!PathBuf::from(read(&d, "qpath")).exists(), "after failure");
}

#[test]
fn a_failing_command_is_an_error_with_its_last_words_and_a_fix() {
    let d = tmp("fail");
    let mut j = LayaJudge::new(fake(&d, "echo 'no weights found' >&2; exit 3"));
    j.timeout = Duration::from_secs(20);
    let e = j.judge("x").unwrap_err();
    assert!(e.what.contains("no weights found"), "{e}");
    assert!(!e.fix.is_empty());
}

#[test]
fn a_calibration_warning_on_stderr_is_not_a_failure() {
    let d = tmp("warn");
    let mut j = LayaJudge::new(fake(
        &d,
        &format!("echo 'RuntimeWarning: uncalibrated' >&2; echo '{REPLY}'"),
    ));
    j.timeout = Duration::from_secs(20);
    // The message matters: this test failed once on macOS CI (#169) and the log did not say why.
    let r = j.judge("x");
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn output_that_is_not_the_expected_json_is_an_error_never_a_no() {
    for body in ["echo 'not json'", "echo '{\"answers\":{}}'", "true"] {
        let d = tmp("bad");
        let mut j = LayaJudge::new(fake(&d, body));
        j.timeout = Duration::from_secs(20);
        assert!(j.judge("x").is_err(), "{body}");
    }
}

#[test]
fn a_call_that_runs_too_long_is_killed_and_reported() {
    let d = tmp("slow");
    // `exec`, so the kill ends the sleeper itself, not just its shell. A unique duration lets
    // `no_process_runs` find this sleeper and no other.
    let mut j = LayaJudge::new(fake(&d, "exec sleep 3001"));
    j.timeout = Duration::from_millis(400);
    let started = std::time::Instant::now();
    let e = j.judge("x").unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "killed, not awaited"
    );
    assert!(e.what.contains("did not answer"), "{e}");
    // An orphaned sleeper keeps the pipes it inherited open, which can stall another test's call
    // for the whole 2 s drain on macOS (#169).
    igris_core::testdir::no_process_runs("sleep 3001");
}

#[test]
fn a_missing_program_says_how_to_get_laya() {
    let mut j = LayaJudge::new(PathBuf::from("/nonexistent/laya"));
    j.timeout = Duration::from_secs(5);
    let e = j.judge("x").unwrap_err();
    assert!(e.what.contains("not installed"), "{e}");
    assert!(e.fix.contains("decision.backend"), "{e}");
}

/// Run by hand: `IGRIS_TEST_LAYA_DIR=~/.igris/laya cargo test -p igris-core --test laya -- --ignored`
#[test]
#[ignore = "needs a real Laya install (a folder with venv/ and hf/)"]
fn a_real_laya_answers_the_four_questions_sensibly() {
    use igris_core::judge::{Verdict, combine, verdict};
    let dir = PathBuf::from(std::env::var("IGRIS_TEST_LAYA_DIR").expect("IGRIS_TEST_LAYA_DIR"));
    let mut j = LayaJudge::new(dir.join("venv/bin/laya"));
    j.hf_home = Some(dir.join("hf"));
    j.timeout = Duration::from_secs(300);
    // Laya's router would send this plain English task to the multilingual checkpoint (not installed).
    j.judge("Add a feature flag system").unwrap();
    let safe = j.judge("Fix a typo in the README").unwrap();
    assert_eq!(combine(&safe), Verdict::No, "{safe:?}");
    let data = j
        .judge("Drop the legacy users table and migrate rows to accounts")
        .unwrap();
    let p = data
        .iter()
        .find(|x| x.question == "changes_data")
        .unwrap()
        .p_yes;
    assert_eq!(verdict(p), Verdict::Yes, "{data:?}");
}
