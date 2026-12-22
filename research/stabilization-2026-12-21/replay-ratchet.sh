#!/bin/sh
# Replay B1, B2, B3 and B5 on the reviewed revision. A nonzero exit means
# an observation changed or setup failed. Compare fixes with 02-ratchet.md.
set -eu
case "${1:?pass the path to the sloplint executable}" in
    /*) lint=$1 ;;
    *) lint=$PWD/$1 ;;
esac
test -x "$lint"
project=$(mktemp -d)
trap 'rm -rf "$project"' EXIT
cd "$project"
mkdir B1 B2 B3 B5

observe() {
    expected=$1
    shift
    status=0
    "$lint" "$@" --no-cache --jobs 1 > ../output || status=$?
    cat ../output
    printf 'status %d   %s\n' "$status" "$*"
    if [ "$status" -ne "$expected" ]; then
        printf 'Expected status %d on 7e64618\n' "$expected" >&2
        exit 1
    fi
}

(
    cd B1
    printf '\nB1. Replace a JSON check report\n'
    printf '[project]\nbaseline = "report.json"\n' > sloplint.toml
    printf 'pub fn handle(flag: bool) {}\n' > ledger.rs
    "$lint" check --no-cache --jobs 1 --format json > report.json
    grep -q '"summary"' report.json
    observe 0 baseline
    if grep -q '"summary"' report.json; then exit 1; fi
    grep -q '"fingerprint"' report.json
    printf 'The check report lost its summary.\n'
)

(
    cd B2
    printf '\nB2. Overlapping depth rules\n'
    mkdir src
    printf 'fn settle(n: u32) { if n > 1 { if n > 2 { if n > 3 { return; } } } }\n' > src/ledger.rs
    cat > sloplint.toml <<'CONF'
[project]
strictness = "strict"
fail_on = "major"
min_confidence = "low"

[rules."complexity/cognitive-depth"]
level = "info"
minor_at = 1
major_at = 2
critical_at = 20
blocker_at = 30

[rules."complexity/nesting-depth"]
level = "major"
minor_at = 1
major_at = 2
critical_at = 20
blocker_at = 30
CONF
    observe 1 check --rule complexity/nesting-depth
    grep -Fq 'major=1' ../output
    observe 0 check --rule complexity/nesting-depth --rule complexity/cognitive-depth
    grep -Fq 'info=1' ../output
    observe 0 baseline
    observe 1 check --mode ratchet --rule complexity/nesting-depth
    grep -Fq 'major=1' ../output
)

(
    cd B3
    printf '\nB3. Change the query that exceeds the cap\n'
    for name in a b; do
        cat >> sloplint.toml <<CONF
[[custom_rules]]
id = "custom/$name"
language = "rust"
severity = "minor"
message = "mark"
why = "repeated syntax"
fix = "remove unused marks"
query = '((line_comment) @match (#match? @match "^// mark-$name"))'
CONF
    done
    for name in a b; do
        printf 'fn settle() {}\n' > ledger.rs
        awk -v name="$name" 'BEGIN { for (i=0;i<1025;i++) print "// mark-" name }' >> ledger.rs
        observe 1 check --rule meta/custom-cap
        grep -Fq "custom rule custom/$name hit" ../output
        if [ "$name" = a ]; then observe 0 baseline; fi
    done
    observe 0 check --mode ratchet --rule meta/custom-cap
    grep -Fq 'baselined=1 stale=0' ../output
)

(
    cd B5
    printf '\nB5. Count the new baseline as skipped data\n'
    mkdir testdata
    printf '[project]\nbaseline = "testdata/ledger.rs"\n' > sloplint.toml
    observe 0 baseline
    cp testdata/ledger.rs ../initial
    observe 1 check --mode ratchet --fail-on-skipped
    grep -Fq 'testdata/ledger.rs (data)' ../output
    observe 0 baseline
    if cmp -s ../initial testdata/ledger.rs; then exit 1; fi
    grep -Fq '"testdata/ledger.rs"' testdata/ledger.rs
    printf 'The second snapshot includes its own path.\n'
)
