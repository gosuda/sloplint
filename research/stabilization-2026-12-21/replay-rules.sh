#!/usr/bin/env bash
# Use a local build. Each directory is an isolated sloplint project.
set -euo pipefail
exe=${1:?Usage: bash replay-rules.sh /path/to/sloplint}
[[ "$exe" = /* ]] || exe="$PWD/$exe"
[[ -x "$exe" ]] || { printf 'Cannot run %s\n' "$exe" >&2; exit 2; }
command -v jq >/dev/null
failures=0
mode=${2:-observe}
[[ "$mode" = observe || "$mode" = --verify ]] || exit 2
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
"$exe" --version

project() {
    mkdir "$root/$1"
    cd "$root/$1"
    : > sloplint.toml
}

observe_rules() {
    local profile=$1 expected=$2 wanted=$3 level=info status=0 observed
    shift 3
    if [[ "$profile" = standard ]]; then level=minor; fi
    "$exe" check --root . --no-cache --jobs 1 --mode threshold --format json \
        --strictness "$profile" --fail-on "$level" --rule meta/parse-error \
        --fail-on-skipped "$@" > "$root/report.json" || status=$?
    if ((status > 1)); then exit "$status"; fi
    printf '%s (%s, exit %s)\n' "${PWD##*/}" "$profile" "$status"
    jq -e --argjson n "$expected" '.summary.files == $n and .summary.skipped == 0 and
        all(.findings[]; .rule != "meta/parse-error")' "$root/report.json" >/dev/null
    jq -c '[.findings[] | [.path, .line, .rule, .message]]' "$root/report.json"
    if [[ "$mode" = --verify ]]; then
        observed=$(jq -r '[.findings[] | "\(.path):\(.line):\(.rule)"] | sort | join(" ")' "$root/report.json")
        local want_status=0
        if [[ -n "$wanted" ]]; then want_status=1; fi
        if [[ "$observed" != "$wanted" || "$status" != "$want_status" ]]; then
            printf 'Expected exit %s with [%s]\n' "$want_status" "$wanted" >&2
            failures=$((failures + 1))
        fi
    fi
}

project R1
printf '#[test] fn ok() {} pub fn handle() {}\n' > mixed.rs
printf '#[test] fn ok() {}\npub fn handle() {}\n' > split.rs
observe_rules standard 2 'mixed.rs:1:grep/generic-name split.rs:2:grep/generic-name' --rule grep/generic-name

project R2-count
{
    printf 'use {\n'
    for package in alloc any array ascii borrow boxed cell char clone cmp collections convert default env error; do
        printf '    // access to %s\n    std::%s,\n' "$package" "$package"
    done
    printf '};\n'
} > grouped.rs
grep -v '//' grouped.rs > plain.rs
observe_rules standard 2 '' --rule complexity/import-fan-out

project R2-visit
printf '[rules."complexity/import-fan-out"]\nminor_at = 1\n' > sloplint.toml
printf 'use { /* memory */ std::mem, };\n' > comment.rs
printf 'use {std::mem};\n' > plain.rs
printf 'use ::{std::io::*, std::fmt::Display};\n' > absolute.rs
printf 'use {std::io::*, std::fmt::Display};\n' > unqualified.rs
observe_rules strict 4 'absolute.rs:1:grep/no-wildcard-import unqualified.rs:1:grep/no-wildcard-import' --rule complexity/import-fan-out --rule grep/no-wildcard-import

project R3
cat >rows.go <<'GO'
package rows

type Row struct { A, B, C, D, E, F, Temp int }
type Copy struct { A, B, C, D, E, F int }

func trim(r Row) Row {
    return Row{A:r.A, B:r.B, C:r.C, D:r.D, E:r.E, F:r.F}
}
func convert(r Row) Copy {
    return Copy{A:r.A, B:r.B, C:r.C, D:r.D, E:r.E, F:r.F}
}
func (r Row) clone() Copy {
    return Copy{A:r.A, B:r.B, C:r.C, D:r.D, E:r.E, F:r.F}
}
func (r Row) project(other Row) Copy {
    return func(r Row) Copy {
        return Copy{A:r.A, B:r.B, C:r.C, D:r.D, E:r.E, F:r.F}
    }(other)
}
func (r Row) capture() Copy {
    return func() Copy {
        return Copy{A:r.A, B:r.B, C:r.C, D:r.D, E:r.E, F:r.F}
    }()
}
GO
observe_rules standard 1 'rows.go:10:slop/field-copy rows.go:17:slop/field-copy' --rule slop/field-copy

project R3-rename
sed -e '16s/func(r /func(p /' -e '17s/r\./p./g' "$root/R3/rows.go" > renamed.go
observe_rules standard 1 'renamed.go:10:slop/field-copy renamed.go:17:slop/field-copy' --rule slop/field-copy

project R4
printf '[rules."complexity/import-fan-out"]\nminor_at = 1\n' > sloplint.toml
cat >nested.rs <<'RUST'
mod outer {
    mod inner { pub fn ping() {} }
    use inner::*;
    fn dispatch() { ping(); }
}
RUST
sed 's/use inner/use self::inner/' nested.rs > qualified.rs
observe_rules strict 2 '' --rule complexity/import-fan-out --rule grep/no-wildcard-import

project R5
for module in mixed normal; do
    {
        for f in alpha beta gamma; do
            printf 'def %s():\n' "$f"
            for n in 1 2 3 4 5 6; do printf '    record_value(%d)\n' "$n"; done
            if [[ "$module" = mixed ]]; then
                printf 'notify_ready()\n'
            else
                printf 'notify_%s()\n' "$f"
            fi
        done
    } > "$module.py"
done
observe_rules strict 2 'mixed.py:2:agent/unique-patch-anchors normal.py:2:agent/unique-patch-anchors' --rule agent/unique-patch-anchors

project R6
cp "$root/R5/normal.py" normal.py
printf '[rules."agent/unique-patch-anchors"]\nwindow = 2\n' > sloplint.toml
observe_rules strict 1 'normal.py:2:agent/unique-patch-anchors' --rule agent/unique-patch-anchors

project R7
cat >stream.php <<'PHP'
<?php
function read_value() {
    // Return token
    return token();
}
function read_extra() {
    // Return token
    return token()
        + 1;
}
function read_other() {
    // Return token
    return token() + 1;
}
PHP
observe_rules strict 1 'stream.php:3:slop/comment-noise' --rule slop/comment-noise

if ((failures > 0)); then
    printf '%d cases differ from the proposed behavior.\n' "$failures" >&2
    exit 1
fi
