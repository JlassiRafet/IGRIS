//! The catalog table. Claude Code, Codex, Herdr, Hermes, OpenClaw and llmfit carry commands, each
//! checked against the tool's own `--help` or a real run on 2026-11-24 (see `verified`).
//! Install commands (`install` runs after a yes, `install_line` and `install_line_windows` are only
//! copied) were read from the vendor's own page on the date in `install_source`, never from memory,
//! and no installer was run by a test. Eleven agents document `npm install -g` and IGRIS runs it after
//! a yes; thirteen document a script piped into a shell (most with a PowerShell line for native
//! Windows), which IGRIS shows and never runs. Qoder CLI has a documented reason instead of a
//! command (`no_install_reason`).
use super::{Group, InstallSource, Method, MethodKind, Tool, Verified};
use crate::tui::fix::INSTALL_HERDR_ARGV;

const DOCS_CLAUDE: &str = "https://docs.anthropic.com/en/docs/claude-code/overview";
const DOCS_CODEX: &str = "https://developers.openai.com/codex";
const DOCS_HERDR: &str = "https://herdr.dev";
const DOCS_HERMES: &str = "https://hermes-agent.nousresearch.com";
const DOCS_OPENCLAW: &str = "https://docs.openclaw.ai";
const DOCS_LLMFIT: &str = "https://github.com/AlexsJones/llmfit";

const DATE: &str = "2026-11-24";
/// The day the install pages below were read.
const READ_ON: &str = "2026-11-28";
pub const PING: &str = "Reply with the single word ok.";

/// An agent kind Herdr can start: builder and reviewer, nothing else known about it yet.
const fn agent(id: &'static str, name: &'static str) -> Tool {
    Tool {
        id,
        name,
        groups: &[Group::Builder, Group::Reviewer],
        install: None,
        install_line: None,
        install_line_windows: None,
        install_source: None,
        install_needs_admin: false,
        no_install_reason: None,
        check: None,
        methods: &[],
        docs: "",
        connects: "",
        selectable: true,
        verified: None,
    }
}

/// A tool that is listed by name only: no commands, no link, not selectable.
const fn listed(id: &'static str, name: &'static str, groups: &'static [Group]) -> Tool {
    Tool {
        selectable: false,
        groups,
        ..agent(id, name)
    }
}

const fn existing(hint: &'static str) -> Method {
    Method {
        id: "existing",
        label: "Existing login",
        hint,
        kind: MethodKind::Existing,
        login: None,
        env: None,
        key_stdin: None,
        docs: "",
    }
}

