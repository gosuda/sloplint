#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/.." && pwd)"
work="$(mktemp -d)"
passed=0
failed=0

on_exit() {
  local status=$?
  rm -rf -- "${work:?}"
  if [ "$failed" -ne 0 ]; then
    printf '%s\n' "selftest-publish-crates: $failed failed, $passed passed" >&2
    exit 1
  fi
  if [ "$status" -eq 0 ]; then
    printf '%s\n' "selftest-publish-crates: $passed passed"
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
mkdir -p "$bin"
export PATH="$bin:$PATH"
export STUB_CRATES_STATUS=404

cat >"$bin/curl" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
wout="" url=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --write-out) wout="$2"; shift 2 ;;
    --output | --user-agent | --retry) shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
case "$url" in
  */owners)
    name="${url#*/crates/}"
    name="${name%/owners}"
    owners='{"users":[{"login":"alpha"}]}'
    if [ "$name" != sloplint ] && [ -n "${STUB_OTHER_OWNERS:-}" ]; then
      owners="$STUB_OTHER_OWNERS"
    fi
    printf '%s\n' "$owners"
    ;;
  *)
    if [ -n "$wout" ]; then
      printf '%s' "$STUB_CRATES_STATUS"
    fi
    ;;
esac
STUB

version="$(cargo metadata --no-deps --format-version 1 --locked --manifest-path "$repo/Cargo.toml" \
  | jq -r '.packages[] | select(.name == "sloplint") | .version')"

cat >"$bin/git" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
case "$*" in
  'status --porcelain --untracked-files=no') printf '%s' "${STUB_DIRTY:-}" ;;
  'rev-parse HEAD') printf '%s\n' snapshot ;;
  'rev-parse -q --verify refs/tags/v'*'^{commit}') printf '%s\n' "${STUB_TAG:-snapshot}" ;;
  *) exit 2 ;;
esac
STUB
METADATA_CARGO="$(command -v cargo)"
export METADATA_CARGO
cat >"$bin/cargo" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == metadata ]] || exit 1
exec "$METADATA_CARGO" "$@"
STUB
chmod +x "$bin/curl" "$bin/git" "$bin/cargo"
script="$here/publish-crates.sh"

expect_text "dry run plans every crate of an unpublished release" "would publish sloplint $version" \
  bash "$script" --dry-run
expect_text "crates already on crates.io at this version are skipped" "sloplint $version already published" \
  env STUB_CRATES_STATUS=200 bash "$script" --dry-run
expect_fail "crate owned by another publisher is refused" "none of the sloplint owners" \
  env STUB_CRATES_STATUS=200 STUB_OTHER_OWNERS='{"users":[{"login":"mallory"}]}' \
  bash "$script" --dry-run
expect_fail "failed crates.io lookup stops before publishing" "crates.io lookup of" \
  env STUB_CRATES_STATUS=500 bash "$script" --dry-run
expect_fail "HEAD without the release tag is refused" "HEAD is not tagged v$version" \
  env STUB_TAG=other bash "$script" --dry-run
expect_fail "uncommitted tracked changes are refused" "tracked files have uncommitted changes" \
  env STUB_DIRTY=modified bash "$script" --dry-run
expect_fail "unknown option prints usage" "usage: publish-crates.sh" \
  bash "$script" --publish
