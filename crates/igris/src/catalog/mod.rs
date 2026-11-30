//! The tool catalog: every tool IGRIS can set up (workspace manager, agents, decision layer,
//! assistant), with its connect methods and live check, as fixed data. Every command here is a
//! fixed argv list: nothing is built from user text, a config file or detected data.
//! An entry that automates a command records how, with which version and when it was verified;
//! the rest carry a docs link only.

mod tools;

pub use tools::{PING, TOOLS};

/// The five groups of the Tools step, in the order the step shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Workspace,
    Builder,
    Reviewer,
    Decision,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodKind {
    /// A login the tool already has on this machine (found by the scan).
    Existing,
    /// The tool's own login command, run attached to the terminal.
    Login,
    /// An API key: through an env var (method A) or the tool's store-the-key command (method B).
    Key,
    SetupToken,
    /// A server on this machine, found by a port probe.
    Local,
}

/// What a catalog entry was checked against: the command or page, the tool's version, the date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verified {
    pub with: &'static str,
    pub version: &'static str,
    pub date: &'static str,
}

/// Where an install command was read: the vendor's own page and the day it was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstallSource {
    pub url: &'static str,
    pub read_on: &'static str,
}

#[derive(Debug)]
pub struct Method {
    pub id: &'static str,
    pub label: &'static str,
    /// The dim bracket shown on the focused row, in IGRIS's own words.
    pub hint: &'static str,
    pub kind: MethodKind,
    /// The tool's own login argv, run attached.
    pub login: Option<&'static [&'static str]>,
    /// The env var that holds the key (method A shows it with the line to add to the shell profile).
    pub env: Option<&'static str>,
    /// A command of the tool that reads the key on stdin and stores it. Method B (the masked
    /// entry) exists only when this is `Some`: IGRIS never writes a key to a file itself.
    pub key_stdin: Option<&'static [&'static str]>,
    pub docs: &'static str,
}

#[derive(Debug)]
pub struct Tool {
    /// The agent kind (`igris_core::config::KINDS`) or `herdr`, `orca`, `rules`, `jev`, `laya`,
    /// `hermes`, `openclaw`, `llmfit` and the other assistants.
    pub id: &'static str,
    pub name: &'static str,
    pub groups: &'static [Group],
    pub install: Option<&'static [&'static str]>,
    /// The vendor's install is a script piped into a shell: shown for the user to copy and run,
    /// never run by IGRIS. Always `None` when `install` is set.
    pub install_line: Option<&'static str>,
    /// The same, for native Windows (PowerShell). A tool with only `install_line` has no install
    /// offer on Windows: its line is for macOS, Linux and WSL.
    pub install_line_windows: Option<&'static str>,
    /// Where `install` or `install_line` was read.
    pub install_source: Option<InstallSource>,
    /// The install needs administrator rights: shown for the user to run, never run by IGRIS.
    pub install_needs_admin: bool,
    /// Why an agent has no install command, in a sentence a user can read. `None` when it has one.
    pub no_install_reason: Option<&'static str>,
    /// The live check: a fixed argv, judged by its exit code.
    pub check: Option<&'static [&'static str]>,
    pub methods: &'static [Method],
    pub docs: &'static str,
    /// How the tool connects, in IGRIS's own words: the dim bracket of its row in the pick list.
    /// Empty when nothing about it was verified.
    pub connects: &'static str,
    /// False: listed, but shown as "not supported yet" or "not selectable yet".
    pub selectable: bool,
    pub verified: Option<Verified>,
}

pub fn tool(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}

