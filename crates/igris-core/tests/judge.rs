//! The decision model's yes/no judgments and the truth table that turns them into an approval.
use igris_core::config::Config;
use igris_core::decide::{Decision, Kind, decide, decide_with};
use igris_core::judge::{Judgment, QUESTIONS, Verdict, check, combine, verdict};

fn cfg() -> Config {
    let mut c = Config::default();
    c.checks.command = "t".into();
    c
}

fn answer<'a>(d: &'a [Decision], q: &str) -> &'a str {
    &d.iter().find(|x| x.question == q).unwrap().answer
}

/// One judgment per question; `p` for the named one, 0.05 for the rest.
fn judged(question: &str, p: f32) -> Vec<Judgment> {
    QUESTIONS
        .iter()
        .map(|q| Judgment {
            question: q.id,
            p_yes: if q.id == question { p } else { 0.05 },
        })
        .collect()
}

#[test]
fn the_bands_are_yes_at_070_no_at_030_and_unsettled_between() {
    assert_eq!(verdict(1.0), Verdict::Yes);
    assert_eq!(verdict(0.70), Verdict::Yes);
    assert_eq!(verdict(0.699), Verdict::Unsettled);
    assert_eq!(verdict(0.50), Verdict::Unsettled);
    assert_eq!(verdict(0.301), Verdict::Unsettled);
    assert_eq!(verdict(0.30), Verdict::No);
    assert_eq!(verdict(0.0), Verdict::No);
}

#[test]
fn one_yes_wins_then_one_unsettled_then_all_no() {
    assert_eq!(combine(&judged("touches_auth", 0.95)), Verdict::Yes);
    let mut mixed = judged("touches_auth", 0.5);
    mixed[1].p_yes = 0.9;
    assert_eq!(combine(&mixed), Verdict::Yes, "a yes beats an unsettled");
    assert_eq!(combine(&judged("changes_data", 0.5)), Verdict::Unsettled);
    assert_eq!(combine(&judged("changes_data", 0.1)), Verdict::No);
}

#[test]
fn no_answers_at_all_is_unsettled_never_a_no() {
    assert_eq!(combine(&[]), Verdict::Unsettled);
}

#[test]
fn the_four_questions_are_fixed() {
    let ids: Vec<_> = QUESTIONS.iter().map(|q| q.id).collect();
    assert_eq!(
        ids,
        [
            "touches_auth",
            "handles_secrets",
            "changes_data",
            "changes_release"
        ]
    );
    assert!(QUESTIONS.iter().all(|q| q.instruction.contains("`task`")));
}

#[test]
fn a_backend_answer_must_hold_each_question_once_with_a_probability() {
    assert!(check(&judged("touches_auth", 0.5)).is_ok());
    let mut missing = judged("touches_auth", 0.5);
    missing.pop();
    assert!(
        check(&missing)
            .unwrap_err()
            .to_string()
            .contains("changes_release")
    );
    let mut twice = judged("touches_auth", 0.5);
    twice[3].question = "touches_auth";
    assert!(check(&twice).is_err());
    for bad in [f32::NAN, -0.1, 1.1, f32::INFINITY] {
        assert!(check(&judged("touches_auth", bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_model_yes_raises_a_task_the_rules_called_low() {
    let d = decide_with(
        "add a dark mode toggle",
        &cfg(),
        &[],
        Some(("laya", &judged("touches_auth", 0.95))),
    );
    assert_eq!(answer(&d, "risk"), "high");
    assert_eq!(answer(&d, "needs_approval"), "yes");
}

#[test]
fn an_unsettled_answer_asks_for_approval() {
    let d = decide_with(
        "add a dark mode toggle",
        &cfg(),
        &[],
        Some(("laya", &judged("changes_data", 0.5))),
    );
    assert_eq!(answer(&d, "needs_approval"), "yes");
}

#[test]
fn a_model_no_never_lowers_what_the_rules_found() {
    let d = decide_with(
        "delete the old exports",
        &cfg(),
        &[],
        Some(("laya", &judged("touches_auth", 0.01))),
    );
    assert_eq!(answer(&d, "risk"), "high");
    assert_eq!(answer(&d, "needs_approval"), "yes", "the floor");
}

#[test]
fn a_model_no_on_a_task_the_rules_called_low_stays_low() {
    let d = decide_with(
        "add a dark mode toggle",
        &cfg(),
        &[],
        Some(("laya", &judged("touches_auth", 0.01))),
    );
    assert_eq!(answer(&d, "risk"), "low");
    assert_eq!(answer(&d, "needs_approval"), "no");
}

#[test]
fn a_risky_path_still_raises_after_the_work_with_a_model_no() {
    let d = decide_with(
        "tidy up",
        &cfg(),
        &["db/migrations/001.sql".into()],
        Some(("laya", &judged("touches_auth", 0.01))),
    );
    assert_eq!(answer(&d, "needs_approval"), "yes");
}

#[test]
fn every_judgment_is_logged_with_its_backend_as_the_source() {
    let d = decide_with(
        "add a dark mode toggle",
        &cfg(),
        &[],
        Some(("laya", &judged("touches_auth", 0.62))),
    );
    let j = d.iter().find(|x| x.question == "touches_auth").unwrap();
    assert_eq!(
        (j.kind, j.answer.as_str(), j.source.as_str()),
        (Kind::Noul, "unsettled", "laya")
    );
    assert!((j.confidence - 0.62).abs() < 1e-6);
    assert_eq!(d.iter().filter(|x| x.source == "laya").count(), 4);
    assert_eq!(
        d.iter().find(|x| x.question == "risk").unwrap().source,
        "rules+laya"
    );
}

#[test]
fn without_a_model_decide_is_unchanged() {
    let a = decide("add a dark mode toggle", &cfg(), &[]);
    let b = decide_with("add a dark mode toggle", &cfg(), &[], None);
    assert_eq!(a, b);
    assert_eq!(a.len(), 4);
}

#[test]
fn a_risky_word_matches_the_word_and_its_forms_not_a_different_word() {
    let risky = |t: &str| answer(&decide(t, &cfg(), &[]), "needs_approval") == "yes";
    for yes in [
        "add authentication",
        "Fix auth bug",
        "delete old rows",
        "drop the table",
        "rotate the secrets",
        "run the migration",
        "deployment script",
    ] {
        assert!(risky(yes), "{yes}");
    }
    for no in [
        "list the author of each post",
        "authors page layout",
        "add a dropdown menu",
        "show the secretary's name",
    ] {
        assert!(!risky(no), "{no}");
    }
}

#[test]
fn a_word_the_user_listed_exactly_is_never_overridden_by_the_look_alike_list() {
    let mut c = cfg();
    c.policy.risky_words = vec!["author".into(), "dropdown".into()];
    let risky = |t: &str| answer(&decide(t, &c, &[]), "needs_approval") == "yes";
    assert!(risky("list the author of each post"), "listed on purpose");
    assert!(risky("add a dropdown menu"), "listed on purpose");
    // The look-alike rule still protects a word that is only a prefix match of an entry.
    assert!(
        !risky("authors page layout"),
        "a different word stays unmatched"
    );
}
