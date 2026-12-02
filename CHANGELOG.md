# Changelog

All notable changes are listed here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions: [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-01

The first release. IGRIS asks nine questions in the terminal, writes `igris.toml` after a yes, and runs one task through a builder agent, a reviewer agent and your check command, with a decision layer that says when a task needs your yes (rules by default; Laya or Jev can only raise the risk).

### Added
- Guided setup as the first screen: Workspace, Assistant, Builder, Reviewer, Decision, Checks, Test tools, Save, Try it. One question at a time, answered ones kept as one line, the exact `igris.toml` diff before anything is written. Keys and mouse clicks do the same. `igris --home` opens the dashboard instead.
- A decision layer with three backends: Rules (built in, the default), Laya (a small model on this machine, installed by `scripts/install-laya.sh`) and Jev (hosted; the task text leaves the machine, the key comes from `TYPESAFE_API_KEY` and is never stored). A fixed safety floor of risky paths and words stays in code; a decision model can only add to it.
- OpenClaw and Hermes Agent as chat assistants. The last screen shows the two lines that make an assistant hand code requests to IGRIS (`examples/openclaw/AGENTS.md`, the Hermes skill), with what was measured: Hermes 0 of 5 without them and 4 of 5 with, OpenClaw 0 of 5 and 5 of 5.
- Install commands for the agents in the catalog, read from each vendor's own page; IGRIS runs only the documented command, after your yes.
- The app wears the IGRIS character's violet palette on its own black in a truecolor terminal.
- Release archives get a GitHub build-provenance attestation, and SECURITY.md describes what exists (#116).

### Changed
- The terminal app starts only the `herdr` found on PATH. A `herdr.bin` in a repository's `igris.toml` is no longer run when you open that repository in the app (`igris run`, `doctor` and `merge` still read it).
- The call to action and the step names are plain words: Checks, Test tools, Save, Try it.
- The README is rebuilt: install per OS, a why table, a FAQ, and a GIF and screenshots recorded from the guided setup (#152).
- The README wordmark is drawn in the app's violet and the pipeline animation is recorded from the updated pipeline page (#154); the helm artwork in `assets/logo/` is gone: the website's logo and favicon are drawn from the wordmark (a block-letter `IGRIS` and a `G`), and a layout table in CONTRIBUTING.md names every folder.
- Risky work waits for your yes in code, not only in the docs. More default risky words (`migrat`, `oauth`, `token`, `password`, `credential`, `sql`, `schema`, `truncate`, `release`) and paths (`igris.toml`, `.github/**`) apply to new configs; a config that already lists its own words and paths keeps them. A task whose finished work touches a risky path ends as `needs_approval` (exit 3), and `igris merge <id> --approved` is your yes.
- A task is done only for one commit: the reviewer approves it, the checks pass on it, and `igris merge` lands that commit or nothing. Work a builder leaves uncommitted after a fix round fails the task instead of ending as done, a check fix is shown to the reviewer again, and a branch that moved after done is refused. Tasks finished by earlier builds record no commit and must be run again before they merge.

### Fixed
- The app started in a subfolder of a repository finds the repository's root, and a fresh config takes the branch the repository is on (the remote's default, else `main`, `master`, `trunk` or `develop`, else the current branch) instead of always `main`. The app's own `igris.toml.bak` copies no longer make the repository dirty for `run`, `doctor` and `merge`. `scripts/install.sh` replaces the binary through a private temporary file and removes it if the install fails. Setup messages say where to get `igris.example.toml` (#142).
- A sample task that passes removes its Herdr workspace; a failed or blocked one stays open to inspect (#145).
- The findings sent to the builder no longer hold the reviewer agent's own screen (tip line, "Worked for" line, prompt box, footer) (#144).
- The task reports and the decision log under `~/.igris` are created readable by their owner only (0700 and 0600 on Unix). An earlier install keeps its modes: run `chmod -R go-rwx ~/.igris` once (#149).
- A second audit of the safety gates (#151): the app's sample task no longer passes the repository's `agents` arguments (`--settings`, `--mcp-config`) to the agents, so a cloned repository cannot start code through the app (a user who needs a permission flag may see the sample stop as `blocked`); `igris merge` reads the config before it merges and refuses a commit other than the one that was reviewed; changes hidden from `git status` (`showUntrackedFiles=no`, and a content change, deletion, link swap or executable-bit change on a `--skip-worktree` or `--assume-unchanged` file) count as uncommitted, while a sparse checkout's absent files do not; risky paths match whatever the case, non-ASCII letters included; a tag named like the branch no longer breaks the branch name.
- The Hermes skill names what the assistant must never do on its own: merge, `--yes`, `--approved`, a retry after a failure and any key press in a Herdr pane (#143).

### Known limits
- Live-proven on Linux x86_64 only. macOS and Windows build and pass the tests in CI; the install and Herdr key presses there are not proven.
- A fresh Claude Code profile on one account started in auto mode and ran a shell command and a git commit without asking; other accounts or versions may stop at the first command, which IGRIS then reports as `blocked`.
- Jev was called live with 12 invented tasks: no errors, 180 to 440 ms each. All 8 risky tasks asked for your yes and 1 of 4 harmless tasks asked too (a model only raises the risk, so it fails closed). The sample is small and its wording was not tuned. Laya takes about 20 s on its first call on CPU.
- OpenClaw was measured once, with one small hosted model and a stand-in `igris`; a larger model and a full run were not tried. IGRIS has no live check for OpenClaw.
- `continue --yes` presses keys only for Claude Code 2.1.332 and the recorded Codex dialog; the Codex run was never done end to end.
- The Linux release needs glibc 2.35 or newer.
- The check for work hidden from `git status` compares a symlink's target as text: two different non-UTF-8 targets on an `--assume-unchanged` link read as equal.
- A task category (feature, bug fix, read-only) is not decided yet; only risk and the need for your yes are (planned for 0.1.1).
- A reviewer that cannot review (a usage limit, a missing folder) is read as a request for changes and spends fix rounds (#146). A new worktree makes Claude Code and Codex ask to trust the folder, so a task stops as `blocked` until you answer it in Herdr (#147).
- A chat assistant decides for itself when to ask. In a real Hermes run without the skill's rules it merged a task into `main` unasked; with them it asked before merging, but it pressed one key in a pane. Read an assistant's first runs before you trust it.

## [0.1.0-rc3] - 2026-11-27

Small fixes found while running the chain for real. Pre-release: `continue --yes` was proven live on Claude Code 2.1.332 only; the Codex dialog entry rests on a screen captured on 2026-11-27 (Codex 0.171.0) and was not run end to end, and Windows, macOS and other agents were not probed. 493 tests.

### Added
- `igris continue <id> --yes` answers the folder-trust dialog of a blocked task, then continues. It presses keys only when the agent is Claude Code (2.1.332) or Codex (0.171.0), the screen shows that exact dialog, and the pane is in the task's own worktree; an update prompt, an unknown screen or another agent is reported with what is on screen and nothing is pressed. A blocked report that shows such a dialog now says what is asked (for Codex in a worktree: the repository root) and prints the `--yes` command (#84).
- The task report has a `reviewed_by` field: the reviewer's agent, with "(same agent, new session)" when the builder and the reviewer are the same agent. The check command stays the final judge (#85).

### Fixed
- A task that fails with "the builder left uncommitted changes" now names the files (up to ten, then `and N more`), and so does the one reminder sent to the builder, which also offers `.gitignore` for generated files. A check that leaves `__pycache__/` no longer fails without saying why.
- A blocked report names the agent that is waiting (from Herdr, else the configured one) and quotes the last lines of its screen, cleaned of escape sequences. It no longer says "Claude Code" for a Codex update prompt, and it says the answer is a key press in the Herdr pane (#82).
- The hints in `igris doctor` and the blocked report no longer promise that trusting a parent folder covers new worktrees: that was never verified.
- The next-step line of a blocked or risky task repeats the `--config` file the run was given, quoted for the shell, so the printed command runs as it stands (#83).

## [0.1.0-rc2] - 2026-11-25

The guided setup: six steps from a scan to a tested pipeline. Pre-release: it has passed CI and a scripted walk with fake agents, not yet a live run with real accounts.

### Added
- A guided setup in six steps: Scan, Tools, Pipeline, Verify, Review, Test (keys `1` to `6`). Tools lists the workspace, builder, reviewer, decision layer and assistant, with the install and connect methods each tool documents (a login, or an API key typed into a masked box that goes to the tool's own command by stdin, never argv or disk). Installs and model pulls run in the background with a timeout and a clean tail, and quitting or closing the terminal stops them.
- Local-model suggestions that fit the machine, judged by `llmfit` when it is installed (IGRIS's own list; no command is built from llmfit's output).
- Verify runs one live check per chosen tool and shows its time. Review stays locked until the chosen tools pass; the builder, reviewer and Herdr cannot be skipped.
- A **Next steps** box on the Test screen after a green sample run, and a tmux test that walks all six steps with fake agents (`scripts/tui-e2e.sh`).
- `preview/tools.png` and `preview/verify.png`; the other screenshots and the GIF are rebuilt for the six steps.

### Changed
- The Check screen is titled Scan. Pipeline no longer lists the builder and the reviewer (Tools chooses them) but still validates them.
- The assistant is a required answer; "CLI only" is one of them. The README's "Chat with it" section is no longer marked optional.

### Fixed
- A background job (install, pull, check) no longer outlives a closed terminal.

## [0.1.0-rc1] - 2026-11-23

The first pre-release: the terminal app, the orchestrator and `igris doctor`, with installers for Linux, macOS and Windows.

### Removed
- The web setup app (`igris setup`, its 127.0.0.1 server and pages). It never shipped in a release. A terminal app replaces it (see Added).

### Changed
- The README follows the torlink layout: the wordmark logo, a GIF of IGRIS in use, one section per screen with a screenshot, and a GIF of a task through the pipeline, all in `preview/` and rebuilt from the real app by `scripts/preview.py`.
- The GitHub Pages site is frozen until it is ready: Pages is off, the deploy workflow runs only by hand, and the crate homepage is the repository. The site source stays in `site/`.
- The top band says what IGRIS does and where it runs in a few words: `Build · Review · Verify` and `Runs on your machine`. The version is no longer in the band; `igris --version` has it.
- The pipeline page (`/pipeline/`) is redesigned and keeps its terminal look, top to bottom: You and Hermes (optional), then an IGRIS group holding the decision (agent, tier, risk, needs_approval) and the three Herdr panes (Claude Code builds, Codex reviews, your shell checks), then the report. Fixed-size boxes, no window frame, the real Claude Code, Codex, Hermes, Jev (TypeSafe AI), Telegram and MiniMax logos in one solid colour each, a soft glow in each tool's own colour while it works, and a tail of pixels carrying the task along the wires. Four example tasks follow the real rules (exit 3 for a risky task, 2 review rounds, 2 fix rounds). With reduced motion it shows one finished task. No hover boxes.
- The terminal app has a new look: the wordmark with a moving sheen while the first scan runs, then a step rail (or a strip in a narrow window), framed panels, aligned status columns that never clip, a detail strip, a framed input box, progress bars, hover highlight and a `Next` row above calm key hints. `IGRIS_NO_MOTION=1` stops the animation.
- The Pages Home is rebuilt in the style of the owner's reference: a white grid page, a big bold headline, numbered sections and a floating Index pill with the scroll percentage. The pipeline animation moves to `/pipeline/`. The docs take the same red and fonts. Fonts are self-hosted (Inter, JetBrains Mono); the site loads nothing from outside.
- `igris merge` names the files that block removing the worktree and says what to do. `scripts/smoke.sh` takes `SMOKE_AGENTS` to pick agents and models.

### Fixed
- `igris` now ends when its terminal is closed (SIGHUP). Before, it kept running at about 45% CPU on a dead terminal, and `scripts/tui-e2e.sh` checks it.

### Added
- `examples/hermes/igris/SKILL.md`: a Hermes skill that tells Hermes how to run a task through IGRIS (`igris run`), what the exit codes mean, and to ask you before `--approved` and before `igris merge`.
- `igris` with no arguments opens a terminal app (keyboard and mouse): Check what this machine has and fix gaps (a tool's own login, the documented Herdr install after a yes), edit `igris.toml` in a Pipeline form with live validation, Review the exact change and Apply it (the old file is kept as `.bak`), then Test with the doctor's checks and an optional sample task. Without a terminal it prints the usage and exits 2.
- The IGRIS logo set in `assets/logo/`: smooth SVGs (original colours, full colour for dark and light backgrounds, one colour, avatar), PNG exports, a favicon, and a script that rebuilds them from the original artwork. The app and the site now use the logo as their tab icon.
- `igris doctor --json`: one JSON document with the machine (CPU, RAM, GPU, disk), Herdr, the 24 agent kinds and their login state, Hermes, Laya, whether a Jev key is set, and local model servers. New `igris-detect` crate. Secrets, emails and account names never appear in it.
- The orchestrator (`igris-core`): a Herdr wrapper, `igris.toml` loader, rules-based decisions with an append-only decision log, and the build, review and check loop with saved state and resume.
- Commands: `igris doctor`, `igris run`, `igris continue`, `igris status`, `igris merge` (JSON on stdout, exit codes 0/1/2/3).
- `scripts/smoke.sh`: an end-to-end check with real agents on a throwaway repo.
- Rust workspace with the `igris` binary (`--version`, `--help`).
- License, community files, CI (format, lint, tests, dependency policy, secret scan).
- Website with the pipeline demo as its Home page.
