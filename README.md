<p align="center"><img src="preview/wordmark.png" alt="IGRIS" width="440"></p>

<p align="center"><b>The multi-agent orchestrator for your terminal.</b><br>Ask, decide, build, review, check, report: one pipeline, on your own machine.</p>

<p align="center">
  <a href="https://github.com/JlassiRafet/IGRIS/releases"><img alt="Release" src="https://img.shields.io/github/v/release/JlassiRafet/IGRIS?include_prereleases&color=7c5cff"></a>
  <a href="https://github.com/JlassiRafet/IGRIS/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/JlassiRafet/IGRIS/ci.yml?branch=main&label=CI"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue"></a>
  <img alt="Platforms: Linux, macOS, Windows" src="https://img.shields.io/badge/platforms-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-lightgrey">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#set-it-up">Set up</a> ·
  <a href="#how-a-task-runs">How a task runs</a> ·
  <a href="#chat-assistants">Chat</a> ·
  <a href="#commands">Commands</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="#contributing">Contributing</a>
</p>

<p align="center"><img src="preview/igris.gif" alt="IGRIS setup: the agents, the decision layer, the check command, the config as a diff, then done"></p>

IGRIS runs a small team of AI coding tools and keeps them honest. You give it a task. One agent builds it in its own git worktree, a different agent reviews the diff, and a command you choose (`cargo test`, `npm test`, anything) decides whether the work is done. Anything risky waits for your yes, and nothing merges without it.

- **One pipeline:** ask, decide, build, review, check, report.
- **One agent is enough:** it reviews its own work in a fresh session. Two different agents are better.
- **Your own subscriptions:** IGRIS does not resell or proxy any model; each tool keeps its own login.
- **Send tasks from any device:** connect a chat assistant and ask from your phone, tablet or another computer while the work runs on your machine.
- **One command installs it, nine questions set it up.**

## Why IGRIS

| Feature | What it means |
|---|---|
| **Two agents, not one** | The builder never reviews its own work. Pick any pair, for example Claude Code builds and Codex reviews. |
| **Your tests have the last word** | Done means an approving review and exit code 0 from your own check command. |
| **Risky work stops and asks** | A migration, `auth`, a token, SQL, a release, or a change to `.env`, `.github` or `igris.toml` waits for your approval before anything merges. |
| **Reviewed commit is the merged commit** | `igris merge` lands only the commit that was reviewed and checked, fast-forward only. |
| **Local and private** | No telemetry, no analytics, no network library in the build. It only runs fixed commands. |
| **Guided setup** | One question at a time, the exact change to `igris.toml` shown as a diff before it is written, and a live check of every tool you chose. |

## Install

No Rust and no administrator rights needed. The installer checks the download's SHA-256 before it installs.

