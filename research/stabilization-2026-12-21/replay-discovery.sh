#!/usr/bin/env bash
set -euo pipefail
sloplint="$(realpath "${1:?pass path to sloplint}")"
test -x "$sloplint" || { printf 'sloplint is missing\n' >&2; exit 2; }
base="$(mktemp -d)"
base="$(realpath "$base")"
trap 'rm -rf -- "$base"' EXIT
export HOME="$base/home" USERPROFILE="$base/home" XDG_CONFIG_HOME="$base/xdg"
# Git wrappers and hooks can export paths into the caller's repository.
unset "${!GIT_@}"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
mkdir -p "$base/home" "$base/xdg"
stage_fixture() {
    git -c init.defaultbranch=main init -q
    git add -- "$1"
    git diff --cached --name-only -z > "$base/staged"
    mapfile -d '' staged < "$base/staged"
    [[ ${#staged[@]} == 1 && ${staged[0]} == "$1" ]] || {
        printf 'Expected the fixture index to contain only %s\n' "$1" >&2
        exit 1
    }
}

probe_sloplint() {
    local title="$1" status=0
    shift
    printf '\n%s\n' "$title"
    "$sloplint" "$1" --no-cache --jobs "${JOBS:-1}" "${@:2}" 2>&1 || status=$?
    printf 'exit=%d\n' "$status"
}
mkdir -p "$base/link/src" "$base/link/shared" "$base/bytes/src"
cd "$base/link"
: > sloplint.toml
printf 'pub fn handle() {}\n' > shared/lib.rs
ln -s ../shared/lib.rs src/lib.rs
stage_fixture src/lib.rs
probe_sloplint 'D1 staged source symlink' check --fail-on never --fail-on-skipped -- "${staged[@]}"
probe_sloplint 'D1 directory' check --fail-on never --fail-on-skipped src
cd "$base/bytes"
: > sloplint.toml
printf 'pub fn handle() {}\n' > $'src/bad\xff.rs'
stage_fixture $'src/bad\xff.rs'
probe_sloplint 'D2 staged non-UTF-8 name' check --fail-on never --fail-on-skipped "${staged[@]}"
probe_sloplint 'D2 directory' check --fail-on never --fail-on-skipped src
mkdir -p "$base/project/pkg/src"
cd "$base/project"
printf '[project]\nbaseline = "outer.json"\n' > sloplint.toml
printf 'pub fn handle() {}\n' > pkg/src/lib.rs
printf 'pub fn handle() {}\n' > outer.rs
ln -s removed.toml pkg/sloplint.toml
cd pkg/src
probe_sloplint 'D3 nested dangling config, implicit' check
probe_sloplint 'D3 nested dangling config, explicit' check --root ..
probe_sloplint 'D3 nested dangling config, parent write' baseline
if test -e ../../outer.json; then printf 'outer file created\n'; fi
mkdir -p "$base/nested"
cd "$base/nested"
: > sloplint.toml
printf '/* outer /* inner */ @generated */\npub fn handle() {}\n' > nested.rs
printf '/* outer /* inner */ */ const HELP: &str = "@generated";\n' > code.rs
printf '/* outer @generated */\npub fn handle() {}\n' > flat.rs
probe_sloplint 'D4 nested comment' check --fail-on never --fail-on-skipped nested.rs
probe_sloplint 'D4 marker in code' check --fail-on never --fail-on-skipped code.rs
probe_sloplint 'D4 flat comment' check --fail-on never --fail-on-skipped flat.rs
mkdir -p "$base/custom/rules"
cd "$base/custom"
printf 'pub fn open_file() {}\n' > lib.rs
cat > rules/fn.toml <<'TOML'
[[custom_rules]]
id = "custom/function"
language = "rust"
severity = "major"
message = "Review function"
why = "Exercise discovery"
fix = "Review it"
query = "(function_item) @match"
TOML
for pattern in 'rules/fn.toml' './rules/fn.toml' 'rules/*.toml' './rules/*.toml'; do
    printf '[project]\ncustom_rule_files = ["%s"]\n' "$pattern" > sloplint.toml
    probe_sloplint "D5 pattern $pattern" check
done
mkdir -p "$base/roles/src/deep"
cd "$base/roles"
printf 'pub fn handle() {}\n' > src/direct.rs
cp src/direct.rs src/deep/lib.rs
for key in test_globs data_globs; do
    printf '[project]\n%s = ["src/*.rs"]\n' "$key" > sloplint.toml
    probe_sloplint "D6 $key" check --fail-on never --fail-on-skipped
done
mkdir -p "$base/ignored"
cd "$base/ignored"
printf 'pub fn handle() {}\n' > omitted.rs
printf 'pub fn open_file() {}\n' > selected.rs
stage_fixture omitted.rs
printf 'omitted.rs\n' > .gitignore
probe_sloplint 'Control: scoped tracked file, ignored by .gitignore' check --fail-on minor --fail-on-skipped "${staged[@]}"
probe_sloplint 'Control: full project control' check --fail-on minor --fail-on-skipped
mkdir -p "$base/partial"
cd "$base/partial"
: > sloplint.toml
printf 'pub fn handle() {}\n' > omitted.rs
printf 'pub fn open_file() {}\n' > selected.rs
printf '{foo\nomitted.rs\n' > .ignore
probe_sloplint 'D7 invalid line followed by valid ignore' check --fail-on minor --fail-on-skipped
printf 'omitted.rs\n' > .ignore
probe_sloplint 'D7 valid ignore control' check --fail-on minor --fail-on-skipped
cd "$base/project/pkg/src"
unlink ../sloplint.toml
mkdir ../sloplint.toml
probe_sloplint 'D3 nested directory config, implicit' check
probe_sloplint 'D3 nested directory config, explicit' check --root ..
