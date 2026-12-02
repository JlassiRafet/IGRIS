# Security policy

## Reporting a vulnerability

Please report it privately: open a security advisory at
<https://github.com/JlassiRafet/IGRIS/security/advisories/new>.
Do not open a public issue for a vulnerability.

Include what you found, how to reproduce it, and what an attacker could do with it. You will get a reply within 7 days.

## Scope

IGRIS runs on your machine and drives other tools. The parts most worth testing:

- anything that writes or reads credentials (an API key typed into IGRIS goes straight to the tool's own command and is not stored by IGRIS);
- the commands IGRIS runs on your behalf: install lines run only after a yes, and key presses sent only for a recorded dialog in the task's own worktree;
- the install scripts and the release assets.

IGRIS has no telemetry and runs no server. It talks to local model servers on 127.0.0.1 only to detect them. The one network call IGRIS makes itself is to the hosted decision model Jev, and only if you select it: it sends the task text to `api.typesafe.ai` through `curl`, with the key read from `TYPESAFE_API_KEY` and passed on stdin. Any code you paste into the task text is sent too.

The task reports and the decision log under `~/.igris` (or `IGRIS_HOME`) hold the task text and a tail of the agents' screens. Folders and files IGRIS creates there are readable by their owner only (0700 and 0600 on Unix). An install made by an earlier build keeps its older modes: run `chmod -R go-rwx ~/.igris` once (or the same on your `IGRIS_HOME` folder, if you set one).

## Verifying a download

`scripts/install.sh` and `install.ps1` check each archive against the release's `SHA256SUMS`. Releases tagged after this change also carry a GitHub build-provenance attestation. To check an archive came from this repository's release workflow (`--signer-workflow` rejects an archive attested by any other workflow):

```sh
gh attestation verify igris-<tag>-<target>.tar.gz --repo JlassiRafet/IGRIS --signer-workflow JlassiRafet/IGRIS/.github/workflows/release.yml
```

Supported versions: only the latest release, until 1.0.
