#!/bin/sh
# Installs Laya, the local decision model IGRIS can use, into $IGRIS_HOME/laya (default
# ~/.igris/laya): its own virtual environment, CPU PyTorch, a pinned Laya, and the weights.
# About 2 GB, a few minutes, network needed once. Run it yourself; IGRIS never runs it for you.
# Nothing outside that folder is touched. Run it again to repair a partial install.
set -eu

# Pinned: Laya shipped 6 releases in one week, and the numbers in the docs were measured on this one.
LAYA_VERSION="0.4.35"

fail() { echo "install-laya: $*" >&2; exit 1; }

home="${IGRIS_HOME:-${HOME:?HOME is not set}/.igris}"
dir="$home/laya"
venv="$dir/venv"

py=""
for c in python3 python; do
  if command -v "$c" >/dev/null 2>&1 \
    && "$c" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 10) else 1)' 2>/dev/null; then
    py="$c"
    break
  fi
done
[ -n "$py" ] || fail "Python 3.10 or newer is needed (check: python3 --version)"

mkdir -p "$dir"
echo "1/4 Virtual environment in $venv"
# Always run it: on an existing environment `venv` repairs what is missing (an interrupted run can
# leave python without pip) and keeps what is there, the downloaded weights included.
"$py" -m venv "$venv" \
  || fail "could not create a virtual environment (on Debian or Ubuntu install python3-venv)"
# One word: the path may hold spaces, so every call site quotes it and adds `-m pip` itself.
vpy="$venv/bin/python"

echo "2/4 PyTorch for the CPU (about 200 MB)"
case "$(uname -s)" in
  Darwin) "$vpy" -m pip install torch ;;
  *) "$vpy" -m pip install torch --index-url https://download.pytorch.org/whl/cpu ;;
esac

echo "3/4 Laya $LAYA_VERSION"
"$vpy" -m pip install "laya==$LAYA_VERSION"

echo "4/4 The model (about 800 MB, once) and a check"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/q.json" <<'JSON'
{"state_key":"task","questions":{"touches_auth":{"type":"noul","instructions":"Does `task` change authentication, login, sessions, passwords or who is allowed to do what?"}}}
JSON
run() { echo "Fix a typo in the README" | "$venv/bin/laya" --model english --questions "$tmp/q.json" --batch - --predict --json --device cpu; }
HF_HOME="$dir/hf" run >/dev/null 2>"$tmp/err" \
  || fail "the model check failed: $(tail -n 1 "$tmp/err")"
# IGRIS runs Laya offline, so prove that too.
HF_HOME="$dir/hf" HF_HUB_OFFLINE=1 run >/dev/null 2>"$tmp/err" \
  || fail "the offline check failed: $(tail -n 1 "$tmp/err")"

echo "Laya is ready in $dir. In IGRIS, choose Laya in the Tools screen."
