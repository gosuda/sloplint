#!/usr/bin/env bash
set -euo pipefail

on_exit() {
  local status=$?
  [ "$status" -eq 0 ] || printf '%s\n' "publish-crates: exiting with status $status" >&2
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

usage() {
  printf '%s\n' "usage: publish-crates.sh [--dry-run]" \
    "Publishes every vendored grammar crate, then every workspace crate," \
    "at the workspace version tagged on HEAD. Published versions are skipped." >&2
  exit 2
}

fail() {
  printf '%s\n' "publish-crates: $*" >&2
  exit 1
}

dry_run=false
case "${1:-}" in
  "") ;;
  --dry-run) dry_run=true ;;
  *) usage ;;
esac
[ "$#" -le 1 ] || usage

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"

# crates.io admits a burst of 5 new crates, then one every 10 minutes:
# https://crates.io/docs/rate-limits
readonly new_crate_burst=5
readonly new_crate_interval=610
readonly user_agent="sloplint-publish-crates (https://github.com/gosuda/sloplint)"

metadata="$(cargo metadata --no-deps --format-version 1 --locked)"
version="$(jq -r '.packages[] | select(.name == "sloplint") | .version' <<<"$metadata")"
tag="v$version"

[ -z "$(git status --porcelain --untracked-files=no)" ] || fail "tracked files have uncommitted changes"
[ "$(git rev-parse -q --verify "refs/tags/$tag^{commit}" || true)" = "$(git rev-parse HEAD)" ] \
  || fail "HEAD is not tagged $tag; publish crates only from the released commit"

# shellcheck disable=SC1091 # sourced next to this script at run time
source "$(dirname "$0")/release-units.sh"
units="$(release_units "$version")" || exit 1
grammar_manifests=()
workspace_crates=()
while IFS=$'\t' read -r kind first rest; do
  case "$kind" in
    grammar) grammar_manifests+=("$first") ;;
    crate) workspace_crates+=("$first") ;;
    *) fail "unexpected release unit '$kind'" ;;
  esac
done <<<"$units"
[ "${#grammar_manifests[@]}" -gt 0 ] || fail "no vendored grammar crates found"
[ "${#workspace_crates[@]}" -gt 0 ] || fail "no publishable workspace crates found"

registry_status() {
  curl --silent --output /dev/null --write-out '%{http_code}' --retry 3 \
    --user-agent "$user_agent" "https://crates.io/api/v1/crates/$1${2:+/$2}"
}

crate_owners() {
  curl --silent --fail --retry 3 --user-agent "$user_agent" \
    "https://crates.io/api/v1/crates/$1/owners" | jq -c '[.users[].login] | sort'
}

# Owners of the sloplint crate are the trust anchor. Any other crate name
# that already exists must share an owner with it: a name claimed by a
# stranger would otherwise be skipped as published and then built, with
# its build script, while verifying a dependent crate.
trusted_owners="$(crate_owners sloplint)" || fail "cannot read the owners of the sloplint crate"
require_trusted_owner() {
  local owners
  owners="$(crate_owners "$1")" || fail "cannot read the owners of $1"
  jq -e --argjson trusted "$trusted_owners" 'any(.[]; . as $o | $trusted | index($o))' <<<"$owners" >/dev/null \
    || fail "$1 on crates.io is owned by $owners, none of the sloplint owners $trusted_owners"
}

all_crates=()
for manifest in "${grammar_manifests[@]}"; do
  dir="${manifest%/Cargo.toml}"
  all_crates+=("sloplint-grammar-${dir#vendor/tree-sitter-}")
done
all_crates+=("${workspace_crates[@]}")
for name in "${all_crates[@]}"; do
  case "$(registry_status "$name")" in
    200) require_trusted_owner "$name" ;;
    404) ;;
    *) fail "crates.io lookup of $name failed" ;;
  esac
done

new_crates=0
publish() {
  local name="$1"
  shift
  case "$(registry_status "$name" "$version")" in
    200)
      require_trusted_owner "$name"
      printf '%s\n' "publish-crates: $name $version already published"
      return
      ;;
    404) ;;
    *) fail "crates.io lookup of $name $version failed" ;;
  esac
  if [ "$dry_run" = true ]; then
    printf '%s\n' "publish-crates: would publish $name $version"
    return
  fi
  if [ "$(registry_status "$name")" = 404 ]; then
    if [ "$new_crates" -ge "$new_crate_burst" ]; then
      printf '%s\n' "publish-crates: waiting ${new_crate_interval}s for the new-crate rate limit"
      sleep "$new_crate_interval"
    fi
    new_crates=$((new_crates + 1))
  fi
  printf '%s\n' "publish-crates: publishing $name $version"
  cargo publish "$@"
}

for manifest in "${grammar_manifests[@]}"; do
  dir="${manifest%/Cargo.toml}"
  publish "sloplint-grammar-${dir#vendor/tree-sitter-}" --manifest-path "$manifest"
done
for name in "${workspace_crates[@]}"; do
  publish "$name" --locked -p "$name"
done
[ "$dry_run" = true ] || printf '%s\n' "publish-crates: every crate is on crates.io at $version"
