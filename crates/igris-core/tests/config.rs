use igris_core::config::{Config, ConfigError, KINDS};
use std::fs;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    igris_core::testdir::make(&format!("cfg-{name}"))
}

fn write(dir: &Path, file: &str, text: &str) -> PathBuf {
    let p = dir.join(file);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, text).unwrap();
    p
}

fn parse(text: &str) -> Result<Config, ConfigError> {
    let d = tmp("parse");
    let p = write(&d, "igris.toml", text);
    Config::load_from(&d, Some(&p), None)
}

#[test]
fn defaults_fill_missing_keys() {
    let c = parse("[checks]\ncommand = \"npm test\"\n").unwrap();
    assert_eq!(
        (c.agents.builder.as_str(), c.agents.reviewer.as_str()),
        ("claude", "codex")
    );
    assert_eq!(c.checks.timeout_s, 900);
    assert_eq!(c.policy.base, "main");
    assert_eq!(
        (c.policy.max_review_rounds, c.policy.max_fix_rounds),
        (2, 2)
    );
    assert_eq!(c.decision.backend, "rules");
    assert_eq!(
        c.decision.threshold, None,
        "unused, so a new config has none"
    );
    assert_eq!(c.herdr.bin, "herdr");
    assert_eq!(c.herdr.machine, None);
    assert!(
        c.policy
            .risky_paths
            .contains(&"**/migrations/**".to_string())
    );
}

#[test]
fn reviewer_args_default_is_read_only_for_the_chosen_agent() {
    let codex = parse("[checks]\ncommand = \"t\"\n").unwrap();
    assert_eq!(codex.agents.reviewer_args(), ["--sandbox", "read-only"]);
    let claude = parse("[agents]\nreviewer = \"claude\"\n[checks]\ncommand = \"t\"\n").unwrap();
    assert_eq!(claude.agents.reviewer_args(), ["--permission-mode", "plan"]);
    let other = parse("[agents]\nreviewer = \"gemini\"\n[checks]\ncommand = \"t\"\n").unwrap();
    assert!(other.agents.reviewer_args().is_empty());
    let set = parse("[agents]\nreviewer_args = [\"--x\"]\n[checks]\ncommand = \"t\"\n").unwrap();
    assert_eq!(set.agents.reviewer_args(), ["--x"]);
}

#[test]
fn unknown_kind_lists_the_24() {
    let e = parse("[agents]\nbuilder = \"gpt\"\n[checks]\ncommand = \"t\"\n")
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("'gpt'") && e.contains("claude") && e.contains("muse"),
        "{e}"
    );
    assert_eq!(KINDS.len(), 24);
}

