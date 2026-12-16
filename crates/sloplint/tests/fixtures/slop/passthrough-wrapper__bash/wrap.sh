#!/usr/bin/env bash
render_greeting() {
    printf '%s %s\n' "$1" "$2"
}

greet() {
    render_greeting "$1" "$2"
}

function welcome {
    render_greeting "${1}" "${2}"
}

render_fields() { printf '<%s>\n' "$@"; }

publish_fields() {
    render_fields "$1" "$2" "$3" "$4" "$5" "$6" "$7" "$8" "$9" "${10}"
}

greet 'Good morning' 'Ada Lovelace'
welcome 'Hello' ''
publish_fields a b c d e f g h i j
