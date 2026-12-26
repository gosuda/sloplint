#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
installer="$here/../install.sh"
packer="$here/archive-release.py"
work="$(mktemp -d)"
passed=0
failed=0

on_exit() {
  local status=$?
  rm -rf -- "${work:?}"
  if [ "$failed" -ne 0 ]; then
    printf '%s\n' "selftest-install: $failed failed, $passed passed" >&2
    exit 1
  fi
  if [ "$status" -eq 0 ]; then
    printf '%s\n' "selftest-install: $passed passed"
  fi
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

record() {
  if [ "$1" = ok ]; then
    passed=$((passed + 1))
  else
    failed=$((failed + 1))
    printf '%s\n' "FAIL: $2" >&2
  fi
}

expect_ok() {
  local name="$1"
  shift
  if "$@" >"$work/out.log" 2>&1; then
    record ok "$name"
  else
    record bad "$name (expected success)"
    sed 's/^/    /' "$work/out.log" >&2
  fi
}

expect_text() {
  local name="$1" want="$2"
  shift 2
  if "$@" >"$work/out.log" 2>&1 && grep -qF -- "$want" "$work/out.log"; then
    record ok "$name"
  else
    record bad "$name (missing '$want' in output)"
    sed 's/^/    /' "$work/out.log" >&2
  fi
}

expect_fail() {
  local name="$1" want="$2"
  shift 2
  if "$@" >"$work/out.log" 2>&1; then
    record bad "$name (expected failure)"
  elif grep -qF -- "$want" "$work/out.log"; then
    record ok "$name"
  else
    record bad "$name (missing '$want' in output)"
    sed 's/^/    /' "$work/out.log" >&2
  fi
}

bin="$work/bin"
site="$work/site"
export HOME="$work/home"
mkdir -p "$bin" "$site" "$HOME"
export STUB_SITE="$site" STUB_UNAME_S=Linux STUB_UNAME_M=x86_64
export PATH="$bin:$PATH"
printf '%s\n' 'enable -n uname 2>/dev/null || true' >"$work/bash-env"
export BASH_ENV="$work/bash-env"

cat >"$bin/uname" <<'STUB'
#!/usr/bin/env bash
case "$1" in
  -m) printf '%s\n' "$STUB_UNAME_M" ;;
  -s) printf '%s\n' "$STUB_UNAME_S" ;;
  *) exit 2 ;;
esac
STUB

cat >"$bin/curl" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
out="" url=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --output) out="$2"; shift 2 ;;
    --write-out | --retry | --proto-redir) shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
case "$url" in
  */releases/latest)
    [ -n "${STUB_LATEST_REDIRECT:-}" ] || exit 22
    printf '%s' "$STUB_LATEST_REDIRECT"
    exit 0
    ;;
esac
hostpath="${url#*://}"
file="$STUB_SITE/${hostpath#*/}"
[ -f "$file" ] || exit 22
cp -- "$file" "$out"
STUB

chmod +x "$bin/uname" "$bin/curl"

archive_name() {
  printf 'sloplint-v%s-x86_64-unknown-linux-gnu.tar.gz' "$1"
}

checksum=(sha256sum)
if ! command -v sha256sum >/dev/null 2>&1; then
  checksum=(shasum -a 256)
fi

make_release() {
  local version="$1" body="$2" dir name src
  dir="$site/repo/releases/download/v$version"
  name="$(archive_name "$version")"
  src="$work/src-$version"
  mkdir -p "$dir" "$src"
  printf '#!/usr/bin/env bash\n%s\n' "$body" >"$src/sloplint"
  chmod 0755 "$src/sloplint"
  printf '%s\n' "license text" >"$src/LICENSE"
  python3 "$packer" --mtime 1700000000 "$dir/$name" "sloplint=$src/sloplint" "LICENSE=$src/LICENSE"
  (cd "$dir" && "${checksum[@]}" "$name" >"$name.sha256")
}

make_release 1.2.3 "printf 'sloplint 1.2.3\n'"
make_release 1.2.4 "exit 1"
make_release 1.2.5 "printf 'sloplint 1.2.5\n'"
make_release 1.2.6 "printf 'sloplint 1.2.3\n'"
make_release 1.2.7 "printf 'sloplint 1.2.7\n'"
make_release 1.2.8 "printf 'sloplint 1.2.8\n'"
make_release 1.2.9 "printf 'sloplint 1.2.9\n'"
printf '%064d  %s\n' 0 "$(archive_name 1.2.5)" \
  >"$site/repo/releases/download/v1.2.5/$(archive_name 1.2.5).sha256"
printf 'not-a-sha256  %s\n' "$(archive_name 1.2.7)" \
  >"$site/repo/releases/download/v1.2.7/$(archive_name 1.2.7).sha256"
valid_128="$("${checksum[@]}" "$site/repo/releases/download/v1.2.8/$(archive_name 1.2.8)" | cut -d ' ' -f 1)"
printf '%s  %s\n' "$valid_128" "other-archive.tar.gz" \
  >"$site/repo/releases/download/v1.2.8/$(archive_name 1.2.8).sha256"
