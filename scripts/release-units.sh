#!/usr/bin/env bash
# Shared release-unit validation for verify-release.sh and publish-crates.sh.
# Sourced, not executed: callers own their exit codes and messages.

# Prints the publishable units for EXPECTED_VERSION, one per line, grammar
# crates first and workspace crates in dependency order:
#   grammar<TAB>manifest-path<TAB>package-name
#   crate<TAB>package-name
# Fails when any unit's manifest version is not EXPECTED_VERSION, naming the
# package, the expected version and the version found.
release_units() {
  local expected="$1" metadata version bad manifest dir want package name root vendor_root
  root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  vendor_root="${SLOPLINT_VENDOR_DIR:-$root/vendor}"
  metadata="$(cargo metadata --no-deps --format-version 1 --locked)" || {
    printf '%s\n' "release-units: cargo metadata failed" >&2
    return 1
  }
  version="$(jq -r '.packages[] | select(.name == "sloplint") | .version' <<<"$metadata")"
  [ "$(grep -c . <<<"$version")" = 1 ] || {
    printf '%s\n' "release-units: expected exactly one sloplint package in cargo metadata" >&2
    return 1
  }
  bad="$(jq -r --arg want "$expected" '.packages[] | select(.version != $want) | "\(.name) \(.version)"' <<<"$metadata")"
  if [ -n "$bad" ]; then
    while IFS=' ' read -r name version; do
      printf '%s\n' "release-units: $name has version $version, expected $expected" >&2
    done <<<"$bad"
    return 1
  fi
  for manifest in "$vendor_root"/tree-sitter-*/Cargo.toml; do
    [ -e "$manifest" ] || continue
    dir="${manifest%/Cargo.toml}"
    want="sloplint-grammar-${dir##*/tree-sitter-}"
    package="$(cargo metadata --no-deps --format-version 1 --manifest-path "$manifest" \
      | jq -c '.packages[0] | {name, version}')" || {
      printf '%s\n' "release-units: cargo metadata failed for $manifest" >&2
      return 1
    }
    name="$(jq -r .name <<<"$package")"
    version="$(jq -r .version <<<"$package")"
    [ "$name" = "$want" ] || {
      printf '%s\n' "release-units: $manifest names package $name, expected $want" >&2
      return 1
    }
    [ "$version" = "$expected" ] || {
      printf '%s\n' "release-units: $name has version $version, expected $expected" >&2
      return 1
    }
    printf 'grammar\t%s\t%s\n' "$manifest" "$name"
  done
  local remaining ready
  remaining="$(jq -c '[.packages[] | {name, deps: [.dependencies[] | select(.path != null) | .name]}]' <<<"$metadata")"
  while [ "$(jq length <<<"$remaining")" -gt 0 ]; do
    ready="$(jq -r '[.[].name] as $left | .[] | select([.deps[] | select(. as $d | $left | index($d))] | length == 0) | .name' <<<"$remaining")"
    [ -n "$ready" ] || {
      printf '%s\n' "release-units: workspace crates have a dependency cycle" >&2
      return 1
    }
    while IFS= read -r name; do
      printf 'crate\t%s\n' "$name"
      remaining="$(jq -c --arg name "$name" 'map(select(.name != $name))' <<<"$remaining")"
    done <<<"$ready"
  done
}