/// The tools of one group, in catalog order (the recommendation order is the Tools screen's).
pub fn tools_in(g: Group) -> Vec<&'static Tool> {
    TOOLS.iter().filter(|t| t.groups.contains(&g)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use igris_core::config::KINDS;

    fn argvs(t: &Tool) -> Vec<&'static [&'static str]> {
        let mut v: Vec<&'static [&'static str]> = vec![];
        v.extend(t.install);
        v.extend(t.check);
        for m in t.methods {
            v.extend(m.login);
            v.extend(m.key_stdin);
        }
        v
    }

    fn method(t: &'static Tool, kind: MethodKind) -> &'static Method {
        t.methods
            .iter()
            .find(|m| m.kind == kind)
            .unwrap_or_else(|| panic!("{} has no {kind:?} method", t.id))
    }

    #[test]
    fn every_agent_kind_has_exactly_one_entry() {
        let mut agents: Vec<&str> = TOOLS
            .iter()
            .filter(|t| t.groups.contains(&Group::Builder))
            .map(|t| t.id)
            .collect();
        agents.sort_unstable();
        let mut kinds = KINDS.to_vec();
        kinds.sort_unstable();
        assert_eq!(agents, kinds);
        for t in TOOLS.iter().filter(|t| t.groups.contains(&Group::Builder)) {
            assert!(
                t.groups.contains(&Group::Reviewer),
                "{} is not a reviewer",
                t.id
            );
        }
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<&str> = TOOLS.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }

    #[test]
    fn an_entry_with_any_command_has_verified() {
        for t in TOOLS {
            // An install read from the vendor's page is covered by its source (see
            // `every_install_command_has_a_vendor_source`); the rest ran against a real tool.
            let ran = argvs(t).len() - usize::from(t.install.is_some());
            if ran == 0 {
                continue;
            }
            let v = t
                .verified
                .unwrap_or_else(|| panic!("{} automates a command but is not verified", t.id));
            assert!(!v.with.is_empty() && !v.version.is_empty() && !v.date.is_empty());
        }
    }

    #[test]
    fn every_install_command_has_a_vendor_source() {
        for t in TOOLS
            .iter()
            .filter(|t| t.install.is_some() || t.install_line.is_some())
        {
            let src = t
                .install_source
                .unwrap_or_else(|| panic!("{} has an install command but no source", t.id));
            assert!(src.url.starts_with("https://"), "{}: {}", t.id, src.url);
            assert!(!src.read_on.is_empty(), "{} has no read date", t.id);
        }
    }

    #[test]
    fn a_script_line_is_copy_only_and_never_an_argv() {
        for t in TOOLS.iter().filter(|t| t.install_line.is_some()) {
            assert!(t.install.is_none(), "{} has both an argv and a line", t.id);
            let line = t.install_line.unwrap();
            assert!(line.starts_with("curl "), "{}: {line}", t.id);
            assert!(!line.contains("sudo"), "{}: {line}", t.id);
        }
        for t in TOOLS.iter().filter(|t| t.install.is_some()) {
            assert!(
                !t.install.unwrap().contains(&"sudo"),
                "{} installs with sudo",
                t.id
            );
        }
    }

    #[test]
    fn every_agent_has_an_install_command_or_a_documented_reason() {
        for kind in KINDS {
            let t = tool(kind).unwrap_or_else(|| panic!("{kind} is not in the catalog"));
            let has = t.install.is_some() || t.install_line.is_some();
            match (has, t.no_install_reason) {
                (true, None) => {}
                (false, Some(why)) => assert!(why.len() > 20, "{kind}: reason too thin: {why}"),
                (true, Some(_)) => panic!("{kind} has a command and a reason for having none"),
                (false, None) => panic!("{kind} has neither an install command nor a reason"),
            }
        }
    }

    #[test]
    fn a_windows_line_is_a_powershell_download_and_never_has_sudo() {
        for t in TOOLS.iter().filter(|t| t.install_line_windows.is_some()) {
            let line = t.install_line_windows.unwrap();
            assert!(
                line.starts_with("irm ") || line.starts_with("iex (irm "),
                "{}: {line}",
                t.id
            );
            assert!(
                !line.contains("sudo") && !line.contains("&&"),
                "{}: {line}",
                t.id
            );
            assert!(t.install_line.is_some(), "{} has a Windows line only", t.id);
        }
    }

    #[test]
    fn the_install_commands_are_exactly_these() {
        let ids = |f: fn(&Tool) -> bool| {
            let mut v: Vec<&str> = TOOLS.iter().filter(|t| f(t)).map(|t| t.id).collect();
            v.sort_unstable();
            v
        };
        assert_eq!(
            ids(|t| t.install.is_some()),
            [
                "cline",
                "codex",
                "copilot",
                "gemini",
                "herdr",
                "kilo",
                "kimi",
                "letta",
                "mastracode",
                "pi",
                "qwen"
            ]
        );
        assert_eq!(
            ids(|t| t.install_line.is_some()),
            [
                "agy", "amp", "claude", "cursor", "devin", "droid", "grok", "hermes", "kiro",
                "laya", "maki", "muse", "omp", "opencode"
            ]
        );
        assert_eq!(
            ids(|t| t.install_line_windows.is_some()),
            [
                "agy", "claude", "cursor", "devin", "droid", "grok", "hermes", "maki", "muse",
                "omp"
            ],
            "Amp, Kiro, Laya and OpenCode have no native Windows line"
        );
        assert_eq!(
            ids(|t| t.no_install_reason.is_some()),
            ["qodercli"],
            "the one agent whose installer's program is not proven to be the one Herdr starts"
        );
        assert_eq!(
            tool("kimi").unwrap().install,
            Some(&["npm", "install", "-g", "@moonshot-ai/kimi-code"][..])
        );
        assert_eq!(
            tool("qwen").unwrap().install,
            Some(&["npm", "install", "-g", "@qwen-code/qwen-code@latest"][..])
        );
        assert_eq!(
            tool("cursor").unwrap().install_line,
            Some("curl https://cursor.com/install -fsS | bash")
        );
        assert_eq!(
            tool("codex").unwrap().install,
            Some(&["npm", "install", "-g", "@openai/codex"][..])
        );
        assert_eq!(
            tool("gemini").unwrap().install,
            Some(&["npm", "install", "-g", "@google/gemini-cli"][..])
        );
        assert_eq!(
            tool("copilot").unwrap().install,
            Some(&["npm", "install", "-g", "@github/copilot"][..])
        );
    }

    #[test]
    fn argv_elements_have_no_placeholders() {
        for t in TOOLS {
            for argv in argvs(t) {
                assert!(!argv.is_empty(), "{} has an empty argv", t.id);
                for a in argv {
                    assert!(
                        !a.contains('{') && !a.contains('}'),
                        "{}: placeholder in {a:?}",
                        t.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_tool_that_is_not_selectable_runs_no_command() {
        for t in TOOLS.iter().filter(|t| !t.selectable) {
            assert!(
                argvs(t).is_empty(),
                "{} is not selectable but has a command",
                t.id
            );
        }
    }

    #[test]
    fn a_key_method_has_an_env_name_or_key_stdin() {
        for t in TOOLS {
            for m in t.methods.iter().filter(|m| m.kind == MethodKind::Key) {
                assert!(
                    m.env.is_some() || m.key_stdin.is_some(),
                    "{}/{}",
                    t.id,
                    m.id
                );
            }
        }
    }

    #[test]
    fn claude_methods_are_exact() {
        let t = tool("claude").unwrap();
        assert_eq!(
            method(t, MethodKind::Login).login,
            Some(&["claude", "auth", "login"][..])
        );
        assert_eq!(
            method(t, MethodKind::SetupToken).login,
            Some(&["claude", "setup-token"][..])
        );
        let key = method(t, MethodKind::Key);
        assert_eq!(key.env, Some("ANTHROPIC_API_KEY"));
        assert_eq!(key.key_stdin, None);
        assert_eq!(
            t.check,
            Some(
                &[
                    "claude",
                    "-p",
                    "Reply with the single word ok.",
                    "--no-session-persistence"
                ][..]
            )
        );
    }

    #[test]
    fn codex_methods_are_exact() {
        let t = tool("codex").unwrap();
        assert_eq!(
            method(t, MethodKind::Login).login,
            Some(&["codex", "login"][..])
        );
        let key = method(t, MethodKind::Key);
        assert_eq!(
            key.key_stdin,
            Some(&["codex", "login", "--with-api-key"][..])
        );
        assert_eq!(key.env, Some("OPENAI_API_KEY"));
        assert_eq!(
            t.check,
            Some(
                &[
                    "codex",
                    "exec",
                    "--skip-git-repo-check",
                    "--ephemeral",
                    "Reply with the single word ok."
                ][..]
            )
        );
    }

    #[test]
    fn herdr_is_the_only_selectable_workspace_tool() {
        let ws = tools_in(Group::Workspace);
        let selectable: Vec<&str> = ws.iter().filter(|t| t.selectable).map(|t| t.id).collect();
        assert_eq!(selectable, ["herdr"]);
        assert!(ws.iter().any(|t| t.id == "orca" && !t.selectable));
    }

    #[test]
    fn rules_is_selectable_and_jev_laya_are_not() {
        let d = tools_in(Group::Decision);
        let sel = |id: &str| d.iter().find(|t| t.id == id).map(|t| t.selectable);
        assert_eq!(sel("rules"), Some(true));
        assert_eq!(sel("jev"), Some(false));
        assert_eq!(sel("laya"), Some(false));
    }

    #[test]
    fn laya_installs_with_the_igris_script_on_macos_and_linux_only() {
        let t = tool("laya").unwrap();
        let line = t.install_line.expect("a line to copy");
        assert!(
            line.contains("/JlassiRafet/IGRIS/") && line.ends_with("scripts/install-laya.sh | sh"),
            "{line}"
        );
        assert!(t.install.is_none(), "IGRIS never runs it");
        assert!(
            t.install_line_windows.is_none(),
            "no Windows script is verified yet"
        );
    }

    #[test]
    fn hermes_and_openclaw_are_the_selectable_assistants() {
        let a = tools_in(Group::Assistant);
        let mut selectable: Vec<&str> = a.iter().filter(|t| t.selectable).map(|t| t.id).collect();
        selectable.sort_unstable();
        assert_eq!(selectable, ["hermes", "openclaw"]);
    }

    #[test]
    fn a_verified_selectable_tool_says_how_it_connects() {
        for t in TOOLS
            .iter()
            .filter(|t| t.selectable && t.verified.is_some())
        {
            assert!(!t.connects.is_empty(), "{} has no connects text", t.id);
        }
    }

    #[test]
    fn lookup_finds_a_tool_and_misses_an_unknown_id() {
        assert_eq!(tool("herdr").map(|t| t.name), Some("Herdr"));
        assert!(tool("no-such-tool").is_none());
    }
}
