#!/usr/bin/env bash
# Observations on disposable projects. Requires Bash, jq and a Linux filesystem.
set -euo pipefail
binary=${1:?Usage: bash replay.sh /path/to/sloplint}
[[ $binary = /* ]] || binary="$PWD/$binary"
[[ -x $binary ]] || { printf 'Cannot execute %s\n' "$binary" >&2; exit 2; }
command -v jq >/dev/null
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
cd "$root"
export HOME="$root/home" XDG_CACHE_HOME="$root/cache"
mkdir home cache
"$binary" --version

fixture() {
    mkdir "$root/$1"
    cd "$root/$1"
    : > sloplint.toml
    printf '\n%s\n' "$1"
}

observe() {
    local label=$1 status=0
    shift
    "$binary" check --no-cache --jobs 1 --format json "$@" > "$root/result.json" || status=$?
    printf '%s (exit %d) ' "$label" "$status"

    if (( status > 1 )); then exit "$status"; fi
    jq -ce '{files:.summary.files, skipped:.summary.skipped, known:.summary.baselined,
        stale:.summary.stale, count:.summary.findings, first:(.findings[0] |
        if . then [.rule,.severity,.line,.column,.message] else null end)}' "$root/result.json"
}

record() {
    "$binary" baseline --no-cache --jobs 1
}

fixture clipped
for name in handle process; do
    printf '/*%0170d*/ pub fn %s() {}\n' 0 "$name" > lib.rs
    observe "$name" --rule grep/generic-name --fail-on minor
    jq -r '.findings[0].fingerprint' "$root/result.json"
    if [[ $name == handle ]]; then record; fi
done
observe 'Renamed' --rule grep/generic-name --fail-on minor --mode ratchet

fixture grade
cat > sloplint.toml <<'TOML'
[rules."agent/file-token-budget"]
level = "blocker"
minor_at = 2
major_at = 3
critical_at = 4
blocker_at = 5
TOML
printf 'fn first() {}\nfn second() {}\n' > lib.rs
observe 'Two lines' --rule agent/file-token-budget
record
printf 'fn third() {}\n' >> lib.rs
observe 'Three lines' --rule agent/file-token-budget
observe 'After growth' --rule agent/file-token-budget --mode ratchet

fixture selector
printf '// sloplint-allow(grep/generic-name): historical name\npub fn settle() {}\n' > lib.rs
observe 'Meta alone' --rule meta/unused-suppression --fail-on minor
observe 'Meta and operand' --rule meta/unused-suppression --rule grep/generic-name --fail-on minor

fixture paths
printf 'pub fn handle() {}\n' > $'a\nb.rs'
cp $'a\nb.rs' 'a\x0ab.rs'
observe 'Raw names' --rule grep/generic-name
jq -ce '[.findings[].path] | unique' "$root/result.json"
"$binary" check --no-cache --jobs 1 --format agent --rule grep/generic-name | grep -F '[grep/generic-name]'

fixture gate
printf 'pub fn handle() {}\n' > lib.rs
for confidence in low high; do
    observe "$confidence" --rule grep/generic-name --fail-on minor --min-confidence "$confidence"
    cp "$root/result.json" "$root/$confidence.json"
done
if cmp -s "$root/low.json" "$root/high.json"; then echo 'JSON identical'; else echo 'JSON differs'; fi

fixture lean
cat > sloplint.toml <<'TOML'
[[custom_rules]]
id = "custom/lean-name"
language = "lean"
severity = "major"
message = "name {match}"
why = "Record the original spelling"
fix = "Inspect this local name"
query = '(let name: (identifier) @match)'
[[custom_rules]]
id = "custom/lean-decl"
language = "lean"
severity = "major"
message = "declaration"
why = "Record the declaration"
fix = "Inspect this declaration"
query = '(declaration) @match'
TOML
printf 'def pick : Nat := let := 4; this\n' > example.lean
observe 'S1 anonymous Lean binding' --rule custom/lean-name
printf 'def pick : Nat := let x := 4; x\n' > example.lean
observe 'S1 explicit Lean binding' --rule custom/lean-name
printf '; def after : True := by\n  sorry\n' > example.lean
observe 'S2 same row' --rule custom/lean-decl
printf ';\ndef after : True := by\n  sorry\n' > example.lean
observe 'S2 separate rows' --rule custom/lean-decl
