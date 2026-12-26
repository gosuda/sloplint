#!/usr/bin/env bash
set -euo pipefail

repository=gosuda/sloplint
work=""

die() {
  printf 'sloplint install: %s\n' "$*" >&2
  exit 1
}

cleanup() {
  [ -z "$work" ] || rm -rf -- "$work"
}

require_secure_base() {
  local base="$1" scheme authority
  local host_pattern='^([A-Za-z0-9.-]+|\[[0-9A-Fa-f:.]+\])(:[0-9]+)?$'
  [[ "$base" == *://* ]] || die "SLOPLINT_BASE_URL must start with https://"
  scheme="$(printf '%s' "${base%%://*}" | tr '[:upper:]' '[:lower:]')"
  authority="${base#*://}"
  authority="${authority%%[/?#]*}"
  case "$authority" in
    *@*) die "SLOPLINT_BASE_URL must not contain credentials" ;;
  esac
  [[ "$authority" =~ $host_pattern ]] || die "SLOPLINT_BASE_URL must name a plain host with an optional port"
  case "$scheme" in
    https) ;;
    http)
      case "$authority" in
        localhost | localhost:* | 127.0.0.1 | 127.0.0.1:* | "[::1]" | "[::1]":*) ;;
        *) die "SLOPLINT_BASE_URL must use https unless the host is loopback" ;;
      esac
      ;;
    *) die "SLOPLINT_BASE_URL must start with https://" ;;
  esac
}

detect_target() {
  local arch
  case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) die "unsupported architecture $(uname -m)" ;;
  esac
  case "$(uname -s)" in
    Linux) printf '%s-unknown-linux-gnu\n' "$arch" ;;
    Darwin) printf '%s-apple-darwin\n' "$arch" ;;
    *) die "unsupported OS $(uname -s); on Windows run install.ps1" ;;
  esac
}

resolve_tag() {
  local base="$1" tag location
  if [ -n "${SLOPLINT_VERSION:-}" ]; then
    tag="v${SLOPLINT_VERSION#v}"
  else
    location="$(curl --fail --silent --show-error --retry 3 --output /dev/null \
      --write-out '%{redirect_url}' "$base/releases/latest")" || die "cannot reach $base"
    tag="${location##*/}"
  fi
  [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "cannot resolve a release version from '$tag'"
  printf '%s\n' "$tag"
}

fetch() {
  curl --fail --silent --show-error --location --proto-redir '=https' --retry 3 \
    --output "$2" "$1" || die "download failed: $1"
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum -- "$1"
  else
    shasum -a 256 -- "$1"
  fi | cut -d ' ' -f 1
}

verify_checksum() {
  local archive="$1" base line="" candidate="" expected="" name="" rest="" actual
  base="${archive##*/}"
  while IFS= read -r candidate || [ -n "$candidate" ]; do
    candidate="${candidate%$'\r'}"
    [[ "$candidate" =~ [^[:space:]] ]] || continue
    [ -z "$line" ] || die "invalid checksum format in $base.sha256"
    line="$candidate"
  done <"$archive.sha256"
  [ -n "$line" ] || die "invalid checksum format in $base.sha256"
  IFS=$' \t' read -r expected name rest <<<"$line" || true
  [[ "$expected" =~ ^[0-9A-Fa-f]{64}$ ]] || die "invalid checksum format in $base.sha256"
  [ -n "$name" ] || die "invalid checksum format in $base.sha256"
  [ -z "$rest" ] || die "invalid checksum format in $base.sha256"
  [ "${name#\*}" = "$base" ] \
    || die "checksum file $base.sha256 names '${name#\*}', expected '$base'"
  expected="$(printf '%s' "$expected" | tr '[:upper:]' '[:lower:]')"
  actual="$(sha256_of "$archive")"
  [ "$expected" = "$actual" ] \
    || die "checksum mismatch for $base: expected '$expected', got '$actual'"
}

install_binary() {
  local source="$1" dir="$2" version="$3" staged report want
  want="sloplint $version"
  staged="$dir/.sloplint.$$"
  [ ! -d "$dir/sloplint" ] || die "destination $dir/sloplint is a directory"
  install -m 0755 -- "$source" "$staged"
  report="$("$staged" --version 2>/dev/null)" || {
    rm -f -- "$staged"
    die "the downloaded binary does not run on this system"
  }
  [ "$report" = "$want" ] || {
    rm -f -- "$staged"
    die "the downloaded binary reports '$report', want '$want'"
  }
  mv -f -- "$staged" "$dir/sloplint"
  report="$("$dir/sloplint" --version 2>/dev/null)" || die "the installed binary does not run"
  [ "$report" = "$want" ] || die "the installed binary reports '$report', want '$want'"
}

main() {
  local base="${SLOPLINT_BASE_URL:-https://github.com/$repository}"
  local install_dir="${SLOPLINT_INSTALL_DIR:-$HOME/.local/bin}"
  local target tag name archive
  require_secure_base "$base"

  target="$(detect_target)"
  tag="$(resolve_tag "$base")"
  name="sloplint-$tag-$target"
  archive="$name.tar.gz"

  work="$(mktemp -d)"
  trap cleanup EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM

  printf 'Downloading sloplint %s for %s\n' "$tag" "$target"
  fetch "$base/releases/download/$tag/$archive" "$work/$archive"
  fetch "$base/releases/download/$tag/$archive.sha256" "$work/$archive.sha256"
  verify_checksum "$work/$archive"
  tar -xzf "$work/$archive" -C "$work" sloplint
  mkdir -p -- "$install_dir"
  install_dir="$(cd -- "$install_dir" && pwd)" || die "cannot use the install directory $install_dir"
  install_binary "$work/sloplint" "$install_dir" "${tag#v}"

  printf 'Installed sloplint to %s\n' "$install_dir/sloplint"

  case ":$PATH:" in
    *":$install_dir:"*) ;;
    *) printf "Add it to your PATH: export PATH=\"%s:\$PATH\"\n" "$install_dir" ;;
  esac
}

main "$@"
