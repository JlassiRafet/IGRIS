<p align="center"><img src="preview/wordmark.png" alt="IGRIS" width="440"></p>

<p align="center"><b>Build · Review · Verify</b><br>AI coding agents on your own machine.</p>

<p align="center"><img src="preview/igris.gif" alt="IGRIS in use: the scan, the check list, the check command typed in, the config as a diff, then every check passing"></p>

IGRIS sets up a small team of AI coding tools on your own machine and keeps them honest. One agent builds, another reviews, and a test command you choose decides when the work is done. Anything risky waits for your yes.

You run it from a terminal, with the keyboard, the mouse, or both. It checks what you already have, helps you fix what is missing, writes one small config file, and tests that the whole pipeline works before it touches your code.

## Get started

1. **Install IGRIS** (no Rust needed, no administrator rights; it checks the download's SHA-256 before it installs).

   macOS and Linux:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/JlassiRafet/IGRIS/main/scripts/install.sh | IGRIS_VERSION=v0.1.0 sh
   ```

   Windows (PowerShell):

   ```powershell
   $env:IGRIS_VERSION = "v0.1.0"; irm https://raw.githubusercontent.com/JlassiRafet/IGRIS/main/scripts/install.ps1 | iex
   ```

2. **Open a terminal in a git repository.**
3. **Start it:**

   ```sh
   igris
   ```

`IGRIS_VERSION` picks a tag; without it the scripts install the latest stable release. The Linux download is built on Ubuntu 22.04, so it needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later); on an older system, build it. With Rust installed you can build it instead: `cargo install --git https://github.com/JlassiRafet/IGRIS igris`.

## Setting up

Run `igris` in your repository. It asks one question at a time and keeps each answer as one line above the next question. `Enter` answers, the arrow keys choose, `←` goes back, `r` scans again, `q` quits; a click does the same as the matching key.

1. **Workspace**: [Herdr](https://herdr.dev) runs each agent in its own pane. IGRIS offers its documented install if it is missing.
2. **Assistant**: Hermes Agent, OpenClaw or Terminal only. A chat assistant takes your requests from a chat app; Terminal only means you start tasks with `igris run`.
3. **Builder** and 4. **Reviewer**: the agents you have, ready ones first. One agent can do both; the review then runs in a new session. A missing agent opens its install question, a logged-out one its login and a live check.
5. **Decision**: what decides how risky a task is. Rules (built in, the default), Laya (a small model on this machine, optional) or Jev (hosted: your task text leaves this machine, and its key comes from the `TYPESAFE_API_KEY` environment variable, which IGRIS never stores).
6. **Checks**: the command that proves a task is done, such as `cargo test`. IGRIS proposes one from the files it finds.
7. **Test tools**: one live check per chosen tool, with its time. (A check of an agent is a real, tiny model call.)
8. **Save**: the exact change to `igris.toml` as a diff. Nothing is written before your yes.
9. **Try it**: a small sample task through your own agents. You can skip it.

The last screen lists the commands to use next (`igris run`, `igris doctor`, `igris continue`) and, for a chat assistant, the two lines that make it hand code requests to IGRIS.

## The dashboard

`igris --home` opens the dashboard instead: six screens you can visit in any order. It is the place to change one tool later without going through every question again.

The rail on the left lists the steps; keys `1` to `6` jump to one, and the `Next` row under the panel names what to do now.

1. **Scan** finds what you already have in a second or two: your hardware, [Herdr](https://herdr.dev) (it runs each agent in its own pane), the coding agents on your `PATH` and whether they are logged in, the decision layer, Hermes and any local model servers. Each row says ready, needs a step, or optional.
2. **Tools** is where you choose: the workspace (Herdr), the builder, the reviewer, the decision layer and the assistant that takes your requests from chat. "Terminal only" is an answer: you then start tasks from the terminal. Press `Enter` on a tool that is missing to install it, `c` to connect it (a login, or an API key typed into a masked box that goes straight to the tool's own command), `f` to filter. IGRIS runs only the tool's own documented command, after you say yes, and stops it if you quit. On a small machine it suggests local models that fit, judged by [llmfit](https://github.com/AlexsJones/llmfit) when it is installed.
3. **Pipeline** sets the command that proves a task is done, such as `cargo test` or `npm test`. Every field validates as you type and explains itself underneath.
4. **Verify** runs one live check per chosen tool and shows how long each took. Review stays locked until they pass. The builder, the reviewer and Herdr cannot be skipped. (A check of an agent is a real, tiny model call.)
5. **Review** shows the exact change before anything is written.
6. **Test** runs the same checks as `igris doctor`, and can run a small sample task through your own agents.

![Scan screen: a list of tools with a status on each row](preview/check.png)

![Tools screen: the assistant group with Terminal only chosen](preview/tools.png)

![A framed input box asking for the check command](preview/pipeline.png)

![Verify screen: every chosen tool answered, with its time](preview/verify.png)

## Reviewing before anything is written

Step 5 shows the exact change to `igris.toml`, as a diff, before it writes. If the file already exists, the old one is kept as `igris.toml.bak`. You can write to the repository or to your user config.

![Review screen: the new igris.toml as a diff and an Apply button](preview/review.png)

## Testing it

Step 6 runs the same checks as `igris doctor` and can run a small sample task through your own agents, so you know the pipeline works before you give it real work. When the sample is green, a **Next steps** box lists the commands to use next (`igris run`, `igris doctor`, `igris continue`) and, if you chose Hermes Agent or Terminal only, how to add the chat skill.

![Test screen: every check is ready](preview/test.png)

## How a task runs

One task, start to finish. You ask in a chat app, or run `igris run` yourself. IGRIS answers four questions (which agent, how big, how risky, does it need your yes; the agent is the one in your config, and only the risk and the yes can change the run) and starts the builder in its own worktree. A different agent reviews the diff, then your check command runs in the shell. Exit code 0 and an approving review mean done; merging still waits for you. A task whose words look risky (a migration, `auth`, a token, SQL, a release) stops before any work and asks. A task started without `--approved` whose finished work touches a risky path (`.env` files, SQL, migrations, `auth`, `igris.toml`, `.github`) ends as `needs_approval` with the checks done, and `igris merge <id> --approved` is your yes. These are the defaults and the example config's lists. A config that sets `risky_words` or `risky_paths` keeps its own lists, so an existing config must add the new words and paths to get these checks.

![One task from start to finish: you, Hermes, IGRIS's decision, Claude Code building, Codex reviewing, your checks, then the report](preview/how-it-runs.gif)

The example is a rate-limiting task: Codex asks for one change, Claude Code makes it, the checks pass, and merging waits for you.

## Run a task

```sh
igris run --task "fix the failing cart test"
```

IGRIS answers its four questions, starts the builder in a Herdr pane in its own git worktree, has the reviewer read the diff, then runs your check command. The result is one JSON document, and the exit code says where it ended: `0` done, `3` not done (read `status`: `needs_approval`, `blocked` or `failed`), `1` the command itself could not run. When it is done, `igris merge <id>` merges it.

The first time an agent works in a new folder it asks you a question inside its Herdr pane, for example whether you trust the folder. IGRIS reports the task as `blocked`: answer in Herdr, then run `igris continue <id>`. For the folder-trust dialog of Claude Code or Codex you can let IGRIS answer it: `igris continue <id> --yes` presses the keys only when the screen is that exact dialog in this task's own worktree, and tells you what it saw otherwise. The agent's own trust list is not touched by IGRIS, and an update prompt or any other question is always yours to answer.

An agent in its default permission mode also asks before running shell commands, so a builder can stop at its first command (seen with Claude Code 2.1.332 in a new folder: "This command requires approval"). IGRIS reports that as `blocked` too and never answers it. It sets no permission mode for you: to change what the builder may do without asking, put the agent's own flags in `agents.builder_args` (for Claude Code, see `claude --help`), or answer in the pane.

## Chat with it

[Hermes](https://hermes-agent.nousresearch.com) can take your requests from a chat app such as Telegram and run them through IGRIS. Copy [`examples/hermes/igris/SKILL.md`](examples/hermes/igris/SKILL.md) to `~/.hermes/skills/igris/SKILL.md`. It tells Hermes how to call `igris run`, what the exit codes mean, and to ask you before anything risky or before a merge.

Hermes needs a model with a context window of at least 64,000 tokens that can call tools. To keep everything on your machine, use a local one with [Ollama](https://ollama.com):

```sh
ollama pull qwen3:4b-instruct-2507-q4_K_M
OLLAMA_CONTEXT_LENGTH=65536 OLLAMA_FLASH_ATTENTION=1 OLLAMA_KV_CACHE_TYPE=q4_0 ollama serve
hermes config set model.provider custom
hermes config set model.base_url http://127.0.0.1:11434/v1
hermes config set model.default qwen3:4b-instruct-2507-q4_K_M
```

We ran the whole chain this way on an 8-core laptop with 4 GB of GPU memory: Hermes started the task, IGRIS reported it blocked on a trust prompt, and after the answer in Herdr, Hermes continued it and merged it. A 4B model needs the exact command in the request (`run igris run --repo … --task "…"`); a 3B model answered chat but did not call tools. A larger model follows the skill more reliably.

[OpenClaw](https://docs.openclaw.ai) works the same way. Add the two lines in [`examples/openclaw/AGENTS.md`](examples/openclaw/AGENTS.md) to `AGENTS.md` in your OpenClaw workspace; IGRIS shows them at the end of setup and never writes into OpenClaw's files. Measured once, on version 2026.11.13 with one small hosted model (`gemini-3.5-flash-lite`) and a stand-in `igris` that only logged its calls: with the lines OpenClaw called `igris run` in 5 of 5 runs, without them in 0 of 5. A larger model and a full run through IGRIS were not tried.

## Headless

Every check has a command, for scripts and CI. Results are JSON on stdout, and the exit code says what happened.

| Command | What it does |
|---|---|
| `igris doctor` | Checks the config, Herdr, both agents and the repository. `--json` adds the machine report: hardware, local models, agents and their logins. |
| `igris run --task "…"` | Runs one task through build, review and your check command. Risky changes wait unless you pass `--approved`. |
| `igris status [id]` | Lists tasks, or shows one in full. |
| `igris continue` | Continues a task that was waiting for you in Herdr. `--yes` first answers a recorded folder-trust dialog. |
| `igris merge` | Merges an approved, green task into its base branch (fast-forward only), and only the commit that was reviewed and checked. A task that touches risky paths needs `--approved`. |

`igris --no-mouse` keeps your terminal's own text selection. `?` in the app shows every key and `q` quits. A font with Braille and block characters looks best; `IGRIS_NO_MOTION=1` stops the animation.

## What you bring

IGRIS does not resell or proxy any model. Each tool uses your own subscription or API key and keeps its own login.

## Contributing

Clone the repo, then run the same four checks CI runs: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo deny check`. [CONTRIBUTING.md](CONTRIBUTING.md) has the rest. The screenshots and GIFs above are rebuilt from the real app by `scripts/preview.py`.

## Privacy

IGRIS has no telemetry, no analytics and no network library in the build. It never stores a login or a key. It only runs fixed commands: a tool's own login, and the documented Herdr installer after you say yes. Your code and your tasks stay on your machine, apart from what your own agents send to their own providers, and one exception you choose: with Jev as the decision backend, IGRIS itself sends the task text to `api.typesafe.ai` (any code you paste into the task goes with it), and the setup screen says so.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
