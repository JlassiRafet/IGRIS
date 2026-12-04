#!/bin/sh
# The release page for one version, written to stdout from its CHANGELOG section and the archives
# that were built:
#
#   sh scripts/release-notes.sh <version> <dist-dir> [CHANGELOG.md]      (version without the "v")
#
# Four parts: What's new, What's in it, Known limits, Verify. The summary paragraph at the top of
# the CHANGELOG section opens the page. It refuses (exit 1) when the version has no section, the
# section has no "### Known limits", SHA256SUMS is missing, or an archive has a name it does not
# know, so a release cannot go out without notes, limits and checksums.
set -eu

version=${1:?usage: release-notes.sh <version> <dist-dir> [CHANGELOG.md]}
dist=${2:?usage: release-notes.sh <version> <dist-dir> [CHANGELOG.md]}
here=$(cd "$(dirname "$0")" && pwd)
changelog=${3:-$here/../CHANGELOG.md}
repo=${GITHUB_REPOSITORY:-JlassiRafet/IGris}

die() { echo "release-notes: $1" >&2; exit 1; }

# The version's own section: from its heading to the next "## [".
section=$(awk -v h="## [$version]" 'index($0, h) == 1 { on = 1; next } /^## \[/ { on = 0 } on' "$changelog")
[ -n "$section" ] || die "no CHANGELOG section for $version in $changelog"

# Summary: the lines before the first "### ". News: the "### " groups except Known limits.
summary=$(printf '%s\n' "$section" | awk '/^### / { exit } { print }' | sed '/./,$!d')
news=$(printf '%s\n' "$section" | awk '/^### Known limits/ { skip = 1; next } /^### / { skip = 0; on = 1 } on && !skip')
limits=$(printf '%s\n' "$section" | awk '/^### Known limits/ { on = 1; next } /^### / { on = 0 } on' | sed '/./,$!d')
[ -n "$limits" ] || die "the $version section has no \"### Known limits\" with entries: write what is not proven or not done"
[ -f "$dist/SHA256SUMS" ] || die "$dist/SHA256SUMS is missing"

rows=""
for f in "$dist"/igris-"$version"-*; do
  [ -e "$f" ] || die "no archive igris-$version-* in $dist"
  name=${f##*/}
  case "${name#igris-"$version"-}" in
    linux-x64.tar.gz) what="Linux, x86-64" ;;
    linux-arm64.tar.gz) what="Linux, ARM64" ;;
    macos.tar.gz) what="macOS, Apple silicon and Intel" ;;
    windows-x64.zip) what="Windows, x86-64" ;;
    *) die "unknown archive name $name (known: linux-x64, linux-arm64, macos, windows-x64)" ;;
  esac
  rows="$rows| \`$name\` | $what |
"
done

printf '%s\n\n' "$summary"
printf "## What's new\n\n%s\n\n" "$news"
printf "## What's in it\n\n| File | For |\n|---|---|\n%s| \`SHA256SUMS\` | the SHA-256 of every file above |\n\n" "$rows"
printf '## Known limits\n\n%s\n\n' "$limits"
printf '## Verify\n\n```sh\nsha256sum -c SHA256SUMS --ignore-missing      # on macOS: shasum -a 256 -c SHA256SUMS --ignore-missing\ngh attestation verify <archive> --repo %s\n```\n\nReplace `<archive>` with the file you downloaded.\n' "$repo"
