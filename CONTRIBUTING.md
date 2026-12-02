# Contributing to IGRIS

Thanks for helping. A few rules keep the project easy to trust.

## Repository layout

| Path | What |
|---|---|
| `crates/igris-core` | The pipeline: orchestrator, decision layer, config, git helpers. |
| `crates/igris-detect` | What is installed on the machine: agents, logins, Herdr, local models. |
| `crates/igris` | The binary: the terminal app (`src/tui/`) and the commands (`run`, `status`, `continue`, `merge`, `doctor`). |
| `examples/` | The example `igris.toml` and the chat-assistant files (Hermes skill, OpenClaw lines). |
| `scripts/` | The installers, their tests, the end-to-end checks and `preview.py` (README media). |
| `preview/` | The README's images and GIFs, rebuilt by `scripts/preview.py`. |
| `assets/logo/` | The logo source and the few exports in use. |
| `site/` | The website (Astro) and the pipeline page it embeds. |
| `.github/` | CI, release and Pages workflows, issue and pull request templates. |

## Set up

- Rust: `rustup` installs the pinned toolchain from `rust-toolchain.toml` (1.99.1) on first build.
- Website (optional): Node 20+ in `site/`.

## Before you open a pull request

Run the same checks CI runs:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check
```

- The terminal app (`crates/igris/src/tui/`) is tested at three levels: pure state and key tests, render tests on ratatui's `TestBackend`, and `scripts/tui-e2e.sh`, which drives the real binary in a detached tmux session (`cargo build && scripts/tui-e2e.sh`; needs `tmux`).
- The README screenshots and GIFs in `preview/` come from the real app: after a UI change run `cargo build && scripts/preview.py` (needs `tmux`, `chromium` and Pillow; `--scrub FILE` hides facts about your machine) and commit the images.
- A bug fix starts with a test that fails without the fix.
- New dependencies are pinned to an exact version (`=x.y.z`) and must pass `cargo deny`.
- Never commit secrets, `.env` files, or personal paths.

## Branches and commits

- Branch: `<type>/<area>-<task>`, type one of `feat`, `fix`, `docs`, `chore`.
- Commit subject, one line, past tense: `<Action>: <what changed> (<metrics>). <key details>.`
- Pull requests are squash-merged once CI is green.

## License

By contributing you agree your work is licensed under Apache-2.0 (section 5 of the license). No CLA.

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).
