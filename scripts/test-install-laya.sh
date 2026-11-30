#!/bin/sh
# install-laya.sh against stubs: no network, no Python packages. It proves the parts that broke on
# review: a folder name with spaces, and a partial virtual environment being repaired on a rerun.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
log="$tmp/log"
: > "$log"
mkdir "$tmp/bin"

# A fake python3: passes the version check, and `-m venv DIR` makes DIR/bin/python (which logs its
# arguments and accepts `-m pip ...`) and DIR/bin/laya (which prints one JSON answer line).
cat > "$tmp/bin/python3" <<STUB
#!/bin/sh
case "\$1" in
  -c) exit 0 ;;
  -m)
    [ "\$2" = venv ] || exit 2
    echo "venv \$3" >> '$log'
    mkdir -p "\$3/bin"
    printf '#!/bin/sh\necho "python \$*" >> "%s"\nexit 0\n' '$log' > "\$3/bin/python"
    printf '#!/bin/sh\ncat >/dev/null\necho "{}"\n' > "\$3/bin/laya"
    chmod +x "\$3/bin/python" "\$3/bin/laya"
    ;;
esac
STUB
chmod +x "$tmp/bin/python3"

home="$tmp/igris home"   # a space on purpose
run() { PATH="$tmp/bin:$PATH" IGRIS_HOME="$home" sh "$here/install-laya.sh" >"$tmp/out" 2>&1 || { cat "$tmp/out"; echo "FAIL: install-laya.sh exited non-zero"; exit 1; }; }

run
grep -q "^venv $home/laya/venv\$" "$log" || { cat "$log"; echo "FAIL: no venv created in the folder with a space"; exit 1; }
grep -q "^python -m pip install laya==" "$log" || { cat "$log"; echo "FAIL: pip was not called as one program with -m pip"; exit 1; }
echo "ok  a folder name with spaces installs"

# A partial environment: python exists, nothing else. The rerun must run `venv` again.
: > "$log"
rm -f "$home/laya/venv/bin/laya"
run
grep -q "^venv " "$log" || { echo "FAIL: a rerun did not repair the environment"; exit 1; }
[ -x "$home/laya/venv/bin/laya" ] || { echo "FAIL: the repair did not restore laya"; exit 1; }
echo "ok  a rerun repairs a partial environment"
