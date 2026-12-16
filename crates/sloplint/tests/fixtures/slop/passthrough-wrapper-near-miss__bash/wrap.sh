#!/usr/bin/env bash
render_fields() { printf '<%s>\n' "$@"; }

swapped() { render_fields "$2" "$1"; }
repeated() { render_fields "$1" "$1"; }
gapped() { render_fields "$1" "${3}"; }
all_fields() { render_fields "$@"; }
combined() { render_fields "$*"; }
with_rest() { render_fields "$1" "$@"; }
word_split() { render_fields $1 "$2"; }
literal() { render_fields '$1'; }
defaulted() { render_fields "${1:-unknown}"; }
formatted() { render_fields "prefix:$1"; }
computed() { render_fields "$1$(date)"; }
script_name() { render_fields "$0"; }
first_with_zero() { render_fields "$1" "$2" "$3" "$4" "$5" "$6" "$7" "$8" "$9" "$10"; }

shifted() { shift; render_fields "$1"; }
reassigned() { set -- other; render_fields "$1"; }
shift_count() { shift "$1"; }
reset_args() { set "$1"; }
localized() { LC_ALL=C render_fields "$1"; }
input() { render_fields "$1" <<<text; }
quiet() { render_fields "$1" >/dev/null; }
prefix_redirect() { 2>/dev/null render_fields "$1"; }
redirected() { render_fields "$1"; } >/dev/null
with_input() { render_fields "$1"; } <<EOF
extra
EOF

background() { render_fields "$1" & }
inverted() { ! render_fields "$1"; }
piped() { render_fields "$1" | cat; }
forced_status() { render_fields "$1"; return 0; }
status() { return "$1"; }
replace_shell() { exec "$1"; }
recurse() { recurse "$1"; }
no_arguments() { render_fields; }

first_only() { render_fields "$1"; }
fill_missing() { render_fields "$1" "$2"; }
unknown_width() { render_fields "$1"; }
locale_names() { render_fields "$1"; }
first_only a b
fill_missing a
unknown_width "$@"
locale_names "${!LC_@}"