pub static TOOLS: &[Tool] = &[
    // Workspace manager.
    Tool {
        groups: &[Group::Workspace],
        install: Some(INSTALL_HERDR_ARGV),
        install_source: Some(InstallSource {
            url: DOCS_HERDR,
            read_on: DATE,
        }),
        check: Some(&["herdr", "--version"]),
        docs: DOCS_HERDR,
        connects: "one install command, no login",
        verified: Some(Verified {
            with: "herdr --help; the documented installer (herdr.dev answered 200 on 2026-11-23, not run on Windows)",
            version: "0.9.1",
            date: DATE,
        }),
        ..agent("herdr", "Herdr")
    },
    listed("orca", "Orca", &[Group::Workspace]),
    // Agents: the 24 kinds Herdr can start, in `config::KINDS` order.
    // Pi documents a script and `npm install -g` (Node 22.19 or later); `--ignore-scripts` is the
    // vendor's own flag. The package is the Earendil one (the old @mariozechner name is deprecated).
    Tool {
        install: Some(&[
            "npm",
            "install",
            "-g",
            "--ignore-scripts",
            "@earendil-works/pi-coding-agent",
        ]),
        install_source: Some(InstallSource {
            url: "https://docs.pi.dev/latest/quickstart.md",
            read_on: READ_ON,
        }),
        ..agent("pi", "Pi")
    },
    Tool {
        check: Some(&["claude", "-p", PING, "--no-session-persistence"]),
        methods: &[
            existing("detected on this machine, nothing to do"),
            Method {
                id: "login",
                label: "Log in",
                hint: "runs `claude auth login` here, then checks",
                kind: MethodKind::Login,
                login: Some(&["claude", "auth", "login"]),
                env: None,
                key_stdin: None,
                docs: DOCS_CLAUDE,
            },
            Method {
                id: "setup-token",
                label: "Setup token",
                hint: "a long-lived token for a subscription, made by `claude setup-token`",
                kind: MethodKind::SetupToken,
                login: Some(&["claude", "setup-token"]),
                env: None,
                key_stdin: None,
                docs: DOCS_CLAUDE,
            },
            Method {
                id: "api-key",
                label: "API key",
                hint: "set ANTHROPIC_API_KEY in your shell, then re-check",
                kind: MethodKind::Key,
                login: None,
                env: Some("ANTHROPIC_API_KEY"),
                key_stdin: None,
                docs: DOCS_CLAUDE,
            },
        ],
        docs: DOCS_CLAUDE,
        connects: "subscription login or API key",
        verified: Some(Verified {
            with: "claude --help, claude auth --help, claude setup-token --help; one real `claude -p` call",
            version: "2.1.331",
            date: DATE,
        }),
        install_line: Some("curl -fsSL https://claude.ai/install.sh | bash"),
        install_line_windows: Some("irm https://claude.ai/install.ps1 | iex"),
        install_source: Some(InstallSource {
            url: "https://code.claude.com/docs/en/setup",
            read_on: READ_ON,
        }),
        ..agent("claude", "Claude Code")
    },
    Tool {
        check: Some(&[
            "codex",
            "exec",
            "--skip-git-repo-check",
            "--ephemeral",
            PING,
        ]),
        methods: &[
            existing("detected on this machine, nothing to do"),
            Method {
                id: "login",
                label: "Log in",
                hint: "runs `codex login` here (ChatGPT sign-in), then checks",
                kind: MethodKind::Login,
                login: Some(&["codex", "login"]),
                env: None,
                key_stdin: None,
                docs: DOCS_CODEX,
            },
            Method {
                id: "api-key",
                label: "API key",
                hint: "Codex stores the key itself: paste it here, or set OPENAI_API_KEY",
                kind: MethodKind::Key,
                login: None,
                env: Some("OPENAI_API_KEY"),
                key_stdin: Some(&["codex", "login", "--with-api-key"]),
                docs: DOCS_CODEX,
            },
        ],
        docs: DOCS_CODEX,
        connects: "ChatGPT login or API key",
        verified: Some(Verified {
            with: "codex login --help, codex exec --help; a logged-out `codex exec` run",
            version: "0.171.0",
            date: DATE,
        }),
        install: Some(&["npm", "install", "-g", "@openai/codex"]),
        install_source: Some(InstallSource {
            url: "https://github.com/openai/codex",
            read_on: READ_ON,
        }),
        ..agent("codex", "Codex CLI")
    },
    Tool {
        install: Some(&["npm", "install", "-g", "@google/gemini-cli"]),
        install_source: Some(InstallSource {
            url: "https://geminicli.com/docs/get-started/installation/",
            read_on: READ_ON,
        }),
        ..agent("gemini", "Gemini CLI")
    },
    // Cursor's installer makes `agent` and `cursor-agent` (read from the script on 2026-11-28);
    // Herdr's `cursor` kind starts `cursor-agent` and detection looks for it too (`executable`).
    // The script deletes any other `~/.local/bin/agent` or `cursor-agent`, which the user sees in
    // the line they copy, so it is never run here.
    Tool {
        install_line: Some("curl https://cursor.com/install -fsS | bash"),
        install_line_windows: Some("irm 'https://cursor.com/install?win32=true' | iex"),
        install_source: Some(InstallSource {
            url: "https://cursor.com/docs/cli/installation",
            read_on: READ_ON,
        }),
        ..agent("cursor", "Cursor CLI")
    },
    Tool {
        install_line: Some("curl -fsSL https://cli.devin.ai/install.sh | bash"),
        install_line_windows: Some("irm https://static.devin.ai/cli/setup.ps1 | iex"),
        install_source: Some(InstallSource {
            url: "https://docs.devin.ai/cli.md",
            read_on: READ_ON,
        }),
        ..agent("devin", "Devin CLI")
    },
    Tool {
        install_line: Some("curl -fsSL https://antigravity.google/cli/install.sh | bash"),
        install_line_windows: Some("irm https://antigravity.google/cli/install.ps1 | iex"),
        install_source: Some(InstallSource {
            url: "https://antigravity.google/download",
            read_on: READ_ON,
        }),
        ..agent("agy", "Antigravity CLI")
    },
    Tool {
        install: Some(&["npm", "install", "-g", "cline"]),
        install_source: Some(InstallSource {
            url: "https://docs.cline.bot/usage/cli-overview.md",
            read_on: READ_ON,
        }),
        ..agent("cline", "Cline")
    },
    Tool {
        install_line: Some("curl -fsSL https://omp.sh/install | sh"),
        install_line_windows: Some("irm https://omp.sh/install.ps1 | iex"),
        install_source: Some(InstallSource {
            url: "https://github.com/can1357/oh-my-pi",
            read_on: READ_ON,
        }),
        ..agent("omp", "Oh My Pi")
    },
    // Node 22.19 or later, from the vendor's page.
    Tool {
        install: Some(&["npm", "install", "-g", "mastracode"]),
        install_source: Some(InstallSource {
            url: "https://code.mastra.ai/",
            read_on: READ_ON,
        }),
        ..agent("mastracode", "MastraCode")
    },
    // opencode.ai/docs now shows OpenCode 2 (`@opencode/cli`); this is the 1.x script that
    // opencode.ai/install prints and that was run and proven with Herdr on 2026-11-28.
    Tool {
        install_line: Some("curl -fsSL https://opencode.ai/install | bash"),
        install_source: Some(InstallSource {
            url: "https://opencode.ai/install",
            read_on: READ_ON,
        }),
        ..agent("opencode", "OpenCode")
    },
    Tool {
        install: Some(&["npm", "install", "-g", "@github/copilot"]),
        install_source: Some(InstallSource {
            url: "https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli",
            read_on: READ_ON,
        }),
        ..agent("copilot", "GitHub Copilot CLI")
    },
    // Kimi Code documents a script and `npm install -g` (Node 22.19 or later); npm is the one IGRIS
    // can run after a yes.
    Tool {
        install: Some(&["npm", "install", "-g", "@moonshot-ai/kimi-code"]),
        install_source: Some(InstallSource {
            url: "https://moonshotai.github.io/kimi-code/en/guides/getting-started",
            read_on: READ_ON,
        }),
        ..agent("kimi", "Kimi Code CLI")
    },
    // One script for every platform; its docs list Windows 11 as supported but give no PowerShell line.
    Tool {
        install_line: Some("curl -fsSL https://cli.kiro.dev/install | bash"),
        install_source: Some(InstallSource {
            url: "https://kiro.dev/docs/getting-started/installation/",
            read_on: READ_ON,
        }),
        ..agent("kiro", "Kiro CLI")
    },
    // Droid also documents `npm install -g droid`; a package name that short is left out on purpose.
    Tool {
        install_line: Some("curl -fsSL https://app.factory.ai/cli | sh"),
        install_line_windows: Some("irm https://app.factory.ai/cli/windows | iex"),
        install_source: Some(InstallSource {
            url: "https://docs.factory.com/llms-full.txt",
            read_on: READ_ON,
        }),
        ..agent("droid", "Droid")
    },
    // Amp documents macOS, Linux and Windows through WSL; no native Windows line.
    Tool {
        install_line: Some("curl -fsSL https://ampcode.com/install.sh | bash"),
        install_source: Some(InstallSource {
            url: "https://ampcode.com/install",
            read_on: READ_ON,
        }),
        ..agent("amp", "Amp")
    },
    // xAI's own name for it is "Grok Build" (docs.x.ai/build); the program is `grok`.
    Tool {
        install_line: Some("curl -fsSL https://x.ai/cli/install.sh | bash"),
        install_line_windows: Some("irm https://x.ai/cli/install.ps1 | iex"),
        install_source: Some(InstallSource {
            url: "https://docs.x.ai/build/overview",
            read_on: READ_ON,
        }),
        ..agent("grok", "Grok Build")
    },
    // Hermes is both an agent kind and an assistant.
    Tool {
        groups: &[Group::Builder, Group::Reviewer, Group::Assistant],
        check: Some(&["hermes", "status"]),
        methods: &[
            existing("already set up on this machine"),
            Method {
                id: "setup",
                label: "Set up",
                hint: "runs Hermes's own setup wizard here, then checks",
                kind: MethodKind::Login,
                login: Some(&["hermes", "setup"]),
                env: None,
                key_stdin: None,
                docs: DOCS_HERMES,
            },
        ],
        docs: DOCS_HERMES,
        connects: "its own setup wizard, then a chat app",
        install_line: Some("curl -fsSL https://hermes-agent.nousresearch.com/install.sh | bash"),
        install_line_windows: Some("iex (irm https://hermes-agent.nousresearch.com/install.ps1)"),
        install_source: Some(InstallSource {
            url: "https://hermes-agent.nousresearch.com/docs/getting-started/installation",
            read_on: READ_ON,
        }),
        verified: Some(Verified {
            with: "hermes --help, hermes status (exit 0 and read-only); `hermes doctor` exits 1 for an optional missing key, so it is not the check",
            version: "0.23.3",
            date: DATE,
        }),
        ..agent("hermes", "Hermes Agent")
    },
    Tool {
        install: Some(&["npm", "install", "-g", "@kilocode/cli"]),
        install_source: Some(InstallSource {
            url: "https://kilo.ai/docs/code-with-ai/platforms/cli",
            read_on: READ_ON,
        }),
        ..agent("kilo", "Kilo Code CLI")
    },
    // The vendor's script downloads the `qodercli` program and runs its own `install` step, which
    // decides the names put on PATH; its docs then say to run `qoder`. Herdr's `qodercli` kind
    // starts `qodercli`. Nobody has shown the installed name matches, and the npm package is
    // marked "Not Recommended for New Installations", so no command is offered (read 2026-11-28).
    Tool {
        no_install_reason: Some(
            "the vendor's installer decides the program name itself (its docs say `qoder`, Herdr starts `qodercli`): install it from the vendor's page and press r",
        ),
        docs: "https://docs.qoder.com/cli/installation",
        ..agent("qodercli", "Qoder CLI")
    },
    Tool {
        install: Some(&["npm", "install", "-g", "@qwen-code/qwen-code@latest"]),
        install_source: Some(InstallSource {
            url: "https://qwenlm.github.io/qwen-code-docs/en/users/quickstart/",
            read_on: READ_ON,
        }),
        ..agent("qwen", "Qwen Code")
    },
    Tool {
        install: Some(&["npm", "install", "-g", "@letta-ai/letta-code"]),
        install_source: Some(InstallSource {
            url: "https://docs.letta.com/platform/cli",
            read_on: READ_ON,
        }),
        ..agent("letta", "Letta Code")
    },
    Tool {
        install_line: Some("curl -fsSL https://maki.sh/install.sh | sh"),
        install_line_windows: Some("irm https://maki.sh/install.ps1 | iex"),
        install_source: Some(InstallSource {
            url: "https://maki.sh/",
            read_on: READ_ON,
        }),
        ..agent("maki", "Maki")
    },
    Tool {
        install_line: Some("curl -fsSL https://dev.meta.ai/install.sh | bash"),
        install_line_windows: Some("irm https://dev.meta.ai/install.ps1 | iex"),
        install_source: Some(InstallSource {
            url: "https://dev.meta.ai/docs/muse-code/",
            read_on: READ_ON,
        }),
        ..agent("muse", "Muse Code")
    },
    // Decision layer: `rules` is built in; Laya runs here, Jev is hosted.
    Tool {
        groups: &[Group::Decision],
        connects: "built in, always ready",
        ..agent("rules", "Rules")
    },
    Tool {
        methods: &[Method {
            id: "api-key",
            label: "API key",
            hint: "set TYPESAFE_API_KEY in your shell",
            kind: MethodKind::Key,
            login: None,
            env: Some("TYPESAFE_API_KEY"),
            key_stdin: None,
            docs: "",
        }],
        selectable: true,
        connects: "hosted: sends your task text to api.typesafe.ai",
        ..listed("jev", "Jev", &[Group::Decision])
    },
    // Laya has no installer of its own that fits IGRIS (default pip pulls CUDA PyTorch on Linux and
    // the weights download only when online), so the line is IGRIS's own script: it makes a venv
    // under the IGRIS folder, installs CPU PyTorch and a pinned Laya, and fetches the weights.
    Tool {
        install_line: Some(
            "curl -fsSL https://raw.githubusercontent.com/JlassiRafet/IGris/main/scripts/install-laya.sh | sh",
        ),
        install_source: Some(InstallSource {
            url: "https://pypi.org/project/laya/",
            read_on: "2026-11-30",
        }),
        selectable: true,
        connects: "on this machine, CPU only, about 15 s a task, 1.8 GB",
        ..listed("laya", "Laya", &[Group::Decision])
    },
    // Assistants: Hermes is above; OpenClaw has a verified handoff; the rest are listed by name.
    Tool {
        methods: &[
            existing("already set up on this machine"),
            Method {
                id: "onboard",
                label: "Set up",
                hint: "runs OpenClaw's own onboarding here, then checks",
                kind: MethodKind::Login,
                login: Some(&["openclaw", "onboard"]),
                env: None,
                key_stdin: None,
                docs: DOCS_OPENCLAW,
            },
        ],
        docs: DOCS_OPENCLAW,
        connects: "its own onboarding, then a chat app",
        selectable: true,
        verified: Some(Verified {
            with: "`openclaw onboard` driven through its wizard in a sandbox; `openclaw agent exec` called igris run in 5 of 5 runs with the AGENTS.md lines (spike #87)",
            version: "2026.11.13",
            date: DATE,
        }),
        ..listed("openclaw", "OpenClaw", &[Group::Assistant])
    },
    listed("zeroclaw", "ZeroClaw", &[Group::Assistant]),
    listed("nanoclaw", "NanoClaw", &[Group::Assistant]),
    listed("ironclaw", "IronClaw", &[Group::Assistant]),
    // The external hardware-fit tool: in no group, used by the fit adapter.
    Tool {
        groups: &[],
        check: Some(&["llmfit", "--version"]),
        docs: DOCS_LLMFIT,
        connects: "optional, for local-model fit",
        verified: Some(Verified {
            with: "llmfit --version, llmfit info --json; the release checksum",
            version: "1.1.21",
            date: DATE,
        }),
        ..agent("llmfit", "llmfit")
    },
];
