check_maybe() {
  if [ -z "$1" ]; then
    if [ "$2" = "force" ]; then
      return 1
    fi
  else
    echo "present"
  fi
}

decide() {
  if [ "$1" = "go" ]; then
    return 0
  elif [ "$1" = "wait" ]; then
    return 1
  else
    echo "unknown"
  fi
}

fail_softly() {
  if [ -z "$1" ]; then
    fatal "missing value"
  else
    echo "present"
  fi
}

quiet_branch() {
  if [ -z "$1" ]; then
    return 1
  else
    # intentionally empty
  fi
}

guarded_exit() {
  if [ -z "$1" ]; then
    false || return 1
  else
    echo "present"
  fi
}
