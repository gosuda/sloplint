#!/usr/bin/env bash
# Observe C1-C7 in a disposable project. Requires Bash, jq and a Linux filesystem.
set -euo pipefail
SL="$(realpath "${1:?pass path to sloplint}")"
test -x "$SL"
command -v jq >/dev/null
"$SL" --version
WORK="$(mktemp -d)"
trap 'rm -rf -- "$WORK"' EXIT
cd "$WORK"
mkdir project home cache
export HOME="$WORK/home" XDG_CACHE_HOME="$WORK/cache"
cd project
mkdir src
function run_config_check() {
  printf '%s  ' "$1"
  shift
  local code=0
  local flags=()
  if [[ "$1" == check ]]; then flags+=(--jobs 1); fi
  "$SL" "$@" "${flags[@]}" --format json >"$WORK/out.json" 2>"$WORK/err.txt" || code=$?
  printf 'exit=%s ' "$code"
  if (( code <= 1 )); then
    jq -ce 'if .summary then {
      counts:(.findings|group_by(.rule)|map({key:.[0].rule, value:length})|from_entries),
      sample:(.findings[:2]|map({line,column,message}))
    } else [.rules[]|select(.id=="custom/find" or .id=="complexity/cognitive-depth")|{id,level,options}] end' "$WORK/out.json"
  else
    head -c 200 "$WORK/err.txt"
    echo
    if (( code > 2 )); then exit "$code"; fi
  fi
}
function make_query_file() {
  cat >sloplint.toml <<EOF
[[custom_rules]]
id = "custom/find"
language = "rust"
severity = "minor"
message = "found {match}"
why = "project convention"
fix = "use the replacement"
query = '''$1'''
EOF
}
echo 'fn main() { send(item); read(item); }' >src/lib.rs
echo C2
make_query_file '(call_expression function: (identifier) @match (#eq? @match "send"))'
run_config_check 'predicate known' check --no-cache --rule custom/find
make_query_file '(call_expression function: (identifier) @match (#eq? @match "unknown"))'
run_config_check 'predicate no match control' check --no-cache --rule custom/find
make_query_file '(call_expression function: (identifier) @match (#equal? @match "send"))'
run_config_check 'predicate typo' check --no-cache --rule custom/find
run_config_check 'predicate typo listing' rules custom/find
echo C3
make_query_file '(call_expression function: (identifier) @match arguments: (arguments (identifier) @match))'
run_config_check 'two anchors' check --no-cache --rule custom/find
make_query_file '(call_expression) @match
(function_item) @name'
run_config_check 'missing anchor' check --no-cache --rule custom/find
make_query_file '(call_expression) @match
(function_item) @match'
run_config_check 'anchor control' check --no-cache --rule custom/find
echo C6
make_query_file '(call_expression) @match'
echo 'include = ["support/**"]' >>sloplint.toml
run_config_check 'excluded path rules' rules custom/find
run_config_check 'excluded path check' check --no-cache --rule custom/find
echo C4
make_query_file '(call_expression) @match'
mv sloplint.toml extra.toml
printf '[project]\ncustom_rule_files = ["extra.toml"]\n' >sloplint.toml
run_config_check 'external' check --no-cache --rule custom/find
printf 'custom_rules = []\n[project]\ncustom_rule_files = ["extra.toml"]\n' >sloplint.toml
run_config_check 'external with empty array' check --no-cache --rule custom/find
echo C7
cat >sloplint.toml <<'TOML'
[project]
strictness = "standard"
[rules."complexity/cognitive-depth"]
minor_at = 21
TOML
run_config_check 'invalid base' rules complexity/cognitive-depth
run_config_check 'valid profile override' rules complexity/cognitive-depth --strictness minimal
for profile in minimal basic standard strict; do
  run_config_check "profile $profile" check --strictness "$profile" --no-cache --rule grep/generic-name
done
echo C1
make_query_file '(call_expression) @match'
{ echo 'fn main() {'; for ((n=0;n<1025;n++)); do echo "fetch();"; done; echo '}'; } >src/lib.rs
run_config_check 'full selection' check --rule custom/find --rule meta/custom-cap --no-cache
run_config_check 'custom alone' check --rule custom/find --no-cache
run_config_check 'custom family' check --rule 'custom/*' --no-cache
sed -i '2d' src/lib.rs
run_config_check 'exactly 1024' check --rule custom/find --rule meta/custom-cap --no-cache
echo C5
printf 'const row = <td>{1}</td>;\n' >src/cell.tsx
cat >sloplint.toml <<'TOML'
[[custom_rules]]
id = "custom/find"
language = "typescript"
severity = "minor"
message = "found {match}"
why = "project convention"
fix = "use a component"
query = "(jsx_element) @match"
include = ["**/*.tsx"]
TOML
run_config_check 'tsx-only element' check --no-cache --rule custom/find
sed -i 's/(jsx_element)/(lexical_declaration)/' sloplint.toml
run_config_check 'tsx control' check --no-cache --rule custom/find
