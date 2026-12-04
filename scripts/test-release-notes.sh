#!/bin/sh
# Tests for release-notes.sh with a fixture CHANGELOG and fixture archives: no network.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail() { echo "FAIL: $1" >&2; exit 1; }

mkdir -p "$tmp/dist"
for f in linux-x64.tar.gz linux-arm64.tar.gz macos.tar.gz windows-x64.zip; do : > "$tmp/dist/igris-1.2.3-$f"; done
: > "$tmp/dist/SHA256SUMS"
cat > "$tmp/CHANGELOG.md" <<'EOT'
# Changelog

## [Unreleased]

### Fixed
- not released yet

## [1.2.3] - 2026-01-01

A small release: two fixes and one limit.

### Added
- the added thing

### Fixed
- the fixed thing

### Known limits
- the first limit
- the second limit

## [1.2.2] - 2025-12-01

An older release.

### Fixed
- the old fix

### Known limits
- the old limit
EOT

run() { sh "$here/release-notes.sh" "$@"; }

# 1. A full page: summary first, the four parts, only this version, limits apart from the news.
run 1.2.3 "$tmp/dist" "$tmp/CHANGELOG.md" > "$tmp/out" || fail "a complete release was refused: $(cat "$tmp/out")"
[ "$(head -n 1 "$tmp/out")" = "A small release: two fixes and one limit." ] || fail "the summary is not first: $(head -n 1 "$tmp/out")"
for part in "## What's new" "## What's in it" "## Known limits" "## Verify"; do
  grep -qF "$part" "$tmp/out" || fail "missing part: $part"
done
grep -qF -- "- the added thing" "$tmp/out" || fail "the added entry is missing"
grep -qF -- "- the fixed thing" "$tmp/out" || fail "the fixed entry is missing"
grep -qF -- "- the first limit" "$tmp/out" || fail "the limit is missing"
for gone in "not released yet" "the old fix" "the old limit" "An older release"; do
  ! grep -qF -- "$gone" "$tmp/out" || fail "text of another section leaked in: $gone"
done
news=$(awk '/^## What.s new/{on=1; next} /^## /{on=0} on' "$tmp/out")
! printf '%s\n' "$news" | grep -qF "the first limit" || fail "a limit is listed under what's new"
grep -qF '`igris-1.2.3-linux-x64.tar.gz` | Linux, x86-64' "$tmp/out" || fail "linux x64 row"
grep -qF '`igris-1.2.3-linux-arm64.tar.gz` | Linux, ARM64' "$tmp/out" || fail "linux arm64 row"
grep -qF '`igris-1.2.3-macos.tar.gz` | macOS, Apple silicon and Intel' "$tmp/out" || fail "macos row"
grep -qF '`igris-1.2.3-windows-x64.zip` | Windows, x86-64' "$tmp/out" || fail "windows row"
grep -qE 'gh attestation verify igris-1\.2\.3-(linux-x64|linux-arm64|macos)\.tar\.gz --repo JlassiRafet/IGris' "$tmp/out" || fail "verify line"
grep -qF 'sha256sum -c SHA256SUMS' "$tmp/out" || fail "checksum line"
echo "ok  a full release page"

# 2. No release without its section, its limits, its checksums or a known archive name.
if run 9.9.9 "$tmp/dist" "$tmp/CHANGELOG.md" >/dev/null 2>"$tmp/err"; then fail "a version without a CHANGELOG section was accepted"; fi
grep -q "no CHANGELOG section" "$tmp/err" || fail "the refusal does not say why: $(cat "$tmp/err")"
awk '/^### Known limits/ { skip = 1; next } /^## \[1.2.2\]/ { skip = 0 } !(skip && /^- the .* limit$/)' "$tmp/CHANGELOG.md" > "$tmp/nolimits.md"
if run 1.2.3 "$tmp/dist" "$tmp/nolimits.md" >/dev/null 2>"$tmp/err"; then fail "a release without known limits was accepted"; fi
grep -q "Known limits" "$tmp/err" || fail "the refusal does not name the limits: $(cat "$tmp/err")"
rm "$tmp/dist/SHA256SUMS"
if run 1.2.3 "$tmp/dist" "$tmp/CHANGELOG.md" >/dev/null 2>"$tmp/err"; then fail "a release without SHA256SUMS was accepted"; fi
grep -q "SHA256SUMS" "$tmp/err" || fail "the refusal does not name SHA256SUMS"
: > "$tmp/dist/SHA256SUMS"
: > "$tmp/dist/igris-1.2.3-plan9-mips.tar.gz"
if run 1.2.3 "$tmp/dist" "$tmp/CHANGELOG.md" >/dev/null 2>"$tmp/err"; then fail "an archive with an unknown name was accepted"; fi
grep -q "igris-1.2.3-plan9-mips.tar.gz" "$tmp/err" || fail "the refusal does not name the archive"
echo "ok  refused without the section, the limits, the checksums or a known archive"
