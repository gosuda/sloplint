#!/usr/bin/env bash
set -euo pipefail

on_exit() {
  local status=$?
  [ "$status" -eq 0 ] || printf '%s\n' "verify-archive: exiting with status $status" >&2
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

usage() {
  printf '%s\n' "usage: verify-archive.sh ARCHIVE EXECUTABLE [--reference EXECUTABLE] [--version OUTPUT] [--self-lint]" >&2
  exit 2
}

fail() {
  printf '%s\n' "verify-archive: $*" >&2
  exit 1
}

archive=""
exe=""
reference=""
version=""
self_lint=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --reference)
      [ "$#" -ge 2 ] || usage
      reference="$2"
      shift 2
      ;;
    --version)
      [ "$#" -ge 2 ] || usage
      version="$2"
      shift 2
      ;;
    --self-lint) self_lint=1; shift ;;
    -*) usage ;;
    *)
      if [ -z "$archive" ]; then archive="$1"
      elif [ -z "$exe" ]; then exe="$1"
      else usage
      fi
      shift
      ;;
  esac
done
if [ -z "$archive" ] || [ -z "$exe" ]; then
  usage
fi
[ -f "$archive" ] || fail "$archive is not a file"
case "$archive" in
  *.tar.gz | *.zip) ;;
  *) fail "unsupported archive $archive" ;;
esac
if [ "$self_lint" != 0 ] && [ -z "$version" ]; then
  usage
fi
if [ -n "$reference" ] && [ ! -f "$reference" ]; then
  fail "reference $reference is not a file"
fi

tmp="$(mktemp -d)"
trap 'rm -rf -- "${tmp:?}"; on_exit' EXIT

member="$(basename "$exe")"
case "$archive" in
  *.tar.gz)
    tar -xzf "$archive" -C "$tmp" "$member" 2>/dev/null \
      || fail "$archive does not hold $member"
    ;;
  *.zip)
    ARCHIVE_PATH="$archive" EXE_NAME="$member" TMP_DIR="$tmp" python3 - <<'PY'
import os
import sys
import zipfile

archive = os.environ["ARCHIVE_PATH"]
name = os.environ["EXE_NAME"]
out = os.path.join(os.environ["TMP_DIR"], name)
with zipfile.ZipFile(archive) as zf:
    try:
        info = zf.getinfo(name)
    except KeyError:
        sys.exit(f"zip archive does not hold {name}")
    if info.is_dir():
        sys.exit(f"zip member {name} is a directory")
    with zf.open(info) as src, open(out, "wb") as dst:
        while chunk := src.read(1 << 20):
            dst.write(chunk)
    os.chmod(out, 0o755)
PY
    [ -f "$tmp/$member" ] || fail "$archive does not hold $member"
    ;;
esac

unpacked="$tmp/$member"
[ -f "$unpacked" ] || fail "$archive does not hold a regular file $member"
[ -s "$unpacked" ] || fail "$member inside $archive is empty"

if [ -n "$reference" ]; then
  cmp -s "$unpacked" "$reference" \
    || fail "$member inside $archive differs from the build output $reference"
fi

if [ -n "$version" ] || [ "$self_lint" = 1 ]; then
  reported="$("$unpacked" --version 2>/dev/null | tr -d '\r')" || true
  [ "$reported" = "$version" ] \
    || fail "$member inside $archive reports '$reported', expected '$version'"
fi
if [ "$self_lint" = 1 ]; then
  "$unpacked" check crates --format agent --strictness standard --mode threshold --fail-on minor \
    || fail "$member inside $archive failed its self-lint"
fi

printf '%s\n' "verify-archive: $archive holds $member matching the build output"
