#!/bin/bash

deploy() {
  # shellcheck disable=SC2086
  rsync $RSYNC_FLAGS "$1" "$2"
}

# shellcheck disable=SC2034
unused_color="red"