valid_129="$("${checksum[@]}" "$site/repo/releases/download/v1.2.9/$(archive_name 1.2.9)" | cut -d ' ' -f 1)"
printf '%s  %s\r\n' "$valid_129" "$(archive_name 1.2.9)" \
  >"$site/repo/releases/download/v1.2.9/$(archive_name 1.2.9).sha256"

base="http://127.0.0.1:8080/repo"
run_install() {
  env "$@" bash "$installer"
}

expect_text "installs the verified release binary" "Installed sloplint to" \
  run_install SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-ok"
expect_ok "installed binary reports its version" "$work/dest-ok/sloplint" --version
expect_text "accepts a CRLF checksum file" "Installed sloplint to" \
  run_install SLOPLINT_VERSION=1.2.9 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-crlf"
expect_text "accepts a version written with a leading v" "Downloading sloplint v1.2.3" \
  run_install SLOPLINT_VERSION=v1.2.3 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-v"
expect_text "resolves the latest release from its redirect" "Downloading sloplint v1.2.3" \
  run_install STUB_LATEST_REDIRECT="$base/releases/tag/v1.2.3" SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-latest"
expect_fail "latest redirect without a version is rejected" "cannot resolve a release version from 'latest'" \
  run_install STUB_LATEST_REDIRECT="$base/releases/tag/latest" SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-bad-latest"
expect_fail "unreachable latest endpoint is rejected" "cannot reach" \
  run_install SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-unreachable"
expect_fail "missing release archive is rejected" "download failed" \
  run_install SLOPLINT_VERSION=9.9.9 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-missing"
expect_fail "checksum mismatch is rejected" "checksum mismatch" \
  run_install SLOPLINT_VERSION=1.2.5 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-mismatch"
expect_ok "mismatched archive installs nothing" test ! -e "$work/dest-mismatch/sloplint"
expect_fail "malformed checksum file is rejected" "invalid checksum format" \
  run_install SLOPLINT_VERSION=1.2.7 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-bad-sha"
expect_ok "malformed checksum installs nothing" test ! -e "$work/dest-bad-sha/sloplint"
expect_fail "checksum file naming another archive is rejected" "names 'other-archive.tar.gz', expected '$(archive_name 1.2.8)'" \
  run_install SLOPLINT_VERSION=1.2.8 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-wrong-name"
expect_ok "wrong-name checksum installs nothing" test ! -e "$work/dest-wrong-name/sloplint"
expect_fail "binary that does not run is rejected" "does not run on this system" \
  run_install SLOPLINT_VERSION=1.2.4 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-broken"
expect_ok "binary that does not run leaves no file behind" test -z "$(ls -A "$work/dest-broken")"
mkdir -p "$work/dest-wrong"
printf '#!/usr/bin/env bash\nprintf "sloplint 1.2.2\\n"\n' >"$work/dest-wrong/sloplint"
chmod 0755 "$work/dest-wrong/sloplint"
before="$("${checksum[@]}" "$work/dest-wrong/sloplint" | cut -d ' ' -f 1)"
expect_fail "binary reporting another version is rejected with the wanted version" \
  "want 'sloplint 1.2.6'" \
  run_install SLOPLINT_VERSION=1.2.6 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-wrong"
expect_ok "wrong-version binary preserves the previous file" \
  test "$("${checksum[@]}" "$work/dest-wrong/sloplint" | cut -d ' ' -f 1)" = "$before"
mkdir -p "$work/dest-dir/sloplint"
printf '%s\n' sentinel >"$work/dest-dir/sloplint/keep"
expect_fail "a directory at the destination is refused" "is a directory" \
  run_install SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-dir"
expect_ok "directory destination keeps its sentinel" test -f "$work/dest-dir/sloplint/keep"
expect_text "loopback http base is accepted" "Installed sloplint to" \
  run_install SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="http://localhost:8080/repo" SLOPLINT_INSTALL_DIR="$work/dest-loopback"
expect_fail "plain http to a public host is rejected" "must use https unless the host is loopback" \
  run_install SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="http://example.com/repo" SLOPLINT_INSTALL_DIR="$work/dest-http"
expect_fail "base URL with credentials is rejected" "must not contain credentials" \
  run_install SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="https://user:secret@example.com/repo" SLOPLINT_INSTALL_DIR="$work/dest-creds"
expect_fail "base URL with another scheme is rejected" "must start with https://" \
  run_install SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="ftp://example.com/repo" SLOPLINT_INSTALL_DIR="$work/dest-ftp"
expect_fail "unsupported OS is rejected" "unsupported OS" \
  env STUB_UNAME_S=MINGW64_NT SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-os" bash "$installer"
expect_fail "unsupported architecture is rejected" "unsupported architecture riscv64" \
  env STUB_UNAME_M=riscv64 SLOPLINT_VERSION=1.2.3 SLOPLINT_BASE_URL="$base" SLOPLINT_INSTALL_DIR="$work/dest-arch" bash "$installer"