**macOS and Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/JlassiRafet/IGRIS/main/scripts/install.sh | sh
```

**Windows (PowerShell)**

```powershell
irm https://raw.githubusercontent.com/JlassiRafet/IGRIS/main/scripts/install.ps1 | iex
```

**From source** (needs Rust)

```sh
cargo install --git https://github.com/JlassiRafet/IGRIS igris
```

Set `IGRIS_VERSION` (for example `v0.1.0`) to pick a tag. The Linux download is built on Ubuntu 22.04 and needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later); on an older system, build from source.

Then open a terminal in a git repository and run:

```sh
igris
```

## Set it up

`igris` asks one question at a time and keeps each answer as one line above the next. `Enter` answers, the arrow keys choose, `←` goes back, `r` scans again, `q` quits; a click does the same as the matching key.

<p align="center"><img src="preview/setup-agents.png" alt="Builder question: Claude Code and Codex CLI are ready, others are installed or not installed yet" width="780"></p>

1. **Workspace**: [Herdr](https://herdr.dev) runs each agent in its own pane. IGRIS offers its documented install if it is missing.
2. **Assistant**: Hermes Agent, OpenClaw, or Terminal only. A chat assistant takes requests from a chat app; Terminal only means you start tasks with `igris run`.
3. **Builder**: the agent that writes the code. The agents you have are listed, ready ones first. A missing agent opens its install question, a logged-out one its login and a live check.
4. **Reviewer**: the agent that reads the diff. It can be the same agent as the builder; the review then runs in a new session.
5. **Decision**: what decides how risky a task is. **Rules** (built in, the default), **Laya** (a small model on this machine, optional), or **Jev** (hosted: your task text leaves this machine, and its key comes from the `TYPESAFE_API_KEY` environment variable, which IGRIS never stores).
6. **Checks**: the command that proves a task is done. IGRIS proposes one from the files it finds.
7. **Test tools**: one live check per chosen tool, with its time. (A check of an agent is a real, tiny model call.)
8. **Save**: the exact change to `igris.toml` as a diff. Nothing is written before your yes; an existing file is kept as `igris.toml.bak`.
9. **Try it**: a small sample task through your own agents. You can skip it.

<p align="center"><img src="preview/setup-decision.png" alt="Decision question: Rules built in, Laya not installed, Jev needs an API key" width="49%"> <img src="preview/setup-save.png" alt="Save question: the new igris.toml as a diff" width="49%"></p>

The last screen lists the commands to use next. `igris --home` opens a dashboard for changing one tool later without going through every question again.

## How a task runs

```sh
igris run --task "fix the failing cart test"
```

IGRIS answers four questions (which agent, how big, how risky, does it need your yes), starts the builder in a Herdr pane in its own git worktree, has the reviewer read the diff, then runs your check command. The result is one JSON document, and the exit code says where it ended:

| Exit code | Meaning |
|---|---|
| `0` | Done: approved by the reviewer and the checks passed. `igris merge <id>` merges it. |
| `3` | Not done. Read `status`: `needs_approval`, `blocked` or `failed`. |
| `1` | The command itself could not run. |
| `2` | Wrong use. |

<p align="center"><img src="preview/how-it-runs.gif" alt="One task from start to finish: you, Hermes, IGRIS's decision, Claude Code building, Codex reviewing, your checks, then the report"></p>

The example is a rate-limiting task: Codex asks for one change, Claude Code makes it, the checks pass, and merging waits for you.

**Risk.** A task whose words look risky (a migration, `auth`, a token, SQL, a release) stops before any work and asks. A task started without `--approved` whose finished work touches a risky path (`.env` files, SQL, migrations, `auth`, `igris.toml`, `.github`) ends as `needs_approval` with the checks done, and `igris merge <id> --approved` is your yes. These are the defaults and the example config's lists. A config that sets `risky_words` or `risky_paths` keeps its own lists, so an existing config must add new words and paths to get these checks.

**Blocked.** The first time an agent works in a new folder it asks a question inside its Herdr pane, for example whether you trust the folder. IGRIS reports the task as `blocked`: answer in Herdr, then run `igris continue <id>`. For the folder-trust dialog of Claude Code or Codex, `igris continue <id> --yes` presses the keys only when the screen is that exact dialog in this task's own worktree, and says what it saw otherwise. An update prompt or any other question is always yours to answer.

An agent in its default permission mode also asks before running shell commands, so a builder can stop at its first command. IGRIS reports that as `blocked` too and never answers it. It sets no permission mode for you: to change what the builder may do without asking, put the agent's own flags in `agents.builder_args`, or answer in the pane.

## Chat assistants

[Hermes Agent](https://hermes-agent.nousresearch.com) or [OpenClaw](https://docs.openclaw.ai) can take your requests from a chat app such as Telegram and run them through IGRIS. The end of setup shows what to add.

- **Hermes:** copy [`examples/hermes/igris/SKILL.md`](examples/hermes/igris/SKILL.md) to `~/.hermes/skills/igris/SKILL.md`. It tells Hermes how to call `igris run`, what the exit codes mean, and that a merge, `continue --yes` or `--approved` each need your own yes first.
- **OpenClaw:** add the two lines in [`examples/openclaw/AGENTS.md`](examples/openclaw/AGENTS.md) to `AGENTS.md` in your OpenClaw workspace. IGRIS never writes into OpenClaw's files.

Hermes needs a model with a context window of at least 64,000 tokens that can call tools. A hosted model works; to keep everything on your machine, use a local one with [Ollama](https://ollama.com):

```sh
ollama pull qwen3:4b-instruct-2507-q4_K_M
OLLAMA_CONTEXT_LENGTH=65536 OLLAMA_FLASH_ATTENTION=1 OLLAMA_KV_CACHE_TYPE=q4_0 ollama serve
hermes config set model.provider custom
hermes config set model.base_url http://127.0.0.1:11434/v1
hermes config set model.default qwen3:4b-instruct-2507-q4_K_M
```

On an 8-core laptop with 4 GB of GPU memory this ran the whole chain: Hermes started the task, IGRIS reported it blocked on a trust prompt, and after the answer in Herdr Hermes continued it and merged it. A 4B model needs the exact command in the request; a 3B model answered chat but did not call tools. A larger model follows the skill more reliably. With OpenClaw 2026.11.13 and one small hosted model, the two lines made it call `igris run` in 5 of 5 runs, against 0 of 5 without them (measured once, with a stand-in `igris` that only logged its calls).

## Commands

Every check has a command, for scripts and CI. Results are JSON on stdout, and the exit code says what happened.

| Command | What it does |
|---|---|
| `igris` | The guided setup. |
| `igris doctor` | Checks the config, Herdr, both agents and the repository. `--json` adds the machine report. |
| `igris run --task "…"` | Runs one task through build, review and your check command. Risky changes wait unless you pass `--approved`. |
| `igris status [id]` | Lists tasks, or shows one in full. |
| `igris continue <id>` | Continues a task that was waiting for you in Herdr. `--yes` first answers a recorded folder-trust dialog. |
| `igris merge <id>` | Merges an approved, green task into its base branch (fast-forward only), and only the commit that was reviewed and checked. A task that touches risky paths needs `--approved`. |

`igris --no-mouse` keeps your terminal's own text selection. `?` in the app shows every key. A font with Braille and block characters looks best; `IGRIS_NO_MOTION=1` stops the animation.

## FAQ

**Which agents work?** Claude Code and Codex CLI are the tested pair. Pi, Oh My Pi, Muse Code, Gemini CLI, Cursor CLI and Devin CLI are detected and can be chosen; setup runs a live check before it relies on one.

**Does my code leave my machine?** Only as your own agents send it to their own providers. IGRIS itself has no network library. One exception you choose: with Jev as the decision backend, the task text goes to `api.typesafe.ai`, and the setup screen says so. Rules and Laya keep it local.

**Is it safe to let agents write code?** Each task runs in its own git worktree, review sees the committed diff, and only the reviewed commit can merge. On Linux and macOS, task reports and the decision log are readable by you alone. See [SECURITY.md](SECURITY.md).

**Can an assistant merge by itself?** Not if it follows the rules: the Hermes skill and the OpenClaw lines tell it to wait for your own yes before `igris merge`, `continue --yes` or `--approved`. That is an instruction, not a lock. For a risky task IGRIS refuses to run or merge until `--approved` is passed, but it cannot tell who passed the flag, so an assistant with terminal access could pass it itself. A green task that is not risky merges when anyone runs `igris merge <id>`. Read an assistant's first runs before you trust it.

**Something went wrong.** Run `igris doctor`, then open an issue with its output.

## Contributing

Issues and pull requests are welcome. Run the same checks CI runs: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo deny check`. [CONTRIBUTING.md](CONTRIBUTING.md) has the rest, and [CHANGELOG.md](CHANGELOG.md) lists what changed. The screenshots and GIFs above are rebuilt from the real app by `scripts/preview.py`.

Planned: patch releases (0.1.x) for the open issues. Remote approvals and agent monitoring away from your laptop are under consideration for 0.2.0.

## Support

IGRIS is free and open source. If it saves you time, you can [buy me a coffee](https://www.buymeacoffee.com/JoyBoy). It is never required.

## Security

Report a vulnerability privately: see [SECURITY.md](SECURITY.md). IGRIS never stores a login or a key, and it runs only fixed commands: a tool's own login, and the documented Herdr installer after you say yes.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
