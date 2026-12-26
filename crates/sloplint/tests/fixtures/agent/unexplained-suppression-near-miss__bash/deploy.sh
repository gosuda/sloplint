#!/bin/bash

deploy() {
  # shellcheck disable=SC2086 # the flags must split into words
  rsync $RSYNC_FLAGS "$1" "$2"
}

# The theme file reads this name after it sources the script.
# shellcheck disable=SC2034
unused_color="red"

# shellcheck source=./lib.sh
. ./lib.sh