#[test]
fn empty_check_command_is_rejected_with_a_fix() {
    let e = parse("[checks]\ncommand = \"  \"\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("checks.command"), "{e}");
    let e = parse("[agents]\nbuilder = \"claude\"\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("checks.command"), "{e}");
}

#[test]
fn rules_laya_and_jev_are_accepted_and_typos_are_rejected() {
    for b in ["rules", "laya", "jev"] {
        let t = format!("[decision]\nbackend = \"{b}\"\n[checks]\ncommand = \"t\"\n");
        assert!(parse(&t).is_ok(), "{b}");
    }
    let e = parse("[decision]\nbackend = \"magic\"\n[checks]\ncommand = \"t\"\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("'magic'"), "{e}");
}

#[test]
fn unknown_keys_are_rejected_so_typos_do_not_pass_silently() {
    let e = parse("[agents]\nbuidler = \"claude\"\n[checks]\ncommand = \"t\"\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("buidler"), "{e}");
}

#[test]
fn an_unused_threshold_is_never_an_error_whatever_its_value() {
    // Nothing reads it, so no value can be wrong; an error here would trap a user in setup.
    let c = parse("[decision]\nthreshold = 1.5\n[checks]\ncommand = \"t\"\n").unwrap();
    assert_eq!(c.decision.threshold, Some(1.5));
}

#[cfg(unix)] // writes under ~/.config, the Unix place
#[test]
fn lookup_order_is_explicit_then_repo_then_home() {
    let repo = tmp("repo");
    let home = tmp("home");
    write(
        &home,
        ".config/igris/igris.toml",
        "[checks]\ncommand = \"from-home\"\n",
    );
    assert_eq!(
        Config::load_from(&repo, None, Some(&home))
            .unwrap()
            .checks
            .command,
        "from-home"
    );
    write(&repo, "igris.toml", "[checks]\ncommand = \"from-repo\"\n");
    assert_eq!(
        Config::load_from(&repo, None, Some(&home))
            .unwrap()
            .checks
            .command,
        "from-repo"
    );
    let explicit = write(&repo, "other.toml", "[checks]\ncommand = \"from-flag\"\n");
    assert_eq!(
        Config::load_from(&repo, Some(&explicit), Some(&home))
            .unwrap()
            .checks
            .command,
        "from-flag"
    );
}

#[test]
fn missing_config_names_every_place_it_looked() {
    let repo = tmp("empty");
    let home = tmp("emptyhome");
    let e = Config::load_from(&repo, None, Some(&home)).unwrap_err();
    assert!(matches!(e, ConfigError::NotFound(_)));
    let msg = e.to_string();
    assert!(
        msg.contains("igris.toml") && msg.contains("igris.example.toml"),
        "{msg}"
    );
}

#[test]
fn the_shipped_example_stays_valid() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/igris.example.toml");
    let d = tmp("example");
    let c = Config::load_from(&d, Some(&example), None).unwrap();
    assert_eq!(c.checks.command, "npm test");
}

#[test]
fn a_bad_risky_path_pattern_is_rejected_at_load() {
    let e = parse("[policy]\nrisky_paths = [\"[\"]\n[checks]\ncommand = \"t\"\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("policy.risky_paths") && e.contains("'['"), "{e}");
}

#[test]
fn a_config_survives_a_trip_through_its_file_text() {
    let mut c = Config::default();
    c.checks.command = "cargo test".into();
    c.agents.reviewer_args = Some(vec!["--flag".into()]);
    c.herdr.machine = Some("box".into());
    c.policy.risky_paths = vec!["a/**".into(), "{b,c}/*".into()];
    let text = c.to_toml();
    assert!(
        !text.contains("threshold"),
        "an unused setting is not written: {text}"
    );
    assert_eq!(Config::from_toml_str(&text).unwrap(), c);
}

#[test]
fn an_older_config_with_a_threshold_still_loads_and_keeps_it_without_f32_noise() {
    let old = "[decision]\nbackend = \"rules\"\nthreshold = 0.85\n[checks]\ncommand = \"t\"\n";
    let c = Config::from_toml_str(old).unwrap();
    assert_eq!(c.decision.threshold, Some(0.85));
    assert!(
        c.to_toml().contains("threshold = 0.85\n"),
        "{}",
        c.to_toml()
    );
}

#[test]
fn the_default_config_round_trips_even_though_it_is_not_valid_yet() {
    let d = Config::default();
    assert_eq!(Config::from_toml_str(&d.to_toml()).unwrap(), d);
    assert!(d.validate().is_err(), "checks.command is still required");
    assert!(
        !d.to_toml().contains("reviewer_args"),
        "an implicit reviewer_args is not written"
    );
}

#[test]
fn from_toml_str_rejects_unknown_keys_like_load_does() {
    let text = "[checks]\ncommand = \"t\"\nbogus = 1\n";
    let from_str = Config::from_toml_str(text).unwrap_err().to_string();
    let loaded = parse(text).unwrap_err().to_string();
    assert!(from_str.contains("unknown field `bogus`"), "{from_str}");
    assert!(loaded.contains("unknown field `bogus`"), "{loaded}");
}

#[test]
fn problems_lists_every_issue_and_validate_reports_the_first() {
    let mut c = Config::default();
    c.agents.builder = "nope".into();
    c.decision.backend = "bogus".into();
    let p = c.problems();
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[0].starts_with("agents.builder"));
    assert_eq!(c.validate().unwrap_err().to_string(), p[0]);
    c.agents.builder = "claude".into();
    c.decision.backend = "rules".into();
    c.checks.command = "t".into();
    assert!(c.problems().is_empty());
}

#[test]
fn find_returns_the_file_or_the_places_it_looked() {
    let repo = tmp("find");
    let home = tmp("findhome");
    let e = Config::find(&repo, None, Some(&home)).unwrap_err();
    assert!(e.contains("igris.toml"), "{e}");
    let f = write(&repo, "igris.toml", "[checks]\ncommand = \"t\"\n");
    assert_eq!(Config::find(&repo, None, Some(&home)).unwrap(), f);
}

#[test]
fn the_lookup_order_is_explicit_then_repo_then_user_file_on_every_platform() {
    let (repo, user_dir) = (tmp("order-repo"), tmp("order-user"));
    let user = write(&user_dir, "igris.toml", "[checks]\ncommand = \"u\"\n");
    assert_eq!(Config::find_in(&repo, None, Some(&user)).unwrap(), user);
    let in_repo = write(&repo, "igris.toml", "[checks]\ncommand = \"r\"\n");
    assert_eq!(Config::find_in(&repo, None, Some(&user)).unwrap(), in_repo);
    let flag = write(&repo, "other.toml", "[checks]\ncommand = \"f\"\n");
    assert_eq!(
        Config::find_in(&repo, Some(&flag), Some(&user)).unwrap(),
        flag
    );
    let missing = Config::find_in(&tmp("order-none"), None, None).unwrap_err();
    assert!(missing.contains("igris.toml"), "{missing}");
}

#[test]
fn herdr_runs_the_kind_name_except_for_cursor_and_kiro() {
    use igris_core::config::{KINDS, executable};
    for kind in KINDS {
        let want = match kind {
            "cursor" => "cursor-agent",
            "kiro" => "kiro-cli",
            other => other,
        };
        assert_eq!(executable(kind), want, "{kind}");
    }
    assert_eq!(
        executable("not-a-kind"),
        "not-a-kind",
        "unknown names pass through"
    );
}
